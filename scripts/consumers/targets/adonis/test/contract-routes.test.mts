// What an AdonisJS app sees of the contract routes: their names, the refusals its server middleware throws before
// routing, and a controller no request reaches when the route middleware refuses it.
import { randomUUID } from "node:crypto";
import type { Router } from "@adonisjs/core/http";
import { afterAll, beforeAll, beforeEach, describe, expect, test, vi } from "vitest";
import { loadScriptReply } from "../src/suite-control.mjs";
import { USER_TOKEN } from "./credentials.mjs";
import { type RunningServer, startServer } from "./server.mjs";

const CHANNEL = "11111111-1111-4111-8111-111111111111";
const TASK = "44444444-4444-4444-8444-444444444444";
const TASKS_PATH = `/v1/channels/${CHANNEL}/tasks`;
const PURGE_PATH = `${TASKS_PATH}/${TASK}/purge`;

let server: RunningServer;
let routeNames: string[];
let routeNamesByAccess: Readonly<Record<string, readonly string[]>>;

async function post(path: string, body: unknown, headers: Record<string, string> = {}) {
  const response = await fetch(`${server.baseUrl}${path}`, {
    method: "POST",
    headers: {
      authorization: `Bearer ${USER_TOKEN}`,
      "content-type": "application/json",
      "idempotency-key": randomUUID(),
      ...headers,
    },
    body: JSON.stringify(body),
  });
  const text = await response.text();

  return { status: response.status, body: text === "" ? undefined : JSON.parse(text) };
}

beforeAll(async () => {
  server = await startServer();

  // The router and the generated module read the app service, so they load once the app exists.
  const router: Router = (await import("@adonisjs/core/services/router")).default;
  const generated = await import("../generated/server/tasks/index.js");

  routeNames = Object.values(router.toJSON())
    .flat()
    .map((route) => route.name ?? "");
  routeNamesByAccess = generated.ROUTE_NAMES_BY_ACCESS;
});

beforeEach(() => {
  loadScriptReply({});
});

afterAll(async () => {
  await server.close();
});

describe("contract routes in an AdonisJS app", () => {
  test("routes are named <api>.<operation>, listed by access kind", () => {
    expect(routeNamesByAccess).toMatchObject({
      public: ["tasks.health"],
      signed: ["tasks.payments"],
    });
    expect(routeNamesByAccess.identity).toContain("tasks.createTask");
    expect(routeNames).toEqual(expect.arrayContaining(Object.values(routeNamesByAccess).flat()));
  });

  test.each([
    ["csrf", 403, "api.csrf_invalid"],
    ["auth", 401, "api.unauthenticated"],
  ])(
    "a %s refusal of server middleware is rendered by the pre-routing helper",
    async (refusal, status, code) => {
      const reply = await post(TASKS_PATH, { title: "Plan" }, { "x-test-refusal": refusal });

      expect(reply).toMatchObject({ status, body: { code } });
    },
  );

  test("steps 6 to 8 run in the route middleware: a refusal at any of them never reaches the controller", async () => {
    const { TasksController } = await import("../src/controllers.mjs");
    const purgeTask = vi.spyOn(TasksController.prototype, "purgeTask");

    const invalid = await post(PURGE_PATH, { reauthToken: 5 });

    expect(invalid.status).toBe(400);

    loadScriptReply({
      decisions: [{ name: "recentAuth", deny: { code: "api.reauthentication_required" } }],
    });

    const denied = await post(PURGE_PATH, { reauthToken: "token" });

    expect(denied).toMatchObject({ status: 401, body: { code: "api.reauthentication_required" } });
    expect(purgeTask).not.toHaveBeenCalled();

    loadScriptReply({ answers: { "tasks.purgeTask": { status: 204 } } });

    expect((await post(PURGE_PATH, { reauthToken: "token" })).status).toBe(204);
    expect(purgeTask).toHaveBeenCalledOnce();
  });
});
