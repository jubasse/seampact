import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { afterEach, describe, expect, it } from "vitest";
import { PACKED_PACKS } from "../consumers/packed-packages.ts";
import { PUBLISHED_PACKAGES, UNPUBLISHED_PACKAGES } from "./npm-versions.ts";
import { type VersionEdit, writeVersionEdit } from "./version-edit.ts";
import { pendingVersionChanges, releaseVersionEdits } from "./version-plan.ts";

const HERE = dirname(fileURLToPath(import.meta.url));
const DEVELOPMENT_VERSION = "0.0.0";
const RELEASE = "1.2.3";
const CANDIDATE = "0.1.0-rc.1";
const PYTHON_CANDIDATE = "0.1.0rc1";

const HOOKS_PROJECT = `[project]
name = "seampact-hooks"
version = "0.0.0"
`;

const CODEGEN_PROJECT = `[project]
name = "seampact-codegen"
version = "0.0.0"
# The hooks pin.
dependencies = ["django>=5.2", "seampact-hooks==0.0.0"]

[project.optional-dependencies]
generate = [
    "seampact-hooks[extra]==0.0.0; python_version >= '3.12'",
]

[tool.uv.sources]
seampact-hooks = { workspace = true }
`;

const UV_LOCK = `version = 1

[[package]]
name = "seampact-codegen"
version = "0.0.0"
source = { editable = "codegen" }

[[package]]
name = "seampact-hooks"
version = "0.0.0"
source = { editable = "hooks" }
`;

const GRADLE_PROPERTIES = "org.gradle.caching=true\n";

// The layout the formatter gives the file: the `fixed` group on one line.
const CHANGESET_CONFIG = `{
  "access": "restricted",
  "baseBranch": "develop",
  "fixed": [["@seampact/*"]]
}
`;

const PACK_MANIFEST = `# A pack.
pack: { name: '@seampact/pack-hal', version: 0.0.0, extends: [] }
conventions: {}
`;

// Each runtime constant in the form of its source file, at its development version.
const RUNTIME_SOURCES: Record<string, string> = {
  "packages/runtime/server-runtime/src/version.ts":
    '// The version.\nexport const SERVER_RUNTIME_VERSION = "0.0.0";\n',
  "python/codegen/src/seampact/codegen/runtime/version.py":
    'from typing import Final\n\nRUNTIME_VERSION: Final = "0.0.0-dev"\nOTHER: Final = "0.0.0-dev"\n',
  "php/codegen/runtime/RuntimeVersion.php":
    "<?php\nfinal class RuntimeVersion\n{\n    public const VERSION = '0.0.0-dev';\n}\n",
};

const CONSUMER_POM = `<project>
  <properties>
    <seampact.version>0.0.0</seampact.version>
  </properties>
</project>
`;

// One generated file per golden tree, in the form its generator writes the generator version.
const PYTHON_CONTRACT = 'API = Api(\n    api="tasks",\n    generated_by="0.0.0-dev",\n)\n';
const PYTHON_PLACEMENT = 'GENERATED_BY: _typing.Final = "0.0.0-dev"\n';
const PHP_CONTRACT =
  "<?php\nfinal class TasksContract\n{\n    public const GENERATED_BY = '0.0.0-dev';\n}\n";
const JAVA_BINDING =
  'final class TasksSeampactBinding {\n    @Override\n    public String generatorVersion() {\n        return "0.0.0";\n    }\n}\n';

const GOLDEN_SOURCES: Record<string, string> = {
  "python/drf/drf_tests/generated/reference/tasks/contract.py": PYTHON_CONTRACT,
  "python/drf/drf_tests/behaviour/generated/tasks/contract.py": PYTHON_CONTRACT,
  "python/drf/drf_tests/generated/reference/tasks/__init__.py": "",
  "python/fastapi/fastapi_tests/generated/reference/tasks/fastapi.py": PYTHON_PLACEMENT,
  "python/fastapi/fastapi_tests/behaviour/generated/tasks/fastapi.py": PYTHON_PLACEMENT,
  "python/ninja/ninja_tests/generated/reference/tasks/contract.py": PYTHON_CONTRACT,
  "python/ninja/ninja_tests/behaviour/generated/rules_sync/tasks/contract.py": PYTHON_CONTRACT,
  "php/laravel/tests/fixtures/generated/Tasks/Laravel/TasksContract.php": PHP_CONTRACT,
  "php/laravel/tests/fixtures/behaviour/generated/Mounted/Laravel/TasksContract.php": PHP_CONTRACT,
  "php/symfony/tests/fixtures/generated/Tasks/Symfony/TasksContract.php": PHP_CONTRACT,
  "php/symfony/tests/fixtures/behaviour/generated/Mounted/Symfony/TasksContract.php": PHP_CONTRACT,
  "jvm/seampact-spring-runtime/src/generatedCode/generated/java/com/example/tasks/TasksSeampactBinding.java":
    JAVA_BINDING,
  "jvm/seampact-spring-runtime/src/generatedCode/generated-opt-ins/java/com/example/optins/TasksSeampactBinding.java":
    JAVA_BINDING,
};

// The install snippets of the docs, in the form each page writes them, at the last release.
const INSTALL_SNIPPETS = `\`\`\`kotlin
plugins {
    id("io.github.jubasse.seampact") version "1.0.0"
}
\`\`\`

\`\`\`xml
<plugin>
  <groupId>io.github.jubasse.seampact</groupId>
  <artifactId>seampact-maven-plugin</artifactId>
  <version>1.0.0</version>
</plugin>
\`\`\`
`;
// The Maven property reference is split so the linter does not read it as a template placeholder.
const SPRING_BOOT_GUIDE =
  "Set it once in `<properties>`: `<seampact.version>1.0.0</seampact.version>`.\n\n<version>$" +
  "{seampact.version}</version>\n";

const DOCS_SOURCES: Record<string, string> = {
  "packages/tools/docs-site/home/index.mdx": INSTALL_SNIPPETS,
  "docs/getting-started/install-other-ecosystems.md": INSTALL_SNIPPETS,
  "docs/backend/spring-boot.md": SPRING_BOOT_GUIDE,
  "skills/seampact-setup/references/spring-boot.md": SPRING_BOOT_GUIDE,
};

// The registry crates at the version of the workspace are there by chance: the stamp leaves them alone.
const CARGO_WORKSPACE = `[workspace]
members = ["crates/*"]

[workspace.package]
version = "2.0.0" # Every crate inherits it.
rust-version = "1.99"

[workspace.dependencies]
# Workspace crates.
seampact-ir = { path = "crates/ir", version = "=2.0.0" }
seampact-js = { version = "=2.0.0", path = "crates/js" }
similar = "2.0.0"
saphyr = "=2.0.0"
indexmap = { version = "2.0.0", features = ["serde"] }

[workspace.metadata.tool]
version = "2.0.0"
`;
const CARGO_RUNTIME_WORKSPACE = `[workspace]
members = ["seampact-runtime"]

[workspace.package]
version = "2.0.0"

[workspace.dependencies]
seampact-runtime = { path = "seampact-runtime", version = "2.0.0" }
tokio = { version = "2.0.0", default-features = false }
`;
const GO_VERSION = `package seampact

// Version is the version of this module.
const Version = "2.0.0"

const generatedForOtherVersion = "2.0.0"
`;

// A registry package at the version of the workspace, which the stamp leaves alone.
const CARGO_LOCK = `version = 4

[[package]]
name = "indexmap"
version = "2.0.0"
source = "registry+https://github.com/rust-lang/crates.io-index"
checksum = "ab"

[[package]]
name = "seampact-ir"
version = "2.0.0"
dependencies = [
 "indexmap",
]

[[package]]
name = "xtask"
version = "2.0.0"
`;
const CARGO_RUNTIME_LOCK = `version = 4

[[package]]
name = "seampact-runtime"
version = "2.0.0"
`;

const RUST_AND_GO_SOURCES: Record<string, string> = {
  "Cargo.toml": CARGO_WORKSPACE,
  "Cargo.lock": CARGO_LOCK,
  "rust/Cargo.toml": CARGO_RUNTIME_WORKSPACE,
  "rust/Cargo.lock": CARGO_RUNTIME_LOCK,
  "go/seampact/version.go": GO_VERSION,
};

const trees: string[] = [];

afterEach(() => {
  for (const tree of trees.splice(0)) rmSync(tree, { recursive: true, force: true });
});

function writeTreeFile(root: string, file: string, text: string): void {
  mkdirSync(dirname(join(root, file)), { recursive: true });
  writeFileSync(join(root, file), text);
}

// A repository with every workspace package of the release lists, two Python projects and their lock.
function developmentTree(): string {
  const root = mkdtempSync(join(tmpdir(), "release-stamp-"));

  trees.push(root);

  for (const directory of [...PUBLISHED_PACKAGES, ...UNPUBLISHED_PACKAGES]) {
    const pack = PACKED_PACKS.includes(directory) ? { seampact: { pack: "pack.yaml" } } : {};
    const manifest = {
      name: `@seampact/${directory.split("/").at(-1)}`,
      version: DEVELOPMENT_VERSION,
      private: true,
      ...pack,
    };

    writeTreeFile(root, `${directory}/package.json`, `${JSON.stringify(manifest, null, 2)}\n`);

    if (PACKED_PACKS.includes(directory))
      writeTreeFile(root, `${directory}/pack.yaml`, PACK_MANIFEST);
  }

  for (const [file, text] of Object.entries(RUNTIME_SOURCES)) writeTreeFile(root, file, text);

  for (const [file, text] of Object.entries(GOLDEN_SOURCES)) writeTreeFile(root, file, text);

  for (const [file, text] of Object.entries(DOCS_SOURCES)) writeTreeFile(root, file, text);

  for (const [file, text] of Object.entries(RUST_AND_GO_SOURCES)) writeTreeFile(root, file, text);

  writeTreeFile(root, ".changeset/config.json", CHANGESET_CONFIG);
  writeTreeFile(root, "jvm/gradle.properties", GRADLE_PROPERTIES);
  writeTreeFile(root, "scripts/consumers/targets/spring-boot/maven/pom.xml", CONSUMER_POM);
  writeTreeFile(root, "python/hooks/pyproject.toml", HOOKS_PROJECT);
  writeTreeFile(root, "python/codegen/pyproject.toml", CODEGEN_PROJECT);
  writeTreeFile(root, "python/uv.lock", UV_LOCK);

  return root;
}

function stamp(root: string, version: string): VersionEdit[] {
  const edits = releaseVersionEdits(root, version);

  for (const edit of edits) writeVersionEdit(root, edit);

  return edits;
}

const readTreeFile = (root: string, file: string) => readFileSync(join(root, file), "utf8");

describe("the release stamp", () => {
  it("writes every version field, after which the version check finds nothing and a second stamp changes nothing", () => {
    const root = developmentTree();

    stamp(root, RELEASE);

    expect(pendingVersionChanges(releaseVersionEdits(root, RELEASE))).toEqual([]);
    expect(stamp(root, RELEASE).every((edit) => edit.before === edit.after)).toBe(true);
  });

  it("drops `private` from the published packages only", () => {
    const root = developmentTree();

    stamp(root, RELEASE);

    const published = JSON.parse(readTreeFile(root, "packages/core/spec/package.json"));
    const unpublished = JSON.parse(readTreeFile(root, "packages/tools/docs-site/package.json"));

    expect(published).toEqual({ name: "@seampact/spec", version: RELEASE });
    expect(unpublished).toEqual({ name: "@seampact/docs-site", version: RELEASE, private: true });
  });

  it("makes the changesets access public and keeps the file's layout", () => {
    const root = developmentTree();

    stamp(root, RELEASE);

    expect(readTreeFile(root, ".changeset/config.json")).toBe(
      CHANGESET_CONFIG.replace('"restricted"', '"public"'),
    );
  });

  it("writes the version of every pack manifest, and keeps the rest of the YAML", () => {
    const root = developmentTree();

    stamp(root, RELEASE);

    for (const directory of PACKED_PACKS)
      expect(readTreeFile(root, `${directory}/pack.yaml`)).toBe(
        PACK_MANIFEST.replace("version: 0.0.0", `version: ${RELEASE}`),
      );
  });

  it("writes the version constant of each runtime, and that constant only", () => {
    const root = developmentTree();

    stamp(root, RELEASE);

    expect(readTreeFile(root, "packages/runtime/server-runtime/src/version.ts")).toContain(
      `export const SERVER_RUNTIME_VERSION = "${RELEASE}";`,
    );
    expect(readTreeFile(root, "python/codegen/src/seampact/codegen/runtime/version.py")).toBe(
      `from typing import Final\n\nRUNTIME_VERSION: Final = "${RELEASE}"\nOTHER: Final = "0.0.0-dev"\n`,
    );
    expect(readTreeFile(root, "php/codegen/runtime/RuntimeVersion.php")).toContain(
      `    public const VERSION = '${RELEASE}';`,
    );
  });

  it("writes the version every golden file embeds, and that version only", () => {
    const root = developmentTree();

    stamp(root, RELEASE);

    expect(readTreeFile(root, "python/drf/drf_tests/generated/reference/tasks/contract.py")).toBe(
      PYTHON_CONTRACT.replace("0.0.0-dev", RELEASE),
    );
    expect(
      readTreeFile(root, "python/fastapi/fastapi_tests/generated/reference/tasks/fastapi.py"),
    ).toBe(PYTHON_PLACEMENT.replace("0.0.0-dev", RELEASE));
    expect(
      readTreeFile(root, "php/laravel/tests/fixtures/generated/Tasks/Laravel/TasksContract.php"),
    ).toBe(PHP_CONTRACT.replace("0.0.0-dev", RELEASE));
    expect(
      readTreeFile(
        root,
        "jvm/seampact-spring-runtime/src/generatedCode/generated/java/com/example/tasks/TasksSeampactBinding.java",
      ),
    ).toBe(JAVA_BINDING.replace('"0.0.0"', `"${RELEASE}"`));
    expect(readTreeFile(root, "scripts/consumers/targets/spring-boot/maven/pom.xml")).toBe(
      CONSUMER_POM.replace("0.0.0", RELEASE),
    );
  });

  it("refuses a golden tree with no generator version it can read, by directory", () => {
    const root = developmentTree();

    writeTreeFile(
      root,
      "php/symfony/tests/fixtures/generated/Tasks/Symfony/TasksContract.php",
      '<?php\nfinal class TasksContract\n{\n    public const GENERATED_BY = "0.0.0-dev";\n}\n',
    );

    expect(() => releaseVersionEdits(root, RELEASE)).toThrow(
      "php/symfony/tests/fixtures/generated has no file the stamp can read GENERATED_BY from",
    );
  });

  it("writes the plugin versions of the docs install snippets, and keeps a property reference", () => {
    const root = developmentTree();

    stamp(root, RELEASE);

    const releasedSnippets = INSTALL_SNIPPETS.replaceAll("1.0.0", RELEASE);

    expect(readTreeFile(root, "packages/tools/docs-site/home/index.mdx")).toBe(releasedSnippets);
    expect(readTreeFile(root, "docs/getting-started/install-other-ecosystems.md")).toBe(
      releasedSnippets,
    );
    expect(readTreeFile(root, "docs/backend/spring-boot.md")).toBe(
      SPRING_BOOT_GUIDE.replace("1.0.0", RELEASE),
    );
    expect(readTreeFile(root, "skills/seampact-setup/references/spring-boot.md")).toBe(
      SPRING_BOOT_GUIDE.replace("1.0.0", RELEASE),
    );
  });

  it("refuses an install snippet it cannot read, by file and field", () => {
    const root = developmentTree();

    writeTreeFile(
      root,
      "docs/getting-started/install-other-ecosystems.md",
      INSTALL_SNIPPETS.replace("<version>1.0.0</version>", ""),
    );

    expect(() => releaseVersionEdits(root, RELEASE)).toThrow(
      "docs/getting-started/install-other-ecosystems.md has no line the stamp can read the Maven plugin version from",
    );
  });

  it("refuses a pack manifest or a runtime constant it cannot read, by file", () => {
    const blockPack = developmentTree();

    writeTreeFile(
      blockPack,
      "packages/packs/pack-hal/pack.yaml",
      "pack:\n  name: '@seampact/pack-hal'\n  version: 0.0.0\n",
    );

    expect(() => releaseVersionEdits(blockPack, RELEASE)).toThrow(
      "packages/packs/pack-hal/pack.yaml has no line the stamp can read pack.version from",
    );

    const noConstant = developmentTree();

    rmSync(join(noConstant, "php/codegen/runtime/RuntimeVersion.php"));

    expect(() => releaseVersionEdits(noConstant, RELEASE)).toThrow(
      "php/codegen/runtime/RuntimeVersion.php does not exist: the stamp writes RuntimeVersion::VERSION there",
    );
  });

  it("pins the seampact requirements, keeps the others and the comments, and updates the lock", () => {
    const root = developmentTree();

    stamp(root, RELEASE);

    expect(readTreeFile(root, "python/codegen/pyproject.toml")).toBe(
      CODEGEN_PROJECT.replaceAll("0.0.0", RELEASE),
    );
    expect(readTreeFile(root, "python/uv.lock")).toBe(
      UV_LOCK.replaceAll(`version = "0.0.0"`, `version = "${RELEASE}"`),
    );
    expect(readTreeFile(root, "jvm/gradle.properties")).toBe(
      `${GRADLE_PROPERTIES}\n# The release version of every module, written by scripts/release/stamp.ts.\nversion=${RELEASE}\n`,
    );
  });

  it("writes the version of both Cargo workspaces and of their own crates, and no dependency at the same number", () => {
    const root = developmentTree();

    stamp(root, RELEASE);

    expect(readTreeFile(root, "Cargo.toml")).toBe(
      CARGO_WORKSPACE.replace('version = "2.0.0" #', `version = "${RELEASE}" #`)
        .replace(
          'path = "crates/ir", version = "=2.0.0"',
          `path = "crates/ir", version = "=${RELEASE}"`,
        )
        .replace(
          'version = "=2.0.0", path = "crates/js"',
          `version = "=${RELEASE}", path = "crates/js"`,
        ),
    );
    expect(readTreeFile(root, "rust/Cargo.toml")).toBe(
      CARGO_RUNTIME_WORKSPACE.replace(
        '[workspace.package]\nversion = "2.0.0"',
        `[workspace.package]\nversion = "${RELEASE}"`,
      ).replace(
        'path = "seampact-runtime", version = "2.0.0"',
        `path = "seampact-runtime", version = "${RELEASE}"`,
      ),
    );
  });

  it("writes the locked version of the crates of both workspaces, and of no package with a source", () => {
    const root = developmentTree();

    stamp(root, RELEASE);

    expect(readTreeFile(root, "Cargo.lock")).toBe(
      CARGO_LOCK.replace(
        'name = "seampact-ir"\nversion = "2.0.0"',
        `name = "seampact-ir"\nversion = "${RELEASE}"`,
      ).replace('name = "xtask"\nversion = "2.0.0"', `name = "xtask"\nversion = "${RELEASE}"`),
    );
    expect(readTreeFile(root, "rust/Cargo.lock")).toBe(
      CARGO_RUNTIME_LOCK.replace('version = "2.0.0"', `version = "${RELEASE}"`),
    );
  });

  it("refuses a version line written twice, by file", () => {
    const duplicates: readonly [file: string, text: string][] = [
      ["go/seampact/version.go", `${GO_VERSION}const Version = "1.0.0"\n`],
      ["jvm/gradle.properties", "version=1.0.0\nversion=1.0.0\n"],
      ["Cargo.toml", CARGO_WORKSPACE.replace("rust-version", 'version = "2.0.0"\nrust-version')],
      [
        "Cargo.toml",
        CARGO_WORKSPACE.replace(
          "similar =",
          'seampact-ir = { path = "crates/ir", version = "=2.0.0" }\nsimilar =',
        ),
      ],
    ];

    for (const [file, text] of duplicates) {
      const root = developmentTree();

      writeTreeFile(root, file, text);

      expect(() => releaseVersionEdits(root, RELEASE), file).toThrow(new RegExp(`^${file}.*twice`));
    }
  });

  it("writes the Version of the Go module, and that constant only", () => {
    const root = developmentTree();

    stamp(root, RELEASE);

    expect(readTreeFile(root, "go/seampact/version.go")).toBe(
      GO_VERSION.replace('const Version = "2.0.0"', `const Version = "${RELEASE}"`),
    );
  });

  it("refuses a Cargo workspace or a Go module it cannot read, by file", () => {
    const refusals: readonly [file: string, text: string, message: string][] = [
      [
        "Cargo.toml",
        CARGO_WORKSPACE.replace('version = "2.0.0" #', "#"),
        "Cargo.toml has no `version` line in [workspace.package]",
      ],
      [
        "Cargo.toml",
        CARGO_WORKSPACE.replace(', version = "=2.0.0" }', " }"),
        "Cargo.toml: the stamp cannot read the version of seampact-ir",
      ],
      [
        "Cargo.toml",
        CARGO_WORKSPACE.replace('version = "=2.0.0", path', 'version = ">=2.0.0", path'),
        "Cargo.toml: the stamp cannot read the version of seampact-js",
      ],
      [
        "Cargo.toml",
        `${CARGO_WORKSPACE}\n[workspace.dependencies.seampact-span]\npath = "crates/span"\nversion = "=2.0.0"\n`,
        "Cargo.toml: the stamp cannot read the version of seampact-span",
      ],
      [
        "rust/Cargo.toml",
        CARGO_RUNTIME_WORKSPACE.replace(/^seampact-runtime.*\n/m, ""),
        "rust/Cargo.toml has no seampact crate in [workspace.dependencies]",
      ],
      [
        "Cargo.lock",
        CARGO_LOCK.replace(
          'name = "xtask"\nversion = "2.0.0"',
          'name = "xtask"\nversion = "0.3.0"',
        ),
        'Cargo.lock: xtask is locked at "0.3.0", which is neither the workspace\'s "2.0.0" nor',
      ],
      [
        "rust/Cargo.lock",
        CARGO_RUNTIME_LOCK.replace('name = "seampact-runtime"\n', 'name = "seampact-runtime"\n\n'),
        "rust/Cargo.lock: the stamp cannot read every [[package]] entry",
      ],
      ["rust/Cargo.lock", "version = 4\n", "rust/Cargo.lock has no package of the workspace"],
      [
        "go/seampact/version.go",
        GO_VERSION.replace("const Version =", "var Version ="),
        "go/seampact/version.go has no line the stamp can read Version from",
      ],
    ];

    for (const [file, text, message] of refusals) {
      const root = developmentTree();

      writeTreeFile(root, file, text);

      expect(() => releaseVersionEdits(root, RELEASE), message).toThrow(message);
    }

    for (const file of Object.keys(RUST_AND_GO_SOURCES)) {
      const root = developmentTree();

      rmSync(join(root, file));

      expect(() => releaseVersionEdits(root, RELEASE)).toThrow(`${file} does not exist`);
    }
  });

  it("spells a release candidate as PEP 440 does in the Python projects and their lock, and as semver elsewhere", () => {
    const root = developmentTree();
    const edits = stamp(root, CANDIDATE);

    expect(readTreeFile(root, "python/codegen/pyproject.toml")).toBe(
      CODEGEN_PROJECT.replaceAll("0.0.0", PYTHON_CANDIDATE),
    );
    expect(readTreeFile(root, "python/uv.lock")).toBe(
      UV_LOCK.replaceAll(`version = "0.0.0"`, `version = "${PYTHON_CANDIDATE}"`),
    );

    const filesInPythonSpelling = edits
      .filter((edit) => edit.after.includes(PYTHON_CANDIDATE))
      .map((edit) => edit.file);

    expect(filesInPythonSpelling).toEqual([
      "python/codegen/pyproject.toml",
      "python/hooks/pyproject.toml",
      "python/uv.lock",
    ]);

    for (const edit of edits) {
      const hasSemverSpelling = edit.after.includes(CANDIDATE);
      const holdsNoVersion = edit.file === ".changeset/config.json";

      expect(hasSemverSpelling, edit.file).toBe(
        !(holdsNoVersion || filesInPythonSpelling.includes(edit.file)),
      );
    }

    expect(pendingVersionChanges(releaseVersionEdits(root, CANDIDATE))).toEqual([]);
  });

  it("goes down to a release candidate, then up to its release, as a stamp from scratch writes it", () => {
    const fromScratch = developmentTree();
    const stepped = developmentTree();
    const files = stamp(fromScratch, "0.1.0").map((edit) => edit.file);

    for (const version of ["2.0.0", CANDIDATE, "0.1.0-rc.2", "0.1.0"]) {
      stamp(stepped, version);

      expect(pendingVersionChanges(releaseVersionEdits(stepped, version)), version).toEqual([]);
    }

    for (const file of files)
      expect(readTreeFile(stepped, file)).toBe(readTreeFile(fromScratch, file));
  });

  it("reads a CRLF checkout and writes each file back with its own line endings", () => {
    const lfRoot = developmentTree();
    const crlfRoot = developmentTree();
    const files = releaseVersionEdits(lfRoot, RELEASE).map((edit) => edit.file);

    for (const file of files)
      writeTreeFile(crlfRoot, file, readTreeFile(crlfRoot, file).replaceAll("\n", "\r\n"));

    stamp(crlfRoot, RELEASE);
    stamp(lfRoot, RELEASE);

    for (const file of files)
      expect(readTreeFile(crlfRoot, file)).toBe(
        readTreeFile(lfRoot, file).replaceAll("\n", "\r\n"),
      );
  });

  it("replaces a version property already there", () => {
    const root = developmentTree();

    writeTreeFile(root, "jvm/gradle.properties", "version=1.0.0\norg.gradle.caching=true\n");
    stamp(root, RELEASE);

    expect(readTreeFile(root, "jvm/gradle.properties")).toBe(
      `version=${RELEASE}\norg.gradle.caching=true\n`,
    );
  });

  it("refuses a package that is neither published nor unpublished, by name", () => {
    const root = developmentTree();

    writeTreeFile(root, "packages/tools/stray/package.json", `{ "name": "@seampact/stray" }\n`);

    expect(() => releaseVersionEdits(root, RELEASE)).toThrow(
      /packages\/tools\/stray is neither published nor/,
    );
  });

  it("refuses a range on a seampact distribution, and a lock without a member", () => {
    const ranged = developmentTree();

    writeTreeFile(
      ranged,
      "python/codegen/pyproject.toml",
      CODEGEN_PROJECT.replace("seampact-hooks==", "seampact-hooks>="),
    );

    expect(() => releaseVersionEdits(ranged, RELEASE)).toThrow(
      'python/codegen/pyproject.toml: the requirement "seampact-hooks>=0.0.0" on a seampact distribution',
    );

    const unlocked = developmentTree();

    writeTreeFile(
      unlocked,
      "python/uv.lock",
      UV_LOCK.split('\n\n[[package]]\nname = "seampact-hooks"')[0] ?? "",
    );

    expect(() => releaseVersionEdits(unlocked, RELEASE)).toThrow(
      "python/uv.lock has no editable entry for seampact-hooks",
    );
  });
});

describe("the version check", () => {
  it("names each field of a development checkout that is not at the release", () => {
    const pending = pendingVersionChanges(releaseVersionEdits(developmentTree(), RELEASE));

    expect(pending).toContain(
      `packages/core/spec/package.json: version is "0.0.0", not "${RELEASE}"`,
    );
    expect(pending).toContain(
      "packages/core/spec/package.json: a published package is still `private`",
    );
    expect(pending).not.toContain(
      "packages/tools/docs-site/package.json: a published package is still `private`",
    );
    expect(pending).toContain('.changeset/config.json: access is "restricted", not "public"');
    expect(pending).toContain(
      `packages/packs/pack-spring/pack.yaml: pack.version is "0.0.0", not "${RELEASE}"`,
    );
    expect(pending).toContain(
      `packages/runtime/server-runtime/src/version.ts: SERVER_RUNTIME_VERSION is "0.0.0", not "${RELEASE}"`,
    );
    expect(pending).toContain(
      `python/codegen/src/seampact/codegen/runtime/version.py: RUNTIME_VERSION is "0.0.0-dev", not "${RELEASE}"`,
    );
    expect(pending).toContain(
      `php/codegen/runtime/RuntimeVersion.php: RuntimeVersion::VERSION is "0.0.0-dev", not "${RELEASE}"`,
    );
    expect(pending).toContain("jvm/gradle.properties: has no `version` property");
    expect(pending).toContain(`Cargo.toml: version is "2.0.0", not "${RELEASE}"`);
    expect(pending).toContain(`Cargo.toml: seampact-ir is required at "2.0.0", not "${RELEASE}"`);
    expect(pending).toContain(
      `rust/Cargo.toml: seampact-runtime is required at "2.0.0", not "${RELEASE}"`,
    );
    expect(pending).toContain(`go/seampact/version.go: Version is "2.0.0", not "${RELEASE}"`);
    expect(pending).toContain(`Cargo.lock: xtask is locked at "2.0.0", not "${RELEASE}"`);
    expect(pending).toContain(
      `rust/Cargo.lock: seampact-runtime is locked at "2.0.0", not "${RELEASE}"`,
    );
    expect(pending).toContain(
      `scripts/consumers/targets/spring-boot/maven/pom.xml: seampact.version is "0.0.0", not "${RELEASE}"`,
    );
    expect(pending).toContain(
      `python/ninja/ninja_tests/generated/reference/tasks/contract.py: the generator version is "0.0.0-dev", not "${RELEASE}"`,
    );
    expect(pending).toContain(
      `jvm/seampact-spring-runtime/src/generatedCode/generated-opt-ins/java/com/example/optins/TasksSeampactBinding.java: generatorVersion() is "0.0.0", not "${RELEASE}"`,
    );
    expect(pending).toContain(
      `python/codegen/pyproject.toml: requirement "seampact-hooks==0.0.0" does not pin ${RELEASE}`,
    );
    expect(pending).toContain(
      `python/uv.lock: seampact-hooks is locked at "0.0.0", not "${RELEASE}"`,
    );
  });

  it("fails with exit code 1 and the stamp command on a checkout not at the release", () => {
    const result = spawnSync(
      process.execPath,
      [join(HERE, "check-version.ts"), RELEASE, "--root", developmentTree()],
      {
        encoding: "utf8",
      },
    );

    expect(result.status).toBe(1);
    expect(result.stderr).toContain(`run \`node scripts/release/stamp.ts ${RELEASE}\``);
  });
});
