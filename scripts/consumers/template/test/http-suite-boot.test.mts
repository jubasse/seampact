// Runs the boot profile of the server suite: each case starts the sample app in a process of its own with a
// misconfigured variant, through `boot-entry.mts`, and expects the named refusal or a start.
import { describeBootProfile } from "./suite-run.mjs";

await describeBootProfile();
