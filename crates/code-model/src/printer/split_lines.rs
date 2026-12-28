//! The multi-line layouts of Python as the 1.x printer writes them for ruff: a call or a
//! dictionary that does not fit one line, and a field whose annotation does not.

use crate::language_rules::{LanguageRules, fits};
use crate::printer::code::{print_expression, print_type_use};
use crate::printer::lines::Lines;
use crate::tree::{CallSplit, Expression, Field, TypeUse};

const OR_NONE: &str = " | None";

/// Whether `value` is written over several lines by [`split_lines`]: a split call, a
/// one-per-line dictionary or a one-per-line tuple.
pub(crate) fn is_split_form(value: &Expression) -> bool {
    match value {
        Expression::SplitCall { .. } | Expression::DictionaryOnePerLine(_) => true,
        Expression::TupleOnePerLine(items) | Expression::ListOnePerLine(items) => !items.is_empty(),
        _ => false,
    }
}

/// Pushes `head`, `value` and `tail` at `depth`, split over lines when `value` is a split call.
pub(crate) fn push_split(
    lines: &mut Lines<'_>,
    depth: usize,
    head: &str,
    value: &Expression,
    tail: &str,
) {
    let rules = lines.rules();
    let indent = depth * rules.indent_width;
    let absolute = split_lines(value, rules, indent, head, tail);
    let relative: Vec<String> = absolute
        .iter()
        .map(|line| line.chars().skip(indent).collect())
        .collect();

    lines.push(depth, &relative.join("\n"));
}

/// The lines of `head`, `expression` and `tail` at `indent` columns: a split call on one line
/// when it fits, else laid out by its split; a dictionary one entry per line; anything else on
/// one line.
pub(crate) fn split_lines(
    expression: &Expression,
    rules: &LanguageRules,
    indent: usize,
    head: &str,
    tail: &str,
) -> Vec<String> {
    match expression {
        Expression::SplitCall {
            callee,
            arguments,
            split,
        } => call_lines(callee, arguments, *split, rules, indent, head, tail),
        Expression::DictionaryOnePerLine(entries) => {
            dictionary_lines(entries, rules, indent, head, tail)
        }
        Expression::TupleOnePerLine(items) if !items.is_empty() => {
            joined_single_item_tuple(items, rules, indent, head, tail).map_or_else(
                || items_lines(items, ('(', ')'), rules, indent, head, tail),
                |line| vec![line],
            )
        }
        Expression::ListOnePerLine(items) if !items.is_empty() => {
            items_lines(items, ('[', ']'), rules, indent, head, tail)
        }
        other => vec![format!(
            "{}{head}{}{tail}",
            " ".repeat(indent),
            print_expression(other, rules)
        )],
    }
}

fn call_lines(
    callee: &Expression,
    arguments: &[crate::tree::Argument],
    split: CallSplit,
    rules: &LanguageRules,
    indent: usize,
    head: &str,
    tail: &str,
) -> Vec<String> {
    let padding = " ".repeat(indent);
    let inner = " ".repeat(indent + rules.indent_width);
    let callee = print_expression(callee, rules);
    let texts: Vec<String> = arguments
        .iter()
        .map(|argument| {
            let value = print_expression(&argument.value, rules);

            match &argument.name {
                Some(name) => format!("{name}{}{value}", rules.named_argument),
                None => value,
            }
        })
        .collect();
    let opening = format!("{padding}{head}{callee}(");
    let closing = format!("{padding}){tail}");

    if !texts.iter().any(|text| text.contains('\n')) {
        let single = format!("{padding}{head}{callee}({}){tail}", texts.join(", "));

        if fits(rules, &single) {
            return vec![single];
        }

        let hugged = format!("{inner}{}", texts.join(", "));

        if split == CallSplit::HugOrExplode && fits(rules, &hugged) {
            return vec![opening, hugged, closing];
        }
    }

    let mut lines = vec![opening];

    for argument in arguments {
        let argument_head = argument.name.as_ref().map_or_else(String::new, |name| {
            format!("{name}{}", rules.named_argument)
        });

        lines.extend(split_lines(
            &argument.value,
            rules,
            indent + rules.indent_width,
            &argument_head,
            ",",
        ));
    }

    lines.push(closing);

    lines
}

// `head(item,)tail` on one line: ruff does not read the comma of a one-item tuple as magic, so it
// joins it when it fits and the item holds no magic comma of its own.
fn joined_single_item_tuple(
    items: &[Expression],
    rules: &LanguageRules,
    indent: usize,
    head: &str,
    tail: &str,
) -> Option<String> {
    let [only] = items else {
        return None;
    };
    let item_lines = split_lines(only, rules, indent + rules.indent_width, "", "");
    let [item] = item_lines.as_slice() else {
        return None;
    };
    let line = format!("{}{head}({},){tail}", " ".repeat(indent), item.trim_start());

    fits(rules, &line).then_some(line)
}

fn items_lines(
    items: &[Expression],
    (open, close): (char, char),
    rules: &LanguageRules,
    indent: usize,
    head: &str,
    tail: &str,
) -> Vec<String> {
    let padding = " ".repeat(indent);
    let mut lines = vec![format!("{padding}{head}{open}")];

    for item in items {
        lines.extend(split_lines(
            item,
            rules,
            indent + rules.indent_width,
            "",
            ",",
        ));
    }

    lines.push(format!("{padding}{close}{tail}"));

    lines
}

fn dictionary_lines(
    entries: &[(Expression, Expression)],
    rules: &LanguageRules,
    indent: usize,
    head: &str,
    tail: &str,
) -> Vec<String> {
    let padding = " ".repeat(indent);

    if entries.is_empty() {
        return vec![format!("{padding}{head}{{}}{tail}")];
    }

    let mut lines = vec![format!("{padding}{head}{{")];

    for (key, value) in entries {
        let entry_head = format!("{}: ", print_expression(key, rules));

        lines.extend(split_lines(
            value,
            rules,
            indent + rules.indent_width,
            &entry_head,
            ",",
        ));
    }

    lines.push(format!("{padding}}}{tail}"));

    lines
}

/// The lines of a Python field whose one-line text is `one_line` when it does not fit; `None`
/// for a field whose annotation ruff has no way to split.
pub(crate) fn split_field_lines(
    field: &Field,
    one_line: &str,
    rules: &LanguageRules,
    indent: usize,
) -> Option<Vec<String>> {
    if fits(rules, &format!("{}{one_line}", " ".repeat(indent))) {
        return None;
    }

    let type_use = field.type_use.as_ref()?;
    let default = field
        .default
        .as_ref()
        .map(|default| print_expression(default, rules));
    let layout = Layout {
        rules,
        padding: " ".repeat(indent),
        inner: " ".repeat(indent + rules.indent_width),
        deeper: " ".repeat(indent + 2 * rules.indent_width),
    };
    let name = &field.name;

    match (type_use, default) {
        (
            TypeUse::Named {
                name: wrapper,
                arguments,
            },
            Some(default),
        ) => {
            let [only] = arguments.as_slice() else {
                return None;
            };
            let prefix = format!("{}{name}: {wrapper}[", layout.padding);

            match only {
                TypeUse::Nullable(inner) => Some(layout.wrapped(
                    &prefix,
                    &annotation(inner, rules),
                    &format!("{OR_NONE}] = {default}"),
                )),
                plain => Some(layout.wrapped_in(
                    &prefix,
                    &annotation(plain, rules),
                    &format!("] = {default}"),
                )),
            }
        }
        (_, Some(_)) => None,
        (TypeUse::Nullable(inner), None) => Some(layout.wrapped(
            &format!("{}{name}: ", layout.padding),
            &annotation(inner, rules),
            OR_NONE,
        )),
        (plain, None) => Some(layout.wrapped(
            &format!("{}{name}: ", layout.padding),
            &annotation(plain, rules),
            "",
        )),
    }
}

// The items of an annotation: `Annotated[` then its base and metadata, or the type alone.
fn annotation(type_use: &TypeUse, rules: &LanguageRules) -> Vec<String> {
    let TypeUse::WithMetadata {
        name,
        base,
        metadata,
    } = type_use
    else {
        return vec![print_type_use(type_use, rules)];
    };
    let mut items = vec![format!("{name}["), print_type_use(base, rules)];

    items.extend(metadata.iter().map(|item| print_expression(item, rules)));

    items
}

fn joined(items: &[String]) -> String {
    match items.split_first() {
        Some((opening, rest)) if !rest.is_empty() => format!("{opening}{}]", rest.join(", ")),
        Some((only, _)) => only.clone(),
        None => String::new(),
    }
}

struct Layout<'rules> {
    rules: &'rules LanguageRules,
    padding: String,
    inner: String,
    deeper: String,
}

impl Layout<'_> {
    // The member line, or its `Annotated` items one per line with a trailing comma; a `| None`
    // after an exploded annotation puts it in parentheses, as ruff does.
    fn wrapped(&self, prefix: &str, items: &[String], suffix: &str) -> Vec<String> {
        let single = format!("{prefix}{}{suffix}", joined(items));

        if fits(self.rules, &single) || items.len() == 1 {
            return vec![single];
        }

        let (opening, rest) = items.split_at(1);
        let opening = opening.join("");
        let listed: Vec<String> = rest
            .iter()
            .map(|item| format!("{}{item},", self.inner))
            .collect();

        let Some(default) = suffix.strip_prefix(OR_NONE) else {
            let mut lines = vec![format!("{prefix}{opening}")];

            lines.extend(listed);
            lines.push(format!("{}]{suffix}", self.padding));

            return lines;
        };
        let mut lines = vec![format!("{prefix}("), format!("{}{opening}", self.inner)];

        lines.extend(rest.iter().map(|item| format!("{}{item},", self.deeper)));
        lines.push(format!("{}]", self.inner));
        lines.push(format!("{}| None", self.inner));
        lines.push(format!("{}){default}", self.padding));

        lines
    }

    // A member whose annotation sits in one subscript (`prefix` ends with `[`, `suffix` starts
    // with `]`): the annotation on its own line, else its `Annotated` items one per line.
    fn wrapped_in(&self, prefix: &str, items: &[String], suffix: &str) -> Vec<String> {
        let joined = joined(items);
        let single = format!("{prefix}{joined}{suffix}");

        if fits(self.rules, &single) {
            return vec![single];
        }

        // ruff parenthesizes the default instead when the annotation then fits on the line.
        if let Some((annotated, default)) = suffix.split_once(" = ")
            && fits(self.rules, &format!("{prefix}{joined}{annotated} = ("))
        {
            return vec![
                format!("{prefix}{joined}{annotated} = ("),
                format!("{}{default}", self.inner),
                format!("{})", self.padding),
            ];
        }

        if fits(self.rules, &format!("{}{joined}", self.inner)) || items.len() == 1 {
            return vec![
                prefix.to_owned(),
                format!("{}{joined}", self.inner),
                format!("{}{suffix}", self.padding),
            ];
        }

        let (opening, rest) = items.split_at(1);
        let mut lines = vec![
            prefix.to_owned(),
            format!("{}{}", self.inner, opening.join("")),
        ];

        lines.extend(rest.iter().map(|item| format!("{}{item},", self.deeper)));
        lines.push(format!("{}]", self.inner));
        lines.push(format!("{}{suffix}", self.padding));

        lines
    }
}
