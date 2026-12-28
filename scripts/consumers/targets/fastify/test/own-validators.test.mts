// The validators a Fastify server generates for itself when no validators target is linked.
import { describe, expect, test } from "vitest";
import { CreateTaskInputSchema } from "../generated/server-own-validators/tasks/validators/operations/input.js";

describe("a server without a validators link", () => {
  test("one Ajv validator checks the whole request and reports every issue", async () => {
    const result = await CreateTaskInputSchema["~standard"].validate({
      path: { channelId: "not-a-uuid" },
      query: {},
      headers: {},
      body: { title: "x".repeat(201) },
    });

    expect(result).toMatchObject({
      issues: expect.arrayContaining([
        expect.objectContaining({ path: ["path", "channelId"] }),
        expect.objectContaining({ path: ["body", "title"] }),
      ]),
    });
  });
});
