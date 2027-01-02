//! Compiled by `router_module.rs` as a module of `guarded.rs`: a client that leaves before its reply goes out.

use super::*;

/// More turns than the tasks of one request need to end.
const TURNS: usize = 100;

/// Sends a request of `served`, whose client leaves as soon as the app waits.
async fn leave(
    served: &Served,
    request: impl Future<Output = Result<Answer, Box<dyn Error>>>,
) -> TestResult {
    tokio::select! {
        answer = request => Err(format!("the client got the {} it left before", answer?.status).into()),
        () = served.shared.waits.notified() => Ok(()),
    }
}

/// Lets what the app still runs go on, and end.
async fn let_go_on(served: &Served) {
    served.shared.goes_on.notify_one();

    for _ in 0..TURNS {
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn a_client_gone_while_the_rights_are_asked_still_has_its_reply_stored() -> TestResult {
    let served = Served::start()?;

    leave(&served, change_title(&served, AWAITED_TASK, WEIGHED)).await?;
    let_go_on(&served).await;

    assert_eq!(served.handled(), ["updated"]);
    assert_eq!(served.store_calls(), ["begin", "complete"]);

    Ok(())
}

#[tokio::test]
async fn its_retry_is_given_the_stored_reply_and_the_handler_ran_once() -> TestResult {
    let served = Served::start()?;

    leave(&served, change_title(&served, AWAITED_TASK, WEIGHED)).await?;
    let_go_on(&served).await;

    let retry = change_title(&served, AWAITED_TASK, WEIGHED).await?;

    assert_eq!(served.handled(), ["updated"]);
    assert_eq!(retry.status, 200, "{}", retry.body);
    assert_eq!(retry.header(REPLAYED), Some("true"));
    assert_eq!(retry.body["effort"], EFFORT);

    Ok(())
}

#[tokio::test]
async fn a_retry_sent_while_the_rights_are_asked_is_the_409() -> TestResult {
    let served = Served::start()?;

    leave(&served, change_title(&served, AWAITED_TASK, WEIGHED)).await?;

    let retry = change_title(&served, AWAITED_TASK, WEIGHED);
    let retry = tokio::time::timeout(Duration::from_secs(5), retry).await??;

    assert_refused(&retry, 409, "api.idempotency_in_progress", None);
    assert_eq!(served.handled(), ["updated"]);

    Ok(())
}

#[tokio::test]
async fn a_client_gone_during_the_handler_frees_the_key() -> TestResult {
    let served = Served::start()?;

    leave(&served, served.create("waits")).await?;
    let_go_on(&served).await;

    assert_eq!(served.store_calls(), ["begin", "abandon"]);

    let retry = served.create("waits").await?;

    assert_eq!(retry.status, 201, "{}", retry.body);
    assert_eq!(retry.header(REPLAYED), None);
    assert_eq!(served.handled(), ["waits", "waits"]);

    Ok(())
}

#[tokio::test]
async fn a_right_hook_that_panics_is_the_500() -> TestResult {
    let served = Served::start()?;
    let answer = change_title(&served, PANICKING_TASK, WEIGHED).await?;

    assert_refused(&answer, 500, "api.internal", None);
    assert!(!answer.text.contains("effort"), "{}", answer.text);
    assert_eq!(
        answer.asked.last().map(String::as_str),
        Some("failed: the app's code panicked: no effort")
    );
    assert_eq!(served.store_calls(), ["begin", "abandon"]);

    Ok(())
}
