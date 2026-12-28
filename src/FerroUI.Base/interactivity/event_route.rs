use super::{IRoutedEventArgs, Interactive, RoutedEvent, RoutedEventArgs, RoutingStrategies};
use crate::stored_call::Call2;
use crate::Ref;
use std::cell::RefCell;
use std::rc::Rc;

/// An event handler as stored on a route: invoked with the element the
/// handler is attached to and the args being routed.
pub type RouteHandler = Rc<dyn Fn(&Interactive, &dyn IRoutedEventArgs)>;

/// Internal handler representation: zero-capture closures and `fn` items are stored as a bare
/// function pointer (zero heap allocation, zero `Rc` refcount traffic), while capturing closures
/// share a single `Rc`.
#[derive(Clone)]
pub(crate) enum StoredRouteHandler {
    FnPtr(fn(&Interactive, &dyn IRoutedEventArgs)),
    /// A closure made here for a handler of its own args type.
    Typed(Rc<dyn for<'a, 'b> Call2<&'a Interactive, &'b dyn IRoutedEventArgs, ()>>),
    /// A closure that was given as it is.
    Shared(RouteHandler),
}

impl StoredRouteHandler {
    #[inline]
    pub(crate) fn invoke(&self, sender: &Interactive, args: &dyn IRoutedEventArgs) {
        match self {
            Self::FnPtr(f) => f(sender, args),
            Self::Typed(rc) => rc.run(sender, args),
            Self::Shared(rc) => rc(sender, args),
        }
    }
}

/// The handlers of one element, one after the other, or a marker without a handler where the element has none and the classes hear of it.
struct RouteItem {
    target: Ref<Interactive>,
    handler: Option<StoredRouteHandler>,
    routes: RoutingStrategies,
    handled_events_too: bool,
}

impl RouteItem {
    #[inline]
    fn marker(target: Ref<Interactive>) -> Self {
        Self { target, handler: None, routes: RoutingStrategies::empty(), handled_events_too: false }
    }
}

/// Releases what is on a route, one item after the other, the element before its handler, and leaves the list empty.
///
/// As `Vec::clear`, but for what an item without a handler costs. Where a panic would have to be cleaned up after, the compiler ends each item in a function
/// of its own or copies it first, so that the clean-up finds the rest of it. Here the clean-up finds the rest by its address.
fn let_go(route: &mut Vec<RouteItem>) {
    /// The items that are not released yet.
    struct Rest {
        next: *mut RouteItem,
        end: *mut RouteItem,
    }
    impl Drop for Rest {
        #[inline]
        fn drop(&mut self) {
            while self.next != self.end {
                let item = self.next;
                // SAFETY: the items up to the end are there, and each is released once: it is not of the rest any more.
                unsafe {
                    self.next = item.add(1);
                    std::ptr::drop_in_place(item);
                }
            }
        }
    }
    /// The handler of the item whose element is being released.
    struct HandlerOf(*mut RouteItem);
    impl Drop for HandlerOf {
        #[inline]
        fn drop(&mut self) {
            // SAFETY: the handler is released here alone, and once.
            unsafe {
                let handler = &raw mut (*self.0).handler;
                if (*handler).is_some() {
                    std::ptr::drop_in_place(handler);
                }
            }
        }
    }

    let items = route.as_mut_ptr_range();
    // SAFETY: nothing of the items is in the list from here on, so nobody else releases them, and what is released as they go cannot come to the list.
    unsafe { route.set_len(0) };
    let mut rest = Rest { next: items.start, end: items.end };
    while rest.next != rest.end {
        let item = rest.next;
        // SAFETY: as above; the element and the handler are all that an item has to release.
        unsafe {
            rest.next = item.add(1);
            let _handler = HandlerOf(item);
            std::ptr::drop_in_place(&raw mut (*item).target);
        }
    }
}

/// The number of route lists kept for reuse. Raises nest (a handler raising
/// another event), so more than one list can be in use at a time.
const POOL_SIZE: usize = 8;

/// The initial capacity of a route list.
const INITIAL_CAPACITY: usize = 16;

crate::ferro_thread_local! {
    static POOL: RefCell<Vec<Vec<RouteItem>>> = const { RefCell::new(Vec::new()) };
}

#[cfg(test)]
crate::ferro_thread_local! {
    /// How many routes got a list of handlers.
    pub(crate) static LISTS_RENTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many entries of routes the passes of events went over.
    pub(crate) static VISITED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn rent() -> Vec<RouteItem> {
    #[cfg(test)]
    LISTS_RENTED.set(LISTS_RENTED.get() + 1);
    POOL.with(|pool| pool.borrow_mut().pop()).unwrap_or_else(|| Vec::with_capacity(INITIAL_CAPACITY))
}

fn give_back(mut route: Vec<RouteItem>) {
    // Dropping the items releases element references and can therefore run
    // arbitrary drop code: do it before touching the pool.
    let_go(&mut route);
    if route.capacity() > 256 {
        route.shrink_to(64);
    }
    let _ = POOL.try_with(|pool| {
        let mut pool = pool.borrow_mut();
        if pool.len() < POOL_SIZE {
            pool.push(route);
        }
    });
}

/// Holds the route for a routed event and supports raising an event on that
/// route.
///
/// The list of handlers is taken from a per-thread pool and returned to it
/// when the route is dropped (or [disposed](Self::dispose)), so raising an
/// event does not allocate once the pool is warm.
pub struct EventRoute {
    event: RoutedEvent,
    route: Option<Vec<RouteItem>>,
    /// The routes any handler on the list listens to.
    handler_routes: RoutingStrategies,
}

impl EventRoute {
    /// Creates a route for a routed event.
    pub fn new<T: ?Sized>(e: &RoutedEvent<T>) -> Self {
        Self { event: e.as_routed_event(), route: None, handler_routes: RoutingStrategies::empty() }
    }

    /// Whether the route has any handlers.
    pub fn has_handlers(&self) -> bool {
        self.route.as_ref().is_some_and(|route| !route.is_empty())
    }

    /// Adds a handler to the route.
    pub fn add(
        &mut self,
        target: &Ref<Interactive>,
        handler: RouteHandler,
        routes: RoutingStrategies,
        handled_events_too: bool,
    ) {
        self.add_handlers_of(target, std::iter::once((&StoredRouteHandler::Shared(handler), routes, handled_events_too)));
    }

    /// Adds the handlers of an element.
    #[inline]
    pub(crate) fn add_handlers_of<'a>(
        &mut self,
        target: &Ref<Interactive>,
        handlers: impl ExactSizeIterator<Item = (&'a StoredRouteHandler, RoutingStrategies, bool)>,
    ) {
        let handler_routes = &mut self.handler_routes;
        let route = match &mut self.route {
            Some(route) => route,
            none => none.insert(rent()),
        };
        route.extend(handlers.map(|(handler, routes, handled_events_too)| {
            *handler_routes |= routes;
            RouteItem { target: target.clone(), handler: Some(handler.clone()), routes, handled_events_too }
        }));
    }

    /// Adds a class handler to the route: a marker that makes the class
    /// handlers of the event run for `target`.
    pub fn add_class_handler(&mut self, target: &Ref<Interactive>) {
        self.add_marker(target.clone());
    }

    /// As [`add_class_handler`](Self::add_class_handler), with a handle that is given away. It is written where it stays: a push would make the item first, as it
    /// may have to find room.
    #[inline(always)]
    pub(crate) fn add_marker(&mut self, target: Ref<Interactive>) {
        self.route.get_or_insert_with(rent).extend(std::iter::once_with(|| RouteItem::marker(target)));
    }

    /// Raises an event along the route.
    pub fn raise_event(&self, source: &Ref<Interactive>, e: &dyn IRoutedEventArgs) {
        let state = e.as_routed_event_args();
        state.set_source(source);

        let strategies = self.event.routing_strategies();

        if strategies == RoutingStrategies::DIRECT {
            self.raise_event_impl(RoutingStrategies::DIRECT, e, state);
        } else {
            for pass in [RoutingStrategies::TUNNEL, RoutingStrategies::BUBBLE] {
                if strategies.contains(pass) {
                    self.raise_event_impl(pass, e, state);
                }
            }
        }
    }

    /// Releases the route's handler list back to the pool.
    pub fn dispose(&mut self) {
        self.handler_routes = RoutingStrategies::empty();
        if let Some(route) = self.route.take() {
            give_back(route);
        }
    }

    /// Delivers the local snapshot assembled by `Interactive::raise_event_local`.
    pub(crate) fn raise_event_local(&self, source: &Ref<Interactive>, e: &dyn IRoutedEventArgs) {
        let state = e.as_routed_event_args();
        state.set_source(source);
        state.set_route(RoutingStrategies::DIRECT);
        if let Some(route) = &self.route {
            self.event.invoke_raised(source, e, state);
            for entry in route {
                if let Some(handler) = &entry.handler {
                    handler.invoke(source, e);
                }
            }
        }
        self.event.invoke_route_finished(e);
    }

    /// Raises a direct event that only the class handlers of `target` hear: a route of one marker, without a list.
    pub(crate) fn raise_to_classes(event: &RoutedEvent, target: Ref<Interactive>, e: &dyn IRoutedEventArgs) {
        let state = e.as_routed_event_args();
        state.set_source(&target);
        state.set_route(RoutingStrategies::DIRECT);
        let marker = RouteItem::marker(target);
        Self::raise_along(event, RoutingStrategies::empty(), std::slice::from_ref(&marker), RoutingStrategies::DIRECT, e, state);
        event.invoke_route_finished(e);
    }

    #[inline]
    fn raise_event_impl(&self, pass: RoutingStrategies, e: &dyn IRoutedEventArgs, state: &RoutedEventArgs) {
        state.set_route(pass);
        if let Some(route) = &self.route {
            Self::raise_along(&self.event, self.handler_routes, route, pass, e, state);
        }
        self.event.invoke_route_finished(e);
    }

    /// `state`: that of `e`, which is asked for it once for all elements of the route.
    fn raise_along(
        event: &RoutedEvent,
        handler_routes: RoutingStrategies,
        route: &[RouteItem],
        route_strategy: RoutingStrategies,
        e: &dyn IRoutedEventArgs,
        state: &RoutedEventArgs,
    ) {
        // Nothing on the route and no class handler listens to this pass, so nothing runs in it, a handler that would add one
        // included: the targets are not visited (not from upstream; desktop-performance.md, section 9.28). A pointer event is
        // registered for both passes and is almost always heard in one.
        if !(handler_routes | event.class_handler_routes()).intersects(route_strategy) {
            return;
        }

        // Past either end of the route there is no entry.
        let (mut index, step) = if route_strategy == RoutingStrategies::TUNNEL { (route.len().wrapping_sub(1), usize::MAX) } else { (0, 1) };
        let mut last_target: Option<&Ref<Interactive>> = None;

        while let Some(entry) = route.get(index) {
            index = index.wrapping_add(step);
            #[cfg(test)]
            VISITED.set(VISITED.get() + 1);

            // If we've got to a new control then call any `raised` listeners
            // (the class handlers).
            if last_target != Some(&entry.target) {
                // If this is a direct event and we've already raised events
                // then we're finished before notifying any second target.
                if route_strategy == RoutingStrategies::DIRECT && last_target.is_some() {
                    return;
                }

                event.invoke_raised(&entry.target, e, state);
                state.set_route(route_strategy);

                last_target = Some(&entry.target);
            }

            // Raise the event handler.
            if let Some(handler) = &entry.handler {
                if entry.routes.contains(route_strategy) && (!state.handled() || entry.handled_events_too) {
                    handler.invoke(&entry.target, e);
                    state.set_route(route_strategy);
                }
            }
        }
    }
}

impl Drop for EventRoute {
    fn drop(&mut self) {
        self.dispose();
    }
}
