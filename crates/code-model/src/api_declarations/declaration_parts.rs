//! The pieces every declaration of the builder is made of: the final readonly class, the promoted
//! constructor with its `PHPDoc` lines, the accessors, and the redaction of sensitive members
//! (ADR 0023 "Redaction"; `PhpTypes.php` `promote`, `RedactedMembers.php` `redact`).

use seampact_plan::server_forms::REDACTED;

use crate::languages::php_param_doc_line;
use crate::tree::{
    Argument, Attribute, Constant, Declaration, DeclarationKind, Expression, Member, Method,
    Modifier, Parameter, Statement, TypeUse, Visibility,
};
use crate::type_mapping::TypeMapping;

const REDACTED_CONSTANT: &str = "REDACTED";
const SENSITIVE_PARAMETER: &str = "\\SensitiveParameter";
const DEBUG_INFO_METHOD: &str = "__debugInfo";
const DEBUG_INFO_DOC: &str =
    "@return array<string, mixed> each sensitive member redacted, so a dump never shows it";
const CONSTRUCTOR: &str = "__construct";
const ARRAY_TYPE: &str = "array";
const MIXED_TYPE: &str = "mixed";
const SELF_CLASS: &str = "self";

/// A promoted constructor under construction: its parameters and the `@param` lines the native
/// types leave to the `PHPDoc`.
#[derive(Debug, Default)]
pub(crate) struct Constructor {
    pub(crate) parameters: Vec<Parameter>,
    doc: Vec<String>,
}

impl Constructor {
    /// Promotes `name` with `type_use` as a public member, with its `@param` line when the type
    /// says more in the `PHPDoc` than natively.
    pub(crate) fn promote(&mut self, name: &str, type_use: TypeUse, types: &TypeMapping) {
        self.promote_with(name, type_use, types, |_| {});
    }

    /// [`Constructor::promote`], the parameter adjusted by `adjust` (a private member, a
    /// default, a modifier) before it is added.
    pub(crate) fn promote_with(
        &mut self,
        name: &str,
        type_use: TypeUse,
        types: &TypeMapping,
        adjust: impl FnOnce(&mut Parameter),
    ) {
        if let Some(line) = php_param_doc_line(name, &type_use, types) {
            self.doc.push(line);
        }

        let mut parameter = Parameter {
            name: name.to_owned(),
            attributes: Vec::new(),
            visibility: Some(Visibility::Public),
            modifiers: Vec::new(),
            type_use: Some(type_use),
            default: None,
        };

        adjust(&mut parameter);
        self.parameters.push(parameter);
    }

    /// The constructor method, its body `body`.
    pub(crate) fn into_method(self, visibility: Visibility, body: Vec<Statement>) -> Method {
        Method {
            throws: Vec::new(),
            default_value: None,
            name: CONSTRUCTOR.to_owned(),
            doc: self.doc,
            attributes: Vec::new(),
            visibility: Some(visibility),
            modifiers: Vec::new(),
            parameters: self.parameters,
            returns: None,
            body: Some(body),
        }
    }
}

/// The lines of a doc comment text.
pub fn doc_lines(text: &str) -> Vec<String> {
    text.split('\n').map(str::to_owned).collect()
}

/// A class with nothing but its name, to build over.
pub(crate) fn bare_declaration(name: &str) -> Declaration {
    class_declaration(name, Vec::new(), Vec::new())
}

/// A class with the doc `doc` and no member yet, `final` and `readonly` as the value types are.
pub(crate) fn final_readonly_class(name: &str, doc: Vec<String>) -> Declaration {
    class_declaration(name, doc, vec![Modifier::Final, Modifier::Readonly])
}

/// A class with the doc `doc` and no member yet.
#[must_use]
pub fn class_declaration(name: &str, doc: Vec<String>, modifiers: Vec<Modifier>) -> Declaration {
    Declaration {
        permits: Vec::new(),
        kind: DeclarationKind::Class,
        name: name.to_owned(),
        doc,
        attributes: Vec::new(),
        visibility: None,
        modifiers,
        extends: Vec::new(),
        implements: Vec::new(),
        members: Vec::new(),
    }
}

/// An interface with the doc `doc` and no member yet.
#[must_use]
pub fn interface_declaration(name: &str, doc: Vec<String>) -> Declaration {
    Declaration {
        permits: Vec::new(),
        kind: DeclarationKind::Interface,
        ..class_declaration(name, doc, Vec::new())
    }
}

/// A public method with no parameter.
#[must_use]
pub fn public_method(
    name: &str,
    doc: Vec<String>,
    returns: Option<TypeUse>,
    body: Option<Vec<Statement>>,
) -> Method {
    Method {
        throws: Vec::new(),
        default_value: None,
        name: name.to_owned(),
        doc,
        attributes: Vec::new(),
        visibility: Some(Visibility::Public),
        modifiers: Vec::new(),
        parameters: Vec::new(),
        returns,
        body,
    }
}

/// A method `name` of `visibility`, with its doc lines, parameters, return type and body.
#[must_use]
pub fn method(
    name: &str,
    visibility: Visibility,
    doc: Vec<String>,
    parameters: Vec<Parameter>,
    returns: Option<TypeUse>,
    body: Option<Vec<Statement>>,
) -> Method {
    Method {
        throws: Vec::new(),
        default_value: None,
        name: name.to_owned(),
        doc,
        attributes: Vec::new(),
        visibility: Some(visibility),
        modifiers: Vec::new(),
        parameters,
        returns,
        body,
    }
}

/// A parameter `name` of `type_use`, promoted by nothing and given no default.
#[must_use]
pub fn parameter(name: &str, type_use: Option<TypeUse>) -> Parameter {
    Parameter {
        name: name.to_owned(),
        attributes: Vec::new(),
        visibility: None,
        modifiers: Vec::new(),
        type_use,
        default: None,
    }
}

/// The accessor `name()` of the member of that name: `return $this->name;`.
pub(crate) fn accessor_method(name: &str, doc: Vec<String>, returns: TypeUse) -> Method {
    public_method(
        name,
        doc,
        Some(returns),
        Some(vec![Statement::Return(Some(this_member(name)))]),
    )
}

/// `$this->name`.
#[must_use]
pub fn this_member(name: &str) -> Expression {
    Expression::Member {
        target: Box::new(Expression::This),
        name: name.to_owned(),
    }
}

/// `self::name`.
#[must_use]
pub fn self_constant(name: &str) -> Expression {
    Expression::StaticMember {
        class: SELF_CLASS.to_owned(),
        name: name.to_owned(),
    }
}

/// A public constant `name` of `value`, with the doc lines `doc`.
#[must_use]
pub fn public_constant(name: &str, doc: Vec<String>, value: Expression) -> Constant {
    Constant {
        name: name.to_owned(),
        doc,
        visibility: Some(Visibility::Public),
        type_use: None,
        value,
    }
}

/// A private constant `REDACTED`, what a dump of a sensitive value shows.
pub(crate) fn redacted_constant() -> Constant {
    Constant {
        name: REDACTED_CONSTANT.to_owned(),
        doc: Vec::new(),
        visibility: Some(Visibility::Private),
        type_use: None,
        value: Expression::StringLiteral(REDACTED.to_owned()),
    }
}

/// `$this->name === null ? null : self::REDACTED`, a value an absent member leaves visible as
/// null.
pub(crate) fn redacted_unless_null(name: &str) -> Expression {
    Expression::Conditional {
        condition: Box::new(Expression::IsNull(Box::new(this_member(name)))),
        then: Box::new(Expression::Null),
        otherwise: Box::new(self_constant(REDACTED_CONSTANT)),
    }
}

/// The redaction of a class that holds the sensitive members `sensitive` among `parameters`: the
/// constructor parameters marked `#[\SensitiveParameter]`, so a stack trace omits them, and the
/// constant and `__debugInfo()` that print them as `[redacted]`. `None` when nothing is
/// sensitive.
pub(crate) fn redaction(
    parameters: &mut [Parameter],
    sensitive: &[String],
) -> Option<(Constant, Method)> {
    if sensitive.is_empty() {
        return None;
    }

    let mut entries = Vec::with_capacity(parameters.len());

    for parameter in parameters.iter_mut() {
        let value = if sensitive.contains(&parameter.name) {
            parameter.attributes.push(Attribute {
                name: SENSITIVE_PARAMETER.to_owned(),
                arguments: Vec::new(),
            });

            // An absent value stays visible as null; only a present one is hidden.
            if may_be_null(parameter) {
                redacted_unless_null(&parameter.name)
            } else {
                self_constant(REDACTED_CONSTANT)
            }
        } else {
            this_member(&parameter.name)
        };

        entries.push((Expression::StringLiteral(parameter.name.clone()), value));
    }

    let method = debug_info_method(DEBUG_INFO_DOC, entries);

    Some((redacted_constant(), method))
}

/// `__debugInfo(): array` returning `entries`, written with the doc line `doc`.
pub(crate) fn debug_info_method(doc: &str, entries: Vec<(Expression, Expression)>) -> Method {
    let returned = if entries.is_empty() {
        Expression::List(Vec::new())
    } else {
        Expression::Map(entries)
    };

    public_method(
        DEBUG_INFO_METHOD,
        vec![doc.to_owned()],
        Some(TypeUse::named(ARRAY_TYPE)),
        Some(vec![Statement::Return(Some(returned))]),
    )
}

fn may_be_null(parameter: &Parameter) -> bool {
    match &parameter.type_use {
        Some(TypeUse::Nullable(_)) => true,
        Some(TypeUse::Named { name, .. }) => name == MIXED_TYPE,
        Some(TypeUse::Annotated { .. } | TypeUse::WithMetadata { .. }) | None => false,
    }
}

/// A named argument-free call argument list of positional values.
pub fn positional(values: Vec<Expression>) -> Vec<Argument> {
    values.into_iter().map(Argument::positional).collect()
}

/// The members `constants`, then `methods`, in the order Nette prints them.
pub fn class_members(constants: Vec<Constant>, methods: Vec<Method>) -> Vec<Member> {
    constants
        .into_iter()
        .map(Member::Constant)
        .chain(methods.into_iter().map(Member::Method))
        .collect()
}
