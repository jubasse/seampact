// One sample app started with the variant of `SEAMPACT_SUITE_BOOT_VARIANT`, in a process of its own, serving until
// it is stopped: `seampact test server` sends the HTTP cases that need a variant app to it.
import { startVariantServer } from "./variant-server.mjs";

/** The line this process writes once it listens, followed by its base URL; the command waits for it. */
const SERVING_LINE_PREFIX = "seampact-suite: serving ";

const server = await startVariantServer();

process.once("SIGTERM", () => {
  // A framework may keep a handle open after its server closes; the process is over either way.
  server.close().finally(() => process.exit(0));
});
console.log(`${SERVING_LINE_PREFIX}${server.baseUrl}`);
