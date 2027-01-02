//! Statements, expressions and type uses in a language's syntax.

use std::fmt::Write;

use seampact_target::CodeLanguage;

use crate::language_rules::{BlockSyntax, LanguageRules, ListSyntax, NullableSyntax};
use crate::languages::python_data_text;
use crate::printer::lines::Lines;
use crate::printer::php_forms::print_array;
use crate::printer::split_lines::push_split;
use crate::printer::{attribute_text, print_parameter, push_statement_doc};
use crate::string_literal::{php_exported_string, string_literal};
use crate::tree::{
    Argument, Attribute, BinaryOperator, Closure, ClosureBody, Expression, InterpolatedPart,
    LogicalOperator, MatchArm, Modifier, Statement, TypeUse,
};

/// The levels an annotation array's entries sit below the member that holds the array.
const ANNOTATION_ARRAY_ENTRY_LEVELS: usize = 2;

/// The lines of `statements` at `depth` indent levels, each ending with a newline.
#[must_use]
pub fn print_statements(statements: &[Statement], depth: usize, rules: &LanguageRules) -> String {
    let mut lines = Lines::new(rules);

    push_statements(&mut lines, statements, depth);

    lines.into_text()
}

/// Pushes `statements` at `depth`; an empty body pushes the language's empty-body statement.
pub(crate) fn push_statements(lines: &mut Lines<'_>, statements: &[Statement], depth: usize) {
    let rules = lines.rules();

    if statements.is_empty() {
        if let Some(empty_body) = rules.keywords.empty_body {
            lines.push(depth, empty_body);
        }

        return;
    }

    for statement in statements {
        push_statement(lines, statement, depth);
    }
}

fn push_statement(lines: &mut Lines<'_>, statement: &Statement, depth: usize) {
    let rules = lines.rules();
    let terminator = rules.terminator;

    match statement {
        Statement::Expression(expression @ Expression::SplitCall { .. }) => {
            push_split(lines, depth, "", expression, terminator);
        }
        Statement::Expression(expression) => {
            let text = print_expression(expression, rules);

            lines.push(depth, &format!("{text}{terminator}"));
        }
        Statement::Return(Some(
            value @ (Expression::SplitCall { .. } | Expression::DictionaryOnePerLine(_)),
        )) => {
            let head = format!("{} ", rules.keywords.return_keyword);

            push_split(lines, depth, &head, value, terminator);
        }
        Statement::Return(value) => {
            let keyword = rules.keywords.return_keyword;
            let text = match value {
                Some(value) => format!(
                    "{keyword} {}{terminator}",
                    print_expression_at(value, rules, keyword.len() + 1)
                ),
                None => format!("{keyword}{terminator}"),
            };

            lines.push(depth, &text);
        }
        Statement::Assign { target, value } => push_assign(lines, target, value, depth),
        Statement::If {
            condition,
            then,
            otherwise,
        } => push_if(lines, condition, then, otherwise, depth),
        Statement::Throw(exception) => push_throw(lines, exception, depth),
        Statement::BlankLine => lines.blank(),
        Statement::Comment(text) => {
            let marker = rules.line_comment;

            lines.push(depth, &format!("{marker} {text}"));
        }
        Statement::DocComment(text) => push_statement_doc(lines, text, depth),
        Statement::ForEach {
            collection,
            value,
            body,
        } => {
            let binding = format!("{}{value}", rules.variable_sigil);

            push_for_each(lines, collection, &binding, body, depth);
        }
        Statement::ForEachEntry {
            collection,
            key,
            value,
            body,
        } => {
            let sigil = rules.variable_sigil;
            let binding = format!("{sigil}{key} => {sigil}{value}");

            push_for_each(lines, collection, &binding, body, depth);
        }
        Statement::Continue => lines.push(depth, &format!("continue{terminator}")),
        Statement::Declare {
            name,
            type_use,
            value,
        } => {
            let definition = format!("{name}: {} = ", print_type_use(type_use, rules));

            push_definition(lines, &definition, value, depth);
        }
        Statement::TypeAlias { name, alternatives } => {
            let alternatives: Vec<String> = alternatives
                .iter()
                .map(|alternative| print_type_use(alternative, rules))
                .collect();

            lines.push(
                depth,
                &format!("type {name} = {}{terminator}", alternatives.join(" | ")),
            );
        }
        Statement::ForIn {
            binding,
            iterable,
            body,
        } => {
            let iterable = print_expression(iterable, rules);

            lines.push(depth, &format!("for {binding} in {iterable}:"));
            push_statements(lines, body, depth + 1);
        }
        Statement::Yield(values) => {
            let values: Vec<String> = values
                .iter()
                .map(|value| print_expression(value, rules))
                .collect();

            lines.push(depth, &format!("yield {}{terminator}", values.join(", ")));
        }
    }
}

/// `raise exception` or its language's keyword, a split call laid out over lines when it does
/// not fit one.
fn push_throw(lines: &mut Lines<'_>, exception: &Expression, depth: usize) {
    let rules = lines.rules();
    let keyword = rules.keywords.throw;

    if matches!(exception, Expression::SplitCall { .. }) {
        push_split(
            lines,
            depth,
            &format!("{keyword} "),
            exception,
            rules.terminator,
        );

        return;
    }

    let text = print_expression(exception, rules);

    lines.push(depth, &format!("{keyword} {text}{}", rules.terminator));
}

/// `target = value`, the value split over lines when it is a split call.
fn push_assign(lines: &mut Lines<'_>, target: &Expression, value: &Expression, depth: usize) {
    let rules = lines.rules();
    let target = print_expression(target, rules);
    let assign = rules.operators.assign;

    if matches!(
        value,
        Expression::SplitCall { .. } | Expression::ListOnePerLine(_)
    ) {
        push_split(
            lines,
            depth,
            &format!("{target} {assign} "),
            value,
            rules.terminator,
        );

        return;
    }

    let value = print_expression(value, rules);

    lines.push(
        depth,
        &format!("{target} {assign} {value}{}", rules.terminator),
    );
}

/// `definition` then `value`, the value split over lines when it is a split call.
fn push_definition(lines: &mut Lines<'_>, definition: &str, value: &Expression, depth: usize) {
    let rules = lines.rules();

    if matches!(
        value,
        Expression::SplitCall { .. } | Expression::TupleOnePerLine(_)
    ) {
        push_split(lines, depth, definition, value, rules.terminator);

        return;
    }

    let value = print_expression_at(value, rules, definition.len());

    lines.push(depth, &format!("{definition}{value}{}", rules.terminator));
}

/// PHP's `foreach (collection as binding) {`, whatever the language's rules.
fn push_for_each(
    lines: &mut Lines<'_>,
    collection: &Expression,
    binding: &str,
    body: &[Statement],
    depth: usize,
) {
    let rules = lines.rules();
    let collection = print_expression(collection, rules);

    lines.push(depth, &format!("foreach ({collection} as {binding}) {{"));
    push_statements(lines, body, depth + 1);
    lines.push(depth, "}");
}

fn push_if(
    lines: &mut Lines<'_>,
    condition: &Expression,
    then: &[Statement],
    otherwise: &[Statement],
    depth: usize,
) {
    let rules = lines.rules();
    let condition = print_expression(condition, rules);
    let if_keyword = rules.keywords.if_keyword;
    let else_keyword = rules.keywords.else_keyword;

    match rules.control_blocks {
        BlockSyntax::Colon => {
            lines.push(depth, &format!("{if_keyword} {condition}:"));
            push_statements(lines, then, depth + 1);

            if !otherwise.is_empty() {
                lines.push(depth, &format!("{else_keyword}:"));
                push_statements(lines, otherwise, depth + 1);
            }
        }
        BlockSyntax::BracesOnSameLine | BlockSyntax::BracesOnNextLine => {
            lines.push(depth, &format!("{if_keyword} ({condition}) {{"));
            push_statements(lines, then, depth + 1);

            if otherwise.is_empty() {
                lines.push(depth, "}");

                return;
            }

            lines.push(depth, &format!("}} {else_keyword} {{"));
            push_statements(lines, otherwise, depth + 1);
            lines.push(depth, "}");
        }
    }
}

/// The text of `expression`: one line, but a PHP array or keyed list, which may span several.
#[must_use]
pub fn print_expression(expression: &Expression, rules: &LanguageRules) -> String {
    print_expression_at(expression, rules, 0)
}

/// A construction; Pint writes a named class without arguments bare: `new self`.
fn print_new(class: &str, arguments: &[Argument], rules: &LanguageRules) -> String {
    let arguments = print_arguments(arguments, rules);

    match rules.keywords.new {
        Some(new) if arguments.is_empty() && rules.follows_pint() => format!("{new} {class}"),
        Some(new) => format!("{new} {class}({arguments})"),
        None => format!("{class}({arguments})"),
    }
}

/// The text of `expression` starting `column` characters into its line, which a PHP array
/// reads to decide whether it fits.
#[must_use]
pub(crate) fn print_expression_at(
    expression: &Expression,
    rules: &LanguageRules,
    column: usize,
) -> String {
    let keywords = &rules.keywords;
    let operators = &rules.operators;

    match expression {
        Expression::Name(name) => name.clone(),
        Expression::Variable(name) => format!("{}{name}", rules.variable_sigil),
        Expression::This => keywords.this.to_owned(),
        Expression::StringLiteral(text) => string_literal(text, rules.string_escapes),
        Expression::Integer(value) => value.to_string(),
        Expression::Boolean(true) => keywords.true_literal.to_owned(),
        Expression::Boolean(false) => keywords.false_literal.to_owned(),
        Expression::Null => keywords.null.to_owned(),
        Expression::Member { target, name } => print_member(target, name, rules),
        Expression::StaticMember { class, name } => {
            format!("{class}{}{name}", operators.static_member)
        }
        Expression::Call { callee, arguments }
        | Expression::SplitCall {
            callee, arguments, ..
        } => format!(
            "{}({})",
            print_expression(callee, rules),
            print_arguments(arguments, rules)
        ),
        Expression::Tuple(items) | Expression::TupleOnePerLine(items) => print_tuple(items, rules),
        Expression::Await(call) => format!("await {}", print_expression(call, rules)),
        Expression::Set(items) => print_set(items, rules),
        Expression::Contains { item, collection } => {
            format!("{} in {}", operand(item, rules), operand(collection, rules))
        }
        Expression::New { class, arguments } => print_new(class, arguments, rules),
        Expression::IsNull(value) => null_test(value, operators.is_null, rules),
        Expression::IsNotNull(value) => null_test(value, operators.is_not_null, rules),
        Expression::Not(value) => format!("{}{}", operators.not, operand(value, rules)),
        Expression::Binary {
            left,
            operator,
            right,
        } => format!(
            "{} {} {}",
            operand(left, rules),
            binary_operator(*operator, rules),
            operand(right, rules)
        ),
        Expression::List(items) | Expression::ListOnePerLine(items) => print_list(items, rules),
        Expression::Map(entries) => print_map(entries, rules),
        Expression::Conditional {
            condition,
            then,
            otherwise,
        } => print_conditional(condition, then, otherwise, rules),
        Expression::Data(value) => python_data_text(value, rules, column, 0, 0),
        Expression::DictionaryOnePerLine(entries) => print_dictionary_one_per_line(entries, rules),
        Expression::Number(text) => text.clone(),
        Expression::ExportedString(text) => php_exported_string(text),
        Expression::Index { target, index } => format!(
            "{}[{}]",
            print_expression(target, rules),
            print_expression(index, rules)
        ),
        Expression::Spread(value) => format!("...{}", print_expression(value, rules)),
        Expression::Parenthesized(value) => format!("({})", print_expression(value, rules)),
        Expression::Coalesce { value, fallback } => format!(
            "{} ?? {}",
            print_expression(value, rules),
            print_expression(fallback, rules)
        ),
        Expression::MethodReference { target, name } => {
            format!("{}::{name}", print_expression(target, rules))
        }
        Expression::Concat(parts) => print_concat(parts, rules),
        Expression::InstanceOf { value, class } => {
            format!("{} instanceof {class}", print_expression(value, rules))
        }
        Expression::Throw(exception) => {
            format!("{} {}", keywords.throw, print_expression(exception, rules))
        }
        Expression::Array { layout, entries } => print_array(*layout, entries, rules, column),
        Expression::Closure(closure) => print_closure(closure, rules),
        Expression::Interpolated(parts) => print_interpolated(parts, rules),
        Expression::Logical { operator, operands } => print_logical(*operator, operands, rules),
        Expression::Append(target) => format!("{}[]", print_expression(target, rules)),
        Expression::Match { subject, arms } => print_match(subject, arms, rules),
        Expression::NewOnePerLine { class, arguments } => {
            print_new_one_per_line(class, arguments, rules)
        }
        Expression::ContinuedCall { callee, arguments } => {
            print_continued_call(callee, arguments, rules)
        }
        Expression::LinesCall { callee, arguments } => print_lines_call(callee, arguments, rules),
        Expression::Annotation(attribute) => attribute_text(attribute, rules),
        Expression::AnnotationArray(attributes) => print_annotation_array(attributes, rules),
    }
}

// The annotations one per line inside braces, each indented below the member that holds them.
fn print_annotation_array(attributes: &[Attribute], rules: &LanguageRules) -> String {
    let entry_indent = " ".repeat(ANNOTATION_ARRAY_ENTRY_LEVELS * rules.indent_width);
    let entries: Vec<String> = attributes
        .iter()
        .map(|attribute| format!("{entry_indent}{}", attribute_text(attribute, rules)))
        .collect();

    format!("{{\n{}\n}}", entries.join(",\n"))
}

/// `target.name`, the member operator being the language's.
fn print_member(target: &Expression, name: &str, rules: &LanguageRules) -> String {
    format!(
        "{}{}{name}",
        print_expression(target, rules),
        rules.operators.member
    )
}

/// `callee(first,` then each other argument on its own line, `)` after the last.
fn print_continued_call(
    callee: &Expression,
    arguments: &[Argument],
    rules: &LanguageRules,
) -> String {
    let printed: Vec<String> = arguments
        .iter()
        .map(|argument| print_arguments(std::slice::from_ref(argument), rules))
        .collect();

    format!(
        "{}({})",
        print_expression(callee, rules),
        printed.join(",\n")
    )
}

/// `callee(` then each argument on its own line, `)` after the last.
fn print_lines_call(callee: &Expression, arguments: &[Argument], rules: &LanguageRules) -> String {
    let printed: Vec<String> = arguments
        .iter()
        .map(|argument| print_arguments(std::slice::from_ref(argument), rules))
        .collect();

    format!(
        "{}(\n{})",
        print_expression(callee, rules),
        printed.join(",\n")
    )
}

/// Java's `name -> value`, `(a, b) -> value` or `name -> { ... }`.
fn print_lambda(closure: &Closure, rules: &LanguageRules) -> String {
    let names: Vec<&str> = closure
        .parameters
        .iter()
        .map(|parameter| parameter.name.as_str())
        .collect();
    let parameters = match names.as_slice() {
        [only] => (*only).to_owned(),
        _ => format!("({})", names.join(", ")),
    };

    match &closure.body {
        ClosureBody::Value(value) => {
            format!("{parameters} -> {}", print_expression(value, rules))
        }
        ClosureBody::Statements(statements) => {
            let mut lines = Lines::new(rules);

            push_statements(&mut lines, statements, 1);

            format!("{parameters} -> {{\n{}}}", lines.into_text())
        }
    }
}

/// The operands joined by the operator, none parenthesised.
fn print_logical(
    operator: LogicalOperator,
    operands: &[Expression],
    rules: &LanguageRules,
) -> String {
    let joiner = match operator {
        LogicalOperator::And => rules.operators.and,
        LogicalOperator::Or => rules.operators.or,
    };
    let operands: Vec<String> = operands
        .iter()
        .map(|operand| print_expression(operand, rules))
        .collect();

    operands.join(&format!(" {joiner} "))
}

/// `static fn (parameters): returns => value`, or `function (parameters): returns { ... }`.
fn print_closure(closure: &Closure, rules: &LanguageRules) -> String {
    if rules.language == CodeLanguage::Java {
        return print_lambda(closure, rules);
    }

    let parameters: Vec<String> = closure
        .parameters
        .iter()
        .map(|parameter| print_parameter(parameter, rules))
        .collect();
    let static_word = if closure.modifiers.contains(&Modifier::Static) {
        "static "
    } else {
        ""
    };
    let returns = closure
        .returns
        .as_ref()
        .map_or_else(String::new, |returns| {
            format!(": {}", print_type_use(returns, rules))
        });
    let parameters = parameters.join(", ");

    match &closure.body {
        ClosureBody::Value(value) => format!(
            "{static_word}fn ({parameters}){returns} => {}",
            print_expression(value, rules)
        ),
        ClosureBody::Statements(statements) => {
            let mut lines = Lines::new(rules);

            push_statements(&mut lines, statements, 1);

            format!(
                "{static_word}function ({parameters}){returns} {{\n{}}}",
                lines.into_text()
            )
        }
    }
}

/// A double-quoted string: text escaped as PHP reads it, an embedded expression in braces.
fn print_interpolated(parts: &[InterpolatedPart], rules: &LanguageRules) -> String {
    let is_python = rules.language == CodeLanguage::Python;
    let mut text = String::from(if is_python { "f\"" } else { "\"" });

    for part in parts {
        match part {
            InterpolatedPart::Text(literal) if is_python => {
                text.push_str(&escape_f_string_text(literal));
            }
            InterpolatedPart::Text(literal) => text.push_str(&escape_double_quoted(literal)),
            InterpolatedPart::Embedded(expression) => {
                let _ = write!(text, "{{{}}}", print_expression(expression, rules));
            }
            InterpolatedPart::Repr(expression) => {
                let _ = write!(text, "{{{}!r}}", print_expression(expression, rules));
            }
        }
    }

    text.push('"');

    text
}

// The text of a Python f-string: escapes of a double-quoted literal, braces doubled.
fn escape_f_string_text(literal: &str) -> String {
    let mut escaped = String::with_capacity(literal.len());

    for character in literal.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            '{' => escaped.push_str("{{"),
            '}' => escaped.push_str("}}"),
            other => escaped.push(other),
        }
    }

    escaped
}

fn escape_double_quoted(literal: &str) -> String {
    let mut escaped = String::with_capacity(literal.len());

    for character in literal.chars() {
        match character {
            '\\' => escaped.push_str("\\\\"),
            '"' => escaped.push_str("\\\""),
            '$' => escaped.push_str("\\$"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            other => escaped.push(other),
        }
    }

    escaped
}

/// `match (subject) {` with one arm per line, each ending with a comma.
fn print_match(subject: &Expression, arms: &[MatchArm], rules: &LanguageRules) -> String {
    if rules.language == CodeLanguage::Java {
        return print_switch(subject, arms, rules);
    }

    let indent = " ".repeat(rules.indent_width);
    let mut text = format!("match ({}) {{\n", print_expression(subject, rules));

    for arm in arms {
        let condition = arm.condition.as_ref().map_or_else(
            || "default".to_owned(),
            |condition| print_expression(condition, rules),
        );

        let _ = writeln!(
            text,
            "{indent}{condition} => {},",
            print_expression(&arm.value, rules)
        );
    }

    text.push('}');

    text
}

/// Java's `switch (subject) {` with one `case condition -> value;` per line, the `default` arm
/// without a condition.
fn print_switch(subject: &Expression, arms: &[MatchArm], rules: &LanguageRules) -> String {
    let indent = " ".repeat(rules.indent_width);
    let mut text = format!("switch ({}) {{\n", print_expression(subject, rules));

    for arm in arms {
        let label = arm.condition.as_ref().map_or_else(
            || "default".to_owned(),
            |condition| format!("case {}", print_expression(condition, rules)),
        );

        let _ = writeln!(
            text,
            "{indent}{label} -> {};",
            print_expression(&arm.value, rules)
        );
    }

    text.push('}');

    text
}

/// `{` with one `key: value` entry per line, each ending with a comma, then `}`.
fn print_dictionary_one_per_line(
    entries: &[(Expression, Expression)],
    rules: &LanguageRules,
) -> String {
    let indent = " ".repeat(rules.indent_width);
    let mut text = String::from("{\n");

    for (key, value) in entries {
        let _ = writeln!(
            text,
            "{indent}{}: {},",
            print_expression(key, rules),
            print_expression(value, rules)
        );
    }

    text.push('}');

    text
}

/// `new Class(` with one argument per line and a trailing comma.
fn print_new_one_per_line(class: &str, arguments: &[Argument], rules: &LanguageRules) -> String {
    let indent = " ".repeat(rules.indent_width);
    let keyword = rules
        .keywords
        .new
        .map_or_else(String::new, |new| format!("{new} "));
    let mut text = format!("{keyword}{class}(\n");

    for argument in arguments {
        let value = one_per_line_value(argument, rules).replace('\n', &format!("\n{indent}"));

        match &argument.name {
            Some(name) => {
                let _ = writeln!(text, "{indent}{name}{}{value},", rules.named_argument);
            }
            None => {
                let _ = writeln!(text, "{indent}{value},");
            }
        }
    }

    text.push(')');

    text
}

// `value is None`, `value === null`: the operand, the language's test and its null.
fn null_test(value: &Expression, test: &str, rules: &LanguageRules) -> String {
    format!("{} {test} {}", operand(value, rules), rules.keywords.null)
}

// A data literal reads the width of its line: its indentation, the argument's name and the comma.
fn one_per_line_value(argument: &Argument, rules: &LanguageRules) -> String {
    let Expression::Data(value) = &argument.value else {
        return print_expression(&argument.value, rules);
    };
    let name_width = argument
        .name
        .as_ref()
        .map_or(0, |name| name.chars().count() + rules.named_argument.len());

    python_data_text(value, rules, rules.indent_width, name_width, 1)
}

/// Strings joined by what the language joins them with: Java's `+`, PHP's `.`.
///
/// No rules print Go, whose family writes its own text: where this printer must still name it, it
/// writes the Java form, which is Go's here and does not compile as Go in a map or a choice.
fn print_concat(parts: &[Expression], rules: &LanguageRules) -> String {
    let joiner = match rules.language {
        CodeLanguage::Java | CodeLanguage::Go => " + ",
        CodeLanguage::Php if rules.follows_pint() => ".",
        CodeLanguage::Php | CodeLanguage::Python => " . ",
    };
    let parts: Vec<String> = parts
        .iter()
        .map(|part| print_expression(part, rules))
        .collect();

    parts.join(joiner)
}

/// An operand of a test, a negation or a binary operation: in parentheses when it is itself
/// one of those.
fn operand(expression: &Expression, rules: &LanguageRules) -> String {
    let text = print_expression(expression, rules);

    match expression {
        Expression::Binary { .. }
        | Expression::IsNull(_)
        | Expression::IsNotNull(_)
        | Expression::Not(_) => format!("({text})"),
        _ => text,
    }
}

fn binary_operator(operator: BinaryOperator, rules: &LanguageRules) -> &'static str {
    let operators = &rules.operators;

    match operator {
        BinaryOperator::And => operators.and,
        BinaryOperator::Or => operators.or,
        BinaryOperator::Equal => operators.equal,
        BinaryOperator::NotEqual => operators.not_equal,
    }
}

fn print_list(items: &[Expression], rules: &LanguageRules) -> String {
    let items = items
        .iter()
        .map(|item| print_expression(item, rules))
        .collect::<Vec<_>>()
        .join(", ");

    match rules.lists {
        ListSyntax::Brackets => format!("[{items}]"),
        ListSyntax::Call(factory) => format!("{factory}({items})"),
    }
}

/// A Python tuple: its items in parentheses, a trailing comma after a single one.
fn print_set(items: &[Expression], rules: &LanguageRules) -> String {
    let written: Vec<String> = items
        .iter()
        .map(|item| print_expression(item, rules))
        .collect();

    format!("{{{}}}", written.join(", "))
}

fn print_tuple(items: &[Expression], rules: &LanguageRules) -> String {
    let written: Vec<String> = items
        .iter()
        .map(|item| print_expression(item, rules))
        .collect();

    match written.as_slice() {
        [only] => format!("({only},)"),
        _ => format!("({})", written.join(", ")),
    }
}

/// A keyed list: one entry per line in PHP, the way 1.x wrote it, one line elsewhere.
fn print_map(entries: &[(Expression, Expression)], rules: &LanguageRules) -> String {
    let written: Vec<(String, String)> = entries
        .iter()
        .map(|(key, value)| (print_expression(key, rules), print_expression(value, rules)))
        .collect();

    match rules.language {
        CodeLanguage::Php => {
            let indent = " ".repeat(rules.indent_width);
            let mut text = String::from("[\n");

            for (key, value) in &written {
                let _ = writeln!(text, "{indent}{key} => {value},");
            }

            text.push(']');

            text
        }
        CodeLanguage::Python => {
            let items: Vec<String> = written
                .iter()
                .map(|(key, value)| format!("{key}: {value}"))
                .collect();

            format!("{{{}}}", items.join(", "))
        }
        CodeLanguage::Java | CodeLanguage::Go => {
            let items: Vec<String> = written
                .iter()
                .flat_map(|(key, value)| [key.clone(), value.clone()])
                .collect();

            format!("Map.of({})", items.join(", "))
        }
    }
}

/// A choice between two values: `a if c else b` in Python, `c ? a : b` elsewhere.
fn print_conditional(
    condition: &Expression,
    then: &Expression,
    otherwise: &Expression,
    rules: &LanguageRules,
) -> String {
    let condition = print_expression(condition, rules);
    let then = print_expression(then, rules);
    let otherwise = print_expression(otherwise, rules);

    match rules.language {
        CodeLanguage::Python => format!("{then} if {condition} else {otherwise}"),
        CodeLanguage::Php | CodeLanguage::Java | CodeLanguage::Go => {
            format!("{condition} ? {then} : {otherwise}")
        }
    }
}

/// The arguments of a call, a creation or an attribute, comma-separated on one line.
#[must_use]
pub fn print_arguments(arguments: &[Argument], rules: &LanguageRules) -> String {
    arguments
        .iter()
        .map(|argument| {
            let value = print_expression(&argument.value, rules);

            match &argument.name {
                Some(name) => format!("{name}{}{value}", rules.named_argument),
                None => value,
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The text of `type_use`.
#[must_use]
pub fn print_type_use(type_use: &TypeUse, rules: &LanguageRules) -> String {
    match type_use {
        TypeUse::Named { name, arguments } => match rules.types.generic {
            Some(generic) if !arguments.is_empty() => {
                let arguments = arguments
                    .iter()
                    .map(|argument| print_type_use(argument, rules))
                    .collect::<Vec<_>>()
                    .join(", ");

                format!("{name}{}{arguments}{}", generic.open, generic.close)
            }
            _ => name.clone(),
        },
        TypeUse::Annotated { attributes, inner } => {
            let annotations: Vec<String> = attributes
                .iter()
                .map(|attribute| attribute_text(attribute, rules))
                .collect();

            let annotations = annotations.join(" ");

            // A qualified name takes its annotations before its last word: `a.b. @A C`.
            if let TypeUse::Named { name, arguments } = inner.as_ref()
                && let Some((qualifier, simple_name)) = name.rsplit_once('.')
            {
                let simple = TypeUse::Named {
                    name: simple_name.to_owned(),
                    arguments: arguments.clone(),
                };

                return format!(
                    "{qualifier}. {annotations} {}",
                    print_type_use(&simple, rules)
                );
            }

            format!("{annotations} {}", print_type_use(inner, rules))
        }
        TypeUse::WithMetadata {
            name,
            base,
            metadata,
        } => {
            let base = print_type_use(base, rules);

            match rules.types.generic {
                Some(generic) => {
                    let mut items = vec![base];

                    items.extend(metadata.iter().map(|item| print_expression(item, rules)));

                    format!(
                        "{name}{}{}{}",
                        generic.open,
                        items.join(", "),
                        generic.close
                    )
                }
                None => base,
            }
        }
        TypeUse::Nullable(inner) => {
            let inner = print_type_use(inner, rules);

            match rules.types.nullable {
                NullableSyntax::Prefix(prefix) => format!("{prefix}{inner}"),
                NullableSyntax::Suffix(suffix) => format!("{inner}{suffix}"),
                NullableSyntax::Unwritten => inner,
            }
        }
    }
}
