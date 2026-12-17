// How a right of the contract maps to a CASL action and subject type.
import type { RequirementRequest } from "@seampact/hooks";

/** What CASL is asked: an action on a subject type. */
export interface CaslRight {
  readonly action: string;
  readonly subjectType: string;
}

/** Overrides of the default mapping, by right name; a missing member keeps the default. */
export type RightTable = Readonly<Record<string, Partial<CaslRight>>>;

const RIGHT_NAME_SEPARATOR = ".";

/**
 * The CASL right of a request. The default splits the right name `<resource>.<action>` at its last dot: the action
 * is what follows, the subject type is the declared subject's type when the right has one, else the resource. The
 * table overrides either part for a right name.
 */
export function caslRightOf(request: RequirementRequest, table: RightTable | undefined): CaslRight {
  const separator = request.name.lastIndexOf(RIGHT_NAME_SEPARATOR);
  const override =
    table !== undefined && Object.hasOwn(table, request.name) ? table[request.name] : undefined;
  const action =
    override?.action ?? (separator > 0 ? request.name.slice(separator + 1) : undefined);
  const subjectType =
    override?.subjectType ??
    request.subject?.type ??
    (separator > 0 ? request.name.slice(0, separator) : undefined);

  if (action === undefined || subjectType === undefined) {
    throw new Error(
      `seampact-casl: the right '${request.name}' is not '<resource>.<action>'; map it with the 'rights' option: ` +
        `rights: { '${request.name}': { action, subjectType } }`,
    );
  }

  return { action, subjectType };
}
