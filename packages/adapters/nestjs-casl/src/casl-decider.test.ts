import { AbilityBuilder, createMongoAbility, type MongoAbility } from "@casl/ability";
import { ForbiddenException } from "@nestjs/common";
import type { Purpose, RequirementRequest } from "@seampact/hooks";
import { describe, expect, test } from "vitest";
import { createCaslDecider } from "./casl-decider.js";

type Principal = { readonly id: string; readonly role: "admin" | "member" } | null;

const ROUTE: Purpose = { kind: "route" };

function abilityOf(principal: Principal): MongoAbility {
  const { can, build } = new AbilityBuilder<MongoAbility>(createMongoAbility);

  if (principal?.role === "admin") can("manage", "Task");

  if (principal?.role === "member") {
    can("read", "Task");
    can("update", "Task", { ownerId: principal.id });
    can("delete", "Task", { ownerId: principal.id });
    can("update", "Task", ["title"], { ownerId: { $ne: principal.id } });
  }

  return build();
}

function requestOf(
  name: string,
  principal: Principal,
  extra: Partial<RequirementRequest> = {},
): RequirementRequest {
  return {
    kind: "right",
    name,
    principal,
    scopes: [],
    purpose: ROUTE,
    operation: { kind: "httpOperation", api: "tasks", id: "updateTask" },
    request: { method: "PATCH", path: "/tasks/t1", headers: {} },
    extensions: { requirement: {}, operation: {} },
    ...extra,
  };
}

const decider = createCaslDecider({
  abilityFor: (request) => abilityOf(request.principal as Principal),
});

async function outcomeOf(request: RequirementRequest): Promise<"allow" | "deny"> {
  const outcome: unknown = await Promise.resolve(decider.decide(request)).catch(
    (error: unknown) => error,
  );

  if (outcome instanceof ForbiddenException) return "deny";

  return (outcome as { allow?: boolean }).allow === true ? "allow" : "deny";
}

describe("the default right mapping", () => {
  test("splits '<resource>.<action>' into the action and the subject type of the resource", async () => {
    const admin: Principal = { id: "u1", role: "admin" };

    expect(await outcomeOf(requestOf("Task.update", admin))).toBe("allow");
    expect(await outcomeOf(requestOf("Task.read", { id: "u2", role: "member" }))).toBe("allow");
    expect(await outcomeOf(requestOf("Task.purge", { id: "u2", role: "member" }))).toBe("deny");
  });

  test("takes the subject type of the declared subject over the resource", async () => {
    const request = requestOf(
      "tasks.read",
      { id: "u2", role: "member" },
      {
        subject: { type: "Task", id: "t1" },
      },
    );

    expect(await outcomeOf(request)).toBe("allow");
  });

  test("a table entry overrides the action and the subject type of a right", async () => {
    const mapped = createCaslDecider({
      abilityFor: (request) => abilityOf(request.principal as Principal),
      rights: { "tasks.archive": { action: "update", subjectType: "Task" } },
    });
    const member: Principal = { id: "u2", role: "member" };
    const record = { subject: { type: "Task", id: "t1", record: { ownerId: "u2" } } };

    expect(await mapped.decide(requestOf("tasks.archive", member, record))).toEqual({
      allow: true,
    });
  });

  test("a right that is not '<resource>.<action>' and has no table entry is refused by name", async () => {
    await expect(decider.decide(requestOf("archive", null))).rejects.toThrow(
      "the right 'archive' is not '<resource>.<action>'",
    );
  });
});

describe("the decision", () => {
  test("a refusal throws the framework's forbidden exception, so the boundary answers the first declared code", async () => {
    await expect(
      decider.decide(requestOf("Task.update", { id: "u2", role: "member" })),
    ).resolves.toEqual({
      allow: true,
    });
    await expect(
      decider.decide(requestOf("Task.purge", { id: "u2", role: "member" })),
    ).rejects.toBeInstanceOf(ForbiddenException);
  });

  test("an anonymous caller is answered with the ability built for a null principal", async () => {
    expect(await outcomeOf(requestOf("Task.read", null))).toBe("deny");
  });

  test("an own-record condition is checked against the loaded record", async () => {
    const member: Principal = { id: "u2", role: "member" };
    const own = { subject: { type: "Task", id: "t1", record: { ownerId: "u2" } } };
    const other = { subject: { type: "Task", id: "t2", record: { ownerId: "u9" } } };

    expect(await outcomeOf(requestOf("Task.delete", member, own))).toBe("allow");
    expect(await outcomeOf(requestOf("Task.delete", member, other))).toBe("deny");
  });

  test("the loaded record is not changed by the check", async () => {
    const record = { ownerId: "u2" };

    await decider.decide(
      requestOf(
        "Task.update",
        { id: "u2", role: "member" },
        {
          subject: { type: "Task", id: "t1", record },
        },
      ),
    );

    expect(Object.keys(record)).toEqual(["ownerId"]);
    expect(Object.getOwnPropertySymbols(record)).toEqual([]);
  });

  test("a rule is refused with a message naming it", async () => {
    await expect(decider.decide(requestOf("tasks.burst", null, { kind: "rule" }))).rejects.toThrow(
      "answers rights, not rules: register another decider for the rule 'tasks.burst'",
    );
  });
});

describe("field rights", () => {
  const member: Principal = { id: "u2", role: "member" };
  const other = { subject: { type: "Task", id: "t2", record: { ownerId: "u9" } } };
  const own = { subject: { type: "Task", id: "t1", record: { ownerId: "u2" } } };

  test("a field outside a rule's field list is refused, a listed one allowed", async () => {
    const field = (pointer: string): Purpose => ({ kind: "field", pointer, direction: "input" });

    expect(
      await outcomeOf(requestOf("Task.update", member, { ...other, purpose: field("/title") })),
    ).toBe("allow");
    expect(
      await outcomeOf(requestOf("Task.update", member, { ...other, purpose: field("/effort") })),
    ).toBe("deny");
  });

  test("a rule without a field list covers every field", async () => {
    const purpose: Purpose = { kind: "field", pointer: "/effort", direction: "input" };

    expect(await outcomeOf(requestOf("Task.update", member, { ...own, purpose }))).toBe("allow");
  });

  test("a sort key is asked like a field", async () => {
    const purpose: Purpose = { kind: "sortKey", key: "effort" };

    expect(await outcomeOf(requestOf("Task.update", member, { ...other, purpose }))).toBe("deny");
  });
});
