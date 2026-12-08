//! PHP arrays as Nette's dumper writes them, or one entry per line.

use std::fmt::Write as _;

use crate::language_rules::LanguageRules;
use crate::printer::code::print_expression_at;
use crate::string_literal::string_literal;
use crate::tree::{ArrayEntry, ArrayLayout, Expression};

const EMPTY_ARRAY: &str = "[]";
const ENTRY_SEPARATOR: &str = ", ";
const KEY_ARROW: &str = " => ";

/// The indentation `var_export` gives each entry, whatever the file's.
const EXPORTED_INDENT: &str = "  ";

/// The nesting depth Nette's dumper multiplies by [`DUMPER_INDENT_LENGTH`] when it tests a line
/// against the wrap length.
type Level = usize;

/// Characters of indentation Nette's dumper counts for each nesting level, whatever indentation
/// it writes.
const DUMPER_INDENT_LENGTH: usize = 4;

/// The key of an array entry, resolved the way PHP numbers them.
enum ResolvedKey<'entry> {
    Integer(i64),
    Written(&'entry Expression),
}

/// The text of the array `entries` laid out as `layout`, its first line starting at `column`
/// characters from the line's start.
pub(super) fn print_array(
    layout: ArrayLayout,
    entries: &[ArrayEntry],
    rules: &LanguageRules,
    column: usize,
) -> String {
    match layout {
        ArrayLayout::Wrapped => dump_array(entries, rules, 0, column),
        ArrayLayout::OnePerLine => one_per_line(entries, rules, 0),
        ArrayLayout::Inline => inline_array(entries, rules),
        ArrayLayout::Exported => exported_array(entries, rules),
    }
}

/// The array as `var_export` writes it: the keys always written, the indentation fixed.
fn exported_array(entries: &[ArrayEntry], rules: &LanguageRules) -> String {
    let mut text = String::from("array (\n");

    for (entry, key) in entries.iter().zip(&resolved_keys(entries)) {
        let value = print_expression_at(&entry.value, rules, 0);

        let _ = writeln!(
            text,
            "{EXPORTED_INDENT}{}{KEY_ARROW}{value},",
            key_text(key, rules)
        );
    }

    text.push(')');

    text
}

/// The array on one line, its keys as written.
fn inline_array(entries: &[ArrayEntry], rules: &LanguageRules) -> String {
    let parts: Vec<String> = entries
        .iter()
        .map(|entry| {
            let value = print_expression_at(&entry.value, rules, 0);

            match &entry.key {
                Some(key) => format!("{}{KEY_ARROW}{value}", print_expression_at(key, rules, 0)),
                None => value,
            }
        })
        .collect();

    format!("[{}]", parts.join(ENTRY_SEPARATOR))
}

/// The array as Nette's dumper writes it at nesting `level`, starting `column` characters into
/// its line: one line when it holds no newline and fits the line width, else one entry per
/// line. Lengths are in bytes, as the dumper counts them.
fn dump_array(
    entries: &[ArrayEntry],
    rules: &LanguageRules,
    level: Level,
    column: usize,
) -> String {
    if entries.is_empty() {
        return EMPTY_ARRAY.to_owned();
    }

    let keys = resolved_keys(entries);
    let hide_keys = keys_are_consecutive_integers(&keys);
    let mut pairs = Vec::with_capacity(entries.len());

    for (position, (entry, key)) in entries.iter().zip(&keys).enumerate() {
        let key_part = if hide_keys && (position > 0 || first_key_is_zero(&keys)) {
            String::new()
        } else {
            format!("{}{KEY_ARROW}", key_text(key, rules))
        };
        let value = dumped_value(&entry.value, rules, level + 1, key_part.len() + 1);

        pairs.push(format!("{key_part}{value}"));
    }

    let line = format!("[{}]", pairs.join(ENTRY_SEPARATOR));
    let fits = !line.contains('\n')
        && level * DUMPER_INDENT_LENGTH + column + line.len() <= rules.line_width;

    if fits {
        return line;
    }

    let indentation = " ".repeat(rules.indent_width);
    let space = indentation.repeat(level);
    let separator = format!(",\n{space}{indentation}");

    let closing = format!(",\n{space}]");

    format!("[\n{space}{indentation}{}{closing}", pairs.join(&separator))
}

fn dumped_value(value: &Expression, rules: &LanguageRules, level: Level, column: usize) -> String {
    match value {
        Expression::Array {
            layout: ArrayLayout::Wrapped,
            entries,
        } => dump_array(entries, rules, level, column),
        other => print_expression_at(other, rules, column),
    }
}

/// The array, one entry per line, each level `rules.indent_width` further in than its parent.
fn one_per_line(entries: &[ArrayEntry], rules: &LanguageRules, depth: usize) -> String {
    if entries.is_empty() {
        return EMPTY_ARRAY.to_owned();
    }

    let keys = resolved_keys(entries);
    let indentation = " ".repeat(rules.indent_width);
    let outer = indentation.repeat(depth);
    let inner = indentation.repeat(depth + 1);
    let mut text = String::from("[\n");

    for (entry, key) in entries.iter().zip(&keys) {
        let key_part = if entry.key.is_some() {
            format!("{}{KEY_ARROW}", key_text(key, rules))
        } else {
            String::new()
        };
        let value = match &entry.value {
            Expression::Array {
                layout: ArrayLayout::OnePerLine,
                entries,
            } => one_per_line(entries, rules, depth + 1),
            Expression::Array {
                layout: ArrayLayout::Wrapped,
                entries,
            } => dump_array(entries, rules, 0, 0),
            other => print_expression_at(other, rules, 0).replace('\n', &format!("\n{inner}")),
        };

        let _ = writeln!(text, "{inner}{key_part}{value},");
    }

    let _ = write!(text, "{outer}]");

    text
}

/// Each entry's key: an integer written or implied (the one after the last), else the
/// expression written.
fn resolved_keys(entries: &[ArrayEntry]) -> Vec<ResolvedKey<'_>> {
    let mut next_integer = 0_i64;

    entries
        .iter()
        .map(|entry| match &entry.key {
            None => {
                let key = next_integer;

                next_integer = key.saturating_add(1);

                ResolvedKey::Integer(key)
            }
            Some(Expression::Integer(number)) => {
                next_integer = number.saturating_add(1);

                ResolvedKey::Integer(*number)
            }
            Some(other) => ResolvedKey::Written(other),
        })
        .collect()
}

/// Whether the keys are integers each one above the last, which the dumper leaves out.
fn keys_are_consecutive_integers(keys: &[ResolvedKey<'_>]) -> bool {
    let mut previous: Option<i64> = None;

    for key in keys {
        let ResolvedKey::Integer(number) = key else {
            return false;
        };

        if previous.is_some_and(|before| before.checked_add(1) != Some(*number)) {
            return false;
        }

        previous = Some(*number);
    }

    true
}

fn first_key_is_zero(keys: &[ResolvedKey<'_>]) -> bool {
    matches!(keys.first(), Some(ResolvedKey::Integer(0)))
}

fn key_text(key: &ResolvedKey<'_>, rules: &LanguageRules) -> String {
    match key {
        ResolvedKey::Integer(number) => number.to_string(),
        ResolvedKey::Written(Expression::StringLiteral(text)) => {
            string_literal(text, rules.string_escapes)
        }
        ResolvedKey::Written(other) => print_expression_at(other, rules, 0),
    }
}
