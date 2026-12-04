//! The `http-client-fetch.ts` every api of the angular target gets: a `fetch` that sends through
//! Angular's `HttpClient`, so the app's interceptors, its XSRF settings and `withFetch()` apply to
//! every call of the generated fetch client, which then reads the answer as it reads the platform
//! fetch's. It is the same for every api.

/// The module name of the `HttpClient` fetch, beside the service.
pub const HTTP_CLIENT_FETCH_MODULE: &str = "http-client-fetch";

/// The source of `http-client-fetch.ts`.
pub const HTTP_CLIENT_FETCH_SOURCE: &str = include_str!("../http_client_fetch.ts.in");
