---
"@seampact/server-runtime": patch
---

A Node server reads an empty credential as an absent one, so an empty API key or bearer beside a session cookie no longer lifts the CSRF check of a write.
