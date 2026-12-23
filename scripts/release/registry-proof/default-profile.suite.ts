// Runs `seampact test server` (the binary `SEAMPACT_BIN` names) with the `default` profile against one consumer built
// from the released artefacts (the Spring Boot jar, the Laravel app or the FastAPI app), served as its own consumer
// suite serves it, and writes the report. From the environment: SEAMPACT_PROOF_TARGET (`spring-boot`, `laravel` or
// `fastapi`), SEAMPACT_PROOF_APP (the jar, or the app directory), SEAMPACT_PROOF_VENV (the FastAPI app's virtual
// environment) and SEAMPACT_PROOF_REPORTS.
import { mkdirSync } from "node:fs";
import { resolve } from "node:path";
import { describeSuiteOnApp } from "../../consumers/served-app-suite.ts";
import { fastApiApp, startFastApiApp } from "../../consumers/targets/fastapi/suite/fastapi-app.ts";
import { FASTAPI_SUITE_REFUSALS } from "../../consumers/targets/fastapi/suite/suite-refusals.ts";
import { startLaravelApp } from "../../consumers/targets/laravel/suite/laravel-app.ts";
import { LARAVEL_SUITE_REFUSALS } from "../../consumers/targets/laravel/suite/suite-refusals.ts";
import {
  type RunningApp,
  startSpringApp,
} from "../../consumers/targets/spring-boot/suite/spring-app.ts";

interface ProofTarget {
  readonly start: (app: string) => Promise<RunningApp>;
  readonly refusals: Readonly<Record<string, string>>;
}

const PROOF_TARGETS: Readonly<Record<string, ProofTarget>> = {
  "spring-boot": { start: (jar) => startSpringApp(jar), refusals: {} },
  laravel: {
    start: (appDirectory) => startLaravelApp(appDirectory),
    refusals: LARAVEL_SUITE_REFUSALS,
  },
  fastapi: {
    start: (appDirectory) =>
      startFastApiApp(fastApiApp(appDirectory, requiredEnvironment("SEAMPACT_PROOF_VENV"))),
    refusals: FASTAPI_SUITE_REFUSALS,
  },
};

function requiredEnvironment(name: string): string {
  const value = process.env[name];

  if (value === undefined || value === "") {
    throw new Error(
      `Set ${name}: the proof runs against a consumer built from the released artefacts.`,
    );
  }

  return value;
}

function proofTarget(name: string): ProofTarget {
  const target = PROOF_TARGETS[name];

  if (target === undefined) {
    throw new Error(
      `SEAMPACT_PROOF_TARGET is '${name}': use one of ${Object.keys(PROOF_TARGETS).join(", ")}.`,
    );
  }

  return target;
}

const targetName = requiredEnvironment("SEAMPACT_PROOF_TARGET");
const target = proofTarget(targetName);
// Absolute, since the command runs in the report directory.
const app = resolve(requiredEnvironment("SEAMPACT_PROOF_APP"));
const reportDirectory = resolve(requiredEnvironment("SEAMPACT_PROOF_REPORTS"));

mkdirSync(reportDirectory, { recursive: true });

await describeSuiteOnApp(
  () => target.start(app),
  (baseUrl) => ({
    target: targetName,
    profiles: ["default"],
    expectations: { refusals: target.refusals },
    directory: reportDirectory,
    reportDirectory,
    server: { baseUrl },
  }),
);
