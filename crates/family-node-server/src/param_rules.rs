//! The rule the runtime reads each path, query and header param by: its name, how its text
//! decodes and, for a path param, the longest encoded text it can have.

use seampact_ir::{Param, QueryWire, QueryWireKind, ScalarType, TypeUse};
use seampact_plan::{query_list_wire_of, refuse_brackets_query_list};
use seampact_target::{IrLocation, NotGeneratedForm, Refusal, refuse_not_generated_yet};

use crate::route_table_source::SourceValue;

const UUID_FORMAT: &str = "uuid";

// The longest encoded text of a code point, of a UUID, and of a character a pattern bounds to ASCII.
const ENCODED_CODE_POINT_LENGTH: i64 = 12;
const ENCODED_ASCII_LENGTH: i64 = 3;
const UUID_ENCODED_LENGTH: i64 = 36;

const DECODING_NUMBER: &str = "number";
const DECODING_BOOLEAN: &str = "boolean";
const DECODING_TEXT: &str = "text";

// A backslash followed by one of these can match a non-ASCII character.
const NON_ASCII_ESCAPES: [char; 7] = ['D', 'W', 'S', 'p', 'P', 'u', 'x'];

/// How the text of a param of `type_use` decodes: `number`, `boolean` or `text`.
#[must_use]
pub fn scalar_decoding(type_use: &TypeUse) -> &'static str {
    let TypeUse::Scalar(scalar) = type_use else {
        return DECODING_TEXT;
    };

    match scalar.r#type {
        ScalarType::Integer | ScalarType::Number => DECODING_NUMBER,
        ScalarType::Boolean => DECODING_BOOLEAN,
        _ => DECODING_TEXT,
    }
}

/// The rule of `param` read as `name`.
#[must_use]
pub fn param_rule(param: &Param, name: &str) -> SourceValue {
    SourceValue::object([
        ("name", SourceValue::text(name)),
        (
            "decoding",
            SourceValue::text(scalar_decoding(&param.r#type)),
        ),
    ])
}

// A JSON Schema pattern matches anywhere in the value (ADR 0003 section 9), so only a pattern
// anchored at both ends, without a top-level alternation, and made of ASCII parts bounds every
// character to ASCII.
fn encoded_character_length(pattern: Option<&str>) -> i64 {
    let Some(pattern) = pattern else {
        return ENCODED_CODE_POINT_LENGTH;
    };

    let is_anchored =
        pattern.starts_with('^') && pattern.ends_with('$') && !pattern.ends_with("\\$");

    if !is_anchored || has_top_level_alternation(pattern) || has_non_ascii_part(pattern) {
        return ENCODED_CODE_POINT_LENGTH;
    }

    ENCODED_ASCII_LENGTH
}

// `/[^\x20-\x7e]|\.|\[\^|\\[DWSpPux]/` tested on the pattern.
fn has_non_ascii_part(pattern: &str) -> bool {
    let mut characters = pattern.chars().peekable();

    while let Some(character) = characters.next() {
        let is_printable_ascii = (' '..='~').contains(&character);

        if !is_printable_ascii || character == '.' {
            return true;
        }

        let next = characters.peek().copied();

        if character == '[' && next == Some('^') {
            return true;
        }

        if character == '\\' && next.is_some_and(|escaped| NON_ASCII_ESCAPES.contains(&escaped)) {
            return true;
        }
    }

    false
}

fn has_top_level_alternation(pattern: &str) -> bool {
    let mut group_depth: i64 = 0;
    let mut in_class = false;
    let mut characters = pattern.chars();

    while let Some(character) = characters.next() {
        if character == '\\' {
            characters.next();
        } else if in_class {
            in_class = character != ']';
        } else if character == '[' {
            in_class = true;
        } else if character == '(' {
            group_depth += 1;
        } else if character == ')' {
            group_depth -= 1;
        } else if character == '|' && group_depth == 0 {
            return true;
        }
    }

    false
}

/// The rule of a path param: its name and decoding, and the longest encoded text its type allows.
#[must_use]
pub fn path_param_rule(param: &Param) -> SourceValue {
    let scalar = match &param.r#type {
        TypeUse::Scalar(scalar) => Some(scalar),
        _ => None,
    };
    let max_length = scalar.and_then(|scalar| scalar.refinements.max_length);
    let pattern = scalar
        .and_then(|scalar| scalar.refinements.pattern.as_ref())
        .map(|pattern| pattern.source.as_str());

    let encoded_max_length =
        if scalar.is_some_and(|scalar| scalar.format.as_deref() == Some(UUID_FORMAT)) {
            Some(UUID_ENCODED_LENGTH)
        } else {
            max_length.map(|length| length.saturating_mul(encoded_character_length(pattern)))
        };

    let Some(encoded_max_length) = encoded_max_length else {
        return param_rule(param, &param.name);
    };

    SourceValue::object([
        ("name", SourceValue::text(&param.name)),
        (
            "decoding",
            SourceValue::text(scalar_decoding(&param.r#type)),
        ),
        ("encodedMaxLength", SourceValue::integer(encoded_max_length)),
    ])
}

/// The rule of a query param written as a list.
#[must_use]
pub fn list_rule(param: &Param, wire: &QueryWire) -> SourceValue {
    let items = match &param.r#type {
        TypeUse::Array(array) => scalar_decoding(&array.items),
        _ => DECODING_TEXT,
    };
    let decoding = SourceValue::text(query_list_wire_of(wire).as_str());
    let name = SourceValue::text(&param.name);

    if items == DECODING_TEXT {
        return SourceValue::object([("name", name), ("decoding", decoding)]);
    }

    SourceValue::object([
        ("name", name),
        ("decoding", decoding),
        ("items", SourceValue::text(items)),
    ])
}

/// The rule of a query param; a wire form the runtime does not read is pushed on `refusals`.
pub fn query_rule(
    param: &Param,
    location: &IrLocation,
    wire_location: &IrLocation,
    refusals: &mut Vec<Refusal>,
) -> SourceValue {
    let Some(wire) = &param.wire else {
        return param_rule(param, &param.name);
    };

    if wire.kind == QueryWireKind::List && wire.brackets {
        refusals.push(refuse_brackets_query_list(wire_location));
    } else if wire.style.as_str() != "form" {
        refusals.push(refuse_not_generated_yet(
            NotGeneratedForm::QueryWire,
            &format!("The query wire form of '{}'", param.name),
            &location.below(&["params", "query"]),
        ));
    }

    if wire.kind == QueryWireKind::List {
        return list_rule(param, wire);
    }

    let decoding = match wire.kind {
        QueryWireKind::Number => DECODING_NUMBER,
        QueryWireKind::Boolean => DECODING_BOOLEAN,
        _ => DECODING_TEXT,
    };

    SourceValue::object([
        ("name", SourceValue::text(&param.name)),
        ("decoding", SourceValue::text(decoding)),
    ])
}

#[cfg(test)]
mod tests;
