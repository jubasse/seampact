// The generated axios client in a browser page, against the real server through the same-origin proxy: a list
// with its Link header page fact, a create, a declared error, a status the contract does not declare, and what the
// app sets on its own axios instance, a default header and a request interceptor.
import axios, { type AxiosInstance } from "axios";
import { expect, inject, test } from "vitest";
import { createClient, fetchOfAxios } from "../../generated/axios-client/tasks/index.js";
import { loadScript, recordedHookCalls } from "./control.mjs";
import "./provided.mjs";

const CHANNEL_ID = "10000000-0000-4000-8000-000000000001";

// The proxy forwards it under `/v1/`, and the server has no route there, so it answers a 404 that `health` does
// not declare.
const UNSERVED_PREFIX = "/v1/unserved";

function clientThrough(instance: AxiosInstance, baseUrl: string = window.location.origin) {
  return createClient({ baseUrl, fetch: fetchOfAxios(instance) });
}

function instanceFor(token: string): AxiosInstance {
  return axios.create({ headers: { authorization: `Bearer ${token}` } });
}

test("a list renders its items and reads the next cursor from the Link header", async () => {
  await loadScript({});

  const page = await clientThrough(instanceFor(inject("userToken"))).listTasks({
    path: { channelId: CHANNEL_ID },
  });

  if (!page.ok) throw new Error(`listTasks answered ${page.status}`);

  expect(page.body.items.map((task) => task.title)).toEqual(["Write the slice test"]);
  expect(page.body.nextCursor).toBe("page-2");
});

test("a create answers the created task", async () => {
  const created = await clientThrough(instanceFor(inject("userToken"))).createTask({
    path: { channelId: CHANNEL_ID },
    body: { title: "Ship the axios seam" },
  });

  if (!created.ok) throw new Error(`createTask answered ${created.status}`);

  expect(created.status).toBe(201);
  expect(created.body.title).toBe("Ship the axios seam");
});

test("a throttled user gets the declared api.rate_limited error with its retryAfterMs", async () => {
  const created = await clientThrough(instanceFor(inject("throttledUserToken"))).createTask({
    path: { channelId: CHANNEL_ID },
    body: { title: "One too many" },
  });

  if (created.ok || created.unexpected) throw new Error(`createTask answered ${created.status}`);

  expect(created.code).toBe("api.rate_limited");

  if (created.code !== "api.rate_limited") return;

  expect(created.params.retryAfterMs).toBe(inject("throttleRetryAfterMs"));
});

test("an undeclared status is read as a result, axios never rejects on it", async () => {
  const client = clientThrough(
    instanceFor(inject("userToken")),
    `${window.location.origin}${UNSERVED_PREFIX}`,
  );

  const reply = await client.health({});

  expect(reply).toMatchObject({ ok: false, unexpected: true, status: 404 });
});

test("a header set on the axios instance reaches the server", async () => {
  await loadScript({});

  const anonymous = await clientThrough(axios.create()).listTasks({
    path: { channelId: CHANNEL_ID },
  });

  expect(anonymous.status).toBe(401);

  await loadScript({});

  const identified = await clientThrough(instanceFor(inject("userToken"))).listTasks({
    path: { channelId: CHANNEL_ID },
  });

  expect(identified.status).toBe(200);
  expect(await recordedHookCalls()).toContainEqual(
    expect.objectContaining({
      hook: "authenticate:user",
      operation: "tasks.listTasks",
    }),
  );
});

test("a request interceptor of the axios instance applies to the client's calls", async () => {
  const interceptedUrls: string[] = [];
  const instance = axios.create();

  instance.interceptors.request.use((config) => {
    interceptedUrls.push(config.url ?? "");
    config.headers.set("authorization", `Bearer ${inject("userToken")}`);

    return config;
  });

  const reply = await clientThrough(instance).listTasks({ path: { channelId: CHANNEL_ID } });

  expect(reply.status).toBe(200);
  expect(interceptedUrls).toEqual([`${window.location.origin}/v1/channels/${CHANNEL_ID}/tasks`]);
});
