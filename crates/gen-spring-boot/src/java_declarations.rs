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
        name: name.to_owned(),
        doc: Vec::new(),
        attributes: Vec::new(),
        visibility: Some(visibility),
        modifiers,
        parameters: Vec::new(),
        returns,
        throws: Vec::new(),
        default_value: None,
        body,
    }
}
