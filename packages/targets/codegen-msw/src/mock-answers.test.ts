import { readGoldenIr } from "@seampact/codegen-core/node-server/test-support";
import { expect, test } from "vitest";
import { mockPathOf } from "./mock-path.js";
import { defaultExampleOf } from "./mock-plan.js";

test("a contract path becomes an MSW path with its params named", () => {
  expect(mockPathOf("/v1/channels/{channelId}/tasks/{taskId}")).toBe(
    "/v1/channels/:channelId/tasks/:taskId",
  );
});

test("the example rule takes a success example only, never a request or an error example", () => {
  const ir = readGoldenIr("tasks");
  const searchTasks = ir.operations.find((operation) => operation.id === "searchTasks");

  if (searchTasks === undefined) throw new Error("the reference contract has no searchTasks");

  expect(defaultExampleOf(searchTasks)?.name).toBe("firstPage");
  expect(
    defaultExampleOf({
      ...searchTasks,
      examples: {
        asked: { request: true, value: {} },
        refused: { error: "api.not_found", value: {} },
      },
    }),
  ).toBeUndefined();
});
