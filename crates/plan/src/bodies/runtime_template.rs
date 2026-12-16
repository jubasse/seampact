//! An IR template as the boundary runtime renders it (its `FormatTemplate`), and how a missing
//! member is rendered.

use seampact_ir::{Absent, MemberName, Slot, Template};
use seampact_json::JsonValue;
use seampact_target::{
    IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet, refuse_unknown_value_at,
};

/// An IR template as the boundary runtime renders it; a template the runtime cannot render is
/// refused by name while it is planned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeTemplate {
    /// The value of a slot, or of a member below it.
    Slot {
        /// The slot.
        slot: Slot,
        /// The members below the slot, outermost first; empty for the slot itself.
        path: Vec<String>,
    },
    /// A JSON value written as is.
    Literal {
        /// The value.
        value: JsonValue,
    },
    /// One rendering of `as` per element of a list slot.
    Each {
        /// The list slot.
        of: Slot,
        /// The template of one element.
        r#as: Box<RuntimeTemplate>,
    },
    /// An object of named members, in the template's order.
    Object {
        /// The members whose name is plain text; a computed name is refused.
        members: Vec<NamedRuntimeTemplate>,
    },
    /// A template of a kind the runtime does not render, refused where it was planned; a plan
    /// that holds one is never rendered.
    Refused,
}

/// A named template: an object member, or a paging style's meta member or header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedRuntimeTemplate {
    /// The name.
    pub name: String,
    /// The template of its value.
    pub value: RuntimeTemplate,
}

/// How the runtime renders a member whose value is absent, from a format's or a paging style's
/// `absent`; an unknown value is refused and planned as [`AbsentRendering::Omit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbsentRendering {
    /// The member is left out.
    Omit,
    /// The member is written as `null`.
    Null,
}

impl AbsentRendering {
    /// The rendering as the runtime reads it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Omit => "omit",
            Self::Null => "null",
        }
    }
}

/// The IR template `node` as the boundary runtime renders it.
///
/// A template the runtime cannot render, a `text` or `array` template or a variant this
/// compiler does not know, is pushed on `refusals` at `location` and planned as
/// [`RuntimeTemplate::Refused`]; an object member with a computed name is pushed at the member and
/// left out.
#[must_use]
pub fn runtime_template_of(
    node: &Template,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> RuntimeTemplate {
    match node {
        Template::Slot(slot) => RuntimeTemplate::Slot {
            slot: slot.slot.clone(),
            path: slot.path.clone(),
        },
        Template::Literal(literal) => RuntimeTemplate::Literal {
            value: literal.value.clone(),
        },
        Template::Each(each) => RuntimeTemplate::Each {
            of: each.of.clone(),
            r#as: Box::new(runtime_template_of(
                &each.r#as,
                &location.below(&["as"]),
                refusals,
            )),
        },
        Template::Object(object) => {
            let mut members: Vec<NamedRuntimeTemplate> = Vec::new();

            for (index, member) in object.members.iter().enumerate() {
                let member_location = location.below_index("members", index);
                let MemberName::Text(name) = &member.name else {
                    refusals.push(refuse_not_generated_yet(
                        NotGeneratedForm::FormatMemberName,
                        "A computed member name",
                        &member_location,
                    ));

                    continue;
                };

                members.push(NamedRuntimeTemplate {
                    name: name.text.clone(),
                    value: runtime_template_of(&member.value, &member_location, refusals),
                });
            }

            RuntimeTemplate::Object { members }
        }
        Template::Text(_) | Template::Array(_) | Template::Group(_) | Template::Unknown(_) => {
            refusals.push(refuse_not_generated_yet(
                NotGeneratedForm::FormatTemplate,
                &format!("A '{}' template", node.tag()),
                location,
            ));

            RuntimeTemplate::Refused
        }
    }
}

/// The rendering of a format's or a paging style's `absent`, which an unknown value is pushed on
/// `refusals` for, at `location`, and planned as [`AbsentRendering::Omit`].
#[must_use]
pub fn absent_rendering(
    absent: &Absent,
    location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> AbsentRendering {
    match absent {
        Absent::Omit => AbsentRendering::Omit,
        Absent::Null => AbsentRendering::Null,
        Absent::Unknown(unknown) => {
            refusals.push(refuse_unknown_value_at(location, unknown.as_str()));

            AbsentRendering::Omit
        }
    }
}

#[cfg(test)]
mod tests {
    use seampact_ir::Absent;
    use serde_json::json;

    use super::*;

    fn template(value: serde_json::Value) -> Template {
        serde_json::from_value(value).unwrap()
    }

    fn rendered(value: serde_json::Value) -> (RuntimeTemplate, Vec<Refusal>) {
        let mut refusals = Vec::new();

        let planned = runtime_template_of(&template(value), &IrLocation::root(), &mut refusals);

        (planned, refusals)
    }

    #[test]
    fn writes_each_absent_rendering_as_a_known_ir_absent() {
        for rendering in [AbsentRendering::Omit, AbsentRendering::Null] {
            assert!(Absent::known(rendering.as_str()).is_some(), "{rendering:?}");
        }
    }

    #[test]
    fn an_each_template_renders_its_element_template_below_as() {
        let (planned, refusals) = rendered(json!({
            "kind": "each",
            "of": "items",
            "as": { "kind": "text", "parts": [] },
        }));

        assert_eq!(
            planned,
            RuntimeTemplate::Each {
                of: Slot::new("items".to_owned()),
                r#as: Box::new(RuntimeTemplate::Refused),
            }
        );
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].code, "format.template.unsupported");
        assert_eq!(refusals[0].member.as_deref(), Some("/as"));
    }

    #[test]
    fn a_literal_keeps_its_json_value_as_written() {
        let (planned, refusals) =
            rendered(json!({ "kind": "literal", "value": { "n": 1.50, "t": [null, true] } }));

        let RuntimeTemplate::Literal { value } = planned else {
            panic!("expected a literal");
        };
        assert_eq!(refusals, []);
        assert_eq!(
            seampact_json::canonical_json(&value),
            r#"{"n":1.5,"t":[null,true]}"#
        );
    }

    #[test]
    fn a_template_of_a_kind_this_compiler_does_not_know_is_refused_by_its_tag() {
        let (planned, refusals) = rendered(json!({ "kind": "later" }));

        assert_eq!(planned, RuntimeTemplate::Refused);
        assert_eq!(refusals.len(), 1);
        assert!(
            refusals[0]
                .message
                .starts_with("A 'later' template is not generated yet")
        );
    }

    #[test]
    fn an_unknown_absent_is_refused_and_planned_as_omit() {
        let unknown: Absent = serde_json::from_value(json!("empty")).unwrap();
        let mut refusals = Vec::new();

        let rendering = absent_rendering(
            &unknown,
            &IrLocation::root().below(&["absent"]),
            &mut refusals,
        );

        assert_eq!(rendering, AbsentRendering::Omit);
        assert_eq!(refusals.len(), 1);
        assert_eq!(refusals[0].code, "ir.value.unknown");
        assert_eq!(refusals[0].member.as_deref(), Some("/absent"));
        assert_eq!(
            absent_rendering(&Absent::Null, &IrLocation::root(), &mut refusals),
            AbsentRendering::Null
        );
        assert_eq!(refusals.len(), 1);
    }
}
