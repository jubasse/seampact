// Runs `seampact test server` (the binary `SEAMPACT_BIN` names) with the `default`, `hand-written`, `pack:laravel` and
// `boot` profiles against an assembled Python consumer (ADR 0015 "Suite profiles"), one report per profile. The app
// directories, the virtual environment they run in and the report directory come from the environment, `<prefix>_APP`, `<prefix>_ALLOW_LISTED_APP`,
// `<prefix>_ROUTE_CHECK_OFF_APP`, `<prefix>_HOOK_CHECK_OFF_APP`, `<prefix>_PACK_APP`, `<prefix>_VENV` and
// `<prefix>_REPORTS`; the target gives how its app is served and booted.
import { connect } from "node:net";
import { resolve } from "node:path";
import { afterAll, beforeAll, describe, expect, test } from "vitest";
import { bootAppCommand, type ConsumerBootApp } from "../boot-apps.ts";
import { goldenPackSuite } from "../golden-pack-profile.ts";
import { describeServerSuite, type ServerSuite } from "../template/test/server-suite.mts";
import { type PythonApp, pythonOf, type RunningApp } from "./python-app.ts";

/** What a Python target's suite run needs: its app, how it is served, and how one boot case starts it. */
export interface PythonSuiteTarget {
  readonly target: string;
  /** The environment prefix of the app directories, the virtual environment and the reports. */
  readonly environmentPrefix: string;
  readonly appOf: (appDirectory: string, venv: string) => PythonApp;
  readonly start: (app: PythonApp) => Promise<RunningApp>;
  /** The arguments to the venv's python that start the app once for a boot case, run in the app directory. */
  readonly bootArguments: readonly string[];
  readonly refusals: Readonly<Record<string, string>>;
}

const SUITE_TIMEOUT_MS = 600_000;

function requiredEnvironment(name: string): string {
  const value = process.env[name];

  if (value === undefined || value === "") {
    throw new Error(
      `Set ${name}: the http suite runs against the assembled consumer (see the README).`,
    );
  }

  return value;
}

/** Sends [requestHead] as written on a raw socket and gives the status line of the reply. */
function rawStatusLine(baseUrl: string, requestHead: string): Promise<string> {
  const { hostname, port } = new URL(baseUrl);

  return new Promise((resolve, reject) => {
    const socket = connect(Number(port), hostname, () => socket.write(requestHead));
    let received = "";

    socket.on("data", (chunk: Buffer) => {
      received += chunk.toString("latin1");

      const lineEnd = received.indexOf("\r\n");

      if (lineEnd === -1) return;

      socket.destroy();
      resolve(received.slice(0, lineEnd));
    });
    socket.on("error", reject);
  });
}

export async function describePythonHttpSuite(suiteTarget: PythonSuiteTarget): Promise<void> {
  const { target, environmentPrefix, refusals } = suiteTarget;
  // Absolute, since the command and its apps run in the app directories.
  const pathOf = (name: string) => resolve(requiredEnvironment(`${environmentPrefix}_${name}`));
  const venv = pathOf("VENV");
  const app = suiteTarget.appOf(pathOf("APP"), venv);
  const bootAppDirectoryOf: Readonly<Record<ConsumerBootApp, string>> = {
    main: app.appDirectory,
    "allow-listed": pathOf("ALLOW_LISTED_APP"),
    "route-check-off": pathOf("ROUTE_CHECK_OFF_APP"),
    "hook-check-off": pathOf("HOOK_CHECK_OFF_APP"),
  };
  const packApp = suiteTarget.appOf(pathOf("PACK_APP"), venv);
  const consumerSuite = {
    target,
    expectations: { refusals },
    reportDirectory: pathOf("REPORTS"),
  };

  async function describeOnServer(
    served: PythonApp,
    suiteOn: (baseUrl: string) => ServerSuite,
  ): Promise<void> {
    const running = await suiteTarget.start(served);

    try {
      await describeServerSuite(suiteOn(running.baseUrl));
    } finally {
      await running.close();
    }
  }

  // What the shared cases do not reach: a request target in absolute form, which the server passes with its origin.
  describe(`boundary edges of the ${target} runtime`, () => {
    let running: RunningApp | undefined;

    beforeAll(async () => {
      running = await suiteTarget.start(app);
    }, SUITE_TIMEOUT_MS);

    afterAll(async () => {
      await running?.close();
    });

    test("a contract request in absolute form reaches its operation", async () => {
      const baseUrl = running?.baseUrl ?? "";
      const host = new URL(baseUrl).host;
      const statusLine = await rawStatusLine(
        baseUrl,
        `GET ${baseUrl}/v1/health HTTP/1.1\r\nHost: ${host}\r\nConnection: close\r\n\r\n`,
      );

      expect(statusLine).toBe("HTTP/1.1 200 OK");
    });
  });

  await describeOnServer(app, (baseUrl) => ({
    ...consumerSuite,
    profiles: ["default", "hand-written"],
    directory: app.appDirectory,
    server: { baseUrl },
  }));

  // The pack-laravel app serves the reference contract with `@seampact/pack-laravel` applied; its profile reads the
  // default cases through the pack's format and paging style, then runs the pack's own cases.
  await describeOnServer(packApp, (baseUrl) => ({
    ...consumerSuite,
    directory: packApp.appDirectory,
    ...goldenPackSuite("laravel", baseUrl),
  }));

  // A boot starts the app once with the case's variant, which runs the boot check.
  await describeServerSuite({
    ...consumerSuite,
    profiles: ["boot"],
    directory: app.appDirectory,
    appCommand: bootAppCommand(
      bootAppDirectoryOf,
      'cd "$app" && exec "$@"',
      pythonOf(venv),
      ...suiteTarget.bootArguments,
    ),
  });
}
