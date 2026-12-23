// Runs the default and hand-written profiles of the server suite against the server the overlay starts, writes
// their reports to `reports/`, and passes one test per case: passed, or refused by name for a known target bug.
import { describeHttpProfiles } from "./suite-run.mjs";

await describeHttpProfiles(["default", "hand-written"]);
