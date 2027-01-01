//! What `New` refuses whatever the framework, as a declaration of the file that declares `New`.

use seampact_ir::ContractIr;

use crate::contract_tables::claimed_idempotency;
use crate::go_file::GoImports;
use crate::go_literal::string_literal;
use crate::go_names::GoNames;
use crate::go_types::RUNTIME_PACKAGE;
use crate::go_writer::GoWriter;
use crate::handlers_module::HANDLERS_INTERFACE;
use crate::hooks_module::HOOKS_INTERFACE;

/// Writes `newProblems`, which `New` calls with the version of the generator.
///
/// The version of the core comes first. The version of the adapter and what the framework needs are the caller's.
pub fn write_new_checks(
    ir: &ContractIr,
    names: &GoNames,
    imports: &mut GoImports,
    writer: &mut GoWriter,
) {
    let api = ir.api.id.as_str();
    let idempotent: Vec<&str> = ir
        .operations
        .iter()
        .filter(|operation| claimed_idempotency(operation).is_some())
        .map(|operation| operation.id.as_str())
        .collect();

    imports.module(RUNTIME_PACKAGE);
    writer.blank_line();
    writer.line("// newProblems are what New refuses whatever the framework, the version of the runtime first.");
    writer.block(
        &format!(
            "func newProblems(generator string, handlers {HANDLERS_INTERFACE}, hooks {HOOKS_INTERFACE}, \
             store seampact.IdempotencyStore) []error"
        ),
        |body| {
            body.line("var problems []error");
            body.blank_line();
            body.block(
                &format!(
                    "if err := seampact.CheckVersion({}, seampact.Version, {}, generator); err != nil",
                    string_literal(RUNTIME_PACKAGE),
                    string_literal(api)
                ),
                |refused| refused.line("problems = append(problems, err)"),
            );

            let no_handlers = format!(
                "api \"{api}\": the handlers are nil: give New the value that implements {HANDLERS_INTERFACE}"
            );

            write_nil_check(body, imports, "handlers", &no_handlers);

            if !names.hooks.is_empty() {
                let no_hooks = format!(
                    "api \"{api}\": the hooks are nil: give New the value that implements {HOOKS_INTERFACE}"
                );

                write_nil_check(body, imports, "hooks", &no_hooks);
            }

            if !idempotent.is_empty() {
                let no_store = format!(
                    "api \"{api}\": Options.IdempotencyStore is nil, which a retry of {} needs: \
                     set it to the app's seampact.IdempotencyStore",
                    idempotent.join(", ")
                );

                write_nil_check(body, imports, "store", &no_store);
            }

            body.blank_line();
            body.line("return problems");
        },
    );
}

/// Adds the problem `message` when `argument` is nil, or holds a nil pointer.
fn write_nil_check(body: &mut GoWriter, imports: &mut GoImports, argument: &str, message: &str) {
    imports.standard("errors");
    body.blank_line();
    body.block(&format!("if seampact.IsNil({argument})"), |refused| {
        refused.line(&format!(
            "problems = append(problems, errors.New({}))",
            string_literal(message)
        ));
    });
}
