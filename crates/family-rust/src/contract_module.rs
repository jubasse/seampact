//! The `contract` module: what the contract says of the api and of each operation, as the tables the runtime's steps read.

mod access;
mod cache;
mod pages;
mod requests;
mod requirement_params;
mod templates;

use indexmap::IndexSet;
use seampact_ir::{
    Absent, ContractIr, ErrorRole, Operation, OperationError, ValueSourceIn, WireFormat,
};
use seampact_plan::mounted_base_paths;
use seampact_plan::refusal_code;
use seampact_plan::routes::compare_route_specificity;
use seampact_plan::server_forms::{Delivery, Refusals};
use seampact_target::{IrLocation, NotGeneratedForm, refuse_not_generated_yet};

use crate::operations_module::errors::delay_unit;
use crate::rust_expression::Expression;
use crate::rust_names::{RustNames, page_response};
use crate::rust_writer::RustWriter;
use templates::{template_expression, text_value};

pub use requirement_params::{field_right_params_table, requirement_params_table};

/// No table has one of these names, which are not in capitals.
const IMPORTS: &str = "\
use ::std::time::Duration;

use ::seampact_runtime::{
    AbsentMember, ApiContract, BodyContract, ContractParams, CredentialLocation, CredentialSource,
    DelayHeader, DelayUnit, EachTemplate, ErrorFormat, GroupTemplate, IdempotencyContract,
    IdentityContract, Literal, MemberName, Method, ObjectTemplate, OperationContract,
    ParameterRule, PathSegment, PathTemplate, RawBody, RefusalContract, RefusalRole,
    RequestContract, ScalarDecoding, SlotPath, Template, TemplateMember, TextPart, WireDecoding,
};

use super::{operations, schemas};";

/// The text of the `contract` module of `ir`, whose paths are under `mount`: a table for the api, then those of each
/// operation, the most specific path first.
///
/// The api's table is `API`. That of the operation whose function is `update_task` is `UPDATE_TASK_OPERATION`, and
/// `UPDATE_TASK_REQUEST` reads its request; `UPDATE_TASK_IDENTITY` is there for an operation that authenticates, and
/// `UPDATE_TASK_IDEMPOTENCY` for one whose retries are safe; `GET_PREFERENCES_CACHE` is there for one whose successes have
/// cache headers.
///
/// A form this library does not write is refused through `refusals`.
pub fn contract_module(
    ir: &ContractIr,
    names: &RustNames,
    mount: &str,
    refusals: &mut Refusals,
) -> String {
    let mut module = ContractModule {
        ir,
        names,
        mount,
        refusals,
        writer: RustWriter::new(),
    };
    let mut operations: Vec<(usize, &Operation)> = ir.operations.iter().enumerate().collect();

    operations.sort_by(|(_, left), (_, right)| compare_route_specificity(&left.path, &right.path));

    module.writer.blank_line();

    let has_page = ir
        .operations
        .iter()
        .any(|operation| page_response(operation).is_some());

    let has_cache = ir
        .operations
        .iter()
        .any(|operation| operation.cache.is_some());
    let own_imports: Vec<&str> = [
        has_cache.then_some(cache::CACHE_IMPORT),
        has_page.then_some(pages::PAGE_IMPORT),
    ]
    .into_iter()
    .flatten()
    .collect();

    for line in IMPORTS.lines() {
        // Beside the runtime's other names, before the modules of the api.
        if !own_imports.is_empty() && line.starts_with("use super::") {
            for import in &own_imports {
                module.writer.line(import);
            }

            module.writer.blank_line();
        }

        module.writer.line(line);
    }

    module.refuse_segments();
    module.error_format();
    module.api();

    for (index, operation) in operations {
        let at = IrLocation::operation_location(index, operation.id.clone());

        // A name `RustNames` lacks was refused there.
        if let Some(prefix) = names.table_prefix(operation.id.as_str()) {
            module.operation(operation, &prefix, &at);
            module.request(operation, &prefix, &at);
            module.identity(operation, &prefix, &at);
            module.requirement_params(operation, &prefix, &at);
            module.field_right_params(operation, &prefix, &at);
            module.idempotency(operation, &prefix, &at);
            module.page(operation, &prefix, &at);
            module.cache(operation, &prefix, &at);
        }
    }

    module.writer.finish()
}

/// A `static` of the module.
struct Table {
    name: String,
    type_name: &'static str,
    /// The name of the value while it takes its additions.
    variable: &'static str,
    value: Expression,
    additions: Vec<Addition>,
}

/// A call `value.method(argument)`, which adds to a table's value.
struct Addition {
    method: &'static str,
    argument: Expression,
}

struct ContractModule<'run> {
    ir: &'run ContractIr,
    names: &'run RustNames,
    mount: &'run str,
    refusals: &'run mut Refusals,
    writer: RustWriter,
}

impl<'run> ContractModule<'run> {
    /// Writes the format of the api's errors.
    fn error_format(&mut self) {
        let format_ids: IndexSet<&str> = self
            .ir
            .operations
            .iter()
            .map(|operation| operation.format.as_str())
            .collect();
        let at = |id: &str| IrLocation::root().below(&["formats", id]);

        if let Some(second) = format_ids.get_index(1) {
            self.refusals
                .add_at_free_places(vec![refuse_not_generated_yet(
                    NotGeneratedForm::FormatSeveral,
                    "Several error formats in one api",
                    &at(second),
                )]);
        }

        let Some(id) = format_ids.first() else {
            self.refusals.inconsistent(
                "api.operations.missing",
                "The api has no operation to serve",
                &IrLocation::root().below(&["operations"]),
            );

            return;
        };

        let Some(format) = self.ir.formats.get(*id) else {
            self.refusals.inconsistent(
                refusal_code::FORMAT_UNDECLARED,
                &format!("The format '{id}' is not declared"),
                &at(id),
            );

            return;
        };

        self.declared_format(format, &at(id));
    }

    fn declared_format(&mut self, format: &WireFormat, at: &IrLocation) {
        let error_at = at.below(&["error"]);

        if !format.error.headers.is_empty() {
            self.refusals
                .add_at_free_places(vec![refuse_not_generated_yet(
                    NotGeneratedForm::FormatErrorHeaders,
                    "Error format headers",
                    &error_at.below(&["headers"]),
                )]);
        }

        let absent = match &format.absent {
            Absent::Omit => "AbsentMember::Omitted",
            Absent::Null => "AbsentMember::Null",
            Absent::Unknown(unknown) => {
                self.refusals
                    .unknown_value(&at.below(&["absent"]), unknown.as_str());

                return;
            }
        };
        let body = template_expression(
            &format.error.body,
            &error_at.below(&["body"]),
            self.refusals,
        );

        self.table(&Table {
            name: "ERROR_FORMAT".to_owned(),
            type_name: "ErrorFormat",
            variable: "format",
            value: Expression::call(
                "ErrorFormat::new",
                vec![
                    text_value(&format.error.media),
                    body,
                    Expression::text(absent),
                ],
            ),
            additions: Vec::new(),
        });
    }

    fn api(&mut self) {
        let internal_codes = self.codes_of_role(&ErrorRole::UndeclaredStatus);
        let errors_at = IrLocation::root().below(&["errors"]);

        if internal_codes.len() > 1 {
            self.refusals.waiting(
                "error.internal.several",
                "Several codes for the role 'undeclaredStatus' in one api",
                &errors_at,
                Delivery::Consumer,
            );
        }

        let Some(internal) = internal_codes.first() else {
            self.refusals.inconsistent(
                "error.internal.missing",
                "The api has no code for the role 'undeclaredStatus'",
                &errors_at,
            );

            return;
        };

        // A constant that is missing was refused with the names.
        let Some(internal_error) = self.names.error_constants.get(*internal) else {
            return;
        };
        let base_paths = mounted_base_paths(self.ir, self.mount)
            .iter()
            .map(|path| text_value(path))
            .collect();
        let mut additions = Vec::new();

        // Node answers with the first too.
        if let Some(not_found) = self
            .codes_of_role(&ErrorRole::NotFound)
            .first()
            .and_then(|code| self.names.error_constants.get(*code))
        {
            additions.push(Addition {
                method: "with_not_found",
                argument: error_constant(not_found),
            });
        }

        self.table(&Table {
            name: "API".to_owned(),
            type_name: "ApiContract",
            variable: "api",
            value: Expression::call(
                "ApiContract::new",
                vec![
                    text_value(&self.ir.api.id),
                    Expression::borrowed_array(base_paths),
                    Expression::text("&ERROR_FORMAT"),
                    error_constant(internal_error),
                ],
            ),
            additions,
        });
    }

    /// The codes the operations answer `role` with, in the order first met.
    fn codes_of_role(&self, role: &ErrorRole) -> IndexSet<&'run str> {
        let ir = self.ir;

        ir.operations
            .iter()
            .flat_map(|operation| &operation.errors)
            .filter(|error| roles_of(ir, error).any(|bound| bound == role))
            .map(|error| error.code.as_str())
            .collect()
    }

    fn operation(&mut self, operation: &Operation, prefix: &str, at: &IrLocation) {
        let refusals = self.refusal_entries(operation, at);
        let additions = self
            .version_header(operation, at)
            .map(|name| Addition {
                method: "with_version_header",
                argument: text_value(&name),
            })
            .into_iter()
            .collect();

        self.table(&Table {
            name: format!("{prefix}_OPERATION"),
            type_name: "OperationContract",
            variable: "operation",
            value: Expression::call(
                "OperationContract::new",
                vec![
                    Expression::text("&API"),
                    text_value(operation.id.as_str()),
                    Expression::text("&ERROR_FORMAT"),
                    Expression::borrowed_array(refusals),
                ],
            ),
            additions,
        });
    }

    /// The codes of the refusals the boundary gives by itself.
    fn refusal_entries(&mut self, operation: &Operation, at: &IrLocation) -> Vec<Expression> {
        let mut entries = Vec::new();

        for (index, error) in operation.errors.iter().enumerate() {
            let error_at = at.below_index("errors", index);
            // A code that is missing was refused with the operation's errors.
            let Some(constant) = self.names.error_constants.get(error.code.as_str()) else {
                continue;
            };
            let described = described_error(constant, error);
            let roles: Vec<&'static str> =
                roles_of(self.ir, error).filter_map(refusal_role).collect();

            for role in roles {
                let value = Expression::call(
                    "RefusalContract::new",
                    vec![
                        Expression::text(format!("RefusalRole::{role}")),
                        described.clone(),
                    ],
                );

                entries.push(self.with_role_params(value, role, error, &error_at));
            }
        }

        entries
    }

    /// `refusal` with the template the contract gives `role` on that error.
    fn with_role_params(
        &mut self,
        refusal: Expression,
        role: &str,
        error: &OperationError,
        at: &IrLocation,
    ) -> Expression {
        let bound = error
            .roles
            .iter()
            .flatten()
            .enumerate()
            .find(|(_, binding)| refusal_role(&binding.role) == Some(role));
        let Some((index, params)) =
            bound.and_then(|(index, binding)| Some((index, binding.params.as_ref()?)))
        else {
            return refusal;
        };
        let params_at = at.below_index("roles", index).below(&["params"]);
        let template = template_expression(params, &params_at, self.refusals);

        Expression::call("RefusalContract::with_params", vec![refusal, template])
    }

    /// The header the version of a write comes in, in lower case.
    fn version_header(&mut self, operation: &Operation, at: &IrLocation) -> Option<String> {
        let version = &operation.concurrency.as_ref()?.version;

        if version.r#in != ValueSourceIn::Header {
            return None;
        }

        if version.name.is_none() {
            self.refusals.inconsistent(
                "ir.concurrency.version.name",
                "A header version without its header name",
                &at.below(&["concurrency", "version"]),
            );
        }

        version.name.as_ref().map(|name| name.to_lowercase())
    }

    /// Writes `table`, its value made in steps when it has additions.
    fn table(&mut self, table: &Table) {
        let Table {
            name,
            type_name,
            variable,
            value,
            additions,
        } = table;
        let writer = &mut self.writer;

        writer.blank_line();

        let Some((last, others)) = additions.split_last() else {
            writer.declaration(name, type_name, |writer, head| {
                value.write_after(writer, head);
            });

            return;
        };

        writer.declaration(name, type_name, |writer, head| {
            writer.block_with_end(
                head,
                |body| {
                    value.write_after(body, &format!("let {variable} ="));

                    for addition in others {
                        addition
                            .call(variable)
                            .write_after(body, &format!("let {variable} ="));
                    }

                    body.blank_line();
                    last.call(variable).write_last(body);
                },
                "};",
            );
        });
    }
}

impl Addition {
    fn call(&self, variable: &str) -> Expression {
        Expression::call(
            &format!("{variable}.{}", self.method),
            vec![self.argument.clone()],
        )
    }
}

/// The roles of `error` on its operation: those it binds, else the one its declaration has.
fn roles_of<'run>(
    ir: &'run ContractIr,
    error: &'run OperationError,
) -> impl Iterator<Item = &'run ErrorRole> {
    let default = match &error.roles {
        Some(_) => None,
        None => ir
            .errors
            .get(error.code.as_str())
            .and_then(|declaration| declaration.default.as_ref()),
    };

    error
        .roles
        .iter()
        .flatten()
        .map(|binding| &binding.role)
        .chain(default)
}

/// The constant of an error, which the `operations` module writes.
fn error_constant(constant: &str) -> Expression {
    Expression::text(format!("&operations::{constant}"))
}

/// The error of `constant` as its operation answers it, with the header of its delay.
fn described_error(constant: &str, error: &OperationError) -> Expression {
    // A unit nothing knows was refused with the operation's errors.
    let delay = error
        .retry_header
        .as_ref()
        .and_then(|header| Some((header, delay_unit(&header.unit)?)));
    let Some((header, unit)) = delay else {
        return error_constant(constant);
    };
    let arguments = vec![
        text_value(&header.name),
        text_value(&header.param),
        Expression::text(unit),
    ];

    Expression::call(
        &format!("&operations::{constant}.with_delay_header"),
        vec![Expression::call("DelayHeader::new", arguments)],
    )
}

/// The runtime's name of `role`; none for one a handler or a hook answers, or that a server never does.
const fn refusal_role(role: &ErrorRole) -> Option<&'static str> {
    match role {
        ErrorRole::NotFound => Some("NotFound"),
        ErrorRole::PayloadTooLarge => Some("PayloadTooLarge"),
        ErrorRole::UnsupportedMediaType => Some("UnsupportedMediaType"),
        ErrorRole::Unauthenticated => Some("Unauthenticated"),
        ErrorRole::CsrfInvalid => Some("CsrfInvalid"),
        ErrorRole::SchemaInvalid => Some("SchemaInvalid"),
        ErrorRole::PreconditionRequired => Some("PreconditionRequired"),
        ErrorRole::PreconditionFailed => Some("PreconditionFailed"),
        ErrorRole::Forbidden => Some("Forbidden"),
        ErrorRole::IdempotencyInProgress => Some("IdempotencyInProgress"),
        ErrorRole::IdempotencyKeyReused => Some("IdempotencyKeyReused"),
        ErrorRole::StateConflict
        | ErrorRole::SortKeyForbidden
        | ErrorRole::RateLimited
        | ErrorRole::DeadlineExceeded
        | ErrorRole::Gone
        | ErrorRole::UpstreamUnavailable
        | ErrorRole::ServiceUnavailable
        | ErrorRole::UpstreamTimeout
        | ErrorRole::UndeclaredStatus
        | ErrorRole::Unknown(_) => None,
    }
}
