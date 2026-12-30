//! The log the other tests read keeps an event whatever thread met it first.

mod event_log;

use std::thread;

use event_log::Log;

fn log_the_event() {
    tracing::error!("late");
}

#[test]
fn an_event_first_met_by_a_thread_without_a_log_is_still_captured() {
    let log = Log::default();

    log.capture(|| {
        thread::scope(|scope| {
            scope.spawn(log_the_event);
        });

        log_the_event();
    });

    let lines = log.lines();

    assert_eq!(lines.len(), 1, "{lines:?}");
}
