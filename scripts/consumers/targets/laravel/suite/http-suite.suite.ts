// Runs `seampact test server` (the binary `SEAMPACT_BIN` names) with the `default`, `hand-written`, `pack:laravel`,
// `pack:jsonapi` and `boot` profiles against the assembled Laravel consumer (ADR 0015 "Suite profiles") served by PHP's built-in server,
// one report per profile. The app directories and the report directory come from the environment:
// SEAMPACT_LARAVEL_APP, SEAMPACT_LARAVEL_ALLOW_LISTED_APP, SEAMPACT_LARAVEL_ROUTE_CHECK_OFF_APP,
// SEAMPACT_LARAVEL_HOOK_CHECK_OFF_APP, SEAMPACT_LARAVEL_PACK_APP, SEAMPACT_LARAVEL_JSONAPI_APP and
// SEAMPACT_LARAVEL_REPORTS.
import { mkdirSync, readFileSync } from "node:fs";
import { request as httpRequest } from "node:http";
import { connect, type Socket } from "node:net";
import { join, resolve } from "node:path";
import { afterAll, beforeAll, describe, expect, test, vi } from "vitest";
import { bootAppCommand, type ConsumerBootApp } from "../../../boot-apps.ts";
import { goldenPackSuite } from "../../../golden-pack-profile.ts";
import { describeSuiteOnApp } from "../../../served-app-suite.ts";
import { describeServerSuite } from "../../../template/test/server-suite.mts";
import { type RunningApp, startLaravelApp } from "./laravel-app.ts";
import { LARAVEL_JSONAPI_SUITE_REFUSALS, LARAVEL_SUITE_REFUSALS } from "./suite-refusals.ts";

const TARGET = "laravel";
const SUITE_TIMEOUT_MS = 600_000;
const BOOT_ROUTES_CACHE = "boot-routes.php";

const app = requiredPath("SEAMPACT_LARAVEL_APP");
const bootAppDirectoryOf: Readonly<Record<ConsumerBootApp, string>> = {
  main: app,
  "allow-listed": requiredPath("SEAMPACT_LARAVEL_ALLOW_LISTED_APP"),
  "route-check-off": requiredPath("SEAMPACT_LARAVEL_ROUTE_CHECK_OFF_APP"),
  "hook-check-off": requiredPath("SEAMPACT_LARAVEL_HOOK_CHECK_OFF_APP"),
};
const packApp = requiredPath("SEAMPACT_LARAVEL_PACK_APP");
const jsonApiApp = requiredPath("SEAMPACT_LARAVEL_JSONAPI_APP");
const reportDirectory = requiredPath("SEAMPACT_LARAVEL_REPORTS");
const credentials = readCredentials();

// The boot processes write their route cache there, so it exists before any profile runs.
mkdirSync(reportDirectory, { recursive: true });

// Absolute, since the command and its apps run in the app directories.
function requiredPath(name: string): string {
  const value = process.env[name];

  if (value === undefined || value === "") {
    throw new Error(
      `Set ${name}: the http suite runs against the assembled consumer (see the README).`,
    );
  }

  return resolve(value);
}

// The user token of the credentials file the consumer's app reads.
function readCredentials(): { readonly userToken: string } {
  return JSON.parse(
    readFileSync(join(import.meta.dirname, "../../spring-boot/credentials.json"), "utf8"),
  );
}

const GENERAL_CHANNEL = "/v1/channels/10000000-0000-4000-8000-000000000001";
const TASK_PATH = `${GENERAL_CHANNEL}/tasks/20000000-0000-4000-8000-000000000001`;
const PROBLEM_JSON = "application/problem+json";
const ABOVE_BATCH_LIMIT_BYTES = 3_000_000;
// The token the user hook double answers with Laravel's AuthorizationException (UserHook::GATE_DENIED_TOKEN).
const GATE_DENIED_TOKEN = "seampact-gate-denied";
// The token it answers with Laravel's AuthenticationException (UserHook::GUARD_DENIED_TOKEN).
const GUARD_DENIED_TOKEN = "seampact-guard-denied";
// The header the sample app's NativeLayers middleware reads (NativeLayers::HEADER).
const NATIVE_LAYER_HEADER = "x-suite-native-layer";

async function problemCode(response: Response): Promise<unknown> {
  const body: unknown = await response.json();

  return typeof body === "object" && body !== null && "code" in body ? body.code : undefined;
}

// What the shared cases do not reach: a CORS preflight, the order of the body limit and the media type, and the
// boundary's own failures under `responses: warn`.
describe("boundary edges of the Laravel runtime", () => {
  let running: RunningApp | undefined;

  beforeAll(async () => {
    running = await startLaravelApp(app);
  }, SUITE_TIMEOUT_MS);

  afterAll(async () => {
    await running?.close();
  });

  test("Laravel's dump() of a credential prints it redacted", async () => {
    const response = await fetch(`${running?.baseUrl}/__seampact/dumped-credential`);
    const dumped = await response.text();

    expect(response.status).toBe(200);
    expect(dumped).toContain("[redacted]");
    expect(dumped).not.toContain(credentials.userToken);
  });

  test("a CORS preflight on a contract path is left to HandleCors", async () => {
    const response = await fetch(`${running?.baseUrl}/v1/health`, {
      method: "OPTIONS",
      headers: { origin: "https://front.example", "access-control-request-method": "GET" },
    });

    expect(response.status).toBe(204);
    expect(response.headers.get("access-control-allow-origin")).toBe("*");
  });

  test("a body above the limit answers 413 whatever its media type", async () => {
    const response = await fetch(`${running?.baseUrl}${GENERAL_CHANNEL}/tasks/batch`, {
      method: "POST",
      headers: { authorization: `Bearer ${credentials.userToken}`, "content-type": "text/plain" },
      body: "x".repeat(ABOVE_BATCH_LIMIT_BYTES),
    });

    expect(response.status).toBe(413);
  });
});

describe("an AuthorizationException in an authenticate hook", () => {
  let running: RunningApp | undefined;

  beforeAll(async () => {
    running = await startLaravelApp(app);
  }, SUITE_TIMEOUT_MS);

  afterAll(async () => {
    await running?.close();
  });

  // The core operations declare no 403, so the reply is the api's 500 either way; the log names the role it kept.
  test("keeps the forbidden role", async () => {
    await fetch(`${running?.baseUrl}/__seampact/script`, { method: "PUT", body: "{}" });
    await fetch(`${running?.baseUrl}${TASK_PATH}`, {
      headers: { authorization: `Bearer ${GATE_DENIED_TOKEN}` },
    });

    const logged = await fetch(`${running?.baseUrl}/__seampact/log-lines`);
    const { lines } = (await logged.json()) as { lines: string[] };

    expect(lines.some((line) => line.includes("the role 'forbidden'"))).toBe(true);
  });
});

describe("an AuthenticationException in an authenticate hook", () => {
  let running: RunningApp | undefined;

  beforeAll(async () => {
    running = await startLaravelApp(app);
  }, SUITE_TIMEOUT_MS);

  afterAll(async () => {
    await running?.close();
  });

  for (const accept of ["application/json", "text/html"]) {
    test(`answers the unauthenticated role to Accept: ${accept}`, async () => {
      const response = await fetch(`${running?.baseUrl}${TASK_PATH}`, {
        headers: { authorization: `Bearer ${GUARD_DENIED_TOKEN}`, accept },
        redirect: "manual",
      });

      expect(response.status).toBe(401);
      expect(response.headers.get("content-type")).toContain(PROBLEM_JSON);
      expect(await problemCode(response)).toBe("api.unauthenticated");
    });
  }
});

// The sample app puts its NativeLayers middleware on the tasks api's identity routes only
// (`seampact.tasks.middleware.identity`); a header picks the layer it runs. The caller signs in with the session
// cookie, so Sanctum's guard reads no bearer token and needs no database.
describe("Laravel's native layers on identity routes", () => {
  let running: RunningApp | undefined;

  beforeAll(async () => {
    running = await startLaravelApp(app);
    await fetch(`${running?.baseUrl}/__seampact/script`, { method: "PUT", body: "{}" });
  }, SUITE_TIMEOUT_MS);

  afterAll(async () => {
    await running?.close();
  });

  function signedIn(path: string, layer: string, accept = "application/json"): Promise<Response> {
    return fetch(`${running?.baseUrl}${path}`, {
      headers: {
        cookie: `__Host-session=${credentials.userToken}`,
        [NATIVE_LAYER_HEADER]: layer,
        accept,
      },
      redirect: "manual",
    });
  }

  function createTaskThrough(layer: string): Promise<Response> {
    return fetch(`${running?.baseUrl}${GENERAL_CHANNEL}/tasks`, {
      method: "POST",
      headers: {
        authorization: `Bearer ${credentials.userToken}`,
        "content-type": "application/json",
        "idempotency-key": crypto.randomUUID(),
        [NATIVE_LAYER_HEADER]: layer,
      },
      body: JSON.stringify({ title: "Throttled" }),
    });
  }

  test("auth:sanctum without a login route answers the unauthenticated role to a browser", async () => {
    const response = await signedIn(TASK_PATH, "sanctum", "text/html");

    expect(response.status).toBe(401);
    expect(response.headers.get("content-type")).toContain(PROBLEM_JSON);
    expect(await problemCode(response)).toBe("api.unauthenticated");
  });

  test("abort(401) from an app middleware answers the unauthenticated role", async () => {
    const response = await signedIn(TASK_PATH, "abort-401");

    expect(response.status).toBe(401);
    expect(await problemCode(response)).toBe("api.unauthenticated");
  });

  // getTask declares no 403, so the reply is the api's 500; the log names the role the abort took.
  test("abort(403) from an app middleware takes the forbidden role", async () => {
    await signedIn(TASK_PATH, "abort-403");

    const logged = await fetch(`${running?.baseUrl}/__seampact/log-lines`);
    const { lines } = (await logged.json()) as { lines: string[] };

    expect(lines.some((line) => line.includes("the role 'forbidden'"))).toBe(true);
  });

  // createTask declares api.rate_limited, whose required retryAfterMs only a Retry-After header gives.
  test("Laravel's throttle refusal answers the rate-limited code with the delay of its Retry-After", async () => {
    const response = await createTaskThrough("throttle-30");

    expect(response.status).toBe(429);
    expect(response.headers.get("retry-after")).toBe("30");
    expect(await response.json()).toMatchObject({ code: "api.rate_limited", retryAfterMs: 30_000 });
  });

  test("abort(429) without a Retry-After answers the api's 500 on a rate-limited code with required params", async () => {
    const response = await createTaskThrough("abort-429");

    expect(response.status).toBe(500);
  });

  test("a public route does not carry the identity routes' middleware", async () => {
    const response = await signedIn("/v1/health", "abort-403");

    expect(response.status).toBe(200);
  });

  test("Sanctum's CSRF cookie route is served beside the contract routes", async () => {
    const response = await fetch(`${running?.baseUrl}/sanctum/csrf-cookie`);

    expect(response.status).toBe(204);
  });
});

// A process that accepted a connection and then holds the request of another one would leave the first without an
// answer until the hold ends, and a second write with the same key would read the stored reply in place of the 409.
describe("a write held in its handler", () => {
  const OPENED_CONNECTIONS = 12;
  const CREATE_TASK_HOLD = { hook: "hold", operation: "tasks.createTask" };
  let running: RunningApp | undefined;

  beforeAll(async () => {
    running = await startLaravelApp(app);
  }, SUITE_TIMEOUT_MS);

  afterAll(async () => {
    await running?.close();
  });

  function loadScript(script: object): Promise<Response> {
    return fetch(`${running?.baseUrl}/__seampact/script`, {
      method: "PUT",
      body: JSON.stringify(script),
    });
  }

  async function openedConnection(): Promise<Socket> {
    const socket = connect(Number(new URL(running?.baseUrl ?? "").port), "127.0.0.1");

    await new Promise((resolve, reject) => {
      socket.once("connect", resolve);
      socket.once("error", reject);
    });

    return socket;
  }

  function createTaskOn(socket: Socket, idempotencyKey: string): Promise<number | undefined> {
    return new Promise((resolve, reject) => {
      const sent = httpRequest(
        `${running?.baseUrl}${GENERAL_CHANNEL}/tasks`,
        {
          method: "POST",
          createConnection: () => socket,
          headers: {
            authorization: `Bearer ${credentials.userToken}`,
            "content-type": "application/json",
            "idempotency-key": idempotencyKey,
          },
        },
        (response) => {
          response.resume();
          response.once("end", () => resolve(response.statusCode));
        },
      );

      sent.once("error", reject);
      sent.end(JSON.stringify({ title: "Running" }));
    });
  }

  test("answers 409 on every connection opened before it", async () => {
    await loadScript({ holds: [CREATE_TASK_HOLD.operation] });

    const [firstConnection, ...laterConnections] = await Promise.all(
      Array.from({ length: OPENED_CONNECTIONS }, openedConnection),
    );

    if (firstConnection === undefined) throw new Error("no connection was opened");

    const idempotencyKey = crypto.randomUUID();
    const first = createTaskOn(firstConnection, idempotencyKey);

    await vi.waitFor(async () => {
      const recorded = await fetch(`${running?.baseUrl}/__seampact/hook-calls`);

      expect(await recorded.json()).toMatchObject({
        calls: expect.arrayContaining([CREATE_TASK_HOLD]),
      });
    });

    const later = await Promise.all(
      laterConnections.map((connection) => createTaskOn(connection, idempotencyKey)),
    );

    await loadScript({});

    expect(later).toEqual(laterConnections.map(() => 409));
    expect(await first).toBe(201);
  });
});

describe("a missing hook under responses: warn", () => {
  let running: RunningApp | undefined;

  beforeAll(async () => {
    running = await startLaravelApp(app, {
      SEAMPACT_SUITE_BOOT_VARIANT: "missing-authenticate-hook",
      SEAMPACT_SUITE_RESPONSES: "warn",
    });
  }, SUITE_TIMEOUT_MS);

  afterAll(async () => {
    await running?.close();
  });

  test("answers the api's 500, never the framework's error page", async () => {
    const response = await fetch(`${running?.baseUrl}${TASK_PATH}`, {
      headers: { authorization: `Bearer ${credentials.userToken}` },
    });

    expect(response.status).toBe(500);
    expect(response.headers.get("content-type")).toContain(PROBLEM_JSON);
    expect(await problemCode(response)).toBe("api.internal");
  });
});

describe("a handler exception under responses: warn with APP_DEBUG on", () => {
  let running: RunningApp | undefined;

  beforeAll(async () => {
    running = await startLaravelApp(app, {
      SEAMPACT_SUITE_RESPONSES: "warn",
      SEAMPACT_SUITE_APP_DEBUG: "true",
    });
  }, SUITE_TIMEOUT_MS);

  afterAll(async () => {
    await running?.close();
  });

  test("shows Laravel's error page with the exception, as debug mode does off a contract route", async () => {
    const script = await fetch(`${running?.baseUrl}/__seampact/script`, {
      method: "PUT",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        answers: { "tasks.getChannel": { throws: "the channel store is down" } },
      }),
    });

    expect(script.status).toBe(204);

    const response = await fetch(`${running?.baseUrl}${GENERAL_CHANNEL}`, {
      headers: { authorization: `Bearer ${credentials.userToken}` },
    });

    expect(response.status).toBe(500);
    expect(response.headers.get("content-type")).not.toContain(PROBLEM_JSON);
    expect(await response.text()).toContain("the channel store is down");
  });
});

const consumerSuite = {
  target: TARGET,
  expectations: { refusals: LARAVEL_SUITE_REFUSALS },
  reportDirectory,
};

await describeSuiteOnApp(
  () => startLaravelApp(app),
  (baseUrl) => ({
    ...consumerSuite,
    profiles: ["default", "hand-written"],
    directory: app,
    server: { baseUrl },
  }),
);

// The pack-laravel app serves the reference contract with `@seampact/pack-laravel` applied, its paged lists answered by
// Laravel's paginators; its profile reads the default cases through the pack's format and paging style, then runs the
// pack's own cases.
await describeSuiteOnApp(
  () => startLaravelApp(packApp),
  (baseUrl) => ({ ...consumerSuite, directory: packApp, ...goldenPackSuite("laravel", baseUrl) }),
);

// The pack-jsonapi app serves the reference contract with `@seampact/pack-jsonapi` applied, the contract of
// `../pack-jsonapi/contract`; its profile reads the default cases through the pack's format and paging style, then runs
// the pack's own cases.
await describeSuiteOnApp(
  () => startLaravelApp(jsonApiApp),
  (baseUrl) => ({
    ...consumerSuite,
    directory: jsonApiApp,
    profiles: ["pack:jsonapi"],
    server: { baseUrl, apis: ["tasks", "tasksService"] },
    expectations: { refusals: LARAVEL_JSONAPI_SUITE_REFUSALS },
    contractDirectory: join(import.meta.dirname, "../pack-jsonapi/contract"),
  }),
);

// A boot is `route:cache`, which boots a fresh app and runs the boot check as an HTTP boot without a route cache
// does; its cache goes to a file of its own, so the served app keeps its cache.
await describeServerSuite({
  ...consumerSuite,
  profiles: ["boot"],
  directory: app,
  appCommand: bootAppCommand(
    bootAppDirectoryOf,
    'cd "$app" && APP_ROUTES_CACHE="$1" php artisan route:cache && echo "seampact-suite: started"',
    join(reportDirectory, BOOT_ROUTES_CACHE),
  ),
});
