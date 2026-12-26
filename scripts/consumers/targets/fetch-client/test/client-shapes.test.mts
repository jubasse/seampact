// What a generated client sends and reads where no client case reaches: the reference apis the client suite does
// not generate, and the page shapes, error codes and wire format of `client-shapes/`.
import { execFile } from "node:child_process";
import { once } from "node:events";
import { createServer, type IncomingHttpHeaders } from "node:http";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";
import { afterAll, beforeAll, describe, expect, test } from "vitest";
import { shapesClient } from "./client-shapes-under-test.mjs";
import { callClientMethod } from "./client-step.mjs";
import { seampactBinary } from "./seampact-binary.mjs";

const SHAPES_ROOT = fileURLToPath(new URL("../client-shapes", import.meta.url));
const GENERATE_TIMEOUT_MS = 60_000;
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;

const run = promisify(execFile);

interface CannedAnswer {
  readonly status: number;
  readonly body: unknown;
  readonly headers?: Readonly<Record<string, string>>;
}

interface ReceivedRequest {
  readonly url: URL;
  readonly headers: IncomingHttpHeaders;
}

// The answer of the next request; with none queued, the request is left unanswered.
let nextAnswer: CannedAnswer | undefined;
let received: ReceivedRequest | undefined;

const server = createServer((request, response) => {
  received = { url: new URL(request.url ?? "/", "http://canned"), headers: request.headers };

  const answer = nextAnswer;

  nextAnswer = undefined;

  if (answer === undefined) return;

  const mediaType = answer.status >= 400 ? "application/problem+json" : "application/json";

  response.writeHead(answer.status, { "content-type": mediaType, ...answer.headers });
  response.end(JSON.stringify(answer.body));
});

let baseUrl = "";

beforeAll(async () => {
  await run(seampactBinary(), ["generate"], { cwd: SHAPES_ROOT });

  server.listen(0, "127.0.0.1");
  await once(server, "listening");

  const address = server.address();

  if (address === null || typeof address === "string") {
    throw new Error("client shapes: the canned server has no port.");
  }

  baseUrl = `http://127.0.0.1:${address.port}`;
}, GENERATE_TIMEOUT_MS);

afterAll(() => {
  server.closeAllConnections();
  server.close();
});

// A service operation without a budget takes its deadline from the call's timeout.
const SERVICE_TIMEOUT_MS = 2000;

async function call(api: string, operation: string, input: unknown, answer: CannedAnswer) {
  nextAnswer = answer;

  const client = await shapesClient(api, { baseUrl });
  const timeout = api === "tasksServiceWrites" ? { timeoutMs: SERVICE_TIMEOUT_MS } : {};

  return callClientMethod(client, { id: operation, api, operation, input, ...timeout });
}

function sentQuery(): Record<string, string> {
  return Object.fromEntries(received?.url.searchParams ?? []);
}

const notes = [{ noteId: "30000000-0000-4000-8000-000000000001" }];
const channelPath = { channelId: "10000000-0000-4000-8000-000000000001" };

describe("the generated client on the reference apis", () => {
  test("sends the actor-surface header it is given beside the service token", async () => {
    const answer = await call(
      "tasksServiceWrites",
      "createTask",
      {
        path: channelPath,
        headers: { authorization: "Bearer service", "x-actor-surface": "studio" },
        body: { title: "Relayed" },
      },
      { status: 201, body: { title: "Relayed" } },
    );

    expect(answer).toMatchObject({ kind: "ok", status: 201 });
    expect(received?.headers).toMatchObject({
      authorization: "Bearer service",
      "x-actor-surface": "studio",
    });
    expect(received?.headers["idempotency-key"]).toMatch(UUID);
  });

  test("the budget aborts a slow call", async () => {
    nextAnswer = undefined;

    const client = await shapesClient("tasks", { baseUrl });
    const search: unknown = Reflect.get(client, "searchTasks");

    if (typeof search !== "function") throw new Error("the client has no method searchTasks");

    const slowCall: unknown = Reflect.apply(search, client, [
      { path: channelPath, body: { text: "slow" } },
    ]);

    await expect(slowCall).rejects.toMatchObject({ name: "TimeoutError" });
  });

  test("a Stripe list sends the cursor it pages after and reads its more flag", async () => {
    const cursor = "30000000-0000-4000-8000-000000000000";
    const answer = await call(
      "tasksPaging",
      "listNotes",
      { query: { starting_after: cursor } },
      { status: 200, body: { object: "list", data: notes, has_more: true, url: "/paging/v1" } },
    );

    expect(answer).toMatchObject({ kind: "ok", body: { items: notes, more: true } });
    expect(sentQuery()).toEqual({ starting_after: cursor });
  });

  test("GitHub pages send one sort key and its direction, and read the page links", async () => {
    const query = { page: 1, per_page: 100, sort: "created", direction: "desc" };
    const answer = await call(
      "tasksSplitSort",
      "listNotes",
      { query },
      {
        status: 200,
        body: notes,
        headers: {
          link: '</split-sort/v1/notes?page=2>; rel="next", </split-sort/v1/notes?page=3>; rel="last"',
        },
      },
    );

    expect(answer).toMatchObject({
      kind: "ok",
      body: {
        items: notes,
        next: "/split-sort/v1/notes?page=2",
        last: "/split-sort/v1/notes?page=3",
      },
    });
    expect(sentQuery()).toEqual({ page: "1", per_page: "100", sort: "created", direction: "desc" });
  });
});

describe("the generated client on the page shapes and error codes of client-shapes", () => {
  test("a { data, meta } page joins the style's meta members", async () => {
    const page = await call(
      "pageShapes",
      "listMeta",
      {},
      { status: 200, body: { data: notes, meta: { nextCursor: "cursor-2", perPage: 2 } } },
    );

    expect(page).toMatchObject({ kind: "ok" });
    expect(page.body).toEqual({ items: notes, nextCursor: "cursor-2", limit: 2 });

    const last = await call(
      "pageShapes",
      "listMeta",
      {},
      { status: 200, body: { data: notes, meta: { perPage: 2 } } },
    );

    expect(last.body).toEqual({ items: notes, limit: 2 });
  });

  test("a page whose facts travel in headers and in Link", async () => {
    const next = "/shapes/v1/headed?cursor=cursor-2";
    const page = await call(
      "pageShapes",
      "listHeaded",
      {},
      {
        status: 200,
        body: notes,
        headers: { "x-total-count": "7", "x-more": "true", link: `<${next}>; rel="next"` },
      },
    );

    expect(page.body).toEqual({
      items: notes,
      total: 7,
      more: true,
      next,
      nextCursor: "cursor-2",
    });

    const unreadable = await call(
      "pageShapes",
      "listHeaded",
      {},
      { status: 200, body: notes, headers: { "x-total-count": "many", "x-more": "false" } },
    );

    expect(unreadable).toMatchObject({ kind: "unexpected", status: 200 });
  });

  test("a paging none list reads a bare array, and an object comes back as unexpected", async () => {
    const list = await call("pageShapes", "listWhole", {}, { status: 200, body: notes });
    const object = await call("pageShapes", "listWhole", {}, { status: 200, body: { notes } });

    expect(list).toMatchObject({ kind: "ok", status: 200 });
    expect(list.body).toEqual(notes);
    expect(object).toMatchObject({ kind: "unexpected", status: 200 });
  });

  test("error codes outside the dotted form reach the caller unchanged", async () => {
    const codes = [
      ["TASK_NOT_FOUND", 404],
      ["E1042", 409],
      ["not-found", 410],
    ] as const;

    for (const [code, status] of codes) {
      const answer = await call(
        "pageShapes",
        "coded",
        {},
        { status, body: { type: "about:blank", title: "Refused", status, code } },
      );

      expect(answer, code).toMatchObject({ kind: "error", status, code });
    }
  });
});

describe("the generated client on the pack-laravel wire format", () => {
  const tasks = [{ taskId: "task-1" }, { taskId: "task-2" }];
  const meta = { current_page: 2, from: 3, last_page: 4, path: "/laravel/v1", per_page: 2 };

  test("pack-laravel: data-wrapped items and a length-aware page", async () => {
    const item = await call(
      "laravelTasks",
      "getTask",
      { path: { taskId: "task-1" } },
      { status: 200, body: { data: tasks[0] } },
    );

    expect(item.body).toEqual(tasks[0]);

    const page = await call(
      "laravelTasks",
      "listTasks",
      {},
      {
        status: 200,
        body: {
          data: tasks,
          links: { first: "/p1", last: "/p4", prev: "/p1", next: null },
          meta: { ...meta, to: 4, total: 7 },
        },
      },
    );

    expect(page.body).toEqual({
      items: tasks,
      first: "/p1",
      last: "/p4",
      previous: "/p1",
      page: 2,
      from: 3,
      totalPages: 4,
      limit: 2,
      to: 4,
      total: 7,
    });
  });

  test("pack-laravel: a page-number request writes the style's page and limit names", async () => {
    const page = await call(
      "laravelTasks",
      "listTasks",
      { query: { page: 2, per_page: 2 } },
      {
        status: 200,
        body: {
          data: tasks,
          links: { first: "/p1", last: "/p4", prev: "/p1", next: null },
          meta: { ...meta, to: 4, total: 7 },
        },
      },
    );

    expect(page).toMatchObject({ kind: "ok", body: { page: 2, limit: 2 } });
    expect(sentQuery()).toEqual({ page: "2", per_page: "2" });
  });

  test("pack-laravel: data-wrapped list and table payloads", async () => {
    const batch = { "task-1": tasks[0], "task-2": tasks[1] };
    const table = await call(
      "laravelTasks",
      "getTasksBatch",
      { body: { ids: ["task-1", "task-2"] } },
      { status: 200, body: { data: batch } },
    );

    expect(table.body).toEqual(batch);

    const list = await call(
      "laravelTasks",
      "listChannels",
      {},
      { status: 200, body: { data: tasks } },
    );

    expect(list.body).toEqual(tasks);
  });
});
