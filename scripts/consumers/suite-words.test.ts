import { describe, expect, test } from "vitest";
import * as suite from "../../packages/tools/http-suite/src/index.ts";
import * as bootVariants from "./template/src/suite/boot-variants.mts";
import * as controlRoutes from "./template/src/suite/control-routes.mts";
import * as hookNames from "./template/src/suite/hook-names.mts";
import * as inputRulePointers from "./template/src/suite/input-rule-pointers.mts";
import * as requestSignature from "./template/src/suite/request-signature.mts";
import * as sampleAppScript from "./template/src/suite/sample-app-script.mts";

const SIGNED_AT_MS = 1_700_000_000_000;

function refusalOf(read: () => unknown): string {
  try {
    read();
  } catch (error) {
    if (error instanceof Error) return error.message;

    throw error;
  }

  throw new Error("the package accepted a script it must refuse");
}

// The sample app holds its own copy of the words it shares with the suite's runner.
describe("the words the sample app shares with the http suite", () => {
  test("control routes", () => {
    expect({ ...controlRoutes }).toEqual({
      SCRIPT_ROUTE: suite.SCRIPT_ROUTE,
      HOOK_CALLS_ROUTE: suite.HOOK_CALLS_ROUTE,
      LOG_LINES_ROUTE: suite.LOG_LINES_ROUTE,
    });
  });

  test("hook names and the operation they are recorded with", () => {
    expect(hookNames.HOLD_HOOK_NAME).toBe(suite.HOLD_HOOK_NAME);
    expect(hookNames.OVERRIDDEN_RIGHT).toBe(suite.OVERRIDDEN_RIGHT);
    expect(hookNames.authenticateHookName("user")).toBe(suite.authenticateHookName("user"));
    expect(hookNames.decideHookName("roles")).toBe(suite.decideHookName("roles"));
    expect(hookNames.resolveScopeHookName("channel")).toBe(suite.resolveScopeHookName("channel"));
    expect(hookNames.overriddenDecideHookName("tasks.update")).toBe(
      suite.overriddenDecideHookName("tasks.update"),
    );
    expect(hookNames.inputRuleHookName("window")).toBe(suite.inputRuleHookName("window"));
    expect(sampleAppScript.operationKey("tasks", "getTask")).toBe(
      suite.operationKey("tasks", "getTask"),
    );
    expect(sampleAppScript.HOLD_LIMIT_MS).toBe(suite.HOLD_LIMIT_MS);
  });

  test("the script a case loads, read the same way or refused with the same message", () => {
    const script = {
      decisions: [{ name: "roles", purpose: "route", deny: { code: "api.forbidden", params: {} } }],
      scopes: { channel: { deny: { code: "api.not_found" } } },
      answers: {
        "tasks.getTask": { status: 200, body: { id: "t", tags: [1, null, true] } },
        "tasks.health": { throws: "boom" },
      },
      holds: ["tasks.createTask"],
      hookFailures: { "input-rule:window": "boom" },
    };
    const refused = { answers: { "tasks.getTask": { status: 42 } } };

    expect(sampleAppScript.parseSampleAppScript(script)).toEqual(
      suite.parseSampleAppScript(script),
    );
    expect(() => sampleAppScript.parseSampleAppScript(refused)).toThrow(
      refusalOf(() => suite.parseSampleAppScript(refused)),
    );
  });

  test("boot variants, their apps, their environment variable and the started line", () => {
    expect(bootVariants.BOOT_VARIANTS).toEqual(suite.BOOT_VARIANTS);
    expect(bootVariants.BOOT_APP_OF_VARIANT).toEqual(suite.BOOT_APP_OF_VARIANT);
    expect(bootVariants.BOOT_VARIANT_ENV).toBe(suite.BOOT_VARIANT_ENV);
    expect(bootVariants.BOOT_STARTED_LINE).toBe(suite.BOOT_STARTED_LINE);
  });

  test("input rule pointers and the request signature", () => {
    expect(inputRulePointers.ROOT_INPUT_RULE_POINTERS).toEqual(suite.ROOT_INPUT_RULE_POINTERS);
    expect(requestSignature.STRIPE_V1_SCHEME).toBe(suite.STRIPE_V1_SCHEME);
    expect(
      requestSignature.signRequestBody(suite.STRIPE_V1_SCHEME, "secret", "{}", SIGNED_AT_MS),
    ).toBe(suite.signRequestBody(suite.STRIPE_V1_SCHEME, "secret", "{}", SIGNED_AT_MS));
  });
});
