// Where the app input rules of the `input-rules` case point their refusals, as the sample app's library hands them.

/**
 * Where the case's cross-member rule and unnamed rule point: the body root, or, on a library without a rule on the
 * whole object (class-validator), the member that carries each rule (ADR 0028 section 4).
 */
export interface InputRulePointers {
  readonly crossMember: string;
  readonly unnamed: string;
}

/** The body root, where a library with object rules points both. */
export const ROOT_INPUT_RULE_POINTERS: InputRulePointers = { crossMember: "", unnamed: "" };
