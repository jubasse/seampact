import type { RequirementRequest } from "@seampact/hooks";
import { describe, expect, test } from "vitest";
import { authorizeRequest, type CheckState } from "./access-checks.js";
import { resolvedHooks } from "./boundary-hooks.js";
import type { ContractApi, ContractRoute } from "./contract-route.js";
import { type RecordLoaders, recordLoadersProblems } from "./record-loaders.js";

// A loader registered for a resource hands the decider the loaded record as `subject.record` (ADR 0012 section 01).

const FORBIDDEN_CODE = "api.forbidden";
const INTERNAL_CODE = "api.internal";

const ERRORS = {
  [FORBIDDEN_CODE]: { code: FORBIDDEN_CODE, status: 403, nature: "forbidden", roles: [] },
  [INTERNAL_CODE]: {
    code: INTERNAL_CODE,
    status: 500,
    nature: "internal",
    roles: ["undeclaredStatus"],
  },
  "api.unauthenticated": {
    code: "api.unauthenticated",
    status: 401,
    nature: "unauthenticated",
    roles: ["unauthenticated"],
  },
};

const PASS_THROUGH = { "~standard": { validate: (value: unknown) => ({ value }) } };

function stateFor(requests: RequirementRequest[], loaders?: RecordLoaders): CheckState {
  const route: unknown = {
    id: "updateTask",
    method: "patch",
    path: "/tasks",
    safe: false,
    errors: ERRORS,
    access: {
      kind: "identity",
      identity: "user",
      anonymousAllowed: false,
      credentials: [{ scheme: "bearer", in: "bearer" }],
      principalValidator: PASS_THROUGH,
    },
    requires: [
      {
        kind: "right",
        name: "tasks.update",
        subject: { type: "Task", source: { in: "principal", name: "taskId" } },
        errors: [FORBIDDEN_CODE],
      },
    ],
    scopes: [],
    params: { path: [], query: [], headers: [] },
    validator: PASS_THROUGH,
  };
  const api: unknown = { id: "tasks" };

  return {
    api: api as ContractApi,
    route: route as ContractRoute,
    request: {
      method: "PATCH",
      path: "/tasks",
      rawQuery: "",
      headers: { authorization: "Bearer token" },
      body: undefined,
    },
    pathParams: {},
    hooks: resolvedHooks({
      authenticate: {
        user: { authenticate: () => ({ principal: { id: "u1", taskId: "t1" } }) },
      },
      deciders: [
        {
          names: "all",
          decider: {
            decide: (request) => {
              requests.push(request);

              return { allow: true };
            },
          },
        },
      ],
    }),
    isFrameworkDenial: () => false,
    fixes: { rawBody: "", bodySize: "" },
    ...(loaders === undefined ? {} : { loaders }),
  };
}

describe("record loaders", () => {
  test("the decider receives the loaded record of the subject", async () => {
    const requests: RequirementRequest[] = [];
    const state = stateFor(requests, {
      Task: (id, context) => ({ id, ownerId: (context.principal as { id: string }).id }),
    });

    await authorizeRequest(state);

    expect(requests[0]?.subject).toEqual({
      type: "Task",
      id: "t1",
      record: { id: "t1", ownerId: "u1" },
    });
  });

  test("a resource without a loader is checked with its id only", async () => {
    const requests: RequirementRequest[] = [];

    await authorizeRequest(stateFor(requests, { Project: () => ({}) }));

    expect(requests[0]?.subject).toEqual({ type: "Task", id: "t1" });
  });

  test("a loader that finds nothing leaves the id alone", async () => {
    const requests: RequirementRequest[] = [];

    await authorizeRequest(stateFor(requests, { Task: () => undefined }));

    expect(requests[0]?.subject).toEqual({ type: "Task", id: "t1" });
  });

  test("a loader that throws answers the 500 code", async () => {
    const requests: RequirementRequest[] = [];
    const failure = new Error("the store is down");
    const refusal: unknown = await authorizeRequest(
      stateFor(requests, {
        Task: () => {
          throw failure;
        },
      }),
    ).catch((error: unknown) => error);

    expect(refusal).toMatchObject({ code: INTERNAL_CODE, unexpectedCause: failure });
    expect(requests).toEqual([]);
  });
});

describe("recordLoadersProblems", () => {
  test("accepts no option and an object of functions", () => {
    expect(recordLoadersProblems(undefined)).toEqual([]);
    expect(recordLoadersProblems({ Task: () => undefined })).toEqual([]);
  });

  test("names a loader that is no function, and an option that is no object", () => {
    expect(recordLoadersProblems({ Task: "x" })[0]?.problem).toBe(
      "the loader of 'Task' is not a function",
    );
    expect(recordLoadersProblems([])[0]?.problem).toBe("'loaders' is not an object");
  });
});
