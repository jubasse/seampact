//! A JSON value as the Python literal the 1.x `printer.py` writes for ruff.

use seampact_json::{JsonNumber, JsonValue};

use crate::language_rules::{LanguageRules, fits};
use crate::string_literal::string_literal;

/// Placeholder for the text a caller writes before the literal, so its width counts.
const HEAD_FILLER: char = 'x';

/// Integers whose magnitude stays below this are written as integers, as `int` reads them.
const SAFE_INTEGER_LIMIT: f64 = 9_007_199_254_740_992.0;

/// Python's `repr` writes a float without an exponent from `1e-4` up to below `1e16`.
const FIXED_EXPONENT_RANGE: std::ops::Range<i32> = -4..16;

/// The literal of `value` for a line that starts `line_indent` columns in and holds
/// `head_width` characters of the caller's text before it and `tail_width` after it.
///
/// The first line carries no head; each later line is indented relative to `line_indent`.
#[must_use]
pub(crate) fn python_data_text(
    value: &JsonValue,
    rules: &LanguageRules,
    line_indent: usize,
    head_width: usize,
    tail_width: usize,
) -> String {
    let head = HEAD_FILLER.to_string().repeat(head_width);
    let tail = ",".repeat(usize::from(tail_width > 0));
    let lines = data_lines(value, rules, line_indent, &head, &tail);
    let mut relative: Vec<String> = Vec::with_capacity(lines.len());

    for (position, line) in lines.iter().enumerate() {
        let skipped = if position == 0 {
            line_indent + head_width
        } else {
            line_indent
        };

        relative.push(line.chars().skip(skipped).collect());
    }

    let mut text = relative.join("\n");

    if tail_width > 0 {
        text.truncate(text.len() - tail.len());
    }

    text
}

fn data_lines(
    value: &JsonValue,
    rules: &LanguageRules,
    indent: usize,
    head: &str,
    tail: &str,
) -> Vec<String> {
    let padding = " ".repeat(indent);
    let inner = indent + rules.indent_width;

    match value {
        JsonValue::Object(object) => {
            let items: Vec<String> = object
                .iter()
                .flat_map(|(key, item)| {
                    let key_head = format!("{}: ", string_literal(key, rules.string_escapes));

                    data_lines(item, rules, inner, &key_head, ",")
                })
                .collect();

            bracketed_items(&padding, head, ("{", "}"), items, tail)
        }
        JsonValue::Array(array) => {
            let items: Vec<String> = array
                .iter()
                .flat_map(|item| data_lines(item, rules, inner, "", ","))
                .collect();

            bracketed_items(&padding, head, ("[", "]"), items, tail)
        }
        JsonValue::String(text) => string_lines(text, rules, indent, head, tail),
        JsonValue::Null => vec![format!("{padding}{head}None{tail}")],
        JsonValue::Bool(flag) => {
            let word = if *flag { "True" } else { "False" };

            vec![format!("{padding}{head}{word}{tail}")]
        }
        JsonValue::Number(number) => {
            vec![format!(
                "{padding}{head}{}{tail}",
                python_number_text(number)
            )]
        }
    }
}

// Items already carry the indentation of the line they sit on.
fn bracketed_items(
    padding: &str,
    head: &str,
    brackets: (&str, &str),
    items: Vec<String>,
    tail: &str,
) -> Vec<String> {
    let (opening, closing) = brackets;

    if items.is_empty() {
        return vec![format!("{padding}{head}{opening}{closing}{tail}")];
    }

    let mut lines = vec![format!("{padding}{head}{opening}")];

    lines.extend(items);
    lines.push(format!("{padding}{closing}{tail}"));

    lines
}

fn string_lines(
    text: &str,
    rules: &LanguageRules,
    indent: usize,
    head: &str,
    tail: &str,
) -> Vec<String> {
    let padding = " ".repeat(indent);
    let single = format!(
        "{padding}{head}{}{tail}",
        string_literal(text, rules.string_escapes)
    );

    if fits(rules, &single) {
        return vec![single];
    }

    let inner = " ".repeat(indent + rules.indent_width);
    let mut lines = vec![format!("{padding}{head}(")];

    for part in string_parts(text, rules, indent + rules.indent_width) {
        lines.push(format!(
            "{inner}{}",
            string_literal(&part, rules.string_escapes)
        ));
    }

    lines.push(format!("{padding}){tail}"));

    lines
}

// Each part ends after a space or a slash, where a part may end, and fits a line at `indent`.
fn string_parts(text: &str, rules: &LanguageRules, indent: usize) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();

    for piece in text.split_inclusive([' ', '/']) {
        let extended = format!("{current}{piece}");
        let literal = string_literal(&extended, rules.string_escapes);

        if !current.is_empty() && indent + literal.chars().count() > rules.line_width {
            parts.push(std::mem::replace(&mut current, piece.to_owned()));
        } else {
            current = extended;
        }
    }

    parts.push(current);

    parts
}

/// The text Python's `repr` writes for the number, an integer without a point.
fn python_number_text(number: &JsonNumber) -> String {
    if let Some(digits) = number.exact_digits() {
        return digits.to_owned();
    }

    let value = number.to_f64();

    if number.is_integer() && value.abs() < SAFE_INTEGER_LIMIT {
        return format!("{value:.0}");
    }

    python_float_text(value)
}

/// The text Python's `repr` writes for `value`.
#[must_use]
pub fn python_float_text(value: f64) -> String {
    let scientific = format!("{value:e}");
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent: i32 = exponent.parse().unwrap_or_default();
    let sign = if mantissa.starts_with('-') { "-" } else { "" };
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();

    if !FIXED_EXPONENT_RANGE.contains(&exponent) {
        let (first, rest) = digits.split_at(1);
        let fraction = if rest.is_empty() {
            String::new()
        } else {
            format!(".{rest}")
        };
        let exponent_sign = if exponent < 0 { "-" } else { "+" };

        return format!(
            "{sign}{first}{fraction}e{exponent_sign}{:02}",
            exponent.abs()
        );
    }

    if exponent < 0 {
        let zeros = "0".repeat(usize::try_from(-exponent - 1).unwrap_or_default());

        return format!("{sign}0.{zeros}{digits}");
    }

    let whole_length = usize::try_from(exponent).unwrap_or_default() + 1;

    if digits.len() <= whole_length {
        let zeros = "0".repeat(whole_length - digits.len());

        return format!("{sign}{digits}{zeros}.0");
    }

    let (whole, fraction) = digits.split_at(whole_length);

    format!("{sign}{whole}.{fraction}")
}
