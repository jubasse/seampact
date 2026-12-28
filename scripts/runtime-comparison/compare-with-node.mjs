// Checks what another server runtime reads against the Node server runtime, from one JSON line {kind, input, got} per case.
// Build the Node runtime first: pnpm exec tsc -p packages/runtime/server-runtime/tsconfig.build.json
// Go writes the cases: cd go/seampact && SEAMPACT_COMPARISON_CASES=/tmp/cases.jsonl go test -count=1 -run RuntimeComparison
// Then, on Node 26.14 or later: node scripts/runtime-comparison/compare-with-node.mjs /tmp/cases.jsonl (got: null if refused).
// It prints the cases of each kind and the shortest difference, exits 1 on a difference, and is not run by CI.
import { createHash } from "node:crypto";
import { createReadStream } from "node:fs";
import { createInterface } from "node:readline";

import { idempotencyDigest } from "../../packages/runtime/server-runtime/dist/esm/idempotency-fingerprint.js";
import {
  decodePathParam,
  decodeQueryMembers,
  decodeWireString,
} from "../../packages/runtime/server-runtime/dist/esm/wire-decoding.js";

// V8 before Node 26.14 can read an escaped member name as the one an earlier object had after the same names, which
// gives a false difference. The first name is one no other object starts with, so the second parse meets that case.
JSON.parse(String.raw`{"escapedNameProbe":0,"\\":1}`);

if (!Object.hasOwn(JSON.parse(String.raw`{"escapedNameProbe":0,"\"":1}`), '"')) {
  throw new Error(`Node ${process.version} misreads escaped member names: use Node 26.14 or later`);
}

// As the Node servers decode a body.
const bodyDecoder = new TextDecoder("utf-8", { ignoreBOM: true });

const NON_ASCII_RUN = /[^\0-\x7f]+/g;

/** By kind of case, whether Node reads the input as the other runtime did. */
const AGREES = {
  // The digest is the one place the canonical text is compared: an idempotency key crosses servers.
  json: async ({ input, got }) =>
    (await idempotencyDigest([JSON.parse(input)])) ===
    createHash("sha256").update(`[${got}]`).digest("hex"),

  utf8: ({ input, got }) =>
    Buffer.from(bodyDecoder.decode(Buffer.from(input, "hex"))).toString("hex") === got,

  // A Node server answers 400 to a raw non-ASCII byte in a URL, so it only ever reads one percent-encoded.
  form: ({ input, got }) =>
    decodeQueryMembers([], `a=${input.replace(NON_ASCII_RUN, encodeURIComponent)}`).a === got,

  // Node keeps what it cannot decode, for the validator to report.
  path: ({ input, got }) => decodePathParam(input) === (got ?? input),

  // Node reads 1e999 as Infinity, which its validator reports; the other runtimes keep the text for theirs.
  number: ({ input, got }) => {
    const value = decodeWireString(input, "number");
    const expected = Number.isFinite(value) ? JSON.stringify(value) : null;

    return got === expected;
  },
};

const casesPath = process.argv[2];

if (casesPath === undefined) {
  throw new Error("give the file of cases: node compare-with-node.mjs <cases.jsonl>");
}

const caseCounts = new Map();
const differences = new Map();

for await (const line of createInterface({ input: createReadStream(casesPath) })) {
  const comparisonCase = JSON.parse(line);
  const { kind, input } = comparisonCase;

  if (!Object.hasOwn(AGREES, kind)) throw new Error(`unknown kind of case: ${kind}`);

  caseCounts.set(kind, (caseCounts.get(kind) ?? 0) + 1);

  if (await AGREES[kind](comparisonCase)) continue;

  const difference = differences.get(kind) ?? { count: 0, shortest: comparisonCase };

  if (input.length < difference.shortest.input.length) difference.shortest = comparisonCase;

  difference.count += 1;
  differences.set(kind, difference);
}

if (caseCounts.size === 0) throw new Error(`${casesPath} holds no case`);

for (const [kind, count] of caseCounts) {
  const difference = differences.get(kind);
  const shortest = difference === undefined ? "" : `: ${JSON.stringify(difference.shortest)}`;

  console.log(`${kind}: ${count} cases, ${difference?.count ?? 0} differences${shortest}`);
}

process.exitCode = differences.size === 0 ? 0 : 1;
