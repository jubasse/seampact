//! How an operation is reached: the access kinds the native targets tell apart
//! (`AccessKind.php`).

use seampact_ir::{Access, ContractIr, Identity, Operation, Scheme, SchemeId};

/// The access kind of an operation, as `AccessKind.php` names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AccessKind {
    /// No identity.
    Public,
    /// An identity when the request carries one.
    Optional,
    /// A required identity.
    Identity,
    /// A signed request.
    Signed,
}

impl AccessKind {
    /// Every kind, in the order the targets list them.
    pub const ALL: [Self; 4] = [Self::Public, Self::Optional, Self::Identity, Self::Signed];

    /// The kind's name, as the 1.x targets write it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Public => "public",
            Self::Optional => "optional",
            Self::Identity => "identity",
            Self::Signed => "signed",
        }
    }
}

/// The access kind of `operation`'s route: `signed` when its identity is verified by a
/// signature, so a webhook never shares the layers of a signed-in caller's routes, otherwise
/// the kind of its access.
///
/// An access of a kind this IR revision does not know has no kind of its own: the kept-forms
/// plan refuses it and a target prints nothing after a refusal, so it answers the strictest
/// kind, `identity`, rather than a kind that lets a request through unauthenticated.
#[must_use]
pub fn access_kind_of(ir: &ContractIr, operation: &Operation) -> AccessKind {
    if is_signed(ir, operation) {
        return AccessKind::Signed;
    }

    match &operation.access {
        Access::Public(_) => AccessKind::Public,
        Access::Optional(_) => AccessKind::Optional,
        // An unknown access fails closed: it asks for an identity.
        Access::Identity(_) | Access::Unknown(_) => AccessKind::Identity,
    }
}

/// Whether the identity `operation`'s access names is verified by a signature.
#[must_use]
pub fn is_signed(ir: &ContractIr, operation: &Operation) -> bool {
    let identity_id = match &operation.access {
        Access::Identity(access) => &access.identity,
        Access::Optional(access) => &access.identity,
        Access::Public(_) | Access::Unknown(_) => return false,
    };

    matches!(
        ir.identities.get(identity_id.as_str()),
        Some(Identity::Signed(_))
    )
}

/// Whether one of the operation's credential schemes is a cookie, the only credential a
/// cross-site form can forge.
#[must_use]
pub fn reads_cookie(ir: &ContractIr, operation: &Operation) -> bool {
    let scheme_ids: &[SchemeId] = match &operation.access {
        Access::Identity(access) => &access.schemes,
        Access::Optional(access) => &access.schemes,
        Access::Public(_) | Access::Unknown(_) => &[],
    };

    scheme_ids
        .iter()
        .any(|scheme_id| matches!(ir.schemes.get(scheme_id.as_str()), Some(Scheme::Cookie(_))))
}

#[cfg(test)]
mod tests {
    use seampact_target_testing::{TestResult, reference_ir};

    use super::*;

    fn operation_named<'ir>(ir: &'ir ContractIr, id: &str) -> TestResult<&'ir Operation> {
        ir.operations
            .iter()
            .find(|operation| operation.id.as_str() == id)
            .ok_or_else(|| format!("the reference IR has no operation {id}").into())
    }

    #[test]
    fn the_kinds_are_listed_in_the_order_the_targets_write_them() {
        let names: Vec<&str> = AccessKind::ALL.iter().map(|kind| kind.as_str()).collect();

        assert_eq!(names, ["public", "optional", "identity", "signed"]);
    }

    #[test]
    fn an_access_names_its_kind_and_a_signed_identity_overrides_it() -> TestResult {
        let tasks = reference_ir("tasks")?;
        let optional_auth = reference_ir("tasksOptionalAuth")?;

        assert_eq!(
            access_kind_of(&tasks, operation_named(&tasks, "health")?),
            AccessKind::Public
        );
        assert_eq!(
            access_kind_of(&tasks, operation_named(&tasks, "getTask")?),
            AccessKind::Identity
        );
        assert_eq!(
            access_kind_of(&optional_auth, operation_named(&optional_auth, "greeting")?),
            AccessKind::Optional
        );
        assert_eq!(
            access_kind_of(&tasks, operation_named(&tasks, "payments")?),
            AccessKind::Signed
        );

        Ok(())
    }

    #[test]
    fn only_the_identity_of_an_access_decides_whether_it_is_signed() -> TestResult {
        let tasks = reference_ir("tasks")?;

        assert!(is_signed(&tasks, operation_named(&tasks, "payments")?));
        assert!(!is_signed(&tasks, operation_named(&tasks, "getTask")?));
        assert!(!is_signed(&tasks, operation_named(&tasks, "health")?));

        Ok(())
    }

    #[test]
    fn a_cookie_scheme_among_the_credentials_reads_a_cookie() -> TestResult {
        let tasks = reference_ir("tasks")?;

        assert!(reads_cookie(&tasks, operation_named(&tasks, "getTask")?));
        assert!(!reads_cookie(&tasks, operation_named(&tasks, "payments")?));
        assert!(!reads_cookie(&tasks, operation_named(&tasks, "health")?));

        Ok(())
    }
}
