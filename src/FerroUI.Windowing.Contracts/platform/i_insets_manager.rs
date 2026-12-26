use ferroui_geometry::Thickness;
use ferroui_platform_core::threading::Dispatcher;
use ferroui_platform_core::utilities::HandlerList;
use ferroui_platform_core::{Disposable, IDisposable};
use ferroui_rendering_contracts::media::Color;
use std::cell::Cell;
use std::rc::Rc;

ferroui_platform_core::ferro_thread_local! {
    static INSETS_PADDING_HOOK: Cell<Option<fn()>> = const { Cell::new(None) };
    static INSETS_PADDING_REQUESTED: Cell<bool> = const { Cell::new(false) };
}

/// Registers a UI-layer callback invoked when an [`InsetsManagerBase`] is created.
pub fn register_insets_padding_hook(hook: fn()) {
    INSETS_PADDING_HOOK.set(Some(hook));
    if INSETS_PADDING_REQUESTED.get() {
        hook();
    }
}

/// Signals that this thread has OS safe-area insets and top-levels should enable insets padding.
pub fn request_insets_padding() {
    INSETS_PADDING_REQUESTED.set(true);
    if let Some(hook) = INSETS_PADDING_HOOK.get() {
        hook();
    }
}

/// Whether safe-area insets padding has been requested on the current thread.
pub fn is_insets_padding_requested() -> bool {
    INSETS_PADDING_REQUESTED.get()
}

/// Manages the system bars and the safe area of a top-level.
pub trait IInsetsManager {
    fn is_system_bar_visible(&self) -> Option<bool>;
    fn set_is_system_bar_visible(&self, value: Option<bool>);
    fn display_edge_to_edge_preference(&self) -> bool;
    fn set_display_edge_to_edge_preference(&self, value: bool);
    fn displays_edge_to_edge(&self) -> bool;
    fn safe_area_padding(&self) -> Thickness;
    fn system_bar_color(&self) -> Option<Color>;
    fn set_system_bar_color(&self, value: Option<Color>);
    fn safe_area_changed(&self, handler: Rc<dyn Fn(&SafeAreaChangedArgs)>) -> Rc<dyn IDisposable>;
    fn system_gesture_insets(&self) -> Thickness {
        Thickness::default()
    }
}

/// A base implementation of [`IInsetsManager`] for platform backends.
pub struct InsetsManagerBase {
    is_system_bar_visible: Cell<Option<bool>>,
    display_edge_to_edge_preference: Cell<bool>,
    safe_area_padding: Cell<Thickness>,
    system_bar_color: Cell<Option<Color>>,
    safe_area_changed: Rc<HandlerList<dyn Fn(&SafeAreaChangedArgs)>>,
}

impl InsetsManagerBase {
    pub fn new() -> Self {
        request_insets_padding();
        Self {
            is_system_bar_visible: Cell::new(None),
            display_edge_to_edge_preference: Cell::new(false),
            safe_area_padding: Cell::new(Thickness::default()),
            system_bar_color: Cell::new(None),
            safe_area_changed: Rc::new(HandlerList::new()),
        }
    }

    pub fn set_safe_area_padding(&self, value: Thickness) {
        self.safe_area_padding.set(value);
    }

    pub fn on_safe_area_changed(&self, event_args: SafeAreaChangedArgs) {
        let handlers = self.safe_area_changed.clone();
        let _ = Dispatcher::ui_thread().invoke_local(move || {
            for (_, handler) in handlers.snapshot().iter() {
                handler(&event_args);
            }
        });
    }
}

impl Default for InsetsManagerBase {
    fn default() -> Self {
        Self::new()
    }
}

impl IInsetsManager for InsetsManagerBase {
    fn is_system_bar_visible(&self) -> Option<bool> {
        self.is_system_bar_visible.get()
    }

    fn set_is_system_bar_visible(&self, value: Option<bool>) {
        self.is_system_bar_visible.set(value);
    }

    fn display_edge_to_edge_preference(&self) -> bool {
        self.display_edge_to_edge_preference.get()
    }

    fn set_display_edge_to_edge_preference(&self, value: bool) {
        self.display_edge_to_edge_preference.set(value);
    }

    fn displays_edge_to_edge(&self) -> bool {
        self.display_edge_to_edge_preference.get()
    }

    fn safe_area_padding(&self) -> Thickness {
        self.safe_area_padding.get()
    }

    fn system_bar_color(&self) -> Option<Color> {
        self.system_bar_color.get()
    }

    fn set_system_bar_color(&self, value: Option<Color>) {
        self.system_bar_color.set(value);
    }

    fn safe_area_changed(&self, handler: Rc<dyn Fn(&SafeAreaChangedArgs)>) -> Rc<dyn IDisposable> {
        let token = self.safe_area_changed.add(handler);
        let handlers = self.safe_area_changed.clone();
        Disposable::create(move || {
            handlers.remove(token);
        })
    }
}

/// Provides data for the safe area changed event.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SafeAreaChangedArgs {
    safe_area_padding: Thickness,
}

impl SafeAreaChangedArgs {
    pub fn new(safe_are_padding: Thickness) -> Self {
        Self { safe_area_padding: safe_are_padding }
    }

    pub fn safe_area_padding(&self) -> Thickness {
        self.safe_area_padding
    }
}

/// The theme of the system bars.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum SystemBarTheme {
    Light = 0,
    Dark = 1,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_keeps_state_and_raises_safe_area_changed() {
        let _scope = Dispatcher::unit_test_scope();
        let insets = InsetsManagerBase::new();
        assert_eq!(insets.is_system_bar_visible(), None);
        assert!(!insets.displays_edge_to_edge());

        insets.set_display_edge_to_edge_preference(true);
        insets.set_is_system_bar_visible(Some(false));
        insets.set_system_bar_color(Some(Color::new(255, 1, 2, 3)));
        assert!(insets.display_edge_to_edge_preference());
        assert!(insets.displays_edge_to_edge());
        assert_eq!(insets.is_system_bar_visible(), Some(false));
        assert_eq!(insets.system_bar_color(), Some(Color::new(255, 1, 2, 3)));

        let received = Rc::new(Cell::new(None));
        let r = received.clone();
        let subscription = insets.safe_area_changed(Rc::new(move |e| r.set(Some(e.safe_area_padding()))));

        let padding = Thickness::new(1.0, 2.0, 3.0, 4.0);
        insets.set_safe_area_padding(padding);
        insets.on_safe_area_changed(SafeAreaChangedArgs::new(padding));
        assert_eq!(insets.safe_area_padding(), padding);
        assert_eq!(received.get(), Some(padding));

        subscription.dispose();
        received.set(None);
        insets.on_safe_area_changed(SafeAreaChangedArgs::new(padding));
        assert_eq!(received.get(), None);
    }
}
