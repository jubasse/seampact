//! Where the calls to the idempotency store run.

use seampact_runtime::{Failure, TaskSpawner};
use tokio::runtime::Handle;

/// Starts the calls to the app's idempotency store on the tokio runtime that serves the request.
///
/// They go on when the client is gone. The runtime drops those still running when it stops.
///
/// # Errors
///
/// An unexpected failure when the request is served outside a tokio runtime.
pub fn store_spawner() -> Result<TaskSpawner, Failure> {
    let runtime = Handle::try_current().map_err(Failure::unexpected)?;

    // The end of a task is told by the task itself, so its handle is not kept.
    Ok(TaskSpawner::new(move |task| {
        drop(runtime.spawn(task));
    }))
}
