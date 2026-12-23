// The one command that starts a consumer's boot apps: `seampact test server` runs it once per boot case, and it
// starts the app the case's variant is built as (`BOOT_APP_OF_VARIANT`), the main app otherwise.
import {
  refusalsOf,
  type SuiteCase,
  type SuiteReport,
  suiteReportOf,
} from "../../packages/tools/http-suite/src/index.ts";
import { BOOT_APP_OF_VARIANT, type BootApp } from "./template/src/suite/boot-variants.mts";

/** A sample app of the consumer: the main one, built from `seampact.config.yaml`, or one built from another config. */
export type ConsumerBootApp = "main" | BootApp;

const CONSUMER_BOOT_APPS: readonly ConsumerBootApp[] = [
  "main",
  "allow-listed",
  "route-check-off",
  "hook-check-off",
];

/**
 * The app command of a boot run: [shellLine] in `sh`, where `$app` is what [appOf] gives for the app of the case's
 * variant (its directory or its build) and `$1`, `$2` and so on are [parameters].
 */
export function bootAppCommand(
  appOf: Readonly<Record<ConsumerBootApp, string>>,
  shellLine: string,
  ...parameters: readonly string[]
): readonly string[] {
  const positionOf = (app: ConsumerBootApp) => CONSUMER_BOOT_APPS.indexOf(app) + 1;
  const branches = Object.entries(BOOT_APP_OF_VARIANT).map(
    ([variant, app]) => `  ${variant}) app=\${${positionOf(app)}} ;;`,
  );
  const script = [
    `case "$SEAMPACT_SUITE_BOOT_VARIANT" in`,
    ...branches,
    `  *) app=\${${positionOf("main")}} ;;`,
    "esac",
    `shift ${CONSUMER_BOOT_APPS.length}`,
    shellLine,
  ].join("\n");

  return ["sh", "-c", script, "sh", ...CONSUMER_BOOT_APPS.map((app) => appOf[app]), ...parameters];
}

/** Boots [cases] on the app [app], each case [refusals] names reported refused. */
export type BootOnApp = (
  app: ConsumerBootApp,
  cases: readonly SuiteCase[],
  refusals: Readonly<Record<string, string>>,
) => Promise<SuiteReport>;

/** The app a boot case starts. */
export function bootAppOf(suiteCase: SuiteCase): ConsumerBootApp {
  const variant = suiteCase.boot?.variant;

  return (variant === undefined ? undefined : BOOT_APP_OF_VARIANT[variant]) ?? "main";
}

/** The boot report of [target]: each case of [cases] booted on its app through [bootOn], refused by [refusals]. */
export async function runBootProfileOnApps(
  target: string,
  cases: readonly SuiteCase[],
  refusals: Readonly<Record<string, string>>,
  bootOn: BootOnApp,
): Promise<SuiteReport> {
  const results: SuiteReport["cases"][number][] = [];

  for (const app of CONSUMER_BOOT_APPS) {
    const appCases = cases.filter((suiteCase) => bootAppOf(suiteCase) === app);

    if (appCases.length === 0) continue;

    const report = await bootOn(app, appCases, refusalsOf(appCases, refusals));

    results.push(...report.cases);
  }

  const inCaseOrder = cases.flatMap((suiteCase) =>
    results.filter((result) => result.id === suiteCase.id),
  );

  return suiteReportOf({ target, profile: "boot" }, inCaseOrder);
}
