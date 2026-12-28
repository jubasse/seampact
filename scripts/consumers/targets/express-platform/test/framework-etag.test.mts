// Express tags and revalidates every reply by default; a contract route without a `cache: etag` gets neither.
import { afterAll, beforeAll, describe, expect, test } from "vitest";
import { HOOK_CALLS_ROUTE } from "../src/suite/control-routes.mjs";
import { type RunningServer, startServer } from "./server.mjs";

let server: RunningServer;

beforeAll(async () => {
  server = await startServer();
});

afterAll(async () => {
  await server.close();
});

describe("Express's ETag on the app's routes", () => {
  test("a contract reply gets no framework ETag and no 304", async () => {
    // The app's own route keeps Express's ETag, so the setting is on for this app.
    const appRoute = await fetch(`${server.baseUrl}${HOOK_CALLS_ROUTE}`);

    expect(appRoute.headers.get("etag")).toMatch(/^W\//);

    const reply = await fetch(`${server.baseUrl}/v1/health`, { headers: { "if-none-match": "*" } });

    expect(reply.status).toBe(200);
    expect(reply.headers.get("etag")).toBeNull();
  });
});
