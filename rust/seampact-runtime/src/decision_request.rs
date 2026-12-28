//! What a hook that decides a right or a rule is asked, beside the caller and the subject.

use std::time::Duration;

/// Why the boundary asks a right.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Purpose {
    /// The operation requires it.
    Route,
    /// It guards one field.
    Field {
        /// The JSON pointer of the field in the body, `*` for each item of a list.
        pointer: &'static str,
        /// The body that holds the field.
        direction: FieldDirection,
    },
}

/// The body that holds a guarded field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FieldDirection {
    /// The request's.
    Input,
    /// The reply's.
    Output,
}

/// The bucket a throttle rule counts a request in.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ThrottleBucket {
    /// The bucket's id in the contract.
    pub id: &'static str,
    /// What this request counts under, from [`throttle_key`](crate::throttle_key).
    pub key: String,
    /// The requests the contract allows in a window, when it says so.
    pub limit: Option<u64>,
    /// The window, when the contract gives it.
    pub window: Option<Duration>,
}
