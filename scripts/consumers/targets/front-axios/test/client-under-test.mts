// The client suite's clients under test: the generated axios clients, each sent through an axios instance of
// its own by the adapter generated beside it. A step is called as on the fetch client.
import axios from "axios";
import {
  createClient as createTasksClient,
  fetchOfAxios as fetchOfTasksAxios,
} from "../generated/axios-client/tasks/index.js";
import {
  createClient as createPagingClient,
  fetchOfAxios as fetchOfPagingAxios,
} from "../generated/axios-client/tasksPaging/index.js";
import {
  createClient as createTasksServiceClient,
  fetchOfAxios as fetchOfTasksServiceAxios,
} from "../generated/axios-client/tasksService/index.js";
import {
  createClient as createResponsesClient,
  fetchOfAxios as fetchOfResponsesAxios,
} from "../generated/axios-client-responses/tasksResponses/index.js";
import {
  type ClientSettings,
  callClientMethod,
  clientSettings,
  entryOfApi,
  type Outcome,
  type Step,
} from "./client-step.mjs";

const CLIENTS: Readonly<Record<string, (settings: ClientSettings) => object>> = {
  tasks: (settings) => createTasksClient({ ...settings, fetch: fetchOfTasksAxios(axios.create()) }),
  tasksService: (settings) =>
    createTasksServiceClient({ ...settings, fetch: fetchOfTasksServiceAxios(axios.create()) }),
  tasksPaging: (settings) =>
    createPagingClient({ ...settings, fetch: fetchOfPagingAxios(axios.create()) }),
  tasksResponses: (settings) =>
    createResponsesClient({ ...settings, fetch: fetchOfResponsesAxios(axios.create()) }),
};

export function callStep(serverUrl: string, step: Step): Promise<Outcome> {
  const createClient = entryOfApi(CLIENTS, step);

  return callClientMethod(createClient(clientSettings(serverUrl, step)), step);
}
