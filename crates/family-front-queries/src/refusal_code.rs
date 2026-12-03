//! The literal refusal codes of the front queries library, one `const` each, and their list.
//!
//! The codes `options.invalid` and `options.unknown` are `seampact_target`'s; the plan's list
//! holds `names.collision`, `link.client.operation.missing` and `paging.infinite.skipped`.

/// The `errors: data` option, over a client that throws its declared errors.
pub const OPTIONS_ERRORS_UNSUPPORTED: &str = "options.errors.unsupported";

/// A client linked with `errorStyle: throw`, whose per-operation error types are not in its link.
pub const LINK_CLIENT_ERROR_STYLE_UNSUPPORTED: &str = "link.client.errorStyle.unsupported";

/// The `query` option is missing.
pub const OPTIONS_QUERY_MISSING: &str = "options.query.missing";

/// The `query` option is not one of the target's libraries.
pub const OPTIONS_QUERY_INVALID: &str = "options.query.invalid";

/// The `errors` option is not `throw` or `data`.
pub const OPTIONS_ERRORS_INVALID: &str = "options.errors.invalid";

/// The `invalidate` option is not `resource` or `off`.
pub const OPTIONS_INVALIDATE_INVALID: &str = "options.invalidate.invalid";

/// The `staleTime` option is not `off` or `contract`.
pub const OPTIONS_STALE_TIME_INVALID: &str = "options.staleTime.invalid";

/// The `infinite` option is not `on` or `off`.
pub const OPTIONS_INFINITE_INVALID: &str = "options.infinite.invalid";

/// The `staleTime` option, with a library that has no cache.
pub const OPTIONS_STALE_TIME_UNSUPPORTED: &str = "options.staleTime.unsupported";

/// The `invalidate` option, with a library that has no cache.
pub const OPTIONS_INVALIDATE_UNSUPPORTED: &str = "options.invalidate.unsupported";

/// The `infinite` option, with a library that has no cache.
pub const OPTIONS_INFINITE_UNSUPPORTED: &str = "options.infinite.unsupported";

/// The `keys` option is not an object.
pub const OPTIONS_KEYS_INVALID: &str = "options.keys.invalid";

/// The `keys.root` option is not a non-empty string.
pub const OPTIONS_KEYS_ROOT_INVALID: &str = "options.keys.root.invalid";

/// The `keys.root` option, with a library that has no keys.
pub const OPTIONS_KEYS_ROOT_UNSUPPORTED: &str = "options.keys.root.unsupported";

/// The `itemsOf` artefact, with a library that has no infinite query.
pub const ARTEFACTS_ITEMS_OF_UNSUPPORTED: &str = "artefacts.itemsOf.unsupported";

/// Every code of this module, in declaration order.
pub const ALL: &[&str] = &[
    OPTIONS_ERRORS_UNSUPPORTED,
    LINK_CLIENT_ERROR_STYLE_UNSUPPORTED,
    OPTIONS_QUERY_MISSING,
    OPTIONS_QUERY_INVALID,
    OPTIONS_ERRORS_INVALID,
    OPTIONS_INVALIDATE_INVALID,
    OPTIONS_STALE_TIME_INVALID,
    OPTIONS_INFINITE_INVALID,
    OPTIONS_STALE_TIME_UNSUPPORTED,
    OPTIONS_INVALIDATE_UNSUPPORTED,
    OPTIONS_INFINITE_UNSUPPORTED,
    OPTIONS_KEYS_INVALID,
    OPTIONS_KEYS_ROOT_INVALID,
    OPTIONS_KEYS_ROOT_UNSUPPORTED,
    ARTEFACTS_ITEMS_OF_UNSUPPORTED,
];
