import { describe, expect, test } from "vitest";
import { type AccessGrant, authorizeRequest, type CheckState } from "./access-checks.js";
import { resolvedHooks } from "./boundary-hooks.js";
import type { ContractApi, ContractRoute } from "./contract-route.js";

// A credential the authenticate hook denies on an optional-auth route: a visitor under `onRefused: anonymous`, the
// denial under `reject`. A hook that fails is never a visitor.

const UNAUTHENTICATED_CODE = "api.unauthenticated";
const CSRF_CODE = "api.csrf_invalid";
const INTERNAL_CODE = "api.internal";
const HOOK_BUG = new Error("the hook's backend is down");

const ERRORS = {
  [UNAUTHENTICATED_CODE]: {
    code: UNAUTHENTICATED_CODE,
    status: 401,
    nature: "unauthenticated",
    roles: ["unauthenticated"],
  },
  [CSRF_CODE]: { code: CSRF_CODE, status: 403, nature: "forbidden", roles: ["csrfInvalid"] },
  [INTERNAL_CODE]: {
    code: INTERNAL_CODE,
    status: 500,
    nature: "internal",
    roles: ["undeclaredStatus"],
  },
};

const VISITORS_WELCOME = { anonymousAllowed: true, onRefused: "anonymous" };
const REFUSED = { deny: { code: UNAUTHENTICATED_CODE } };

function authorized(
  accessParts: object,
  answer: () => unknown,
  headers: Readonly<Record<string, string>> = { authorization: "Bearer expired" },
): Promise<AccessGrant> {
  const route: unknown = {
    id: "greet",
    method: "post",
    path: "/greeting",
    safe: false,
    errors: ERRORS,
    access: {
      kind: "identity",
      identity: "user",
      credentials: [
        { scheme: "token", in: "bearer" },
        { scheme: "session", in: "cookie", name: "session" },
      ],
      csrfHeader: "x-csrf-token",
      principalSchema: "User",
      principalValidator: { "~standard": { validate: (value: unknown) => ({ value }) } },
      ...accessParts,
    },
    requires: [],
    scopes: [],
  };
  const api: unknown = { id: "tasks" };
  const state: CheckState = {
    api: api as ContractApi,
    route: route as ContractRoute,
    request: { method: "POST", path: "/greeting", rawQuery: "", headers, body: undefined },
    pathParams: {},
    hooks: resolvedHooks({
      authenticate: { user: { authenticate: () => answer() as { principal: unknown } } },
    }),
    isFrameworkDenial: (error) => error instanceof RangeError,
    fixes: { rawBody: "", bodySize: "" },
  };

  return authorizeRequest(state);
}

describe("a credential the authenticate hook denies", () => {
  test("is a visitor's under onRefused anonymous", async () => {
    expect(await authorized(VISITORS_WELCOME, () => REFUSED)).toEqual({
      principal: null,
      scopes: [],
    });
  });

  test.each([
    ["onRefused reject", { anonymousAllowed: true, onRefused: "reject" }],
    ["a route table without onRefused", { anonymousAllowed: true }],
    ["a required identity", { anonymousAllowed: false, onRefused: "anonymous" }],
  ])("answers 401 under %s", async (_title, accessParts) => {
    await expect(authorized(accessParts, () => REFUSED)).rejects.toMatchObject({
      code: UNAUTHENTICATED_CODE,
    });
  });
});

describe("under onRefused anonymous", () => {
  test("an accepted credential keeps its principal", async () => {
    const principal = { id: "u1" };

    expect(await authorized(VISITORS_WELCOME, () => ({ principal }))).toMatchObject({
      identity: "user",
      principal,
    });
  });

  test.each([
    [
      "throws",
      () => {
        throw HOOK_BUG;
      },
    ],
    [
      "throws the framework's own denial",
      () => {
        throw new RangeError("the framework's own denial");
      },
    ],
    ["rejects", () => Promise.reject(HOOK_BUG)],
    ["answers nothing", () => undefined],
    ["answers no principal", () => ({ principal: null })],
    ["denies with an undeclared code", () => ({ deny: { code: "api.unknown" } })],
    ["answers both a principal and a denial", () => ({ principal: { id: "u1" }, ...REFUSED })],
  ])("a hook that %s is a 500, never a visitor", async (_title, answer) => {
    await expect(authorized(VISITORS_WELCOME, answer)).rejects.toMatchObject({
      code: INTERNAL_CODE,
    });
  });

  test("a cookie write without its CSRF header is still refused", async () => {
    const answered = authorized(VISITORS_WELCOME, () => REFUSED, { cookie: "session=expired" });

    await expect(answered).rejects.toMatchObject({ code: CSRF_CODE });
  });
});
