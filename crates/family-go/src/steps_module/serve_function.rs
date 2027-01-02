//! The function that serves one operation: its steps in the check order, then the app's handler and its reply.

use seampact_ir::Operation;

use crate::contract_tables::claimed_idempotency;
use crate::go_file::GoImports;
use crate::go_framework::GoFramework;
use crate::go_literal::string_literal;
use crate::go_writer::GoWriter;
use crate::hooks_module::HOOKS_INTERFACE;
use crate::operation_names::{INPUT_RULES_TYPE, OperationNames};
use crate::operations_module::{links_to_successor, page_facts_method, result_method};
use crate::steps_module::cache_headers::write_cache_headers;
use crate::steps_module::restrict_method::AskedInput;

pub(super) const INPUT: &str = "input";

/// A parameter of a serve function beyond those every operation has.
struct ExtraParameter {
    name: &'static str,
    type_text: &'static str,
}

/// The parameters an operation's serve function takes after `c`, `x`, `handlers` and `hooks`: the
/// store of an operation that claims an idempotency key, then the rules of one the app may set
/// rules for.
fn extra_parameters(operation: &Operation, names: &OperationNames) -> Vec<ExtraParameter> {
    let store = claimed_idempotency(operation).map(|_| ExtraParameter {
        name: "store",
        type_text: "seampact.IdempotencyStore",
    });
    let rules = names.input_rules.as_ref().map(|_| ExtraParameter {
        name: "rules",
        type_text: INPUT_RULES_TYPE,
    });

    store.into_iter().chain(rules).collect()
}

/// The call of the function that serves `operation`, over variables named as its parameters are:
/// `serve<Method>(c, x, handlers, hooks[, store][, rules])`.
#[must_use]
pub fn serve_call(operation: &Operation, names: &OperationNames) -> String {
    let mut arguments = vec!["c", "x", "handlers", "hooks"];

    arguments.extend(
        extra_parameters(operation, names)
            .iter()
            .map(|parameter| parameter.name),
    );

    format!("serve{}({})", names.method, arguments.join(", "))
}

/// Writes the function `seampact.Serve` runs for `operation`, whose handler `interface` holds.
pub(super) fn write_serve_function(
    operation: &Operation,
    names: &OperationNames,
    interface: &str,
    framework: GoFramework<'_>,
    asked: Option<&AskedInput>,
    imports: &mut GoImports,
    writer: &mut GoWriter,
) {
    let id = &operation.id;
    let is_claimed = claimed_idempotency(operation).is_some();
    let mut arguments = vec![
        format!("c {}", framework.context_type),
        "x *seampact.Exchange".to_owned(),
        format!("handlers {interface}"),
        format!("hooks {HOOKS_INTERFACE}"),
    ];

    arguments.extend(
        extra_parameters(operation, names)
            .iter()
            .map(|parameter| format!("{} {}", parameter.name, parameter.type_text)),
    );

    imports.standard("errors");
    writer.blank_line();
    writer.line(&format!(
        "// serve{} answers {id}: the steps in the order of the contract, then the handler and its reply.",
        names.method
    ));
    writer.block(
        &format!(
            "func serve{}({}) (seampact.StoredResponse, error)",
            names.method,
            arguments.join(", ")
        ),
        |body| {
            body.line(&format!("var {INPUT} {}", names.input));
            body.blank_line();
            write_step(body, &format!("{INPUT}.access(c, x, hooks)"));
            write_step(body, &format!("{INPUT}.check(c, x, hooks)"));

            if is_claimed {
                body.block(
                    &format!(
                        "if replay, isReplay, err := {INPUT}.claim(x, store); isReplay || err != nil"
                    ),
                    |answered| answered.line("return replay, err"),
                );
                body.blank_line();
            }

            if names.input_rules.is_some() {
                write_step(body, &format!("{INPUT}.applyRules(x, rules)"));
            }

            if let Some(asked) = asked
                && !asked.copies.is_empty()
            {
                body.line(asked.copies.trim_end());
                body.blank_line();
            }

            write_handler_call(operation, names, body);

            if let Some(asked) = asked {
                write_step(body, &format!("{}.restrict(c, x, hooks, reply)", asked.name));
            }

            write_cache_headers(operation, INPUT, imports, body);

            if names.page.is_some() {
                write_page_reply(names, body);
            }

            body.line("return x.Reply(reply)");
        },
    );
}

fn write_handler_call(operation: &Operation, names: &OperationNames, body: &mut GoWriter) {
    let nil_result = format!(
        "the handler of operation \"{}\" returned a nil result and no error; return one of them",
        operation.id
    );

    body.line(
        "// The client may be gone, or the deadline of the app over, since the request came in.",
    );
    write_step(body, "x.Context().Err()");
    body.line(&format!(
        "result, err := handlers.{}(x.Context(), {INPUT})",
        names.method
    ));
    write_return_on_error(body);
    body.block("if seampact.IsNil(result)", |missing| {
        missing.line(&format!(
            "return seampact.StoredResponse{{}}, errors.New({})",
            string_literal(&nil_result)
        ));
    });
    body.blank_line();

    let exchange = if links_to_successor(operation) {
        "x"
    } else {
        ""
    };

    body.line(&format!(
        "reply, err := result.{}({exchange})",
        result_method(&names.result)
    ));
    write_return_on_error(body);
}

/// Writes the reply of a success that is a page, which the runtime renders from its table.
fn write_page_reply(names: &OperationNames, body: &mut GoWriter) {
    let facts_method = page_facts_method(&names.result);
    let table = format!("page{}", names.stem());

    body.block(
        &format!("if facts := result.{facts_method}(); facts != nil"),
        |page| {
            page.line(&format!(
                "return x.ReplyPage({table}, reply.Header, reply.Body, *facts)"
            ));
        },
    );
    body.blank_line();
}

/// Writes the call of a `step` that answers an error alone, and stops the request on it.
fn write_step(body: &mut GoWriter, step: &str) {
    body.block(&format!("if err := {step}; err != nil"), |stopped| {
        stopped.line("return seampact.StoredResponse{}, err");
    });
    body.blank_line();
}

fn write_return_on_error(body: &mut GoWriter) {
    body.block("if err != nil", |failed| {
        failed.line("return seampact.StoredResponse{}, err");
    });
    body.blank_line();
}
