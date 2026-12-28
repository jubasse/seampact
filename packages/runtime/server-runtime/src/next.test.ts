import { expect, test } from "vitest";
import type { ContractApi } from "./contract-route.js";
import { createNextBoundary } from "./next.js";
import { SERVER_RUNTIME_VERSION } from "./version.js";

function apiWithIdentityRoute(): ContractApi {
  const api: unknown = {
    id: "tasks",
    generatorVersion: SERVER_RUNTIME_VERSION,
    hookCheck: "error",
    routes: [
      {
        id: "listTasks",
        access: { kind: "identity", identity: "member" },
        requires: [],
        fieldRights: [],
        scopes: [],
      },
    ],
  };

  return api as ContractApi;
}

test("the Next.js route handler refuses to start with an authenticate hook missing", () => {
  const boundary = createNextBoundary(
    apiWithIdentityRoute(),
    { responses: "strict", bodyValidation: true },
    {},
  );

  expect(() => boundary.routeHandler({ hooks: {}, handlers: {} })).toThrow(
    /cannot start:\n- operation 'listTasks': no authenticate hook for the identity 'member'/,
  );
});
