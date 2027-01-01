//! The codes of what the boundary refuses by itself, each with the role that raises it.

use seampact_ir::{ErrorRole, OperationError, Schema};
use seampact_target::IrLocation;

use super::ContractTables;
use super::templates::{by_name_template, template_literal};
use crate::go_value::{keyed_value, one_line_value};

impl<'run> ContractTables<'_, 'run> {
    /// The refusals the code of `error`, whose value is named `contract`, answers: one per role of its bindings,
    /// else the role its declaration gives it.
    pub(super) fn refusal_contracts(
        &mut self,
        error: &'run OperationError,
        contract: &str,
        at: &IrLocation,
    ) -> Vec<String> {
        let Some(bindings) = &error.roles else {
            return self
                .default_refusal(error.code.as_str(), contract)
                .into_iter()
                .collect();
        };

        bindings
            .iter()
            .enumerate()
            .filter_map(|(index, binding)| {
                let role = refusal_role(&binding.role)?;
                let params = binding.params.as_ref().map(|params| {
                    let at = at.below_index("roles", index).below(&["params"]);

                    template_literal(params, &at, self.refusals)
                });

                Some(refusal_value(role, contract, params))
            })
            .collect()
    }

    /// The refusal of a code no operation binds, whose parameters take the role's data of the same name.
    fn default_refusal(&self, code: &str, contract: &str) -> Option<String> {
        let declaration = self.ir.errors.get(code)?;
        let default = declaration.default.as_ref()?;
        let role = refusal_role(default)?;
        let data = role_data(default);
        let schema = declaration
            .params
            .as_ref()
            .and_then(|params| self.ir.schemas.get(params.as_str()));
        let names: Vec<&str> = match schema {
            Some(Schema::Object(object)) => object
                .properties
                .iter()
                .map(|property| property.name.as_str())
                .filter(|name| data.contains(name))
                .collect(),
            // Only an object of members can be filled by name.
            Some(Schema::Union(_) | Schema::Map(_) | Schema::Unknown(_)) | None => Vec::new(),
        };
        let params = (!names.is_empty()).then(|| by_name_template(&names));

        Some(refusal_value(role, contract, params))
    }
}

fn refusal_value(role: &str, contract: &str, params: Option<String>) -> String {
    let mut entries = vec![
        ("Role".to_owned(), role.to_owned()),
        ("Error".to_owned(), contract.to_owned()),
    ];
    let Some(params) = params else {
        return one_line_value("", &entries);
    };

    entries.push(("Params".to_owned(), params));

    keyed_value("", &entries)
}

/// The names of what the runtime knows of a refusal of `role`, which the parameters of its code may read.
fn role_data(role: &ErrorRole) -> &'static [&'static str] {
    match role {
        ErrorRole::SchemaInvalid => &["issues"],
        ErrorRole::PayloadTooLarge => &["limitBytes"],
        ErrorRole::Forbidden => &["pointer"],
        ErrorRole::RateLimited => &["retryAfterMs"],
        ErrorRole::UnsupportedMediaType
        | ErrorRole::Unauthenticated
        | ErrorRole::CsrfInvalid
        | ErrorRole::PreconditionRequired
        | ErrorRole::PreconditionFailed
        | ErrorRole::IdempotencyInProgress
        | ErrorRole::IdempotencyKeyReused
        | ErrorRole::StateConflict
        | ErrorRole::NotFound
        | ErrorRole::SortKeyForbidden
        | ErrorRole::DeadlineExceeded
        | ErrorRole::Gone
        | ErrorRole::UpstreamUnavailable
        | ErrorRole::ServiceUnavailable
        | ErrorRole::UpstreamTimeout
        | ErrorRole::UndeclaredStatus
        | ErrorRole::Unknown(_) => &[],
    }
}

/// The runtime's constant of `role`; none for a role the handler or the hooks answer themselves.
fn refusal_role(role: &ErrorRole) -> Option<&'static str> {
    match role {
        ErrorRole::PayloadTooLarge => Some("seampact.RefusalPayloadTooLarge"),
        ErrorRole::UnsupportedMediaType => Some("seampact.RefusalUnsupportedMediaType"),
        ErrorRole::Unauthenticated => Some("seampact.RefusalUnauthenticated"),
        ErrorRole::Forbidden => Some("seampact.RefusalForbidden"),
        ErrorRole::RateLimited => Some("seampact.RefusalRateLimited"),
        ErrorRole::CsrfInvalid => Some("seampact.RefusalCSRFInvalid"),
        ErrorRole::SchemaInvalid => Some("seampact.RefusalSchemaInvalid"),
        ErrorRole::PreconditionRequired => Some("seampact.RefusalPreconditionRequired"),
        ErrorRole::PreconditionFailed => Some("seampact.RefusalPreconditionFailed"),
        ErrorRole::IdempotencyInProgress => Some("seampact.RefusalIdempotencyInProgress"),
        ErrorRole::IdempotencyKeyReused => Some("seampact.RefusalIdempotencyKeyReused"),
        ErrorRole::StateConflict
        | ErrorRole::NotFound
        | ErrorRole::SortKeyForbidden
        | ErrorRole::DeadlineExceeded
        | ErrorRole::Gone
        | ErrorRole::UpstreamUnavailable
        | ErrorRole::ServiceUnavailable
        | ErrorRole::UpstreamTimeout
        | ErrorRole::UndeclaredStatus
        | ErrorRole::Unknown(_) => None,
    }
}
