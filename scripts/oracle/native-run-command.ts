import { spawnSync } from "node:child_process";

// Runs a child process for the native recorder, and says what failed instead of swallowing it.

const MAX_OUTPUT_BYTES = 256 * 1024 * 1024;

export interface CommandOptions {
  cwd?: string;
  env?: NodeJS.ProcessEnv;
}

export interface CommandResult {
  status: number;
  stdout: string;
  stderr: string;
}

export function runCommand(
  command: string,
  args: readonly string[],
  options: CommandOptions = {},
): CommandResult {
  const result = spawnSync(command, args, {
    cwd: options.cwd,
    env: options.env ?? process.env,
    encoding: "utf8",
    maxBuffer: MAX_OUTPUT_BYTES,
  });

  if (result.error !== undefined)
    throw new Error(`${command} could not run: ${result.error.message}`);

  return { status: result.status ?? 1, stdout: result.stdout, stderr: result.stderr };
}

/** Runs the command and returns its stdout; a non-zero exit throws with both streams. */
export function runChecked(
  command: string,
  args: readonly string[],
  options: CommandOptions = {},
): string {
  const result = runCommand(command, args, options);

  if (result.status !== 0)
    throw new Error(
      `${command} ${args.join(" ")} exited ${result.status} in ${options.cwd ?? "."}:\n${result.stdout}${result.stderr}`,
    );

  return result.stdout;
}
