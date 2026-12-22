// The sample app script: what a case loads through the script control route so the app's hook doubles and handlers
// answer the case's way. The format is language-neutral JSON; sample apps in every language read it with the same
// meaning.
import {
  arrayAt,
  type JsonReader,
  type JsonValue,
  jsonAt,
  objectAt,
  patternAt,
  statusAt,
  stringAt,
} from "./json-reader.mjs";

/** A denial a double answers with: one of the hook's declared error codes and its params. */
export interface ScriptedDenial {
  readonly code: string;
  readonly params?: JsonValue;
}

/** Why the boundary asks the decide hook, as `RequirementRequest.purpose.kind` names it. */
export type DecidePurpose = "route" | "field" | "sortKey";

/**
 * The decide double denies every call for the right or rule `name`, or only the calls of one `purpose` when it is
 * given; any other call answers as the sample app's doubles do without a script.
 */
export interface ScriptedDecision {
  readonly name: string;
  readonly purpose?: DecidePurpose;
  readonly deny: ScriptedDenial;
}

/** The resolve-scope double of one scope kind denies every call with `deny`. */
export interface ScriptedScope {
  readonly deny: ScriptedDenial;
}

/**
 * What a handler answers in place of its own result: a handler result as the server target reads it (`status` and
 * `body`, or `status`, `code` and `params` for a declared error), sent as is even when the operation does not
 * declare it, or an exception with the message `throws`.
 */
export type ScriptedAnswer =
  | {
      readonly status: number;
      readonly body?: JsonValue;
      readonly code?: string;
      readonly params?: JsonValue;
    }
  | { readonly throws: string };

/**
 * The script of one case. `answers` is keyed by `<api>.<operationId>`, the operation as the hooks receive it in
 * `OperationRef`. `hookFailures` is keyed by a hook double's name (`authenticateHookName`, `decideHookName`,
 * `resolveScopeHookName`): that double throws an exception with the given message in place of its answer. The handler
 * of an operation `holds` names records a `hold` call (`HOLD_HOOK_NAME`) and waits, at most `HOLD_LIMIT_MS`, until a
 * script that no longer holds it is loaded, then answers from that script. Every member is optional; an empty script
 * only resets the recorded calls and log lines.
 */
export interface SampleAppScript {
  readonly decisions?: readonly ScriptedDecision[];
  readonly scopes?: Readonly<Record<string, ScriptedScope>>;
  readonly answers?: Readonly<Record<string, ScriptedAnswer>>;
  readonly holds?: readonly string[];
  readonly hookFailures?: Readonly<Record<string, string>>;
}

/** How long a held handler waits for its release before it answers anyway; below the runner's request timeout. */
export const HOLD_LIMIT_MS = 5000;

/** The operation a double records and an answer is keyed by: `<api>.<operationId>`. */
export function operationKey(api: string, operationId: string): string {
  return `${api}.${operationId}`;
}

/** A script the sample app was sent that does not follow the format, named by the JSON pointer of the fault. */
export class SampleAppScriptError extends Error {
  constructor(pointer: string, problem: string) {
    super(`http-suite: the sample app script at '${pointer}': ${problem}`);
    this.name = "SampleAppScriptError";
  }
}

const SCRIPT_MEMBERS = ["decisions", "scopes", "answers", "holds", "hookFailures"];
const DECISION_MEMBERS = ["name", "purpose", "deny"];
const SCOPE_MEMBERS = ["deny"];
const DENIAL_MEMBERS = ["code", "params"];
const RESULT_ANSWER_MEMBERS = ["status", "body", "code", "params"];
const THROWING_ANSWER_MEMBERS = ["throws"];
const DECIDE_PURPOSES: readonly string[] = ["route", "field", "sortKey"];
const OPERATION_KEY = /^[A-Za-z][A-Za-z0-9]*\.[A-Za-z][A-Za-z0-9]*$/;
const FAILING_HOOK_NAME =
  /^(?:authenticate|decide|decide-override|resolve-scope|input-rule):[A-Za-z][A-Za-z0-9.]*$/;

const SCRIPT_READER: JsonReader = {
  fail: (pointer, problem) => {
    throw new SampleAppScriptError(pointer, problem);
  },
};

/** Reads the body of a script control route request; the sample app answers 400 with the error's message. */
export function parseSampleAppScript(value: unknown): SampleAppScript {
  const object = objectAt(SCRIPT_READER, value, "", SCRIPT_MEMBERS);

  return {
    ...(object.decisions === undefined
      ? {}
      : {
          decisions: arrayAt(SCRIPT_READER, object.decisions, "/decisions").map((decision, index) =>
            readDecision(decision, `/decisions/${index}`),
          ),
        }),
    ...(object.scopes === undefined ? {} : { scopes: readScopes(object.scopes, "/scopes") }),
    ...(object.answers === undefined ? {} : { answers: readAnswers(object.answers, "/answers") }),
    ...(object.holds === undefined
      ? {}
      : {
          holds: arrayAt(SCRIPT_READER, object.holds, "/holds").map((held, index) =>
            patternAt(SCRIPT_READER, held, `/holds/${index}`, OPERATION_KEY),
          ),
        }),
    ...(object.hookFailures === undefined
      ? {}
      : { hookFailures: readHookFailures(object.hookFailures, "/hookFailures") }),
  };
}

function readHookFailures(value: unknown, pointer: string): Record<string, string> {
  return Object.fromEntries(
    Object.entries(objectAt(SCRIPT_READER, value, pointer, undefined)).map(([hook, message]) => {
      const failurePointer = `${pointer}/${hook}`;

      patternAt(SCRIPT_READER, hook, failurePointer, FAILING_HOOK_NAME);

      return [hook, stringAt(SCRIPT_READER, message, failurePointer)];
    }),
  );
}

function readDecision(value: unknown, pointer: string): ScriptedDecision {
  const object = objectAt(SCRIPT_READER, value, pointer, DECISION_MEMBERS);

  return {
    name: stringAt(SCRIPT_READER, object.name, `${pointer}/name`),
    ...(object.purpose === undefined
      ? {}
      : { purpose: readPurpose(object.purpose, `${pointer}/purpose`) }),
    deny: readDenial(object.deny, `${pointer}/deny`),
  };
}

function readPurpose(value: unknown, pointer: string): DecidePurpose {
  const purpose = stringAt(SCRIPT_READER, value, pointer);

  if (purpose === "route" || purpose === "field" || purpose === "sortKey") return purpose;

  return SCRIPT_READER.fail(pointer, `the purpose is one of ${DECIDE_PURPOSES.join(", ")}`);
}

function readScopes(value: unknown, pointer: string): Record<string, ScriptedScope> {
  return Object.fromEntries(
    Object.entries(objectAt(SCRIPT_READER, value, pointer, undefined)).map(([scope, entry]) => {
      const object = objectAt(SCRIPT_READER, entry, `${pointer}/${scope}`, SCOPE_MEMBERS);

      return [scope, { deny: readDenial(object.deny, `${pointer}/${scope}/deny`) }];
    }),
  );
}

function readDenial(value: unknown, pointer: string): ScriptedDenial {
  const object = objectAt(SCRIPT_READER, value, pointer, DENIAL_MEMBERS);

  return {
    code: stringAt(SCRIPT_READER, object.code, `${pointer}/code`),
    ...(object.params === undefined
      ? {}
      : { params: jsonAt(SCRIPT_READER, object.params, `${pointer}/params`) }),
  };
}

function readAnswers(value: unknown, pointer: string): Record<string, ScriptedAnswer> {
  return Object.fromEntries(
    Object.entries(objectAt(SCRIPT_READER, value, pointer, undefined)).map(([key, answer]) => {
      const answerPointer = `${pointer}/${key}`;

      patternAt(SCRIPT_READER, key, answerPointer, OPERATION_KEY);

      return [key, readAnswer(answer, answerPointer)];
    }),
  );
}

function readAnswer(value: unknown, pointer: string): ScriptedAnswer {
  const isThrowing = typeof value === "object" && value !== null && "throws" in value;
  const object = objectAt(
    SCRIPT_READER,
    value,
    pointer,
    isThrowing ? THROWING_ANSWER_MEMBERS : RESULT_ANSWER_MEMBERS,
  );

  if (isThrowing) return { throws: stringAt(SCRIPT_READER, object.throws, `${pointer}/throws`) };

  return {
    status: statusAt(SCRIPT_READER, object.status, `${pointer}/status`),
    ...(object.body === undefined
      ? {}
      : { body: jsonAt(SCRIPT_READER, object.body, `${pointer}/body`) }),
    ...(object.code === undefined
      ? {}
      : { code: stringAt(SCRIPT_READER, object.code, `${pointer}/code`) }),
    ...(object.params === undefined
      ? {}
      : { params: jsonAt(SCRIPT_READER, object.params, `${pointer}/params`) }),
  };
}
