//! Python as the 1.x `printer.py` writes it for ruff: 4 spaces within 120 columns.

use seampact_target::{CodeLanguage, CodeStyle};

use crate::language_rules::{
    AttributeSyntax, BlockSyntax, DeclarationSyntax, DocCommentSyntax, EnumCaseSyntax, FileSyntax,
    ImportSyntax, Keywords, LanguageRules, ListSyntax, MethodSyntax, ModifierSyntax,
    NullableSyntax, Operators, ParentSyntax, ReturnPosition, StringEscapes, TypePosition,
    TypeSyntax,
};

/// Python: 4 spaces, 120 columns (`LINE_LENGTH` of `printer.py`), two blank lines between
/// top-level blocks.
pub const PYTHON: LanguageRules = LanguageRules {
    language: CodeLanguage::Python,
    indent_width: 4,
    line_width: 120,
    file: FileSyntax {
        opening: &[],
        namespace_keyword: None,
        namespace_separator: '.',
        extension: ".py",
    },
    declaration_gap: 2,
    declaration_blocks: BlockSyntax::Colon,
    control_blocks: BlockSyntax::Colon,
    terminator: "",
    line_comment: "#",
    doc_comment: DocCommentSyntax::Docstring,
    string_escapes: StringEscapes::Python,
    keywords: Keywords {
        null: "None",
        true_literal: "True",
        false_literal: "False",
        this: "self",
        new: None,
        throw: "raise",
        return_keyword: "return",
        if_keyword: "if",
        else_keyword: "else",
        empty_body: Some("pass"),
    },
    operators: Operators {
        and: "and",
        or: "or",
        not: "not ",
        equal: "==",
        not_equal: "!=",
        is_null: "is",
        is_not_null: "is not",
        member: ".",
        static_member: ".",
        assign: "=",
    },
    variable_sigil: "",
    modifiers: ModifierSyntax::Unwritten,
    attributes: AttributeSyntax {
        open: "@",
        close: "",
        grouped_on_parameters: false,
    },
    named_argument: "=",
    types: TypeSyntax {
        nullable: NullableSyntax::Suffix(" | None"),
        generic: Some(crate::language_rules::GenericSyntax {
            open: "[",
            close: "]",
        }),
        position: TypePosition::AfterName { separator: ": " },
        return_position: ReturnPosition::AfterParameters { separator: " -> " },
    },
    imports: ImportSyntax::PythonImport,
    declarations: DeclarationSyntax {
        class: "class",
        interface: "class",
        record: "class",
        enumeration: "class",
        parents: ParentSyntax::Bases,
        enum_backing: None,
    },
    methods: MethodSyntax {
        keyword: Some("def"),
        receiver: Some("self"),
    },
    enum_cases: EnumCaseSyntax::Assignment,
    lists: ListSyntax::Brackets,
    constant_keyword: "",
    style: CodeStyle::Standard,
};
