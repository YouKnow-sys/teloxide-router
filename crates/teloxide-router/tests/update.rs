//! The `update` catch-all attribute.

#[allow(dead_code)]
mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use teloxide::types::{Message, Update};
use teloxide_router as txr;
use txr::RouterExt;

txr::router!(CATCH_ALL);

#[txr::update(CATCH_ALL)]
async fn catch_all(update: Update) -> txr::Result<()> {
    let _ = &update;
    Ok(())
}

#[tokio::test]
async fn catches_updates_of_any_kind() {
    let h = CATCH_ALL.build();
    assert!(common::handled(&h, common::MSG).await);
    assert!(common::handled(&h, common::INLINE).await);
}

// A kind-specific handler takes precedence; the catch-all is the fallback.
// Only the fallback test records, so no serial guard is needed.

txr::router!(WITH_FALLBACK);

#[txr::message(WITH_FALLBACK, priority = 1)]
async fn only_messages(_: Message) -> txr::Result<()> {
    common::record("message");
    Ok(())
}

#[txr::update(WITH_FALLBACK, filter = |_u: Update| true)]
async fn fallback(_: Update) -> txr::Result<()> {
    common::record("fallback");
    Ok(())
}

#[tokio::test]
async fn catch_all_serves_as_the_fallback() {
    let h = WITH_FALLBACK.build();

    assert!(common::handled(&h, common::MSG).await);
    assert_eq!(common::take(), ["message"]);

    assert!(common::handled(&h, common::CALLBACK).await);
    assert_eq!(common::take(), ["fallback"]);
}

// Splitting by kind must not run a catch-all twice. A counter of its own keeps
// this test clear of the shared record log.

static CATCH_ALL_RUNS: AtomicUsize = AtomicUsize::new(0);

txr::router!(ONLY_MESSAGES);
txr::router!(FALLS_THROUGH);

#[txr::message(ONLY_MESSAGES, filter = |_: Message| false)]
async fn never(_: Message) -> txr::Result<()> {
    Ok(())
}

#[txr::update(FALLS_THROUGH, filter = |_: Update| { CATCH_ALL_RUNS.fetch_add(1, Ordering::SeqCst); false })]
async fn rejected_catch_all() -> txr::Result<()> {
    Ok(())
}

#[tokio::test]
async fn catch_all_runs_once_per_update() {
    let h = txr::entry().include_routers([&ONLY_MESSAGES, &FALLS_THROUGH]);

    // A kind with its own branch, then one without.
    for (upd, total) in [(common::MSG, 1), (common::INLINE, 2)] {
        assert!(!common::handled(&h, upd).await);
        assert_eq!(CATCH_ALL_RUNS.load(Ordering::SeqCst), total);
    }
}
