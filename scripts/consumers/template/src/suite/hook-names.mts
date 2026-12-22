// The names the sample app's hook doubles and handlers record their calls under, which a case reads back and names
// in the script's `hookFailures`.

/** The hook name a held handler records when it starts waiting, so a case sends its next request then. */
export const HOLD_HOOK_NAME = "hold";

/**
 * The right the sample app maps to a decide hook of its own (CHK-091): its own double answers the right, every other
 * right and rule reaches the generic decide double.
 */
export const OVERRIDDEN_RIGHT = "tasks.update";

/** The hook name an authenticate double records: `authenticate:<identity>`. */
export function authenticateHookName(identity: string): string {
  return `authenticate:${identity}`;
}

/** The hook name a decide double records: `decide:<right or rule>`. */
export function decideHookName(requirement: string): string {
  return `decide:${requirement}`;
}

/**
 * The name a `hookFailures` entry gives the resolve-scope double of `scope`: `resolve-scope:<scope>`. The double
 * records no call under it.
 */
export function resolveScopeHookName(scope: string): string {
  return `resolve-scope:${scope}`;
}

/** The hook name the sample app's own decide double records: `decide-override:<right>`. */
export function overriddenDecideHookName(right: string): string {
  return `decide-override:${right}`;
}

/**
 * The hook name an app input rule's double records, and a `hookFailures` entry gives it to make the rule throw:
 * `input-rule:<name>`, the name without the `app.` prefix.
 */
export function inputRuleHookName(ruleName: string): string {
  return `input-rule:${ruleName}`;
}
