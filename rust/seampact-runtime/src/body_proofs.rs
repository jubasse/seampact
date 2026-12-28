//! The members of a body that prove an access rule, beside those its schema declares.

use crate::input_object::InputObject;
use crate::issue::Issues;

/// The proofs a body carries: their names, and what checks them.
#[derive(Clone, Copy, Debug)]
pub struct BodyProofs<'proofs> {
    pub(crate) names: &'proofs [&'proofs str],
    pub(crate) check: fn(&InputObject<'_>, &mut Issues),
}

impl<'proofs> BodyProofs<'proofs> {
    /// The proofs `names`, each of which `check` reads.
    #[must_use]
    pub const fn new(
        names: &'proofs [&'proofs str],
        check: fn(&InputObject<'_>, &mut Issues),
    ) -> Self {
        Self { names, check }
    }
}
