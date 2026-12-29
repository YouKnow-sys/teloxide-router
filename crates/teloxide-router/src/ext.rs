use crate::router::Node;
use crate::{Handler, Router};

/// `include_router` sugar on handlers, mirroring dptree's builder style.
///
/// ```
/// use teloxide_router::RouterExt;
/// use teloxide_router as txr;
///
/// txr::router!(ADMIN);
/// # #[txr::message(ADMIN)]
/// # async fn hi(_: teloxide::types::Message) -> txr::Result<()> { Ok(()) }
///
/// # #[tokio::main]
/// # async fn main() {
/// let handler = txr::entry().include_router(&ADMIN);
/// # drop(handler);
/// # }
/// ```
pub trait RouterExt {
    /// Branches the router's assembled handler tree into `self`; sugar for
    /// `self.branch(router.build())`.
    fn include_router(self, router: &'static Router) -> Self;

    /// Branches all the routers into `self` as one tree split by update kind,
    /// trying routers in iteration order.
    ///
    /// Unlike chaining [`include_router`](Self::include_router), which splits
    /// each router separately, this checks an update's kind once for all of them.
    fn include_routers(self, routers: impl IntoIterator<Item = &'static Router>) -> Self;
}

impl RouterExt for Handler {
    fn include_router(self, router: &'static Router) -> Self {
        self.branch(router.build())
    }

    fn include_routers(self, routers: impl IntoIterator<Item = &'static Router>) -> Self {
        self.branch(Node::root(routers).assemble())
    }
}
