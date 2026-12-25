import { spawn } from "node:child_process";
import { requiredSeampactBinary } from "../consumers/seampact-binary.ts";

// The `seampact` binary `SEAMPACT_BIN` names, as a subprocess: its own environment, so a test sets the cache
// directory, the certificate to trust and `SEAMPACT_ALLOW_LOCAL` as a user would.

export interface CliRun {
  readonly exitCode: number;
  readonly stdout: string;
  readonly stderr: string;
}

export function runSeampact(
  args: readonly string[],
  cwd: string,
  env: Readonly<Record<string, string>>,
): Promise<CliRun> {
  return new Promise((done, failed) => {
    const child = spawn(requiredSeampactBinary(), args, {
      cwd,
      env: { ...process.env, ...env },
      stdio: ["ignore", "pipe", "pipe"],
    });
    let stdout = "";
    let stderr = "";

    child.stdout.on("data", (chunk: Buffer) => {
      stdout += chunk.toString("utf8");
    });
    child.stderr.on("data", (chunk: Buffer) => {
      stderr += chunk.toString("utf8");
    });
    child.on("error", failed);
    child.on("close", (code) => done({ exitCode: code ?? -1, stdout, stderr }));
  });
}
