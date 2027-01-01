//! The method `claim`: the client's key of an operation whose retries are safe, taken for its caller.

use seampact_code_model::access_identity;
use seampact_ir::Operation;

use crate::contract_tables::claimed_idempotency;
use crate::go_literal::string_literal;
use crate::go_writer::GoWriter;
use crate::operation_names::OperationNames;
use crate::value_walk::VALUE;

/// Writes the method that claims the key of `operation`; none when its retries run again. The app's rules come after it:
/// a retry is answered without them.
pub(super) fn write_claim_method(
    operation: &Operation,
    names: &OperationNames,
    writer: &mut GoWriter,
) {
    if claimed_idempotency(operation).is_none() {
        return;
    }

    let id = &operation.id;

    writer.blank_line();
    writer.line(&format!(
        "// claim takes the client's key of {id}, or is true with the reply of the first request with this key. It follows check."
    ));
    writer.block(
        &format!(
            "func ({VALUE} *{}) claim(x *seampact.Exchange, store seampact.IdempotencyStore) (seampact.StoredResponse, bool, error)",
            names.input
        ),
        |method| write_claim(operation, method),
    );
}

fn write_claim(operation: &Operation, method: &mut GoWriter) {
    const ANONYMOUS_CLAIM: &str = "return x.Claim(store, seampact.Caller{})";

    let Some(access) = access_identity(operation) else {
        method.line(ANONYMOUS_CLAIM);

        return;
    };

    if access.optional {
        // Tested on the pointer: inside the caller's `any`, a nil one is not nil.
        method.block(&format!("if {VALUE}.Principal == nil"), |guest| {
            guest.line(ANONYMOUS_CLAIM);
        });
        method.blank_line();
    }

    method.line(&format!(
        "return x.Claim(store, seampact.Caller{{Identity: {}, Principal: {VALUE}.Principal}})",
        string_literal(access.identity.as_str())
    ));
}
