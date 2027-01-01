//! The `operations` module: the input of each operation, a struct per part of the request its handler reads, what
//! the boundary established about the call, and what the handler answers.

mod context;
mod derived_headers;
pub(crate) mod errors;
mod pages;
mod replies;
mod results;

use seampact_code_model::is_nullable;
use seampact_ir::{ContractIr, InputPolicy, Operation, Param};
use seampact_plan::headers::identity_response_header_refusals;
use seampact_plan::server_forms::{
    Delivery, Refusals, handler_headers, is_sensitive, is_signed, param_location,
    refuse_restricted_sort_keys,
};
use seampact_target::{IrLocation, TargetFailure};

use crate::access_types::AccessTypes;
use crate::rust_names::{InputPartNames, OperationInputNames, RustNames};
use crate::rust_struct::{StructDerives, StructField, write_struct};
use crate::rust_types::RustTypes;
use crate::rust_writer::RustWriter;

/// No type of an operation has one of these names, which end with none of their roles.
const RUNTIME_IMPORT: &str = "\
use ::seampact_runtime::{
    DelayHeader, DelayUnit, EmptyResponse, ErrorContract, Failure, Headers, JsonResponse, Reply,
    RestrictedBody, entity_tag, successor_link,
};";
const SCHEMAS_IMPORT: &str = "use super::schemas;";
const STRUCT_DERIVES: StructDerives = StructDerives {
    plain: "#[derive(Clone, Debug, PartialEq)]",
    redacted: "#[derive(Clone, PartialEq)]",
};

/// The text of the `operations` module of `ir`, whose paths are under `mount`, in the order of its operations.
///
/// A form this library does not write is refused through `refusals`.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for the date of a deprecation that is checked and still has no day.
pub fn operations_module(
    ir: &ContractIr,
    names: &RustNames,
    mount: &str,
    refusals: &mut Refusals,
) -> Result<String, TargetFailure> {
    let mut module = OperationsModule {
        ir,
        names,
        mount,
        access: AccessTypes::new(ir, names),
        types: RustTypes::beside_schemas(ir, names),
        refusals,
        writer: RustWriter::new(),
    };

    module.writer.blank_line();
    module.writer.line(RUNTIME_IMPORT);

    if names
        .operation_outcomes
        .values()
        .any(|outcome| outcome.page.is_some())
    {
        module.writer.line(pages::PAGE_IMPORT);
    }

    module.writer.blank_line();
    module.writer.line(SCHEMAS_IMPORT);
    module.error_constants(names);

    for (index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(index, operation.id.clone());

        module.refuse_stripped_fields(operation, &at);
        refuse_restricted_sort_keys(operation, &at, module.refusals);
        module
            .refusals
            .add_at_free_places(identity_response_header_refusals(ir, operation));

        // A name `RustNames` lacks was refused there.
        if let Some(input) = names.operation_inputs.get(operation.id.as_str()) {
            module.input(operation, input, &at);
        }

        if let Some(outcome) = names.operation_outcomes.get(operation.id.as_str()) {
            module.context(operation, outcome);
            module.results(operation, outcome, &at)?;
            module.errors(operation, names, outcome, &at);
        }
    }

    Ok(module.writer.finish())
}

/// A part of a request beside its body: what the contract declares, and what the handler reads of it.
struct InputPart<'run> {
    field: &'static str,
    names: &'run Option<InputPartNames>,
    declared: &'run [Param],
    read: Vec<&'run Param>,
    at: IrLocation,
}

struct OperationsModule<'run> {
    ir: &'run ContractIr,
    names: &'run RustNames,
    mount: &'run str,
    access: AccessTypes<'run>,
    types: RustTypes<'run>,
    refusals: &'run mut Refusals,
    writer: RustWriter,
}

impl OperationsModule<'_> {
    fn refuse_stripped_fields(&mut self, operation: &Operation, at: &IrLocation) {
        for (index, field_right) in operation.field_rights.iter().enumerate() {
            let policy_at = at.below_index("fieldRights", index).below(&["inputPolicy"]);

            match &field_right.input_policy {
                Some(InputPolicy::Strip) => self.refusals.waiting(
                    "fieldRight.inputPolicy.strip",
                    "An input member removed when its right is denied",
                    &policy_at,
                    Delivery::Consumer,
                ),
                Some(InputPolicy::Unknown(unknown)) => {
                    self.refusals.unknown_value(&policy_at, unknown.as_str());
                }
                Some(InputPolicy::Reject) | None => {}
            }
        }
    }

    fn input(&mut self, operation: &Operation, names: &OperationInputNames, at: &IrLocation) {
        let params = &operation.params;
        let params_at = at.below(&["params"]);
        let parts = [
            InputPart {
                field: "path",
                names: &names.path,
                declared: &params.path,
                read: params.path.iter().collect(),
                at: params_at.below(&["path"]),
            },
            InputPart {
                field: "query",
                names: &names.query,
                declared: &params.query,
                read: params.query.iter().collect(),
                at: params_at.below(&["query"]),
            },
            InputPart {
                field: "headers",
                names: &names.headers,
                declared: &params.header,
                read: handler_headers(operation),
                at: params_at.below(&["header"]),
            },
        ];
        let mut fields = Vec::with_capacity(parts.len() + 1);

        for part in &parts {
            if let Some(part_names) = part.names {
                self.part(part, part_names);
                fields.push(plain_field(part.field, part_names.type_name.clone()));
            }
        }

        if let Some(input) = &operation.input {
            let body_at = at.below(&["input", "schema"]);
            let body_type = self.types.type_text(&input.schema, &body_at, self.refusals);

            fields.push(StructField {
                // The bytes a signature vouches for, as the other servers print them.
                is_sensitive: is_signed(self.ir, operation) || is_sensitive(&input.schema),
                ..plain_field("body", body_type)
            });
        }

        self.writer.blank_line();
        write_struct(&mut self.writer, STRUCT_DERIVES, &names.input, &fields);
    }

    fn part(&mut self, part: &InputPart<'_>, names: &InputPartNames) {
        let mut fields = Vec::with_capacity(part.read.len());

        for param in &part.read {
            let type_at = param_location(part.declared, param, &part.at).below(&["type"]);
            let type_text = self.param_type(param, &type_at);

            if let Some(name) = names.fields.get(&param.name) {
                fields.push(StructField {
                    is_sensitive: is_sensitive(&param.r#type),
                    ..plain_field(name, type_text)
                });
            }
        }

        self.writer.blank_line();
        write_struct(&mut self.writer, STRUCT_DERIVES, &names.type_name, &fields);
    }

    fn param_type(&mut self, param: &Param, at: &IrLocation) -> String {
        if param.required {
            return self.types.type_text(&param.r#type, at, self.refusals);
        }

        let plain = self.types.plain_type(&param.r#type, at, self.refusals);

        if is_nullable(&param.r#type) {
            return format!("::seampact_runtime::Field<{plain}>");
        }

        format!("Option<{plain}>")
    }
}

fn plain_field(name: &str, type_text: String) -> StructField<'_> {
    StructField {
        doc: Vec::new(),
        name,
        type_text,
        attributes: Vec::new(),
        is_sensitive: false,
    }
}
