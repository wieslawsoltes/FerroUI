use super::event_route::StoredRouteHandler;
use super::{EventRoute, IRoutedEventArgs, RouteHandler, RoutedEvent, RoutingStrategies};
use crate::metadata::MarkupDelegate;
use crate::BoxedValue;
use crate::layout::{Layoutable, LayoutableImpl};
use crate::utilities::RareCell;
use crate::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StyledElementImpl, VisualImpl,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Identifies a handler added with [`Interactive::add_handler`], for
/// [`Interactive::remove_handler`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RoutedEventHandlerToken(u64);

struct EventSubscription {
    token: RoutedEventHandlerToken,
    handler: StoredRouteHandler,
    routes: RoutingStrategies,
    handled_events_too: bool,
}

struct EventSubscriptions {
    routed_event: RoutedEvent,
    subscriptions: Vec<EventSubscription>,
}

impl Drop for EventSubscriptions {
    /// The handlers that go away with their interactive leave the event's
    /// count of instance handlers.
    fn drop(&mut self) {
        self.routed_event.note_instance_handlers_removed(self.subscriptions.len());
    }
}

crate::ferro_thread_local! {
    static TOTAL_HANDLERS_COUNT: Cell<usize> = const { Cell::new(0) };
    static NEXT_TOKEN: Cell<u64> = const { Cell::new(1) };
}

/// Base class for objects that raise routed events.
#[repr(C)]
pub struct Interactive {
    base: Layoutable,
    /// The handlers of the routed events of the instance, made with the first one. Not upstream
    /// (section 9.107): most elements have none, and the list in the element was 32 bytes.
    event_handlers: RareCell<RefCell<Vec<EventSubscriptions>>>,
}

impl Interactive {
    #[doc(hidden)]
    pub const __KIND: u16 = crate::type_kinds::INTERACTIVE;
}

ferro_class! {
    Interactive: Layoutable, virtuals InteractiveImpl: LayoutableImpl {
        /// The interactive parent of the object for bubbling and tunneling
        /// events. By default this is the visual parent, when it is an
        /// interactive.
        fn interactive_parent(this) -> Option<Ref<Interactive>>;
    }
}
crate::ferro_class_info!(Interactive { new: Interactive::new });

ferro_impl_classes!(Interactive: FerroObjectImpl, StyledElementImpl, VisualImpl, LayoutableImpl);

#[crate::ferro_override]
impl InteractiveImpl for Interactive {
    fn interactive_parent(this: &Self) -> Option<Ref<Interactive>> {
        this.visual_parent().and_then(|parent| parent.downcast::<Interactive>().ok())
    }
}

impl Interactive {
    /// The routes a handler listens to unless specified otherwise: the
    /// direct and bubble routes.
    pub const DEFAULT_ROUTES: RoutingStrategies = RoutingStrategies::DIRECT.union(RoutingStrategies::BUBBLE);

    // Kept out of line, with `Layoutable::construct` inlined into it: the code layout every
    // element construction ran with before #567 added handler methods to this file, which made
    // the compiler inline this into its callers instead (+2.3 % instructions mounting list
    // controls in the gate).
    crate::ferro_construct!(#[inline(never)] Interactive { base: Layoutable::construct(), event_handlers: RareCell::new() });

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// The number of handlers currently attached to all interactives of the
    /// current thread.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn total_handlers_count() -> usize {
        TOTAL_HANDLERS_COUNT.get()
    }

    /// Adds a handler for a routed event, listening to the direct and
    /// bubble routes of unhandled events.
    ///
    /// Returns a token for [`remove_handler`](Self::remove_handler).
    pub fn add_handler<TEventArgs: IRoutedEventArgs>(
        &self,
        routed_event: &RoutedEvent<TEventArgs>,
        handler: impl Fn(&Interactive, &TEventArgs) + 'static,
    ) -> RoutedEventHandlerToken {
        self.add_handler_with(routed_event, handler, Self::DEFAULT_ROUTES, false)
    }

    /// Adds a handler for a routed event.
    ///
    /// `routes` selects the routing strategies to listen to, and
    /// `handled_events_too` whether the handler is also invoked for events
    /// that are already handled. The handler receives the element it is
    /// attached to and the event args.
    pub fn add_handler_with<TEventArgs: IRoutedEventArgs>(
        &self,
        routed_event: &RoutedEvent<TEventArgs>,
        handler: impl Fn(&Interactive, &TEventArgs) + 'static,
        routes: RoutingStrategies,
        handled_events_too: bool,
    ) -> RoutedEventHandlerToken {
        // The event's args type is `TEventArgs` by construction, so the
        // conversion below cannot fail for args accepted by `raise_event`.
        self.add_handler_as::<TEventArgs, TEventArgs>(routed_event, handler, routes, handled_events_too)
    }

    /// Adds a handler that may fail, listening to the direct and bubble routes
    /// of unhandled events: its error goes to
    /// [`Dispatcher::raise_unhandled_exception`](crate::threading::Dispatcher::raise_unhandled_exception)
    /// and, when a handler of the dispatcher handles it, the route goes on
    /// (#567). A handler fails by returning its error, not by panicking.
    ///
    /// Returns a token for [`remove_handler`](Self::remove_handler).
    pub fn add_fallible_handler<TEventArgs, E>(
        &self,
        routed_event: &RoutedEvent<TEventArgs>,
        handler: impl Fn(&Interactive, &TEventArgs) -> Result<(), E> + 'static,
    ) -> RoutedEventHandlerToken
    where
        TEventArgs: IRoutedEventArgs,
        E: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        self.add_fallible_handler_with(routed_event, handler, Self::DEFAULT_ROUTES, false)
    }

    /// [`add_fallible_handler`](Self::add_fallible_handler) with the routes and
    /// whether handled events are seen, as [`add_handler_with`](Self::add_handler_with).
    pub fn add_fallible_handler_with<TEventArgs, E>(
        &self,
        routed_event: &RoutedEvent<TEventArgs>,
        handler: impl Fn(&Interactive, &TEventArgs) -> Result<(), E> + 'static,
        routes: RoutingStrategies,
        handled_events_too: bool,
    ) -> RoutedEventHandlerToken
    where
        TEventArgs: IRoutedEventArgs,
        E: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        let handler = move |sender: &Interactive, args: &TEventArgs| {
            if let Err(error) = handler(sender, args) {
                crate::threading::Dispatcher::current_dispatcher().raise_unhandled_exception(error);
            }
        };
        self.add_handler_with(routed_event, handler, routes, handled_events_too)
    }

    /// Adds a handler written against args type `THandlerArgs` to any
    /// routed event whose args type is `THandlerArgs` or derives from it.
    ///
    /// This is how a handler taking the base
    /// [`RoutedEventArgs`](super::RoutedEventArgs) is attached to an event
    /// with more specific args, and how handlers are attached to an untyped
    /// [`RoutedEvent`].
    ///
    /// Panics if the event's args type does not derive from `THandlerArgs`.
    pub fn add_handler_as<THandlerArgs: IRoutedEventArgs, TEventArgs: ?Sized>(
        &self,
        routed_event: &RoutedEvent<TEventArgs>,
        handler: impl Fn(&Interactive, &THandlerArgs) + 'static,
        routes: RoutingStrategies,
        handled_events_too: bool,
    ) -> RoutedEventHandlerToken {
        let untyped = routed_event.as_routed_event();
        if !untyped.event_args_is::<THandlerArgs>() {
            handler_cannot_be_attached(crate::type_names::type_name::<THandlerArgs>(), untyped);
        }
        let stored = make_stored_route_handler::<THandlerArgs, _>(handler);
        self.add_erased_handler(untyped, stored, routes, handled_events_too)
    }

    /// Adds an untyped handler for a routed event: what markup attaches for
    /// an event attribute.
    ///
    /// The handler is called with two untyped values: the element it is
    /// attached to (a `Ref<Interactive>`) and a shared handle to the event
    /// args (an `Rc<dyn IRoutedEventArgs>`, see
    /// [`IRoutedEventArgs::share`]). The handle refers to the live args:
    /// marking it as handled marks the event as handled for the handlers
    /// further along the route.
    pub fn add_handler_untyped<TEventArgs: ?Sized>(
        &self,
        routed_event: &RoutedEvent<TEventArgs>,
        handler: MarkupDelegate,
        routes: RoutingStrategies,
        handled_events_too: bool,
    ) -> RoutedEventHandlerToken {
        self.add_markup_handler(routed_event.as_routed_event(), handler, routes, handled_events_too)
    }

    fn add_markup_handler(
        &self,
        routed_event: RoutedEvent,
        handler: MarkupDelegate,
        routes: RoutingStrategies,
        handled_events_too: bool,
    ) -> RoutedEventHandlerToken {
        let adapter = Rc::new(move |sender: &Interactive, args: &dyn IRoutedEventArgs| {
            let sender: BoxedValue = Rc::new(sender.to_ref());
            let args: BoxedValue = Rc::new(args.share());
            handler.invoke(&[Some(sender), Some(args)]);
        });

        self.add_erased_handler(routed_event, StoredRouteHandler::Typed(adapter), routes, handled_events_too)
    }

    /// Adds an already adapted handler for a routed event.
    #[inline]
    pub fn add_route_handler<TEventArgs: ?Sized>(
        &self,
        routed_event: &RoutedEvent<TEventArgs>,
        handler: RouteHandler,
        routes: RoutingStrategies,
        handled_events_too: bool,
    ) -> RoutedEventHandlerToken {
        self.add_erased_handler(routed_event.as_routed_event(), StoredRouteHandler::Shared(handler), routes, handled_events_too)
    }

    fn add_erased_handler(
        &self,
        routed_event: RoutedEvent,
        handler: StoredRouteHandler,
        routes: RoutingStrategies,
        handled_events_too: bool,
    ) -> RoutedEventHandlerToken {
        let token = RoutedEventHandlerToken(NEXT_TOKEN.get());
        NEXT_TOKEN.set(token.0 + 1);

        let subscription = EventSubscription { token, handler, routes, handled_events_too };
        self.add_event_subscription(routed_event, subscription);
        token
    }

    /// Removes a handler for a routed event. Returns whether the handler was
    /// attached.
    #[inline]
    pub fn remove_handler<TEventArgs: ?Sized>(
        &self,
        routed_event: &RoutedEvent<TEventArgs>,
        handler: RoutedEventHandlerToken,
    ) -> bool {
        self.remove_erased_handler(routed_event.as_routed_event(), handler)
    }

    fn remove_erased_handler(&self, routed_event: RoutedEvent, handler: RoutedEventHandlerToken) -> bool {
        // The removed subscription is dropped after the borrow is released:
        // dropping a handler can run arbitrary code.
        let removed = {
            let Some(event_handlers) = self.event_handlers.get() else { return false };
            let mut event_handlers = event_handlers.borrow_mut();
            event_handlers.iter_mut().find(|entry| entry.routed_event == routed_event).and_then(|entry| {
                let index = entry.subscriptions.iter().rposition(|s| s.token == handler)?;
                Some(entry.subscriptions.remove(index))
            })
        };

        if removed.is_some() {
            TOTAL_HANDLERS_COUNT.set(TOTAL_HANDLERS_COUNT.get() - 1);
            routed_event.note_instance_handlers_removed(1);
        }
        removed.is_some()
    }

    /// Raises a routed event.
    ///
    /// Panics if the args have no routed event.
    pub fn raise_event(&self, e: &dyn IRoutedEventArgs) {
        let Some(routed_event) = e.routed_event() else {
            crate::refuse!(Argument, return, "Cannot raise an event whose RoutedEvent is null.");
        };

        // Of a direct event without a handler here the classes hear, and nobody else: there is no route to build (not from upstream;
        // desktop-performance.md, section 9.28).
        if routed_event.routing_strategies() == RoutingStrategies::DIRECT
            && routed_event.has_raised_subscriptions()
            && !self.has_handler_for(&routed_event)
        {
            return EventRoute::raise_to_classes(&routed_event, self.to_ref(), e);
        }

        let this = self.to_ref();
        let mut route = EventRoute::new(&routed_event);
        if Self::is_heard(routed_event) {
            self.add_route(&this, routed_event, &mut route);
        }
        route.raise_event(&this, e);
    }

    /// Invokes a snapshot of this object's handlers without visiting ancestors.
    ///
    /// This is local notification using the existing event identity and native
    /// subscriptions, rather than routed input. Every local instance handler is
    /// invoked in subscription order, regardless of its route filters or the
    /// current `handled` value. `handled` remains shared and visible to handlers.
    /// The source is this object and the route is initially `DIRECT`.
    ///
    /// Local class/raised observers run before instance handlers; route-finished
    /// observers run after them. Additions and removals during delivery affect
    /// the next raise. Nested raises have independent snapshots. A panic stops
    /// delivery and propagates, releasing the snapshot during unwinding.
    ///
    /// This opt-in operation does not change [`raise_event`](Self::raise_event),
    /// event registration, handler tokens, or the event's routing strategies.
    /// Panics if the args have no routed event.
    pub fn raise_event_local(&self, e: &dyn IRoutedEventArgs) {
        let routed_event = e
            .routed_event()
            .expect("Cannot raise an event whose RoutedEvent is null.");
        let source = self.to_ref();
        let mut route = EventRoute::new(&routed_event);
        self.add_to_event_route(&source, routed_event, routed_event.has_raised_subscriptions(), &mut route);
        route.raise_event_local(&source, e);
    }

    /// Builds an event route for a routed event: the handlers the event
    /// would visit if raised on this object, in bubbling order.
    #[inline]
    pub fn build_event_route<TEventArgs: ?Sized>(&self, e: &RoutedEvent<TEventArgs>) -> EventRoute {
        self.build_erased_route(e.as_routed_event())
    }

    fn build_erased_route(&self, e: RoutedEvent) -> EventRoute {
        let mut route = EventRoute::new(&e);
        if Self::is_heard(e) {
            self.add_route(&self.to_ref(), e, &mut route);
        }
        route
    }

    /// Whether anything listens to the event on the thread. Where nothing does its route is
    /// empty whatever the ancestors are, so they are not walked (not
    /// from upstream; desktop-performance.md, section 9.28). A panel that
    /// raises an event from every arrange pays nothing for it then.
    #[inline]
    fn is_heard(e: RoutedEvent) -> bool {
        let is_heard = e.has_raised_subscriptions() || e.has_instance_handlers();
        if !is_heard {
            crate::perf_count!(RoutedEventRoutesSkipped);
        }
        is_heard
    }

    /// Adds this object, which `this` is a handle to, and what is above it to the route of an event somebody listens to.
    fn add_route(&self, this: &Ref<Interactive>, e: RoutedEvent, route: &mut EventRoute) {
        let has_class_handlers = e.has_raised_subscriptions();
        self.add_to_event_route(this, e, has_class_handlers, route);
        if e.routing_strategies().intersects(RoutingStrategies::BUBBLE | RoutingStrategies::TUNNEL) {
            let mut above = self.interactive_parent();
            while let Some(element) = above {
                let has_handlers = element.add_own_handlers(&element, e, route);
                above = element.interactive_parent();
                // The marker takes the handle of this walk.
                if has_class_handlers && !has_handlers {
                    route.add_marker(element);
                }
            }
        }
    }

    fn add_event_subscription(&self, routed_event: RoutedEvent, subscription: EventSubscription) {
        let mut event_handlers = self.event_handlers.get_or_init(Default::default).borrow_mut();

        match event_handlers.iter_mut().find(|entry| entry.routed_event == routed_event) {
            Some(entry) => entry.subscriptions.push(subscription),
            None => event_handlers.push(EventSubscriptions { routed_event, subscriptions: vec![subscription] }),
        }

        routed_event.note_instance_handlers_added(1);
        TOTAL_HANDLERS_COUNT.set(TOTAL_HANDLERS_COUNT.get() + 1);
    }

    /// Whether a handler of the event is attached to this object itself: who raises an event of the direct strategy, which no
    /// other object hears, makes no arguments for it where there is none (and no class handler).
    pub fn has_handler_for<TEventArgs: ?Sized>(&self, routed_event: &RoutedEvent<TEventArgs>) -> bool {
        let routed_event = routed_event.as_routed_event();
        routed_event.has_instance_handlers()
            && self.event_handlers.get().is_some_and(|handlers| {
                handlers.borrow().iter().any(|entry| entry.routed_event == routed_event && !entry.subscriptions.is_empty())
            })
    }

    /// The handlers of this object, or a marker for the class handlers where it has none: they run before the first handler of an object, and need no
    /// place of their own then.
    #[inline]
    fn add_to_event_route(&self, this: &Ref<Interactive>, routed_event: RoutedEvent, has_class_handlers: bool, route: &mut EventRoute) {
        if !self.add_own_handlers(this, routed_event, route) && has_class_handlers {
            route.add_class_handler(this);
        }
    }

    /// Adds the handlers of this object, and says whether it has any. Most objects never had one.
    #[inline]
    fn add_own_handlers(&self, this: &Ref<Interactive>, routed_event: RoutedEvent, route: &mut EventRoute) -> bool {
        #[inline(never)]
        fn add(event_handlers: &RefCell<Vec<EventSubscriptions>>, this: &Ref<Interactive>, routed_event: RoutedEvent, route: &mut EventRoute) -> bool {
            // The route takes its own references to the handlers, so handlers
            // may add or remove handlers while the event is being raised; no
            // user code runs while the list is borrowed here.
            let event_handlers = event_handlers.borrow();
            let entry = event_handlers.iter().find(|entry| entry.routed_event == routed_event);
            let Some(entry) = entry.filter(|entry| !entry.subscriptions.is_empty()) else { return false };
            route.add_handlers_of(this, entry.subscriptions.iter().map(|sub| (&sub.handler, sub.routes, sub.handled_events_too)));
            true
        }
        self.event_handlers.get().is_some_and(|event_handlers| add(event_handlers, this, routed_event, route))
    }
}

#[inline]
fn make_stored_route_handler<THandlerArgs, F>(handler: F) -> StoredRouteHandler
where
    THandlerArgs: IRoutedEventArgs,
    F: Fn(&Interactive, &THandlerArgs) + 'static,
{
    if std::mem::size_of::<F>() == 0 && !std::mem::needs_drop::<F>() {
        // Zero-capture closure or `fn` item: store bare function pointer with zero heap allocation.
        std::mem::forget(handler);
        fn invoke_zst<THandlerArgs: IRoutedEventArgs, F: Fn(&Interactive, &THandlerArgs)>(
            sender: &Interactive,
            args: &dyn IRoutedEventArgs,
        ) {
            match args.downcast_ref::<THandlerArgs>() {
                Some(typed_args) => {
                    // SAFETY: `F` is a zero-sized `!needs_drop` type witnessed by `handler`.
                    let f: F = unsafe { std::mem::zeroed() };
                    f(sender, typed_args);
                }
                None => wrong_args_raised(crate::type_names::type_name::<THandlerArgs>()),
            }
        }
        StoredRouteHandler::FnPtr(invoke_zst::<THandlerArgs, F>)
    } else {
        // Capturing closure: single Rc allocation instead of nested Rc(adapter(Rc(handler))).
        let adapter = Rc::new(move |sender: &Interactive, args: &dyn IRoutedEventArgs| {
            match args.downcast_ref::<THandlerArgs>() {
                Some(typed_args) => handler(sender, typed_args),
                None => wrong_args_raised(crate::type_names::type_name::<THandlerArgs>()),
            }
        });
        StoredRouteHandler::Typed(adapter)
    }
}

/// The panic of a handler whose args type the event does not have, compiled once for every
/// handler type.
#[cold]
#[optimize(size)]
#[inline(never)]
fn handler_cannot_be_attached(handler_args: &'static str, routed_event: RoutedEvent) -> ! {
    panic!(
        "A handler taking {} cannot be attached to {}, whose args are {}.",
        handler_args,
        routed_event,
        routed_event.event_args_type_name()
    )
}

/// The panic of args of another type on a route, compiled once for every handler type.
#[cold]
#[optimize(size)]
#[inline(never)]
fn wrong_args_raised(expected: &'static str) {
    crate::refuse!(Argument, (), "Event args of the wrong type were raised: expected {expected}.")
}
