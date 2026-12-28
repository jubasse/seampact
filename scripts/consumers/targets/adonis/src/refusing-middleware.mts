// A server middleware of the app that refuses the requests the tests mark, as AdonisJS's shield and auth do before
// routing: it throws an error carrying their code and status.
import type { HttpContext } from "@adonisjs/core/http";
import type { NextFn } from "@adonisjs/core/types/http";

const REFUSALS = new Map([
  ["csrf", { code: "E_BAD_CSRF_TOKEN", status: 403 }],
  ["auth", { code: "E_UNAUTHORIZED_ACCESS", status: 401 }],
]);

export default class RefusingMiddleware {
  async handle(ctx: HttpContext, next: NextFn): Promise<void> {
    const refusal = REFUSALS.get(ctx.request.header("x-test-refusal") ?? "");

    if (refusal !== undefined) throw Object.assign(new Error("refused by the app"), refusal);

    await next();
  }
}
