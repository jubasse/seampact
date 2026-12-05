//! The forms the generated boundary validates but does not enforce, which the handler owes
//! (`HandlerForms.php`); brief NP2 ports the refusal of identity response headers, and an IR
//! whose identities declare headers answers an internal failure until then.

use seampact_ir::{Access, ContractIr, Identity};
use seampact_target::TargetFailure;

use crate::not_ported::server_forms_not_ported;

/// The refusals of each identity header an operation would write on its responses.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when an operation's identity declares headers, until the brief
/// that ports `HandlerForms.php` lands; with none there is nothing to refuse.
pub(super) fn refuse_response_headers(ir: &ContractIr) -> Result<(), TargetFailure> {
    let any_identity_with_headers = ir
        .operations
        .iter()
        .filter_map(|operation| match &operation.access {
            Access::Identity(access) => Some(&access.identity),
            Access::Optional(access) => Some(&access.identity),
            Access::Public(_) | Access::Unknown(_) => None,
        })
        .filter_map(|identity_id| ir.identities.get(identity_id.as_str()))
        .any(|identity| match identity {
            Identity::Credential(credential) => !credential.headers.is_empty(),
            Identity::Signed(signed) => !signed.headers.is_empty(),
            Identity::Unknown(_) => false,
        });

    if any_identity_with_headers {
        return Err(server_forms_not_ported("refuse_response_headers"));
    }

    Ok(())
}
