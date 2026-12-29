//! How routers are split by update kind and command.
//! Run on a current-thread runtime, so the serial guard cannot deadlock.
#![allow(clippy::await_holding_lock)]

#[allow(dead_code)]
mod common;

use std::sync::atomic::{AtomicBool, Ordering};

use teloxide::types::{CallbackQuery, Message, Update};
use teloxide::utils::command::BotCommands;
use teloxide_router::{self as txr, RouterExt};

#[derive(BotCommands, Clone)]
#[command(rename_rule = "lowercase")]
enum Cmd {
    A,
    B,
}

fn seen(_: Update) {
    common::record("adapter");
}

txr::router!(LOGGED, inspect = seen);

#[txr::message(LOGGED, command = Cmd::A, priority = 3)]
async fn a(_: Message) -> txr::Result {
    common::record("a");
    Ok(())
}

#[txr::message(LOGGED, priority = 2, filter = |m: Message| m.text() == Some("/b"))]
async fn text_b(_: Message) -> txr::Result {
    common::record("text_b");
    Ok(())
}

#[txr::message(LOGGED, command = Cmd::B, priority = 1)]
async fn b(_: Message) -> txr::Result {
    common::record("b");
    Ok(())
}

#[tokio::test]
async fn grouping_keeps_priority_order_and_skips_other_kinds() {
    let _ser = common::serial();
    let h = LOGGED.build();

    assert!(common::handled(&h, &common::msg_with_text("/a")).await);
    assert_eq!(common::take(), ["adapter", "a"]);

    assert!(common::handled(&h, &common::msg_with_text("/b")).await);
    assert_eq!(common::take(), ["adapter", "text_b"]);

    assert!(!common::handled(&h, common::CALLBACK).await);
    assert!(common::take().is_empty());
}

txr::router!(MIXED);

#[txr::update(MIXED, priority = 1, filter = |u: Update| u.from().is_some())]
async fn any_first(_: Update) -> txr::Result {
    common::record("any");
    Ok(())
}

#[txr::callback_query(MIXED)]
async fn callback(_: CallbackQuery) -> txr::Result {
    common::record("callback");
    Ok(())
}

#[tokio::test]
async fn catch_all_keeps_its_priority_in_every_kind() {
    let _ser = common::serial();
    let h = MIXED.build();

    assert!(common::handled(&h, common::CALLBACK).await);
    assert_eq!(common::take(), ["any"]);

    assert!(common::handled(&h, common::INLINE).await);
    assert_eq!(common::take(), ["any"]);
}

txr::router!(EMPTY, inspect = seen);

#[tokio::test]
async fn a_router_without_handlers_can_still_be_included() {
    let _ser = common::serial();
    let h = txr::entry().include_router(&EMPTY);

    assert!(!common::handled(&h, common::CALLBACK).await);
    assert!(common::take().is_empty());
}

fn once() -> impl Fn(Update) -> bool + Send + Sync + 'static {
    let used = AtomicBool::new(false);
    move |_: Update| !used.swap(true, Ordering::SeqCst)
}

txr::router!(ONCE, filter = once());

#[txr::message(ONCE)]
async fn once_message(_: Message) -> txr::Result {
    Ok(())
}

#[txr::callback_query(ONCE)]
async fn once_callback(_: CallbackQuery) -> txr::Result {
    Ok(())
}

txr::router!(ONCE_CATCH_ALL);

#[txr::update(ONCE_CATCH_ALL, filter = once())]
async fn once_any(_: Update) -> txr::Result {
    Ok(())
}

#[txr::message(ONCE_CATCH_ALL, filter = |_m: Message| false)]
async fn never(_: Message) -> txr::Result {
    Ok(())
}

#[tokio::test]
async fn stateful_adapters_are_shared_between_kinds() {
    for router in [&ONCE, &ONCE_CATCH_ALL] {
        let h = router.build();
        assert!(common::handled(&h, common::MSG).await);
        assert!(!common::handled(&h, common::CALLBACK).await);
    }
}
