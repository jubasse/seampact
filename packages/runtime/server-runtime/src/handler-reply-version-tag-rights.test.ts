import { describe, expect, test } from "vitest";
import type { CheckState } from "./access-checks.js";
import { resolvedHooks } from "./boundary-hooks.js";
import type { ContractApi, ContractRoute, ValueShape } from "./contract-route.js";
import { handlerReply } from "./handler-reply.js";

// A version tag names the item, not what one caller may read of it: two callers with different rights hold the
// same tag for two bodies, so an operation with an output right is never answered 304 from it.

const OK = 200;
const NOT_MODIFIED = 304;
const INTERNAL_CODE = "api.internal";
const FORBIDDEN_CODE = "api.forbidden";
const LEAF: ValueShape = { kind: "leaf" };

const SHAPES: Record<string, ValueShape> = {
  Task: { kind: "object", properties: { id: LEAF, version: LEAF, effort: LEAF, "x/y": LEAF } },
  Board: {
    kind: "object",
    properties: {
      id: LEAF,
      version: LEAF,
      tasks: { kind: "array", items: { kind: "ref", schema: "Task" } },
    },
  },
};

const TASK = { id: "a", version: 7, effort: 3, "x/y": "odd" };
const BOARD = { id: "b", version: 7, tasks: [TASK] };

interface VersionedRead {
  readonly shape: "item" | "list";
  readonly schema: "Task" | "Board";
  readonly pointer?: string | undefined;
  readonly ifNoneMatch?: string | undefined;
  readonly allowed: boolean;
}

async function read(versionedRead: VersionedRead) {
  const route: unknown = {
    id: "getTask",
    method: "get",
    path: "/tasks/1",
    safe: true,
    errors: {
      [INTERNAL_CODE]: { code: INTERNAL_CODE, status: 500, nature: "internal", roles: [] },
      [FORBIDDEN_CODE]: { code: FORBIDDEN_CODE, status: 403, nature: "forbidden", roles: [] },
    },
    responses: [
      {
        status: OK,
        payloadPath: [],
        shape: versionedRead.shape,
        body: { kind: "ref", schema: versionedRead.schema },
        headers:
          versionedRead.shape === "item"
            ? [{ kind: "entityTag", name: "etag", field: "version" }]
            : [],
      },
    ],
    fieldRights:
      versionedRead.pointer === undefined
        ? []
        : [
            {
              direction: "output",
              pointer: versionedRead.pointer,
              right: "tasks.readEffort",
              schema: versionedRead.schema,
              errors: [FORBIDDEN_CODE],
            },
          ],
    cache: { etag: true, cacheControl: {}, noStore: false, vary: [] },
  };
  const api: unknown = { id: "tasks", shapes: SHAPES };
  const state: CheckState = {
    api: api as ContractApi,
    route: route as ContractRoute,
    request: {
      method: "GET",
      path: "/tasks/1",
      rawQuery: "",
      headers:
        versionedRead.ifNoneMatch === undefined
          ? {}
          : { "if-none-match": versionedRead.ifNoneMatch },
      body: undefined,
    },
    pathParams: {},
    hooks: resolvedHooks({
      deciders: [
        {
          names: "all",
          decider: {
            decide: () =>
              versionedRead.allowed ? { allow: true } : { deny: { code: FORBIDDEN_CODE } },
          },
        },
      ],
    }),
    isFrameworkDenial: () => false,
    fixes: { rawBody: "", bodySize: "" },
  };
  const item = versionedRead.schema === "Task" ? TASK : BOARD;
  const reply = await handlerReply(state, { principal: { userId: "me" }, scopes: [] }, undefined, {
    status: OK,
    body: versionedRead.shape === "item" ? item : [item],
  });
  const text = new TextDecoder().decode(reply.body);

  return {
    status: reply.status,
    etag: reply.headers.find(([name]) => name === "etag")?.[1],
    body: text === "" ? undefined : JSON.parse(text),
  };
}

const HOLDERS = [
  { title: "a member", schema: "Task", pointer: "/effort" },
  { title: "a member named x/y", schema: "Task", pointer: "/x~1y" },
  { title: "a member of a nested item", schema: "Board", pointer: "/tasks/*/effort" },
] as const;

describe("the version tag of a body with a restricted member", () => {
  for (const { title, schema, pointer } of HOLDERS) {
    const readOf = { shape: "item", schema, pointer } as const;

    test(`${title}: the tag of the caller who sees it gives the denied caller no 304`, async () => {
      const allowed = await read({ ...readOf, allowed: true });
      const denied = await read({ ...readOf, allowed: false, ifNoneMatch: allowed.etag });

      expect(denied.etag).toBe('"7"');
      expect(denied.status).toBe(OK);
    });

    test(`${title}: a caller who gains the right between two reads gets the body`, async () => {
      const before = await read({ ...readOf, allowed: false });
      const after = await read({ ...readOf, allowed: true, ifNoneMatch: before.etag });

      expect(after.status).toBe(OK);
    });
  }

  test("any tag asked with '*' is answered with the body too", async () => {
    const readOf = { shape: "item", schema: "Task", pointer: "/effort" } as const;
    const denied = await read({ ...readOf, allowed: false, ifNoneMatch: "*" });

    expect(denied.status).toBe(OK);
  });

  test("an operation with no output right keeps its 304 from the version tag", async () => {
    const readOf = { shape: "item", schema: "Task", allowed: false } as const;
    const first = await read(readOf);
    const again = await read({ ...readOf, ifNoneMatch: first.etag });

    expect(first.etag).toBe('"7"');
    expect(again.status).toBe(NOT_MODIFIED);
  });

  test("a list, whose tag is read from the body sent, answers 304 to the same body only", async () => {
    const readOf = { shape: "list", schema: "Task", pointer: "/effort" } as const;
    const allowed = await read({ ...readOf, allowed: true });
    const denied = await read({ ...readOf, allowed: false, ifNoneMatch: allowed.etag });
    const again = await read({ ...readOf, allowed: false, ifNoneMatch: denied.etag });

    expect(denied.status).toBe(OK);
    expect(denied.body).toEqual([{ id: "a", version: 7, "x/y": "odd" }]);
    expect(again.status).toBe(NOT_MODIFIED);
  });
});
