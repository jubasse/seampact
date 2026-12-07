//! A PHP method signature wraps its parameters when the signature, return type included, is
//! wider than the 120 columns Nette wraps at.

use seampact_code_model::{
    Declaration, Item, Member, PHP, SourceFile, TypeUse, Visibility, class_declaration, method,
    parameter, print_source_file,
};

// "    public function f(string $<name>): int" is 36 columns and the name.
const COLUMNS_BEFORE_NAME: usize = 36;
const WRAP_WIDTH: usize = 120;

fn printed_method_with_header_width(width: usize) -> String {
    let name = "p".repeat(width - COLUMNS_BEFORE_NAME);
    let mut class: Declaration = class_declaration("A", Vec::new(), Vec::new());

    class.members.push(Member::Method(method(
        "f",
        Visibility::Public,
        Vec::new(),
        vec![parameter(&name, Some(TypeUse::named("string")))],
        Some(TypeUse::named("int")),
        None,
    )));

    print_source_file(
        &SourceFile {
            namespace: None,
            doc: Vec::new(),
            import_groups: Vec::new(),
            items: vec![Item::Declaration(class)],
        },
        &PHP,
    )
}

#[test]
fn a_signature_of_the_wrap_width_with_its_return_type_stays_on_one_line() {
    let printed = printed_method_with_header_width(WRAP_WIDTH);

    assert!(printed.contains("): int;"), "{printed}");
}

#[test]
fn a_signature_one_column_wider_than_the_wrap_width_with_its_return_type_wraps() {
    let printed = printed_method_with_header_width(WRAP_WIDTH + 1);

    assert!(printed.contains("\n    ): int;"), "{printed}");
}
