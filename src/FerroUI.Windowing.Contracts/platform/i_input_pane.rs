use crate::easing::IEasing;
use ferroui_geometry::Rect;
use ferroui_platform_core::threading::Dispatcher;
use ferroui_platform_core::utilities::HandlerList;
use ferroui_platform_core::{Disposable, IDisposable};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

ferroui_platform_core::ferro_thread_local! {
    static INPUT_PANE_PADDING_HOOK: Cell<Option<fn()>> = const { Cell::new(None) };
    static INPUT_PANE_PADDING_REQUESTED: Cell<bool> = const { Cell::new(false) };
}

/// Registers a UI-layer callback invoked when an [`InputPaneBase`] is created.
pub fn register_input_pane_padding_hook(hook: fn()) {
    INPUT_PANE_PADDING_HOOK.set(Some(hook));
    if INPUT_PANE_PADDING_REQUESTED.get() {
        hook();
    }
}

/// Signals that this thread has an OS input pane and top-levels should enable input-pane padding.
pub fn request_input_pane_padding() {
    super::request_insets_padding();
    INPUT_PANE_PADDING_REQUESTED.set(true);
    if let Some(hook) = INPUT_PANE_PADDING_HOOK.get() {
        hook();
    }
}

/// Whether input-pane padding has been requested on the current thread.
pub fn is_input_pane_padding_requested() -> bool {
    INPUT_PANE_PADDING_REQUESTED.get()
}

/// Listener for the platform's input pane (e.g. software keyboard). Provides
/// access to the input pane height and state.
pub trait IInputPane {
    /// The current input pane state.
    fn state(&self) -> InputPaneState;

    /// The current input pane bounds.
    fn occluded_rect(&self) -> Rect;

    /// Occurs when the input pane's state has changed.
    ///
    /// Disposing the returned value removes the handler.
    fn state_changed(&self, handler: Rc<dyn Fn(&InputPaneStateEventArgs)>) -> Rc<dyn IDisposable>;
}

/// A base implementation of [`IInputPane`] for platform backends: keeps the
/// state and raises the state changed event.
pub struct InputPaneBase {
    state: Cell<InputPaneState>,
    occluded_rect: Cell<Rect>,
    state_changed: Rc<HandlerList<dyn Fn(&InputPaneStateEventArgs)>>,
}

impl Default for InputPaneBase {
    fn default() -> Self {
        request_input_pane_padding();
        Self { state: Cell::default(), occluded_rect: Cell::default(), state_changed: Rc::default() }
    }
}

impl InputPaneBase {
    /// Creates a closed input pane.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the current input pane state.
    pub fn set_state(&self, value: InputPaneState) {
        self.state.set(value);
    }

    /// Sets the current input pane bounds.
    pub fn set_occluded_rect(&self, value: Rect) {
        self.occluded_rect.set(value);
    }

    /// Raises the state changed event on the UI thread.
    pub fn on_state_changed(&self, event_args: InputPaneStateEventArgs) {
        let handlers = self.state_changed.clone();
        let _ = Dispatcher::ui_thread().invoke_local(move || {
            for (_, handler) in handlers.snapshot().iter() {
                handler(&event_args);
            }
        });
    }
}

impl IInputPane for InputPaneBase {
    fn state(&self) -> InputPaneState {
        self.state.get()
    }

    fn occluded_rect(&self) -> Rect {
        self.occluded_rect.get()
    }

    fn state_changed(&self, handler: Rc<dyn Fn(&InputPaneStateEventArgs)>) -> Rc<dyn IDisposable> {
        let token = self.state_changed.add(handler);
        let handlers = self.state_changed.clone();
        Disposable::create(move || {
            handlers.remove(token);
        })
    }
}

/// The input pane opened state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum InputPaneState {
    #[default]
    Closed = 0,
    Open = 1,
}

/// Provides state change information about the input pane.
#[derive(Clone)]
pub struct InputPaneStateEventArgs {
    new_state: InputPaneState,
    start_rect: Option<Rect>,
    end_rect: Rect,
    animation_duration: Duration,
    easing: Option<Rc<dyn IEasing>>,
}

impl InputPaneStateEventArgs {
    pub fn new(new_state: InputPaneState, start_rect: Option<Rect>, end_rect: Rect) -> Self {
        Self::with_animation(new_state, start_rect, end_rect, Duration::ZERO, None)
    }

    pub fn with_animation(
        new_state: InputPaneState,
        start_rect: Option<Rect>,
        end_rect: Rect,
        animation_duration: Duration,
        easing: Option<Rc<dyn IEasing>>,
    ) -> Self {
        Self { new_state, start_rect, end_rect, animation_duration, easing }
    }

    pub fn new_state(&self) -> InputPaneState {
        self.new_state
    }

    pub fn start_rect(&self) -> Option<Rect> {
        self.start_rect
    }

    pub fn end_rect(&self) -> Rect {
        self.end_rect
    }

    pub fn animation_duration(&self) -> Duration {
        self.animation_duration
    }

    pub fn easing(&self) -> Option<&Rc<dyn IEasing>> {
        self.easing.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn base_keeps_state_and_raises_state_changed() {
        let _scope = Dispatcher::unit_test_scope();
        let pane = InputPaneBase::new();
        assert_eq!(pane.state(), InputPaneState::Closed);
        assert_eq!(pane.occluded_rect(), Rect::default());

        let received = Rc::new(RefCell::new(Vec::new()));
        let r = received.clone();
        let subscription = pane.state_changed(Rc::new(move |e| r.borrow_mut().push(e.clone())));

        let open_rect = Rect::new(0.0, 200.0, 200.0, 200.0);
        pane.set_occluded_rect(open_rect);
        pane.set_state(InputPaneState::Open);
        pane.on_state_changed(InputPaneStateEventArgs::new(pane.state(), Some(Rect::default()), open_rect));

        assert_eq!(pane.state(), InputPaneState::Open);
        assert_eq!(pane.occluded_rect(), open_rect);
        assert_eq!(received.borrow().len(), 1);
        assert_eq!(received.borrow()[0].new_state(), InputPaneState::Open);

        subscription.dispose();
        pane.on_state_changed(InputPaneStateEventArgs::new(InputPaneState::Closed, Some(open_rect), Rect::default()));
        assert_eq!(received.borrow().len(), 1);
    }
}
