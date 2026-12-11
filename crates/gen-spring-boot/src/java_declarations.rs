//! The small shapes every Spring builder writes: a public type, an annotation, a method.

use seampact_code_model::{
    Argument, Attribute, Declaration, DeclarationKind, Expression, Method, Modifier, Statement,
    TypeUse, Visibility, class_declaration, java_classes, named_argument,
};

/// A public type of `kind` named `name`, with no member yet.
#[must_use]
pub fn public_declaration(kind: DeclarationKind, name: &str) -> Declaration {
    Declaration {
        kind,
        visibility: Some(Visibility::Public),
        ..class_declaration(name, Vec::new(), Vec::new())
    }
}

/// An annotation of the class written `name`, with `arguments`.
#[must_use]
pub fn annotation(name: &str, arguments: Vec<Argument>) -> Attribute {
    Attribute {
        name: name.to_owned(),
        arguments,
    }
}

/// `@Override`.
#[must_use]
pub fn override_annotation() -> Attribute {
    annotation(java_classes::OVERRIDE, Vec::new())
}

/// An annotation with one member `value`, written without its name.
#[must_use]
pub fn value_annotation(name: &str, value: Expression) -> Attribute {
    annotation(name, vec![Argument::positional(value)])
}

/// An annotation with a single member `member`, written with its name.
#[must_use]
pub fn member_annotation(name: &str, member: &str, value: Expression) -> Attribute {
    annotation(name, vec![named_argument(member, value)])
}

/// A method with a visibility, modifiers, a return type and a body, and nothing else yet.
#[must_use]
pub fn java_method(
    name: &str,
    visibility: Visibility,
    modifiers: Vec<Modifier>,
    returns: Option<TypeUse>,
    body: Option<Vec<Statement>>,
) -> Method {
    Method {
        visibility: Some(visibility),
        modifiers,
        returns,
        body,
        ..Method::new(name)
    }
}

/// `@Override public String <name>() { return "<text>"; }`.
#[must_use]
pub fn override_text_method(name: &str, text: &str) -> Method {
    let mut method = java_method(
        name,
        Visibility::Public,
        Vec::new(),
        Some(TypeUse::named(java_classes::STRING)),
        Some(vec![Statement::Return(Some(Expression::StringLiteral(
            text.to_owned(),
        )))]),
    );

    method.attributes = vec![override_annotation()];

    method
}
