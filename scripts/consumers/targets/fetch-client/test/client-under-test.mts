// What differs per client under test: how a step is called and read. An overlay that drives another client
// replaces this module and keeps the protocol loop of `client-driver.mts`.
import { createClient as createTasksClient } from "../generated/client/tasks/index.js";
import { createClient as createTasksServiceClient } from "../generated/client/tasksService/index.js";
import { createClient as createPagingClient } from "../generated/client-suite-paging/tasksPaging/index.js";
import { createClient as createResponsesClient } from "../generated/client-suite-responses/tasksResponses/index.js";
import {
  type ClientSettings,
  callClientMethod,
  clientSettings,
  entryOfApi,
  type Outcome,
  type Step,
} from "./client-step.mjs";

const CLIENTS: Readonly<Record<string, (settings: ClientSettings) => object>> = {
  tasks: createTasksClient,
  tasksService: createTasksServiceClient,
  tasksPaging: createPagingClient,
  tasksResponses: createResponsesClient,
};

export function callStep(serverUrl: string, step: Step): Promise<Outcome> {
  const createClient = entryOfApi(CLIENTS, step);

  return callClientMethod(createClient(clientSettings(serverUrl, step)), step);
}
