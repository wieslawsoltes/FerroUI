//! The delegates the host hands to the system: a COM object of the
//! delegate's interface over a Rust closure, as the WinUI integration makes
//! them (`ferroui-winui`, `interop/event_handlers.rs`).
//!
//! Every delegate answers to `IAgileObject`: the system may call it, and
//! release it, on another thread than the one that made it (the suspension
//! is raised where the system raises it, the work posted to the dispatcher
//! is made on a thread of the pool). The closures are therefore `Send` and
//! `Sync`: they carry no state of a thread, and reach the state of the UI
//! thread through the thread-local values of the host, which another thread
//! does not see.
//!
//! The system calls a delegate through its own frames, which a panic must
//! not cross. On the UI thread the Windows backend's guard holds the
//! panic until the dispatcher loop returns from the system. On other
//! threads there is no loop to raise it again, so a panic ends the process.

use super::*;
use crate::framework_view::is_ui_thread;
use crate::process_end::{end_process, FAILURE_EXIT_CODE};
use crate::uwp_log;
use ferroui_microcom::{make_com_with, ComPtr, HResult, InterfaceEntry};
use ferroui_win32::wnd_proc_guard::guard;
use std::panic::{catch_unwind, AssertUnwindSafe};

fn guard_callback(what: &str, callback: impl FnOnce()) {
    if is_ui_thread() {
        guard((), callback);
    } else {
        match catch_unwind(AssertUnwindSafe(callback)) {
            Ok(()) => {}
            Err(_payload) => {
                uwp_log::error(&format!(
                    "{what} panicked off the UI thread: the application ends"
                ));
                end_process(FAILURE_EXIT_CODE);
            }
        }
    }
}

macro_rules! delegate {
    ($(#[$doc:meta])* $name:ident, $interface:ident, $implementation:ident, ($($arg:ident : $ty:ty),*)) => {
        $(#[$doc])*
        pub(crate) fn $name(handler: impl Fn($($ty),*) + Send + Sync + 'static) -> ComPtr<$interface> {
            struct Handler<F>(F);

            impl<F: Fn($($ty),*) + Send + Sync + 'static> $implementation for Handler<F> {
                fn invoke(&self, $($arg: $ty),*) -> Result<(), HResult> {
                    guard_callback(stringify!($interface), || (self.0)($($arg),*));
                    Ok(())
                }
            }

            impl<F: Fn($($ty),*) + Send + Sync + 'static> IAgileObjectImpl for Handler<F> {}

            make_com_with(Handler(handler), [InterfaceEntry::of::<IAgileObject>()])
        }
    };
}

delegate!(
    /// `TypedEventHandler<CoreWindow, KeyEventArgs>`: `KeyDown`, `KeyUp`.
    key_event_handler, TypedEventHandlerCoreWindowKeyEventArgs, TypedEventHandlerCoreWindowKeyEventArgsImpl,
    (sender: Option<&ICoreWindow>, args: Option<&IKeyEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreDispatcher, AcceleratorKeyEventArgs>`: `AcceleratorKeyActivated`.
    accelerator_key_handler, TypedEventHandlerCoreDispatcherAcceleratorKeyEventArgs,
    TypedEventHandlerCoreDispatcherAcceleratorKeyEventArgsImpl,
    (sender: Option<&ICoreDispatcher>, args: Option<&IAcceleratorKeyEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreWindow, WindowSizeChangedEventArgs>`: `SizeChanged`.
    size_changed_handler, TypedEventHandlerCoreWindowWindowSizeChangedEventArgs,
    TypedEventHandlerCoreWindowWindowSizeChangedEventArgsImpl,
    (sender: Option<&ICoreWindow>, args: Option<&IWindowSizeChangedEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreWindow, VisibilityChangedEventArgs>`: `VisibilityChanged`.
    visibility_changed_handler, TypedEventHandlerCoreWindowVisibilityChangedEventArgs,
    TypedEventHandlerCoreWindowVisibilityChangedEventArgsImpl,
    (sender: Option<&ICoreWindow>, args: Option<&IVisibilityChangedEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreWindow, WindowActivatedEventArgs>`: `CoreWindow.Activated`.
    window_activated_handler, TypedEventHandlerCoreWindowWindowActivatedEventArgs,
    TypedEventHandlerCoreWindowWindowActivatedEventArgsImpl,
    (sender: Option<&ICoreWindow>, args: Option<&IWindowActivatedEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreWindow, CoreWindowEventArgs>`: `Closed`.
    window_closed_handler, TypedEventHandlerCoreWindowCoreWindowEventArgs, TypedEventHandlerCoreWindowCoreWindowEventArgsImpl,
    (sender: Option<&ICoreWindow>, args: Option<&ICoreWindowEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreApplicationView, IActivatedEventArgs>`: `Activated`.
    activated_handler, TypedEventHandlerCoreApplicationViewActivatedEventArgs,
    TypedEventHandlerCoreApplicationViewActivatedEventArgsImpl,
    (sender: Option<&ICoreApplicationView>, args: Option<&IInspectable>)
);

delegate!(
    /// `EventHandler<SuspendingEventArgs>`: `CoreApplication.Suspending`.
    suspending_handler, EventHandlerSuspendingEventArgs, EventHandlerSuspendingEventArgsImpl,
    (sender: Option<&IInspectable>, args: Option<&ISuspendingEventArgs>)
);

delegate!(
    /// `EventHandler<Object>`: `CoreApplication.Resuming`, `CoreApplication.Exiting`.
    object_handler, EventHandlerObject, EventHandlerObjectImpl,
    (sender: Option<&IInspectable>, args: Option<&IInspectable>)
);

delegate!(
    /// `EventHandler<BackRequestedEventArgs>`: `SystemNavigationManager.BackRequested`.
    back_requested_handler, EventHandlerBackRequestedEventArgs, EventHandlerBackRequestedEventArgsImpl,
    (sender: Option<&IInspectable>, args: Option<&IBackRequestedEventArgs>)
);

delegate!(
    /// `TypedEventHandler<DisplayInformation, Object>`: `DpiChanged`.
    dpi_changed_handler, TypedEventHandlerDisplayInformationObject, TypedEventHandlerDisplayInformationObjectImpl,
    (sender: Option<&IDisplayInformation>, args: Option<&IInspectable>)
);

/// `DispatchedHandler`: work for `CoreDispatcher.RunAsync`, which may be
/// made on any thread and runs once on the thread of the dispatcher.
pub(crate) fn dispatched_handler(
    work: impl FnOnce() + Send + 'static,
) -> ComPtr<DispatchedHandler> {
    struct Work(std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>>);

    impl DispatchedHandlerImpl for Work {
        fn invoke(&self) -> Result<(), HResult> {
            let work = self
                .0
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            if let Some(work) = work {
                guard_callback("CoreDispatcher.RunAsync", work);
            }
            Ok(())
        }
    }

    impl IAgileObjectImpl for Work {}

    make_com_with(
        Work(std::sync::Mutex::new(Some(Box::new(work)))),
        [InterfaceEntry::of::<IAgileObject>()],
    )
}

delegate!(
    /// `EventHandler<Gamepad>`: controller arrival and removal.
    gamepad_event_handler, EventHandlerGamepad, EventHandlerGamepadImpl,
    (sender: Option<&IInspectable>, args: Option<&IGamepad>)
);

delegate!(
    /// `TypedEventHandler<CoreWindow, CharacterReceivedEventArgs>`: `CharacterReceived`.
    character_received_handler, TypedEventHandlerCoreWindowCharacterReceivedEventArgs,
    TypedEventHandlerCoreWindowCharacterReceivedEventArgsImpl,
    (sender: Option<&ICoreWindow>, args: Option<&ICharacterReceivedEventArgs>)
);

delegate!(
    /// `TypedEventHandler<InputPane, InputPaneVisibilityEventArgs>`: `Showing`, `Hiding`.
    input_pane_visibility_handler, TypedEventHandlerInputPaneVisibilityEventArgs,
    TypedEventHandlerInputPaneVisibilityEventArgsImpl,
    (sender: Option<&IInputPane>, args: Option<&IInputPaneVisibilityEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreTextEditContext, CoreTextTextRequestedEventArgs>`.
    core_text_text_requested_handler, TypedEventHandlerCoreTextTextRequested,
    TypedEventHandlerCoreTextTextRequestedImpl,
    (sender: Option<&ICoreTextEditContext>, args: Option<&ICoreTextTextRequestedEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreTextEditContext, CoreTextSelectionRequestedEventArgs>`.
    core_text_selection_requested_handler, TypedEventHandlerCoreTextSelectionRequested,
    TypedEventHandlerCoreTextSelectionRequestedImpl,
    (sender: Option<&ICoreTextEditContext>, args: Option<&ICoreTextSelectionRequestedEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreTextEditContext, CoreTextLayoutRequestedEventArgs>`.
    core_text_layout_requested_handler, TypedEventHandlerCoreTextLayoutRequested,
    TypedEventHandlerCoreTextLayoutRequestedImpl,
    (sender: Option<&ICoreTextEditContext>, args: Option<&ICoreTextLayoutRequestedEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreTextEditContext, CoreTextTextUpdatingEventArgs>`.
    core_text_text_updating_handler, TypedEventHandlerCoreTextTextUpdating,
    TypedEventHandlerCoreTextTextUpdatingImpl,
    (sender: Option<&ICoreTextEditContext>, args: Option<&ICoreTextTextUpdatingEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreTextEditContext, CoreTextSelectionUpdatingEventArgs>`.
    core_text_selection_updating_handler, TypedEventHandlerCoreTextSelectionUpdating,
    TypedEventHandlerCoreTextSelectionUpdatingImpl,
    (sender: Option<&ICoreTextEditContext>, args: Option<&ICoreTextSelectionUpdatingEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreTextEditContext, CoreTextFormatUpdatingEventArgs>`.
    core_text_format_updating_handler, TypedEventHandlerCoreTextFormatUpdating,
    TypedEventHandlerCoreTextFormatUpdatingImpl,
    (sender: Option<&ICoreTextEditContext>, args: Option<&ICoreTextFormatUpdatingEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreTextEditContext, CoreTextCompositionStartedEventArgs>`.
    core_text_composition_started_handler, TypedEventHandlerCoreTextCompositionStarted,
    TypedEventHandlerCoreTextCompositionStartedImpl,
    (sender: Option<&ICoreTextEditContext>, args: Option<&ICoreTextCompositionStartedEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreTextEditContext, CoreTextCompositionCompletedEventArgs>`.
    core_text_composition_completed_handler, TypedEventHandlerCoreTextCompositionCompleted,
    TypedEventHandlerCoreTextCompositionCompletedImpl,
    (sender: Option<&ICoreTextEditContext>, args: Option<&ICoreTextCompositionCompletedEventArgs>)
);

delegate!(
    /// `TypedEventHandler<CoreTextEditContext, Object>`: `FocusRemoved`.
    core_text_focus_removed_handler, TypedEventHandlerCoreTextFocusRemoved,
    TypedEventHandlerCoreTextFocusRemovedImpl,
    (sender: Option<&ICoreTextEditContext>, args: Option<&IInspectable>)
);
