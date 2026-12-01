//! The rights and rules an operation asks, through its requires and its field rights; one walk
//! for every reader.

use seampact_ir::{Operation, Requirement};

/// Which declaration table an asked requirement is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequirementMember {
    /// The api's `rights`.
    Rights,
    /// The api's `rules`.
    Rules,
}

impl RequirementMember {
    /// The member as the IR writes it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rights => "rights",
            Self::Rules => "rules",
        }
    }
}

/// A right or rule an operation asks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AskedRequirement {
    /// Where its declaration is.
    pub member: RequirementMember,
    /// Its id.
    pub name: String,
}

/// The requirements `operation` asks, those of its `requires` first, then its field rights'.
#[must_use]
pub fn asked_requirements(operation: &Operation) -> Vec<AskedRequirement> {
    let from_requires = operation
        .requires
        .iter()
        .filter_map(|requirement| match requirement {
            Requirement::Right(right) => Some(AskedRequirement {
                member: RequirementMember::Rights,
                name: right.right.as_str().to_owned(),
            }),
            Requirement::Rule(rule) => Some(AskedRequirement {
                member: RequirementMember::Rules,
                name: rule.rule.as_str().to_owned(),
            }),
            Requirement::Unknown(_) => None,
        });

    let from_field_rights = operation
        .field_rights
        .iter()
        .map(|field_right| AskedRequirement {
            member: RequirementMember::Rights,
            name: field_right.right.as_str().to_owned(),
        });

    from_requires.chain(from_field_rights).collect()
}
