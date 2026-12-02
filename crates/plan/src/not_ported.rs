//! The plan functions not ported yet: the fetch-client plan (`client::plan_operation`,
//! `client::refuse_format_forms` and their helpers) comes with brief F1.
//!
//! Their TypeScript cannot fail, so they have no stub that answers an internal failure; this
//! module stays while `trace.tsv` holds their `pending:` lines and goes when F1 ports them.
