//! The components of a generated Java record, and the `toString()` that redacts them.

use crate::languages::java::java_classes::{
    JACKSON_INJECT, JSON_FORMAT, JSON_IGNORE, JSON_PROPERTY, OPT_BOOLEAN, OVERRIDE, STRING,
};
use crate::tree::{
    Argument, Attribute, Expression, Field, Member, Method, Statement, TypeUse, Visibility,
};
use crate::type_mapping::TypeNames;

const REDACTED_CONSTANT: &str = "REDACTED";

/// One component of a generated record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordComponent {
    /// The Java name.
    pub name: String,
    /// The type, with its annotations.
    pub type_use: TypeUse,
    /// The wire name when it differs from the Java name.
    pub wire_name: Option<String>,
    /// Printed as the redaction constant in `toString()`.
    pub redacted: bool,
    /// Keeps a JSON string on the wire (a decimal).
    pub written_as_string: bool,
    /// The id of a value the boundary injects when it binds the record, never read from the
    /// request.
    pub injected_as: Option<String>,
    /// Left out of the record's Jackson serialization and of its `toString()`: not a wire value,
    /// may hold sensitive data.
    pub withheld: bool,
}

impl RecordComponent {
    /// A plain component `name` of `type_use`.
    #[must_use]
    pub fn new(name: &str, type_use: TypeUse) -> Self {
        Self {
            name: name.to_owned(),
            type_use,
            wire_name: None,
            redacted: false,
            written_as_string: false,
            injected_as: None,
            withheld: false,
        }
    }
}

/// The record's header components: each with `@JsonProperty` when its wire name differs from the
/// Java name, `@JacksonInject` when the boundary injects it, `@JsonIgnore` when withheld and
/// `@JsonFormat(shape = STRING)` when written as a string.
pub fn record_members(components: &[RecordComponent], names: &mut dyn TypeNames) -> Vec<Member> {
    components
        .iter()
        .map(|component| {
            Member::Field(Field {
                name: component.name.clone(),
                doc: Vec::new(),
                attributes: component_annotations(component, names),
                visibility: None,
                modifiers: Vec::new(),
                type_use: Some(component.type_use.clone()),
                default: None,
            })
        })
        .collect()
}

fn component_annotations(component: &RecordComponent, names: &mut dyn TypeNames) -> Vec<Attribute> {
    let mut annotations = Vec::new();

    if let Some(wire_name) = component
        .wire_name
        .as_ref()
        .filter(|wire_name| **wire_name != component.name)
    {
        annotations.push(Attribute {
            name: names.mapped_type(JSON_PROPERTY),
            arguments: vec![Argument::positional(Expression::StringLiteral(
                wire_name.clone(),
            ))],
        });
    }

    if let Some(injected_as) = &component.injected_as {
        let opt_boolean = names.mapped_type(OPT_BOOLEAN);

        annotations.push(Attribute {
            name: names.mapped_type(JACKSON_INJECT),
            arguments: vec![
                named("value", Expression::StringLiteral(injected_as.clone())),
                named(
                    "useInput",
                    Expression::StaticMember {
                        class: opt_boolean,
                        name: "FALSE".to_owned(),
                    },
                ),
            ],
        });
    }

    if component.withheld {
        annotations.push(Attribute {
            name: names.mapped_type(JSON_IGNORE),
            arguments: Vec::new(),
        });
    }

    if component.written_as_string {
        let json_format = names.mapped_type(JSON_FORMAT);

        annotations.push(Attribute {
            name: json_format.clone(),
            arguments: vec![named(
                "shape",
                Expression::StaticMember {
                    class: format!("{json_format}.Shape"),
                    name: "STRING".to_owned(),
                },
            )],
        });
    }

    annotations
}

fn named(name: &str, value: Expression) -> Argument {
    Argument {
        name: Some(name.to_owned()),
        value,
    }
}

/// The generated `toString()` of a record or exception: the record's own form, `Name[a=1, b=2]`,
/// read through the accessors (qualified by `this`, so a contextual keyword such as `yield` stays
/// a call), with every redacted value printed as the api's redaction constant `redaction`.
#[must_use]
pub fn redacted_to_string(
    type_name: &str,
    components: &[RecordComponent],
    redaction: &str,
) -> Method {
    let mut parts = Vec::new();
    let mut pending_text = format!("{type_name}[");

    for (index, component) in components
        .iter()
        .filter(|component| !component.withheld)
        .enumerate()
    {
        if index > 0 {
            pending_text.push_str(", ");
        }

        pending_text.push_str(&component.name);
        pending_text.push('=');
        parts.push(Expression::StringLiteral(std::mem::take(&mut pending_text)));
        parts.push(if component.redacted {
            Expression::StaticMember {
                class: redaction.to_owned(),
                name: REDACTED_CONSTANT.to_owned(),
            }
        } else {
            accessor_call(&component.name)
        });
    }

    pending_text.push(']');
    parts.push(Expression::StringLiteral(pending_text));

    Method {
        name: "toString".to_owned(),
        doc: Vec::new(),
        attributes: vec![Attribute {
            name: OVERRIDE.to_owned(),
            arguments: Vec::new(),
        }],
        visibility: Some(Visibility::Public),
        modifiers: Vec::new(),
        parameters: Vec::new(),
        returns: Some(TypeUse::named(STRING)),
        throws: Vec::new(),
        default_value: None,
        body: Some(vec![Statement::Return(Some(Expression::Concat(parts)))]),
    }
}

fn accessor_call(name: &str) -> Expression {
    Expression::Call {
        callee: Box::new(Expression::Member {
            target: Box::new(Expression::This),
            name: name.to_owned(),
        }),
        arguments: Vec::new(),
    }
}
