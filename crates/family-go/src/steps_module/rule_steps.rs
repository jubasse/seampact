//! The last step of the method `check`: the app's own rule of each part of the input, asked with a copy of it, then every
//! issue in one refusal.

use seampact_ir::Operation;

use crate::clone_functions::CloneFunctions;
use crate::go_file::GoImports;
use crate::go_writer::GoWriter;
use crate::operation_names::OperationNames;
use crate::value_walk::{Place, VALUE};

/// The argument of `check` that holds the app's rules.
pub(super) const RULES: &str = "rules";
/// The variable of the copy of a body that an assignment does not copy.
const BODY_COPY: &str = "body";

/// Writes the call of each rule of `operation`, then the refusal of what they found; none for a relay or an operation
/// without an input. The variable `issues` is the one of the input's checks, which are over.
pub(super) fn write_rule_steps<'run>(
    operation: &'run Operation,
    names: &OperationNames,
    clones: &mut CloneFunctions<'run>,
    imports: &mut GoImports,
    body: &mut GoWriter,
) {
    if names.input_rules.is_none() {
        return;
    }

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

        write_rule_call(names, field, request_part, &copy, body);
    }

    if let Some(input) = &operation.input {
        let mut copies = GoWriter::new();

        clones.copy(&Place::new(BODY_COPY), &input.schema, imports, &mut copies);

        let copies = copies.finish();
        let held = format!("{VALUE}.Body");
        let copy = if copies.is_empty() {
            held.as_str()
        } else {
            body.line(&format!("{BODY_COPY} := {held}"));
            body.line(copies.trim_end());
            body.blank_line();

            BODY_COPY
        };

        write_rule_call(names, "Body", "InBody", copy, body);
    }

    body.block("if issues.Any()", |refused| {
        refused.line("return x.Invalid(issues)");
    });
    body.blank_line();
}

fn write_rule_call(
    names: &OperationNames,
    field: &str,
    request_part: &str,
    copy: &str,
    body: &mut GoWriter,
) {
    let rule = format!("{RULES}.{}.{field}", names.method);

    body.block(
        &format!(
            "if err := x.ApplyRule(issues, seampact.{request_part}, {rule}, {copy}); err != nil"
        ),
        |failed| failed.line("return err"),
    );
    body.blank_line();
}
