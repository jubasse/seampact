//! A `tracing` subscriber that keeps what the runtime logs, and the span it logs it in.

use std::fmt::{self, Write};
use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError};

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};
use tracing_core::span::Current;

/// One line per event: the span it is logged in, if any, the fields, then the message.
#[derive(Clone, Default)]
pub struct Log {
    lines: Arc<Mutex<Vec<String>>>,
    spans: Arc<Mutex<Spans>>,
}

/// The spans made so far, the id of each its place from 1, and those entered now.
#[derive(Default)]
struct Spans {
    made: Vec<&'static Metadata<'static>>,
    entered: Vec<Id>,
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

    fn spans(&self) -> MutexGuard<'_, Spans> {
        self.spans.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn entered_span(&self) -> Option<(Id, &'static Metadata<'static>)> {
        let spans = self.spans();
        let id = spans.entered.last()?.clone();
        let place = usize::try_from(id.into_u64() - 1).ok()?;
        let metadata = *spans.made.get(place)?;

        Some((id, metadata))
    }
}

impl Subscriber for Log {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, attributes: &Attributes<'_>) -> Id {
        let mut spans = self.spans();
        spans.made.push(attributes.metadata());

        Id::from_u64(spans.made.len() as u64)
    }

    fn record(&self, _: &Id, _: &Record<'_>) {}

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut line = LogLine::default();

        if let Some((_, span)) = self.entered_span() {
            line.0 = format!("span={} ", span.name());
        }

        event.record(&mut line);

        self.locked().push(line.0);
    }

    fn enter(&self, id: &Id) {
        self.spans().entered.push(id.clone());
    }

    fn exit(&self, _: &Id) {
        self.spans().entered.pop();
    }

    fn current_span(&self) -> Current {
        match self.entered_span() {
            Some((id, metadata)) => Current::new(id, metadata),
            None => Current::none(),
        }
    }
}
