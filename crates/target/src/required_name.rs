//! The lookup of a planned name that the layout must hold.

use std::fmt;
use std::hash::Hash;

use indexmap::{Equivalent, IndexMap};
use seampact_diagnostics::InternalError;

use crate::TargetFailure;

/// The planned name of `key`; the layout holds every id of the IR it was planned from.
///
/// # Errors
///
/// [`TargetFailure::Internal`] when `names` has no entry for `key`.
pub fn require_name<'names, Key, Value, Query>(
    names: &'names IndexMap<Key, Value>,
    key: &Query,
) -> Result<&'names Value, TargetFailure>
where
    Key: Hash + Eq,
    Query: ?Sized + Hash + Equivalent<Key> + fmt::Display,
{
    names
        .get(key)
        .ok_or_else(|| InternalError::new(format!("no planned name for {key}")).into())
}
