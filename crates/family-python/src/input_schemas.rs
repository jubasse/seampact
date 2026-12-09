//! The parameter parts of each operation's input, as object schemas the Pydantic emitter writes
//! beside the api's own: `<Op>Path`, `<Op>Query` and `<Op>Headers` hold the parameters the handler
//! reads, and `<Op>Proofs` the body's rule proofs.

/// The parameter parts of an input, by the name of the member that holds each.
pub const INPUT_PARTS: [&str; 3] = ["path", "query", "headers"];

/// The part of the rule proofs of a body.
pub const PROOFS_PART: &str = "proofs";

/// The id of the schema holding `part` of operation `operation_id`; it cannot be the id of a
/// declared schema.
#[must_use]
pub fn input_schema_id(operation_id: &str, part: &str) -> String {
    format!("{operation_id}.{part}")
}
