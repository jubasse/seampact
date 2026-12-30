//! What the app's access hooks answer.

use crate::failure::{BoxError, Failure};

/// The answer of an authenticate hook.
#[derive(Debug)]
#[must_use]
pub enum Authentication<Principal, Denial> {
    /// The credentials are the principal's.
    Authenticated(Principal),
    /// The credentials are no one's, or the caller may not come in. On a route with `onRefused: anonymous` it is a
    /// guest: [`Authentication::into_caller_or_guest`], not [`Authentication::into_result`], which makes it an error.
    Denied(Denial),
    /// The hook could not tell: the api's 500, never a caller let in.
    Internal(BoxError),
}

impl<Principal, Denial: Into<Failure>> Authentication<Principal, Denial> {
    /// The principal, to go on with.
    ///
    /// A route with `onRefused: anonymous` calls [`Authentication::into_caller_or_guest`] instead.
    ///
    /// # Errors
    ///
    /// The denial, or the unexpected failure of the hook.
    pub fn into_result(self) -> Result<Principal, Failure> {
        match self {
            Self::Authenticated(principal) => Ok(principal),
            Self::Denied(denial) => Err(denial.into()),
            Self::Internal(cause) => Err(Failure::unexpected(cause)),
        }
    }
}

impl<Principal, Denial> Authentication<Principal, Denial> {
    /// The principal on a route with `onRefused: anonymous`, none for denied credentials: their caller is a guest.
    ///
    /// # Errors
    ///
    /// The unexpected failure of the hook, never a guest.
    pub fn into_caller_or_guest(self) -> Result<Option<Principal>, Failure> {
        match self {
            Self::Authenticated(principal) => Ok(Some(principal)),
            Self::Denied(_) => Ok(None),
            Self::Internal(cause) => Err(Failure::unexpected(cause)),
        }
    }
}

/// The answer of a hook that decides a right or a rule.
#[derive(Debug)]
#[must_use]
pub enum Decision<Denial> {
    /// The caller may go on.
    Allow,
    /// The caller may not.
    Deny(Denial),
    /// The hook could not tell: the api's 500, never an allow.
    Internal(BoxError),
}

impl<Denial: Into<Failure>> Decision<Denial> {
    /// Nothing when the caller may go on.
    ///
    /// # Errors
    ///
    /// The denial, or the unexpected failure of the hook.
    pub fn into_result(self) -> Result<(), Failure> {
        match self {
            Self::Allow => Ok(()),
            Self::Deny(denial) => Err(denial.into()),
            Self::Internal(cause) => Err(Failure::unexpected(cause)),
        }
    }
}

/// The answer of a hook that resolves a scope of the path.
#[derive(Debug)]
#[must_use]
pub enum ScopeResolution<Scope, Denial> {
    /// The app's value for the scope, which the handler receives.
    Resolved(Scope),
    /// There is no such scope, or the caller may not see it.
    Denied(Denial),
    /// The hook could not tell: the api's 500, never a scope let through.
    Internal(BoxError),
}

impl<Scope, Denial: Into<Failure>> ScopeResolution<Scope, Denial> {
    /// The app's value for the scope, to go on with.
    ///
    /// # Errors
    ///
    /// The denial, or the unexpected failure of the hook.
    pub fn into_result(self) -> Result<Scope, Failure> {
        match self {
            Self::Resolved(scope) => Ok(scope),
            Self::Denied(denial) => Err(denial.into()),
            Self::Internal(cause) => Err(Failure::unexpected(cause)),
        }
    }
}
