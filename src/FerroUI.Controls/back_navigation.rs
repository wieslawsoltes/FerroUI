//! The back navigation of a top level (#1824, docs/porting/native-os-integration.md, section
//! 3.2): the system back of the platform (its `back_requested`, the Android back button and
//! predictive back gesture, the iOS edge swipe) and its back gesture (`BackGestureStarted`,
//! `BackGestureProgressed`, `BackGestureCancelled`), followed by the navigation controls of the
//! top level. A `Frame` that can go back goes back when the application does not handle a system
//! back, and shows the page below while the gesture runs; a `NavigationView` with `IsBackEnabled`
//! takes the request as a click of its back button.
//!
//! A back request from input (the back keys, the back mouse button) raises `BackRequested` only,
//! as in WinUI, where the application wires it to `Frame.GoBack`. Following the system back is not
//! in WinUI, where the application handles `SystemNavigationManager.BackRequested` itself;
//! `SystemNavigationManager.IsBackGestureEnabled="False"` keeps that behaviour.
//!
//! Back navigation is in use from the first of: a navigation control attached to a top level
//! (`BackNavigation::register`), a handler of a back gesture event of a top level, or a platform
//! whose system back needs it from the start (Android and iOS, `AppBuilder::with_back_navigation`).
//! Its first use states the functions the top level calls ([`stated`]); the top level reaches this
//! module only through them, so an application without back navigation links none of it
//! (docs/binary-size.md, section 10, rule 10). Until then a system back raises `BackRequested`
//! alone, as before.

use crate::{Control, TopLevel};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::interactivity::{RoutedEvent, RoutedEventArgs};
use ferroui_base::metadata::{MarkupType, MarkupTyped};
use ferroui_base::platform::{BackGestureEventArgs, BackGestureTransition, ISystemNavigationManagerImpl};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{
    ferro_markup_type, ferro_properties, ferro_property, ferro_static_type, AttachedProperty, FerroProperty, Ref,
    StyledPropertyOptions, Visual, WeakRef,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::OnceLock;

/// Holds `SystemNavigationManager.IsBackGestureEnabled`, the choice of following the back
/// gesture of the platform (the system back of WinUI's `SystemNavigationManager`).
///
/// With `true` (the default) the navigation controls follow the back of the platform: a `Frame`
/// that can go back goes back on a back request the application did not handle and, on a
/// platform with an interactive back gesture (predictive back on Android, the edge swipe on
/// iOS), shows the previous page below the current one while the gesture runs, then commits or
/// springs back. With `false` on a top level the platform reports only the request
/// (`TopLevel.BackRequested`) and nothing goes back by itself, as before; with `false` on a
/// frame or a page that frame stays out. The value is inherited.
pub struct SystemNavigationManager;

ferro_static_type!(SystemNavigationManager);

ferro_properties! { impl SystemNavigationManager {
    ferro_property!(
        /// Defines the `IsBackGestureEnabled` attached property.
        pub fn is_back_gesture_enabled_property() -> AttachedProperty<bool> {
            FerroProperty::register_attached_with::<SystemNavigationManager, Control, _>(
                "IsBackGestureEnabled",
                StyledPropertyOptions::new(true).inherits(true),
            )
        }
    );
}}

impl SystemNavigationManager {
    /// Whether the navigation controls at `element` and below follow the back of the platform.
    pub fn get_is_back_gesture_enabled(element: &Control) -> bool {
        element.get_value(Self::is_back_gesture_enabled_property())
    }

    /// Sets whether the navigation controls at `element` and below follow the back of the
    /// platform.
    pub fn set_is_back_gesture_enabled(element: &Control, value: bool) {
        element.set_value(Self::is_back_gesture_enabled_property(), value);
    }
}

/// What a navigation control does with the back of its top level. A control registers itself
/// when it is attached to a top level (`BackNavigation::register`), so a top level without
/// navigation controls runs none of their code.
pub(crate) trait BackNavigationHandler {
    /// Whether a back of the control stands for the back of the controls inside it (the back
    /// button of a `NavigationView` around a `Frame`).
    fn is_container(&self) -> bool {
        false
    }
    /// Whether the control can go back now.
    fn can_go_back(&self, element: &Control) -> bool;
    /// Goes back; whether the back was taken.
    fn go_back(&self, element: &Control) -> bool;
    /// A back gesture starts: shows the way back; whether it is shown.
    fn begin_preview(&self, element: &Control, e: &BackGestureEventArgs, transition: BackGestureTransition) -> bool {
        let _ = (element, e, transition);
        false
    }
    /// The gesture moved.
    fn update_preview(&self, element: &Control, e: &BackGestureEventArgs) {
        let _ = (element, e);
    }
    /// The gesture was cancelled: springs back.
    fn cancel_preview(&self, element: &Control) {
        let _ = element;
    }
    /// The gesture completed and its back request was handled: the control commits if it went
    /// back meanwhile, and springs back otherwise.
    fn end_preview(&self, element: &Control) {
        let _ = element;
    }
}

/// What the first use of back navigation states for the top levels: the only names of this module
/// in their code.
pub(crate) struct Stated {
    /// Raises `BackRequested` for a system back and goes back when it is not handled
    /// ([`TopLevel::raise_system_back_requested`]).
    pub(crate) raise_system_back_requested: fn(&TopLevel, &RoutedEventArgs),
    /// Follows the back gesture of the platform ([`TopLevel::connect_back_gesture`]).
    pub(crate) connect: fn(&TopLevel, &Rc<dyn ISystemNavigationManagerImpl>),
}

static STATED: OnceLock<Stated> = OnceLock::new();

thread_local! {
    static PROPERTY_WATCHED: Cell<bool> = const { Cell::new(false) };
    static BACK_NAVIGATIONS: RefCell<Vec<(WeakRef<TopLevel>, Rc<BackNavigation>)>> = const { RefCell::new(Vec::new()) };
}

/// Subscribes `SystemNavigationManager.IsBackGestureEnabled` changes on `TopLevel` once per thread
/// so `TopLevel::on_property_changed` needs no hook when back navigation is unused.
fn watch_property_on_current_thread() {
    PROPERTY_WATCHED.with(|watched| {
        if !watched.replace(true) {
            SystemNavigationManager::is_back_gesture_enabled_property()
                .changed()
                .add_class_handler::<TopLevel>(|top_level, _| {
                    let navigation = top_level.back_navigation();
                    if navigation.tracks_platform() {
                        navigation.enabled_changed(SystemNavigationManager::get_is_back_gesture_enabled(top_level));
                    }
                })
                .detach();
        }
    });
}

/// What back navigation stated, once it is in use; `None` before.
#[inline]
pub(crate) fn stated() -> Option<&'static Stated> {
    STATED.get()
}

/// Puts back navigation in use for the process: the top levels made from now on connect the back
/// gesture of the platform, and an unhandled system back goes back in their navigation controls.
/// Idempotent.
pub(crate) fn enable() -> &'static Stated {
    watch_property_on_current_thread();
    STATED.get_or_init(|| Stated {
        raise_system_back_requested: TopLevel::raise_system_back_requested,
        connect: TopLevel::connect_back_gesture,
    })
}

/// Puts back navigation in use and follows the back gesture of the platform for `top_level`, made
/// before back navigation was in use.
pub(crate) fn follow(top_level: &TopLevel) {
    enable();
    if top_level.back_navigation().manager.borrow().is_some() {
        return;
    }
    if let Some(manager) = top_level.optional_feature::<dyn ISystemNavigationManagerImpl>() {
        top_level.connect_back_gesture(&manager);
    }
}

#[derive(Clone)]
struct BackTarget {
    element: WeakRef<Control>,
    handler: &'static dyn BackNavigationHandler,
}

/// The navigation controls of a top level and the back gesture that runs; a field of the top
/// level, empty (and without an allocation) until a navigation control registers.
#[derive(Default)]
pub(crate) struct BackNavigation {
    targets: RefCell<Vec<BackTarget>>,
    /// The control that shows the way back of the running gesture.
    gesture: RefCell<Option<BackTarget>>,
    /// The system navigation of the platform, once the top level follows it.
    manager: RefCell<Option<Rc<dyn ISystemNavigationManagerImpl>>>,
    /// The layout passes after which the platform hears whether the application can take a back
    /// (`ISystemNavigationManagerImpl::needs_can_go_back`, #1825).
    can_go_back_subscription: RefCell<Option<Subscription>>,
    /// What the platform heard last.
    reported_can_go_back: Cell<Option<bool>>,
}

impl BackNavigation {
    /// Registers `element` as a navigation control of its top level; nothing happens while it
    /// is not in one. A control registers each time it is attached; entries of controls that
    /// were dropped or moved to another top level are removed here and when a back resolves.
    pub(crate) fn register(element: &Control, handler: &'static dyn BackNavigationHandler) {
        let Some(top_level) = TopLevel::get_top_level(Some(element)) else { return };
        // The first navigation control of a top level puts back navigation in use.
        follow(&top_level);
        let navigation = top_level.back_navigation();
        let element_ref = element.to_ref();
        let mut targets = navigation.targets.borrow_mut();
        targets.retain(|target| {
            target.element.upgrade().is_some_and(|other| other != element_ref && is_in(&other, &top_level))
        });
        targets.push(BackTarget { element: element_ref.downgrade(), handler });
    }

    /// The live navigation controls of `top_level` that follow the back of the platform, with
    /// their depth in the visual tree.
    fn targets(&self, top_level: &TopLevel) -> Vec<(Ref<Control>, &'static dyn BackNavigationHandler, usize)> {
        let mut live = Vec::new();
        self.targets.borrow_mut().retain(|target| {
            let Some(element) = target.element.upgrade() else { return false };
            if !is_in(&element, top_level) {
                return false;
            }
            if element.is_effectively_visible() && SystemNavigationManager::get_is_back_gesture_enabled(&element) {
                let depth = depth(&element);
                live.push((element, target.handler, depth));
            }
            true
        });
        live
    }

    /// The control a back goes to: the deepest frame that can go back, or the deepest
    /// container that can (a `NavigationView`) when it holds that frame or there is no such
    /// frame. The second value is the frame, the control that shows the way back.
    #[allow(clippy::type_complexity)]
    fn resolve(
        &self,
        top_level: &TopLevel,
    ) -> Option<(BackTarget, Option<BackTarget>)> {
        let targets = self.targets(top_level);
        let deepest = |container: bool, inside: Option<&Ref<Control>>| {
            targets
                .iter()
                .filter(|(element, handler, _)| {
                    handler.is_container() == container
                        && inside.is_none_or(|frame| element.is_visual_ancestor_of(frame))
                        && handler.can_go_back(element)
                })
                .max_by_key(|(_, _, depth)| *depth)
                .map(|(element, handler, _)| BackTarget { element: element.downgrade(), handler: *handler })
        };
        let frame = deepest(false, None);
        let frame_element = frame.as_ref().and_then(|frame| frame.element.upgrade());
        let container = match &frame_element {
            Some(element) => deepest(true, Some(element)),
            None => deepest(true, None),
        };
        match (container, frame) {
            (Some(container), frame) => Some((container, frame)),
            (None, Some(frame)) => Some((frame.clone(), Some(frame))),
            (None, None) => None,
        }
    }

    /// The default action of an unhandled back request, and the end of a running gesture.
    /// Marks `e` as handled when a control went back.
    fn complete(&self, top_level: &TopLevel, e: &RoutedEventArgs) {
        let gesture = self.gesture.borrow_mut().take();
        if !e.handled() && Self::is_enabled(top_level) {
            let target = match &gesture {
                // The request completes the gesture: the back goes where the preview shows,
                // through the container around the frame when there is one.
                Some(gesture) => {
                    let element = gesture.element.upgrade();
                    self.resolve(top_level)
                        .filter(|(_, frame)| {
                            frame.as_ref().and_then(|frame| frame.element.upgrade()).is_some_and(|frame| Some(frame) == element)
                        })
                        .map(|(target, _)| target)
                        .or_else(|| Some(gesture.clone()))
                }
                None => self.resolve(top_level).map(|(target, _)| target),
            };
            if let Some(target) = target {
                if let Some(element) = target.element.upgrade() {
                    if target.handler.go_back(&element) {
                        e.set_handled(true);
                    }
                }
            }
        }
        if let Some(gesture) = gesture {
            if let Some(element) = gesture.element.upgrade() {
                gesture.handler.end_preview(&element);
            }
        }
    }

    fn is_enabled(top_level: &TopLevel) -> bool {
        SystemNavigationManager::get_is_back_gesture_enabled(top_level)
    }

    fn gesture_started(&self, top_level: &TopLevel, e: &BackGestureEventArgs) {
        self.end_gesture();
        if e.handled() || !Self::is_enabled(top_level) {
            return;
        }
        let Some((_, Some(frame))) = self.resolve(top_level) else { return };
        let Some(element) = frame.element.upgrade() else { return };
        let transition = self
            .manager
            .borrow()
            .as_ref()
            .map(|manager| manager.back_gesture_transition())
            .unwrap_or_default();
        if frame.handler.begin_preview(&element, e, transition) {
            *self.gesture.borrow_mut() = Some(frame);
            e.set_handled(true);
        }
    }

    fn gesture_progressed(&self, e: &BackGestureEventArgs) {
        let gesture = self.gesture.borrow().clone();
        if let Some(gesture) = gesture {
            if let Some(element) = gesture.element.upgrade() {
                gesture.handler.update_preview(&element, e);
            }
        }
    }

    /// Ends the running gesture without going back.
    fn end_gesture(&self) {
        let gesture = self.gesture.borrow_mut().take();
        if let Some(gesture) = gesture {
            if let Some(element) = gesture.element.upgrade() {
                gesture.handler.cancel_preview(&element);
            }
        }
    }

    /// Whether the top level follows the platform's `IsBackGestureEnabled` (it has a system
    /// navigation).
    pub(crate) fn tracks_platform(&self) -> bool {
        self.manager.borrow().is_some()
    }

    /// `SystemNavigationManager.IsBackGestureEnabled` of the top level changed.
    pub(crate) fn enabled_changed(&self, enabled: bool) {
        if !enabled {
            self.end_gesture();
        }
        let manager = self.manager.borrow().clone();
        if let Some(manager) = manager {
            manager.set_is_back_gesture_enabled(enabled);
        }
    }
}

impl TopLevel {
    /// The navigation controls of the top level and its running back gesture, stored beside the
    /// top level on first use so `TopLevel` carries no extra field or drop glue (#1824).
    pub(crate) fn back_navigation(&self) -> Rc<BackNavigation> {
        BACK_NAVIGATIONS.with(|entries| {
            let mut entries = entries.borrow_mut();
            let mut found = None;
            entries.retain(|(weak, navigation)| match weak.upgrade() {
                Some(other) => {
                    if std::ptr::eq(&*other, self) {
                        found = Some(navigation.clone());
                    }
                    true
                }
                None => false,
            });
            if let Some(navigation) = found {
                return navigation;
            }
            let navigation = Rc::new(BackNavigation::default());
            entries.push((self.to_ref().downgrade(), navigation.clone()));
            navigation
        })
    }

    /// Raises `BackRequested` with `e` for the system back of the platform and, when the
    /// application did not handle it, goes back in the navigation controls of the top level and
    /// ends a running back gesture. A back from input raises the event only, as in WinUI (the top
    /// level does that itself).
    pub(crate) fn raise_system_back_requested(&self, e: &RoutedEventArgs) {
        e.set_routed_event(Some(Self::back_requested_event()));
        self.raise_event(e);
        self.back_navigation().complete(self, e);
    }

    /// Follows the back gesture of the platform's system navigation (#1824). The handlers stay
    /// for the life of the platform implementation, as the one of `BackRequested`.
    pub(crate) fn connect_back_gesture(&self, manager: &Rc<dyn ISystemNavigationManagerImpl>) {
        watch_property_on_current_thread();
        *self.back_navigation().manager.borrow_mut() = Some(manager.clone());
        manager.set_is_back_gesture_enabled(SystemNavigationManager::get_is_back_gesture_enabled(self));
        let weak = self.to_ref().downgrade();
        let handler = |kind: GestureEvent| -> Rc<dyn Fn(&Rc<BackGestureEventArgs>)> {
            let weak = weak.clone();
            Rc::new(move |e: &Rc<BackGestureEventArgs>| {
                let Some(this) = weak.upgrade() else { return };
                let e = e.clone();
                let _ = Dispatcher::ui_thread().invoke_local(move || this.raise_back_gesture(kind, &e));
            })
        };
        let _ = manager.back_gesture_started(handler(GestureEvent::Started));
        let _ = manager.back_gesture_progressed(handler(GestureEvent::Progressed));
        let _ = manager.back_gesture_cancelled(handler(GestureEvent::Cancelled));

        // A platform that shows its own back to home hears, after each layout pass (a navigation
        // lays the top level out), whether the application takes a back (#1825).
        if manager.needs_can_go_back() {
            let weak = self.to_ref().downgrade();
            let subscription = self.layout_updated(move || {
                if let Some(this) = weak.upgrade() {
                    this.report_can_go_back();
                }
            });
            *self.back_navigation().can_go_back_subscription.borrow_mut() = Some(subscription);
            self.report_can_go_back();
        }
    }

    /// Whether a system back would be taken now: by a `BackRequested` handler of the top level, or
    /// by a navigation control that can go back while the top level follows the platform's back.
    pub(crate) fn can_take_back(&self) -> bool {
        self.build_event_route(Self::back_requested_event()).has_handlers()
            || (BackNavigation::is_enabled(self) && self.back_navigation().resolve(self).is_some())
    }

    /// Tells the platform whether the application can take a back, when that changed.
    fn report_can_go_back(&self) {
        let navigation = self.back_navigation();
        let manager = navigation.manager.borrow().clone();
        let Some(manager) = manager else { return };
        let can_go_back = self.can_take_back();
        if navigation.reported_can_go_back.replace(Some(can_go_back)) != Some(can_go_back) {
            manager.set_can_go_back(can_go_back);
        }
    }

    fn raise_back_gesture(&self, kind: GestureEvent, e: &BackGestureEventArgs) {
        let navigation = self.back_navigation();
        // A platform that reports a gesture after IsBackGestureEnabled became false.
        if !BackNavigation::is_enabled(self) && navigation.gesture.borrow().is_none() {
            return;
        }
        match kind {
            GestureEvent::Started => {
                e.set_routed_event(Some(Self::back_gesture_started_event()));
                self.raise_event(e);
                navigation.gesture_started(self, e);
            }
            GestureEvent::Progressed => {
                e.set_routed_event(Some(Self::back_gesture_progressed_event()));
                self.raise_event(e);
                navigation.gesture_progressed(e);
            }
            GestureEvent::Cancelled => {
                e.set_routed_event(Some(Self::back_gesture_cancelled_event()));
                self.raise_event(e);
                navigation.end_gesture();
            }
        }
    }
}

#[derive(Clone, Copy)]
enum GestureEvent {
    Started,
    Progressed,
    Cancelled,
}

fn is_in(element: &Control, top_level: &TopLevel) -> bool {
    TopLevel::get_top_level(Some(element)).is_some_and(|other| std::ptr::eq(&*other, top_level))
}

fn depth(element: &Visual) -> usize {
    let mut depth = 0;
    let mut current = element.visual_parent();
    while let Some(visual) = current {
        depth += 1;
        current = visual.visual_parent();
    }
    depth
}

/// Metadata carrier for `RoutedEvent<BackGestureEventArgs>`, registered only with the tables of
/// types (`full-reflection`) so applications without back navigation link none of it.
#[doc(hidden)]
pub(crate) struct BackGestureRoutedEvent;

ferro_markup_type!(class BackGestureRoutedEvent as "RoutedEvent`1" {
    namespace: "FerroUI.Interactivity",
    handles: [RoutedEvent<BackGestureEventArgs>, Option<RoutedEvent<BackGestureEventArgs>>],
    base: RoutedEvent,
    generic: "RoutedEvent`1" [BackGestureEventArgs],
});

/// The markup types of this module (registered by `markup_types::register`).
pub(crate) const MARKUP_TYPES: &[&MarkupType] = &[
    <BackGestureRoutedEvent as MarkupTyped>::MARKUP,
];

/// Registers the typed-to-untyped cast of `RoutedEvent<BackGestureEventArgs>` for `full-reflection`
/// lookups; without `full-reflection`, each `TopLevel::back_gesture_*_event()` registers it on first use.
pub(crate) fn register_value_type_table() {
    ValueTypes::register_cast::<RoutedEvent<BackGestureEventArgs>, RoutedEvent>(|event| event.as_routed_event());
}
