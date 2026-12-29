use std::any::TypeId;

use teloxide::types::Update;

use crate::{Handler, Router};

/// An update kind and the two ways of testing for it.
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    /// Identifies the kind.
    pub name: &'static str,
    /// Tests an update without cloning it.
    pub matches: fn(&Update) -> bool,
    /// Projects the update into the kind's payload.
    pub filter: fn() -> Handler,
}

/// A filter run once for a run of handlers with the same `id`.
#[derive(Clone, Copy, Debug)]
pub struct Group {
    /// Type of the parsed value.
    pub id: fn() -> TypeId,
    /// Builds the shared filter.
    pub filter: fn() -> Handler,
}

/// One collected handler registration; produced by the attribute macros.
pub struct Registration {
    /// The router this registration belongs to, matched by pointer identity.
    pub router: &'static Router,
    /// Sort key; higher priorities are branched earlier.
    pub priority: i32,
    /// `file:line:column` of the attribute; tie-breaker within a priority.
    pub location: (&'static str, u32, u32),
    /// The only update kind this handler accepts; `None` for any kind.
    pub kind: Option<Kind>,
    /// A leading filter that neighbouring handlers can share.
    pub group: Option<Group>,
    /// Branches the handler built by this registration onto the tree.
    pub build: fn(Handler) -> Handler,
}

inventory::collect!(Registration);

/// One collected router declaration; produced by `router!` so
/// [`discover_routers`](crate::discover_routers) can find them.
pub struct RouterRegistration {
    /// The declared router.
    pub router: &'static Router,
}

inventory::collect!(RouterRegistration);
