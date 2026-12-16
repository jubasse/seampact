//! The issue members `field` and `message`, which only some targets fill: a `schemaInvalid` role
//! binding that reads one by path is refused on the others.

use seampact_ir::{ErrorRole, ErrorRoleBinding};
use seampact_json::{JsonObject, JsonValue};
use seampact_target::{IrLocation, TargetFailure, TargetId};

use crate::refusal_code::ERROR_ISSUE_MEMBER_UNFILLED;
use crate::server_forms::reader::KeptFormsReader;
use crate::server_forms::template_slots::template_json;

/// The targets whose boundary fills `field` and `message` on each schema issue.
const ISSUE_MEMBER_TARGETS: [&str; 1] = ["laravel"];

/// The issue members only those targets fill.
const ISSUE_MEMBERS: [&str; 2] = ["field", "message"];

/// The slot `$each` binds to the element it reads.
const ITEM_SLOT: &str = "item";

/// What a template that is no object of named members is called in a refusal.
const WHOLE_PARAMS: &str = "params";

const ISSUE_MEMBER_FIX: &str = "Bind the role to params that read no `$item.field` or `$item.message`, or generate for a target that fills them (Laravel).";

impl KeptFormsReader<'_> {
    // The params of a `schemaInvalid` binding read by path: the other roles' data has no such
    // member.
    pub(super) fn read_issue_member_reads(
        &mut self,
        binding: &ErrorRoleBinding,
        binding_at: &IrLocation,
        target: TargetId,
    ) -> Result<(), TargetFailure> {
        if binding.role != ErrorRole::SchemaInvalid || fills_issue_members(target) {
            return Ok(());
        }

        let Some(params) = &binding.params else {
            return Ok(());
        };

        for (param, read) in issue_member_reads_by_param(&template_json(params)?) {
            self.refusals.add(
                ERROR_ISSUE_MEMBER_UNFILLED,
                format!(
                    "The role 'schemaInvalid' fills '{param}' from '$item.{read}', which the {target} target does not fill."
                ),
                ISSUE_MEMBER_FIX,
                &binding_at.below(&["params"]),
            );
        }

        Ok(())
    }
}

fn fills_issue_members(target: TargetId) -> bool {
    ISSUE_MEMBER_TARGETS.contains(&target.as_str())
}

// Each member of the params object with the issue members its value reads, once each, in the
// template's order; a template that is no object of named members reports as `params`.
fn issue_member_reads_by_param(params: &JsonValue) -> Vec<(String, &'static str)> {
    let named_members = match params {
        JsonValue::Object(object) if object.text_member("kind") == Some("object") => {
            object.array_member("members")
        }
        _ => &[],
    };
    let mut found: Vec<(String, &'static str)> = Vec::new();

    if named_members.is_empty() {
        add_reads(WHOLE_PARAMS, params, &mut found);

        return found;
    }

    for member in named_members {
        let JsonValue::Object(member) = member else {
            continue;
        };
        let name = member
            .get("name")
            .and_then(|name| match name {
                JsonValue::Object(name) => name.text_member("text"),
                _ => None,
            })
            .unwrap_or(WHOLE_PARAMS);

        if let Some(value) = member.get("value") {
            add_reads(name, value, &mut found);
        }
    }

    found
}

fn add_reads(param: &str, value: &JsonValue, found: &mut Vec<(String, &'static str)>) {
    let mut reads: Vec<&'static str> = Vec::new();

    collect_reads(value, &mut reads);

    for read in reads {
        if !found
            .iter()
            .any(|(known, seen)| known == param && *seen == read)
        {
            found.push((param.to_owned(), read));
        }
    }
}

fn collect_reads(value: &JsonValue, reads: &mut Vec<&'static str>) {
    match value {
        JsonValue::Array(items) => {
            for item in items {
                collect_reads(item, reads);
            }
        }
        JsonValue::Object(object) => {
            if let Some(read) = issue_member_of_slot(object) {
                reads.push(read);
            }

            for member in object.values() {
                collect_reads(member, reads);
            }
        }
        _ => {}
    }
}

// The issue member a `$item.<member>` slot reads, if it is one the targets fill selectively.
fn issue_member_of_slot(object: &JsonObject) -> Option<&'static str> {
    if object.text_member("kind") != Some("slot") || object.text_member("slot") != Some(ITEM_SLOT) {
        return None;
    }

    let JsonValue::Array(path) = object.get("path")? else {
        return None;
    };
    let first = path.first()?.as_text()?;

    ISSUE_MEMBERS
        .iter()
        .copied()
        .find(|member| *member == first)
}
