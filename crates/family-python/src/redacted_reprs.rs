//! The marker that prints `[redacted]` in place of a sensitive value, and the `__repr__` and
//! `__rich_repr__` of a generated dataclass that print its sensitive members through it.

use seampact_code_model::{
    Declaration, Expression, InterpolatedPart, Member, Method, Statement, TypeUse,
};

use crate::class_parts::{class_declaration, method};

/// The marker class of a module.
pub(crate) const REDACTED_CLASS: &str = "_Redacted";

const REDACTED: &str = "[redacted]";

/// The module-level marker class; a module declares it once, before its first use.
pub(crate) fn redacted_marker_class() -> Declaration {
    let repr = method(
        "__repr__",
        Vec::new(),
        TypeUse::named("str"),
        Some(vec![Statement::Return(Some(Expression::StringLiteral(
            REDACTED.to_owned(),
        )))]),
    );

    class_declaration(
        REDACTED_CLASS,
        "Stands for a sensitive value in a `repr`.".to_owned(),
        Vec::new(),
        Vec::new(),
        vec![Member::Method(repr)],
    )
}

/// The `__repr__` and `__rich_repr__` of the dataclass `class_name`: its `members` in order, each
/// one in `redacted` printed `[redacted]`, the others by their own `repr`; `abc_alias` is the
/// alias `collections.abc` is imported under.
pub(crate) fn redacted_reprs(
    class_name: &str,
    members: &[&str],
    redacted: &[&str],
    abc_alias: &str,
) -> Vec<Member> {
    let this_member = |member: &str| Expression::Member {
        target: Box::new(Expression::This),
        name: member.to_owned(),
    };
    let mut parts = vec![InterpolatedPart::Text(format!("{class_name}("))];

    for (position, member) in members.iter().enumerate() {
        let separator = if position == 0 { "" } else { ", " };

        parts.push(InterpolatedPart::Text(format!("{separator}{member}=")));
        parts.push(if redacted.contains(member) {
            InterpolatedPart::Text(REDACTED.to_owned())
        } else {
            InterpolatedPart::Repr(this_member(member))
        });
    }

    parts.push(InterpolatedPart::Text(")".to_owned()));

    // A text with nothing to substitute is an ordinary string, not an f-string.
    let shown = members.iter().any(|member| !redacted.contains(member));
    let returned = if shown {
        Expression::Interpolated(parts)
    } else {
        Expression::StringLiteral(
            members.iter().enumerate().fold(
                format!("{class_name}("),
                |text, (position, member)| {
                    let separator = if position == 0 { "" } else { ", " };

                    format!("{text}{separator}{member}={REDACTED}")
                },
            ) + ")",
        )
    };
    let yields: Vec<Statement> = members
        .iter()
        .map(|member| {
            Statement::Yield(vec![
                Expression::StringLiteral((*member).to_owned()),
                if redacted.contains(member) {
                    Expression::Call {
                        callee: Box::new(Expression::Name(REDACTED_CLASS.to_owned())),
                        arguments: Vec::new(),
                    }
                } else {
                    this_member(member)
                },
            ])
        })
        .collect();

    vec![
        Member::Method(method(
            "__repr__",
            Vec::new(),
            TypeUse::named("str"),
            Some(vec![Statement::Return(Some(returned))]),
        )),
        Member::Method(rich_repr(abc_alias, yields)),
    ]
}

fn rich_repr(abc_alias: &str, yields: Vec<Statement>) -> Method {
    method(
        "__rich_repr__",
        Vec::new(),
        TypeUse::Named {
            name: format!("{abc_alias}.Iterator"),
            arguments: vec![TypeUse::Named {
                name: "tuple".to_owned(),
                arguments: vec![TypeUse::named("str"), TypeUse::named("object")],
            }],
        },
        Some(yields),
    )
}
