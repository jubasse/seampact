//! The member names of one record: each Java name once, a second one refused by name.

use std::collections::HashSet;

use seampact_code_model::{JAVA, member_identifier_of};
use seampact_ir::Name;
use seampact_plan::server_forms::Refusals;
use seampact_target::{IrLocation, TargetFailure};

const COLLISION_FIX: &str = "Set a `codeName` on one of them in the contract.";

/// The member names a record has taken so far.
#[derive(Debug, Clone)]
pub struct MemberNames {
    owner: IrLocation,
    claimed: HashSet<String>,
}

impl MemberNames {
    /// An empty set of names for the record found at `owner`.
    #[must_use]
    pub fn new(owner: IrLocation) -> Self {
        Self {
            owner,
            claimed: HashSet::new(),
        }
    }

    /// The Java name of `wire_name` (or of its `code_name`) for the member found at `at`; `None`
    /// when the name yields no word or another member took it, both refused.
    ///
    /// # Errors
    ///
    /// [`TargetFailure::Internal`] for a name the IR should not hold.
    pub fn claim(
        &mut self,
        wire_name: &str,
        code_name: Option<&Name>,
        at: &IrLocation,
        refusals: &mut Refusals,
    ) -> Result<Option<String>, TargetFailure> {
        let Some(name) = member_identifier_of(&JAVA, wire_name, code_name)? else {
            refusals.inconsistent(
                "member.no-segment",
                &format!("The name '{wire_name}' yields no Java member name"),
                at,
            );

            return Ok(None);
        };

        if self.claimed.insert(name.clone()) {
            return Ok(Some(name));
        }

        refusals.add(
            "name.collision",
            format!(
                "The Java member '{name}' of {} would be written for two members, the second '{wire_name}'.",
                self.owner.member
            ),
            COLLISION_FIX,
            at,
        );

        Ok(None)
    }
}
