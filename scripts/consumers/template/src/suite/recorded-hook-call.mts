// One hook call the sample app records, as the hook-calls control route answers it.
import type { JsonValue } from "./json-reader.mjs";

/**
 * The throttle bucket a decide call received (CHK-015): its id, the values of its key sources in declared order, and
 * its limit and window in milliseconds when the contract declares them. The key digest is left out: each target
 * computes it its own way.
 */
export interface RecordedBucket {
  readonly id: string;
  readonly values: readonly JsonValue[];
  readonly limit?: number;
  readonly windowMs?: number;
}

/** The hook's name, the operation it ran for, and the bucket of a throttle call. */
export interface RecordedHookCall {
  readonly hook: string;
  readonly operation: string;
  readonly bucket?: RecordedBucket;
}
