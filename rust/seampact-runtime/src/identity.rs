//! What the contract says of the callers of an operation, and the credentials a request carries.

use std::fmt;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::failure::{Failure, RefusalRole};
use crate::headers::Headers;
use crate::idempotency::Caller;
use crate::input_place::Place;
use crate::input_value::{InputValue, Invalid};
use crate::issue::{Issues, RequestPart};

const BEARER_SCHEME: &str = "Bearer";

/// Around the name and the value of a cookie (RFC 6265 section 5.2).
const COOKIE_WHITESPACE: [char; 2] = [' ', '\t'];

/// Where a request carries a credential.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum CredentialLocation {
    /// The `Authorization` header, after `Bearer`.
    Bearer,
    /// The cookie of that name.
    Cookie(&'static str),
    /// The header of that name.
    Header(&'static str),
}

impl CredentialLocation {
    /// An empty credential is none: it would otherwise lift the CSRF check of the cookie beside it.
    fn read(self, headers: &Headers) -> Option<String> {
        let credential = match self {
            Self::Bearer => bearer_token(&headers.text("authorization")?),
            Self::Cookie(name) => cookie(headers, name),
            Self::Header(name) => header(headers, name),
        };

        credential.filter(|value| !value.is_empty())
    }
}

/// A security scheme of the contract and where its credential is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CredentialSource {
    scheme: &'static str,
    location: CredentialLocation,
}

impl CredentialSource {
    /// The scheme of that name.
    #[must_use]
    pub const fn new(scheme: &'static str, location: CredentialLocation) -> Self {
        Self { scheme, location }
    }
}

/// What the contract says of the identity that calls an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IdentityContract {
    identity: &'static str,
    principal_schema: &'static str,
    sources: &'static [CredentialSource],
    csrf_header: Option<&'static str>,
}

impl IdentityContract {
    /// An identity, the schema of its principal and the credentials the operation accepts of it.
    #[must_use]
    pub const fn new(
        identity: &'static str,
        principal_schema: &'static str,
        sources: &'static [CredentialSource],
    ) -> Self {
        Self {
            identity,
            principal_schema,
            sources,
            csrf_header: None,
        }
    }

    /// The same on an operation that writes, where a cookie alone also needs this header.
    #[must_use]
    pub const fn with_csrf_header(mut self, name: &'static str) -> Self {
        self.csrf_header = Some(name);

        self
    }

    /// The credentials of the request, on an operation that also serves an anonymous caller.
    ///
    /// None when the request carries none, or empty ones only: the caller is anonymous.
    ///
    /// # Errors
    ///
    /// [`RefusalRole::CsrfInvalid`] when the only credential of a write is a cookie and its CSRF header is
    /// missing or empty. The authenticate hook checks the value itself.
    pub fn credentials(&self, headers: &Headers) -> Result<Option<Credentials>, Failure> {
        let carried: Vec<(CredentialSource, String)> = self
            .sources
            .iter()
            .filter_map(|source| Some((*source, source.location.read(headers)?)))
            .collect();

        if carried.is_empty() {
            return Ok(None);
        }

        let csrf_token = self.csrf_token(&carried, headers)?;
        let values = carried
            .into_iter()
            .map(|(source, value)| (source.scheme, value))
            .collect();

        Ok(Some(Credentials { values, csrf_token }))
    }

    /// The credentials of the request, on an operation that serves no anonymous caller.
    ///
    /// # Errors
    ///
    /// [`RefusalRole::Unauthenticated`] when the request carries none, or as [`credentials`](Self::credentials).
    pub fn required_credentials(&self, headers: &Headers) -> Result<Credentials, Failure> {
        self.credentials(headers)?
            .ok_or_else(|| Failure::refused(RefusalRole::Unauthenticated, Map::new()))
    }

    /// The JSON of the principal the authenticate hook answered, once `read`, the generated reader of its schema, takes it.
    ///
    /// The principal is serialized here only: [`caller`](Self::caller) takes this value.
    ///
    /// # Errors
    ///
    /// An unexpected failure for a principal that breaks its schema: the hook's bug, never a caller let in. It names
    /// where the issues are, never a value.
    pub fn checked_principal<Principal: Serialize>(
        &self,
        principal: &Principal,
        read: impl FnOnce(&InputValue<'_>, &mut Issues) -> Result<Principal, Invalid>,
    ) -> Result<Value, Failure> {
        let serialized = serde_json::to_value(principal).map_err(Failure::unexpected)?;
        let mut issues = Issues::new();
        // `invalid_principal` never reads the part, which a principal has none of.
        let place = Place::Part(RequestPart::Body);
        let converted = read(&InputValue::at(Some(&serialized), place), &mut issues);

        match issues.into_result(converted) {
            Ok(_) => Ok(serialized),
            Err(issues) => Err(self.invalid_principal(&issues)),
        }
    }

    /// The caller the idempotency key is of, by the principal [`checked_principal`](Self::checked_principal) answered.
    #[must_use]
    pub const fn caller<'request>(&self, checked_principal: &'request Value) -> Caller<'request> {
        Caller::new(self.identity, checked_principal)
    }

    fn invalid_principal(&self, issues: &Issues) -> Failure {
        Failure::unexpected(format!(
            "the authenticate hook of the identity '{}' answered a principal that does not match its schema '{}' \
             (issues at {}). Return a principal of that schema.",
            self.identity,
            self.principal_schema,
            issues.quoted_pointers()
        ))
    }

    fn csrf_token(
        &self,
        carried: &[(CredentialSource, String)],
        headers: &Headers,
    ) -> Result<Option<String>, Failure> {
        let (cookies, others): (Vec<_>, Vec<_>) = carried
            .iter()
            .partition(|(source, _)| matches!(source.location, CredentialLocation::Cookie(_)));

        let Some(csrf_header) = self.csrf_header.filter(|_| !cookies.is_empty()) else {
            return Ok(None);
        };

        let token = headers.text(csrf_header);

        if others.is_empty() && token.as_deref().unwrap_or_default().is_empty() {
            return Err(Failure::refused(RefusalRole::CsrfInvalid, Map::new()));
        }

        Ok(token)
    }
}

/// The credentials of a request, by the security scheme of each.
///
/// `Debug` names the schemes only.
#[derive(Clone, PartialEq, Eq)]
pub struct Credentials {
    values: Vec<(&'static str, String)>,
    csrf_token: Option<String>,
}

impl Credentials {
    /// The credential of each scheme, for the test of an app's hook.
    ///
    /// An empty one is left out, as from a request.
    #[must_use]
    pub fn new(value_by_scheme: impl IntoIterator<Item = (&'static str, String)>) -> Self {
        let values = value_by_scheme
            .into_iter()
            .filter(|(_, value)| !value.is_empty())
            .collect();

        Self {
            values,
            csrf_token: None,
        }
    }

    /// The same credentials with the CSRF header of a write, for the test of an app's hook.
    #[must_use]
    pub fn with_csrf_token(mut self, token: impl Into<String>) -> Self {
        self.csrf_token = Some(token.into());

        self
    }

    /// The credential of a scheme, each of its bytes read as Latin-1; none when the request carries another one.
    #[must_use]
    pub fn get(&self, scheme: &str) -> Option<&str> {
        self.values
            .iter()
            .find(|(carried, _)| *carried == scheme)
            .map(|(_, value)| value.as_str())
    }

    /// The value of the CSRF header of a write authenticated by a cookie, for the hook to check.
    #[must_use]
    pub fn csrf_token(&self) -> Option<&str> {
        self.csrf_token.as_deref()
    }
}

impl fmt::Debug for Credentials {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let schemes: Vec<&str> = self.values.iter().map(|(scheme, _)| *scheme).collect();

        formatter
            .debug_struct("Credentials")
            .field("schemes", &schemes)
            .finish_non_exhaustive()
    }
}

/// None when every field of that name is empty, whose joined text is not.
fn header(headers: &Headers, name: &str) -> Option<String> {
    let is_sent = headers.texts(name).any(|field| !field.is_empty());

    headers.text(name).filter(|_| is_sent)
}

fn bearer_token(authorization: &str) -> Option<String> {
    let (scheme, token) = authorization.split_once(' ')?;

    scheme
        .eq_ignore_ascii_case(BEARER_SCHEME)
        .then(|| token.trim_start_matches(' ').to_owned())
}

/// The first cookie of that name. HTTP/2 may send one `Cookie` field per cookie.
fn cookie(headers: &Headers, name: &str) -> Option<String> {
    headers.texts("cookie").find_map(|field| {
        field.split(';').find_map(|pair| {
            let (sent_name, value) = pair.split_once('=')?;

            (sent_name.trim_matches(COOKIE_WHITESPACE) == name)
                .then(|| value.trim_matches(COOKIE_WHITESPACE).to_owned())
        })
    })
}
