import { describe, expect, test } from "vitest";
import { authorizeRequest, type CheckState } from "./access-checks.js";
import { resolvedHooks } from "./boundary-hooks.js";
import { ContractError } from "./contract-error.js";
import type { ContractApi, ContractRoute } from "./contract-route.js";

// An empty credential is an absent one: it never reaches the authenticate hook, and never lifts the CSRF check of a
// write whose only real credential is a cookie.

const UNAUTHENTICATED_CODE = "api.unauthenticated";
const CSRF_CODE = "api.csrf_invalid";
const SESSION_COOKIE = "session=session-1";

const ERRORS = {
  [UNAUTHENTICATED_CODE]: {
    code: UNAUTHENTICATED_CODE,
    status: 401,
    nature: "unauthenticated",
    roles: ["unauthenticated"],
  },
  [CSRF_CODE]: { code: CSRF_CODE, status: 403, nature: "forbidden", roles: ["csrfInvalid"] },
};

function writeWith(headers: Readonly<Record<string, string | string[]>>, seen: unknown[]) {
  const route: unknown = {
    id: "createTask",
    method: "post",
    path: "/tasks",
    safe: false,
    errors: ERRORS,
    access: {
      kind: "identity",
      identity: "user",
      anonymousAllowed: false,
      csrfHeader: "x-csrf-token",
      credentials: [
        { scheme: "session", in: "cookie", name: "session" },
        { scheme: "apiKey", in: "header", name: "x-api-key" },
        { scheme: "token", in: "bearer" },
      ],
      principalSchema: "User",
      principalValidator: { "~standard": { validate: (value: unknown) => ({ value }) } },
    },
    requires: [],
    scopes: [],
  };
  const api: unknown = { id: "tasks" };
  const state: CheckState = {
    api: api as ContractApi,
    route: route as ContractRoute,
    request: { method: "POST", path: "/tasks", rawQuery: "", headers, body: undefined },
    pathParams: {},
    hooks: resolvedHooks({
      authenticate: {
        user: {
          authenticate: (request) => {
            seen.push(request.credentials);

            return { principal: { id: "u1" } };
          },
        },
      },
    }),
    isFrameworkDenial: () => false,
    fixes: { rawBody: "", bodySize: "" },
  };

  return authorizeRequest(state);
}

async function refusedCode(
  headers: Readonly<Record<string, string | string[]>>,
  seen: unknown[],
): Promise<string> {
  const refusal: unknown = await writeWith(headers, seen).then(
    () => undefined,
    (error: unknown) => error,
  );

  if (!(refusal instanceof ContractError)) throw new Error("expected a ContractError");

  return refusal.code;
}

describe("an empty credential", () => {
  test.each(["", " ", ", "])(
    "a CSRF header sent as '%s' beside a session cookie is refused",
    async (value) => {
      const seen: unknown[] = [];

      expect(await refusedCode({ cookie: SESSION_COOKIE, "x-csrf-token": value }, seen)).toBe(
        CSRF_CODE,
      );
      expect(seen).toEqual([]);
    },
  );

  test.each([
    ["an api key header", { "x-api-key": "" }],
    ["a repeated api key header", { "x-api-key": ", " }],
    ["an api key header given as a list", { "x-api-key": [""] }],
    ["a bearer token", { authorization: "Bearer " }],
  ])("%s beside a session cookie leaves the CSRF header required", async (_title, headers) => {
    const seen: unknown[] = [];

    expect(await refusedCode({ cookie: SESSION_COOKIE, ...headers }, seen)).toBe(CSRF_CODE);
    expect(seen).toEqual([]);
  });

  test.each([
    ["an api key header", { "x-api-key": "" }],
    ["a bearer token", { authorization: "Bearer " }],
    ["a session cookie", { cookie: "session=" }],
  ])("%s alone answers 401 without calling the hook", async (_title, headers) => {
    const seen: unknown[] = [];

    expect(await refusedCode(headers, seen)).toBe(UNAUTHENTICATED_CODE);
    expect(seen).toEqual([]);
  });

  test("is left out of the credentials the hook receives", async () => {
    const seen: unknown[] = [];

    await writeWith({ cookie: "session=", "x-api-key": "key-1" }, seen);

    expect(seen).toEqual([{ apiKey: "key-1" }]);
  });
});
