// The test-only routes the sample app serves beside the contract, so a case loads the doubles' script and reads what
// the hooks recorded and what the app logged (ADR 0015 "Control routes"). Sample apps in every language serve them
// with these paths and JSON bodies.

/**
 * `PUT` with the case's script as its JSON body (`SampleAppScript`): the doubles answer from it, and the recorded
 * hook calls and captured log lines start empty. Answers 204, or 400 for a body that is not a script.
 */
export const SCRIPT_ROUTE = "/__seampact/script";

/**
 * `GET`: answers 200 with `{ "calls": RecordedHookCall[] }`, in call order since the last script load: each
 * authenticate and decide call, named as `authenticateHookName` and `decideHookName` name them, with the
 * operation's `operationKey`, and for a decide call that received a throttle bucket, that bucket.
 */
export const HOOK_CALLS_ROUTE = "/__seampact/hook-calls";

/** `GET`: answers 200 with `{ "lines": string[] }`, every log line the app wrote since the last script load. */
export const LOG_LINES_ROUTE = "/__seampact/log-lines";
