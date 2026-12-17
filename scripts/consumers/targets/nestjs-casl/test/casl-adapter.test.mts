// The conformance of `@seampact/nestjs-casl` on a generated NestJS server: a right the ability refuses answers the
// right's first declared code, the update right reads the record a loader loaded, and a restricted output field is
// absent for a caller whose ability refuses it.
import { randomUUID } from "node:crypto";
import { afterAll, beforeAll, expect, test } from "vitest";
import {
  CHANNEL_ID,
  OTHER_TASK_ID,
  OWN_TASK_ID,
  type RunningCaslServer,
  startCaslServer,
} from "./casl-app.mjs";
import { bearer, THROTTLED_USER_TOKEN, USER_TOKEN } from "./credentials.mjs";

let server: RunningCaslServer;

beforeAll(async () => {
  server = await startCaslServer();
});

afterAll(async () => {
  await server.close();
});

const TASKS_PATH = `/v1/channels/${CHANNEL_ID}/tasks`;
const FORBIDDEN_CODE = "api.forbidden";

type RequestOptions = Omit<RequestInit, "headers"> & { readonly headers?: Record<string, string> };

function request(path: string, token: string, init: RequestOptions = {}): Promise<Response> {
  return fetch(`${server.baseUrl}${path}`, {
    ...init,
    headers: { authorization: bearer(token), "content-type": "application/json", ...init.headers },
  });
}

test("a right the ability grants is allowed and one it refuses answers the first declared code", async () => {
  const search = (token: string): Promise<Response> =>
    request(`${TASKS_PATH}/search`, token, { method: "POST", body: "{}" });

  expect((await search(USER_TOKEN)).status).toBe(200);

  const refused = await search(THROTTLED_USER_TOKEN);

  expect(refused.status).toBe(403);
  expect(await refused.json()).toMatchObject({ code: FORBIDDEN_CODE });
});

test("the update right is decided on the record the loader loaded", async () => {
  const update = (taskId: string): Promise<Response> =>
    request(`${TASKS_PATH}/${taskId}`, USER_TOKEN, {
      method: "PATCH",
      headers: { "idempotency-key": randomUUID() },
      body: JSON.stringify({ expectedVersion: 1, title: "Renamed" }),
    });

  expect((await update(OWN_TASK_ID)).status).toBe(200);

  const refused = await update(OTHER_TASK_ID);

  expect(refused.status).toBe(403);
  expect(await refused.json()).toMatchObject({ code: FORBIDDEN_CODE });
});

test("a restricted output field is present for the task the ability allows and absent for another", async () => {
  const own = await (await request(`${TASKS_PATH}/${OWN_TASK_ID}`, USER_TOKEN)).json();
  const other = await (await request(`${TASKS_PATH}/${OTHER_TASK_ID}`, USER_TOKEN)).json();

  expect(own).toMatchObject({ taskId: OWN_TASK_ID, effort: 5 });
  expect(other).toMatchObject({ taskId: OTHER_TASK_ID });
  expect(other).not.toHaveProperty("effort");
});
