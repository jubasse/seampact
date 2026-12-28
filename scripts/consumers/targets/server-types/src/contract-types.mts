// Compile-time checks of the generated types every Node server consumer shares: the consumer's typecheck fails when a
// line marked `@ts-expect-error` type-checks, or when any other line does not.
import type { createClient } from "../generated/client/tasks/client.js";
import type * as Server from "../generated/server/tasks/index.js";
import * as Tasks from "../generated/types/tasks/index.js";

declare const task: Tasks.schemas.Task;

export class DeclaredReturns implements Pick<Server.TasksEndpoints, "getTask"> {
  getTask(input: Tasks.GetTaskInput) {
    if (input.path.taskId === "") {
      return { status: Tasks.Status.NotFound, code: Tasks.ErrorCode.ApiNotFound };
    }

    return { status: Tasks.Status.Ok, body: task };
  }
}

export class UndeclaredCode implements Pick<Server.TasksEndpoints, "getTask"> {
  // @ts-expect-error getTask declares no such code
  getTask(_input: Tasks.GetTaskInput) {
    return { status: Tasks.Status.NotFound, code: "api.nope" };
  }
}

export class UndeclaredStatus implements Pick<Server.TasksEndpoints, "getTask"> {
  // @ts-expect-error getTask declares no 201, a status other operations of the api declare
  getTask(_input: Tasks.GetTaskInput) {
    return { status: Tasks.Status.Created, body: task };
  }
}

export class WrongBody implements Pick<Server.TasksEndpoints, "getTask"> {
  // @ts-expect-error the body of getTask's 200 is a task
  getTask(_input: Tasks.GetTaskInput) {
    return { status: Tasks.Status.Ok, body: 5 };
  }
}

type RolesParams = NonNullable<Server.DeciderRequests["roles"]["params"]>;
type RecentAuthParams = NonNullable<Server.DeciderRequests["recentAuth"]["params"]>;
type RightParams = NonNullable<Server.DeciderRequests["tasks.read"]["params"]>;
type RuleParams = NonNullable<Server.DeciderRequests["throttle"]["params"]>;

// Both directions: a params type that is `never` would pass one of them.
type SameType<Left, Right> = [Left] extends [Right]
  ? [Right] extends [Left]
    ? true
    : false
  : false;

export const paramsAreTheRights: SameType<RolesParams, Tasks.schemas.RolesParams> = true;
export const paramsAreTheRules: SameType<RecentAuthParams, Tasks.schemas.RecentAuthParams> = true;
export const noRightParams: [RightParams] extends [never] ? true : false = true;
export const noRuleParams: [RuleParams] extends [never] ? true : false = true;

// @ts-expect-error the params of `roles` are typed, so a string is none of them
export const rolesParamsAreNotAnything: RolesParams = "admin";
// @ts-expect-error the params of `recentAuth` are typed, so a string is none of them
export const recentAuthParamsAreNotAnything: RecentAuthParams = "recent";

export function searchByState(client: ReturnType<typeof createClient>) {
  return client.searchTasks({ path: { channelId: "c" }, body: { text: "t", states: ["open"] } });
}

export function searchByAStateOutsideTheEnum(client: ReturnType<typeof createClient>) {
  return client.searchTasks({
    path: { channelId: "c" },
    // @ts-expect-error a request refuses a state outside the enum
    body: { text: "t", states: ["mislaid"] },
  });
}
