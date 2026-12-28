//! The one printer of the code model: a source file under a language's rules, in the 1.x layout
//! (no blank-line or width rule of its own).

mod code;
mod java_forms;
mod lines;
mod php_forms;
mod pint_doc;
mod split_lines;

pub use code::{print_arguments, print_expression, print_statements, print_type_use};

use std::fmt::Write as _;

use seampact_target::CodeLanguage;

use crate::language_rules::{
    BlockSyntax, DocCommentSyntax, EnumCaseSyntax, ImportSyntax, LanguageRules, ModifierSyntax,
    ParentSyntax, ReturnPosition, ShortDocs, TypePosition, fits,
};
use crate::tree::{
    Attribute, Constant, Declaration, DeclarationKind, EnumCase, Field, Import, ImportKind, Item,
    Member, Method, Modifier, Parameter, SourceFile, TypeUse, Visibility,
};
use code::{print_expression_at, push_statements};
use java_forms::push_java_declaration;
use lines::Lines;
use pint_doc::pint_doc_lines;
use split_lines::{is_split_form, push_split, split_field_lines};

const PYTHON_SIBLING_PREFIX: &str = ".";

/// The text of `file` under `rules`: LF line endings and one final newline. The writer adds the
/// generated header.
#[must_use]
pub fn print_source_file(file: &SourceFile, rules: &LanguageRules) -> String {
    let mut lines = Lines::new(rules);

    for opening in rules.file.opening {
        push_section_gap(&mut lines, 1);
        lines.push(0, opening);
    }

    if !file.doc.is_empty() {
        push_section_gap(&mut lines, 1);
        push_docstring(&mut lines, &file.doc, 0);
    }

    if let (Some(namespace), Some(keyword)) = (&file.namespace, rules.file.namespace_keyword) {
        push_section_gap(&mut lines, 1);
        lines.push(0, &format!("{keyword} {namespace}{}", rules.terminator));
    }

    for group in file.import_groups.iter().filter(|group| !group.is_empty()) {
        push_section_gap(&mut lines, 1);

        for line in import_lines(group, rules) {
            lines.push(0, &line);
        }
    }

    for (position, item) in file.items.iter().enumerate() {
        // Statements right after the header sit one blank line below it; a definition two.
        let gap = match item {
            Item::Script(_) if position == 0 => 1,
            _ => rules.declaration_gap,
        };

        push_section_gap(&mut lines, gap);

        match item {
            Item::Declaration(declaration) if rules.language == CodeLanguage::Java => {
                push_java_declaration(&mut lines, declaration, 0, None);
            }
            Item::Declaration(declaration) => push_declaration(&mut lines, declaration, 0),
            Item::Function(function) => push_method(&mut lines, None, function, 0),
            Item::Script(statements) => push_statements(&mut lines, statements, 0),
        }
    }

    lines.into_text()
}

fn push_section_gap(lines: &mut Lines<'_>, gap: usize) {
    if !lines.is_empty() {
        lines.blanks(gap);
    }
}

/// The lines of one import group: consecutive names of one module share a `from` statement.
fn import_lines(group: &[Import], rules: &LanguageRules) -> Vec<String> {
    let mut written: Vec<String> = Vec::new();
    let mut position = 0;

    while let Some(import) = group.get(position) {
        position += 1;

        let Some((module, first_name)) = member_import(import) else {
            written.push(import_line(import, rules));

            continue;
        };
        let mut names: Vec<&str> = vec![first_name];

        while let Some((next_module, name)) = group.get(position).and_then(member_import)
            && next_module == module
        {
            names.push(name);
            position += 1;
        }

        written.extend(from_import_lines(module, &names, rules));
    }

    written
}

// The module and the name of a `from <module> import <name>` import.
fn member_import(import: &Import) -> Option<(&str, &str)> {
    if import.kind != ImportKind::Member {
        return None;
    }

    import
        .path
        .rsplit_once('.')
        .map(|(module, name)| (if module.is_empty() { "." } else { module }, name))
}

// One line when it fits, else the names in parentheses, one per line with a trailing comma.
fn from_import_lines(module: &str, names: &[&str], rules: &LanguageRules) -> Vec<String> {
    let single = format!("from {module} import {}", names.join(", "));

    if fits(rules, &single) {
        return vec![single];
    }

    let indent = " ".repeat(rules.indent_width);
    let mut written = vec![format!("from {module} import (")];

    written.extend(names.iter().map(|name| format!("{indent}{name},")));
    written.push(")".to_owned());

    written
}

fn import_line(import: &Import, rules: &LanguageRules) -> String {
    let path = &import.path;
    let alias = import.alias.as_deref();

    match (rules.imports, alias) {
        (ImportSyntax::PhpUse, None) if import.kind == ImportKind::Function => {
            format!("use function {path};")
        }
        (ImportSyntax::PhpUse, None) => format!("use {path};"),
        (ImportSyntax::PhpUse, Some(alias)) => format!("use {path} as {alias};"),
        (ImportSyntax::JavaImport, _) => format!("import {path};"),
        (ImportSyntax::PythonImport, alias) => python_import_line(path, alias),
    }
}

fn python_import_line(path: &str, alias: Option<&str>) -> String {
    let alias_clause = alias
        .map(|alias| format!(" as {alias}"))
        .unwrap_or_default();

    match path.strip_prefix(PYTHON_SIBLING_PREFIX) {
        Some(sibling) => format!("from {PYTHON_SIBLING_PREFIX} import {sibling}{alias_clause}"),
        None => format!("import {path}{alias_clause}"),
    }
}

fn push_declaration(lines: &mut Lines<'_>, declaration: &Declaration, depth: usize) {
    let rules = lines.rules();

    push_block_doc(lines, &declaration.doc, depth, ShortDocs::Block);
    push_attributes(lines, &declaration.attributes, depth);

    let header = declaration_header(declaration, rules);
    let body_depth = depth + 1;

    if rules.follows_pint() && declaration.members.is_empty() {
        lines.push(depth, &format!("{header} {{}}"));

        return;
    }

    open_block(lines, &header, rules.declaration_blocks, depth);

    let members = &declaration.members;

    if matches!(rules.doc_comment, DocCommentSyntax::Docstring) && !declaration.doc.is_empty() {
        push_docstring(lines, &declaration.doc, body_depth);

        // ruff keeps one blank line between a class docstring and its first member.
        if !members.is_empty() {
            lines.blank();
        }
    }

    push_members(lines, declaration, members, body_depth);

    let is_body_empty = members.is_empty() && declaration.doc.is_empty();

    close_block(lines, rules.declaration_blocks, depth, is_body_empty);
}

fn declaration_header(declaration: &Declaration, rules: &LanguageRules) -> String {
    let syntax = &rules.declarations;
    let mut words = modifier_words(declaration.visibility, &declaration.modifiers, rules);
    let keyword = match declaration.kind {
        DeclarationKind::Class => syntax.class,
        DeclarationKind::Interface | DeclarationKind::AnnotationType => syntax.interface,
        DeclarationKind::Record => syntax.record,
        DeclarationKind::Enum { .. } => syntax.enumeration,
    };

    words.push(keyword.to_owned());

    let mut header = format!("{} {}", words.join(" "), declaration.name);

    if let (
        DeclarationKind::Enum {
            backing: Some(backing),
        },
        Some(separator),
    ) = (&declaration.kind, syntax.enum_backing)
    {
        let _ = write!(header, "{separator}{}", print_type_use(backing, rules));
    }

    header.push_str(&parents(declaration, rules));

    header
}

fn parents(declaration: &Declaration, rules: &LanguageRules) -> String {
    let type_list = |types: &[TypeUse]| {
        types
            .iter()
            .map(|type_use| print_type_use(type_use, rules))
            .collect::<Vec<_>>()
            .join(", ")
    };

    match rules.declarations.parents {
        ParentSyntax::Bases => {
            let bases: Vec<TypeUse> = declaration
                .extends
                .iter()
                .chain(&declaration.implements)
                .cloned()
                .collect();

            if bases.is_empty() {
                String::new()
            } else {
                format!("({})", type_list(&bases))
            }
        }
        ParentSyntax::Keywords {
            extends,
            implements,
        } => {
            let mut text = String::new();

            if !declaration.extends.is_empty() {
                let _ = write!(text, " {extends} {}", type_list(&declaration.extends));
            }

            if !declaration.implements.is_empty() {
                let _ = write!(text, " {implements} {}", type_list(&declaration.implements));
            }

            text
        }
    }
}

fn open_block(lines: &mut Lines<'_>, header: &str, blocks: BlockSyntax, depth: usize) {
    match blocks {
        // A header over several lines, a wrapped parameter list, keeps its brace on the last one.
        BlockSyntax::BracesOnNextLine if header.contains('\n') => {
            lines.push(depth, &format!("{header} {{"));
        }
        BlockSyntax::BracesOnNextLine => {
            lines.push(depth, header);
            lines.push(depth, "{");
        }
        BlockSyntax::BracesOnSameLine => lines.push(depth, &format!("{header} {{")),
        BlockSyntax::Colon => lines.push(depth, &format!("{header}:")),
    }
}

/// Closes a body; an empty Python body gets the language's empty-body statement.
fn close_block(lines: &mut Lines<'_>, blocks: BlockSyntax, depth: usize, is_body_empty: bool) {
    match blocks {
        BlockSyntax::BracesOnNextLine | BlockSyntax::BracesOnSameLine => lines.push(depth, "}"),
        BlockSyntax::Colon => {
            if let (true, Some(empty_body)) = (is_body_empty, lines.rules().keywords.empty_body) {
                lines.push(depth + 1, empty_body);
            }
        }
    }
}

/// The members, those of one kind together and a blank line before a method or a new kind, as
/// the 1.x printers group them.
fn push_members(
    lines: &mut Lines<'_>,
    declaration: &Declaration,
    members: &[Member],
    depth: usize,
) {
    let mut previous: Option<&Member> = None;
    let enum_case_count = members
        .iter()
        .filter(|member| matches!(member, Member::EnumCase(_)))
        .count();
    let mut enum_cases_seen = 0;

    for member in members {
        let first_line_of_member = lines.len();
        let mut is_property_run = false;

        if let Some(previous) = previous {
            let is_same_kind = std::mem::discriminant(member) == std::mem::discriminant(previous);
            let is_new_group = !is_same_kind
                || (matches!(member, Member::Method(_))
                    && !is_stub_after_stub(declaration, previous, member, lines.rules()));

            if is_new_group {
                lines.blank();
            }

            is_property_run = is_same_kind
                && matches!(member, Member::Constant(_) | Member::Field(_))
                && lines.rules().language == CodeLanguage::Php;
        }

        match member {
            Member::Constant(constant) => push_constant(lines, constant, depth),
            Member::Field(field) => push_field(lines, field, depth),
            Member::Method(method) => {
                push_method(lines, Some(&declaration.name), method, depth);
            }
            Member::EnumCase(case) => {
                enum_cases_seen += 1;

                let is_last = enum_cases_seen == enum_case_count;
                let has_members_after = members.len() > enum_case_count;

                push_enum_case(lines, case, depth, is_last, has_members_after);
            }
            Member::Declaration(nested) => push_declaration(lines, nested, depth),
        }

        // Pint separates every property and constant from the one before it.
        let keeps_one_liners_together = !lines.rules().follows_pint()
            && is_one_line_property_after_one_line_property(lines, first_line_of_member, depth);

        if is_property_run && !keeps_one_liners_together {
            lines.insert_blank(first_line_of_member);
        }

        previous = Some(member);
    }
}

/// Whether ruff keeps two `: ...` methods of a Python protocol (an interface declaration)
/// together; a class lists them with a blank line between.
fn is_stub_after_stub(
    declaration: &Declaration,
    previous: &Member,
    member: &Member,
    rules: &LanguageRules,
) -> bool {
    declaration.kind == DeclarationKind::Interface
        && matches!(rules.declaration_blocks, BlockSyntax::Colon)
        && matches!(
            (previous, member),
            (
                Member::Method(Method { body: None, .. }),
                Member::Method(Method { body: None, .. })
            )
        )
}

/// Whether Nette leaves the two constants or properties just printed together: the line before
/// the member and its first line both start with a word character, and its first line holds a
/// `;`. A doc comment, a value spanning lines or a closing bracket keeps the blank line.
fn is_one_line_property_after_one_line_property(
    lines: &Lines<'_>,
    first_line_of_member: usize,
    depth: usize,
) -> bool {
    let indentation = depth * lines.rules().indent_width;
    let written = |index: usize| {
        lines
            .line(index)
            .map(|line| line.chars().skip(indentation).collect::<String>())
    };
    let starts_with_word = |line: &str| {
        line.chars()
            .next()
            .is_some_and(|first| first.is_alphanumeric() || first == '_')
    };
    let previous = first_line_of_member
        .checked_sub(1)
        .and_then(written)
        .unwrap_or_default();
    let first = written(first_line_of_member).unwrap_or_default();

    starts_with_word(&previous) && starts_with_word(&first) && first.contains(';')
}

fn push_constant(lines: &mut Lines<'_>, constant: &Constant, depth: usize) {
    let rules = lines.rules();

    push_member_doc(lines, &constant.doc, depth);

    let mut words = modifier_words(constant.visibility, &[], rules);

    if !rules.constant_keyword.is_empty() {
        words.push(rules.constant_keyword.to_owned());
    }

    let name = match &constant.type_use {
        Some(type_use) => typed_name_without_sigil(&constant.name, type_use, rules),
        None => constant.name.clone(),
    };

    words.push(name);

    let assign = rules.operators.assign;
    let definition = format!("{} {assign} ", words.join(" "));

    if rules.language == CodeLanguage::Python && is_split_form(&constant.value) {
        push_split(lines, depth, &definition, &constant.value, rules.terminator);

        return;
    }

    // A PHP array decides its wrapping from the column its value starts at, not counting the
    // indentation of the member.
    let value = print_expression_at(&constant.value, rules, definition.len());

    lines.push(depth, &format!("{definition}{value}{}", rules.terminator));
}

fn push_field(lines: &mut Lines<'_>, field: &Field, depth: usize) {
    let rules = lines.rules();

    push_member_doc(lines, &field.doc, depth);
    push_attributes(lines, &field.attributes, depth);

    let mut words = modifier_words(field.visibility, &field.modifiers, rules);

    words.push(typed_name(&field.name, field.type_use.as_ref(), rules));

    let mut text = words.join(" ");

    if let Some(default) = &field.default
        && rules.language == CodeLanguage::Python
        && is_split_form(default)
    {
        let definition = format!("{text} {} ", rules.operators.assign);

        push_split(lines, depth, &definition, default, rules.terminator);

        return;
    }

    if let Some(default) = &field.default {
        let assign = rules.operators.assign;

        let _ = write!(text, " {assign} {}", print_expression(default, rules));
    }

    if rules.language == CodeLanguage::Python {
        let indent = depth * rules.indent_width;

        if let Some(split) = split_field_lines(field, &text, rules, indent) {
            let relative: Vec<String> = split
                .iter()
                .map(|line| line.chars().skip(indent).collect())
                .collect();

            lines.push(depth, &relative.join("\n"));

            return;
        }
    }

    lines.push(depth, &format!("{text}{}", rules.terminator));
}

/// A method of the declaration named `owner`, or a free function when `owner` is `None`.
fn push_method(lines: &mut Lines<'_>, owner: Option<&str>, method: &Method, depth: usize) {
    let rules = lines.rules();

    push_block_doc(lines, &method.doc, depth, ShortDocs::Block);
    push_attributes(lines, &method.attributes, depth);

    let header = method_header(owner, method, rules, depth);

    let Some(body) = &method.body else {
        let ending = match rules.declaration_blocks {
            BlockSyntax::Colon => ": ...",
            BlockSyntax::BracesOnNextLine | BlockSyntax::BracesOnSameLine => rules.terminator,
        };

        lines.push(depth, &format!("{header}{ending}"));

        return;
    };

    if rules.follows_pint() && body.is_empty() {
        lines.push(depth, &format!("{header} {{}}"));

        return;
    }

    open_block(lines, &header, rules.declaration_blocks, depth);

    if matches!(rules.doc_comment, DocCommentSyntax::Docstring) && !method.doc.is_empty() {
        push_docstring(lines, &method.doc, depth + 1);
    }

    // A Python docstring is a body of its own; any other empty body gets `pass` or nothing.
    let has_docstring =
        matches!(rules.doc_comment, DocCommentSyntax::Docstring) && !method.doc.is_empty();

    if !body.is_empty() || !has_docstring {
        push_statements(lines, body, depth + 1);
    }

    if !matches!(rules.declaration_blocks, BlockSyntax::Colon) {
        lines.push(depth, "}");
    }
}

fn method_header(
    owner: Option<&str>,
    method: &Method,
    rules: &LanguageRules,
    depth: usize,
) -> String {
    let mut words = modifier_words(method.visibility, &method.modifiers, rules);

    if method.modifiers.contains(&Modifier::Async) && rules.modifiers == ModifierSyntax::Unwritten {
        words.push("async".to_owned());
    }

    if let Some(keyword) = rules.methods.keyword {
        words.push(keyword.to_owned());
    }

    let is_constructor = owner == Some(method.name.as_str());

    if let ReturnPosition::BeforeName { void } = rules.types.return_position
        && !is_constructor
    {
        let returns = method
            .returns
            .as_ref()
            .map_or_else(|| void.to_owned(), |returns| print_type_use(returns, rules));

        words.push(returns);
    }

    let mut parameters: Vec<String> = Vec::new();
    let is_static = method.modifiers.contains(&Modifier::Static);

    if let (Some(receiver), false, true) = (rules.methods.receiver, is_static, owner.is_some()) {
        parameters.push(receiver.to_owned());
    }

    parameters.extend(
        method
            .parameters
            .iter()
            .map(|parameter| print_parameter(parameter, rules)),
    );

    let one_line = format!(
        "{} {}({})",
        words.join(" "),
        method.name,
        parameters.join(", ")
    );
    // Nette measures the signature with its return type.
    let return_suffix = match (rules.types.return_position, &method.returns) {
        (ReturnPosition::AfterParameters { separator }, Some(returns)) => {
            format!("{separator}{}", print_type_use(returns, rules))
        }
        _ => String::new(),
    };
    if matches!(rules.declaration_blocks, BlockSyntax::Colon) {
        let ending = if method.body.is_some() { ":" } else { ": ..." };
        let head = format!("{} {}", words.join(" "), method.name);

        return colon_header(&head, &parameters, &return_suffix, ending, rules, depth);
    }

    let mut header =
        if wraps_parameters(method, rules, &format!("{one_line}{return_suffix}"), depth) {
            format!(
                "{} {}({})",
                words.join(" "),
                method.name,
                wrapped_parameters(method, rules)
            )
        } else {
            one_line
        };

    header.push_str(&return_suffix);

    header
}

// A Python signature as ruff splits it: on one line when it fits with its ending, else the
// parameters hugged on one line between the brackets when that fits (never with a bare `*`),
// else one per line with a trailing comma.
fn colon_header(
    head: &str,
    parameters: &[String],
    return_suffix: &str,
    ending: &str,
    rules: &LanguageRules,
    depth: usize,
) -> String {
    const KEYWORD_ONLY_MARKER: &str = "*";

    let indent = " ".repeat(depth * rules.indent_width);
    let inner = " ".repeat(rules.indent_width);
    let joined = parameters.join(", ");
    let single = format!("{head}({joined}){return_suffix}");

    if fits(rules, &format!("{indent}{single}{ending}")) {
        return single;
    }

    let hugged = format!("{indent}{inner}{joined}");

    if fits(rules, &hugged)
        && !parameters
            .iter()
            .any(|parameter| parameter == KEYWORD_ONLY_MARKER)
    {
        return format!("{head}(\n{inner}{joined}\n){return_suffix}");
    }

    let mut text = format!("{head}(\n");

    for parameter in parameters {
        let _ = writeln!(text, "{inner}{parameter},");
    }

    format!("{text}){return_suffix}")
}

pub(crate) fn print_parameter(parameter: &Parameter, rules: &LanguageRules) -> String {
    let mut words = parameter_attributes(parameter, rules);

    words.push(parameter_declaration(parameter, rules));

    words.join(" ")
}

fn parameter_attributes(parameter: &Parameter, rules: &LanguageRules) -> Vec<String> {
    let syntax = rules.attributes;

    if syntax.grouped_on_parameters && !parameter.attributes.is_empty() {
        let bodies: Vec<String> = parameter
            .attributes
            .iter()
            .map(|attribute| attribute_body(attribute, rules))
            .collect();

        return vec![format!(
            "{}{}{}",
            syntax.open,
            bodies.join(", "),
            syntax.close
        )];
    }

    parameter
        .attributes
        .iter()
        .map(|attribute| attribute_text(attribute, rules))
        .collect()
}

// The parameter without its attributes: modifiers, typed name and default.
fn parameter_declaration(parameter: &Parameter, rules: &LanguageRules) -> String {
    let mut words = modifier_words(parameter.visibility, &parameter.modifiers, rules);

    words.push(typed_name(
        &parameter.name,
        parameter.type_use.as_ref(),
        rules,
    ));

    let mut text = words.join(" ");

    if let Some(default) = &parameter.default {
        let assign = rules.operators.assign;
        let default = print_expression(default, rules);
        let is_python_bare = parameter.type_use.is_none()
            && matches!(rules.types.position, TypePosition::AfterName { .. });

        if is_python_bare {
            let _ = write!(text, "{assign}{default}");
        } else {
            let _ = write!(text, " {assign} {default}");
        }
    }

    text
}

// A PHP parameter list wraps, one parameter per line, when a parameter is promoted or carries an
// attribute, and when the header does not fit the line.
fn wraps_parameters(method: &Method, rules: &LanguageRules, one_line: &str, depth: usize) -> bool {
    if !matches!(rules.declaration_blocks, BlockSyntax::BracesOnNextLine) {
        return false;
    }

    let has_promoted_or_attributed = method
        .parameters
        .iter()
        .any(|parameter| parameter.visibility.is_some() || !parameter.attributes.is_empty());

    if has_promoted_or_attributed {
        return true;
    }

    let indent = " ".repeat(depth * rules.indent_width);

    !method.parameters.is_empty() && !fits(rules, &format!("{indent}{one_line}"))
}

fn wrapped_parameters(method: &Method, rules: &LanguageRules) -> String {
    let indent = " ".repeat(rules.indent_width);
    let mut text = String::from("\n");

    for parameter in &method.parameters {
        for attribute in parameter_attributes(parameter, rules) {
            let _ = writeln!(text, "{indent}{attribute}");
        }

        let _ = writeln!(text, "{indent}{},", parameter_declaration(parameter, rules));
    }

    text
}

fn push_enum_case(
    lines: &mut Lines<'_>,
    case: &EnumCase,
    depth: usize,
    is_last: bool,
    has_members_after: bool,
) {
    let rules = lines.rules();

    push_member_doc(lines, &case.doc, depth);
    push_attributes(lines, &case.attributes, depth);

    let value = case
        .value
        .as_ref()
        .map(|value| print_expression(value, rules));
    let assign = rules.operators.assign;
    let text = match (rules.enum_cases, value) {
        (EnumCaseSyntax::Case { keyword }, Some(value)) => {
            format!(
                "{keyword} {} {assign} {value}{}",
                case.name, rules.terminator
            )
        }
        (EnumCaseSyntax::Case { keyword }, None) => {
            format!("{keyword} {}{}", case.name, rules.terminator)
        }
        (EnumCaseSyntax::Assignment, Some(value)) => format!("{} {assign} {value}", case.name),
        (EnumCaseSyntax::Assignment, None) => case.name.clone(),
        (EnumCaseSyntax::Constructor, value) => {
            let arguments = value.map(|value| format!("({value})")).unwrap_or_default();
            let separator = match (is_last, has_members_after) {
                (false, _) => ",",
                (true, true) => ";",
                (true, false) => "",
            };

            format!("{}{arguments}{separator}", case.name)
        }
    };

    lines.push(depth, &text);
}

/// `name` with its type where the language writes it, and the variable sigil.
fn typed_name(name: &str, type_use: Option<&TypeUse>, rules: &LanguageRules) -> String {
    let name = format!("{}{name}", rules.variable_sigil);

    match type_use {
        Some(type_use) => typed_name_without_sigil(&name, type_use, rules),
        None => name,
    }
}

fn typed_name_without_sigil(name: &str, type_use: &TypeUse, rules: &LanguageRules) -> String {
    let type_text = print_type_use(type_use, rules);

    match rules.types.position {
        TypePosition::BeforeName => format!("{type_text} {name}"),
        TypePosition::AfterName { separator } => format!("{name}{separator}{type_text}"),
    }
}

fn modifier_words(
    visibility: Option<Visibility>,
    modifiers: &[Modifier],
    rules: &LanguageRules,
) -> Vec<String> {
    if rules.modifiers == ModifierSyntax::Unwritten {
        return Vec::new();
    }

    let visibility = visibility.map(|visibility| match visibility {
        Visibility::Public => "public",
        Visibility::Protected => "protected",
        Visibility::Private => "private",
    });
    let word = |modifier: &Modifier| match modifier {
        Modifier::Final => "final",
        Modifier::Abstract => "abstract",
        Modifier::Readonly => "readonly",
        Modifier::Static => "static",
        Modifier::Async => "async",
        Modifier::Sealed => "sealed",
        Modifier::Transient => "transient",
    };
    // `final` and `abstract` come before the visibility, `static` and `readonly` after it.
    let (before, after): (Vec<&Modifier>, Vec<&Modifier>) = modifiers
        .iter()
        .partition(|modifier| matches!(modifier, Modifier::Final | Modifier::Abstract));

    before
        .into_iter()
        .map(word)
        .chain(visibility)
        .chain(after.into_iter().map(word))
        .map(str::to_owned)
        .collect()
}

fn push_attributes(lines: &mut Lines<'_>, attributes: &[Attribute], depth: usize) {
    let rules = lines.rules();

    for attribute in attributes {
        lines.push(depth, &declaration_attribute_text(attribute, rules));
    }
}

// A PHP attribute of a declaration wraps as Nette's dumper wraps arguments: two or more
// arguments go one per line, with a trailing comma, when they hold a newline or are longer than
// the line width (the name and the brackets are not counted).
fn declaration_attribute_text(attribute: &Attribute, rules: &LanguageRules) -> String {
    let one_line = print_arguments(&attribute.arguments, rules);
    let wraps = rules.language == CodeLanguage::Php
        && attribute.arguments.len() > 1
        && (one_line.contains('\n') || one_line.len() > rules.line_width);

    if !wraps {
        return attribute_text(attribute, rules);
    }

    let indentation = " ".repeat(rules.indent_width);
    let arguments: Vec<String> = attribute
        .arguments
        .iter()
        .map(|argument| {
            print_arguments(std::slice::from_ref(argument), rules)
                .replace('\n', &format!("\n{indentation}"))
        })
        .collect();
    let syntax = rules.attributes;

    format!(
        "{}{}(\n{indentation}{},\n){}",
        syntax.open,
        attribute.name,
        arguments.join(&format!(",\n{indentation}")),
        syntax.close
    )
}

pub(crate) fn attribute_text(attribute: &Attribute, rules: &LanguageRules) -> String {
    let syntax = rules.attributes;

    format!(
        "{}{}{}",
        syntax.open,
        attribute_body(attribute, rules),
        syntax.close
    )
}

// The name and the arguments, without the brackets.
fn attribute_body(attribute: &Attribute, rules: &LanguageRules) -> String {
    let arguments = if attribute.arguments.is_empty() {
        String::new()
    } else {
        format!("({})", print_arguments(&attribute.arguments, rules))
    };

    format!("{}{arguments}", attribute.name)
}

/// The doc of a constant, a field or an enum case.
fn push_member_doc(lines: &mut Lines<'_>, doc: &[String], depth: usize) {
    let short = match lines.rules().doc_comment {
        DocCommentSyntax::Block { short, .. } => short,
        DocCommentSyntax::Docstring => ShortDocs::Block,
    };

    push_block_doc(lines, doc, depth, short);
}

/// The one-line doc before a statement; a line comment where docs are docstrings.
fn push_statement_doc(lines: &mut Lines<'_>, text: &str, depth: usize) {
    let marker = lines.rules().line_comment;

    match lines.rules().doc_comment {
        DocCommentSyntax::Block { open, close, .. } => {
            lines.push(depth, &format!("{open} {text}{close}"));
        }
        DocCommentSyntax::Docstring => lines.push(depth, &format!("{marker} {text}")),
    }
}

/// A block doc before the documented item; a docstring language writes it in the body instead.
fn push_block_doc(lines: &mut Lines<'_>, doc: &[String], depth: usize, short: ShortDocs) {
    let DocCommentSyntax::Block {
        open,
        line_prefix,
        close,
        ..
    } = lines.rules().doc_comment
    else {
        return;
    };

    let pint_doc: Vec<String>;
    let doc = if lines.rules().follows_pint() {
        pint_doc = pint_doc_lines(doc);

        pint_doc.as_slice()
    } else {
        doc
    };

    if let ([only_line], ShortDocs::OneLine) = (doc, short) {
        lines.push(depth, &format!("{open} {only_line}{close}"));

        return;
    }

    if doc.is_empty() {
        return;
    }

    lines.push(depth, open);

    for line in doc {
        lines.push(depth, format!("{line_prefix}{line}").trim_end());
    }

    lines.push(depth, close);
}

/// A docstring: the lines joined inside triple double quotes, continuation lines at `depth`.
fn push_docstring(lines: &mut Lines<'_>, doc: &[String], depth: usize) {
    const TRIPLE_QUOTE: &str = "\"\"\"";

    let mut doc_lines = doc.iter();
    let first = doc_lines.next().map(String::as_str).unwrap_or_default();
    let rest: Vec<&String> = doc_lines.collect();

    if rest.is_empty() {
        lines.push(depth, &format!("{TRIPLE_QUOTE}{first}{TRIPLE_QUOTE}"));

        return;
    }

    lines.push(depth, &format!("{TRIPLE_QUOTE}{first}"));

    for line in rest {
        lines.push(depth, line);
    }

    lines.push(depth, TRIPLE_QUOTE);
}
