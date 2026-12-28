//! What the contract says of an operation's idempotency, and the claim of a request on its key.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Map, Value};

use crate::digest::{self, IdempotencyKeyParts};
use crate::failure::{Failure, RefusalRole};
use crate::idempotency_guard::IdempotencyGuard;
use crate::idempotency_store::{
    ClaimId, IdempotencyBegin, IdempotencyClaim, IdempotencyStore, StoredReply,
};
use crate::method::Method;
use crate::operation::OperationContract;
use crate::reply::{CLIENT_ERROR_STATUS, Reply, SERVER_ERROR_STATUS};
use crate::request::DecodedRequest;
use crate::task_spawner::{TaskEnd, TaskSpawner};

const OWNER_TOKEN_BYTES: usize = 16;

/// The first status a handler's reply may have.
const SUCCESS_STATUS: u16 = 200;

const CLAIM_ENDED_EARLY: &str = "the task that claims a key in the idempotency store ended early. Check that the \
                                 store does not panic and that the app's runtime outlives its requests.";

/// What the contract says of an operation whose retries are safe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IdempotencyContract {
    operation: &'static OperationContract,
    method: Method,
    path: &'static str,
    key_header: &'static str,
    replay_header: &'static str,
    counted_headers: &'static [&'static str],
    lifetime: Duration,
}

/// The authenticated caller of a request: the keys of two callers never meet.
#[derive(Clone, Copy)]
pub struct Caller<'request> {
    identity: &'request str,
    principal: &'request Value,
}

impl<'request> Caller<'request> {
    /// The caller an identity authenticated, with its validated principal.
    #[must_use]
    pub const fn new(identity: &'request str, principal: &'request Value) -> Self {
        Self {
            identity,
            principal,
        }
    }
}

impl fmt::Debug for Caller<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Caller")
            .field("identity", &self.identity)
            .finish_non_exhaustive()
    }
}

/// What a request may do once its key is claimed.
#[must_use]
pub enum Claimed<Store: IdempotencyStore> {
    /// The handler runs, and its reply settles the guard.
    Started(IdempotencyGuard<Store>),
    /// The reply of the first request with this key, to send as it is.
    Replay(Reply),
}

/// By hand: a derived one would ask it of the app's store.
impl<Store: IdempotencyStore> fmt::Debug for Claimed<Store> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Started(guard) => formatter.debug_tuple("Started").field(guard).finish(),
            Self::Replay(reply) => formatter.debug_tuple("Replay").field(reply).finish(),
        }
    }
}

impl IdempotencyContract {
    /// An operation by its method and its declared path, with the `{name}` parameters.
    ///
    /// `key_header` holds the client's key, and `replay_header` marks a replayed success. A key is remembered for the
    /// `lifetime`.
    #[must_use]
    pub const fn new(
        operation: &'static OperationContract,
        method: Method,
        path: &'static str,
        key_header: &'static str,
        replay_header: &'static str,
        lifetime: Duration,
    ) -> Self {
        Self {
            operation,
            method,
            path,
            key_header,
            replay_header,
            counted_headers: &[],
            lifetime,
        }
    }

    /// The same with the declared headers that tell two requests apart, in lower case. A credential is never one.
    #[must_use]
    pub const fn with_counted_headers(mut self, names: &'static [&'static str]) -> Self {
        self.counted_headers = names;

        self
    }

    /// Claims the key of a request that passed its validation, before the app's input rules and the handler.
    ///
    /// Without a key from the client, the guard it starts records nothing. No `caller` is an anonymous one.
    ///
    /// The store is called in a task of the spawner. When the request is cancelled meanwhile, the claim is released
    /// once the store has answered.
    ///
    /// # Errors
    ///
    /// [`RefusalRole::IdempotencyInProgress`] and [`RefusalRole::IdempotencyKeyReused`], as the store answers, or the
    /// unexpected failure of the store, once the claim it may have recorded is released. A stored reply no request
    /// can have had, whose status is not from 200 to 499, is an unexpected failure. A request contract that does
    /// not declare the key header as a text is an unexpected failure too, whatever the client sent.
    pub async fn claim<Store: IdempotencyStore>(
        &self,
        request: &DecodedRequest,
        caller: Option<Caller<'_>>,
        store: Arc<Store>,
        spawner: TaskSpawner,
    ) -> Result<Claimed<Store>, Failure> {
        let Some(client_key) = self.client_key(request)? else {
            return Ok(Claimed::Started(IdempotencyGuard::new(
                store, spawner, None,
            )));
        };

        let claim = self.new_claim(client_key, request, caller)?;

        // Armed first: a store that fails, or whose task ends early, may have recorded the claim.
        let guard = IdempotencyGuard::new(store, spawner.clone(), Some(claim.clone()));
        let contract = *self;

        // Not in the request's own future: cancelled there, a release could reach the store before the record does.
        let beginning = spawner.run(async move { contract.begin(&claim, guard).await });

        match beginning.await {
            TaskEnd::Finished(claimed) => claimed,
            TaskEnd::Dropped => Err(Failure::unexpected(CLAIM_ENDED_EARLY)),
        }
    }

    async fn begin<Store: IdempotencyStore>(
        &self,
        claim: &IdempotencyClaim,
        guard: IdempotencyGuard<Store>,
    ) -> Result<Claimed<Store>, Failure> {
        match guard.store().begin(claim).await {
            Ok(IdempotencyBegin::Started) => Ok(Claimed::Started(guard)),
            Ok(IdempotencyBegin::Running) => {
                guard.disarm();

                Err(refused(RefusalRole::IdempotencyInProgress))
            }
            Ok(IdempotencyBegin::Mismatch) => {
                guard.disarm();

                Err(refused(RefusalRole::IdempotencyKeyReused))
            }
            Ok(IdempotencyBegin::Replay(stored)) => {
                guard.disarm();

                self.replay(stored).map(Claimed::Replay)
            }
            Err(cause) => {
                guard.release().await;

                Err(Failure::unexpected(cause))
            }
        }
    }

    /// The key the client sent, if any.
    fn client_key<'request>(
        &self,
        request: &'request DecodedRequest,
    ) -> Result<Option<&'request str>, Failure> {
        // Taken for a request without a key, it would run every retry again.
        if !request.declares_text_header(self.key_header) {
            return Err(Failure::unexpected(format!(
                "the request contract of the operation '{}' does not declare its idempotency key header '{}' as a \
                 text. Run `seampact generate` again.",
                self.operation.id, self.key_header
            )));
        }

        let key = request
            .headers()
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(self.key_header))
            .and_then(|(_, key)| key.as_str());

        Ok(key)
    }

    fn new_claim(
        &self,
        client_key: &str,
        request: &DecodedRequest,
        caller: Option<Caller<'_>>,
    ) -> Result<IdempotencyClaim, Failure> {
        let (api, operation) = (self.operation.api.id, self.operation.id);
        let mut key_parts = IdempotencyKeyParts::new(api, operation, client_key);

        if let Some(caller) = caller {
            key_parts = key_parts
                .with_identity(caller.identity)
                .with_principal(caller.principal);
        }

        let key = digest::idempotency_key(&key_parts);
        let fingerprint =
            digest::request_fingerprint(self.method, self.path, request, self.counted_headers);

        Ok(IdempotencyClaim::new(
            ClaimId::new(key, new_owner_token()?),
            fingerprint,
            self.lifetime,
            api,
            operation,
        ))
    }

    /// Only a success says it is a replay, as on every seampact server.
    fn replay(&self, stored: StoredReply) -> Result<Reply, Failure> {
        if !(SUCCESS_STATUS..SERVER_ERROR_STATUS).contains(&stored.status) {
            return Err(Failure::unexpected(format!(
                "the idempotency store of the operation '{}' answered a reply with the status {}, and none outside \
                 200 to 499 is ever recorded. Check what the store reads back.",
                self.operation.id, stored.status
            )));
        }

        let mut headers = stored.headers;
        headers.remove(self.replay_header);

        if stored.status < CLIENT_ERROR_STATUS {
            headers.append(self.replay_header, "true");
        }

        Ok(Reply::new(stored.status, headers, stored.body))
    }
}

fn refused(role: RefusalRole) -> Failure {
    Failure::refused(role, Map::new())
}

fn new_owner_token() -> Result<String, Failure> {
    let mut bytes = [0; OWNER_TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(Failure::unexpected)?;

    Ok(format!("{:032x}", u128::from_be_bytes(bytes)))
}
