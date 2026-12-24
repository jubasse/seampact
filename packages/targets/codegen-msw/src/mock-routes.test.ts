import { operationLocation, planOperation, type Refusal } from "@seampact/codegen-core";
import { readGoldenIr } from "@seampact/codegen-core/node-server/test-support";
import { setupServer } from "msw/node";
import { afterAll, afterEach, beforeAll, expect, test } from "vitest";
import { type MockPlan, operationMocks } from "../../../../crates/gen-msw/runtime/mock-runtime.js";
import {
  payloadPlan,
  type TaskOutput,
} from "../../../tools/generated-runtimes/src/payload-mock-plan.test-support.js";
import { mockPathOf } from "./mock-path.js";
import { type MockPlan as GeneratedMockPlan, mockPlanOf } from "./mock-plan.js";

const CONFIG = { baseUrl: "http://api.test" };
const server = setupServer();

beforeAll(() => server.listen({ onUnhandledRequest: "error" }));
afterEach(() => server.resetHandlers());
afterAll(() => server.close());

const MOCK_METHODS = ["get", "post", "put", "patch", "delete"] as const;

function runtimePlanOf(plan: GeneratedMockPlan): MockPlan {
  const method = MOCK_METHODS.find((known) => known === plan.method);

  if (method === undefined) throw new Error(`the plan's method '${plan.method}' is not an MSW one`);

  return { ...plan, method };
}

test("literal path text is escaped, so each handler answers its own URL and no other", async () => {
  expect(mockPathOf("/v1/channels/{channelId}/tasks:batch")).toBe(
    "/v1/channels/:channelId/tasks\\:batch",
  );

  for (const contractPath of ["/v1/tasks:batch", "/v1/tasks/(all)", "/v1/tasks/purge+all"]) {
    server.use(
      operationMocks<TaskOutput, never>(
        CONFIG,
        payloadPlan("own", contractPath, mockPathOf(contractPath)),
        {},
      ).reply(200, contractPath),
    );

    const answer = await fetch(`http://api.test${contractPath}`);

    expect([answer.status, await answer.json()]).toEqual([200, contractPath]);
  }

  const sibling = await fetch("http://api.test/v1/tasks:search").catch((error: unknown) => error);

  expect(sibling instanceof Error).toBe(true);
});

test("a paged operation's example, its item array, is answered inside the page body", async () => {
  const ir = readGoldenIr("tasks");
  const index = ir.operations.findIndex((operation) => operation.id === "listTasks");
  const listTasks = ir.operations[index];

  if (listTasks === undefined) throw new Error("the reference contract has no listTasks");

  const items = [{ taskId: "t1", title: "Write" }];
  const operation = {
    ...listTasks,
    examples: { firstPage: { status: 200, value: items } },
  };
  const location = operationLocation(index, operation.id);
  const refusals: Refusal[] = [];
  const planned = planOperation(operation, ir, location, refusals);
  const plan = mockPlanOf(operation, "listTasks", planned, ir, location, refusals);

  expect(refusals).toEqual([]);

  server.use(operationMocks<TaskOutput, never>(CONFIG, runtimePlanOf(plan), {}).handler);

  const answer = await fetch("http://api.test/v1/channels/c1/tasks");

  // The reference contract writes a page bare: the body is the item array.
  expect([answer.status, await answer.json()]).toEqual([200, items]);
});
