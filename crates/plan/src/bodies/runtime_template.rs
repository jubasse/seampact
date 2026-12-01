//! An IR template as the boundary runtime renders it (its `FormatTemplate`), and how a missing
//! member is rendered.

use seampact_ir::Slot;
use seampact_json::JsonValue;

/// An IR template as the boundary runtime renders it; a template the runtime cannot render is
/// refused by name while it is planned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuntimeTemplate {
    /// The value of a slot, or of a member below it.
    Slot {
        /// The slot.
        slot: Slot,
        /// The members below the slot, outermost first; empty for the slot itself.
        path: Vec<String>,
    },
    /// A JSON value written as is.
    Literal {
        /// The value.
        value: JsonValue,
    },
    /// One rendering of `as` per element of a list slot.
    Each {
        /// The list slot.
        of: Slot,
        /// The template of one element.
        r#as: Box<RuntimeTemplate>,
    },
    /// An object of named members, in the template's order.
    Object {
        /// The members whose name is plain text; a computed name is refused.
        members: Vec<NamedRuntimeTemplate>,
    },
    /// A template of a kind the runtime does not render, refused where it was planned; a plan
    /// that holds one is never rendered.
    Refused,
}

/// A named template: an object member, or a paging style's meta member or header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedRuntimeTemplate {
    /// The name.
    pub name: String,
    /// The template of its value.
    pub value: RuntimeTemplate,
}

/// How the runtime renders a member whose value is absent, from a format's or a paging style's
/// `absent`; an unknown value is refused and planned as [`AbsentRendering::Omit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AbsentRendering {
    /// The member is left out.
    Omit,
    /// The member is written as `null`.
    Null,
}

impl AbsentRendering {
    /// The rendering as the runtime reads it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Omit => "omit",
            Self::Null => "null",
        }
    }
}

#[cfg(test)]
mod tests {
    use seampact_ir::Absent;

    use super::*;

    #[test]
    fn writes_each_absent_rendering_as_a_known_ir_absent() {
        for rendering in [AbsentRendering::Omit, AbsentRendering::Null] {
            assert!(Absent::known(rendering.as_str()).is_some(), "{rendering:?}");
        }
    }
}
