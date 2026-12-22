// What the client driver's modules share: the step the fake server serves, the settings of the client that
// runs it and how a call reads in the neutral words of the suite.
export interface Step {
  readonly id: string;
  readonly api: string;
  readonly operation: string;
  readonly input?: unknown;
  readonly clientHeaders?: unknown;
  readonly timeoutMs?: unknown;
}

export type Outcome = Readonly<Record<string, unknown>>;

// What generated query functions throw for a declared error or an unexpected answer.
export type QueryContractError = abstract new (...args: never[]) => { readonly failure: unknown };

export interface ClientSettings {
  readonly baseUrl: string;
  readonly headers?: Record<string, string>;
}

const NOT_MODIFIED = 304;

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isHeaders(value: unknown): value is Record<string, string> {
  return isRecord(value) && Object.values(value).every((header) => typeof header === "string");
}

export function clientSettings(serverUrl: string, step: Step): ClientSettings {
  if (step.clientHeaders === undefined) return { baseUrl: serverUrl };

  if (!isHeaders(step.clientHeaders)) {
    throw new Error(`client driver: step ${step.id} has client headers that are not texts.`);
  }

  return { baseUrl: serverUrl, headers: step.clientHeaders };
}

// The entry of the step's api, in the table of the clients under test.
export function entryOfApi<Entry>(entries: Readonly<Record<string, Entry>>, step: Step): Entry {
  const entry = entries[step.api];

  if (entry === undefined) {
    throw new Error(`client driver: no generated client for the api '${step.api}'.`);
  }

  return entry;
}

export function outcomeOf(result: unknown): Outcome {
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

// A rejected call is an outcome the case may expect; the suite prints the reason when it does not.
export function failedOutcome(error: unknown): Outcome {
  return { kind: "failed", reason: error instanceof Error ? error.message : String(error) };
}

// The call through the client's own method, for a client called as the fetch client is.
export async function callClientMethod(client: object, step: Step): Promise<Outcome> {
  const method: unknown = Reflect.get(client, step.operation);

  if (typeof method !== "function") {
    return { kind: "unsupported", reason: `the client has no method ${step.operation}` };
  }

  const options = step.timeoutMs === undefined ? [] : [{ timeoutMs: step.timeoutMs }];

  try {
    const result: unknown = await Reflect.apply(method, client, [step.input ?? {}, ...options]);

    return outcomeOf(result);
  } catch (error) {
    return failedOutcome(error);
  }
}

// The call options a step gives to a generated query function.
export function callOptionsOf(step: Step): { readonly timeoutMs?: unknown } {
  return step.timeoutMs === undefined ? {} : { timeoutMs: step.timeoutMs };
}

// The call through a generated query function, which throws its ContractError where the client returns a result;
// `run` is undefined when the step's operation has none.
export async function callQueryFunction(
  step: Step,
  run: (() => Promise<unknown>) | undefined,
  ContractError: QueryContractError,
): Promise<Outcome> {
  if (run === undefined) {
    return { kind: "unsupported", reason: `the queries have no options for ${step.operation}` };
  }

  try {
    return outcomeOf(await run());
  } catch (error) {
    if (error instanceof ContractError) return outcomeOf(error.failure);

    return failedOutcome(error);
  }
}
