//! Compiled by `router_module.rs` beside the compiled tests: the idempotency store of their apps.

use std::collections::HashMap;
use std::sync::Mutex;

use seampact_runtime::{
    BoxError, ClaimId, IdempotencyBegin, IdempotencyClaim, IdempotencyStore, StoredReply,
};

/// Adds `item` to a list the test reads later.
pub fn add<Item>(list: &Mutex<Vec<Item>>, item: Item) {
    if let Ok(mut items) = list.lock() {
        items.push(item);
    }
}

pub fn copy_of<Item: Clone>(list: &Mutex<Vec<Item>>) -> Vec<Item> {
    list.lock().map(|items| items.clone()).unwrap_or_default()
}

/// A store in memory, which tells the calls it got.
#[derive(Default)]
pub struct MemoryStore {
    records: Mutex<HashMap<String, (IdempotencyClaim, Option<StoredReply>)>>,
    pub calls: Mutex<Vec<&'static str>>,
    pub claims: Mutex<Vec<IdempotencyClaim>>,
}

impl IdempotencyStore for MemoryStore {
    async fn begin(&self, claim: &IdempotencyClaim) -> Result<IdempotencyBegin, BoxError> {
        add(&self.calls, "begin");
        add(&self.claims, claim.clone());

        let mut records = self.records.lock().map_err(|error| error.to_string())?;

        Ok(match records.get(&claim.id.key) {
            None => {
                records.insert(claim.id.key.clone(), (claim.clone(), None));

                IdempotencyBegin::Started
            }
            Some((first, _)) if first.fingerprint != claim.fingerprint => {
                IdempotencyBegin::Mismatch
            }
            Some((_, None)) => IdempotencyBegin::Running,
            Some((_, Some(reply))) => IdempotencyBegin::Replay(reply.clone()),
        })
    }

    async fn complete(&self, claim: &ClaimId, reply: StoredReply) -> Result<(), BoxError> {
        add(&self.calls, "complete");

        let mut records = self.records.lock().map_err(|error| error.to_string())?;

        if let Some((_, stored)) = records.get_mut(&claim.key) {
            *stored = Some(reply);
        }

        Ok(())
    }

    async fn abandon(&self, claim: &ClaimId) -> Result<(), BoxError> {
        add(&self.calls, "abandon");

        let mut records = self.records.lock().map_err(|error| error.to_string())?;

        records.retain(|_, (kept, _)| kept.id != *claim);

        Ok(())
    }
}
