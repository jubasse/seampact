import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { REPO_ROOT } from "./fixtures.ts";
import { runChecked } from "./native-run-command.ts";
import type { NativeTarget } from "./native-targets.ts";

// The 1.x runtimes the recorder runs a native case in, as their CI jobs run them: PHP's `vendor/bin/seampact`, the
// Python workspace's `seampact` script and the Gradle plugin's `seampactGenerate` and `seampactCheck` tasks. Each
// prepares one project per target below the work directory; the recorder writes a case's config there and runs it.

const PHP_ROOT = join(REPO_ROOT, "php");
const PYTHON_ROOT = join(REPO_ROOT, "python");
const JVM_ROOT = join(REPO_ROOT, "jvm");
const DEV_VERSION = "dev-develop";
const COMPOSER_ARGS = ["--no-interaction", "--no-progress", "--no-plugins", "--no-scripts"];
const GRADLE_TASKS = { generate: "seampactGenerate", check: "seampactCheck" } as const;
const UV_VERSION_PIN = "0.13.6";

/** One prepared project of a target: where its config is written and its commands run. */
export interface NativeProject {
  directory: string;
  generate(): void;
  check(): void;
}

export interface RuntimeEnvironment {
  /** The directory the runtimes cache fetched bundles in. */
  cacheDirectory: string;
}

const environmentOf = (environment: RuntimeEnvironment): NodeJS.ProcessEnv => ({
  ...process.env,
  SEAMPACT_CACHE_DIR: environment.cacheDirectory,
});

function composerName(directory: string): string {
  const manifest: unknown = JSON.parse(
    readFileSync(join(PHP_ROOT, directory, "composer.json"), "utf8"),
  );
  const name: unknown = Reflect.get(manifest as object, "name");

  if (typeof name !== "string") throw new Error(`php/${directory}/composer.json names no package`);

  return name;
}

// The sibling packages through path repositories, copied (`symlink: false`) as the consumers install them.
function phpRepositories(): object[] {
  return readdirSync(PHP_ROOT)
    .filter((directory) => existsSync(join(PHP_ROOT, directory, "composer.json")))
    .sort()
    .map((directory) => ({
      type: "path",
      url: join(PHP_ROOT, directory),
      options: { symlink: false, versions: { [composerName(directory)]: DEV_VERSION } },
    }));
}

function preparePhp(
  target: NativeTarget,
  directory: string,
  environment: RuntimeEnvironment,
): NativeProject {
  const base: unknown = JSON.parse(target.projectFiles["composer.json"] ?? "{}");
  const manifest = {
    ...(base as object),
    name: `seampact/native-${target.id}`,
    type: "project",
    require: { php: ">=8.3.36", [target.use]: DEV_VERSION },
    repositories: phpRepositories(),
    "minimum-stability": "dev",
    "prefer-stable": true,
    // The 1.x CI machines carry a patched PHP; a local build may not, and says so in the root manifest.
    extra: { seampact: { phpPatched: true } },
    config: { platform: { php: "8.3.36" }, audit: { "block-insecure": false } },
  };

  mkdirSync(directory, { recursive: true });
  writeFileSync(join(directory, "composer.json"), `${JSON.stringify(manifest, null, 2)}\n`);

  const env = environmentOf(environment);

  runChecked("composer", ["update", ...COMPOSER_ARGS], { cwd: directory, env });
  runChecked("composer", ["dump-autoload", "--quiet", "--no-scripts"], { cwd: directory, env });

  const run = (command: string) => () =>
    void runChecked("php", ["vendor/bin/seampact", command], { cwd: directory, env });

  return { directory, generate: run("generate"), check: run("check") };
}

let pythonEnvironment: string | undefined;

function pythonVirtualEnvironment(work: string, environment: RuntimeEnvironment): string {
  if (pythonEnvironment !== undefined) return pythonEnvironment;

  const virtualEnvironment = join(work, "python-environment");
  const env = {
    ...environmentOf(environment),
    UV_PYTHON_INSTALL_BIN: "0",
    UV_PROJECT_ENVIRONMENT: virtualEnvironment,
  };
  const uvVersion = runChecked("uv", ["--version"], { env });

  if (!uvVersion.includes(UV_VERSION_PIN))
    throw new Error(
      `uv ${UV_VERSION_PIN} is pinned by python/pyproject.toml; found ${uvVersion.trim()}`,
    );

  runChecked("uv", ["sync", "--locked", "--all-packages"], { cwd: PYTHON_ROOT, env });
  pythonEnvironment = virtualEnvironment;

  return virtualEnvironment;
}

function preparePython(
  directory: string,
  work: string,
  environment: RuntimeEnvironment,
): NativeProject {
  const script = join(pythonVirtualEnvironment(work, environment), "bin", "seampact");
  const env = environmentOf(environment);

  mkdirSync(directory, { recursive: true });

  const run = (command: string) => () =>
    void runChecked(script, [command], { cwd: directory, env });

  return { directory, generate: run("generate"), check: run("check") };
}

// A Gradle build that applies the seampact plugin from the repository's JVM build and puts Spring Boot 4 on the
// compile classpath, which the spring-boot target's version check reads.
function prepareJvm(directory: string, environment: RuntimeEnvironment): NativeProject {
  mkdirSync(join(directory, "gradle"), { recursive: true });
  writeFileSync(
    join(directory, "settings.gradle.kts"),
    [
      "pluginManagement {",
      `    includeBuild("${JVM_ROOT}")`,
      "    repositories { gradlePluginPortal(); mavenCentral() }",
      "}",
      'rootProject.name = "consumer"',
      `includeBuild("${JVM_ROOT}")`,
      "",
    ].join("\n"),
  );
  writeFileSync(
    join(directory, "build.gradle.kts"),
    [
      "plugins {",
      "    java",
      '    id("io.github.jubasse.seampact")',
      "}",
      "repositories { mavenCentral() }",
      "dependencies {",
      '    implementation(platform("org.springframework.boot:spring-boot-dependencies:4.1.1"))',
      '    implementation("org.springframework.boot:spring-boot-starter-webmvc")',
      '    implementation("org.springframework.boot:spring-boot-starter-validation")',
      '    implementation("org.springframework.boot:spring-boot-starter-security")',
      '    implementation("io.github.jubasse:seampact-hooks")',
      "}",
      "",
    ].join("\n"),
  );
  cpSync(join(JVM_ROOT, "gradle", "wrapper"), join(directory, "gradle", "wrapper"), {
    recursive: true,
  });
  cpSync(join(JVM_ROOT, "gradlew"), join(directory, "gradlew"));

  const env = environmentOf(environment);
  const run = (task: string) => () =>
    void runChecked("sh", ["./gradlew", task, "--quiet"], { cwd: directory, env });

  return { directory, generate: run(GRADLE_TASKS.generate), check: run(GRADLE_TASKS.check) };
}

/** Prepares the project of `target` below `work` in its runtime. */
export function prepareProject(
  target: NativeTarget,
  work: string,
  environment: RuntimeEnvironment,
): NativeProject {
  const directory = join(work, "projects", target.id);

  switch (target.runtime) {
    case "php":
      return preparePhp(target, directory, environment);
    case "python":
      return preparePython(directory, work, environment);
    case "jvm":
      return prepareJvm(directory, environment);
  }
}

/** Stops what a runtime leaves running: the Gradle daemons of the projects that have a wrapper. */
export function stopGradleDaemons(projects: readonly NativeProject[]): void {
  for (const project of projects)
    if (existsSync(join(project.directory, "gradlew")))
      runChecked("sh", ["./gradlew", "--stop", "--quiet"], { cwd: project.directory });
}
