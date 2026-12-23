// The pack run of a consumer app that serves the reference contract with a first-party pack applied: the profile reads
// the pack's golden contract under `fixtures/golden/pack-<pack>`.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import type { ContractIR } from "../../packages/core/spec/src/ir/index.ts";
import { type PackProfile, packProfileOf } from "../../packages/tools/http-suite/src/index.ts";
import type { ServerSuite } from "./template/test/server-suite.mts";

const GOLDEN_DIRECTORY = join(import.meta.dirname, "../../fixtures/golden");

// The apis every server consumer serves, the first one applying the pack.
const PACK_SERVED_APIS = ["tasks", "tasksService"];

/** The profile of [pack] (`laravel`) against the server at [baseUrl]. */
export function goldenPackSuite(
  pack: string,
  baseUrl: string,
): Pick<ServerSuite, "profiles" | "server" | "contractDirectory"> {
  return {
    profiles: [`pack:${pack}`],
    server: { baseUrl, apis: PACK_SERVED_APIS },
    contractDirectory: join(GOLDEN_DIRECTORY, `pack-${pack}`, "contract"),
  };
}

function goldenIr(pack: string, api: string): ContractIR {
  return JSON.parse(readFileSync(join(GOLDEN_DIRECTORY, pack, `${api}.ir.json`), "utf8"));
}

/** The profile of [pack] (`pack-laravel`) over the golden `tasks` and `tasksService` IRs. */
export function goldenPackProfile(pack: string): PackProfile {
  return packProfileOf(
    [goldenIr(pack, "tasks"), goldenIr(pack, "tasksService")],
    `@seampact/${pack}`,
  );
}
