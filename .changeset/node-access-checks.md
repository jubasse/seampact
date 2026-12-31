---
"@seampact/server-runtime": patch
---

A Node server reads an empty credential as an absent one, so an empty API key or bearer beside a session cookie no longer lifts the CSRF check of a write.

A Node server asks the right of a restricted input field wherever the body sends it: below an object, in each array item and in each item of a list body.

The Node server runtime can read a credential the authenticate hook denies as a visitor's on an `optionalAuth` route, as `onRefused: anonymous` says; the Node generators still refuse `optionalAuth`.

The PHP, Python and Spring server runtimes ask the right of a restricted input field in each item of a list body, where the field used to pass unchecked.

The PHP, Python and Spring server runtimes read a blank credential as an absent one, and Spring an empty one and an empty CSRF header too, so none of them lifts the CSRF check of a write beside a session cookie.

An axum server asks the right of a restricted input field in each item of a list body, where the field used to pass unchecked.

The Rust and Go server runtimes read a blank credential, such as the empty values of a repeated header joined by a proxy, as an absent one, so it no longer lifts the CSRF check of a write beside a session cookie.
