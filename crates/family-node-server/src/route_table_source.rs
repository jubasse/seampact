//! The source values the route table module writes: plain data, source expressions such as an
//! imported validator, and their printing.

use indexmap::IndexMap;
use seampact_ir::Template;
use seampact_js::{FiniteNumber, js_key_order};
use seampact_json::{JsonValue, stringify_json, write_json_string};

/// A piece of TypeScript written as is, such as an imported validator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceExpression {
    /// The TypeScript text.
    pub text: String,
}

impl SourceExpression {
    /// The expression written `text`.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }
}

/// A value of the route table module: what [`source_of`] prints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceValue {
    /// A piece of TypeScript written as is.
    Expression(SourceExpression),
    /// A string, written as a JSON string.
    Text(String),
    /// A number, written as JavaScript writes it.
    Number(FiniteNumber),
    /// `true` or `false`.
    Boolean(bool),
    /// An absent value: left out of an object, `undefined` anywhere else.
    Undefined,
    /// `null`.
    Null,
    /// A list.
    List(Vec<SourceValue>),
    /// An object, its members written in JavaScript key order.
    Object(IndexMap<String, SourceValue>),
}

impl SourceValue {
    /// A string value.
    #[must_use]
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text(text.into())
    }

    /// A whole number value.
    #[must_use]
    pub fn integer(value: i64) -> Self {
        Self::Number(FiniteNumber::from_i64(value))
    }

    /// An object of `members`, in the order given; a name given twice keeps its first place and
    /// its last value, as an object literal does.
    #[must_use]
    pub fn object<'name>(members: impl IntoIterator<Item = (&'name str, SourceValue)>) -> Self {
        let mut object = IndexMap::new();

        for (name, member) in members {
            object.insert(name.to_owned(), member);
        }

        Self::Object(object)
    }

    /// The value of an optional text: absent when `None`.
    #[must_use]
    pub fn optional_text(text: Option<&str>) -> Self {
        text.map_or(Self::Undefined, Self::text)
    }
}

/// Whether the template `value` is the slot `slot`.
#[must_use]
pub fn is_slot(value: &Template, slot: &str) -> bool {
    matches!(value, Template::Slot(written) if written.slot.as_str() == slot)
}

/// An IR value such as a requirement's params, which is JSON, written as is; absent stays absent.
#[must_use]
pub fn json_value(value: Option<&JsonValue>) -> SourceValue {
    let Some(value) = value else {
        return SourceValue::Undefined;
    };

    SourceValue::Expression(SourceExpression::new(stringify_json(value)))
}

/// The TypeScript text of `value`.
#[must_use]
pub fn source_of(value: &SourceValue) -> String {
    match value {
        SourceValue::Expression(expression) => expression.text.clone(),
        SourceValue::Text(text) => {
            let mut written = String::new();

            write_json_string(&mut written, text);

            written
        }
        SourceValue::Number(number) => number.to_string(),
        SourceValue::Boolean(flag) => flag.to_string(),
        SourceValue::Undefined => "undefined".to_owned(),
        SourceValue::Null => "null".to_owned(),
        SourceValue::List(items) => {
            let written: Vec<String> = items.iter().map(source_of).collect();

            format!("[{}]", written.join(", "))
        }
        SourceValue::Object(members) => {
            let written: Vec<String> = js_key_order(members)
                .filter(|(_, member)| **member != SourceValue::Undefined)
                .map(|(name, member)| {
                    let mut quoted = String::new();

                    write_json_string(&mut quoted, name);

                    format!("{quoted}: {}", source_of(member))
                })
                .collect();

            format!("{{ {} }}", written.join(", "))
        }
    }
}

#[cfg(test)]
mod tests;
