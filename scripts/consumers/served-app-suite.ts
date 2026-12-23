// A run of `seampact test server` against an app started for it, which is closed once the command has ended.
import type { RunningApp } from "./served-app.ts";
import { describeServerSuite, type ServerSuite } from "./template/test/server-suite.mts";

export async function describeSuiteOnApp(
  start: () => Promise<RunningApp>,
  suiteOn: (baseUrl: string) => ServerSuite,
): Promise<void> {
  const running = await start();

  try {
    await describeServerSuite(suiteOn(running.baseUrl));
  } finally {
    await running.close();
  }
}
