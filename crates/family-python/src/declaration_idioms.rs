//! How Python declares what the operation types hold: frozen dataclasses under the `dataclasses`
//! module imported as `_dataclasses`.

use seampact_code_model::{Argument, Attribute, Expression};

/// The decorator of a generated dataclass, as it is written once `dataclasses` is imported under
/// its private alias.
const DATACLASS_DECORATOR: &str = "_dataclasses.dataclass";

/// A frozen dataclass with slots.
#[must_use]
pub fn frozen_dataclass() -> Attribute {
    dataclass_with(&["frozen", "slots"])
}

/// A frozen dataclass with slots whose fields are keyword-only.
#[must_use]
pub fn frozen_keyword_dataclass() -> Attribute {
    dataclass_with(&["frozen", "slots", "kw_only"])
}

/// A frozen, keyword-only dataclass with slots whose `__repr__` the class writes itself.
#[must_use]
pub fn frozen_keyword_dataclass_with_own_repr() -> Attribute {
    let mut decorator = dataclass_with(&["frozen", "slots", "kw_only"]);

    decorator.arguments.push(Argument {
        name: Some("repr".to_owned()),
        value: Expression::Boolean(false),
    });

    decorator
}

fn dataclass_with(options: &[&str]) -> Attribute {
    Attribute {
        name: DATACLASS_DECORATOR.to_owned(),
        arguments: options
            .iter()
            .map(|option| Argument {
                name: Some((*option).to_owned()),
                value: Expression::Boolean(true),
            })
            .collect(),
    }
}
