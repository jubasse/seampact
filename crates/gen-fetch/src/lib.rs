//! The `fetch` target: one client method per operation over the platform fetch, its runtime
//! copied beside it, and the `client` descriptor the front targets link to.
//!
//! The client's printing, options and runtime live in `seampact-family-fetch-client`, which the
//! axios target shares; this crate holds the target's own instance.

use seampact_family_fetch_client::{FetchClient, fetch_client_metadata, generate_client};
use seampact_target::TargetId;

/// The `fetch` target, the instance the registry holds.
pub static FETCH: FetchClient = FetchClient {
    metadata: fetch_client_metadata(TargetId::new("fetch")),
    generate: generate_client,
};
