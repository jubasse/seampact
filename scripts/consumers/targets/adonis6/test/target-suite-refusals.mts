// The cases beyond the shared ones the AdonisJS 6 consumer refuses.
export const TARGET_SUITE_REFUSALS: Readonly<Record<string, string>> = {
  "gzip-body-of-several-members-is-read-whole":
    "the bodyparser of AdonisJS 6 drops every compressed body, so the runtime answers 415 and says why in the log",
};
