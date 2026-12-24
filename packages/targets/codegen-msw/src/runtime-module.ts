import { readFileSync } from "node:fs";

// The runtime the generated handlers call, written beside them as is: a checked source file of the Rust crate that
// embeds it, read from this repository.
const RUNTIME_SOURCE_URL = new URL(
  "../../../../crates/gen-msw/runtime/mock-runtime.ts",
  import.meta.url,
);

export function runtimeModuleSource(): string {
  return readFileSync(RUNTIME_SOURCE_URL, "utf8");
}
