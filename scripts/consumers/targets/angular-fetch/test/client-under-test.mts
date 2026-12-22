// The client suite's clients under test: the fetchers of the generated Angular api services, whose requests go
// through `httpClientFetch` over a real `HttpClient` with its fetch backend. A read calls its query's fetcher and
// a write its mutation's, without retry. No DOM is needed: the root injector is TestBed's, on a platform of its own.
// The packages are partially compiled, so the compiler is imported first.
import "@angular/compiler";
import { provideHttpClient } from "@angular/common/http";
import {
  createEnvironmentInjector,
  createPlatformFactory,
  EnvironmentInjector,
  type Provider,
  type ProviderToken,
} from "@angular/core";
import { TestBed } from "@angular/core/testing";
import { BrowserModule } from "@angular/platform-browser";
import { ContractError as TasksContractError } from "../generated/client/tasks/index.js";
import { ContractError as TasksServiceContractError } from "../generated/client/tasksService/index.js";
import { ContractError as PagingContractError } from "../generated/client-suite-paging/tasksPaging/index.js";
import {
  provideTasksPagingApi,
  TasksPagingApi,
} from "../generated/client-suite-queries-paging/tasksPaging/index.js";
import {
  provideTasksResponsesApi,
  TasksResponsesApi,
} from "../generated/client-suite-queries-responses/tasksResponses/index.js";
import { ContractError as ResponsesContractError } from "../generated/client-suite-responses/tasksResponses/index.js";
import { provideTasksApi, TasksApi } from "../generated/queries/tasks/index.js";
import {
  provideTasksServiceApi,
  TasksServiceApi,
} from "../generated/queries/tasksService/index.js";
import {
  type ClientSettings,
  callOptionsOf,
  callQueryFunction,
  clientSettings,
  entryOfApi,
  isRecord,
  type Outcome,
  type QueryContractError,
  type Step,
} from "./client-step.mjs";

interface ServedApi {
  readonly provide: (config: ClientSettings) => Provider[];
  readonly service: ProviderToken<{ readonly queries: object }>;
  readonly ContractError: QueryContractError;
}

const APIS: Readonly<Record<string, ServedApi>> = {
  tasks: { provide: provideTasksApi, service: TasksApi, ContractError: TasksContractError },
  tasksService: {
    provide: provideTasksServiceApi,
    service: TasksServiceApi,
    ContractError: TasksServiceContractError,
  },
  tasksPaging: {
    provide: provideTasksPagingApi,
    service: TasksPagingApi,
    ContractError: PagingContractError,
  },
  tasksResponses: {
    provide: provideTasksResponsesApi,
    service: TasksResponsesApi,
    ContractError: ResponsesContractError,
  },
};

TestBed.initTestEnvironment(BrowserModule, createPlatformFactory(null, "client-suite")());

export async function callStep(serverUrl: string, step: Step): Promise<Outcome> {
  const api = entryOfApi(APIS, step);
  const injector = createEnvironmentInjector(
    [provideHttpClient(), api.provide(clientSettings(serverUrl, step))],
    TestBed.inject(EnvironmentInjector),
  );

  try {
    const { queries } = injector.get(api.service);

    return await callQueryFunction(step, fetcherRun(queries, step), api.ContractError);
  } finally {
    injector.destroy();
  }
}

// The step's read or write through its fetcher, or undefined when its operation has no options.
function fetcherRun(queries: object, step: Step): (() => Promise<unknown>) | undefined {
  const request = step.input ?? {};
  const call = callOptionsOf(step);
  const readOptions: unknown = Reflect.get(queries, `${step.operation}Options`);

  if (typeof readOptions === "function") {
    return () =>
      runFetcher(Reflect.apply(readOptions, queries, [request, call]), [
        new AbortController().signal,
      ]);
  }

  const writeOptions: unknown = Reflect.get(queries, `${step.operation}MutationOptions`);

  if (typeof writeOptions !== "function") return undefined;

  // The attempt object is what an idempotency key is minted for, one per mutation.
  return () => runFetcher(Reflect.apply(writeOptions, queries, [call]), [request, {}]);
}

async function runFetcher(options: unknown, fetcherArguments: unknown[]): Promise<unknown> {
  if (!isRecord(options) || typeof options.fetcher !== "function") {
    throw new Error("client driver: the query options have no fetcher.");
  }

  return Reflect.apply(options.fetcher, options, fetcherArguments);
}
