//! The small pieces the symfony classes are written from: the `#[Exclude]` mark of a class the
//! bundle registers itself, private constants and the names of a class and its constants.

use seampact_code_model::{
    ArrayEntry, ArrayLayout, Attribute, Constant, Expression, Method, Modifier, PhpClassFile,
    Statement, TypeUse, Visibility, call_on, class_constant, doc_lines, method, variable,
};

const EXCLUDE_ATTRIBUTE: &str = "Symfony\\Component\\DependencyInjection\\Attribute\\Exclude";
const STRING_TYPE: &str = "string";

/// `#[Exclude]`: an app's resource import, such as the skeleton's `App\: resource: '../src/'`,
/// then skips the class, so its autowired definition never replaces the bundle's.
#[must_use]
pub fn exclude_attribute(file: &mut PhpClassFile) -> Attribute {
    Attribute {
        name: file.name(EXCLUDE_ATTRIBUTE),
        arguments: Vec::new(),
    }
}

/// A private constant `name` of `value`, with the doc lines of `doc` (none for an empty text).
pub(super) fn private_constant(name: &str, doc: &str, value: Expression) -> Constant {
    Constant {
        name: name.to_owned(),
        doc: if doc.is_empty() {
            Vec::new()
        } else {
            doc_lines(doc)
        },
        visibility: Some(Visibility::Private),
        type_use: None,
        value,
    }
}

/// `Name::class`, the name as `file` writes it.
#[must_use]
pub fn class_name_of(file: &mut PhpClassFile, class_name: &str) -> Expression {
    let written = file.name(class_name);

    class_constant(&written)
}

/// The `string` type.
#[must_use]
pub fn string_type() -> TypeUse {
    TypeUse::named(STRING_TYPE)
}

/// A static method, as its other modifiers say.
pub(super) fn made_static(mut method: Method) -> Method {
    method.modifiers.push(Modifier::Static);

    method
}

/// `$services->set(<id>, <class>::class)`, the calls of a bundle's `loadExtension` chain after it.
#[must_use]
pub fn service_set(id: Expression, class: Expression) -> Expression {
    call_on(variable("services"), "set", vec![id, class])
}

/// `target` with each of `calls` chained after it, in order.
#[must_use]
pub fn chained(target: Expression, calls: Vec<(&str, Vec<Expression>)>) -> Expression {
    calls.into_iter().fold(target, |chain, (name, arguments)| {
        call_on(chain, name, arguments)
    })
}

/// An array written on one line, as code writes it.
#[must_use]
pub fn inline(entries: Vec<ArrayEntry>) -> Expression {
    Expression::Array {
        layout: ArrayLayout::Inline,
        entries,
    }
}

/// A protected method of no parameter that returns `value`.
#[must_use]
pub fn protected_returning(name: &str, returns: TypeUse, value: Expression) -> Method {
    method(
        name,
        Visibility::Protected,
        Vec::new(),
        Vec::new(),
        Some(returns),
        Some(vec![Statement::Return(Some(value))]),
    )
}
