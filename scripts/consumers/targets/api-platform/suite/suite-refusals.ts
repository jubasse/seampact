// The cases the API Platform consumer does not run, by case id, with the reason: the changes feed that no PHP target
// serves yet.
import { nativePagingRefusals } from "../../../paging-refusals.ts";

export const API_PLATFORM_SUITE_REFUSALS: Readonly<Record<string, string>> = {
  ...nativePagingRefusals("api-platform"),
};
