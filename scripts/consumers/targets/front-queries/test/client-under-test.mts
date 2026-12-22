// The client suite's clients under test: the TanStack Query options generated over the fetch client. A read goes
// through `fetchQuery` and a write through a `MutationObserver`, on a query client of its own that retries
// nothing; the consumer's `query-library.mts` names the library's classes.
import {
  createClient as createTasksClient,
  ContractError as TasksContractError,
} from "../generated/client/tasks/index.js";
import {
  createClient as createTasksServiceClient,
  ContractError as TasksServiceContractError,
} from "../generated/client/tasksService/index.js";
import {
  createClient as createPagingClient,
  ContractError as PagingContractError,
} from "../generated/client-suite-paging/tasksPaging/index.js";
import { createTasksPagingQueries } from "../generated/client-suite-queries-paging/tasksPaging/index.js";
import { createTasksResponsesQueries } from "../generated/client-suite-queries-responses/tasksResponses/index.js";
import {
  createClient as createResponsesClient,
  ContractError as ResponsesContractError,
} from "../generated/client-suite-responses/tasksResponses/index.js";
import { createTasksQueries } from "../generated/queries/tasks/index.js";
import { createTasksServiceQueries } from "../generated/queries/tasksService/index.js";
import {
  type ClientSettings,
  clientSettings,
  entryOfApi,
  failedOutcome,
  isRecord,
  type Outcome,
  outcomeOf,
  type Step,
} from "./client-step.mjs";
import {
  type FetchQueryOptions,
  MutationObserver,
  type MutationObserverOptions,
  QueryClient,
} from "./query-library.mjs";

type WriteOptions = MutationObserverOptions<unknown, Error, unknown>;

interface QueriedApi {
  readonly createQueries: (settings: ClientSettings) => object;
  // What the query functions throw for a declared error or an unexpected answer.
  readonly ContractError: abstract new (
    ...args: never[]
  ) => { readonly failure: unknown };
}

const APIS: Readonly<Record<string, QueriedApi>> = {
  tasks: {
    createQueries: (settings) => createTasksQueries(createTasksClient(settings)),
    ContractError: TasksContractError,
  },
  tasksService: {
    createQueries: (settings) => createTasksServiceQueries(createTasksServiceClient(settings)),
    ContractError: TasksServiceContractError,
  },
  tasksPaging: {
    createQueries: (settings) => createTasksPagingQueries(createPagingClient(settings)),
    ContractError: PagingContractError,
  },
  tasksResponses: {
    createQueries: (settings) => createTasksResponsesQueries(createResponsesClient(settings)),
    ContractError: ResponsesContractError,
  },
};

export async function callStep(serverUrl: string, step: Step): Promise<Outcome> {
  const api = entryOfApi(APIS, step);
  const queries = api.createQueries(clientSettings(serverUrl, step));
  const queryClient = new QueryClient({
    defaultOptions: { queries: { retry: false }, mutations: { retry: false } },
  });
  const run = libraryRun(queries, queryClient, step);

  if (run === undefined) {
    return { kind: "unsupported", reason: `the queries have no options for ${step.operation}` };
  }

  try {
    return outcomeOf(await run());
  } catch (error) {
    if (error instanceof api.ContractError) return outcomeOf(error.failure);

    return failedOutcome(error);
  } finally {
    queryClient.clear();
  }
}

// The step's read or write through the library, or undefined when its operation has no options.
function libraryRun(
  queries: object,
  queryClient: QueryClient,
  step: Step,
): (() => Promise<unknown>) | undefined {
  const request = step.input ?? {};
  const call = step.timeoutMs === undefined ? {} : { timeoutMs: step.timeoutMs };
  const readOptions: unknown = Reflect.get(queries, `${step.operation}Options`);

  if (typeof readOptions === "function") {
    return () => {
      const options: unknown = Reflect.apply(readOptions, queries, [request, { call }]);

      assertReadOptions(options);

      return queryClient.fetchQuery(options);
    };
  }

  const writeOptions: unknown = Reflect.get(queries, `${step.operation}MutationOptions`);

  if (typeof writeOptions !== "function") return undefined;

  return () => {
    const options: unknown = Reflect.apply(writeOptions, queries, [{ call }]);

    assertWriteOptions(options);

    return new MutationObserver(queryClient, options).mutate(request);
  };
}

function assertReadOptions(options: unknown): asserts options is FetchQueryOptions {
  if (!isRecord(options) || !Array.isArray(options.queryKey) || !("queryFn" in options)) {
    throw new Error("client driver: the query options have no queryKey and queryFn.");
  }
}

function assertWriteOptions(options: unknown): asserts options is WriteOptions {
  if (!isRecord(options) || typeof options.mutationFn !== "function") {
    throw new Error("client driver: the mutation options have no mutationFn.");
  }
}
