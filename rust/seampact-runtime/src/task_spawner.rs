//! The tasks that outlive the request that started them, on whatever executor the framework runs.

use std::fmt;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

/// A call to the app's store that goes on when the client is gone.
pub type StoreTask = Pin<Box<dyn Future<Output = ()> + Send>>;

/// Starts a task on the executor of the framework.
///
/// The adapter crate of the framework makes one.
#[derive(Clone)]
pub struct TaskSpawner {
    start: Arc<dyn Fn(StoreTask) + Send + Sync>,
}

impl TaskSpawner {
    /// A spawner that hands each task to the closure.
    ///
    /// The closure starts the task and returns at once. It must not panic, since it also runs while a request is
    /// dropped. A task it cannot start, it drops.
    #[must_use]
    pub fn new(start: impl Fn(StoreTask) + Send + Sync + 'static) -> Self {
        Self {
            start: Arc::new(start),
        }
    }

    pub(crate) fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        (self.start)(Box::pin(task));
    }

    /// Starts the task now. What it returns waits for the end of the task and does not stop it when dropped.
    pub(crate) fn run(&self, task: impl Future<Output = ()> + Send + 'static) -> TaskCompletion {
        let progress = Arc::new(Mutex::new(TaskProgress::default()));
        let signal = EndSignal {
            progress: Arc::clone(&progress),
        };

        self.spawn(async move {
            task.await;
            signal.finish();
        });

        TaskCompletion { progress }
    }
}

impl fmt::Debug for TaskSpawner {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TaskSpawner")
            .finish_non_exhaustive()
    }
}

/// How a task ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TaskEnd {
    Finished,
    /// It panicked, or its executor dropped it.
    Dropped,
}

#[derive(Default)]
struct TaskProgress {
    end: Option<TaskEnd>,
    waiting: Option<Waker>,
}

/// Tells the end of its task, when it is dropped with the task too: no request waits for one that never ends.
struct EndSignal {
    progress: Arc<Mutex<TaskProgress>>,
}

impl EndSignal {
    fn finish(self) {
        lock(&self.progress).end = Some(TaskEnd::Finished);
    }
}

impl Drop for EndSignal {
    fn drop(&mut self) {
        let waiting = {
            let mut progress = lock(&self.progress);
            progress.end.get_or_insert(TaskEnd::Dropped);

            progress.waiting.take()
        };

        if let Some(waker) = waiting {
            waker.wake();
        }
    }
}

/// Waits for the end of a task.
pub(crate) struct TaskCompletion {
    progress: Arc<Mutex<TaskProgress>>,
}

impl Future for TaskCompletion {
    type Output = TaskEnd;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<TaskEnd> {
        let mut progress = lock(&self.progress);

        if let Some(end) = progress.end {
            return Poll::Ready(end);
        }

        progress.waiting = Some(context.waker().clone());

        Poll::Pending
    }
}

/// A poisoned lock still holds a whole value: nothing that can panic runs between two of its writes.
fn lock(progress: &Mutex<TaskProgress>) -> MutexGuard<'_, TaskProgress> {
    progress.lock().unwrap_or_else(PoisonError::into_inner)
}
