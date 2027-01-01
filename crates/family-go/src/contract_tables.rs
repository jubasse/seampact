//! The file of what the runtime reads of the contract: a value per operation, with the values of
//! its error codes and of its error format.

mod api;
mod error_contracts;
mod idempotency;
mod identities;
mod pages;
mod refusals;
mod requests;
mod responses;
mod templates;
mod version_headers;

use indexmap::{IndexMap, IndexSet};
use seampact_ir::{ContractIr, Operation};
use seampact_plan::routes::compare_route_specificity;
use seampact_plan::server_forms::Refusals;
use seampact_target::{FrameworkRouteCheck, IrLocation, TargetFailure};

use self::api::ApiCodes;
pub(crate) use self::idempotency::claimed_idempotency;
use crate::go_file::{GoImports, go_file};
use crate::go_literal::string_literal;
use crate::go_names::GoNames;
use crate::go_types::RUNTIME_PACKAGE;
use crate::go_value::{keyed_value, one_per_line};
use crate::go_writer::GoWriter;
use crate::operations_module::ServerPackage;

/// The file `contracts.go` of `package`, whose routes are served under `mount`.
///
/// It ends on the value of the api, whose operations are in the order a path is matched. `check` is
/// what the target's entry asks of the app's own routes.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when a deprecation date that passed the calendar-date check has no
/// year, month and day.
pub fn contract_tables(
    ir: &ContractIr,
    names: &GoNames,
    package: ServerPackage<'_>,
    mount: &str,
    check: &FrameworkRouteCheck,
    refusals: &mut Refusals,
) -> Result<String, TargetFailure> {
    let mut tables = ContractTables {
        ir,
        names,
        mount,
        refusals,
        imports: GoImports::default(),
        formats: IndexMap::new(),
        errors: IndexMap::new(),
        identities: Vec::new(),
        pages: Vec::new(),
        operations: Vec::new(),
        api_codes: ApiCodes::default(),
    };
    let mut by_specificity: Vec<(usize, &Operation)> = ir.operations.iter().enumerate().collect();

    by_specificity
        .sort_by(|(_, left), (_, right)| compare_route_specificity(&left.path, &right.path));

    for (index, operation) in by_specificity {
        let at = IrLocation::operation_location(index, operation.id.clone());

        tables.operation(operation, &at)?;
    }

    let api = tables.api_value(check);
    let mut imports = tables.imports;
    let mut writer = GoWriter::new();
    let values = tables
        .formats
        .into_iter()
        .chain(tables.errors)
        .chain(tables.identities)
        .chain(tables.pages)
        .chain(tables.operations)
        .chain([("api".to_owned(), api)]);

    for (name, value) in values {
        imports.module(RUNTIME_PACKAGE);
        writer.blank_line();
        writer.line(&format!("var {name} = {value}"));
    }

    Ok(go_file(package.name, &[], &imports, writer))
}

struct ContractTables<'module, 'run> {
    ir: &'run ContractIr,
    names: &'run GoNames,
    mount: &'module str,
    refusals: &'module mut Refusals,
    /// What the values import beside the runtime.
    imports: GoImports,
    /// The error formats the operations refer to, by the name of their value.
    formats: IndexMap<String, String>,
    /// The error codes the operations refer to, by the name of their value.
    errors: IndexMap<String, String>,
    identities: Vec<(String, String)>,
    pages: Vec<(String, String)>,
    /// In the order a path is matched.
    operations: Vec<(String, String)>,
    api_codes: ApiCodes,
}

/// A value of an operation that reads a header of the request.
struct HeaderContract {
    /// The name of the header, in lower case.
    header: String,
    value: String,
}

impl<'run> ContractTables<'_, 'run> {
    fn operation(
        &mut self,
        operation: &'run Operation,
        at: &IrLocation,
    ) -> Result<(), TargetFailure> {
        // A name `GoNames` lacks was refused there.
        let Some(names) = self.names.operations.get(operation.id.as_str()) else {
            return Ok(());
        };
        let stem = names.stem().to_owned();
        let name = format!("operation{stem}");
        let version = self.version_header(operation, at);
        let idempotency = self.idempotency(operation, at);
        let read_headers: Vec<&str> = [&version, &idempotency]
            .into_iter()
            .flatten()
            .map(|contract| contract.header.as_str())
            .collect();
        let request = self.request(operation, &read_headers, at);
        let format = self.error_format(operation);
        // A code declared twice on one operation is one value.
        let mut errors: IndexSet<String> = IndexSet::new();
        let mut refusals = Vec::new();

        for (index, error) in operation.errors.iter().enumerate() {
            let at = at.below_index("errors", index);
            let Some(contract) = self.error_contract(error, &stem, &at) else {
                continue;
            };

            refusals.extend(self.refusal_contracts(error, &contract, &at));
            self.api_codes.record(error, &contract);
            errors.insert(contract);
        }

        let responses = self.response_contracts(operation, at)?;
        let errors: Vec<String> = errors.into_iter().collect();
        let mut entries = vec![
            ("ID".to_owned(), string_literal(operation.id.as_str())),
            (
                "Method".to_owned(),
                string_literal(&operation.method.as_str().to_ascii_uppercase()),
            ),
            ("Request".to_owned(), request),
        ];

        if let Some(format) = format {
            entries.push(("ErrorFormat".to_owned(), format));
        }

        if !errors.is_empty() {
            entries.push((
                "Errors".to_owned(),
                one_per_line("[]*seampact.ErrorContract{", &errors, "}"),
            ));
        }

        if !refusals.is_empty() {
            entries.push((
                "Refusals".to_owned(),
                one_per_line("[]seampact.RefusalContract{", &refusals, "}"),
            ));
        }

        if let Some(version) = version {
            entries.push(("VersionHeader".to_owned(), version.value));
        }

        if let Some(idempotency) = idempotency {
            entries.push(("Idempotency".to_owned(), idempotency.value));
        }

        if !responses.is_empty() {
            entries.push((
                "Responses".to_owned(),
                one_per_line("[]seampact.ResponseContract{", &responses, "}"),
            ));
        }

        if let Some(identity) = self.identity_contract(operation, at) {
            self.identities.push((format!("identity{stem}"), identity));
        }

        if let Some(page) = self.page_contract(operation, at) {
            self.pages.push((format!("page{stem}"), page));
        }

        self.operations
            .push((name, keyed_value("&seampact.Operation", &entries)));

        Ok(())
    }
}
