//! Java declarations as `JavaPoet` writes them: its member order, its wrapped signatures and its
//! annotation forms.

use std::fmt::Write as _;

use crate::language_rules::{LanguageRules, ShortDocs};
use crate::printer::code::push_statements;
use crate::printer::lines::Lines;
use crate::printer::{attribute_text, push_block_doc};
use crate::printer::{print_arguments, print_expression, print_type_use};
use crate::tree::{
    Attribute, Constant, Declaration, DeclarationKind, EnumCase, Field, Member, Method, Modifier,
    Parameter, TypeUse, Visibility,
};

/// How many indent levels a wrapped line continues with (`JavaPoet` indents a wrap by two).
const CONTINUATION_LEVELS: usize = 2;

/// The word of an annotation type after the `@` of the language's attribute opening.
const ANNOTATION_TYPE_WORD: &str = "interface";

/// The modifier words in the order `JavaPoet` writes them, after the visibility.
const MODIFIER_WORDS: [(Modifier, &str); 6] = [
    (Modifier::Abstract, "abstract"),
    (Modifier::Static, "static"),
    (Modifier::Sealed, "sealed"),
    (Modifier::Final, "final"),
    (Modifier::Transient, "transient"),
    (Modifier::Readonly, "readonly"),
];

/// A piece of a signature `JavaPoet` may wrap before: the separator the wrap replaces and the
/// text up to the next wrapping point.
struct Segment {
    separator: &'static str,
    text: String,
}

/// The modifiers a Java interface or annotation type gives its members, which `JavaPoet` leaves
/// out when it writes them.
#[derive(Clone, Copy)]
struct ImplicitModifiers {
    visibility: Option<Visibility>,
    modifiers: &'static [Modifier],
}

impl ImplicitModifiers {
    const NONE: Self = Self {
        visibility: None,
        modifiers: &[],
    };

    fn of_method(owner_is_interface: bool) -> Self {
        if !owner_is_interface {
            return Self::NONE;
        }

        Self {
            visibility: Some(Visibility::Public),
            modifiers: &[Modifier::Abstract],
        }
    }

    fn of_nested_type(owner_is_interface: bool) -> Self {
        if !owner_is_interface {
            return Self::NONE;
        }

        Self {
            visibility: Some(Visibility::Public),
            modifiers: &[Modifier::Static],
        }
    }
}

/// The declaration `declaration` of Java, nested in a declaration of kind `parent` when it has
/// one.
pub(crate) fn push_java_declaration(
    lines: &mut Lines<'_>,
    declaration: &Declaration,
    depth: usize,
    parent: Option<&DeclarationKind>,
) {
    let rules = lines.rules();

    push_block_doc(lines, &declaration.doc, depth, ShortDocs::Block);
    push_annotations(lines, &declaration.attributes, depth);

    let mut words = modifier_words(
        declaration.visibility,
        &declaration.modifiers,
        ImplicitModifiers::of_nested_type(parent.is_some_and(is_interface_like)),
    );

    words.push(keyword_of(&declaration.kind, rules));
    words.push(declaration.name.clone());

    let head = words.join(" ");
    let tail = format!("{} {{", parents_text(declaration, rules));

    if declaration.kind == DeclarationKind::Record && !has_record_components(declaration) {
        lines.push(depth, &format!("{head}(){tail}"));
    } else if declaration.kind == DeclarationKind::Record {
        let components = record_components(declaration, rules);
        let segments = list_segments(&components, ")");

        lines.push(
            depth,
            &wrap_segments(&format!("{head}("), segments, &tail, depth, rules),
        );
    } else {
        lines.push(depth, &format!("{head}{tail}"));
    }

    push_members(lines, declaration, depth + 1);
    lines.push(depth, "}");
}

fn keyword_of(kind: &DeclarationKind, rules: &LanguageRules) -> String {
    let syntax = &rules.declarations;

    match kind {
        DeclarationKind::Class => syntax.class.to_owned(),
        DeclarationKind::Interface => syntax.interface.to_owned(),
        DeclarationKind::Record => syntax.record.to_owned(),
        DeclarationKind::Enum { .. } => syntax.enumeration.to_owned(),
        DeclarationKind::AnnotationType => {
            format!("{}{ANNOTATION_TYPE_WORD}", rules.attributes.open)
        }
    }
}

fn is_interface_like(kind: &DeclarationKind) -> bool {
    matches!(
        kind,
        DeclarationKind::Interface | DeclarationKind::AnnotationType
    )
}

/// ` extends A implements B, C permits D`; an interface lists all its parents after `extends`.
fn parents_text(declaration: &Declaration, rules: &LanguageRules) -> String {
    let type_list = |types: &[TypeUse]| {
        types
            .iter()
            .map(|type_use| print_type_use(type_use, rules))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut text = String::new();

    if is_interface_like(&declaration.kind) {
        let parents: Vec<TypeUse> = declaration
            .extends
            .iter()
            .chain(&declaration.implements)
            .cloned()
            .collect();

        if !parents.is_empty() {
            let _ = write!(text, " extends {}", type_list(&parents));
        }
    } else {
        if !declaration.extends.is_empty() {
            let _ = write!(text, " extends {}", type_list(&declaration.extends));
        }

        if !declaration.implements.is_empty() {
            let _ = write!(text, " implements {}", type_list(&declaration.implements));
        }
    }

    if !declaration.permits.is_empty() {
        let _ = write!(text, " permits {}", type_list(&declaration.permits));
    }

    text
}

fn has_record_components(declaration: &Declaration) -> bool {
    declaration
        .members
        .iter()
        .any(|member| matches!(member, Member::Field(_)))
}

/// The components of a record: its fields, each with its annotations before its type.
fn record_components(declaration: &Declaration, rules: &LanguageRules) -> Vec<String> {
    declaration
        .members
        .iter()
        .filter_map(|member| match member {
            Member::Field(field) => Some(field),
            _ => None,
        })
        .map(|field| {
            let annotated = field
                .type_use
                .clone()
                .map(|type_use| annotated_after(&field.attributes, type_use));

            typed_name(&field.name, annotated.as_ref(), rules)
        })
        .collect()
}

// The component's own annotations come before the ones its type carries, as `JavaPoet` writes a
// parameter's annotations before its type's.
fn annotated_after(attributes: &[Attribute], type_use: TypeUse) -> TypeUse {
    match type_use {
        TypeUse::Annotated {
            attributes: type_attributes,
            inner,
        } => TypeUse::Annotated {
            attributes: [attributes, type_attributes.as_slice()].concat(),
            inner,
        },
        plain => plain.annotated(attributes.to_vec()),
    }
}

fn typed_name(name: &str, type_use: Option<&TypeUse>, rules: &LanguageRules) -> String {
    match type_use {
        Some(type_use) => format!("{} {name}", print_type_use(type_use, rules)),
        None => name.to_owned(),
    }
}

fn modifier_words(
    visibility: Option<Visibility>,
    modifiers: &[Modifier],
    implicit: ImplicitModifiers,
) -> Vec<String> {
    let visibility_word = visibility
        .filter(|visibility| Some(*visibility) != implicit.visibility)
        .map(|visibility| match visibility {
            Visibility::Public => "public",
            Visibility::Protected => "protected",
            Visibility::Private => "private",
        });
    let modifier_words = MODIFIER_WORDS
        .iter()
        .filter(|(modifier, _)| {
            modifiers.contains(modifier) && !implicit.modifiers.contains(modifier)
        })
        .map(|(_, word)| *word);

    visibility_word
        .into_iter()
        .chain(modifier_words)
        .map(str::to_owned)
        .collect()
}

/// An annotation on its own line: one argument per line once any argument is named.
fn push_annotations(lines: &mut Lines<'_>, attributes: &[Attribute], depth: usize) {
    let rules = lines.rules();

    for attribute in attributes {
        lines.push(depth, &annotation_text(attribute, rules));
    }
}

fn annotation_text(attribute: &Attribute, rules: &LanguageRules) -> String {
    let has_named_argument = attribute
        .arguments
        .iter()
        .any(|argument| argument.name.is_some());

    if !has_named_argument {
        return attribute_text(attribute, rules);
    }

    let continuation = " ".repeat(CONTINUATION_LEVELS * rules.indent_width);
    let arguments: Vec<String> = attribute
        .arguments
        .iter()
        .map(|argument| print_arguments(std::slice::from_ref(argument), rules))
        .map(|text| text.replace('\n', &format!("\n{continuation}")))
        .collect();

    format!(
        "{}{}(\n{continuation}{}\n)",
        rules.attributes.open,
        attribute.name,
        arguments.join(&format!(",\n{continuation}"))
    )
}

/// The members in the order `JavaPoet` writes a type: enum constants, static fields, fields,
/// constructors, methods, nested types, one blank line between any two.
fn push_members(lines: &mut Lines<'_>, declaration: &Declaration, depth: usize) {
    let is_record = declaration.kind == DeclarationKind::Record;
    let mut members: Vec<&Member> = declaration
        .members
        .iter()
        .filter(|member| !(is_record && matches!(member, Member::Field(_))))
        .collect();

    members.sort_by_key(|member| member_rank(member, &declaration.name));

    let enum_case_count = members
        .iter()
        .filter(|member| matches!(member, Member::EnumCase(_)))
        .count();
    let owner_is_interface = is_interface_like(&declaration.kind);

    for (index, member) in members.iter().enumerate() {
        if index > 0 {
            lines.blank();
        }

        match member {
            Member::Constant(constant) => push_constant(lines, constant, depth),
            Member::Field(field) => push_field(lines, field, depth),
            Member::Method(method) => {
                push_method(lines, &declaration.name, method, owner_is_interface, depth);
            }
            Member::EnumCase(case) => {
                let is_last_case = index + 1 == enum_case_count;
                let has_members_after = members.len() > enum_case_count;

                push_enum_case(lines, case, depth, is_last_case, has_members_after);
            }
            Member::Declaration(nested) => {
                push_java_declaration(lines, nested, depth, Some(&declaration.kind));
            }
        }
    }
}

fn member_rank(member: &Member, owner_name: &str) -> u8 {
    match member {
        Member::EnumCase(_) => 0,
        Member::Constant(_) => 1,
        Member::Field(field) if field.modifiers.contains(&Modifier::Static) => 1,
        Member::Field(_) => 2,
        Member::Method(method) if method.name == owner_name => 3,
        Member::Method(_) => 4,
        Member::Declaration(_) => 5,
    }
}

fn push_constant(lines: &mut Lines<'_>, constant: &Constant, depth: usize) {
    let rules = lines.rules();

    push_block_doc(lines, &constant.doc, depth, ShortDocs::Block);

    let mut words = modifier_words(constant.visibility, &[], ImplicitModifiers::NONE);

    words.push(rules.constant_keyword.to_owned());
    words.push(typed_name(
        &constant.name,
        constant.type_use.as_ref(),
        rules,
    ));

    lines.push(
        depth,
        &format!(
            "{} {} {}{}",
            words.join(" "),
            rules.operators.assign,
            print_expression(&constant.value, rules),
            rules.terminator
        ),
    );
}

fn push_field(lines: &mut Lines<'_>, field: &Field, depth: usize) {
    let rules = lines.rules();

    push_block_doc(lines, &field.doc, depth, ShortDocs::Block);
    push_annotations(lines, &field.attributes, depth);

    let mut words = modifier_words(field.visibility, &field.modifiers, ImplicitModifiers::NONE);

    words.push(typed_name(&field.name, field.type_use.as_ref(), rules));

    let mut text = words.join(" ");

    if let Some(default) = &field.default {
        let _ = write!(
            text,
            " {} {}",
            rules.operators.assign,
            print_expression(default, rules)
        );
    }

    lines.push(depth, &format!("{text}{}", rules.terminator));
}

fn push_enum_case(
    lines: &mut Lines<'_>,
    case: &EnumCase,
    depth: usize,
    is_last_case: bool,
    has_members_after: bool,
) {
    let rules = lines.rules();

    push_block_doc(lines, &case.doc, depth, ShortDocs::Block);
    push_annotations(lines, &case.attributes, depth);

    let arguments = case
        .value
        .as_ref()
        .map(|value| format!("({})", print_expression(value, rules)))
        .unwrap_or_default();
    let ending = match (is_last_case, has_members_after) {
        (false, _) => ",",
        (true, true) => rules.terminator,
        (true, false) => "",
    };

    lines.push(depth, &format!("{}{arguments}{ending}", case.name));
}

fn push_method(
    lines: &mut Lines<'_>,
    owner_name: &str,
    method: &Method,
    owner_is_interface: bool,
    depth: usize,
) {
    let rules = lines.rules();

    push_block_doc(lines, &method.doc, depth, ShortDocs::Block);
    push_annotations(lines, &method.attributes, depth);

    let closing = if method.body.is_some() {
        " {"
    } else {
        rules.terminator
    };
    let header = method_header(
        owner_name,
        method,
        ImplicitModifiers::of_method(owner_is_interface),
        closing,
        depth,
        rules,
    );

    lines.push(depth, &header);

    let Some(body) = &method.body else {
        return;
    };

    push_statements(lines, body, depth + 1);
    lines.push(depth, "}");
}

/// The signature with its `closing` (` {` or `;`), wrapped where `JavaPoet` wraps it.
fn method_header(
    owner_name: &str,
    method: &Method,
    implicit: ImplicitModifiers,
    closing: &str,
    depth: usize,
    rules: &LanguageRules,
) -> String {
    let mut words = modifier_words(method.visibility, &method.modifiers, implicit);

    if method.name != owner_name {
        let returns = method.returns.as_ref().map_or_else(
            || "void".to_owned(),
            |returns| print_type_use(returns, rules),
        );

        words.push(returns);
    }

    let parameters: Vec<String> = method
        .parameters
        .iter()
        .map(|parameter| parameter_text(parameter, rules))
        .collect();
    let mut prefix = format!("{} {}(", words.join(" "), method.name)
        .trim_start()
        .to_owned();
    let mut segments = Vec::new();

    if parameters.is_empty() {
        prefix.push(')');
    } else {
        segments = list_segments(&parameters, ")");
    }

    if !method.throws.is_empty() {
        let exceptions: Vec<String> = method
            .throws
            .iter()
            .map(|exception| print_type_use(exception, rules))
            .collect();

        segments.push(Segment {
            separator: " ",
            text: "throws".to_owned(),
        });
        segments.extend(
            list_segments(&exceptions, "")
                .into_iter()
                .map(|segment| Segment {
                    separator: " ",
                    text: segment.text,
                }),
        );
    }

    let default_clause = method
        .default_value
        .as_ref()
        .map(|value| format!(" default {}", print_expression(value, rules)))
        .unwrap_or_default();
    let ending = format!("{default_clause}{closing}");

    wrap_segments(&prefix, segments, &ending, depth, rules)
}

fn parameter_text(parameter: &Parameter, rules: &LanguageRules) -> String {
    let mut words: Vec<String> = parameter
        .attributes
        .iter()
        .map(|attribute| attribute_text(attribute, rules))
        .collect();

    words.extend(modifier_words(
        None,
        &parameter.modifiers,
        ImplicitModifiers::NONE,
    ));
    words.push(typed_name(
        &parameter.name,
        parameter.type_use.as_ref(),
        rules,
    ));

    words.join(" ")
}

/// The items of a comma-separated list as segments: each item with its comma, the last one with
/// `closing`.
fn list_segments(items: &[String], closing: &str) -> Vec<Segment> {
    let last_index = items.len().saturating_sub(1);

    items
        .iter()
        .enumerate()
        .map(|(index, item)| Segment {
            separator: if index == 0 { "" } else { " " },
            text: if index == last_index {
                format!("{item}{closing}")
            } else {
                format!("{item},")
            },
        })
        .collect()
}

/// `prefix` followed by `segments` and `ending`, a segment starting a new line, indented by two
/// levels, when it would not end within the line width: `JavaPoet`'s wrapping, which weighs each
/// segment alone, the last one with the `ending` the signature closes with.
fn wrap_segments(
    prefix: &str,
    mut segments: Vec<Segment>,
    ending: &str,
    depth: usize,
    rules: &LanguageRules,
) -> String {
    let base_column = depth * rules.indent_width;
    let continuation = " ".repeat(CONTINUATION_LEVELS * rules.indent_width);
    let mut text = prefix.to_owned();
    let mut column = base_column + prefix.chars().count();

    let Some(last) = segments.last_mut() else {
        text.push_str(ending);

        return text;
    };

    last.text.push_str(ending);

    for segment in &segments {
        let width = segment.text.chars().count();
        let separator_width = segment.separator.chars().count();
        let overflows = column + separator_width + width > rules.line_width;

        if overflows {
            text.push('\n');
            text.push_str(&continuation);

            column = base_column + continuation.chars().count();
        } else {
            text.push_str(segment.separator);

            column += separator_width;
        }

        text.push_str(&segment.text);

        column += width;
    }

    text
}
