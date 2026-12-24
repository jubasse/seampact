// The steps an installed consumer passes, in order: the `seampact` binary generates and checks, then the consumer's own
// tools typecheck and test it.
export function consumerSteps(
  binary: string,
): readonly (readonly [title: string, command: string, args: readonly string[]])[] {
  return [
    ["generate", binary, ["generate"]],
    ["check", binary, ["check"]],
    ["typecheck", "pnpm", ["exec", "tsc", "--noEmit"]],
    ["test", "pnpm", ["exec", "vitest", "run"]],
  ];
}
