//! The PHP printer under the Pint style: each rule of Laravel Pint's default preset prints the
//! Pint form, and the default style prints the layout the other PHP targets keep.

use seampact_code_model::{
    Constant, Declaration, DeclarationKind, Expression, Item, Member, Method, PHP, PHP_LARAVEL,
    SourceFile, Statement, Visibility, print_source_file, print_statements,
};

fn file_of(declaration: Declaration) -> SourceFile {
    SourceFile {
        namespace: Some("App".to_owned()),
        doc: Vec::new(),
        import_groups: Vec::new(),
        items: vec![Item::Declaration(declaration)],
    }
}

fn constant(name: &str, value: i64) -> Member {
    Member::Constant(Constant {
        name: name.to_owned(),
        doc: Vec::new(),
        visibility: Some(Visibility::Public),
        type_use: None,
        value: Expression::Integer(value),
    })
}

#[test]
fn an_empty_declaration_prints_its_braces_on_its_header_line_in_the_pint_style() {
    let file = file_of(Declaration::new(DeclarationKind::Interface, "Marker"));

    assert!(
        print_source_file(&file, &PHP_LARAVEL).ends_with("\ninterface Marker {}\n"),
        "pint style"
    );
    assert!(
        print_source_file(&file, &PHP).ends_with("\ninterface Marker\n{\n}\n"),
        "default style"
    );
}

#[test]
fn an_empty_method_body_prints_in_one_line_in_the_pint_style() {
    let method = Method {
        visibility: Some(Visibility::Public),
        body: Some(Vec::new()),
        ..Method::new("__construct")
    };
    let file = file_of(Declaration {
        members: vec![Member::Method(method)],
        ..Declaration::new(DeclarationKind::Class, "Thing")
    });

    assert!(
        print_source_file(&file, &PHP_LARAVEL).contains("    public function __construct() {}\n"),
        "pint style"
    );
    assert!(
        print_source_file(&file, &PHP)
            .contains("    public function __construct()\n    {\n    }\n"),
        "default style"
    );
}

#[test]
fn every_constant_is_separated_by_a_blank_line_in_the_pint_style() {
    let file = file_of(Declaration {
        members: vec![constant("FIRST", 1), constant("SECOND", 2)],
        ..Declaration::new(DeclarationKind::Class, "Thing")
    });

    assert!(
        print_source_file(&file, &PHP_LARAVEL)
            .contains("    public const FIRST = 1;\n\n    public const SECOND = 2;\n"),
        "pint style"
    );
    assert!(
        print_source_file(&file, &PHP)
            .contains("    public const FIRST = 1;\n    public const SECOND = 2;\n"),
        "default style"
    );
}

#[test]
fn a_concatenation_drops_the_spaces_around_its_dot_in_the_pint_style() {
    let statements = vec![Statement::Return(Some(Expression::Concat(vec![
        Expression::StringLiteral("a".to_owned()),
        Expression::Variable("b".to_owned()),
    ])))];

    assert_eq!(
        print_statements(&statements, 0, &PHP_LARAVEL),
        "return 'a'.$b;\n"
    );
    assert_eq!(print_statements(&statements, 0, &PHP), "return 'a' . $b;\n");
}

#[test]
fn a_new_without_arguments_drops_its_parentheses_in_the_pint_style() {
    let statements = vec![Statement::Return(Some(Expression::New {
        class: "self".to_owned(),
        arguments: Vec::new(),
    }))];

    assert_eq!(
        print_statements(&statements, 0, &PHP_LARAVEL),
        "return new self;\n"
    );
    assert_eq!(
        print_statements(&statements, 0, &PHP),
        "return new self();\n"
    );
}

#[test]
fn a_method_doc_is_aligned_and_separated_in_the_pint_style() {
    let method = Method {
        visibility: Some(Visibility::Public),
        doc: vec![
            "Operation 'a'.".to_owned(),
            "@param Request $request".to_owned(),
            "@throws AError".to_owned(),
        ],
        body: Some(Vec::new()),
        ..Method::new("handle")
    };
    let file = file_of(Declaration {
        members: vec![Member::Method(method)],
        ..Declaration::new(DeclarationKind::Class, "Thing")
    });
    let pint = "     * Operation 'a'.\n     *\n     * @param  Request  $request\n     *\n     * @throws AError\n";
    let standard = "     * Operation 'a'.\n     * @param Request $request\n     * @throws AError\n";

    assert!(
        print_source_file(&file, &PHP_LARAVEL).contains(pint),
        "pint style"
    );
    assert!(
        print_source_file(&file, &PHP).contains(standard),
        "default style"
    );
}

#[test]
fn the_pint_style_changes_nothing_but_the_style_of_the_rules() {
    assert_eq!(PHP_LARAVEL.language, PHP.language);
    assert_eq!(PHP_LARAVEL.indent_width, PHP.indent_width);
    assert!(PHP_LARAVEL.follows_pint());
    assert!(!PHP.follows_pint());
}
