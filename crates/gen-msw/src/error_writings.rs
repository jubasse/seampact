//! How a declared error is written on the wire: the format's error body filled with the code's
//! own values, and what each operation attaches to its codes.

use indexmap::IndexMap;
use seampact_ir::{Absent, ContractIr, MemberName, Operation, Template, WireFormat};
use seampact_js::cmp_utf16;
use seampact_json::{JsonNumber, JsonObject, JsonValue};
use seampact_plan::client::PlannedOperation;
use seampact_target::{IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet};

use crate::mock_plan::MockPlan;

const PARAMS_MERGE: &str = "params";

/// The slots of an error body the code itself fills; the others (a trace id, the request's
/// instance) are the server's own and stay absent in a mock answer, as the format's `absent`
/// renders them.
const ERROR_CODE_SLOTS: [&str; 4] = ["code", "title", "status", "nature"];

/// How a declared error is written.
#[derive(Debug, Clone, PartialEq)]
pub struct ErrorWriting {
    /// The response status.
    pub status: i64,
    /// The media type.
    pub media: String,
    /// The error body, its members filled.
    pub body: JsonObject,
    /// Whether the code's params are merged into the body.
    pub merge_params: bool,
    /// Whether the answer carries `Cache-Control: no-store`.
    pub no_store: bool,
}

/// The retry header of an error, as the runtime reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetryHeaderAttachment {
    /// The header's name.
    pub name: String,
    /// The param of the code that holds the delay.
    pub param: String,
    /// The delay's unit.
    pub unit: String,
}

/// What an operation attaches to one of its error codes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ErrorAttachment {
    /// The retry header, for a code that carries one.
    pub retry_header: Option<RetryHeaderAttachment>,
}

/// The error writings of an api, by format id, then by code.
pub type ErrorWritings = IndexMap<String, IndexMap<String, ErrorWriting>>;

/// The attachment of each error `planned` recognises.
pub fn error_attachments(
    operation: &Operation,
    planned: &PlannedOperation,
) -> IndexMap<String, ErrorAttachment> {
    planned
        .plan
        .errors
        .iter()
        .map(|plan_error| {
            let retry_header = operation
                .errors
                .iter()
                .find(|error| error.code == plan_error.code)
                .and_then(|error| error.retry_header.as_ref());
            let attachment = ErrorAttachment {
                retry_header: retry_header.map(|header| RetryHeaderAttachment {
                    name: header.name.clone(),
                    param: header.param.clone(),
                    unit: header.unit.as_str().to_owned(),
                }),
            };

            (plan_error.code.as_str().to_owned(), attachment)
        })
        .collect()
}

/// The writing of each declared error the plans recognise, once per format and code, both sorted.
pub fn error_writings_of(
    ir: &ContractIr,
    plans: &[&MockPlan],
    refusals: &mut Vec<Refusal>,
) -> ErrorWritings {
    let mut writings: ErrorWritings = IndexMap::new();

    for plan in plans {
        let Some(format) = ir.formats.get(plan.format.as_str()) else {
            continue;
        };

        let codes = writings.entry(format.id.as_str().to_owned()).or_default();
        let mut plan_codes: Vec<&String> = plan.errors.keys().collect();

        plan_codes.sort_by(|left, right| cmp_utf16(left, right));

        for code in plan_codes {
            let Some(declaration) = ir.errors.get(code.as_str()) else {
                continue;
            };

            if codes.contains_key(code) {
                continue;
            }

            let mut code_slots = JsonObject::new();

            code_slots.insert("code".to_owned(), JsonValue::text(code));

            if let Some(title) = &declaration.title {
                code_slots.insert("title".to_owned(), JsonValue::text(title));
            }

            code_slots.insert(
                "status".to_owned(),
                JsonValue::Number(JsonNumber::from_i64(declaration.http.status)),
            );
            code_slots.insert(
                "nature".to_owned(),
                JsonValue::text(declaration.nature.as_str()),
            );

            codes.insert(
                code.clone(),
                ErrorWriting {
                    status: declaration.http.status,
                    media: format.error.media.clone(),
                    body: error_body_of(
                        format,
                        &code_slots,
                        &IrLocation::root().below(&[
                            "formats",
                            format.id.as_str(),
                            "error",
                            "body",
                        ]),
                        refusals,
                    ),
                    merge_params: is_params_merge(&format.error.body),
                    no_store: declaration.no_store == Some(true),
                },
            );
        }
    }

    sorted_by_key(&writings, |codes| sorted_by_key(codes, Clone::clone))
}

/// The record with its keys in UTF-16 order and each value sorted by `sort_value`.
fn sorted_by_key<Value, Sorted>(
    record: &IndexMap<String, Value>,
    sort_value: impl Fn(&Value) -> Sorted,
) -> IndexMap<String, Sorted> {
    let mut keys: Vec<&String> = record.keys().collect();

    keys.sort_by(|left, right| cmp_utf16(left, right));

    keys.into_iter()
        .filter_map(|key| {
            record
                .get(key)
                .map(|value| (key.clone(), sort_value(value)))
        })
        .collect()
}

fn is_params_merge(body: &Template) -> bool {
    matches!(body, Template::Object(object)
        if object.merge.as_ref().is_some_and(|merge| merge.as_str() == PARAMS_MERGE))
}

/// The error body of `format` with each member's value: the object's own members, a literal as
/// written and a code slot as `code_slots` gives it; a member the code gives no value is `null`
/// when the format writes absent members so, else left out.
fn error_body_of(
    format: &WireFormat,
    code_slots: &JsonObject,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> JsonObject {
    let mut rendered = JsonObject::new();

    let Template::Object(body) = &format.error.body else {
        return rendered;
    };

    for (index, member) in body.members.iter().enumerate() {
        let member_location = location.below(&["members", &index.to_string()]);

        let MemberName::Text(name) = &member.name else {
            refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::MockErrorMember,
                "An error body member named by a slot",
                &member_location,
            ));

            continue;
        };

        let value = error_member_value(
            &member.value,
            code_slots,
            &member_location.below(&["value"]),
            refusals,
        );

        if let Some(value) = value {
            rendered.insert(name.text.clone(), value);
        } else if matches!(format.absent, Absent::Null) {
            rendered.insert(name.text.clone(), JsonValue::Null);
        }
    }

    rendered
}

/// The value of one error body member: a literal as written, a code slot as `code_slots` gives
/// it, and a refusal for any other template.
fn error_member_value(
    template: &Template,
    code_slots: &JsonObject,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> Option<JsonValue> {
    match template {
        Template::Literal(literal) => return Some(literal.value.clone()),
        Template::Slot(slot) if slot.path.is_empty() => {
            return ERROR_CODE_SLOTS
                .contains(&slot.slot.as_str())
                .then(|| code_slots.get(slot.slot.as_str()).cloned())
                .flatten();
        }
        _ => {}
    }

    refusals.push(refuse_not_generated_yet(
        NotGeneratedForm::MockErrorMember,
        &format!("An error body member of kind '{}'", template.tag()),
        location,
    ));

    None
}

#[cfg(test)]
mod tests {
    use seampact_ir::{
        LiteralTemplate, ObjectTemplate, ObjectTemplateMember, PlainMemberName, Slot,
        SlotMemberName, SlotTemplate,
    };
    use seampact_target_testing::{TestResult, reference_ir};

    use super::*;

    fn text_member(name: &str, value: Template) -> ObjectTemplateMember {
        ObjectTemplateMember {
            name: MemberName::Text(PlainMemberName {
                text: name.to_owned(),
            }),
            value,
        }
    }

    fn slot(name: &str) -> Template {
        Template::Slot(SlotTemplate {
            slot: Slot::new(name.to_owned()),
            path: Vec::new(),
        })
    }

    fn code_slots() -> JsonObject {
        JsonObject::from_members([
            ("code", JsonValue::text("api.not_found")),
            ("status", JsonValue::Number(JsonNumber::from_i64(404))),
        ])
    }

    #[test]
    fn an_error_body_holds_its_literals_and_code_slots_and_the_formats_absent_for_a_server_slot()
    -> TestResult {
        let ir = reference_ir("tasks")?;
        let mut format = ir.formats.get("bare").ok_or("no bare format")?.clone();

        format.absent = Absent::Null;
        format.error.body = Template::Object(ObjectTemplate {
            members: vec![
                text_member(
                    "type",
                    Template::Literal(LiteralTemplate {
                        value: JsonValue::text("about:blank"),
                    }),
                ),
                text_member("code", slot("code")),
                text_member("instance", slot("instance")),
                ObjectTemplateMember {
                    name: MemberName::Slot(SlotMemberName {
                        slot: Slot::new("code".to_owned()),
                    }),
                    value: slot("code"),
                },
            ],
            merge: None,
        });

        let mut refusals = Vec::new();
        let body = error_body_of(
            &format,
            &code_slots(),
            &IrLocation::root().below(&["formats", "bare", "error", "body"]),
            &mut refusals,
        );

        assert_eq!(
            seampact_json::stringify_json(&JsonValue::Object(body)),
            r#"{"type":"about:blank","code":"api.not_found","instance":null}"#
        );
        assert_eq!(
            refusals
                .iter()
                .map(|refusal| format!("{} {:?}", refusal.code, refusal.member))
                .collect::<Vec<_>>(),
            [r#"mock.error.member.unsupported Some("/formats/bare/error/body/members/3")"#]
        );

        Ok(())
    }

    #[test]
    fn a_member_the_code_gives_no_value_is_left_out_when_the_format_omits_absent_members()
    -> TestResult {
        let ir = reference_ir("tasks")?;
        let mut format = ir.formats.get("bare").ok_or("no bare format")?.clone();

        format.absent = Absent::Omit;
        format.error.body = Template::Object(ObjectTemplate {
            members: vec![
                text_member("title", slot("title")),
                text_member("status", slot("status")),
            ],
            merge: None,
        });

        let body = error_body_of(&format, &code_slots(), &IrLocation::root(), &mut Vec::new());

        assert_eq!(
            seampact_json::stringify_json(&JsonValue::Object(body)),
            r#"{"status":404}"#
        );

        Ok(())
    }

    #[test]
    fn a_slot_with_a_path_is_refused_by_kind() {
        let mut refusals = Vec::new();
        let template = Template::Slot(SlotTemplate {
            slot: Slot::new("code".to_owned()),
            path: vec!["inner".to_owned()],
        });

        let value =
            error_member_value(&template, &code_slots(), &IrLocation::root(), &mut refusals);

        assert_eq!(value, None);
        assert_eq!(
            refusals
                .iter()
                .map(|refusal| refusal.message.as_str())
                .collect::<Vec<_>>(),
            ["An error body member of kind 'slot' is not generated yet."]
        );
    }

    #[test]
    fn the_keys_of_a_record_sort_in_utf16_order_not_in_byte_order() {
        let record: IndexMap<String, i64> = [
            ("\u{ffff}".to_owned(), 1),
            ("\u{1f600}".to_owned(), 2),
            ("b".to_owned(), 3),
        ]
        .into_iter()
        .collect();

        let sorted = sorted_by_key(&record, |value| *value);

        // U+1F600 is the surrogate pair D83D DE00 in JavaScript, which sorts before U+FFFF.
        assert_eq!(
            sorted.keys().map(String::as_str).collect::<Vec<_>>(),
            ["b", "\u{1f600}", "\u{ffff}"]
        );
    }

    #[test]
    fn a_params_merge_body_is_an_object_that_merges_the_params_slot() {
        let merging = Template::Object(ObjectTemplate {
            members: Vec::new(),
            merge: Some(Slot::new("params".to_owned())),
        });
        let plain = Template::Object(ObjectTemplate {
            members: Vec::new(),
            merge: None,
        });

        assert!(is_params_merge(&merging));
        assert!(!is_params_merge(&plain));
        assert!(!is_params_merge(&slot("params")));
    }
}
