//! Java as the 1.x Spring Boot generator prints it through `JavaPoet`.

use seampact_target::{CodeLanguage, CodeStyle};

use crate::language_rules::{
    AttributeSyntax, BlockSyntax, DeclarationSyntax, DocCommentSyntax, EnumCaseSyntax, FileSyntax,
    GenericSyntax, ImportSyntax, Keywords, LanguageRules, ListSyntax, MethodSyntax, ModifierSyntax,
    NullableSyntax, Operators, ParentSyntax, ReturnPosition, ShortDocs, StringEscapes,
    TypePosition, TypeSyntax,
};

/// Java: 4 spaces (the 1.x `indent` default), `JavaPoet`'s 100-column limit, braces on the
/// header's line.
pub const JAVA: LanguageRules = LanguageRules {
    language: CodeLanguage::Java,
    indent_width: 4,
    line_width: 100,
    file: FileSyntax {
        opening: &[],
        namespace_keyword: Some("package"),
        namespace_separator: '.',
        extension: ".java",
    },
    declaration_gap: 1,
    declaration_blocks: BlockSyntax::BracesOnSameLine,
    control_blocks: BlockSyntax::BracesOnSameLine,
    terminator: ";",
    line_comment: "//",
    doc_comment: DocCommentSyntax::Block {
        open: "/**",
        line_prefix: " * ",
        close: " */",
        short: ShortDocs::Block,
    },
    string_escapes: StringEscapes::Java,
    keywords: Keywords {
        null: "null",
        true_literal: "true",
        false_literal: "false",
        this: "this",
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
        equal: "==",
        not_equal: "!=",
        is_null: "==",
        is_not_null: "!=",
        member: ".",
        static_member: ".",
        assign: "=",
    },
    variable_sigil: "",
    modifiers: ModifierSyntax::Keywords,
    attributes: AttributeSyntax {
        open: "@",
        close: "",
        grouped_on_parameters: false,
    },
    named_argument: " = ",
    types: TypeSyntax {
        nullable: NullableSyntax::Unwritten,
        generic: Some(GenericSyntax {
            open: "<",
            close: ">",
        }),
        position: TypePosition::BeforeName,
        return_position: ReturnPosition::BeforeName { void: "void" },
    },
    imports: ImportSyntax::JavaImport,
    declarations: DeclarationSyntax {
        class: "class",
        interface: "interface",
        record: "record",
        enumeration: "enum",
        parents: ParentSyntax::Keywords {
            extends: "extends",
            implements: "implements",
        },
        enum_backing: None,
    },
    methods: MethodSyntax {
        keyword: None,
        receiver: None,
    },
    enum_cases: EnumCaseSyntax::Constructor,
    lists: ListSyntax::Call("List.of"),
    constant_keyword: "static final",
    style: CodeStyle::Standard,
};
