// A NestJS app on the generated `tasks` boundary whose rights and field rights are answered by `@seampact/nestjs-casl`:
// the abilities are built from the principal, and a loader hands the update right the record of the task.
import "reflect-metadata";
import type { AddressInfo } from "node:net";
import { AbilityBuilder, createMongoAbility, type MongoAbility } from "@casl/ability";
import { Controller, Module } from "@nestjs/common";
import { NestFactory } from "@nestjs/core";
import type { NestExpressApplication } from "@nestjs/platform-express";
import { createCaslDecider } from "@seampact/nestjs-casl";
import * as TasksNest from "../generated/server/tasks/index.js";
import type { DeciderRequests } from "../generated/server/tasks/hooks.js";
import type * as Tasks from "../generated/types/tasks/index.js";
import { tasksDeciderHook, tasksHooks } from "../src/hooks.mjs";
import { USER_ID } from "./credentials.mjs";

export const CHANNEL_ID = "10000000-0000-4000-8000-000000000001";
export const OWN_TASK_ID = "20000000-0000-4000-8000-000000000001";
export const OTHER_TASK_ID = "20000000-0000-4000-8000-000000000002";

const OTHER_OWNER_ID = "00000000-0000-4000-8000-0000000000aa";
const OWNER_BY_TASK_ID: Readonly<Record<string, string>> = {
  [OWN_TASK_ID]: USER_ID,
  [OTHER_TASK_ID]: OTHER_OWNER_ID,
};
const CASL_RIGHTS = ["tasks.read", "tasks.update", "tasks.seeEffort"] as const;
const HOST = "127.0.0.1";

// The signed-in sample user reads the channel, updates the tasks it owns and sees the effort of its own task.
function abilityOf(principal: unknown): MongoAbility {
  const { can, build } = new AbilityBuilder<MongoAbility>(createMongoAbility);
  const userId = (principal as { readonly userId?: string } | null)?.userId;

  if (userId === USER_ID) {
    can("read", "channel");
    can("update", "task", { ownerId: USER_ID });
    can("seeEffort", "task", { taskId: OWN_TASK_ID });
  }

  return build();
}

type CaslRequest = DeciderRequests[(typeof CASL_RIGHTS)[number]];

const caslDecider = createCaslDecider<CaslRequest>({
  abilityFor: (request) => abilityOf(request.principal),
});

function task(taskId: string): Tasks.schemas.Task {
  return {
    taskId,
    title: "Estimate the slice",
    state: "open",
    effort: 5,
    version: 1,
    createdAt: "2026-10-18T09:00:00.000Z",
  };
}

@Controller()
class CaslTasksController {
  @TasksNest.listTasks()
  listTasks(@TasksNest.listTasks.input() _input: Tasks.ListTasksInput): Tasks.ListTasksOutput {
    return { status: 200, body: { items: [task(OWN_TASK_ID)] } };
  }

  @TasksNest.searchTasks()
  searchTasks(
    @TasksNest.searchTasks.input() _input: Tasks.SearchTasksInput,
  ): Tasks.SearchTasksOutput {
    return { status: 200, body: { items: [task(OWN_TASK_ID)], total: 1 } };
  }

  @TasksNest.getTask()
  getTask(@TasksNest.getTask.input() input: Tasks.GetTaskInput): Tasks.GetTaskOutput {
    return { status: 200, body: task(input.path.taskId) };
  }

  @TasksNest.updateTask()
  updateTask(@TasksNest.updateTask.input() input: Tasks.UpdateTaskInput): Tasks.UpdateTaskOutput {
    return { status: 200, body: { ...task(input.path.taskId), version: 2 } };
  }
}

@Module({
  imports: [
    TasksNest.SeampactModule.forRoot(
      {
        ...tasksHooks(),
        deciders: [
          { names: CASL_RIGHTS, decider: caslDecider },
          { names: "all" as const, decider: tasksDeciderHook },
        ],
      },
      {
        unboundOperations: "warn",
        loaders: {
          task: (id) => ({ ownerId: OWNER_BY_TASK_ID[String(id)] }),
        },
      },
    ),
  ],
  controllers: [CaslTasksController],
})
class CaslModule {}

export interface RunningCaslServer {
  readonly baseUrl: string;
  close(): Promise<void>;
}

export async function startCaslServer(): Promise<RunningCaslServer> {
  const app = await NestFactory.create<NestExpressApplication>(CaslModule, {
    rawBody: true,
    logger: ["error"],
  });

  app.useBodyParser("json", { strict: false, limit: TasksNest.LARGEST_BODY_LIMIT });
  await app.listen(0, HOST);

  const address = app.getHttpServer().address() as AddressInfo;

  return { baseUrl: `http://${HOST}:${address.port}`, close: () => app.close() };
}
