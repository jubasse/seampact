import type { MockPlan } from "../../../../crates/gen-msw/runtime/mock-runtime.js";

export interface TaskOutput {
  status: 200;
  body: unknown;
}

/** A mock of one `get` operation answering its payload bare, at the contract `route` and MSW `path`. */
export function payloadPlan(
  operation: string,
  route: string,
  path: string,
  extra: Partial<MockPlan> = {},
): MockPlan {
  return {
    operation,
    member: operation,
    method: "get",
    route,
    path,
    shadowedBy: [],
    successes: [{ status: 200, shape: "payload", media: "application/json", payload: [] }],
    format: "bare",
    errors: {},
    ...extra,
  };
}
