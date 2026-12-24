// The cases the Laravel consumer does not run, by case id, with the reason: the paging cases its target refuses or
// fails by a known bug; it serves every other operation of the reference contract it runs cases against.
import { nativePagingRefusals } from "../../../paging-refusals.ts";

export const LARAVEL_SUITE_REFUSALS: Readonly<Record<string, string>> = {
  ...nativePagingRefusals("laravel"),
};

// The PHP runtime answers a request no operation serves in the first of the api's formats by name, not in its
// `conventions.format`. The pack-jsonapi tasks api keeps `bare` routes, so those 404s are `application/problem+json`.
const UNSERVED_PATH_FORMAT_REASON =
  "the PHP runtime answers a path no operation serves in the api's first format by name, here bare, not JSON:API";

const UNSERVED_PATH_CASES = [
  "not-found-doubled-slash",
  "not-found-percent-encoded-segment",
  "not-found-trailing-slash",
  "not-found-unknown-sub-path",
  "wrong-method-on-tasks-path",
  "pack-jsonapi-error-code",
  "pack-jsonapi-media-types",
];

/** What the pack-jsonapi app does not run: the default app's refusals, and the 404s it writes in the wrong format. */
export const LARAVEL_JSONAPI_SUITE_REFUSALS: Readonly<Record<string, string>> = {
  ...LARAVEL_SUITE_REFUSALS,
  ...Object.fromEntries(UNSERVED_PATH_CASES.map((id) => [id, UNSERVED_PATH_FORMAT_REASON])),
};
