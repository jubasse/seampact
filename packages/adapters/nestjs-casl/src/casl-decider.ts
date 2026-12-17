// The decide hook that answers a seampact right with a CASL ability.
import type { AnyAbility } from "@casl/ability";
import { subject } from "@casl/ability";
import { permittedFieldsOf } from "@casl/ability/extra";
import { ForbiddenException } from "@nestjs/common";
import type { Awaitable, DecideHook, RequirementRequest } from "@seampact/hooks";
import { type CaslRight, caslRightOf, type RightTable } from "./right-mapping.js";

export interface CaslDeciderOptions<Request extends RequirementRequest = RequirementRequest> {
  /** Builds the ability of the request's principal, which is null for an anonymous caller. */
  readonly abilityFor: (request: Request) => Awaitable<AnyAbility>;
  /** Overrides of the default `<resource>.<action>` mapping, by right name. */
  readonly rights?: RightTable;
}

const POINTER_PREFIX = "/";

/**
 * A decider for the rights of an api: allows when the ability can do the right's action on its subject. A refusal
 * throws the framework's `ForbiddenException`, which the boundary answers with the right's first declared code. A
 * rule (throttle, proof) is not a CASL question and is refused with a message naming it.
 */
export function createCaslDecider<Request extends RequirementRequest = RequirementRequest>(
  options: CaslDeciderOptions<Request>,
): DecideHook<Request> {
  return {
    decide: async (request) => {
      if (request.kind === "rule") {
        throw new Error(
          `seampact-casl answers rights, not rules: register another decider for the rule '${request.name}'`,
        );
      }

      const ability = await options.abilityFor(request);
      const right = caslRightOf(request, options.rights);

      if (!isAllowed(ability, right, request)) throw new ForbiddenException();

      return { allow: true };
    },
  };
}

function isAllowed(ability: AnyAbility, right: CaslRight, request: RequirementRequest): boolean {
  const target = caslSubject(right, request);

  switch (request.purpose.kind) {
    case "route":
      return ability.can(right.action, target);
    case "field":
      return canOnField(ability, right, target, request.purpose.pointer);
    case "sortKey":
      return canOnField(ability, right, target, request.purpose.key);
  }
}

// The loaded record as a copy typed for CASL, so its conditions are checked; else the subject type alone.
function caslSubject(
  right: CaslRight,
  request: RequirementRequest,
): Parameters<typeof subject>[1] | string {
  const record = request.subject?.record;

  if (typeof record !== "object" || record === null) return right.subjectType;

  return subject(right.subjectType, { ...record });
}

// A rule without a field list covers every field, so it lists the asked one.
function canOnField(
  ability: AnyAbility,
  right: CaslRight,
  target: ReturnType<typeof caslSubject>,
  pointerOrKey: string,
): boolean {
  const field = pointerOrKey.startsWith(POINTER_PREFIX)
    ? pointerOrKey.slice(POINTER_PREFIX.length)
    : pointerOrKey;
  const permitted = permittedFieldsOf(ability, right.action, target, {
    fieldsFrom: (rule) => rule.fields ?? [field],
  });

  return permitted.includes(field);
}
