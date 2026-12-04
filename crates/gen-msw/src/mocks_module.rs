//! The mocks module: a plan per operation, the `Mocks` interface typed from the types link, and
//! `createMocks`.

use seampact_family_fetch_client::type_namespace_name;
use seampact_family_typescript::{ImportClause, import_statement, property_key};
use seampact_js::cmp_utf16;
use seampact_json::stringify_json;
use seampact_plan::routes::compare_route_specificity;
use seampact_target::{
    ExportRef, ImportSpecifierStyle, Link, OperationTypeExports, import_specifier,
};

use crate::error_writings::ErrorWritings;
use crate::mock_plan::MockPlan;
use crate::mock_plan_json::{error_writings_json, mock_plan_json};

/// The module that holds the mocks.
pub const MOCKS_MODULE: &str = "mocks";
/// The module that holds the runtime.
pub const RUNTIME_MODULE: &str = "runtime";
/// The api's index module.
pub const INDEX_MODULE: &str = "index";
/// The extension of every generated module.
pub const MODULE_EXTENSION: &str = ".ts";

/// The member of `Mocks` that lists every default handler, so no operation may take its name.
pub const HANDLERS_MEMBER: &str = "handlers";

/// One operation as the mocks module writes it: its member, its plan and its types.
#[derive(Debug, Clone, PartialEq)]
pub struct MockedOperation {
    /// The member of `Mocks` that holds the operation's handlers.
    pub member: String,
    /// The operation's plan.
    pub plan: MockPlan,
    /// The exports of its types.
    pub types: OperationTypeExports,
}

/// The source of the mocks module: a plan per operation, the `Mocks` interface typed from the
/// types link, and `createMocks`.
#[must_use]
pub fn mocks_module_source(
    operations: &[MockedOperation],
    error_writings: &ErrorWritings,
    types_link: &Link,
) -> String {
    let mocks_file = format!("{MOCKS_MODULE}{MODULE_EXTENSION}");
    let type_of = |export_ref: &ExportRef| {
        format!(
            "{}.{}",
            type_namespace_name(&export_ref.module),
            export_ref.export
        )
    };
    let mut modules: Vec<&str> = operations
        .iter()
        .flat_map(|operation| {
            [
                operation.types.output.module.as_str(),
                operation.types.errors.module.as_str(),
            ]
        })
        .collect();

    modules.sort_by(|left, right| cmp_utf16(left, right));
    modules.dedup();

    let mut import_lines = vec![r#"import type { HttpHandler } from "msw";"#.to_owned()];

    import_lines.extend(modules.into_iter().map(|module| {
        let types_module = ExportRef {
            module: module.to_owned(),
            export: String::new(),
        };
        let specifier = import_specifier(
            types_link,
            &types_module,
            &mocks_file,
            ImportSpecifierStyle::default(),
        );

        import_statement(
            ImportClause::TypeNamespace(&type_namespace_name(module)),
            &specifier,
        )
    }));
    import_lines.push(format!(
        "import {{ type ErrorWritings, type MockConfig, type MockPlan, type OperationMocks, operationMocks }} from \"./{RUNTIME_MODULE}.js\";"
    ));

    [
        import_lines.join("\n"),
        format!(
            "const errorWritings = {} satisfies ErrorWritings;",
            stringify_json(&error_writings_json(error_writings))
        ),
        plans_source(operations),
        mocks_interface_source(operations, &type_of),
        create_mocks_source(operations, &type_of),
    ]
    .join("\n\n")
}

fn plans_source(operations: &[MockedOperation]) -> String {
    let members: Vec<String> = operations
        .iter()
        .map(|operation| {
            format!(
                "{}: {},",
                property_key(&operation.member),
                stringify_json(&mock_plan_json(&operation.plan))
            )
        })
        .collect();

    format!(
        "const plans = {{\n{}\n}} satisfies Record<string, MockPlan>;",
        members.join("\n")
    )
}

fn operation_mocks_type(
    operation: &MockedOperation,
    type_of: &dyn Fn(&ExportRef) -> String,
) -> String {
    format!(
        "OperationMocks<{}, {}>",
        type_of(&operation.types.output),
        type_of(&operation.types.errors)
    )
}

fn mocks_interface_source(
    operations: &[MockedOperation],
    type_of: &dyn Fn(&ExportRef) -> String,
) -> String {
    let members: Vec<String> = operations
        .iter()
        .map(|operation| {
            let route = format!(
                "{} {}",
                operation.plan.method.to_uppercase(),
                operation.plan.route
            )
            .replace("*/", "*\\/");

            format!(
                "/** `{route}` */\nreadonly {}: {};",
                property_key(&operation.member),
                operation_mocks_type(operation, type_of)
            )
        })
        .collect();

    format!(
        "/** The handlers of each operation, and every default handler at once. */\nexport interface Mocks {{\n{}\n\n/** Every operation's default handler, the most specific path first: pass them to `setupServer` or `setupWorker`. */\nreadonly {HANDLERS_MEMBER}: readonly HttpHandler[];\n}}",
        members.join("\n\n")
    )
}

fn create_mocks_source(
    operations: &[MockedOperation],
    type_of: &dyn Fn(&ExportRef) -> String,
) -> String {
    let members: Vec<String> = operations
        .iter()
        .map(|operation| {
            format!(
                "{}: operationMocks<{}, {}>(config, plans.{}, errorWritings),",
                property_key(&operation.member),
                type_of(&operation.types.output),
                type_of(&operation.types.errors),
                operation.member
            )
        })
        .collect();
    let mut by_route: Vec<&MockedOperation> = operations.iter().collect();

    by_route.sort_by(|left, right| compare_route_specificity(&left.plan.route, &right.plan.route));

    let handlers: Vec<String> = by_route
        .iter()
        .map(|operation| format!("mocks.{}.handler,", operation.member))
        .collect();

    format!(
        "/** The mock handlers of every operation, answering under `config.baseUrl` as the api would. */\nexport function createMocks(config: MockConfig): Mocks {{\nconst mocks = {{\n{}\n}};\n\nreturn {{ ...mocks, {HANDLERS_MEMBER}: [\n{}\n] }};\n}}",
        members.join("\n"),
        handlers.join("\n")
    )
}
