import { setupServer } from "msw/node";
import { afterAll, afterEach, beforeAll, expect, test } from "vitest";
import { operationMocks } from "../../../../crates/gen-msw/runtime/mock-runtime.js";
import { payloadPlan, type TaskOutput } from "./payload-mock-plan.test-support.js";

const CONFIG = { baseUrl: "http://api.test" };
const server = setupServer();

beforeAll(() => server.listen({ onUnhandledRequest: "error" }));
afterEach(() => server.resetHandlers());
afterAll(() => server.close());

test("an override of a template route passes a request for its more specific sibling through", async () => {
  const search = operationMocks<TaskOutput, never>(
    CONFIG,
    payloadPlan("searchTasks", "/v1/tasks/search", "/v1/tasks/search", {
      example: { name: "found", status: 200, value: "search answer" },
    }),
    {},
  );
  const getTask = operationMocks<TaskOutput, never>(
    CONFIG,
    payloadPlan("getTask", "/v1/tasks/{taskId}", "/v1/tasks/:taskId", {
      shadowedBy: ["/v1/tasks/search"],
    }),
    {},
  );

  server.use(search.handler);
  server.use(getTask.reply(200, "override"));

  const searched = await fetch("http://api.test/v1/tasks/search");
  const read = await fetch("http://api.test/v1/tasks/t1");

  expect([await searched.json(), await read.json()]).toEqual(["search answer", "override"]);
});

test("a retry header in seconds rounds the milliseconds param up, as the server runtime writes it", async () => {
  const rateLimited = {
    status: 429,
    media: "application/problem+json",
    body: { code: "api.rate_limited" },
    mergeParams: true,
    noStore: true,
  };
  const plan = payloadPlan("getTask", "/v1/tasks/{taskId}", "/v1/tasks/:taskId", {
    errors: {
      "api.rate_limited": {
        retryHeader: { name: "Retry-After", param: "retryAfterMs", unit: "s" },
      },
    },
  });
  const mocks = operationMocks<
    TaskOutput,
    { status: 429; code: "api.rate_limited"; params: { retryAfterMs: number } }
  >(CONFIG, plan, { bare: { "api.rate_limited": rateLimited } });

  server.use(mocks.error("api.rate_limited", { retryAfterMs: 1500 }));

  const answer = await fetch("http://api.test/v1/tasks/t1");

  expect([
    answer.status,
    answer.headers.get("retry-after"),
    answer.headers.get("cache-control"),
  ]).toEqual([429, "2", "no-store"]);
});
