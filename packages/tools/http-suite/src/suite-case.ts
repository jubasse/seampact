// The case script format: one JSON file per case, read and checked here before any request is sent.

import { BOOT_PROFILE, BOOT_VARIANTS, type BootVariant, isBootVariant } from "./boot-variant.js";
import {
  arrayAt,
  type JsonReader,
  jsonAt,
  jsonObjectAt,
  objectAt,
  patternAt,
  statusAt,
  stringAt,
  stringMapAt,
} from "./json-reader.js";
import { type RecordedHookCall, readRecordedHookCall } from "./recorded-hook-call.js";
import { readSampleAppScript, type SampleAppScript } from "./sample-app-script.js";
import type { ScopedCheck } from "./scoped-check.js";
import { baseTargetOf } from "./target-variant.js";
import { WHOLE_PLACEHOLDER } from "./template.js";

export type JsonValue =
  | null
  | boolean
  | number
  | string
  | readonly JsonValue[]
  | { readonly [member: string]: JsonValue };

/** A profile selects how the suite reads responses and which cases apply (ADR 0015 "Suite profiles"). */
export type SuiteProfile =
  | "default"
  | "hand-written"
  | "boot"
  | `pack:${string}`
  | `adapter:${string}`;

/**
 * One response header check: `equals` the whole value, `contains` each substring, `excludes` a substring (an
 * absent header passes), or `absent` the header.
 */
export interface HeaderExpectation {
  readonly equals?: string;
  readonly contains?: readonly string[];
  readonly excludes?: string;
  readonly absent?: true;
}

/**
 * A request signature the runner computes over the exact body bytes it sends, timestamped `ageSeconds` before now
 * (0 by default) so a case can send a stale signature.
 */
export interface RequestSignature {
  readonly scheme: string;
  readonly header: string;
  readonly secret: string;
  readonly ageSeconds?: number;
}

/**
 * The request of a step. `path` is sent as written (no normalisation, so a doubled slash or a percent-encoded
 * segment reaches the server), or, when it is one captured link alone, resolved against the URL of the request the
 * link came from; `query` is appended encoded; a `body` is sent as JSON with
 * `content-type: application/json` unless `headers` names another content type; `bodyText` is sent as written,
 * for a body that is not valid JSON, with the same default content type. `compress` sends the body compressed in
 * that coding, with `content-encoding` naming it unless `headers` names another; `cutCompressedBytes` then drops that
 * many bytes from the end of the compressed body, a stream cut before its end; `compressedMembers` splits the body
 * text into that many parts (2 or more), each compressed as its own member of one stream; `trailingText` is appended
 * after the compressed body, bytes that start no member.
 */
export interface StepRequest {
  readonly method: string;
  readonly path: string;
  readonly query?: Readonly<Record<string, JsonValue>>;
  readonly headers?: Readonly<Record<string, string>>;
  readonly body?: JsonValue;
  readonly bodyText?: string;
  readonly compress?: BodyCoding;
  readonly cutCompressedBytes?: number;
  readonly compressedMembers?: number;
  readonly trailingText?: string;
  readonly sign?: RequestSignature;
}

/** The content codings the runner compresses a request body in. */
export const BODY_CODINGS = ["gzip"] as const;

export type BodyCoding = (typeof BODY_CODINGS)[number];

/**
 * What the lines the app logged while a step ran must show (ADR 0015 "Control routes"): some line `contains` each
 * text, and no line holds any text of `excludes`, such as a sensitive value the step sent through the boundary.
 */
export interface LogLinesExpectation {
  readonly contains?: readonly string[];
  readonly excludes?: readonly string[];
}

/**
 * What a response must show. `body` is a subset match: objects match member by member, arrays element by element
 * with the same length, other values by equality. `bodyText` is the exact text. `absent` lists JSON pointers the
 * body must hold nothing at. `logLines` checks the lines the app logged while the step ran.
 */
export interface StepExpectation {
  readonly status: number;
  readonly headers?: Readonly<Record<string, HeaderExpectation>>;
  readonly body?: JsonValue;
  readonly bodyText?: string;
  readonly absent?: readonly string[];
  readonly logLines?: LogLinesExpectation;
}

/**
 * Where a captured value comes from: the JSON body at a JSON pointer (`""` is the whole body), the body's exact
 * text, or the first group of a regular expression over a response header.
 */
export type CaptureSource =
  | { readonly body: string }
  | { readonly bodyText: true }
  | { readonly header: string; readonly pattern: string };

/**
 * One request and its expectation. `capture` names values of the response, read before the expectation is
 * checked, for `{{name}}` in this step and the later ones. `waitForHookCall` holds the request until the sample app
 * has recorded that call. A `background` request is sent and the next steps run at once; its expectation is
 * checked once every step has run, so it captures nothing.
 */
export interface SuiteStep {
  readonly title?: string;
  readonly waitForHookCall?: RecordedHookCall;
  readonly request: StepRequest;
  readonly background?: true;
  readonly capture?: Readonly<Record<string, CaptureSource>>;
  readonly expect: StepExpectation;
}

/**
 * A step that loads another script through the control routes, which empties the recorded calls and log lines,
 * so the next steps meet the doubles' new answers.
 */
export interface ScriptStep {
  readonly title?: string;
  readonly script: SampleAppScript;
}

/** A step of a case: a request, or a script load. */
export type CaseStep = SuiteStep | ScriptStep;

export function isScriptStep(step: CaseStep): step is ScriptStep {
  return "script" in step;
}

/**
 * What a boot case expects of the sample app started with its variant: it `starts`, or it `refuses` to start and
 * its output holds each `diagnostic` text.
 */
export type BootExpectation =
  | { readonly variant: BootVariant; readonly outcome: "starts" }
  | {
      readonly variant: BootVariant;
      readonly outcome: "refuses";
      readonly diagnostic: readonly string[];
    };

/**
 * A case: its id is its file name, `checks` the checklist ids it proves (an id alone, or `{ id, targets }` for an id
 * that counts only in the reports of those targets), `profiles` the profiles that run it.
 * `script` is loaded through the control routes before the first step, an empty script when the case has none, so
 * every case starts from the doubles' own answers and no recorded call; `hookCalls` is then the exact list of hook
 * calls the sample app must have recorded once every step has run. `apis` names the apis of the reference workspace
 * beyond `tasks` and `tasksService` the case reaches, so a profile whose app serves fewer refuses it by name. A boot
 * case runs in the `boot` profile only and holds `boot` in place of `steps`, `script` and `hookCalls`; its `steps` are
 * empty.
 * `targets`, when present, names the only server targets the case applies to (a behaviour other servers prove by
 * another case); the run of any other target refuses it with `outsideTargetsReason`.
 */
export interface SuiteCase {
  readonly id: string;
  readonly title: string;
  readonly checks: readonly ScopedCheck[];
  readonly profiles: readonly SuiteProfile[];
  readonly apis?: readonly string[];
  readonly targets?: readonly string[];
  readonly script?: SampleAppScript;
  readonly steps: readonly CaseStep[];
  readonly hookCalls?: readonly RecordedHookCall[];
  readonly boot?: BootExpectation;
}

/** Whether a case runs in a profile: a pack profile also runs the `default` cases, read through the pack's format. */
export function runsInProfile(suiteCase: SuiteCase, profile: SuiteProfile): boolean {
  if (suiteCase.profiles.includes(profile)) return true;

  return profile.startsWith("pack:") && suiteCase.profiles.includes("default");
}

/** The reason a run of [reportTarget] refuses [suiteCase], or `undefined` when the case applies to that target. */
export function outsideTargetsReason(
  suiteCase: SuiteCase,
  reportTarget: string,
): string | undefined {
  if (suiteCase.targets === undefined || suiteCase.targets.includes(baseTargetOf(reportTarget))) {
    return undefined;
  }

  return `the case applies only to ${suiteCase.targets.join(", ")}`;
}

export const CASE_ID = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
export const CHECK_ID = /^CHK-\d{3}$/;
const TARGET_NAME = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
const API_NAME = /^[a-z][A-Za-z0-9]*$/;
const PROFILE = /^(?:default|hand-written|boot|pack:[a-z0-9-]+|adapter:[a-z0-9-]+)$/;
const HTTP_METHOD = /^[A-Z]+$/;
const LOWERCASE_HEADER = /^[a-z0-9-]+$/;

/** The variable names the runner fills from its credentials; a capture cannot take one. */
export const CREDENTIAL_VARIABLES = [
  "userToken",
  "throttledUserToken",
  "serviceJwt",
  "stripeSecret",
  "throttleRetryAfterMs",
  "throttleRetryAfterSeconds",
  "foreignServiceJwt",
  "deviceToken",
];

const CASE_MEMBERS = [
  "id",
  "title",
  "checks",
  "profiles",
  "apis",
  "targets",
  "script",
  "steps",
  "hookCalls",
  "boot",
];
const HTTP_CASE_MEMBERS = ["apis", "script", "steps", "hookCalls"];
const SCOPED_CHECK_MEMBERS = ["id", "targets"];
const BOOT_MEMBERS = ["variant", "outcome", "diagnostic"];
const STEP_MEMBERS = ["title", "waitForHookCall", "request", "background", "capture", "expect"];
const SCRIPT_STEP_MEMBERS = ["title", "script"];
const REQUEST_MEMBERS = [
  "method",
  "path",
  "query",
  "headers",
  "body",
  "bodyText",
  "compress",
  "cutCompressedBytes",
  "compressedMembers",
  "trailingText",
  "sign",
];
const SIGN_MEMBERS = ["scheme", "header", "secret", "ageSeconds"];
const EXPECT_MEMBERS = ["status", "headers", "body", "bodyText", "absent", "logLines"];
const BODY_CAPTURE_MEMBERS = ["body"];
const BODY_TEXT_CAPTURE_MEMBERS = ["bodyText"];
const HEADER_CAPTURE_MEMBERS = ["header", "pattern"];
const HEADER_EXPECTATION_MEMBERS = ["equals", "contains", "excludes", "absent"];
const LOG_LINES_MEMBERS = ["contains", "excludes"];

/** A case file that does not follow the format, named by its source and the JSON pointer of the fault. */
export class SuiteCaseError extends Error {
  constructor(source: string, pointer: string, problem: string) {
    super(`http-suite: ${source} at '${pointer}': ${problem}`);
    this.name = "SuiteCaseError";
  }
}

/** Reads one parsed case file; `source` names it in errors. Every member is checked, an unknown one refused. */
export function parseSuiteCase(value: unknown, source: string): SuiteCase {
  const reader: JsonReader = {
    fail: (pointer, problem) => {
      throw new SuiteCaseError(source, pointer, problem);
    },
  };
  const object = objectAt(reader, value, "", CASE_MEMBERS);
  const header = {
    id: patternAt(reader, object.id, "/id", CASE_ID),
    title: stringAt(reader, object.title, "/title"),
    checks: arrayAt(reader, object.checks, "/checks").map((check, index) =>
      readCheck(reader, check, `/checks/${index}`),
    ),
    profiles: readProfiles(reader, object.profiles),
    ...(object.targets === undefined ? {} : { targets: readCaseTargets(reader, object.targets) }),
  };

  if (header.profiles.includes(BOOT_PROFILE)) return readBootCase(reader, object, header);

  if (object.boot !== undefined) {
    reader.fail("/boot", "a case with `boot` runs in the `boot` profile only");
  }

  const steps = arrayAt(reader, object.steps, "/steps").map((step, index) =>
    readStep(reader, step, `/steps/${index}`),
  );

  if (steps.length === 0) reader.fail("/steps", "a case has at least one step");

  return {
    ...header,
    ...(object.apis === undefined ? {} : { apis: readApis(reader, object.apis) }),
    ...(object.script === undefined
      ? {}
      : { script: readSampleAppScript(reader, object.script, "/script") }),
    steps,
    ...(object.hookCalls === undefined
      ? {}
      : { hookCalls: readHookCalls(reader, object.hookCalls) }),
  };
}

type CaseHeader = Pick<SuiteCase, "id" | "title" | "checks" | "profiles" | "targets">;

function readCaseTargets(reader: JsonReader, value: unknown): string[] {
  const targets = arrayAt(reader, value, "/targets").map((target, index) =>
    patternAt(reader, target, `/targets/${index}`, TARGET_NAME),
  );

  if (targets.length === 0) {
    reader.fail(
      "/targets",
      "a case names at least one target; leave `targets` out for every target",
    );
  }

  return targets;
}

// The boot profile starts the sample app and sends no request, so a boot case is in no other profile.
function readBootCase(
  reader: JsonReader,
  object: Readonly<Record<string, unknown>>,
  header: CaseHeader,
): SuiteCase {
  if (header.profiles.length > 1) {
    reader.fail("/profiles", "a boot case runs in the `boot` profile only");
  }

  for (const member of HTTP_CASE_MEMBERS) {
    if (object[member] !== undefined) {
      reader.fail(`/${member}`, `a boot case holds \`boot\` in place of \`${member}\``);
    }
  }

  return { ...header, steps: [], boot: readBootExpectation(reader, object.boot) };
}

function readBootExpectation(reader: JsonReader, value: unknown): BootExpectation {
  const object = objectAt(reader, value, "/boot", BOOT_MEMBERS);
  const variant = stringAt(reader, object.variant, "/boot/variant");
  const outcome = stringAt(reader, object.outcome, "/boot/outcome");

  if (!isBootVariant(variant)) {
    return reader.fail(
      "/boot/variant",
      `not a boot variant; use one of ${BOOT_VARIANTS.join(", ")}`,
    );
  }

  if (outcome === "starts") {
    if (object.diagnostic !== undefined) {
      reader.fail("/boot/diagnostic", "an app that starts writes no diagnostic");
    }

    return { variant, outcome };
  }

  if (outcome !== "refuses") {
    return reader.fail("/boot/outcome", "`outcome` is `starts` or `refuses`");
  }

  const diagnostic = arrayAt(reader, object.diagnostic, "/boot/diagnostic").map((text, index) =>
    stringAt(reader, text, `/boot/diagnostic/${index}`),
  );

  if (diagnostic.length === 0) {
    reader.fail("/boot/diagnostic", "a refusal names its diagnostic with at least one text");
  }

  return { variant, outcome, diagnostic };
}

function readCheck(reader: JsonReader, value: unknown, pointer: string): ScopedCheck {
  if (typeof value === "string") return { id: patternAt(reader, value, pointer, CHECK_ID) };

  const object = objectAt(reader, value, pointer, SCOPED_CHECK_MEMBERS);
  const targets = arrayAt(reader, object.targets, `${pointer}/targets`).map((target, index) =>
    patternAt(reader, target, `${pointer}/targets/${index}`, TARGET_NAME),
  );

  if (targets.length === 0) {
    reader.fail(
      `${pointer}/targets`,
      "a scoped check names at least one target; write an id alone for every target",
    );
  }

  return { id: patternAt(reader, object.id, `${pointer}/id`, CHECK_ID), targets };
}

function readProfiles(reader: JsonReader, value: unknown): SuiteProfile[] {
  const profiles = arrayAt(reader, value, "/profiles").map((profile, index) =>
    patternAt(reader, profile, `/profiles/${index}`, PROFILE),
  );

  if (profiles.length === 0) reader.fail("/profiles", "a case runs in at least one profile");

  return profiles.filter(isSuiteProfile);
}

function isSuiteProfile(profile: string): profile is SuiteProfile {
  return PROFILE.test(profile);
}

function readApis(reader: JsonReader, value: unknown): string[] {
  const apis = arrayAt(reader, value, "/apis").map((api, index) =>
    patternAt(reader, api, `/apis/${index}`, API_NAME),
  );

  if (apis.length === 0)
    reader.fail("/apis", "`apis` names at least one api; leave it out otherwise");

  return apis;
}

function readHookCalls(reader: JsonReader, value: unknown): RecordedHookCall[] {
  return arrayAt(reader, value, "/hookCalls").map((call, index) =>
    readRecordedHookCall(reader, call, `/hookCalls/${index}`),
  );
}

function readStep(reader: JsonReader, value: unknown, pointer: string): CaseStep {
  const isScriptLoad = typeof value === "object" && value !== null && "script" in value;

  if (isScriptLoad) return readScriptStep(reader, value, pointer);

  const object = objectAt(reader, value, pointer, STEP_MEMBERS);

  if (object.background !== undefined && object.background !== true) {
    reader.fail(`${pointer}/background`, "`background` is `true`; leave it out otherwise");
  }

  if (object.background === true && object.capture !== undefined) {
    reader.fail(
      `${pointer}/capture`,
      "a background step captures nothing: its response comes after the later steps",
    );
  }

  return {
    ...(object.title === undefined
      ? {}
      : { title: stringAt(reader, object.title, `${pointer}/title`) }),
    ...(object.waitForHookCall === undefined
      ? {}
      : {
          waitForHookCall: readRecordedHookCall(
            reader,
            object.waitForHookCall,
            `${pointer}/waitForHookCall`,
          ),
        }),
    request: readRequest(reader, object.request, `${pointer}/request`),
    ...(object.background === true ? { background: true } : {}),
    ...(object.capture === undefined
      ? {}
      : { capture: readCaptures(reader, object.capture, `${pointer}/capture`) }),
    expect: readExpectation(reader, object.expect, `${pointer}/expect`),
  };
}

function readScriptStep(reader: JsonReader, value: unknown, pointer: string): ScriptStep {
  const object = objectAt(reader, value, pointer, SCRIPT_STEP_MEMBERS);

  return {
    ...(object.title === undefined
      ? {}
      : { title: stringAt(reader, object.title, `${pointer}/title`) }),
    script: readSampleAppScript(reader, object.script, `${pointer}/script`),
  };
}

function readCaptures(
  reader: JsonReader,
  value: unknown,
  pointer: string,
): Record<string, CaptureSource> {
  const object = objectAt(reader, value, pointer, undefined);

  return Object.fromEntries(
    Object.entries(object).map(([name, source]) => {
      if (CREDENTIAL_VARIABLES.includes(name)) {
        reader.fail(`${pointer}/${name}`, "a capture cannot take the name of a credential");
      }

      return [name, readCaptureSource(reader, source, `${pointer}/${name}`)];
    }),
  );
}

function readCaptureSource(reader: JsonReader, value: unknown, pointer: string): CaptureSource {
  const isBodyTextCapture = typeof value === "object" && value !== null && "bodyText" in value;

  if (isBodyTextCapture) {
    const object = objectAt(reader, value, pointer, BODY_TEXT_CAPTURE_MEMBERS);

    if (object.bodyText !== true) {
      reader.fail(`${pointer}/bodyText`, "`bodyText` is `true`, the body's exact text");
    }

    return { bodyText: true };
  }

  const isBodyCapture = typeof value === "object" && value !== null && "body" in value;
  const object = objectAt(
    reader,
    value,
    pointer,
    isBodyCapture ? BODY_CAPTURE_MEMBERS : HEADER_CAPTURE_MEMBERS,
  );

  if (isBodyCapture) return { body: stringAt(reader, object.body, `${pointer}/body`) };

  const pattern = stringAt(reader, object.pattern, `${pointer}/pattern`);

  if (capturingGroupCount(reader, pattern, `${pointer}/pattern`) === 0) {
    reader.fail(
      `${pointer}/pattern`,
      "the pattern holds a capturing group, whose text is captured",
    );
  }

  return {
    header: patternAt(reader, object.header, `${pointer}/header`, LOWERCASE_HEADER),
    pattern,
  };
}

// An empty alternative makes any pattern match the empty string, so the match lists every group.
function capturingGroupCount(reader: JsonReader, pattern: string, pointer: string): number {
  try {
    return (new RegExp(`${pattern}|`).exec("")?.length ?? 1) - 1;
  } catch (error) {
    return reader.fail(
      pointer,
      `not a regular expression: ${error instanceof Error ? error.message : String(error)}`,
    );
  }
}

function readRequest(reader: JsonReader, value: unknown, pointer: string): StepRequest {
  const object = objectAt(reader, value, pointer, REQUEST_MEMBERS);
  const path = stringAt(reader, object.path, `${pointer}/path`);

  // A path that is one placeholder holds a link a response wrote (`{{nextPage}}`), resolved against its request URL.
  if (!path.startsWith("/") && !WHOLE_PLACEHOLDER.test(path)) {
    reader.fail(`${pointer}/path`, "a path starts with '/' or is one placeholder");
  }

  if (object.body !== undefined && object.bodyText !== undefined) {
    reader.fail(pointer, "a request sends either `body` or `bodyText`, not both");
  }

  if (object.compress !== undefined && object.body === undefined && object.bodyText === undefined) {
    reader.fail(`${pointer}/compress`, "`compress` needs a `body` or `bodyText` to compress");
  }

  if (object.cutCompressedBytes !== undefined && object.compress === undefined) {
    reader.fail(`${pointer}/cutCompressedBytes`, "`cutCompressedBytes` needs `compress`");
  }

  if (object.compressedMembers !== undefined && object.compress === undefined) {
    reader.fail(`${pointer}/compressedMembers`, "`compressedMembers` needs `compress`");
  }

  if (object.trailingText !== undefined && object.compress === undefined) {
    reader.fail(`${pointer}/trailingText`, "`trailingText` needs `compress`");
  }

  return {
    method: patternAt(reader, object.method, `${pointer}/method`, HTTP_METHOD),
    path,
    ...(object.query === undefined
      ? {}
      : { query: jsonObjectAt(reader, object.query, `${pointer}/query`) }),
    ...(object.headers === undefined
      ? {}
      : { headers: readHeaders(reader, object.headers, `${pointer}/headers`) }),
    ...(object.body === undefined ? {} : { body: jsonAt(reader, object.body, `${pointer}/body`) }),
    ...(object.bodyText === undefined
      ? {}
      : { bodyText: stringAt(reader, object.bodyText, `${pointer}/bodyText`) }),
    ...(object.compress === undefined
      ? {}
      : { compress: readBodyCoding(reader, object.compress, `${pointer}/compress`) }),
    ...(object.cutCompressedBytes === undefined
      ? {}
      : {
          cutCompressedBytes: cutBytesAt(
            reader,
            object.cutCompressedBytes,
            `${pointer}/cutCompressedBytes`,
          ),
        }),
    ...(object.compressedMembers === undefined
      ? {}
      : {
          compressedMembers: memberCountAt(
            reader,
            object.compressedMembers,
            `${pointer}/compressedMembers`,
          ),
        }),
    ...(object.trailingText === undefined
      ? {}
      : { trailingText: stringAt(reader, object.trailingText, `${pointer}/trailingText`) }),
    ...(object.sign === undefined
      ? {}
      : { sign: readSignature(reader, object.sign, `${pointer}/sign`) }),
  };
}

function cutBytesAt(reader: JsonReader, value: unknown, pointer: string): number {
  if (!Number.isInteger(value) || Number(value) < 1) {
    reader.fail(pointer, "`cutCompressedBytes` is a whole number of bytes, 1 or more");
  }

  return Number(value);
}

function memberCountAt(reader: JsonReader, value: unknown, pointer: string): number {
  if (!Number.isInteger(value) || Number(value) < 2) {
    reader.fail(pointer, "`compressedMembers` is a whole number of members, 2 or more");
  }

  return Number(value);
}

function readBodyCoding(reader: JsonReader, value: unknown, pointer: string): BodyCoding {
  const coding = stringAt(reader, value, pointer);
  const known = BODY_CODINGS.find((each) => each === coding);

  if (known === undefined) {
    return reader.fail(pointer, `the coding is one of ${BODY_CODINGS.join(", ")}`);
  }

  return known;
}

function readSignature(reader: JsonReader, value: unknown, pointer: string): RequestSignature {
  const object = objectAt(reader, value, pointer, SIGN_MEMBERS);

  return {
    scheme: stringAt(reader, object.scheme, `${pointer}/scheme`),
    header: patternAt(reader, object.header, `${pointer}/header`, LOWERCASE_HEADER),
    secret: stringAt(reader, object.secret, `${pointer}/secret`),
    ...(object.ageSeconds === undefined
      ? {}
      : { ageSeconds: ageSecondsAt(reader, object.ageSeconds, `${pointer}/ageSeconds`) }),
  };
}

function ageSecondsAt(reader: JsonReader, value: unknown, pointer: string): number {
  if (!Number.isInteger(value) || Number(value) < 0) {
    reader.fail(pointer, "`ageSeconds` is a whole number of seconds, 0 or more");
  }

  return Number(value);
}

function readHeaders(reader: JsonReader, value: unknown, pointer: string): Record<string, string> {
  const headers = stringMapAt(reader, value, pointer);

  for (const name of Object.keys(headers)) {
    if (!LOWERCASE_HEADER.test(name))
      reader.fail(`${pointer}/${name}`, "header names are lowercase");
  }

  return headers;
}

function readExpectation(reader: JsonReader, value: unknown, pointer: string): StepExpectation {
  const object = objectAt(reader, value, pointer, EXPECT_MEMBERS);

  if (object.body !== undefined && object.bodyText !== undefined) {
    reader.fail(pointer, "an expectation checks either `body` or `bodyText`, not both");
  }

  return {
    status: statusAt(reader, object.status, `${pointer}/status`),
    ...(object.headers === undefined
      ? {}
      : { headers: readHeaderExpectations(reader, object.headers, `${pointer}/headers`) }),
    ...(object.body === undefined ? {} : { body: jsonAt(reader, object.body, `${pointer}/body`) }),
    ...(object.bodyText === undefined
      ? {}
      : { bodyText: stringAt(reader, object.bodyText, `${pointer}/bodyText`) }),
    ...(object.absent === undefined
      ? {}
      : { absent: readAbsentPointers(reader, object.absent, `${pointer}/absent`) }),
    ...(object.logLines === undefined
      ? {}
      : { logLines: readLogLinesExpectation(reader, object.logLines, `${pointer}/logLines`) }),
  };
}

function readLogLinesExpectation(
  reader: JsonReader,
  value: unknown,
  pointer: string,
): LogLinesExpectation {
  const object = objectAt(reader, value, pointer, LOG_LINES_MEMBERS);

  if (object.contains === undefined && object.excludes === undefined) {
    reader.fail(pointer, "a log lines expectation holds `contains`, `excludes` or both");
  }

  return {
    ...(object.contains === undefined
      ? {}
      : { contains: readTexts(reader, object.contains, `${pointer}/contains`) }),
    ...(object.excludes === undefined
      ? {}
      : { excludes: readTexts(reader, object.excludes, `${pointer}/excludes`) }),
  };
}

function readTexts(reader: JsonReader, value: unknown, pointer: string): string[] {
  const texts = arrayAt(reader, value, pointer);

  if (texts.length === 0) reader.fail(pointer, "the list holds at least one text");

  return texts.map((text, index) => {
    const read = stringAt(reader, text, `${pointer}/${index}`);

    if (read === "") reader.fail(`${pointer}/${index}`, "a text is not empty");

    return read;
  });
}

function readAbsentPointers(reader: JsonReader, value: unknown, pointer: string): string[] {
  const pointers = arrayAt(reader, value, pointer);

  if (pointers.length === 0) reader.fail(pointer, "`absent` lists at least one JSON pointer");

  return pointers.map((item, index) => {
    const absentPointer = stringAt(reader, item, `${pointer}/${index}`);

    if (!absentPointer.startsWith("/")) {
      reader.fail(`${pointer}/${index}`, "a JSON pointer to a member starts with `/`");
    }

    return absentPointer;
  });
}

function readHeaderExpectations(
  reader: JsonReader,
  value: unknown,
  pointer: string,
): Record<string, HeaderExpectation> {
  const object = objectAt(reader, value, pointer, undefined);

  return Object.fromEntries(
    Object.entries(object).map(([name, expectation]) => {
      if (!LOWERCASE_HEADER.test(name))
        reader.fail(`${pointer}/${name}`, "header names are lowercase");

      return [name, readHeaderExpectation(reader, expectation, `${pointer}/${name}`)];
    }),
  );
}

function readHeaderExpectation(
  reader: JsonReader,
  value: unknown,
  pointer: string,
): HeaderExpectation {
  const object = objectAt(reader, value, pointer, HEADER_EXPECTATION_MEMBERS);

  if (Object.keys(object).length !== 1) {
    reader.fail(
      pointer,
      "a header expectation holds one of `equals`, `contains`, `excludes`, `absent`",
    );
  }

  if (object.absent !== undefined && object.absent !== true) {
    reader.fail(`${pointer}/absent`, "`absent` is `true`");
  }

  if (Array.isArray(object.contains) && object.contains.length === 0) {
    reader.fail(`${pointer}/contains`, "`contains` lists at least one text");
  }

  return {
    ...(object.equals === undefined
      ? {}
      : { equals: stringAt(reader, object.equals, `${pointer}/equals`) }),
    ...(object.contains === undefined
      ? {}
      : {
          contains: arrayAt(reader, object.contains, `${pointer}/contains`).map((part, index) =>
            stringAt(reader, part, `${pointer}/contains/${index}`),
          ),
        }),
    ...(object.excludes === undefined
      ? {}
      : { excludes: stringAt(reader, object.excludes, `${pointer}/excludes`) }),
    ...(object.absent === true ? { absent: true } : {}),
  };
}
