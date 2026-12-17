//! PHP as the 1.x generators print it through Nette's `PsrPrinter`.

use seampact_target::{CodeLanguage, CodeStyle};

use crate::language_rules::{
    AttributeSyntax, BlockSyntax, DeclarationSyntax, DocCommentSyntax, EnumCaseSyntax, FileSyntax,
    ImportSyntax, Keywords, LanguageRules, ListSyntax, MethodSyntax, ModifierSyntax,
    NullableSyntax, Operators, ParentSyntax, ReturnPosition, ShortDocs, StringEscapes,
    TypePosition, TypeSyntax,
};
use crate::type_mapping::TypeMapping;

/// PHP: 4 spaces (the 1.x `indent` default), Nette's 120-column wrap length, PSR-12 braces.
pub const PHP: LanguageRules = LanguageRules {
    language: CodeLanguage::Php,
    indent_width: 4,
    line_width: 120,
    file: FileSyntax {
        opening: &["<?php", "declare(strict_types=1);"],
        namespace_keyword: Some("namespace"),
        namespace_separator: '\\',
        extension: ".php",
    },
    declaration_gap: 1,
    declaration_blocks: BlockSyntax::BracesOnNextLine,
    control_blocks: BlockSyntax::BracesOnSameLine,
    terminator: ";",
    line_comment: "//",
    doc_comment: DocCommentSyntax::Block {
        open: "/**",
        line_prefix: " * ",
        close: " */",
        short: ShortDocs::OneLine,
    },
    string_escapes: StringEscapes::Php,
    keywords: Keywords {
        null: "null",
        true_literal: "true",
        false_literal: "false",
        this: "$this",
        new: Some("new"),
        throw: "throw",
        return_keyword: "return",
        if_keyword: "if",
        else_keyword: "else",
        empty_body: None,
    },
    operators: Operators {
        and: "&&",
        or: "||",
        not: "!",
        equal: "===",
        not_equal: "!==",
        is_null: "===",
        is_not_null: "!==",
        member: "->",
        static_member: "::",
        assign: "=",
    },
    variable_sigil: "$",
    modifiers: ModifierSyntax::Keywords,
    attributes: AttributeSyntax {
        open: "#[",
        close: "]",
        grouped_on_parameters: true,
    },
    named_argument: ": ",
    types: TypeSyntax {
        nullable: NullableSyntax::Prefix("?"),
        generic: None,
        position: TypePosition::BeforeName,
        return_position: ReturnPosition::AfterParameters { separator: ": " },
    },
    imports: ImportSyntax::PhpUse,
    declarations: DeclarationSyntax {
        class: "class",
        interface: "interface",
        record: "class",
        enumeration: "enum",
        parents: ParentSyntax::Keywords {
            extends: "extends",
            implements: "implements",
        },
        enum_backing: Some(": "),
    },
    methods: MethodSyntax {
        keyword: Some("function"),
        receiver: None,
    },
    enum_cases: EnumCaseSyntax::Case { keyword: "case" },
    lists: ListSyntax::Brackets,
    constant_keyword: "const",
    style: CodeStyle::Standard,
};

/// PHP laid out as Laravel Pint's default `laravel` preset leaves it, for the Laravel target.
pub const PHP_LARAVEL: LanguageRules = PHP.with_style(CodeStyle::LaravelPint);

/// The PHP types of the IR's type uses (`PhpTypes.php`): `array` for a list, with a `list<T>`
/// `PHPDoc`, and for a map, which no PHP target writes yet.
pub const PHP_TYPES: TypeMapping = TypeMapping {
    string: "string",
    integer: "int",
    number: "float",
    boolean: "bool",
    formats: &[("date-time", "DateTimeImmutable")],
    list: "array",
    map: "array",
    opaque: "mixed",
};
