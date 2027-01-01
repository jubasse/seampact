//! The claim a running request holds on its idempotency key, released whatever way the request ends.

use std::fmt;
use std::sync::Arc;

use tracing::Instrument;

use crate::failure::{BoxError, Failure};
use crate::idempotency_store::{IdempotencyClaim, IdempotencyStore, StoredReply};
use crate::operation::OperationContract;
use crate::reply::{CLIENT_ERROR_STATUS, Reply, SERVER_ERROR_STATUS};
use crate::task_spawner::{TaskEnd, TaskSpawner};

const NO_STORE_DIRECTIVE: &str = "no-store";

const REPLY_ENDED_EARLY: &str = "\
the task that ends a reply ended early; a retry with the same key is refused as in progress until the record expires. \
Check that the app's runtime outlives its requests";

/// The claim of a request that runs, from before the store records it until its reply is settled.
///
/// Dropped before that, by a cancelled request or a panic, it releases the claim in a task of its own. The guard of
/// a request without an idempotency key calls no store.
#[must_use]
pub struct IdempotencyGuard<Store: IdempotencyStore> {
    store: Arc<Store>,
    spawner: TaskSpawner,
    claim: Option<IdempotencyClaim>,
}

impl<Store: IdempotencyStore> IdempotencyGuard<Store> {
    pub(crate) const fn new(
        store: Arc<Store>,
        spawner: TaskSpawner,
        claim: Option<IdempotencyClaim>,
    ) -> Self {
        Self {
            store,
            spawner,
            claim,
        }
    }

    pub(crate) fn store(&self) -> &Store {
        &self.store
    }

    /// Gives up a claim that is another request's.
    pub(crate) fn disarm(mut self) {
        self.claim = None;
    }

    /// Settles the claim with the reply that goes out, before it does.
    ///
    /// The store keeps the reply, even when the client has gone. After a server error, or a client error that says
    /// `no-store`, it releases the claim instead, so that a retry runs. A store that fails is logged: the reply goes
    /// out all the same.
    pub async fn settle(mut self, reply: &Reply) {
        if !is_kept_for_replay(reply) {
            return self.release().await;
        }

        let Some(claim) = self.claim.take() else {
            return;
        };

        let (api, operation) = (claim.api, claim.operation);
        let store = Arc::clone(&self.store);
        let stored = StoredReply::new(
            reply.status(),
            reply.headers().clone(),
            reply.body().to_vec(),
        );

        // The handler has run: from here on the claim is never released, or a retry would run it again.
        let recording = self.spawner.run(async move {
            if let Err(cause) = store.complete(&claim.id, stored).await {
                tracing::error!(
                    api = claim.api,
                    operation = claim.operation,
                    error = cause.as_ref(),
                    "the idempotency store failed to record a reply; a retry with the same key is refused as in \
                     progress until the record expires. Check the store's backend."
                );
            }
        });

        if matches!(recording.await, TaskEnd::Dropped) {
            tracing::error!(
                api,
                operation,
                "the task that records a reply in the idempotency store ended early; a retry with the same key is \
                 refused as in progress until the record expires. Check that the store does not panic and that the \
                 app's runtime outlives its requests."
            );
        }
    }

    /// Settles the claim with the outcome of the handler, and hands back what goes out.
    ///
    /// An error the `operation` declares comes back as its reply, since the store may keep it for a replay.
    ///
    /// # Errors
    ///
    /// The unexpected failure of the handler, once the claim is released.
    pub async fn settle_outcome(
        self,
        operation: &OperationContract,
        outcome: Result<Reply, Failure>,
    ) -> Result<Reply, Failure> {
        self.settle_or_release(operation, outcome)
            .await
            .map_err(Failure::unexpected)
    }

    /// What [`Self::settle_outcome`] does, with the cause of the unexpected failure as its error.
    async fn settle_or_release(
        self,
        operation: &OperationContract,
        outcome: Result<Reply, Failure>,
    ) -> Result<Reply, BoxError> {
        let reply = match outcome {
            Ok(reply) => reply,
            Err(failure) => {
                let answer = operation.failure_reply(failure);

                if let Some(cause) = answer.unexpected {
                    self.release().await;

                    return Err(cause);
                }

                answer.reply
            }
        };

        self.settle(&reply).await;

        Ok(reply)
    }

    /// Settles the claim with an outcome that still has the app to ask, in a task that goes on when the client is gone.
    ///
    /// For what follows the answer of the handler: a request cancelled there would otherwise release the claim, and a
    /// retry would run the handler again. The task keeps the `tracing` span of the request.
    ///
    /// The `outcome` turns a panic of the app's code into a failure. One that panics, or that its executor drops,
    /// leaves the claim to expire.
    ///
    /// An unexpected failure that no request takes, its client gone, is logged. The app's hook does not hear of it.
    ///
    /// # Errors
    ///
    /// The unexpected failure of the outcome, once the claim is released, or that of a task that ended early.
    pub async fn settle_in_task(
        mut self,
        operation: &'static OperationContract,
        outcome: impl Future<Output = Result<Reply, Failure>> + Send + 'static,
    ) -> Result<Reply, Failure> {
        let spawner = self.spawner.clone();

        // The handler has run: dropped before its outcome, the guard must not release the claim.
        let claim = self.claim.take();
        let settling = async move {
            let outcome = outcome.await;

            self.claim = claim;
            self.settle_or_release(operation, outcome)
                .await
                .map_err(|cause| UntakenCause {
                    cause: Some(cause),
                    operation,
                })
        };

        let cause = match spawner.run(settling.in_current_span()).await {
            TaskEnd::Finished(Ok(reply)) => return Ok(reply),
            TaskEnd::Finished(Err(mut untaken)) => untaken.cause.take(),
            TaskEnd::Dropped => None,
        };

        Err(Failure::unexpected(
            cause.unwrap_or_else(|| REPLY_ENDED_EARLY.into()),
        ))
    }

    /// Releases the claim of a request that an input rule of the app refuses, before its reply goes out.
    ///
    /// The refusal is never replayed, and a corrected retry with the same key is checked again. A store that fails
    /// is logged.
    pub async fn release(mut self) {
        let Some(claim) = &self.claim else {
            return;
        };

        abandon(self.store.as_ref(), claim).await;

        // Only now: when the request is cancelled before, the drop of the guard releases the claim again.
        self.claim = None;
    }
}

impl<Store: IdempotencyStore> Drop for IdempotencyGuard<Store> {
    fn drop(&mut self) {
        if let Some(claim) = self.claim.take() {
            let store = Arc::clone(&self.store);

            self.spawner
                .spawn(async move { abandon(store.as_ref(), &claim).await });
        }
    }
}

impl<Store: IdempotencyStore> fmt::Debug for IdempotencyGuard<Store> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("IdempotencyGuard")
            .field("claim", &self.claim)
            .finish_non_exhaustive()
    }
}

/// The unexpected failure of a task, logged when it is dropped before a request takes its cause.
struct UntakenCause {
    cause: Option<BoxError>,
    operation: &'static OperationContract,
}

impl Drop for UntakenCause {
    fn drop(&mut self) {
        if let Some(cause) = &self.cause {
            tracing::error!(
                api = self.operation.api.id,
                operation = self.operation.id,
                error = cause.as_ref(),
                "a request failed after its client was gone; no reply reports it."
            );
        }
    }
}

async fn abandon<Store: IdempotencyStore>(store: &Store, claim: &IdempotencyClaim) {
    if let Err(cause) = store.abandon(&claim.id).await {
        tracing::error!(
            api = claim.api,
            operation = claim.operation,
            error = cause.as_ref(),
            "the idempotency store failed to release a claim; a retry with the same key is refused as in progress \
             until the record expires. Check the store's backend."
        );
    }
}

/// A success marked `no-store` is kept too: without it, a retry would run the write twice.
fn is_kept_for_replay(reply: &Reply) -> bool {
    if reply.status() < CLIENT_ERROR_STATUS {
        return true;
    }

    reply.status() < SERVER_ERROR_STATUS && !says_no_store(reply)
}

fn says_no_store(reply: &Reply) -> bool {
    reply.headers().texts("cache-control").any(|value| {
        value
            .split(',')
            .any(|directive| directive.trim().eq_ignore_ascii_case(NO_STORE_DIRECTIVE))
    })
}
