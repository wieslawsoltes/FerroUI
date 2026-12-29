use crate::interop::navigation_helper;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use wasm_bindgen::JsValue;

/// How [`BrowserNavigationHistory`] reflects routes in the browser's address bar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum BrowserNavigationMode {
    /// Stores routes only in `history.state`; the address bar URL stays unchanged.
    /// This is the backward-compatible default used by [`BrowserNavigationHistory::new`].
    #[default]
    StateOnly,
    /// Reflects routes in `window.location.hash` (e.g. `#/settings`) and reacts to
    /// both browser Back/Forward (`popstate`) and address-bar hash edits (`hashchange`),
    /// without reloading the page or closing open child browser windows.
    Hash,
    /// Reflects routes in `window.location.pathname` under `base_path` via
    /// `history.pushState`/`replaceState`, keeping SPA navigation intact across all
    /// open browser windows. Falls back cleanly to state-only if the origin rejects
    /// path updates (e.g. `file://`).
    Path {
        /// Base path prefix (e.g. `""`, `"/"`, or `"/FerroUI.Dock"`).
        base_path: String,
    },
}

impl BrowserNavigationMode {
    pub(crate) fn as_js_mode(&self) -> (i32, &str) {
        match self {
            BrowserNavigationMode::StateOnly => (navigation_helper::NAV_MODE_STATE_ONLY, ""),
            BrowserNavigationMode::Hash => (navigation_helper::NAV_MODE_HASH, ""),
            BrowserNavigationMode::Path { base_path } => (navigation_helper::NAV_MODE_PATH, base_path.as_str()),
        }
    }
}

/// Configuration for [`BrowserNavigationHistory::with_options`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrowserNavigationOptions {
    /// How routes are synced to the browser URL.
    pub mode: BrowserNavigationMode,
    /// Optional serialized JSON state stored alongside the initial route entry.
    pub initial_state: Option<String>,
}

/// What triggered a browser history navigation callback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserNavigationKind {
    /// Browser Back/Forward (`popstate` event).
    Pop,
    /// Direct hash edit or fragment link (`hashchange` event in [`BrowserNavigationMode::Hash`]).
    HashChange,
}

impl BrowserNavigationKind {
    fn from_js(code: i32) -> Self {
        match code {
            navigation_helper::NAV_KIND_HASH_CHANGE => Self::HashChange,
            _ => Self::Pop,
        }
    }
}

/// Event delivered to [`BrowserNavigationHistory::with_options`] callbacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserNavigationEvent {
    /// Destination route string.
    pub route: String,
    /// Position delta relative to the previous app history entry (negative = Back, positive = Forward).
    pub delta: i32,
    /// Optional serialized JSON state stored with the destination entry.
    pub state: Option<String>,
    /// Whether this navigation came from Back/Forward traversal or a `hashchange`.
    pub kind: BrowserNavigationKind,
}

type NavigationCallback = dyn Fn(&BrowserNavigationEvent);

ferroui_platform_core::ferro_thread_local! {
    static TRAVERSAL_HANDLER: RefCell<Option<Weak<NavigationCallback>>> = const { RefCell::new(None) };
    static HAS_ACTIVE_ROUTER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Opts an app into browser Back, Forward, Hash, and Path SPA navigation on the page's
/// main thread while preserving open child browser windows.
///
/// The browser owns the history cursor. Call [`push`](Self::push) or
/// [`replace`](Self::replace) when changing routes in the app, and render the destination
/// route in the traversal callback. Because navigation uses the History API (`pushState` /
/// `replaceState` / `hashchange`), the main document never reloads and open child browser
/// popup windows stay alive.
///
/// Keep this handle alive for the lifetime of the router. Dropping it disconnects
/// the callback. Entries already added to browser history remain in place.
pub struct BrowserNavigationHistory {
    _handler: Rc<NavigationCallback>,
    mode: BrowserNavigationMode,
}

impl BrowserNavigationHistory {
    /// Reads the initial route from `window.location` according to `mode` before starting
    /// the router (for example, `#/inspector` in [`BrowserNavigationMode::Hash`] mode, or
    /// the pathname suffix under `base_path` in [`BrowserNavigationMode::Path`] mode).
    pub fn initial_route_from_location(mode: &BrowserNavigationMode) -> Option<String> {
        #[cfg(target_arch = "wasm32")]
        {
            let (js_mode, base_path) = mode.as_js_mode();
            navigation_helper::read_initial_route(js_mode, base_path)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = mode;
            None
        }
    }

    /// Stores `initial_route` in the current browser entry, taking ownership of its
    /// `history.state` (in [`BrowserNavigationMode::StateOnly`] mode).
    ///
    /// When that entry already holds a route of this page (the page was reloaded on it,
    /// or a router was dropped and created again), the app history goes on from it: Back
    /// and Forward still reach the routes around it, and `initial_route` replaces the
    /// route of the current entry. Render the initial route separately. On a browser
    /// traversal, `on_traversed` receives the destination route and the change in app
    /// history position. A negative change means Back and a positive change means Forward.
    ///
    /// Returns a JavaScript error if a router or the legacy browser Back handler
    /// is already installed, or if the browser refuses to update history.
    pub fn new(
        initial_route: &str,
        on_traversed: impl Fn(&str, i32) + 'static,
    ) -> Result<Self, JsValue> {
        Self::with_options(
            initial_route,
            BrowserNavigationOptions::default(),
            move |event| on_traversed(&event.route, event.delta),
        )
    }

    /// Starts browser SPA navigation with explicit URL sync mode ([`BrowserNavigationMode::StateOnly`],
    /// [`BrowserNavigationMode::Hash`], or [`BrowserNavigationMode::Path`]) and optional
    /// per-entry state JSON.
    pub fn with_options(
        initial_route: &str,
        options: BrowserNavigationOptions,
        on_navigated: impl Fn(&BrowserNavigationEvent) + 'static,
    ) -> Result<Self, JsValue> {
        let (js_mode, base_path) = options.mode.as_js_mode();
        #[cfg(target_arch = "wasm32")]
        {
            if matches!(options.mode, BrowserNavigationMode::StateOnly) && options.initial_state.is_none() {
                navigation_helper::start_history(initial_route)?;
            } else {
                navigation_helper::start_history_with_options(
                    initial_route,
                    js_mode,
                    base_path,
                    options.initial_state.as_deref(),
                )?;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (initial_route, js_mode, base_path);
            if HAS_ACTIVE_ROUTER.with(|active| active.get()) {
                return Err(JsValue::from_str("FerroUI browser navigation is already installed"));
            }
        }
        let handler: Rc<NavigationCallback> = Rc::new(on_navigated);
        TRAVERSAL_HANDLER.with(|slot| *slot.borrow_mut() = Some(Rc::downgrade(&handler)));
        HAS_ACTIVE_ROUTER.with(|active| active.set(true));
        Ok(Self { _handler: handler, mode: options.mode })
    }

    /// The URL synchronization mode this history handle was created with.
    pub fn mode(&self) -> &BrowserNavigationMode {
        &self.mode
    }

    /// Adds a new route after the current entry, clearing any Forward entries.
    /// This only records the route. The caller renders it after a successful push.
    pub fn push(&self, route: &str) -> Result<(), JsValue> {
        #[cfg(target_arch = "wasm32")]
        {
            navigation_helper::push_history(route)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = route;
            Ok(())
        }
    }

    /// Adds a new route along with an optional serialized JSON state payload.
    pub fn push_with_state(&self, route: &str, state_json: Option<&str>) -> Result<(), JsValue> {
        #[cfg(target_arch = "wasm32")]
        {
            navigation_helper::push_history_with_state(route, state_json)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (route, state_json);
            Ok(())
        }
    }

    /// Replaces the current browser history entry's route and optional state JSON
    /// without growing the Back stack.
    pub fn replace(&self, route: &str) -> Result<(), JsValue> {
        self.replace_with_state(route, None)
    }

    /// Replaces the current browser history entry's route and optional serialized state JSON.
    pub fn replace_with_state(&self, route: &str, state_json: Option<&str>) -> Result<(), JsValue> {
        #[cfg(target_arch = "wasm32")]
        {
            navigation_helper::replace_history(route, state_json)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (route, state_json);
            Ok(())
        }
    }

    /// Navigates Back by one entry in browser history.
    pub fn go_back(&self) {
        #[cfg(target_arch = "wasm32")]
        navigation_helper::go_back();
    }

    /// Navigates Forward by one entry in browser history.
    pub fn go_forward(&self) {
        #[cfg(target_arch = "wasm32")]
        navigation_helper::go_forward();
    }

    /// Navigates by `delta` entries in browser history (`-1` for Back, `1` for Forward).
    pub fn go(&self, delta: i32) {
        #[cfg(target_arch = "wasm32")]
        navigation_helper::go(delta);
        #[cfg(not(target_arch = "wasm32"))]
        let _ = delta;
    }

    /// Current zero-based position in the app's navigation history session.
    pub fn position(&self) -> i32 {
        #[cfg(target_arch = "wasm32")]
        {
            navigation_helper::get_position()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            0
        }
    }

    /// Whether the app has at least one Back entry in its current navigation session.
    pub fn can_go_back(&self) -> bool {
        self.position() > 0
    }

    /// Whether the app has at least one Forward entry in its current navigation session.
    pub fn can_go_forward(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            navigation_helper::get_position() < navigation_helper::get_max_position()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            false
        }
    }

    /// The current route string recorded by this router, if active.
    pub fn current_route(&self) -> Option<String> {
        #[cfg(target_arch = "wasm32")]
        {
            navigation_helper::get_current_route()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            None
        }
    }

    /// The optional serialized JSON state stored with the current history entry.
    pub fn current_state(&self) -> Option<String> {
        #[cfg(target_arch = "wasm32")]
        {
            navigation_helper::get_current_state()
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            None
        }
    }

    /// Handles a Back request forwarded from a child browser window when a router is active
    /// and can navigate back in app history.
    pub(crate) fn try_handle_back_request() -> bool {
        if !HAS_ACTIVE_ROUTER.with(|active| active.get()) {
            return false;
        }
        #[cfg(target_arch = "wasm32")]
        {
            if navigation_helper::get_position() > 0 {
                navigation_helper::go_back();
                return true;
            }
        }
        false
    }

    pub(crate) fn on_traversed(route: &str, delta: i32, state_json: Option<&str>, kind: i32) {
        let handler = TRAVERSAL_HANDLER.with(|slot| slot.borrow().as_ref().and_then(Weak::upgrade));
        if let Some(handler) = handler {
            let event = BrowserNavigationEvent {
                route: route.to_string(),
                delta,
                state: state_json.map(str::to_string),
                kind: BrowserNavigationKind::from_js(kind),
            };
            handler(&event);
        }
    }
}

impl Drop for BrowserNavigationHistory {
    fn drop(&mut self) {
        #[cfg(target_arch = "wasm32")]
        navigation_helper::stop_history();
        TRAVERSAL_HANDLER.with(|slot| *slot.borrow_mut() = None);
        HAS_ACTIVE_ROUTER.with(|active| active.set(false));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn navigation_event_dispatches_state_and_kind() {
        let seen = Rc::new(RefCell::new(Vec::<BrowserNavigationEvent>::new()));
        let history = BrowserNavigationHistory::with_options(
            "/home",
            BrowserNavigationOptions {
                mode: BrowserNavigationMode::Hash,
                initial_state: Some("{\"tab\":1}".into()),
            },
            {
                let seen = seen.clone();
                move |event| seen.borrow_mut().push(event.clone())
            },
        )
        .expect("starts router");

        assert_eq!(&BrowserNavigationMode::Hash, history.mode());
        BrowserNavigationHistory::on_traversed("/settings", 1, Some("{\"section\":\"gpu\"}"), navigation_helper::NAV_KIND_HASH_CHANGE);

        let events = seen.borrow();
        assert_eq!(1, events.len());
        assert_eq!("/settings", events[0].route);
        assert_eq!(1, events[0].delta);
        assert_eq!(Some("{\"section\":\"gpu\"}".to_string()), events[0].state);
        assert_eq!(BrowserNavigationKind::HashChange, events[0].kind);
    }

    #[test]
    fn mode_maps_to_expected_js_codes() {
        assert_eq!((0, ""), BrowserNavigationMode::StateOnly.as_js_mode());
        assert_eq!((1, ""), BrowserNavigationMode::Hash.as_js_mode());
        assert_eq!(
            (2, "/app"),
            BrowserNavigationMode::Path { base_path: "/app".into() }.as_js_mode()
        );
    }
}
