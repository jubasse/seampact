//! The value of the api: its paths, the app's routes outside the contract, and the codes of the
//! answers no operation gives.

use seampact_ir::{ContractIr, ErrorRole, OperationError};
use seampact_plan::mounted_base_paths;
use seampact_plan::refusal_code::ERROR_CODE_UNDECLARED;
use seampact_target::{
    FrameworkRouteAllowance, FrameworkRouteCheck, FrameworkRouteScope, IrLocation,
};

use super::ContractTables;
use super::requests::percent_encoded_template;
use crate::go_literal::string_literal;
use crate::go_value::{keyed_value, one_line_value, one_per_line};

/// The code of an unexpected error when no operation binds the role, as the Node runtime has it.
const FALLBACK_INTERNAL_CODE: &str = "api.internal";

/// The method an allow-list entry writes for every method.
const EVERY_METHOD: &str = "ALL";

/// The values of the error codes the api answers by itself, the first one met in the order the
/// operations are matched.
#[derive(Debug, Default)]
pub(super) struct ApiCodes {
    internal_by_role: Option<String>,
    internal_by_code: Option<String>,
    not_found: Option<String>,
}

impl ApiCodes {
    pub(super) fn record(&mut self, error: &OperationError, contract: &str) {
        let has_role = |wanted: ErrorRole| {
            error
                .roles
                .iter()
                .flatten()
                .any(|binding| binding.role == wanted)
        };

        if has_role(ErrorRole::UndeclaredStatus) {
            self.internal_by_role
                .get_or_insert_with(|| contract.to_owned());
        }

        if error.code.as_str() == FALLBACK_INTERNAL_CODE {
            self.internal_by_code
                .get_or_insert_with(|| contract.to_owned());
        }

        if has_role(ErrorRole::NotFound) {
            self.not_found.get_or_insert_with(|| contract.to_owned());
        }
    }
}

impl<'run> ContractTables<'_, 'run> {
    /// The `*seampact.API` over the values written for the operations, which are in matching order.
    pub(super) fn api_value(&mut self, check: &FrameworkRouteCheck) -> String {
        let ir: &'run ContractIr = self.ir;
        let base_paths: Vec<String> = mounted_base_paths(ir, self.mount)
            .iter()
            .map(|path| string_literal(&percent_encoded_template(path)))
            .collect();
        let mut entries = vec![
            ("ID".to_owned(), string_literal(&ir.api.id)),
            (
                "BasePaths".to_owned(),
                format!("[]string{{{}}}", base_paths.join(", ")),
            ),
        ];

        framework_route_entries(check, &mut entries);

        // A path no operation has is written in the format of the contract's first operation.
        if let Some(format) = ir
            .operations
            .first()
            .and_then(|operation| self.error_format(operation))
        {
            entries.push(("ErrorFormat".to_owned(), format));
        }

        let codes = std::mem::take(&mut self.api_codes);
        let internal = codes.internal_by_role.or(codes.internal_by_code);

        if internal.is_none() && !ir.operations.is_empty() {
            self.refusals.inconsistent(
                ERROR_CODE_UNDECLARED,
                "No operation declares a code for an unexpected error",
                &IrLocation::root().below(&["errors", FALLBACK_INTERNAL_CODE]),
            );
        }

        if let Some(internal) = internal {
            entries.push(("InternalError".to_owned(), internal));
        }

        if let Some(not_found) = codes.not_found {
            entries.push(("NotFound".to_owned(), not_found));
        }

        let operations: Vec<String> = self
            .operations
            .iter()
            .map(|(name, _)| name.clone())
            .collect();

        if !operations.is_empty() {
            entries.push((
                "Operations".to_owned(),
                one_per_line("[]*seampact.Operation{", &operations, "}"),
            ));
        }

        keyed_value("&seampact.API", &entries)
    }
}

/// The allow-list and the scope of the check; the reason of an entry has no place in the runtime.
fn framework_route_entries(check: &FrameworkRouteCheck, entries: &mut Vec<(String, String)>) {
    let scope = match check {
        FrameworkRouteCheck::Off => Some("seampact.FrameworkRoutesOff"),
        FrameworkRouteCheck::On { allowed, scope, .. } => {
            if !allowed.is_empty() {
                let routes: Vec<String> = allowed.iter().map(framework_route).collect();

                entries.push((
                    "FrameworkRoutes".to_owned(),
                    one_per_line("[]seampact.FrameworkRoute{", &routes, "}"),
                ));
            }

            match scope {
                FrameworkRouteScope::Strict => Some("seampact.FrameworkRoutesStrict"),
                // The runtime's zero value reads the routes under the base paths.
                FrameworkRouteScope::Contract => None,
            }
        }
    };

    if let Some(scope) = scope {
        entries.push(("FrameworkRouteCheck".to_owned(), scope.to_owned()));
    }
}

/// An entry without a method, which the runtime reads as every method, or with it in upper case.
fn framework_route(allowance: &FrameworkRouteAllowance) -> String {
    let method = allowance
        .method
        .as_deref()
        .map(str::to_uppercase)
        .filter(|method| method != EVERY_METHOD);
    let mut entries = Vec::new();

    if let Some(method) = method {
        entries.push(("Method".to_owned(), string_literal(&method)));
    }

    entries.push(("Path".to_owned(), string_literal(&allowance.path)));

    one_line_value("", &entries)
}
