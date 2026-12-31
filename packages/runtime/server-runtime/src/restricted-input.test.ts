import { describe, expect, test } from "vitest";
import type { CheckState } from "./access-checks.js";
import { resolvedHooks } from "./boundary-hooks.js";
import { ContractError } from "./contract-error.js";
import type { ContractApi, ContractRoute, FieldRightEntry } from "./contract-route.js";
import { checkRestrictedInput } from "./input-checks.js";

// A restricted input field (a field right on the request schema) is refused or stripped at every place the body
// sends it: below an object, in each array item, in each map value and in each item of a list body.

const FORBIDDEN_CODE = "api.forbidden";
const INTERNAL_CODE = "api.internal";
const NOBODY = { principal: null, scopes: [] };

type Answer = () => unknown;

const deny: Answer = () => ({ deny: { code: FORBIDDEN_CODE } });
const allow: Answer = () => ({ allow: true });

function restrictedAt(pointer: string, inputPolicy: "reject" | "strip"): FieldRightEntry {
  return {
    direction: "input",
    pointer,
    right: "tasks.setEffort",
    schema: "TaskDraft",
    inputPolicy,
    errors: [FORBIDDEN_CODE],
  };
}

function stateFor(fieldRight: FieldRightEntry, answer: Answer, asked: unknown[] = []): CheckState {
  const route: unknown = {
    id: "createTask",
    method: "post",
    path: "/tasks",
    errors: {
      [FORBIDDEN_CODE]: {
        code: FORBIDDEN_CODE,
        status: 403,
        nature: "forbidden",
        roles: ["forbidden"],
        roleParams: {
          forbidden: {
            kind: "object",
            members: [{ name: "field", value: { kind: "slot", slot: "pointer", path: [] } }],
          },
        },
      },
      [INTERNAL_CODE]: {
        code: INTERNAL_CODE,
        status: 500,
        nature: "internal",
        roles: ["undeclaredStatus"],
      },
    },
    fieldRights: [fieldRight],
  };
  const api: unknown = { id: "tasks" };

  return {
    api: api as ContractApi,
    route: route as ContractRoute,
    request: { method: "POST", path: "/tasks", rawQuery: "", headers: {}, body: undefined },
    pathParams: {},
    hooks: resolvedHooks({
      deciders: [
        {
          names: "all",
          decider: {
            decide: (request) => {
              asked.push(request.purpose);

              return answer() as { allow: true };
            },
          },
        },
      ],
    }),
    isFrameworkDenial: () => false,
    fixes: { rawBody: "", bodySize: "" },
  };
}

const PLACES = [
  { place: "the top level", pointer: "/effort", body: { id: 1, effort: 3 }, stripped: { id: 1 } },
  {
    place: "an object below",
    pointer: "/plan/effort",
    body: { plan: { effort: 3, label: "a" } },
    stripped: { plan: { label: "a" } },
  },
  {
    place: "each array item",
    pointer: "/steps/*/effort",
    body: { steps: [{ label: "a" }, { label: "b", effort: 3 }, { effort: 5 }] },
    stripped: { steps: [{ label: "a" }, { label: "b" }, {}] },
  },
  {
    place: "each map value",
    pointer: "/stepsById/*/effort",
    body: { stepsById: { a: { effort: 3, label: "a" } } },
    stripped: { stepsById: { a: { label: "a" } } },
  },
  {
    place: "each item of a list body",
    pointer: "/effort",
    body: [{ label: "a", effort: 3 }],
    stripped: [{ label: "a" }],
  },
  {
    place: "a member whose name is escaped",
    pointer: "/plan/a~1b",
    body: { plan: { "a/b": 3, a: 1 } },
    stripped: { plan: { a: 1 } },
  },
];

describe.each(PLACES)("a restricted input field in $place", ({ pointer, body, stripped }) => {
  test("is refused with its pointer under the reject policy", async () => {
    const state = stateFor(restrictedAt(pointer, "reject"), deny);

    const refusal: unknown = await checkRestrictedInput(state, NOBODY, { body }).catch(
      (error: unknown) => error,
    );

    expect(refusal).toBeInstanceOf(ContractError);
    expect(refusal).toMatchObject({ code: FORBIDDEN_CODE, params: { field: pointer } });
  });

  test("is removed under the strip policy, the caller's body left as sent", async () => {
    const asked: unknown[] = [];
    const sent = structuredClone(body);
    const state = stateFor(restrictedAt(pointer, "strip"), deny, asked);

    expect(await checkRestrictedInput(state, NOBODY, { body: sent })).toEqual({ body: stripped });
    expect(sent).toEqual(body);
    expect(asked).toEqual([{ kind: "field", pointer, direction: "input" }]);
  });

  test("passes with its right", async () => {
    const state = stateFor(restrictedAt(pointer, "reject"), allow);

    expect(await checkRestrictedInput(state, NOBODY, { body })).toEqual({ body });
  });
});

describe("a restricted input field", () => {
  test("that is not sent asks for no right", async () => {
    const asked: unknown[] = [];
    const state = stateFor(restrictedAt("/steps/*/effort", "reject"), deny, asked);
    const input = { body: { steps: [{ label: "a" }] } };

    expect(await checkRestrictedInput(state, NOBODY, input)).toEqual(input);
    expect(asked).toEqual([]);
  });

  test("below the top level answers the 500 code when its decider fails, never a strip", async () => {
    const failure = new Error("the decider's backend is down");
    const state = stateFor(restrictedAt("/plan/effort", "strip"), () => {
      throw failure;
    });

    await expect(
      checkRestrictedInput(state, NOBODY, { body: { plan: { effort: 3 } } }),
    ).rejects.toMatchObject({ code: INTERNAL_CODE, unexpectedCause: failure });
  });
});
