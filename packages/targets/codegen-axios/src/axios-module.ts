import { readFileSync } from "node:fs";

export const AXIOS_MODULE = "axios";

// The adapter the generated client imports, written beside it as is: a checked source file of the Rust crate that
// embeds it, read from this repository.
const ADAPTER_SOURCE_URL = new URL(
  "../../../../crates/family-fetch-client/runtime/axios-fetch.ts",
  import.meta.url,
);

export function axiosModuleSource(): string {
  return readFileSync(ADAPTER_SOURCE_URL, "utf8");
}
