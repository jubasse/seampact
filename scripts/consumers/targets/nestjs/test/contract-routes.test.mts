// What NestJS's own features see of a contract route: URI versioning leaves its path alone, a guard reads its operation
// and access kind, and a throttler's refusal answers the rateLimited code with its delay.
import "reflect-metadata";
import { randomUUID } from "node:crypto";
import type { AddressInfo } from "node:net";
import {
  type CanActivate,
  type ExecutionContext,
  HttpException,
  VersioningType,
} from "@nestjs/common";
import { NestFactory, Reflector } from "@nestjs/core";
import type { NestExpressApplication } from "@nestjs/platform-express";
import { afterAll, beforeAll, beforeEach, describe, expect, test } from "vitest";
import * as TasksNest from "../generated/server/tasks/index.js";
import { ConsumerModule } from "../src/consumer-module.mjs";
import { loadScriptReply } from "../src/suite-control.mjs";
import { USER_TOKEN } from "./credentials.mjs";

const HOST = "127.0.0.1";
const CHANNEL = "11111111-1111-4111-8111-111111111111";
const TASK = "44444444-4444-4444-8444-444444444444";
const TASK_PATH = `/v1/channels/${CHANNEL}/tasks/${TASK}`;
// The key a guard reads the operation of a contract handler under.
const OPERATION_METADATA_KEY = "seampact:operation";
const THROTTLE_HEADER = "x-test-throttle";
const TOO_MANY_REQUESTS = 429;

const operationsSeenByGuard: unknown[] = [];

// Reads the handler's operation as an app's guard does, and refuses as `@nestjs/throttler`'s guard does with a
// throttler named `login`: the header first, then the exception.
class AppGuard implements CanActivate {
  private readonly reflector = new Reflector();

  canActivate(context: ExecutionContext): boolean {
    operationsSeenByGuard.push(this.reflector.get(OPERATION_METADATA_KEY, context.getHandler()));

    const http = context.switchToHttp();

    if (http.getRequest().headers[THROTTLE_HEADER] === undefined) return true;

    http.getResponse().setHeader("Retry-After-login", "2");

    throw new HttpException("slow down", TOO_MANY_REQUESTS);
  }
}

let app: NestExpressApplication;
let baseUrl: string;

function portOf(address: AddressInfo | string | null): number {
  if (address === null || typeof address === "string") {
    throw new Error(`The NestJS app listens on ${String(address)}, not on a TCP port.`);
  }

  return address.port;
}

async function send(method: string, path: string, headers: Record<string, string>, body?: unknown) {
  const response = await fetch(`${baseUrl}${path}`, {
    method,
    headers: {
      authorization: `Bearer ${USER_TOKEN}`,
      ...(body === undefined ? {} : { "content-type": "application/json" }),
      ...headers,
    },
    ...(body === undefined ? {} : { body: JSON.stringify(body) }),
  });

  return { status: response.status, headers: response.headers, text: await response.text() };
}

beforeAll(async () => {
  app = await NestFactory.create<NestExpressApplication>(ConsumerModule, {
    rawBody: true,
    logger: false,
  });
  TasksNest.configureApp(app);
  app.enableVersioning({ type: VersioningType.URI, defaultVersion: "2" });
  app.useGlobalGuards(new AppGuard());
  await app.listen(0, HOST);
  baseUrl = `http://${HOST}:${portOf(app.getHttpServer().address())}`;
});

beforeEach(() => {
  loadScriptReply({});
  operationsSeenByGuard.length = 0;
});

afterAll(async () => {
  await app.close();
});

describe("contract routes in a NestJS app", () => {
  test("an app versioning its routes by default still serves a contract route at its full contract path", async () => {
    const served = await send("GET", TASK_PATH, {});

    expect(served.status).toBe(200);
  });

  test("a guard reads each contract handler's operation and access kind from its metadata", async () => {
    await send("GET", "/v1/health", {});
    await send("GET", "/v1/me/preferences", {});

    expect(operationsSeenByGuard).toEqual([
      { api: "tasks", id: "health", access: "public" },
      { api: "tasks", id: "getPreferences", access: "identity" },
    ]);
  });

  test("a 429 HttpException after a named throttler's Retry-After answers the rateLimited code with its delay", async () => {
    const served = await send(
      "POST",
      `/v1/channels/${CHANNEL}/tasks`,
      { "idempotency-key": randomUUID(), [THROTTLE_HEADER]: "on" },
      { title: "Plan" },
    );

    expect(served.status).toBe(TOO_MANY_REQUESTS);
    expect(JSON.parse(served.text)).toMatchObject({ code: "api.rate_limited", retryAfterMs: 2000 });
    expect(served.headers.get("retry-after")).toBe("2");
  });
});
