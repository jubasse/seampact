// The conformance of `seampact/laravel-spatie` on a generated Laravel server (CHK-097): the permission team is the
// channel of the route, so a grant in one channel answers that channel only, a user object asked in several teams in
// one process keeps no stale relation, a refused right answers its first declared code, and a restricted field is
// present only where the field's right is granted. The app directory comes from SEAMPACT_LARAVEL_SPATIE_APP.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { afterAll, beforeAll, expect, test } from "vitest";
import { type RunningApp, startLaravelApp } from "../../laravel/suite/laravel-app.ts";

const SUITE_TIMEOUT_MS = 120_000;
const FORBIDDEN_CODE = "api.forbidden";
const CHANNEL_WITH_GRANTS = "10000000-0000-4000-8000-000000000001";
const CHANNEL_WITHOUT_GRANTS = "10000000-0000-4000-8000-000000000002";
const OTHER_CHANNEL_WITH_UPDATE = "10000000-0000-4000-8000-000000000003";
const TASK_ID = "20000000-0000-4000-8000-000000000001";
const SEED_PATH = "/__seampact/spatie/seed";

const appDirectory = process.env.SEAMPACT_LARAVEL_SPATIE_APP;

if (appDirectory === undefined || appDirectory === "") {
  throw new Error(
    "Set SEAMPACT_LARAVEL_SPATIE_APP: the adapter runs against the assembled consumer (see the README).",
  );
}

const credentials: { userToken: string; userId: string; throttledUserToken: string } = JSON.parse(
  readFileSync(join(import.meta.dirname, "../../spring-boot/credentials.json"), "utf8"),
);

interface Grant {
  readonly user: string;
  readonly permission: string;
  readonly team: string;
}

let running: RunningApp | undefined;

beforeAll(async () => {
  running = await startLaravelApp(appDirectory, { SEAMPACT_SPATIE_ADAPTER: "on" });
}, SUITE_TIMEOUT_MS);

afterAll(async () => {
  await running?.close();
});

function url(path: string): string {
  return `${running?.baseUrl}${path}`;
}

async function seed(grants: readonly Grant[]): Promise<void> {
  const response = await fetch(url(SEED_PATH), {
    method: "PUT",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({ grants }),
  });

  expect(response.status).toBe(204);
}

function grantOf(permission: string, team: string): Grant {
  return { user: credentials.userId, permission, team };
}

function signedIn(path: string, init: RequestInit = {}): Promise<Response> {
  return fetch(url(path), {
    ...init,
    headers: {
      authorization: `Bearer ${credentials.userToken}`,
      "content-type": "application/json",
      ...(init.headers as Record<string, string> | undefined),
    },
  });
}

function search(channel: string): Promise<Response> {
  return signedIn(`/v1/channels/${channel}/tasks/search`, { method: "POST", body: "{}" });
}

function update(channel: string): Promise<Response> {
  return signedIn(`/v1/channels/${channel}/tasks/${TASK_ID}`, {
    method: "PATCH",
    headers: { "idempotency-key": crypto.randomUUID() },
    body: JSON.stringify({ expectedVersion: 1, title: "Renamed" }),
  });
}

test("a read granted in one channel answers that channel and refuses another with the first declared code", async () => {
  await seed([grantOf("tasks.read", CHANNEL_WITH_GRANTS)]);

  expect((await search(CHANNEL_WITH_GRANTS)).status).toBe(200);

  const refused = await search(CHANNEL_WITHOUT_GRANTS);

  expect(refused.status).toBe(403);
  expect(await refused.json()).toMatchObject({ code: FORBIDDEN_CODE });
});

test("the update right is read in the team of the channel the route names", async () => {
  await seed([grantOf("tasks.update", OTHER_CHANNEL_WITH_UPDATE)]);

  expect((await update(OTHER_CHANNEL_WITH_UPDATE)).status).toBe(200);

  const refused = await update(CHANNEL_WITH_GRANTS);

  expect(refused.status).toBe(403);
  expect(await refused.json()).toMatchObject({ code: FORBIDDEN_CODE });
});

test("a user object asked in one team, another, then the first again keeps no stale relation", async () => {
  await seed([grantOf("tasks.update", CHANNEL_WITH_GRANTS)]);

  const probe = await fetch(
    url(
      `/__seampact/spatie/stale-relations?user=${credentials.userId}&teams=${[CHANNEL_WITH_GRANTS, CHANNEL_WITHOUT_GRANTS, CHANNEL_WITH_GRANTS].join(",")}`,
    ),
  );

  expect(await probe.json()).toEqual({ answers: [true, false, true] });
});

test("a restricted output field is present where its right is granted and absent elsewhere", async () => {
  await fetch(url("/__seampact/script"), {
    method: "PUT",
    body: JSON.stringify({
      answers: {
        "tasks.getTask": {
          status: 200,
          body: {
            taskId: TASK_ID,
            title: "Estimate the slice",
            state: "open",
            effort: 5,
            version: 1,
            createdAt: "2026-10-18T09:00:00.000Z",
          },
        },
      },
    }),
  });
  await seed([grantOf("tasks.seeEffort", CHANNEL_WITH_GRANTS)]);

  const granted = await (
    await signedIn(`/v1/channels/${CHANNEL_WITH_GRANTS}/tasks/${TASK_ID}`)
  ).json();
  const ungranted = await (
    await signedIn(`/v1/channels/${CHANNEL_WITHOUT_GRANTS}/tasks/${TASK_ID}`)
  ).json();

  expect(granted).toMatchObject({ taskId: TASK_ID, effort: 5 });
  expect(ungranted).toMatchObject({ taskId: TASK_ID });
  expect(ungranted).not.toHaveProperty("effort");
});
