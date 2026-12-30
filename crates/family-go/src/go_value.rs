//! The composite values and calls of a Go file, laid out as `gofmt` leaves them.
//!
//! A text of several lines is indented from its own first line, so it can stand inside another one.

use crate::aligned_rows::{Row, aligned_rows};

/// The longest key `gofmt` aligns whatever the keys above it (`smallSize` of `go/printer`).
const SHORT_KEY: usize = 40;
/// How many times longer or shorter than the keys above it a key may be, before `gofmt` starts new columns.
const KEY_LENGTH_RATIO: f64 = 2.5;

/// `type_text{key: value, ...}` with one entry per line; `type_text{}` without any. A key is written as it stands: the
/// name of a field, or the literal of a map's key.
#[must_use]
pub fn keyed_value(type_text: &str, entries: &[(String, String)]) -> String {
    let lines: Vec<String> = aligned_runs(entries)
        .into_iter()
        .flat_map(aligned_rows)
        .collect();

    one_per_line(&format!("{type_text}{{"), &lines, "}")
}

/// `type_text{key: value, ...}` on one line.
#[must_use]
pub fn one_line_value(type_text: &str, entries: &[(String, String)]) -> String {
    let written: Vec<String> = entries
        .iter()
        .map(|(key, value)| format!("{key}: {value}"))
        .collect();

    format!("{type_text}{{{}}}", written.join(", "))
}

/// The items of a list (`[]string{` to `}`) or the arguments of a call (`f(` to `)`), one per line; nothing between
/// `opening` and `closing` without any.
#[must_use]
pub fn one_per_line(opening: &str, items: &[String], closing: &str) -> String {
    if items.is_empty() {
        return format!("{opening}{closing}");
    }

    let mut text = format!("{opening}\n");

    for item in items {
        text.push_str(&indented_text(item, 1));
        text.push_str(",\n");
    }

    text.push_str(closing);

    text
}

/// `text` with each of its lines `depth` levels deeper; an empty line stays empty.
pub(crate) fn indented_text(text: &str, depth: usize) -> String {
    let indentation = "\t".repeat(depth);
    let lines: Vec<String> = text
        .split('\n')
        .map(|line| {
            if line.is_empty() {
                String::new()
            } else {
                format!("{indentation}{line}")
            }
        })
        .collect();

    lines.join("\n")
}

/// The rows of `entries`, cut where `gofmt` starts new columns.
fn aligned_runs(entries: &[(String, String)]) -> Vec<Vec<Row>> {
    let mut runs: Vec<Vec<Row>> = Vec::new();
    // The lengths of the keys of the last run; empty after a value of several lines, which is never aligned.
    let mut key_lengths: Vec<usize> = Vec::new();

    for (key, value) in entries {
        if value.contains('\n') {
            runs.push(vec![vec![format!("{key}: {value}")]]);
            key_lengths.clear();

            continue;
        }

        let row = vec![format!("{key}:"), value.clone()];
        let last_run = runs
            .last_mut()
            .filter(|_| continues_columns(&key_lengths, key.len()));

        if let Some(run) = last_run {
            run.push(row);
        } else {
            runs.push(vec![row]);
            key_lengths.clear();
        }

        key_lengths.push(key.len());
    }

    runs
}

/// Whether `gofmt` aligns a key of `length` bytes with those above it: both short, or of similar lengths.
fn continues_columns(lengths_above: &[usize], length: usize) -> bool {
    let Some(previous) = lengths_above.last() else {
        return false;
    };

    if *previous <= SHORT_KEY && length <= SHORT_KEY {
        return true;
    }

    let logarithms: Vec<f64> = lengths_above
        .iter()
        .map(|above| logarithm(*above))
        .collect();
    let usual_length = power_of_two(logarithms.iter().sum::<f64>() / float(lengths_above.len()));
    let ratio = float(length) / usual_length;

    ratio * KEY_LENGTH_RATIO > 1.0 && ratio < KEY_LENGTH_RATIO
}

/// The logarithm of `length` in base two, as roughly as `go/printer` takes it (`log2ish`).
fn logarithm(length: usize) -> f64 {
    let mut whole = 0.0;
    let mut rest = float(length);

    while rest >= 2.0 {
        rest /= 2.0;
        whole += 1.0;
    }

    whole + rest - 1.0
}

/// Two to the power of `exponent`, as roughly as `go/printer` takes it (`exp2ish`).
fn power_of_two(exponent: f64) -> f64 {
    let mut power = 1.0;
    let mut rest = exponent;

    while rest >= 1.0 {
        rest -= 1.0;
        power *= 2.0;
    }

    power * (1.0 + rest)
}

/// `length` as a float; the largest 32-bit one for a key no file holds.
fn float(length: usize) -> f64 {
    f64::from(u32::try_from(length).unwrap_or(u32::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: &str, value: &str) -> (String, String) {
        (key.to_owned(), value.to_owned())
    }

    #[test]
    fn a_value_of_several_lines_ends_the_columns() {
        let codes = one_per_line("[]string{", &["\"a\"".to_owned()], "}");
        let value = keyed_value(
            "Operation",
            &[
                entry("ID", "1"),
                entry("Method", "2"),
                entry("Codes", &codes),
                entry("X", "3"),
            ],
        );

        assert_eq!(
            value,
            "Operation{\n\tID:     1,\n\tMethod: 2,\n\tCodes: []string{\n\t\t\"a\",\n\t},\n\tX: 3,\n}"
        );
    }

    #[test]
    fn a_key_much_longer_than_those_above_starts_new_columns() {
        let long = "k".repeat(41);

        assert_eq!(
            keyed_value("", &[entry("ab", "1"), entry(&long, "2")]),
            format!("{{\n\tab: 1,\n\t{long}: 2,\n}}")
        );
        assert_eq!(
            keyed_value("", &[entry(&"a".repeat(39), "1"), entry(&long, "2")]),
            format!("{{\n\t{}:   1,\n\t{long}: 2,\n}}", "a".repeat(39))
        );
    }
}
