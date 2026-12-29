use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::fmt;

use teloxide::dptree::{self, HandlerDescription};
use teloxide::types::Update;

use crate::registration::{Kind, Registration, RouterRegistration};
use crate::{Handler, entry};

/// A group of handlers assembled by [`Router::build`].
///
/// Routers are declared with the `router!` macro, which also creates the
/// `static` they live in: construction is not public, so every router is a
/// single, address-stable object.
///
/// ```
/// use teloxide_router as txr;
///
/// txr::router!(ROUTER);
/// # #[txr::message(ROUTER)]
/// # async fn hi(_: teloxide::types::Message) -> txr::Result<()> { Ok(()) }
///
/// # #[tokio::main]
/// # async fn main() {
/// let handler = ROUTER.build();
/// // pass `handler` to `Dispatcher::builder`, or dispatch updates yourself
/// # drop(handler);
/// # }
/// ```
pub struct Router {
    pub(crate) location: (&'static str, u32, u32),
    setup: fn(Handler) -> Handler,
    children: &'static [&'static Router],
    priority: i32,
}

impl Router {
    pub(crate) const fn new(
        location: (&'static str, u32, u32),
        setup: fn(Handler) -> Handler,
        children: &'static [&'static Router],
        priority: i32,
    ) -> Self {
        Self {
            location,
            setup,
            children,
            priority,
        }
    }

    /// Assembles this router's handler tree.
    ///
    /// This router's own adapters from `router!` run first, then child
    /// routers' trees are branched in `include` order, and finally this
    /// router's registered handlers are branched sorted by priority (higher
    /// first) and, on ties, by `file:line:column`. A parent's fallback handler
    /// therefore runs last.
    ///
    /// The tree is split by update kind, so a router's adapters only run for
    /// kinds that it or its children have handlers for. Neighbouring handlers
    /// whose first key is a `command` of the same enum share one parse.
    ///
    /// # Panics
    ///
    /// Panics if this router transitively includes itself, naming both
    /// routers locations. Including the same router twice through unrelated
    /// branches (a diamond) is allowed and not deduplicated.
    #[must_use]
    pub fn build(&'static self) -> Handler {
        crate::wasm::run_ctors();
        Node::collect(self, &mut Vec::new()).assemble()
    }
}

/// A router with its registrations resolved, before it is turned into a tree.
pub(crate) struct Node {
    // Built once and cloned into each kind's tree, so stateful adapters keep
    // one state.
    adapters: Handler,
    children: Vec<Node>,
    registrations: Vec<Entry>,
}

struct Entry {
    registration: &'static Registration,
    catch_all: Option<Handler>,
}

impl Entry {
    fn new(registration: &'static Registration) -> Self {
        let catch_all = registration
            .kind
            .is_none()
            .then(|| (registration.build)(entry()));

        Self {
            registration,
            catch_all,
        }
    }

    fn branch_onto(&self, handler: Handler) -> Handler {
        match &self.catch_all {
            Some(built) => handler.branch(built.clone()),
            None => (self.registration.build)(handler),
        }
    }
}

impl Node {
    /// A node with no adapters or handlers of its own.
    pub(crate) fn root(routers: impl IntoIterator<Item = &'static Router>) -> Self {
        crate::wasm::run_ctors();
        Self {
            adapters: entry(),
            children: routers
                .into_iter()
                .map(|router| Self::collect(router, &mut Vec::new()))
                .collect(),
            registrations: Vec::new(),
        }
    }

    fn collect(router: &'static Router, stack: &mut Vec<&'static Router>) -> Self {
        if let Some(includer) = stack.last()
            && stack.iter().any(|r| std::ptr::eq(*r, router))
        {
            panic!(
                "router cycle: router at {} is included again by {}; routers must not include themselves cyclically",
                loc(router.location),
                loc(includer.location),
            );
        }
        stack.push(router);
        let children = router
            .children
            .iter()
            .map(|&child| Self::collect(child, stack))
            .collect();

        // inventory's iteration order is unspecified; the sort makes dispatch
        // order deterministic.
        let mut registrations: Vec<&Registration> = inventory::iter::<Registration>
            .into_iter()
            .filter(|r| std::ptr::eq(r.router, router))
            .collect();
        registrations.sort_by_key(|r| (Reverse(r.priority), r.location));
        stack.pop();

        Self {
            adapters: (router.setup)(entry()),
            children,
            registrations: registrations.into_iter().map(Entry::new).collect(),
        }
    }

    /// Splits the tree by update kind, so an update only visits handlers that
    /// can accept it.
    pub(crate) fn assemble(&self) -> Handler {
        let mut kinds = BTreeMap::new();
        let mut has_catch_all = false;
        self.scan(&mut kinds, &mut has_catch_all);

        let mut root = entry();
        for kind in kinds.values() {
            if let Some(tree) = self.tree(Some(kind.name)) {
                root = root.branch((kind.filter)().chain(tree));
            }
        }

        if has_catch_all && let Some(tree) = self.tree(None) {
            let covered: Vec<_> = kinds.values().map(|kind| kind.matches).collect();
            let rest = dptree::filter(move |update: Update| !covered.iter().any(|m| m(&update)));
            root = root.branch(rest.chain(tree));
        }

        if kinds.is_empty() && !has_catch_all {
            // An empty `entry()` cannot be branched into a parent.
            return dptree::filter_with_description(HandlerDescription::entry(), || false);
        }

        root
    }

    fn scan(&self, kinds: &mut BTreeMap<&'static str, Kind>, has_catch_all: &mut bool) {
        for e in &self.registrations {
            match e.registration.kind {
                Some(kind) => {
                    kinds.insert(kind.name, kind);
                }
                None => *has_catch_all = true,
            }
        }

        for child in &self.children {
            child.scan(kinds, has_catch_all);
        }
    }

    /// The part of this router reachable by updates of `kind`, or by updates
    /// of no registered kind when `None`.
    fn tree(&self, kind: Option<&str>) -> Option<Handler> {
        let children: Vec<Handler> = self
            .children
            .iter()
            .filter_map(|child| child.tree(kind))
            .collect();

        let registrations: Vec<&Entry> = self
            .registrations
            .iter()
            .filter(|e| e.registration.kind.is_none_or(|k| Some(k.name) == kind))
            .collect();

        if children.is_empty() && registrations.is_empty() {
            return None;
        }

        let mut handler = children
            .into_iter()
            .fold(self.adapters.clone(), Handler::branch);

        // Only neighbours are merged, which keeps the priority order intact.
        let same_group = |a: &&Entry, b: &&Entry| {
            matches!(
                (a.registration.group, b.registration.group),
                (Some(a), Some(b)) if (a.id)() == (b.id)()
            )
        };

        for run in registrations.chunk_by(same_group) {
            handler = match run[0].registration.group {
                Some(group) => {
                    let shared = run.iter().fold((group.filter)(), |h, e| e.branch_onto(h));
                    handler.branch(shared)
                }
                None => run.iter().fold(handler, |h, e| e.branch_onto(h)),
            };
        }

        Some(handler)
    }
}

fn loc(location: (&'static str, u32, u32)) -> String {
    format!("{}:{}:{}", location.0, location.1, location.2)
}

/// Returns the registered routers that no other router includes, ordered by
/// `priority` (higher first), then by declaration position.
///
/// Included routers are left out because their parent builds them together
/// with its own handlers.
///
/// ```
/// use teloxide_router as txr;
///
/// txr::router!(NESTED);
/// txr::router!(ROOT, include = [&NESTED]);
///
/// # fn main() {
/// let roots = txr::discover_routers();
/// assert!(roots.iter().any(|r| std::ptr::eq(*r, &ROOT)));
/// assert!(roots.iter().all(|r| !std::ptr::eq(*r, &NESTED)));
/// # }
/// ```
#[must_use]
pub fn discover_routers() -> Vec<&'static Router> {
    crate::wasm::run_ctors();

    let mut routers: Vec<&'static Router> = inventory::iter::<RouterRegistration>
        .into_iter()
        .map(|registration| registration.router)
        .collect();

    let included: HashSet<*const Router> = routers
        .iter()
        .flat_map(|router| router.children.iter())
        .map(|&child| std::ptr::from_ref(child))
        .collect();

    routers.retain(|&router| !included.contains(&std::ptr::from_ref(router)));
    routers.sort_by_key(|router| (Reverse(router.priority), router.location));
    routers
}

impl fmt::Debug for Router {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Router")
            .field("location", &loc(self.location))
            .field("children", &self.children.len())
            .field("priority", &self.priority)
            .finish_non_exhaustive()
    }
}
