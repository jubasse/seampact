// The driver of `seampact test client` for the generated fetch client: it reads the steps the fake server
// serves, calls the client once per step and posts what the call gave.
import { createClient as createTasksClient } from "../generated/client/tasks/index.js";
import { createClient as createTasksServiceClient } from "../generated/client/tasksService/index.js";
import { createClient as createPagingClient } from "../generated/client-suite-paging/tasksPaging/index.js";
import { createClient as createResponsesClient } from "../generated/client-suite-responses/tasksResponses/index.js";

const SERVER_URL_VARIABLE = "SEAMPACT_CLIENT_URL";
const STEPS_PATH = "/__seampact/client/steps";
const OUTCOME_PATH = "/__seampact/client/outcome";
const NOT_MODIFIED = 304;

interface ClientSettings {
  readonly baseUrl: string;
  readonly headers?: Record<string, string>;
}

const CLIENTS: Readonly<Record<string, (settings: ClientSettings) => object>> = {
  tasks: createTasksClient,
  tasksService: createTasksServiceClient,
  tasksPaging: createPagingClient,
  tasksResponses: createResponsesClient,
};

interface Step {
  readonly id: string;
  readonly api: string;
  readonly operation: string;
  readonly input?: unknown;
  readonly clientHeaders?: unknown;
  readonly timeoutMs?: unknown;
}

type Outcome = Readonly<Record<string, unknown>>;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isStep(value: unknown): value is Step {
  return (
    isRecord(value) &&
    typeof value.id === "string" &&
    typeof value.api === "string" &&
    typeof value.operation === "string"
  );
}

function isHeaders(value: unknown): value is Record<string, string> {
  return isRecord(value) && Object.values(value).every((header) => typeof header === "string");
}

function clientSettings(serverUrl: string, step: Step): ClientSettings {
  if (step.clientHeaders === undefined) return { baseUrl: serverUrl };

  if (!isHeaders(step.clientHeaders)) {
    throw new Error(`client driver: step ${step.id} has client headers that are not texts.`);
  }

  return { baseUrl: serverUrl, headers: step.clientHeaders };
}

// What the client's result says, in the neutral words of the suite.
function outcomeOf(result: unknown): Outcome {
  if (!isRecord(result)) {
    return { kind: "failed", reason: `the call answered ${JSON.stringify(result)}` };
  }

  if (result.ok === true) {
    const hasBody = result.status !== NOT_MODIFIED && result.body !== undefined;

    return {
      kind: "ok",
      status: result.status,
      ...(hasBody ? { body: result.body } : {}),
      ...("replayed" in result ? { replayed: result.replayed } : {}),
    };
  }

  if (result.unexpected === true) return { kind: "unexpected", status: result.status };

  return {
    kind: "error",
    status: result.status,
    code: result.code,
    ...(result.params === undefined ? {} : { params: result.params }),
  };
}

async function callStep(serverUrl: string, step: Step): Promise<Outcome> {
  const createClient = CLIENTS[step.api];

  if (createClient === undefined) {
    throw new Error(`client driver: no generated client for the api '${step.api}'.`);
  }

  const client = createClient(clientSettings(serverUrl, step));
  const method: unknown = Reflect.get(client, step.operation);

  if (typeof method !== "function") {
    return { kind: "unsupported", reason: `the client has no method ${step.operation}` };
  }

  const options = step.timeoutMs === undefined ? [] : [{ timeoutMs: step.timeoutMs }];

  try {
    const result: unknown = await Reflect.apply(method, client, [step.input ?? {}, ...options]);

    return outcomeOf(result);
  } catch (error) {
    // A rejected call is an outcome the case may expect; the suite prints the reason when it does not.
    return { kind: "failed", reason: error instanceof Error ? error.message : String(error) };
  }
}

async function servedSteps(serverUrl: string): Promise<Step[]> {
  const response = await fetch(`${serverUrl}${STEPS_PATH}`);
  const served: unknown = await response.json();

  if (!isRecord(served) || !Array.isArray(served.steps) || !served.steps.every(isStep)) {
    throw new Error(`client driver: ${STEPS_PATH} answered no list of steps.`);
  }

  return served.steps;
}

async function postOutcome(serverUrl: string, step: Step, outcome: Outcome): Promise<void> {
  const response = await fetch(`${serverUrl}${OUTCOME_PATH}`, {
    method: "POST",
    body: JSON.stringify({ step: step.id, outcome }),
  });

  if (!response.ok) {
    throw new Error(
      `client driver: the server refused the outcome of ${step.id}: ${await response.text()}`,
    );
  }
}

const serverUrl = process.env[SERVER_URL_VARIABLE];

if (serverUrl === undefined) {
  throw new Error(
    `client driver: ${SERVER_URL_VARIABLE} is not set; run it with seampact test client.`,
  );
}

// One call at a time: the server takes a request for the first step without an outcome.
for (const step of await servedSteps(serverUrl)) {
  await postOutcome(serverUrl, step, await callStep(serverUrl, step));
}
