//! WinRT text input and on-screen keyboard integration for UWP / Xbox
//! (`Windows.UI.Text.Core.CoreTextEditContext` + `Windows.UI.ViewManagement.InputPane`).
//!
//! All range normalization, UTF-16 editing/surrogate coalescing, input-scope
//! mapping, and input-pane state transitions compile and run unit tests on
//! every host; the WinRT COM calls compile on `#[cfg(windows)]`.

use crate::interop::{CoreTextInputScope, Rect};
use ferroui_base::input::text_input::TextInputContentType;
use ferroui_base::Rect as FerroRect;
use ferroui_controls::platform::InputPaneState;

/// Clamps `value` to `[min, max]`.
fn clamp_i32(value: i32, min: i32, max: i32) -> i32 {
    value.max(min).min(max)
}

/// Normalizes a directed FerroUI selection (`start`, `end`) into an ordered,
/// in-bounds WinRT `CoreTextRange` tuple `(lo, hi)` satisfying
/// `0 <= lo <= hi <= max(0, text_len)`.
pub fn normalize_core_text_range(start: i32, end: i32, text_len: i32) -> (i32, i32) {
    let len = text_len.max(0);
    let s = clamp_i32(start, 0, len);
    let e = clamp_i32(end, 0, len);
    (s.min(e), s.max(e))
}

/// Maps a FerroUI [`TextInputContentType`] to the corresponding WinRT
/// [`CoreTextInputScope`] so the Xbox / Windows on-screen keyboard picks the
/// matching layout (numeric, email, URL, search, password, etc.).
pub const fn core_text_scope_for_content_type(content_type: TextInputContentType) -> CoreTextInputScope {
    match content_type {
        TextInputContentType::TelephoneNumber => CoreTextInputScope::TelephoneNumber,
        TextInputContentType::UserName => CoreTextInputScope::UserName,
        TextInputContentType::Password | TextInputContentType::NewPassword => CoreTextInputScope::Password,
        TextInputContentType::Email => CoreTextInputScope::EmailAddress,
        TextInputContentType::Url => CoreTextInputScope::Url,
        TextInputContentType::Search => CoreTextInputScope::Search,
        TextInputContentType::Digits | TextInputContentType::OneTimeCode => CoreTextInputScope::Digits,
        TextInputContentType::Pin => CoreTextInputScope::PinNumeric,
        TextInputContentType::Number => CoreTextInputScope::Number,
        TextInputContentType::Name
        | TextInputContentType::GivenName
        | TextInputContentType::MiddleName
        | TextInputContentType::FamilyName => CoreTextInputScope::PersonalFullName,
        TextInputContentType::Alpha => CoreTextInputScope::AlphanumericHalfWidth,
        TextInputContentType::Social => CoreTextInputScope::Chat,
        _ => CoreTextInputScope::Text,
    }
}

/// Returns `true` for C0 / C1 control characters (`< 0x20` or `0x7F..=0x9F`).
fn is_control(unit: u16) -> bool {
    unit < 0x20 || (0x7F..=0x9F).contains(&unit)
}

/// Converts a UTF-16 code unit from `CoreWindow.CharacterReceived` into text
/// for FerroUI, coalescing surrogate pairs across consecutive events and
/// skipping control characters other than CR, LF, and TAB.
pub fn received_text(pending_high_surrogate: &mut Option<u16>, unit: u16) -> Option<String> {
    if is_control(unit) && unit != u16::from(b'\r') && unit != u16::from(b'\n') && unit != u16::from(b'\t') {
        return None;
    }
    if (0xD800..0xDC00).contains(&unit) {
        *pending_high_surrogate = Some(unit);
        return None;
    }
    if (0xDC00..0xE000).contains(&unit) {
        let high = pending_high_surrogate.take()?;
        return String::from_utf16(&[high, unit]).ok();
    }
    *pending_high_surrogate = None;
    String::from_utf16(&[unit]).ok()
}

/// Extracts `length` UTF-16 code units starting at `start` as a lossy UTF-8 string.
pub(crate) fn utf16_substring(text: &[u16], start: i32, length: i32) -> String {
    let start = start.max(0) as usize;
    let end = start.saturating_add(length.max(0) as usize).min(text.len());
    String::from_utf16_lossy(&text[start.min(end)..end])
}

/// Splices `replacement` into `text` over `[start, end)` (in UTF-16 code units).
pub(crate) fn utf16_splice(text: &[u16], start: i32, end: i32, replacement: &[u16]) -> Vec<u16> {
    let len = text.len() as i32;
    let (start, end) = normalize_core_text_range(start, end, len);
    let (start, end) = (start as usize, end as usize);
    let mut out = Vec::with_capacity(text.len() - (end - start) + replacement.len());
    out.extend_from_slice(&text[..start]);
    out.extend_from_slice(replacement);
    out.extend_from_slice(&text[end..]);
    out
}

/// Returns an owned slice of exact UTF-16 code units requested by CoreText.
pub(crate) fn utf16_requested_units(text: &[u16], start: i32, end: i32) -> Vec<u16> {
    let (start, end) = normalize_core_text_range(start, end, text.len() as i32);
    text[start as usize..end as usize].to_vec()
}

/// Converts a WinRT `Rect` (in effective pixels / DIPs) to a sanitized `FerroRect`.
pub fn occluded_rect_from_winrt(rect: Rect) -> FerroRect {
    let x = if rect.x.is_finite() { f64::from(rect.x) } else { 0.0 };
    let y = if rect.y.is_finite() { f64::from(rect.y) } else { 0.0 };
    let w = if rect.width.is_finite() && rect.width > 0.0 { f64::from(rect.width) } else { 0.0 };
    let h = if rect.height.is_finite() && rect.height > 0.0 { f64::from(rect.height) } else { 0.0 };
    FerroRect::new(x, y, w, h)
}

/// Computes the next `(occluded_rect, InputPaneState)` and whether anything changed.
pub fn input_pane_transition(
    old: (FerroRect, InputPaneState),
    showing: bool,
    occluded_rect: FerroRect,
) -> ((FerroRect, InputPaneState), bool) {
    let next = if showing {
        (occluded_rect, InputPaneState::Open)
    } else {
        (FerroRect::default(), InputPaneState::Closed)
    };
    (next, old != next)
}

#[cfg(windows)]
pub(crate) use imp::UwpInputPaneFeatureProvider;
#[cfg(windows)]
pub use imp::{UwpInputPane, UwpTextInputMethod};

#[cfg(windows)]
mod imp {
    use super::{
        core_text_scope_for_content_type, input_pane_transition, normalize_core_text_range,
        occluded_rect_from_winrt, utf16_requested_units, utf16_splice, utf16_substring,
    };
    use crate::interop::delegates::*;
    use crate::interop::win_rt::{factory, take_string};
    use crate::interop::{IInputPane as WinRtInputPane, *};
    use crate::uwp_input::timestamp_ms;
    use crate::uwp_log;
    use ferroui_base::input::raw::{
        dispatch_legacy_raw_input_event, IRawInputEventArgs, RawKeyEventArgs, RawKeyEventType,
        RawTextInputEventArgs,
    };
    use ferroui_base::input::text_input::{
        ITextInputMethodClient, ITextInputMethodImpl, TextInputOptionsData, TextSelection,
    };
    use ferroui_base::input::{
        IInputDevice, IInputRoot, IKeyboardDevice, Key, KeyDeviceType, PhysicalKey,
        RawInputModifiers,
    };
    use ferroui_base::platform::IOptionalFeatureProvider;
    use ferroui_base::reactive::{IDisposable, Subscription};
    use ferroui_base::{FerroLocator, LocatorExtensions, Rect as FerroRect};
    use ferroui_controls::platform::{
        IInputPane, ITopLevelImpl, InputPaneBase, InputPaneState, InputPaneStateEventArgs,
    };
    use ferroui_microcom::{ComPtr, HResult};
    use ferroui_win32::win_rt::HStringInterop;
    use ferroui_win32::SwapChainTopLevelImpl;
    use std::any::{Any, TypeId};
    use std::cell::{Cell, RefCell};
    use std::rc::{Rc, Weak};

    ferroui_base::ferro_thread_local! {
        static ACTIVE_INPUT_PANE: RefCell<Weak<UwpInputPane>> = const { RefCell::new(Weak::new()) };
        static ACTIVE_TEXT_INPUT: RefCell<Weak<UwpTextInputMethod>> = const { RefCell::new(Weak::new()) };
    }

    fn with_input_pane(action: impl FnOnce(&Rc<UwpInputPane>)) {
        let pane = ACTIVE_INPUT_PANE.try_with(|slot| slot.borrow().upgrade()).ok().flatten();
        if let Some(pane) = pane {
            action(&pane);
        }
    }

    fn with_text_input(action: impl FnOnce(&Rc<UwpTextInputMethod>)) {
        let method = ACTIVE_TEXT_INPUT.try_with(|slot| slot.borrow().upgrade()).ok().flatten();
        if let Some(method) = method {
            action(&method);
        }
    }

    fn range(start: i32, end: i32) -> CoreTextRange {
        CoreTextRange {
            start_caret_position: start,
            end_caret_position: end,
        }
    }

    /// WinRT `Windows.UI.ViewManagement.InputPane` adapter implementing FerroUI's [`IInputPane`].
    pub struct UwpInputPane {
        base: InputPaneBase,
        pane: RefCell<Option<ComPtr<WinRtInputPane>>>,
        showing_token: Cell<Option<EventRegistrationToken>>,
        hiding_token: Cell<Option<EventRegistrationToken>>,
        disposed: Cell<bool>,
    }

    impl UwpInputPane {
        /// Acquires `InputPane.GetForCurrentView()` for the active `CoreWindow` UI thread.
        pub fn try_create() -> Option<Rc<UwpInputPane>> {
            let pane_com = factory::<IInputPaneStatics>("Windows.UI.ViewManagement.InputPane")
                .and_then(|statics| statics.get_for_current_view()?.ok_or(HResult::POINTER));
            let pane_com = match pane_com {
                Ok(pane) => pane,
                Err(error) => {
                    uwp_log::warn(&format!("InputPane.GetForCurrentView unavailable: {error}"));
                    return None;
                }
            };

            let this = Rc::new(UwpInputPane {
                base: InputPaneBase::new(),
                pane: RefCell::new(Some(pane_com.clone())),
                showing_token: Cell::new(None),
                hiding_token: Cell::new(None),
                disposed: Cell::new(false),
            });
            ACTIVE_INPUT_PANE.with(|slot| *slot.borrow_mut() = Rc::downgrade(&this));

            if let Ok(rect) = pane_com.occluded_rect() {
                let rect = occluded_rect_from_winrt(rect);
                if rect.width > 0.0 && rect.height > 0.0 {
                    this.base.set_occluded_rect(rect);
                    this.base.set_state(InputPaneState::Open);
                }
            }

            match pane_com.add_showing(Some(&input_pane_visibility_handler(|_, args| {
                let rect = args
                    .and_then(|args| args.occluded_rect().ok())
                    .map(occluded_rect_from_winrt)
                    .unwrap_or_default();
                with_input_pane(|pane| pane.on_visibility_changed(true, rect));
            }))) {
                Ok(token) => this.showing_token.set(Some(token)),
                Err(error) => uwp_log::warn(&format!("InputPane.Showing subscription failed: {error}")),
            }
            match pane_com.add_hiding(Some(&input_pane_visibility_handler(|_, args| {
                let rect = args
                    .and_then(|args| args.occluded_rect().ok())
                    .map(occluded_rect_from_winrt)
                    .unwrap_or_default();
                with_input_pane(|pane| pane.on_visibility_changed(false, rect));
            }))) {
                Ok(token) => this.hiding_token.set(Some(token)),
                Err(error) => uwp_log::warn(&format!("InputPane.Hiding subscription failed: {error}")),
            }

            uwp_log::info("InputPane initialized for CoreWindow");
            Some(this)
        }

        /// Requests that the system on-screen keyboard appear (`IInputPane2::TryShow`).
        pub fn try_show(&self) -> bool {
            if self.disposed.get() {
                return false;
            }
            let Some(pane) = self.pane.borrow().clone() else {
                return false;
            };
            pane.cast::<IInputPane2>()
                .and_then(|pane2| pane2.try_show())
                .is_ok_and(|shown| shown != 0)
        }

        /// Requests that the system on-screen keyboard hide (`IInputPane2::TryHide`).
        pub fn try_hide(&self) -> bool {
            if self.disposed.get() {
                return false;
            }
            let Some(pane) = self.pane.borrow().clone() else {
                return false;
            };
            pane.cast::<IInputPane2>()
                .and_then(|pane2| pane2.try_hide())
                .is_ok_and(|hidden| hidden != 0)
        }

        fn on_visibility_changed(&self, showing: bool, occluded_rect: FerroRect) {
            if self.disposed.get() {
                return;
            }
            let old = (self.base.occluded_rect(), self.base.state());
            let ((rect, state), changed) = input_pane_transition(old, showing, occluded_rect);
            self.base.set_occluded_rect(rect);
            self.base.set_state(state);
            if changed {
                self.base
                    .on_state_changed(InputPaneStateEventArgs::new(state, None, rect));
            }
        }

        /// Unsubscribes from `InputPane` events and releases the COM object.
        pub fn dispose(&self) {
            if self.disposed.replace(true) {
                return;
            }
            if let Some(pane) = self.pane.borrow_mut().take() {
                if let Some(token) = self.showing_token.take() {
                    let _ = pane.remove_showing(token);
                }
                if let Some(token) = self.hiding_token.take() {
                    let _ = pane.remove_hiding(token);
                }
            }
            let _ = ACTIVE_INPUT_PANE.try_with(|slot| *slot.borrow_mut() = Weak::new());
        }
    }

    impl IInputPane for UwpInputPane {
        fn state(&self) -> InputPaneState {
            self.base.state()
        }

        fn occluded_rect(&self) -> FerroRect {
            self.base.occluded_rect()
        }

        fn state_changed(&self, handler: Rc<dyn Fn(&InputPaneStateEventArgs)>) -> Rc<dyn IDisposable> {
            self.base.state_changed(handler)
        }
    }

    impl Drop for UwpInputPane {
        fn drop(&mut self) {
            self.dispose();
        }
    }

    /// Exposes [`UwpInputPane`] as `dyn IInputPane` through `SwapChainTopLevelImpl::set_extra_feature_provider`.
    pub(crate) struct UwpInputPaneFeatureProvider(Rc<UwpInputPane>);

    impl UwpInputPaneFeatureProvider {
        pub(crate) fn new(pane: Rc<UwpInputPane>) -> Self {
            Self(pane)
        }
    }

    impl IOptionalFeatureProvider for UwpInputPaneFeatureProvider {
        fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
            if feature_type == TypeId::of::<dyn IInputPane>() {
                let pane: Rc<dyn IInputPane> = self.0.clone();
                return Some(Rc::new(pane) as Rc<dyn Any>);
            }
            None
        }
    }

    /// Bridges FerroUI's [`ITextInputMethodImpl`] to WinRT's `CoreTextEditContext`
    /// and coordinates with [`UwpInputPane`] so Xbox / UWP on-screen keyboards
    /// and IMEs work seamlessly on `CoreWindow`.
    pub struct UwpTextInputMethod {
        this: Weak<UwpTextInputMethod>,
        top_level: Weak<SwapChainTopLevelImpl>,
        input_root_getter: Box<dyn Fn() -> Option<Rc<dyn IInputRoot>>>,
        window: Weak<ComPtr<ICoreWindow>>,
        input_pane: Option<Rc<UwpInputPane>>,

        edit_context: RefCell<Option<ComPtr<ICoreTextEditContext>>>,
        context_subscriptions: RefCell<Vec<Box<dyn FnOnce()>>>,
        client: RefCell<Option<Rc<dyn ITextInputMethodClient>>>,
        client_events: RefCell<Vec<Subscription>>,

        window_has_focus: Cell<bool>,
        is_composing: Cell<bool>,
        ime_text: RefCell<Vec<u16>>,
        ime_selection: Cell<CoreTextRange>,
        composition_start: Cell<i32>,
        composition_length: Cell<i32>,
        cursor_rect: Cell<FerroRect>,
        input_scope: Cell<CoreTextInputScope>,
        suppress_client_echo: Cell<bool>,
        disposed: Cell<bool>,
    }

    impl UwpTextInputMethod {
        pub(crate) fn new(
            top_level: Weak<SwapChainTopLevelImpl>,
            input_root_getter: Box<dyn Fn() -> Option<Rc<dyn IInputRoot>>>,
            window: Weak<ComPtr<ICoreWindow>>,
            input_pane: Option<Rc<UwpInputPane>>,
        ) -> Rc<UwpTextInputMethod> {
            let method = Rc::new_cyclic(|this| UwpTextInputMethod {
                this: this.clone(),
                top_level,
                input_root_getter,
                window,
                input_pane,
                edit_context: RefCell::new(None),
                context_subscriptions: RefCell::new(Vec::new()),
                client: RefCell::new(None),
                client_events: RefCell::new(Vec::new()),
                window_has_focus: Cell::new(true),
                is_composing: Cell::new(false),
                ime_text: RefCell::new(Vec::new()),
                ime_selection: Cell::new(range(0, 0)),
                composition_start: Cell::new(0),
                composition_length: Cell::new(0),
                cursor_rect: Cell::new(FerroRect::default()),
                input_scope: Cell::new(CoreTextInputScope::Text),
                suppress_client_echo: Cell::new(false),
                disposed: Cell::new(false),
            });
            ACTIVE_TEXT_INPUT.with(|slot| *slot.borrow_mut() = Rc::downgrade(&method));
            method
        }

        /// Whether a `CoreTextEditContext` is currently active for a focused text client.
        pub(crate) fn is_core_text_active(&self) -> bool {
            self.window_has_focus.get()
                && self.client.borrow().is_some()
                && self.edit_context.borrow().is_some()
        }

        /// Called by `framework_view` on `CoreWindow.Activated`.
        pub(crate) fn on_window_focus_changed(&self, has_focus: bool) {
            if self.disposed.get() {
                return;
            }
            self.window_has_focus.set(has_focus);
            let Some(ctx) = self.edit_context.borrow().clone() else {
                return;
            };
            if has_focus && self.client.borrow().is_some() {
                let _ = ctx.notify_focus_enter();
            } else {
                let _ = ctx.notify_focus_leave();
                if let Some(pane) = &self.input_pane {
                    pane.try_hide();
                }
            }
        }

        /// Called during `CoreApplication.Suspending` to cleanly release focus and hide the OSK.
        pub(crate) fn on_suspend(&self) {
            self.on_window_focus_changed(false);
        }

        /// Unsubscribes from all WinRT `CoreTextEditContext` and client events.
        pub fn dispose(&self) {
            if self.disposed.replace(true) {
                return;
            }
            drop(self.client_events.take());
            self.client.borrow_mut().take();
            if let Some(ctx) = self.edit_context.borrow().as_ref() {
                let _ = ctx.notify_focus_leave();
            }
            for unsub in std::mem::take(&mut *self.context_subscriptions.borrow_mut()).into_iter().rev() {
                unsub();
            }
            self.edit_context.borrow_mut().take();
            let _ = ACTIVE_TEXT_INPUT.try_with(|slot| *slot.borrow_mut() = Weak::new());
        }

        fn get_or_create_context(&self) -> Option<ComPtr<ICoreTextEditContext>> {
            if self.disposed.get() {
                return None;
            }
            if let Some(ctx) = self.edit_context.borrow().as_ref() {
                return Some(ctx.clone());
            }

            let created = (|| -> Result<ComPtr<ICoreTextEditContext>, HResult> {
                let statics = factory::<ICoreTextServicesManagerStatics>(
                    "Windows.UI.Text.Core.CoreTextServicesManager",
                )?;
                let manager = statics.get_for_current_view()?.ok_or(HResult::POINTER)?;
                let ctx = manager.create_edit_context()?.ok_or(HResult::POINTER)?;
                ctx.set_input_pane_display_policy(CoreTextInputPaneDisplayPolicy::Automatic)?;
                ctx.set_input_scope(self.input_scope.get())?;

                let mut unsubs: Vec<Box<dyn FnOnce()>> = Vec::with_capacity(9);
                macro_rules! sub {
                    ($add:ident, $rem:ident, $ctor:ident, $method:ident) => {{
                        let token = ctx.$add(Some(&$ctor(|sender, args| {
                            if let (Some(sender), Some(args)) = (sender, args) {
                                with_text_input(|this| this.$method(sender, args));
                            }
                        })))?;
                        let ctx_ref = ctx.clone();
                        unsubs.push(Box::new(move || {
                            let _ = ctx_ref.$rem(token);
                        }));
                    }};
                }
                sub!(add_text_requested, remove_text_requested, core_text_text_requested_handler, on_text_requested);
                sub!(add_selection_requested, remove_selection_requested, core_text_selection_requested_handler, on_selection_requested);
                sub!(add_layout_requested, remove_layout_requested, core_text_layout_requested_handler, on_layout_requested);
                sub!(add_text_updating, remove_text_updating, core_text_text_updating_handler, on_text_updating);
                sub!(add_selection_updating, remove_selection_updating, core_text_selection_updating_handler, on_selection_updating);
                sub!(add_format_updating, remove_format_updating, core_text_format_updating_handler, on_format_updating);
                sub!(add_composition_started, remove_composition_started, core_text_composition_started_handler, on_composition_started);
                sub!(add_composition_completed, remove_composition_completed, core_text_composition_completed_handler, on_composition_completed);

                let focus_token = ctx.add_focus_removed(Some(&core_text_focus_removed_handler(|sender, args| {
                    if let Some(sender) = sender {
                        with_text_input(|this| this.on_focus_removed(sender, args));
                    }
                })))?;
                let ctx_ref = ctx.clone();
                unsubs.push(Box::new(move || {
                    let _ = ctx_ref.remove_focus_removed(focus_token);
                }));

                *self.context_subscriptions.borrow_mut() = unsubs;
                Ok(ctx)
            })();

            match created {
                Ok(ctx) => {
                    *self.edit_context.borrow_mut() = Some(ctx.clone());
                    uwp_log::info("CoreTextEditContext initialized for CoreWindow");
                    Some(ctx)
                }
                Err(error) => {
                    uwp_log::warn(&format!("CoreTextEditContext unavailable: {error}"));
                    None
                }
            }
        }

        fn reset_composition_state(&self) {
            self.is_composing.set(false);
            self.composition_start.set(0);
            self.composition_length.set(0);
        }

        fn sync_from_client(&self, notify_server: bool) {
            let Some(client) = self.client.borrow().clone() else {
                self.ime_text.borrow_mut().clear();
                self.ime_selection.set(range(0, 0));
                return;
            };

            let text: Vec<u16> = client.surrounding_text().encode_utf16().collect();
            let sel = client.selection();
            let text_len = text.len() as i32;
            let (lo, hi) = normalize_core_text_range(sel.start, sel.end, text_len);
            *self.ime_text.borrow_mut() = text;
            self.ime_selection.set(range(lo, hi));

            if notify_server {
                if let Some(ctx) = self.edit_context.borrow().clone() {
                    let _ = ctx.notify_text_changed(range(0, i32::MAX), text_len, self.ime_selection.get());
                    let _ = ctx.notify_layout_changed();
                }
            }
        }

        fn on_client_surrounding_text_changed(&self) {
            if self.suppress_client_echo.get() || self.is_composing.get() {
                return;
            }
            self.sync_from_client(true);
        }

        fn on_client_selection_changed(&self) {
            if self.suppress_client_echo.get() || self.is_composing.get() {
                return;
            }
            let (Some(client), Some(ctx)) = (self.client.borrow().clone(), self.edit_context.borrow().clone()) else {
                return;
            };
            let sel = client.selection();
            let text_len = self.ime_text.borrow().len() as i32;
            let (lo, hi) = normalize_core_text_range(sel.start, sel.end, text_len);
            self.ime_selection.set(range(lo, hi));
            let _ = ctx.notify_selection_changed(self.ime_selection.get());
        }

        fn on_text_requested(&self, _sender: &ICoreTextEditContext, args: &ICoreTextTextRequestedEventArgs) {
            let Ok(Some(request)) = args.request() else { return };
            let Ok(req_range) = request.range() else { return };
            let units = utf16_requested_units(
                &self.ime_text.borrow(),
                req_range.start_caret_position,
                req_range.end_caret_position,
            );
            if let Ok(value) = HStringInterop::new_utf16(&units) {
                let _ = request.set_text(value.handle());
            }
        }

        fn on_selection_requested(&self, _sender: &ICoreTextEditContext, args: &ICoreTextSelectionRequestedEventArgs) {
            if let Ok(Some(request)) = args.request() {
                let _ = request.set_selection(self.ime_selection.get());
            }
        }

        fn on_layout_requested(&self, _sender: &ICoreTextEditContext, args: &ICoreTextLayoutRequestedEventArgs) {
            let Some(bounds) = args
                .request()
                .ok()
                .flatten()
                .and_then(|req| req.layout_bounds().ok().flatten())
            else {
                return;
            };
            let (origin_x, origin_y) = self
                .window
                .upgrade()
                .and_then(|w| w.bounds().ok())
                .map_or((0.0_f64, 0.0_f64), |r| (f64::from(r.x), f64::from(r.y)));
            let cursor = self.cursor_rect.get();
            let screen_rect = Rect {
                x: (origin_x + cursor.x) as f32,
                y: (origin_y + cursor.y) as f32,
                width: cursor.width.max(1.0) as f32,
                height: cursor.height.max(16.0) as f32,
            };
            let _ = bounds.set_text_bounds(screen_rect);
            let _ = bounds.set_control_bounds(screen_rect);
        }

        fn on_text_updating(&self, _sender: &ICoreTextEditContext, args: &ICoreTextTextUpdatingEventArgs) {
            let new_text: Vec<u16> = args.text().map(take_string).unwrap_or_default().encode_utf16().collect();
            let Ok(req_range) = args.range() else { return };
            let (start, end) = {
                let text = self.ime_text.borrow();
                normalize_core_text_range(
                    req_range.start_caret_position,
                    req_range.end_caret_position,
                    text.len() as i32,
                )
            };

            let updated = utf16_splice(&self.ime_text.borrow(), start, end, &new_text);
            let updated_len = updated.len() as i32;
            *self.ime_text.borrow_mut() = updated;

            if let Ok(new_sel) = args.new_selection() {
                let (lo, hi) = normalize_core_text_range(
                    new_sel.start_caret_position,
                    new_sel.end_caret_position,
                    updated_len,
                );
                self.ime_selection.set(range(lo, hi));
            }

            if self.is_composing.get() {
                if self.composition_length.get() == 0 {
                    self.composition_start.set(start);
                }
                let sel = self.ime_selection.get();
                let comp_len = 0
                    .max(sel.end_caret_position - self.composition_start.get())
                    .min(updated_len - self.composition_start.get());
                self.composition_length.set(comp_len);
                let preedit = utf16_substring(&self.ime_text.borrow(), self.composition_start.get(), comp_len);
                if let Some(client) = self.client.borrow().clone() {
                    client.set_preedit_text_with_cursor(
                        Some(&preedit),
                        Some(sel.end_caret_position - self.composition_start.get()),
                    );
                }
            } else {
                // Handle deletion (e.g. Backspace from Xbox OSK) as well as insertion/replacement.
                if end > start {
                    if let Some(client) = self.client.borrow().clone() {
                        self.suppress_client_echo.set(true);
                        client.set_selection(TextSelection::new(start, end));
                        self.suppress_client_echo.set(false);
                    }
                    if new_text.is_empty() {
                        self.dispatch_key_press(Key::Back, PhysicalKey::Backspace);
                        self.sync_from_client(false);
                    }
                }
                if !new_text.is_empty() {
                    self.dispatch_raw_text(&String::from_utf16_lossy(&new_text), false);
                }
            }

            let _ = args.set_result(CoreTextTextUpdatingResult::Succeeded);
        }

        fn on_selection_updating(&self, _sender: &ICoreTextEditContext, args: &ICoreTextSelectionUpdatingEventArgs) {
            if let Ok(sel) = args.selection() {
                let len = self.ime_text.borrow().len() as i32;
                let (lo, hi) = normalize_core_text_range(sel.start_caret_position, sel.end_caret_position, len);
                self.ime_selection.set(range(lo, hi));
                if !self.is_composing.get() {
                    if let Some(client) = self.client.borrow().clone() {
                        self.suppress_client_echo.set(true);
                        client.set_selection(TextSelection::new(lo, hi));
                        self.suppress_client_echo.set(false);
                    }
                }
            }
            let _ = args.set_result(CoreTextSelectionUpdatingResult::Succeeded);
        }

        fn on_format_updating(&self, _sender: &ICoreTextEditContext, args: &ICoreTextFormatUpdatingEventArgs) {
            let _ = args.set_result(CoreTextFormatUpdatingResult::Succeeded);
        }

        fn on_composition_started(&self, _sender: &ICoreTextEditContext, _args: &ICoreTextCompositionStartedEventArgs) {
            let sel = self.ime_selection.get();
            if sel.start_caret_position != sel.end_caret_position {
                self.dispatch_key_press(Key::Delete, PhysicalKey::Delete);
            }
            self.is_composing.set(true);
            self.composition_start.set(self.ime_selection.get().start_caret_position);
            self.composition_length.set(0);
        }

        fn on_composition_completed(&self, _sender: &ICoreTextEditContext, _args: &ICoreTextCompositionCompletedEventArgs) {
            self.is_composing.set(false);
            let committed = {
                let text = self.ime_text.borrow();
                let len = 0.max(
                    self.composition_length
                        .get()
                        .min(text.len() as i32 - self.composition_start.get()),
                );
                if len > 0 {
                    utf16_substring(&text, self.composition_start.get(), len)
                } else {
                    String::new()
                }
            };
            if let Some(client) = self.client.borrow().clone() {
                client.set_preedit_text(None);
            }
            self.composition_length.set(0);
            if !committed.is_empty() {
                self.dispatch_raw_text(&committed, false);
            }
        }

        fn on_focus_removed(&self, _sender: &ICoreTextEditContext, _args: Option<&IInspectable>) {
            self.reset_composition_state();
        }

        fn dispatch_key_press(&self, key: Key, physical_key: PhysicalKey) {
            let Some(top_level) = self.top_level.upgrade() else { return };
            let (Some(input), Some(input_root)) = (top_level.input(), (self.input_root_getter)()) else { return };
            let Some(keyboard) = FerroLocator::current().get_service::<dyn IKeyboardDevice>() else { return };
            let device: Rc<dyn IInputDevice> = keyboard;
            let window_id = top_level.window_id();
            self.suppress_client_echo.set(true);
            let ts = timestamp_ms();
            for event_type in [RawKeyEventType::KeyDown, RawKeyEventType::KeyUp] {
                let args: Rc<dyn IRawInputEventArgs> = Rc::new(RawKeyEventArgs::new(
                    device.clone(),
                    ts,
                    input_root.clone(),
                    event_type,
                    key,
                    RawInputModifiers::NONE,
                    physical_key,
                    None,
                    KeyDeviceType::Keyboard,
                ));
                dispatch_legacy_raw_input_event(&*input, window_id, &args);
            }
            self.suppress_client_echo.set(false);
        }

        fn dispatch_raw_text(&self, text: &str, notify_server: bool) {
            let Some(top_level) = self.top_level.upgrade() else { return };
            let (Some(input), Some(input_root)) = (top_level.input(), (self.input_root_getter)()) else { return };
            let Some(keyboard) = FerroLocator::current().get_service::<dyn IKeyboardDevice>() else { return };
            let device: Rc<dyn IInputDevice> = keyboard;
            let window_id = top_level.window_id();
            self.suppress_client_echo.set(true);
            let args: Rc<dyn IRawInputEventArgs> = Rc::new(
                RawTextInputEventArgs::new(device, timestamp_ms(), input_root, text)
                    .with_input_method_origin(),
            );
            dispatch_legacy_raw_input_event(&*input, window_id, &args);
            self.suppress_client_echo.set(false);
            self.sync_from_client(notify_server);
        }
    }

    impl ITextInputMethodImpl for UwpTextInputMethod {
        fn set_client(&self, client: Option<Rc<dyn ITextInputMethodClient>>) {
            if self.disposed.get() {
                return;
            }
            drop(self.client_events.take());
            self.client.replace(client.clone());
            self.reset_composition_state();

            let Some(client) = client else {
                self.ime_text.borrow_mut().clear();
                self.ime_selection.set(range(0, 0));
                if let Some(ctx) = self.edit_context.borrow().clone() {
                    let _ = ctx.notify_focus_leave();
                }
                if let Some(pane) = &self.input_pane {
                    pane.try_hide();
                }
                return;
            };

            let weak_text = self.this.clone();
            let text_sub = client.surrounding_text_changed(Rc::new(move || {
                if let Some(this) = weak_text.upgrade() {
                    this.on_client_surrounding_text_changed();
                }
            }));
            let weak_sel = self.this.clone();
            let sel_sub = client.selection_changed(Rc::new(move || {
                if let Some(this) = weak_sel.upgrade() {
                    this.on_client_selection_changed();
                }
            }));
            *self.client_events.borrow_mut() = vec![Subscription::new(text_sub), Subscription::new(sel_sub)];

            let ctx = self.get_or_create_context();
            self.sync_from_client(true);
            if let Some(ctx) = ctx {
                let _ = ctx.set_input_scope(self.input_scope.get());
                if self.window_has_focus.get() {
                    let _ = ctx.notify_focus_enter();
                    if let Some(pane) = &self.input_pane {
                        pane.try_show();
                    }
                }
            }
        }

        fn set_cursor_rect(&self, rect: FerroRect) {
            self.cursor_rect.set(rect);
            if let Some(ctx) = self.edit_context.borrow().clone() {
                let _ = ctx.notify_layout_changed();
            }
        }

        fn set_options(&self, options: &TextInputOptionsData) {
            let scope = core_text_scope_for_content_type(options.content_type);
            self.input_scope.set(scope);
            if let Some(ctx) = self.edit_context.borrow().clone() {
                let _ = ctx.set_input_scope(scope);
            }
        }

        fn reset(&self) {
            if self.is_composing.get() {
                if let Some(client) = self.client.borrow().clone() {
                    client.set_preedit_text(None);
                }
            }
            self.reset_composition_state();
            self.sync_from_client(true);
        }
    }

    impl Drop for UwpTextInputMethod {
        fn drop(&mut self) {
            self.dispose();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    #[test]
    fn core_text_range_is_always_ordered_and_in_bounds() {
        assert_eq!((0, 0), normalize_core_text_range(-5, -1, 10));
        assert_eq!((2, 7), normalize_core_text_range(7, 2, 10));
        assert_eq!((4, 10), normalize_core_text_range(4, 99, 10));
        assert_eq!((0, 0), normalize_core_text_range(3, 5, -2));
    }

    #[test]
    fn content_types_map_to_xbox_and_uwp_input_scopes() {
        assert_eq!(CoreTextInputScope::Text, core_text_scope_for_content_type(TextInputContentType::Normal));
        assert_eq!(CoreTextInputScope::EmailAddress, core_text_scope_for_content_type(TextInputContentType::Email));
        assert_eq!(CoreTextInputScope::Url, core_text_scope_for_content_type(TextInputContentType::Url));
        assert_eq!(CoreTextInputScope::Search, core_text_scope_for_content_type(TextInputContentType::Search));
        assert_eq!(CoreTextInputScope::Password, core_text_scope_for_content_type(TextInputContentType::Password));
        assert_eq!(CoreTextInputScope::Password, core_text_scope_for_content_type(TextInputContentType::NewPassword));
        assert_eq!(CoreTextInputScope::PinNumeric, core_text_scope_for_content_type(TextInputContentType::Pin));
        assert_eq!(CoreTextInputScope::Digits, core_text_scope_for_content_type(TextInputContentType::Digits));
        assert_eq!(CoreTextInputScope::Number, core_text_scope_for_content_type(TextInputContentType::Number));
        assert_eq!(
            CoreTextInputScope::TelephoneNumber,
            core_text_scope_for_content_type(TextInputContentType::TelephoneNumber)
        );
    }

    #[test]
    fn character_received_coalesces_surrogate_pairs_and_filters_controls() {
        let mut pending = None;
        assert_eq!(None, received_text(&mut pending, 0x0008)); // Backspace control
        assert_eq!(Some("\r".to_owned()), received_text(&mut pending, b'\r' as u16));
        assert_eq!(Some("A".to_owned()), received_text(&mut pending, b'A' as u16));
        // U+1F3AE VIDEO GAME controller emoji: D83C DFAE
        assert_eq!(None, received_text(&mut pending, 0xD83C));
        assert_eq!(Some(0xD83C), pending);
        assert_eq!(Some("\u{1F3AE}".to_owned()), received_text(&mut pending, 0xDFAE));
        assert_eq!(None, pending);
        // Orphan low surrogate is ignored cleanly.
        assert_eq!(None, received_text(&mut pending, 0xDFAE));
    }

    #[test]
    fn utf16_splicing_and_slicing_preserve_code_units() {
        assert_eq!(units("abXYe"), utf16_splice(&units("abcde"), 2, 4, &units("XY")));
        assert_eq!(units("abXYe"), utf16_splice(&units("abcde"), 4, 2, &units("XY")));
        assert_eq!(units("a"), utf16_requested_units(&units("abc"), 0, 1));
        assert_eq!("\u{1F3AE}", utf16_substring(&units("x\u{1F3AE}y"), 1, 2));
    }

    #[test]
    fn input_pane_transitions_track_open_and_closed_occluded_rects() {
        let initial = (FerroRect::default(), InputPaneState::Closed);
        let rect = occluded_rect_from_winrt(Rect { x: 0.0, y: 600.0, width: 1920.0, height: 480.0 });
        assert_eq!(FerroRect::new(0.0, 600.0, 1920.0, 480.0), rect);

        let (open, changed) = input_pane_transition(initial, true, rect);
        assert!(changed);
        assert_eq!((rect, InputPaneState::Open), open);

        let (same, changed) = input_pane_transition(open, true, rect);
        assert!(!changed);
        assert_eq!(open, same);

        let (closed, changed) = input_pane_transition(open, false, rect);
        assert!(changed);
        assert_eq!((FerroRect::default(), InputPaneState::Closed), closed);
    }
}
