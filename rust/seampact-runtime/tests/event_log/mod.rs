//! A `tracing` subscriber that keeps what the runtime logs.

use std::fmt::{self, Write};
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError};

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

/// One line per event: the fields, then the message.
#[derive(Clone, Default)]
pub struct Log {
    lines: Arc<Mutex<Vec<String>>>,
}

#[derive(Default)]
struct LogLine(String);

impl Visit for LogLine {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        // Writing to a text never fails.
        let _ = write!(self.0, "{field}={value:?} ");
    }
}

impl Log {
    /// Runs the work with this log as the subscriber of its thread.
    #[expect(
        clippy::expect_used,
        reason = "a test stops when its log cannot be set up"
    )]
    pub fn capture<T>(&self, work: impl FnOnce() -> T) -> T {
        // Without a global subscriber, an event first met by a thread that has none is switched off for every thread.
        static GLOBAL: Once = Once::new();

        GLOBAL.call_once(|| {
            tracing::subscriber::set_global_default(Self::default())
                .expect("no other global subscriber in a test");
        });

        tracing::subscriber::with_default(self.clone(), work)
    }

    pub fn lines(&self) -> Vec<String> {
        self.locked().clone()
    }

    fn locked(&self) -> MutexGuard<'_, Vec<String>> {
        self.lines.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Subscriber for Log {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut line = LogLine::default();
        event.record(&mut line);

        self.locked().push(line.0);
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}
