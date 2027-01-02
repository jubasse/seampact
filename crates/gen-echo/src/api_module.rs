//! The file of what the app calls: `Options`, `API`, `New` and the route of each operation.

use seampact_family_go::{
    GoField, GoImports, GoNames, GoWriter, RUNTIME_PACKAGE, go_file, keyed_value, one_per_line,
    serve_call, string_literal, write_new_checks,
};
use seampact_ir::ContractIr;
use seampact_target::GENERATOR_VERSION;

use crate::generate::ECHO_PACKAGE;

/// The import path of the adapter, whose version `New` checks beside that of the runtime.
pub(crate) const ADAPTER_PACKAGE: &str = "github.com/jubasse/seampact/go/seampactecho";

const STEPS_SIGNATURE: &str =
    "func(c *echo.Context, x *seampact.Exchange) (seampact.StoredResponse, error)";

/// The file `api.go` of the package `package`.
pub(crate) fn api_module(ir: &ContractIr, names: &GoNames, package: &str) -> String {
    let api = ir.api.id.as_str();
    let mut imports = GoImports::default();
    let mut writer = GoWriter::new();

    imports.standard("errors");
    imports.module(RUNTIME_PACKAGE);
    imports.module(ADAPTER_PACKAGE);
    imports.module(ECHO_PACKAGE);

    write_types(api, &mut writer);
    write_new(api, &mut writer);
    write_new_checks(ir, names, &mut imports, &mut writer);
    write_routes(ir, names, &mut writer);

    go_file(package, &[], &imports, writer)
}

fn field(comment: &str, name: &str, type_text: &str) -> GoField {
    GoField {
        comment: vec![format!("// {comment}")],
        name: Some(name.to_owned()),
        type_text: type_text.to_owned(),
        tag: None,
    }
}

fn write_types(api: &str, writer: &mut GoWriter) {
    writer.line(&format!(
        "// Options are what the app gives the api {api} beside its handlers and its hooks."
    ));
    writer.structure(
        "Options",
        &[
            field(
                "IdempotencyStore keeps the reply of each idempotency key.",
                "IdempotencyStore",
                "seampact.IdempotencyStore",
            ),
            field(
                "InputRules are the app's own rules of the inputs.",
                "InputRules",
                "InputRules",
            ),
            field(
                "Middleware gives the middleware of the route of an operation.",
                "Middleware",
                "func(operation OperationID) []echo.MiddlewareFunc",
            ),
            field(
                "OnUnexpectedError is told of each unexpected error; nil leaves it to the log.",
                "OnUnexpectedError",
                "func(c *echo.Context, err error, failure seampact.Failure)",
            ),
        ],
    );
    writer.blank_line();
    writer.line(&format!(
        "// API is the api {api} on echo: Register, RegisterGroup, Check and ErrorHandler are those of its boundary."
    ));
    writer.block("type API struct", |body| {
        body.line("*seampactecho.Boundary");
    });
}

fn write_new(api: &str, writer: &mut GoWriter) {
    let version = string_literal(GENERATOR_VERSION);

    writer.blank_line();
    writer.line(&format!(
        "// New builds the api {api} from what the app gives, or tells every reason it cannot."
    ));
    writer.block(
        "func New(handlers Handlers, hooks Hooks, options Options) (*API, error)",
        |body| {
            body.line("var problems []error");
            body.blank_line();
            body.block(
                &format!(
                    "if err := seampact.CheckVersion({}, seampactecho.Version, {}, {version}); err != nil",
                    string_literal(ADAPTER_PACKAGE),
                    string_literal(api),
                ),
                |refused| refused.line("problems = append(problems, err)"),
            );
            body.blank_line();
            body.line(&format!(
                "problems = append(problems, newProblems({version}, handlers, hooks, options.IdempotencyStore)...)"
            ));
            body.blank_line();
            body.block("if len(problems) > 0", |refused| {
                refused.line("return nil, errors.Join(problems...)");
            });
            body.blank_line();
            body.line("settings := seampactecho.Settings{OnUnexpectedError: options.OnUnexpectedError}");
            body.blank_line();
            body.block("if middleware := options.Middleware; middleware != nil", |set| {
                set.block(
                    "settings.Middleware = func(operation string) []echo.MiddlewareFunc",
                    |closure| closure.line("return middleware(OperationID(operation))"),
                );
            });
            body.blank_line();
            body.line("served := routes(handlers, hooks, options.IdempotencyStore, options.InputRules)");
            body.blank_line();
            body.line("return &API{Boundary: seampactecho.New(api, served, settings)}, nil");
        },
    );
}

/// Writes `routes`, which binds each operation to the function that serves it.
fn write_routes(ir: &ContractIr, names: &GoNames, writer: &mut GoWriter) {
    let routes: Vec<String> = ir
        .operations
        .iter()
        // A name `GoNames` lacks was refused there.
        .filter_map(|operation| {
            let operation_names = names.operations.get(operation.id.as_str())?;
            let call = serve_call(operation, operation_names);
            let mut steps = GoWriter::new();

            steps.block(STEPS_SIGNATURE, |body| body.line(&format!("return {call}")));

            Some(keyed_value(
                "",
                &[
                    ("Operation".to_owned(), operation_names.operation_value()),
                    ("Steps".to_owned(), steps.finish().trim_end().to_owned()),
                ],
            ))
        })
        .collect();

    writer.blank_line();
    writer.line("// routes are the route of each operation, with the function that serves it.");
    writer.block(
        "func routes(handlers Handlers, hooks Hooks, store seampact.IdempotencyStore, rules InputRules) []seampactecho.Route",
        |body| {
            body.line(&one_per_line("return []seampactecho.Route{", &routes, "}"));
        },
    );
}
