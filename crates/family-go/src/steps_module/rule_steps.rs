//! The method `applyRules`: the app's own rule of each part of the input, asked with a copy of it, then every issue in one
//! refusal.

use seampact_ir::Operation;

use crate::clone_functions::CloneFunctions;
use crate::go_file::GoImports;
use crate::go_writer::GoWriter;
use crate::operation_names::{INPUT_RULES_TYPE, OperationNames};
use crate::value_walk::{Place, VALUE};

/// The argument that holds the app's rules.
const RULES: &str = "rules";
/// The variable of the rule the app set for a part.
const RULE: &str = "rule";
/// The variable of the copy of a body that an assignment does not copy.
const BODY_COPY: &str = "body";

/// Writes the method that asks each rule of `operation`, then refuses what they found; none for a relay or an operation
/// without an input.
pub(super) fn write_rules_method<'run>(
    operation: &'run Operation,
    names: &OperationNames,
    clones: &mut CloneFunctions<'run>,
    imports: &mut GoImports,
    writer: &mut GoWriter,
) {
    if names.input_rules.is_none() {
        return;
    }

    let id = &operation.id;

    writer.blank_line();
    writer.line(&format!(
        "// applyRules asks the app's own rules of the input of {id}, each with a copy of its part. It is the last step."
    ));
    writer.block(
        &format!(
            "func ({VALUE} *{}) applyRules(x *seampact.Exchange, {RULES} {INPUT_RULES_TYPE}) error",
            names.input
        ),
        |method| {
            method.line("issues := new(seampact.Issues)");
            method.blank_line();
            write_rule_calls(operation, names, clones, imports, method);
            method.line("return nil");
        },
    );
}

fn write_rule_calls<'run>(
    operation: &'run Operation,
    names: &OperationNames,
    clones: &mut CloneFunctions<'run>,
    imports: &mut GoImports,
    body: &mut GoWriter,
) {
    let params = &operation.params;
    let parts = [
        ("Path", "InPath", &names.path, &params.path),
        ("Query", "InQuery", &names.query, &params.query),
        ("Headers", "InHeader", &names.headers, &params.header),
    ];

    for (field, request_part, part_names, declared) in parts {
        let Some(part_names) = part_names else {
            continue;
        };
        let mut copy = format!("{VALUE}.{field}");

        if clones.has_part_clone(part_names, declared) {
            copy.push_str(".clone()");
        }

        write_rule_call(names, field, request_part, "", &copy, body);
    }

    if let Some(input) = &operation.input {
        let mut copies = GoWriter::new();

        clones.copy(&Place::new(BODY_COPY), &input.schema, imports, &mut copies);

        let copies = copies.finish();
        let held = format!("{VALUE}.Body");
        let copy = if copies.is_empty() {
            held.as_str()
        } else {
            BODY_COPY
        };

        write_rule_call(names, "Body", "InBody", &copies, copy, body);
    }

    body.block("if issues.Any()", |refused| {
        refused.line("return x.Invalid(issues)");
    });
    body.blank_line();
}

/// Writes the call of the rule of one part, when the app set it, with `copy`: an expression, or the variable of the body
/// that the statements `body_copies` copy in depth.
fn write_rule_call(
    names: &OperationNames,
    field: &str,
    request_part: &str,
    body_copies: &str,
    copy: &str,
    body: &mut GoWriter,
) {
    let set_rule = format!("{RULES}.{}.{field}", names.method);

    body.block(
        &format!("if {RULE} := {set_rule}; {RULE} != nil"),
        |asked| {
            if !body_copies.is_empty() {
                asked.line(&format!("{BODY_COPY} := {VALUE}.{field}"));
                asked.line(body_copies.trim_end());
                asked.blank_line();
            }

            asked.block(
                &format!(
                    "if err := x.ApplyRule(issues, seampact.{request_part}, {RULE}, {copy}); err != nil"
                ),
                |failed| failed.line("return err"),
            );
        },
    );
    body.blank_line();
}
