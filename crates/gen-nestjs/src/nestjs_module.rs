//! The `nestjs` module of one api: the boundary built from its route table, its reply mode and
//! its identity (its own `ContractException` subclass and module class name) over the `NestJS`
//! placement of the Node server runtime, the fixed exports, and the composite decorator of each
//! operation, named by the operation.

use seampact_diagnostics::InternalError;
use seampact_family_node_server::{
    FrameworkModuleInput, SERVER_RUNTIME_PACKAGE, handler_interface_name, largest_body_limit,
    response_settings_of,
};
use seampact_family_node_server::{handlers_import, hooks_and_routes_imports};
use seampact_family_typescript::root_module_specifier;
use seampact_family_typescript::{
    ExportNames, jsdoc_text, operation_identifier, string_literal, type_script_identifier,
    union_or_never,
};
use seampact_ir::{Access, ContractIr, Operation};
use seampact_json::{JsonValue, stringify_json};
use seampact_naming::{Role, derive_name, split_name};
use seampact_target::{IrLocation, Refusal, TargetFailure};

use crate::nestjs_options::ReplyMode;

/// The module name of the api's framework module.
pub const NESTJS_MODULE: &str = "nestjs";

/// The fixed exports; an operation of the same name takes the reserved-name suffix.
const FIXED_EXPORTS: [&str; 13] = [
    "SeampactModule",
    "SEAMPACT_HOOKS",
    "ContractException",
    "responses",
    "renderContractError",
    "isContractRoute",
    "keepRawBody",
    "renderPreRoutingError",
    "preRoutingFilter",
    "configureApp",
    "LARGEST_BODY_LIMIT",
    "MAX_CHECKED_ERROR_BODY_BYTES",
    "MAX_RENDERED_ISSUES",
];

/// The module's own local names, which an operation decorator must not shadow either.
const LOCAL_NAMES: [&str; 9] = [
    "boundary",
    "createNestBoundary",
    "CONTRACT_API",
    "InputRules",
    "SeampactHooks",
    "Handlers",
    "ErrorsOf",
    "ContractErrors",
    "BoundaryContractException",
];

/// The exports of the docs module, which the index re-exports beside the operation decorators.
const DOCS_EXPORTS: [&str; 4] = [
    "documentedOperation",
    "withContractComponents",
    "assertContractComponents",
    "createContractDocument",
];

const RESERVED_SUFFIX: &str = "_";
const MODULE_CLASS_SUFFIX: &str = "SeampactModule";

/// The class name of the api's module, its type name first (`TasksSeampactModule`), as `NestJS` logs
/// it.
fn module_class_name(ir: &ContractIr) -> Result<String, TargetFailure> {
    let name = derive_name(&split_name(&ir.api.id), Role::Schema, None)
        .map_err(|error| InternalError::new(error.to_string()))?;

    Ok(format!(
        "{}{MODULE_CLASS_SUFFIX}",
        type_script_identifier(&name)?
    ))
}

fn operation_source(operation_id: &str, docs_module: Option<&str>) -> String {
    let boundary_operation = format!("boundary.operation({})", string_literal(operation_id));

    match docs_module {
        None => boundary_operation,
        Some(_) => format!(
            "documentedOperation({boundary_operation}, {})",
            string_literal(operation_id)
        ),
    }
}

/// One member the composite decorator of an operation carries.
struct MemberDecorator {
    member: &'static str,
    source: String,
}

/// The param decorators of an operation beside `input()`: one per part of its input it declares,
/// then its caller's, no principal on a public route and no scopes outside any scope.
fn member_decorators(operation: &Operation) -> Vec<MemberDecorator> {
    let id = string_literal(operation.id.as_str());
    let parts = [
        ("path", !operation.params.path.is_empty()),
        ("query", !operation.params.query.is_empty()),
        ("headers", !operation.params.header.is_empty()),
        ("body", operation.input.is_some()),
    ];
    let caller = [
        ("principal", !matches!(operation.access, Access::Public(_))),
        ("scopes", !operation.scopes.is_empty()),
    ];
    let input_parts = parts
        .into_iter()
        .filter(|(_, declared)| *declared)
        .map(|(part, _)| MemberDecorator {
            member: part,
            source: format!("boundary.inputPart({id}, {})", string_literal(part)),
        });
    let caller_parts = caller
        .into_iter()
        .filter(|(_, declared)| *declared)
        .map(|(member, _)| MemberDecorator {
            member,
            source: format!("boundary.{member}({id})"),
        });

    input_parts.chain(caller_parts).collect()
}

fn decorator_doc(operation_id: &str, name: &str, members: &[&str]) -> String {
    let member_doc = if members.is_empty() {
        String::new()
    } else {
        let listed: Vec<String> = members
            .iter()
            .map(|member| format!("`{name}.{member}()`"))
            .collect();

        format!("; {} read one part of it or its caller", listed.join(", "))
    };

    let operation_id = jsdoc_text(operation_id);

    format!(
        "/** The route of '{operation_id}'; `{name}.input()` is its validated input{member_doc}. */"
    )
}

/// The composite decorator of each operation, named by the operation.
fn operation_decorators(
    ir: &ContractIr,
    docs_module: Option<&str>,
    refusals: &mut Vec<Refusal>,
) -> Result<Vec<String>, TargetFailure> {
    let mut names = ExportNames::new(NESTJS_MODULE);
    let mut reserved: Vec<&str> = FIXED_EXPORTS.into_iter().chain(LOCAL_NAMES).collect();

    if docs_module.is_some() {
        reserved.extend(DOCS_EXPORTS);
    }

    let mut decorators: Vec<String> = Vec::new();

    for (index, operation) in ir.operations.iter().enumerate() {
        let identifier = operation_identifier(operation)?;
        let name = if reserved.contains(&identifier.as_str()) {
            format!("{identifier}{RESERVED_SUFFIX}")
        } else {
            identifier
        };

        names.claim(
            &name,
            &IrLocation::operation_location(index, operation.id.clone()),
            refusals,
        );

        let members = member_decorators(operation);
        let source = operation_source(operation.id.as_str(), docs_module);
        let decorator = if members.is_empty() {
            source
        } else {
            let assigned: Vec<String> = members
                .iter()
                .map(|member| format!("{}: {}", member.member, member.source))
                .collect();

            format!("Object.assign({source}, {{ {} }})", assigned.join(", "))
        };
        let member_names: Vec<&str> = members.iter().map(|member| member.member).collect();
        let doc = decorator_doc(operation.id.as_str(), &name, &member_names);

        decorators.push(format!("{doc}\nexport const {name} = {decorator};"));
    }

    Ok(decorators)
}

/// The source of the `nestjs` module under `reply`; pushes the refusals of the names.
///
/// # Errors
///
/// [`TargetFailure::Internal`] for a name the naming rules cannot derive.
pub fn nestjs_module_source(
    input: &FrameworkModuleInput<'_>,
    reply: ReplyMode,
    refusals: &mut Vec<Refusal>,
) -> Result<String, TargetFailure> {
    let ir = input.ir;
    let docs_module = input.docs_module;
    let decorators = operation_decorators(ir, docs_module, refusals)?;

    let mut handler_methods: Vec<String> = Vec::new();

    for operation in &ir.operations {
        handler_methods.push(format!(
            "Handlers.{}[{}]",
            handler_interface_name(ir, operation)?,
            string_literal(&operation_identifier(operation)?)
        ));
    }

    let error_types = union_or_never(&handler_methods);
    let mut lines = vec![
        format!(
            "import {{ ContractException as BoundaryContractException, createNestBoundary, type ErrorsOf }} from \"{SERVER_RUNTIME_PACKAGE}/nestjs\";"
        ),
        handlers_import(input.import_specifiers),
    ];

    lines.extend(hooks_and_routes_imports(input.import_specifiers));

    if let Some(docs_module) = docs_module {
        lines.push(format!(
            "import {{ documentedOperation }} from \"{}\";",
            root_module_specifier(docs_module, input.import_specifiers)
        ));
    }

    lines.extend([
        String::new(),
        format!(
            "export {{ MAX_CHECKED_ERROR_BODY_BYTES, MAX_RENDERED_ISSUES }} from \"{SERVER_RUNTIME_PACKAGE}\";"
        ),
        String::new(),
        "/** Every error a handler of the api returns. */".to_owned(),
        format!("type ContractErrors = ErrorsOf<{error_types}>;"),
        String::new(),
        "/** A declared error a handler or a service throws: `new ContractException(code, params)`. */".to_owned(),
        "export class ContractException extends BoundaryContractException<ContractErrors> {}".to_owned(),
        String::new(),
        format!(
            "const boundary = createNestBoundary<SeampactHooks, InputRules>(CONTRACT_API, {}, {{ contractException: ContractException, moduleClassName: {} }});",
            boundary_settings_json(input, reply),
            string_literal(&module_class_name(ir)?)
        ),
        String::new(),
        "/** The api's dynamic module: `SeampactModule.forRoot(hooks, { logger, responses, bodyValidation, inputRules })` or `forRootAsync({ imports, inject, useFactory }, options)`. */".to_owned(),
        "export const SeampactModule = boundary.SeampactModule;".to_owned(),
        "/** The injection token of the api's hooks, for a test's `overrideProvider`. */".to_owned(),
        "export const SEAMPACT_HOOKS = boundary.SEAMPACT_HOOKS;".to_owned(),
        "/** Overrides the `responses` mode on a controller or a method. */".to_owned(),
        "export const responses = boundary.responses;".to_owned(),
        "/** Writes a contract error in the api's format, for an app filter. */".to_owned(),
        "export const renderContractError = boundary.renderContractError;".to_owned(),
        "/** True on a contract route, for a global interceptor that answers without `next.handle()`. */".to_owned(),
        "export const isContractRoute = boundary.isContractRoute;".to_owned(),
        "/** The JSON parser's `verify` function that keeps the raw body of signed routes, with `rawBody` off. */".to_owned(),
        "export const keepRawBody = boundary.keepRawBody;".to_owned(),
        "/** Renders a refusal raised before routing on a contract path; false when it does nothing. */".to_owned(),
        "export const renderPreRoutingError = boundary.renderPreRoutingError;".to_owned(),
        "/** A global filter for refusals raised before routing. */".to_owned(),
        "export const preRoutingFilter = boundary.preRoutingFilter;".to_owned(),
        "/** Installs the contract routes' JSON parsers, NestJS's default one for the app's routes, and `preRoutingFilter`. */".to_owned(),
        "export const configureApp = boundary.configureApp;".to_owned(),
        "/** The largest route body limit; the app's JSON parser limit must be at least this. */".to_owned(),
        format!("export const LARGEST_BODY_LIMIT = {};", largest_body_limit(ir)),
        String::new(),
        decorators.join("\n\n"),
        String::new(),
    ]);

    Ok(lines.join("\n"))
}

fn boundary_settings_json(input: &FrameworkModuleInput<'_>, reply: ReplyMode) -> String {
    let settings = response_settings_of(input.options);

    stringify_json(&JsonValue::object([
        ("responses", JsonValue::text(settings.responses.as_str())),
        ("bodyValidation", JsonValue::Bool(settings.body_validation)),
        ("reply", JsonValue::text(reply.as_str())),
    ]))
}
