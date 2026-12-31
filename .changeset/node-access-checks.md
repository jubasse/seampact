---
"@seampact/server-runtime": patch
---

A Node server reads an empty credential as an absent one, so an empty API key or bearer beside a session cookie no longer lifts the CSRF check of a write.

A Node server asks the right of a restricted input field wherever the body sends it: below an object, in each array item and in each item of a list body.

The Node server runtime can read a credential the authenticate hook denies as a visitor's on an `optionalAuth` route, as `onRefused: anonymous` says; the Node generators still refuse `optionalAuth`.
