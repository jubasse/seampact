//! The store of idempotency records an app provides, and what the boundary exchanges with it.

use std::fmt;
use std::time::Duration;

use crate::failure::BoxError;
use crate::headers::Headers;

/// Which record a claim made, and who may change it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct ClaimId {
    /// The fixed-size key of the record: the same for every retry of a request.
    pub key: String,
    /// A random token, new for each request: it tells a claim from a later one of the same key.
    pub owner: String,
}

impl ClaimId {
    /// The claim of that key by that owner.
    #[must_use]
    pub fn new(key: impl Into<String>, owner: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            owner: owner.into(),
        }
    }
}

/// What the boundary asks a store to record before it calls the handler.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct IdempotencyClaim {
    /// The record and its owner.
    pub id: ClaimId,
    /// The digest of the request, compared when its key is used again.
    pub fingerprint: String,
    /// How long the store keeps the record, from the contract.
    pub lifetime: Duration,
    /// The contract's api id.
    pub api: &'static str,
    /// The contract's operation id.
    pub operation: &'static str,
}

impl IdempotencyClaim {
    /// The claim of a request of that api and operation.
    #[must_use]
    pub fn new(
        id: ClaimId,
        fingerprint: impl Into<String>,
        lifetime: Duration,
        api: &'static str,
        operation: &'static str,
    ) -> Self {
        Self {
            id,
            fingerprint: fingerprint.into(),
            lifetime,
            api,
            operation,
        }
    }
}

/// What a store answers a claim.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum IdempotencyBegin {
    /// The record is new: the handler runs.
    Started,
    /// The record belongs to a request that still runs.
    Running,
    /// The record belongs to a request with another fingerprint.
    Mismatch,
    /// The record has the reply of the same request.
    Replay(StoredReply),
}

/// A reply kept to be sent again.
///
/// `Debug` shows neither the body nor the value of a header.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct StoredReply {
    /// The HTTP status.
    pub status: u16,
    /// The header fields in the order they were sent, one per value.
    pub headers: Headers,
    /// The bytes of the body, empty when the reply has none.
    pub body: Vec<u8>,
}

impl StoredReply {
    /// A reply read back from the store.
    #[must_use]
    pub const fn new(status: u16, headers: Headers, body: Vec<u8>) -> Self {
        Self {
            status,
            headers,
            body,
        }
    }
}

impl fmt::Debug for StoredReply {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StoredReply")
            .field("status", &self.status)
            .field("headers", &self.headers)
            .finish_non_exhaustive()
    }
}

/// Where an app keeps the idempotency records of its requests.
///
/// Every record has to expire, one that still runs included: a process that is killed releases none of its claims,
/// and a retry is refused until the record is gone. A record is kept for the lifetime of its claim. A store may end
/// a running one sooner, but not before its longest handler has answered.
///
/// An implementation may write its methods as `async fn`.
pub trait IdempotencyStore: Send + Sync + 'static {
    /// Records a claim, or answers why the handler must not run.
    ///
    /// It is atomic: of two calls at once with one key, only one answers [`IdempotencyBegin::Started`], or the
    /// handler runs twice. It runs to its end when the request is cancelled. It may fail after it recorded the
    /// claim: the boundary then abandons it.
    fn begin(
        &self,
        claim: &IdempotencyClaim,
    ) -> impl Future<Output = Result<IdempotencyBegin, BoxError>> + Send;

    /// Keeps the reply of a claim that ran.
    ///
    /// It changes no record of another owner. When the record has expired and no other owner holds its key, it
    /// stores the reply again.
    fn complete(
        &self,
        claim: &ClaimId,
        reply: StoredReply,
    ) -> impl Future<Output = Result<(), BoxError>> + Send;

    /// Removes the record of a claim, so that a retry runs.
    ///
    /// It changes no record of another owner. It may be called twice for a claim, and for one never recorded.
    fn abandon(&self, claim: &ClaimId) -> impl Future<Output = Result<(), BoxError>> + Send;
}
