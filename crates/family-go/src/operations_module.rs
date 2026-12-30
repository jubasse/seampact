//! The file of what the handler of each operation receives and answers: its input, a struct per part of the request, and
//! its successes behind a sealed interface.

mod results;

use seampact_code_model::{access_identity, principal_schema};
use seampact_ir::{Access, ContractIr, Operation, Param, TypeUse};
use seampact_plan::server_forms::{
    Delivery, Refusals, handler_headers, is_signed, param_location, refuse_restricted_sort_keys,
};
use seampact_target::IrLocation;

use crate::check_functions::CheckFunctions;
use crate::clone_functions::CloneFunctions;
use crate::go_file::{GoImports, go_file};
use crate::go_literal::string_literal;
use crate::go_names::GoNames;
use crate::go_types::{GoTypes, RUNTIME_PACKAGE};
use crate::go_writer::{GoConstant, GoField, GoWriter};
use crate::operation_names::{MemberNames, OPERATION_ID_TYPE, OperationNames};
use crate::redaction::{MemberDisplay, PrintedMember, SensitiveSchemas, write_redacted_methods};
use crate::schemas_module::{SCHEMAS_PACKAGE, json_tag, refuse_unwritable_name};
use crate::value_walk::{Place, VALUE};

/// The package an api's server is written to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServerPackage<'run> {
    /// Its name.
    pub name: &'run str,
    /// The import path of the package `schemas` below it.
    pub schemas_path: &'run str,
}

/// The file `operations.go` of `package`, in the order of the contract's operations.
///
/// The functions its methods call come from `clones` and `checks`, which the caller writes in a file of the package. A
/// form this library does not write is refused through `refusals`.
#[must_use]
pub fn operations_module<'run>(
    ir: &'run ContractIr,
    names: &'run GoNames,
    package: ServerPackage<'run>,
    clones: &mut CloneFunctions<'run>,
    checks: &mut CheckFunctions<'run>,
    refusals: &mut Refusals,
) -> String {
    let mut module = OperationsModule {
        ir,
        types: GoTypes::beside_schemas(ir, names, package.schemas_path),
        schemas_path: package.schemas_path,
        sensitive: SensitiveSchemas::of(ir),
        clones,
        checks,
        refusals,
        imports: GoImports::default(),
        writer: GoWriter::new(),
    };

    module.operation_ids(names);

    for (index, operation) in ir.operations.iter().enumerate() {
        let at = IrLocation::operation_location(index, operation.id.clone());

        refuse_restricted_sort_keys(operation, &at, module.refusals);

        // A name `GoNames` lacks was refused there.
        if let Some(operation_names) = names.operations.get(operation.id.as_str()) {
            module.input(operation, operation_names, &at);
            module.results(operation, operation_names, &at);
        }
    }

    let comment = format!(
        "// Package {} is the server of the api {} of the contract.",
        package.name,
        ir.api.id.as_str()
    );

    go_file(package.name, &[comment], &module.imports, module.writer)
}

struct OperationsModule<'module, 'run> {
    ir: &'run ContractIr,
    types: GoTypes<'run>,
    schemas_path: &'run str,
    sensitive: SensitiveSchemas<'run>,
    clones: &'module mut CloneFunctions<'run>,
    checks: &'module mut CheckFunctions<'run>,
    refusals: &'module mut Refusals,
    imports: GoImports,
    writer: GoWriter,
}

/// A part of a request beside its body: what the contract declares, and what the handler reads of it.
struct InputPart<'run> {
    /// The field of the input that holds it.
    field: &'static str,
    /// What its members are, as a sentence says it.
    described: &'static str,
    declared: &'run [Param],
    read: Vec<&'run Param>,
    at: IrLocation,
    /// How a rule of the app names the parameters.
    wire_name: fn(&str) -> String,
}

/// A field of a struct of the package, as the struct prints it.
struct StructMember {
    field: GoField,
    printed: PrintedMember,
    leads_to_a_secret: bool,
}

impl StructMember {
    fn new(name: &str, type_text: String, display: MemberDisplay) -> Self {
        Self {
            field: GoField {
                comment: Vec::new(),
                name: Some(name.to_owned()),
                type_text,
                tag: None,
            },
            printed: PrintedMember {
                field: name.to_owned(),
                log_key: name.to_lowercase(),
                display,
            },
            leads_to_a_secret: display != MemberDisplay::Value,
        }
    }
}

impl<'run> OperationsModule<'_, 'run> {
    fn input(&mut self, operation: &'run Operation, names: &'run OperationNames, at: &IrLocation) {
        let params = &operation.params;
        let params_at = at.below(&["params"]);
        let parts = [
            (
                &names.path,
                InputPart {
                    field: "Path",
                    described: "path parameters",
                    declared: &params.path,
                    read: params.path.iter().collect(),
                    at: params_at.below(&["path"]),
                    wire_name: str::to_owned,
                },
            ),
            (
                &names.query,
                InputPart {
                    field: "Query",
                    described: "query parameters",
                    declared: &params.query,
                    read: params.query.iter().collect(),
                    at: params_at.below(&["query"]),
                    wire_name: str::to_owned,
                },
            ),
            (
                &names.headers,
                InputPart {
                    field: "Headers",
                    described: "headers",
                    declared: &params.header,
                    read: handler_headers(operation),
                    at: params_at.below(&["header"]),
                    wire_name: str::to_ascii_lowercase,
                },
            ),
        ];
        let mut members = Vec::with_capacity(parts.len() + 3);

        for (part_names, part) in &parts {
            if let Some(part_names) = part_names {
                members.push(self.part(operation, part, part_names));
            }
        }

        members.extend(self.body(operation, at));
        members.extend(self.principal(operation, at));

        if let Some(scopes) = &names.scopes {
            self.scopes(operation, scopes);
            members.push(StructMember::new(
                "Scopes",
                scopes.type_name.clone(),
                MemberDisplay::Redacted,
            ));
        }

        self.structure(
            &names.input,
            &[format!(
                "// {} is what the handler of {} receives.",
                names.input, operation.id
            )],
            members,
        );
    }

    /// Writes `OperationID` and the constant of each operation.
    fn operation_ids(&mut self, names: &GoNames) {
        let constants: Vec<GoConstant> = self
            .ir
            .operations
            .iter()
            .filter_map(|operation| {
                let id = operation.id.as_str();
                // A name `GoNames` lacks was refused there.
                let operation_names = names.operations.get(id)?;

                Some(GoConstant {
                    comment: Vec::new(),
                    name: operation_names.id_constant.clone(),
                    type_text: OPERATION_ID_TYPE.to_owned(),
                    value: string_literal(id),
                })
            })
            .collect();

        self.writer.line(&format!(
            "// {OPERATION_ID_TYPE} is the contract's id of an operation."
        ));
        self.writer
            .line(&format!("type {OPERATION_ID_TYPE} string"));
        self.writer.blank_line();
        self.writer.constants(&constants);
    }

    /// Writes the struct of `part`; its value is the member of the input that holds it.
    fn part(
        &mut self,
        operation: &Operation,
        part: &InputPart<'run>,
        names: &MemberNames,
    ) -> StructMember {
        let type_name = &names.type_name;
        let mut members = Vec::with_capacity(part.read.len());
        let mut copies = GoWriter::new();

        for param in &part.read {
            let at = param_location(part.declared, param, &part.at);

            refuse_unwritable_name(&param.name, &at.below(&["name"]), self.refusals);

            let held = self.types.param_type(
                param,
                &at.below(&["type"]),
                &mut self.imports,
                self.refusals,
            );
            let Some(field) = names.fields.get(&param.name) else {
                continue;
            };
            let wire_name = (part.wire_name)(&param.name);
            let display = self
                .sensitive
                .display_of_use(&param.r#type, &held.type_text);
            let mut member = StructMember::new(field, held.type_text, display);

            member.field.tag = Some(json_tag(&wire_name, held.absent_option));
            member.printed.log_key = wire_name;
            member.leads_to_a_secret = self.sensitive.is_reached_by(&param.r#type);
            members.push(member);
            self.clones.copy_member(
                &Place::new(&format!("{VALUE}.{field}")),
                self.types.param_shape(param),
                &param.r#type,
                &mut self.imports,
                &mut copies,
            );
        }

        let is_redacted = members.iter().any(|member| member.leads_to_a_secret);
        let comment = format!(
            "// {type_name} holds the {} of {}.",
            part.described, operation.id
        );

        self.structure(type_name, &[comment], members);

        // The app's rules read a copy, and a relay has none.
        if operation.relays.is_none() {
            write_part_copy(&mut self.writer, type_name, &copies.finish());
        }

        StructMember {
            leads_to_a_secret: is_redacted,
            ..StructMember::new(part.field, type_name.clone(), MemberDisplay::Value)
        }
    }

    fn body(&mut self, operation: &'run Operation, at: &IrLocation) -> Option<StructMember> {
        let schema = &operation.input.as_ref()?.schema;
        let body_at = at.below(&["input", "schema"]);
        let type_text = self
            .types
            .type_text(schema, &body_at, &mut self.imports, self.refusals);
        // The bytes a signature vouches for, as the other servers print them.
        let display = if is_signed(self.ir, operation) {
            MemberDisplay::Redacted
        } else {
            self.sensitive.display_of_use(schema, &type_text)
        };
        let mut body = StructMember::new("Body", type_text, display);

        body.leads_to_a_secret |= self.sensitive.is_reached_by(schema);

        Some(body)
    }

    /// Who calls, a pointer where a caller without credentials is let in; none on a public operation.
    fn principal(&mut self, operation: &Operation, at: &IrLocation) -> Option<StructMember> {
        if let Access::Unknown(unknown) = &operation.access {
            self.refusals
                .unknown_value(&at.below(&["access", "kind"]), unknown.tag());
        }

        let access = access_identity(operation)?;
        let principal_at =
            IrLocation::root().below(&["identities", access.identity.as_str(), "principal"]);
        let Some(schema) = principal_schema(self.ir, access.identity) else {
            self.refusals.waiting(
                "principal.variants",
                "A principal of several variants",
                &principal_at,
                Delivery::AfterOneZero,
            );

            return None;
        };
        let type_name = self.types.schema_type(
            schema.as_str(),
            &principal_at.below(&["schema"]),
            self.refusals,
        );
        let pointer = if access.optional { "*" } else { "" };

        self.imports.module(self.schemas_path);

        Some(StructMember::new(
            "Principal",
            format!("{pointer}{SCHEMAS_PACKAGE}.{type_name}"),
            MemberDisplay::Redacted,
        ))
    }

    fn scopes(&mut self, operation: &Operation, names: &MemberNames) {
        let members = names
            .fields
            .iter()
            .map(|(scope_id, field)| {
                let type_text = "seampact.ResolvedScope".to_owned();
                let mut member = StructMember::new(field, type_text, MemberDisplay::Redacted);

                member.printed.log_key.clone_from(scope_id);

                member
            })
            .collect();
        let comment = format!(
            "// {} holds the resolved scopes of {}.",
            names.type_name, operation.id
        );

        self.imports.module(RUNTIME_PACKAGE);
        self.structure(&names.type_name, &[comment], members);
    }

    /// Writes the struct `type_name`, with the methods that hide what is secret in it.
    fn structure(&mut self, type_name: &str, comment: &[String], members: Vec<StructMember>) {
        let is_redacted = members.iter().any(|member| member.leads_to_a_secret);
        let (fields, printed): (Vec<GoField>, Vec<PrintedMember>) = members
            .into_iter()
            .map(|member| (member.field, member.printed))
            .unzip();

        self.writer.blank_line();
        self.writer.lines(comment);
        self.writer.structure(type_name, &fields);

        if is_redacted {
            write_redacted_methods(
                &mut self.writer,
                &mut self.imports,
                type_name,
                None,
                &printed,
            );
        }
    }

    /// A member that holds a value of `type_use`, as the Go type `type_text`.
    fn answered_member(&self, field: &str, type_text: String, type_use: &TypeUse) -> StructMember {
        let display = self.sensitive.display_of_use(type_use, &type_text);

        StructMember {
            leads_to_a_secret: self.sensitive.is_reached_by(type_use),
            ..StructMember::new(field, type_text, display)
        }
    }
}

/// Writes the method that copies a part of an input with the statements `copies`; none when an assignment copies it.
fn write_part_copy(writer: &mut GoWriter, type_name: &str, copies: &str) {
    if copies.is_empty() {
        return;
    }

    writer.blank_line();
    writer.line(&format!(
        "// clone copies {VALUE} in depth: no change of the copy reaches it."
    ));
    writer.block(
        &format!("func ({VALUE} {type_name}) clone() {type_name}"),
        |body| {
            body.line(copies.trim_end());
            body.blank_line();
            body.line(&format!("return {VALUE}"));
        },
    );
}
