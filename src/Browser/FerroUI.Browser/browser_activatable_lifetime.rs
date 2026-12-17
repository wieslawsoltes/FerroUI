use ferroui_base::reactive::IDisposable;
use ferroui_controls::application_lifetimes::{
    ActivatableLifetimeBase, ActivatedEventArgs, ActivationKind, IActivatableLifetime,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// Activation of the application follows the visibility of the page and all
/// open browser child windows.
///
/// In a multi-window browser session, the application stays active as long as
/// at least one window (main page or any child popup window) is visible, and
/// only transitions to background when all windows become hidden.
pub struct BrowserActivatableLifetime {
    base: Rc<ActivatableLifetimeBase>,
    is_visible: Cell<Option<bool>>,
    main_page_visible: Cell<Option<bool>>,
    window_visibility: RefCell<HashMap<i32, bool>>,
    active_window_id: Cell<Option<i32>>,
}

impl Default for BrowserActivatableLifetime {
    fn default() -> Self {
        Self {
            base: ActivatableLifetimeBase::new(),
            is_visible: Cell::new(None),
            main_page_visible: Cell::new(None),
            window_visibility: RefCell::new(HashMap::new()),
            active_window_id: Cell::new(None),
        }
    }
}

impl BrowserActivatableLifetime {
    /// Creates the lifetime.
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    /// The page (or aggregated multi-window visibility monitor) reported its
    /// visibility state (`"visible"`, `"hidden"`).
    pub fn on_visibility_state_changed(&self, visibility_state: &str) {
        let visible = visibility_state == "visible";
        self.main_page_visible.set(Some(visible));
        self.recompute_aggregate_visibility();
    }

    /// Records the visibility state of a specific managed browser window and
    /// updates aggregated application visibility.
    pub fn on_window_visibility_changed(&self, window_id: i32, visible: bool) {
        self.window_visibility.borrow_mut().insert(window_id, visible);
        self.recompute_aggregate_visibility();
    }

    /// Removes a closed window from per-window visibility and focus tracking.
    pub fn on_window_closed(&self, window_id: i32) {
        if self.active_window_id.get() == Some(window_id) {
            self.active_window_id.set(None);
        }
        self.window_visibility.borrow_mut().remove(&window_id);
        self.recompute_aggregate_visibility();
    }

    /// Records which browser window currently has user focus.
    pub fn on_window_activated(&self, window_id: i32) {
        self.active_window_id.set(Some(window_id));
        self.on_window_visibility_changed(window_id, true);
    }

    /// Records that a browser window lost focus.
    pub fn on_window_deactivated(&self, window_id: i32) {
        if self.active_window_id.get() == Some(window_id) {
            self.active_window_id.set(None);
        }
    }

    /// The id of the currently focused managed browser window, if any.
    pub fn active_window_id(&self) -> Option<i32> {
        self.active_window_id.get()
    }

    /// How many tracked managed browser windows are currently visible.
    pub fn visible_window_count(&self) -> usize {
        self.window_visibility.borrow().values().filter(|&&v| v).count()
    }

    /// Whether the application is currently considered foreground/visible.
    pub fn is_foreground(&self) -> bool {
        self.is_visible.get().unwrap_or(true)
    }

    fn recompute_aggregate_visibility(&self) {
        let (has_windows, any_window_visible) = {
            let map = self.window_visibility.borrow();
            (!map.is_empty(), map.values().any(|&v| v))
        };
        let visible = match self.main_page_visible.get() {
            Some(main_visible) => main_visible || any_window_visible,
            None if has_windows => any_window_visible,
            None => return,
        };
        self.apply_aggregate_visibility(visible);
    }

    fn apply_aggregate_visibility(&self, visible: bool) {
        if self.is_visible.get() == Some(visible) {
            return;
        }
        self.is_visible.set(Some(visible));
        if visible {
            self.base.on_activated_kind(ActivationKind::Background);
        } else {
            self.base.on_deactivated_kind(ActivationKind::Background);
            ferroui_base::rendering::composition::Compositor::request_memory_trim(
                ferroui_base::platform::MemoryTrimLevel::Background,
            );
        }
    }
}

impl IActivatableLifetime for BrowserActivatableLifetime {
    fn activated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable> {
        self.base.activated(handler)
    }

    fn deactivated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable> {
        self.base.deactivated(handler)
    }

    fn try_leave_background(&self) -> bool {
        self.base.try_leave_background()
    }

    fn try_enter_background(&self) -> bool {
        self.base.try_enter_background()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_controls::testing::{TestServices, UnitTestApplication};

    #[test]
    fn multi_window_visibility_stays_active_until_all_windows_hide() {
        let _app = UnitTestApplication::start(TestServices::new());
        let lifetime = BrowserActivatableLifetime::new();
        let events = Rc::new(RefCell::new(Vec::<&'static str>::new()));

        let _a = lifetime.activated({
            let events = events.clone();
            Rc::new(move |_| events.borrow_mut().push("activated"))
        });
        let _d = lifetime.deactivated({
            let events = events.clone();
            Rc::new(move |_| events.borrow_mut().push("deactivated"))
        });

        lifetime.on_window_activated(1);
        lifetime.on_window_visibility_changed(2, true);
        assert_eq!(Some(1), lifetime.active_window_id());
        assert_eq!(2, lifetime.visible_window_count());
        assert_eq!(vec!["activated"], *events.borrow());

        // Hiding window 1 while window 2 is still visible does NOT deactivate the app.
        lifetime.on_window_visibility_changed(1, false);
        assert!(lifetime.is_foreground());
        assert_eq!(1, lifetime.visible_window_count());
        assert_eq!(vec!["activated"], *events.borrow());

        // Hiding window 2 deactivates the app.
        lifetime.on_window_visibility_changed(2, false);
        assert!(!lifetime.is_foreground());
        assert_eq!(vec!["activated", "deactivated"], *events.borrow());

        // Restoring window 1 reactivates the app.
        lifetime.on_window_visibility_changed(1, true);
        assert!(lifetime.is_foreground());
        assert_eq!(vec!["activated", "deactivated", "activated"], *events.borrow());
    }

    #[test]
    fn single_view_main_page_stays_foreground_when_secondary_popup_minimizes() {
        let _app = UnitTestApplication::start(TestServices::new());
        let lifetime = BrowserActivatableLifetime::new();
        let events = Rc::new(RefCell::new(Vec::<&'static str>::new()));

        let _a = lifetime.activated({
            let events = events.clone();
            Rc::new(move |_| events.borrow_mut().push("activated"))
        });
        let _d = lifetime.deactivated({
            let events = events.clone();
            Rc::new(move |_| events.borrow_mut().push("deactivated"))
        });

        // Main page (`FerroView`) is visible, then a secondary popup opens and minimizes.
        lifetime.on_visibility_state_changed("visible");
        lifetime.on_window_activated(2);
        lifetime.on_window_visibility_changed(2, false);
        assert!(lifetime.is_foreground());
        assert_eq!(vec!["activated"], *events.borrow());

        // Once the main page also hides, the app transitions to background.
        lifetime.on_visibility_state_changed("hidden");
        assert!(!lifetime.is_foreground());
        assert_eq!(vec!["activated", "deactivated"], *events.borrow());

        // Closing the popup clears its active-window and visibility tracking.
        lifetime.on_window_closed(2);
        assert_eq!(None, lifetime.active_window_id());
        assert_eq!(0, lifetime.visible_window_count());
    }
}
