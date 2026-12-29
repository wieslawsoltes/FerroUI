//! Where a window is, its platform and the drags of its frame, and what the platform a window has in .NET tells it (the callbacks of `ITopLevelImpl` and of the interfaces below it), by the rules of
//! [`crate::members`]. FerroUI's window has a platform of its own beside it, and does what it does when that one says the same. A window that is
//! closed has none, and hears nothing. What FerroUI tells and asks the platform in .NET is a member of the window there (`told` in `members` of the bridge):
//! the cursor, the decorations it wants drawn, where a point is on the screens, and the features it offers ([`NetPlatform`]).

use crate::managed_events::{
    MEMBER_TOP_LEVEL_PLATFORM_CREATE_POPUP, MEMBER_TOP_LEVEL_PLATFORM_CURSOR, MEMBER_TOP_LEVEL_PLATFORM_DECORATIONS, MEMBER_TOP_LEVEL_PLATFORM_EDGE_TO_EDGE,
    MEMBER_TOP_LEVEL_PLATFORM_GIVE_POPUP, MEMBER_TOP_LEVEL_PLATFORM_INPUT_PANE_IS_OPEN, MEMBER_TOP_LEVEL_PLATFORM_INPUT_PANE_RECT, MEMBER_TOP_LEVEL_PLATFORM_PLACE_POPUP,
    MEMBER_TOP_LEVEL_PLATFORM_POINT_TO_CLIENT, MEMBER_TOP_LEVEL_PLATFORM_POINT_TO_SCREEN, MEMBER_TOP_LEVEL_PLATFORM_SAFE_AREA, MEMBER_TOP_LEVEL_PLATFORM_SYSTEM_BAR_COLOR,
};
use crate::managed_input::{asked_with, with_active, Laid};
use crate::managed_media::easing_of;
use crate::managed_text_input::NetInputMethod;
use ferroui_base::input::text_input::ITextInputMethodImpl;
use ferroui_base::input::{Cursor, InputElement, PointerPressedEventArgs};
use ferroui_base::media::Color;
use ferroui_base::platform::IOptionalFeatureProvider;
use ferroui_base::reactive::IDisposable;
use ferroui_base::{FerroObject, PixelPoint, PixelRect, Point, Rect, Ref, Thickness, Upcast, Visual, WeakRef};
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT};
use ferroui_base::platform::IPlatformHandle;
use ferroui_capi_base::{opaque, FerroBasePixelPoint, FerroBasePixelRect, FerroBaseRect, FerroBaseSize, FerroBaseThickness};
use ferroui_capi_controls::enums;
use ferroui_controls::language_binding::{self, GivenPlatform, GivenPopup};
use ferroui_controls::platform::{
    CustomWindowStylesCallback, CustomWndProcHookCallback, IInputPane, IInsetsManager, INativeMenuExporter, ITopLevelImpl, IWin32OptionsTopLevelImpl, IWindowBaseImpl, IWindowImpl, InputPaneBase, InputPaneState, InputPaneStateEventArgs, InsetsManagerBase, PlatformRequestedDrawnDecoration, SafeAreaChangedArgs, Screen, ScreenHelper,
};
use ferroui_controls::embedding::EmbeddableControlRoot;
use ferroui_controls::primitives::popup_positioning::PopupPositionerParameters;
use ferroui_controls::primitives::PopupRoot;
use ferroui_controls::{Control, FeedbackAction, NativeMenu, PlatformFeedbackExtensions, TopLevel, Window, WindowBase, WindowTransparencyLevel};
use std::any::{Any, TypeId};
use std::cell::Cell;
use std::ffi::{c_char, c_void};
use std::rc::Rc;
use std::time::Duration;

/// The window of the platform, as a number, and what it is, as `NSWindow`; not present for none. UI thread only.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and the others can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_top_level_try_get_platform_handle(
    object: FerroHandle,
    handle: *mut u64,
    descriptor: *mut c_char,
    capacity: i64,
    length: *mut i64,
    present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for each of them.
        let (number, name, present) = unsafe { (shim::out(handle)?, shim::text_out(descriptor, capacity, length)?, shim::out(present)?) };
        let found = shim::object::<TopLevel>(object)?.try_get_platform_handle();
        number.set(found.as_ref().map_or(0, |handle| handle.handle() as u64));
        name.set_optional(found.as_ref().map(|handle| handle.handle_descriptor().unwrap_or_default()), Some(present))
    })
}

/// The platform a window has in .NET. FerroUI's own shows the window; this one is told the cursor, says which decorations the window draws and where its points
/// are on the screens, and has its insets and its input pane where it offers them.
struct NetPlatform {
    window: WeakRef<TopLevel>,
    insets: Option<Rc<NetInsets>>,
    input_pane: Option<Rc<NetInputPane>>,
    input_method: Option<Rc<NetInputMethod>>,
    /// Where this one, which is of a popup, was told last to place it.
    placed: Cell<Option<(PopupPositionerParameters, Option<PixelPoint>)>>,
}

/// Has the platform of a window in .NET do something, or answer; `None` when the window is gone or .NET failed.
fn ask<G: Laid, A: Laid>(window: &WeakRef<TopLevel>, member: i32, given: G) -> Option<A> {
    let window = window.upgrade()?;
    asked_with((*window).upcast(), member, given)
}

impl IOptionalFeatureProvider for NetPlatform {
    fn try_get_feature(&self, feature_type: TypeId) -> Option<Rc<dyn Any>> {
        if feature_type == TypeId::of::<dyn IInsetsManager>() {
            self.insets.clone().map(|insets| Rc::new(insets as Rc<dyn IInsetsManager>) as Rc<dyn Any>)
        } else if feature_type == TypeId::of::<dyn IInputPane>() {
            self.input_pane.clone().map(|pane| Rc::new(pane as Rc<dyn IInputPane>) as Rc<dyn Any>)
        } else if feature_type == TypeId::of::<dyn ITextInputMethodImpl>() {
            self.input_method.clone().map(|method| Rc::new(method as Rc<dyn ITextInputMethodImpl>) as Rc<dyn Any>)
        } else {
            None
        }
    }
}

impl GivenPlatform for NetPlatform {
    fn set_cursor(&self, cursor: Option<&Cursor>, element: Option<&Ref<InputElement>>) {
        let _: Option<()> = ask(&self.window, MEMBER_TOP_LEVEL_PLATFORM_CURSOR, (cursor.map(ToString::to_string), element.cloned()));
    }

    fn drawn_decorations(&self) -> Option<PlatformRequestedDrawnDecoration> {
        let wanted: i32 = ask(&self.window, MEMBER_TOP_LEVEL_PLATFORM_DECORATIONS, ())?;
        (wanted >= 0).then(|| PlatformRequestedDrawnDecoration::from_bits_truncate(wanted))
    }

    fn point_to_screen(&self, point: Point) -> Option<PixelPoint> {
        ask(&self.window, MEMBER_TOP_LEVEL_PLATFORM_POINT_TO_SCREEN, (point,))
    }

    fn point_to_client(&self, point: PixelPoint) -> Option<Point> {
        ask(&self.window, MEMBER_TOP_LEVEL_PLATFORM_POINT_TO_CLIENT, (point,))
    }

    fn create_popup(&self) -> Option<Box<dyn GivenPopup>> {
        let is_made = ask(&self.window, MEMBER_TOP_LEVEL_PLATFORM_CREATE_POPUP, ()).unwrap_or(false);
        is_made.then(|| Box::new(NetPopup(Some(self.window.clone()))) as Box<dyn GivenPopup>)
    }

    fn place_popup(&self, parameters: &PopupPositionerParameters, window: Option<PixelPoint>) {
        let place = Some((*parameters, window));
        // One that follows its target is placed in every frame, mostly where it is.
        if self.placed.replace(place) == place {
            return;
        }
        let how = parameters.anchor().bits() | parameters.gravity().bits() << 4 | parameters.constraint_adjustment.bits() << 8;
        let given = (parameters.size, parameters.deflate, parameters.anchor_rectangle, parameters.offset, how);
        let _: Option<()> = ask(&self.window, MEMBER_TOP_LEVEL_PLATFORM_PLACE_POPUP, given);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The popup the platform of a window in .NET made last. .NET has it, until it is said whose it is; one of nobody goes.
struct NetPopup(Option<WeakRef<TopLevel>>);

impl NetPopup {
    fn give(&mut self, root: Option<Ref<Control>>) {
        if let Some(window) = self.0.take() {
            let _: Option<()> = ask(&window, MEMBER_TOP_LEVEL_PLATFORM_GIVE_POPUP, (root,));
        }
    }
}

impl GivenPopup for NetPopup {
    fn give_to(mut self: Box<Self>, root: &PopupRoot) {
        self.give(Some(root.to_ref().upcast()));
    }
}

impl Drop for NetPopup {
    fn drop(&mut self) {
        if !crate::managed::is_process_exiting() {
            self.give(None);
        }
    }
}

/// The insets of a platform in .NET, which is asked for them. `own` raises the event, and has what FerroUI only sets.
struct NetInsets {
    window: WeakRef<TopLevel>,
    own: InsetsManagerBase,
}

impl IInsetsManager for NetInsets {
    fn is_system_bar_visible(&self) -> Option<bool> {
        self.own.is_system_bar_visible()
    }

    fn set_is_system_bar_visible(&self, value: Option<bool>) {
        self.own.set_is_system_bar_visible(value);
    }

    fn display_edge_to_edge_preference(&self) -> bool {
        self.own.display_edge_to_edge_preference()
    }

    fn set_display_edge_to_edge_preference(&self, value: bool) {
        self.own.set_display_edge_to_edge_preference(value);
        let _: Option<()> = ask(&self.window, MEMBER_TOP_LEVEL_PLATFORM_EDGE_TO_EDGE, (value,));
    }

    fn displays_edge_to_edge(&self) -> bool {
        self.own.displays_edge_to_edge()
    }

    fn safe_area_padding(&self) -> Thickness {
        ask(&self.window, MEMBER_TOP_LEVEL_PLATFORM_SAFE_AREA, ()).unwrap_or_default()
    }

    fn system_bar_color(&self) -> Option<Color> {
        self.own.system_bar_color()
    }

    fn set_system_bar_color(&self, value: Option<Color>) {
        self.own.set_system_bar_color(value);
        if let Some(color) = value {
            let _: Option<()> = ask(&self.window, MEMBER_TOP_LEVEL_PLATFORM_SYSTEM_BAR_COLOR, (color,));
        }
    }

    fn safe_area_changed(&self, handler: Rc<dyn Fn(&SafeAreaChangedArgs)>) -> Rc<dyn IDisposable> {
        self.own.safe_area_changed(handler)
    }
}

/// The input pane of a platform in .NET, which is asked for its state and its place. `own` raises the event.
struct NetInputPane {
    window: WeakRef<TopLevel>,
    own: InputPaneBase,
}

impl IInputPane for NetInputPane {
    fn state(&self) -> InputPaneState {
        let is_open = ask(&self.window, MEMBER_TOP_LEVEL_PLATFORM_INPUT_PANE_IS_OPEN, ()).unwrap_or(false);
        if is_open { InputPaneState::Open } else { InputPaneState::Closed }
    }

    fn occluded_rect(&self) -> Rect {
        ask(&self.window, MEMBER_TOP_LEVEL_PLATFORM_INPUT_PANE_RECT, ()).unwrap_or_default()
    }

    fn state_changed(&self, handler: Rc<dyn Fn(&InputPaneStateEventArgs)>) -> Rc<dyn IDisposable> {
        self.own.state_changed(handler)
    }
}

/// What .NET makes of the styles of a window: `styles` has the two numbers, and gets those the window is to have.
type StylesCall = Option<unsafe extern "C" fn(window: *const FerroObject, style: u32, ex_style: u32, styles: *mut u32)>;

/// What .NET does with a message of a window: what it answers, and whether the window has nothing left to do for it.
type MessageCall = Option<unsafe extern "C" fn(window: *const FerroObject, handle: isize, message: u32, w: isize, l: isize, is_handled: *mut bool) -> isize>;

/// Gives a window something of its platform that only Windows has: nothing happens on another one.
fn with_win32(object: FerroHandle, give: impl FnOnce(WeakRef<TopLevel>, &dyn IWin32OptionsTopLevelImpl)) -> FerroStatus {
    shim::run(|| {
        let window = shim::object::<TopLevel>(object)?;
        if let Some(platform) = window.platform_impl() {
            if let Some(options) = (&*platform as &dyn IOptionalFeatureProvider).try_get::<dyn IWin32OptionsTopLevelImpl>() {
                give(window.downgrade(), &*options);
            }
        }
        Ok(())
    })
}

/// Has a window ask .NET for its styles, or no more where there is no function. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_top_level_window_styles_callback(object: FerroHandle, asks: StylesCall) -> FerroStatus {
    with_win32(object, |window, options| {
        options.set_window_styles_callback(asks.map(|asks| -> CustomWindowStylesCallback {
            Rc::new(move |style, ex_style| {
                let mut styles = [style, ex_style];
                if let Some(window) = window.upgrade() {
                    let object: &FerroObject = (*window).upcast();
                    // SAFETY: .NET gave the function; the window and the two numbers live through the call.
                    unsafe { asks(object, style, ex_style, styles.as_mut_ptr()) };
                }
                (styles[0], styles[1])
            })
        }));
    })
}

/// Has a window show .NET its messages, or no more where there is no function. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_top_level_wnd_proc_hook_callback(object: FerroHandle, tells: MessageCall) -> FerroStatus {
    with_win32(object, |window, options| {
        options.set_wnd_proc_hook_callback(tells.map(|tells| -> CustomWndProcHookCallback {
            Rc::new(move |handle, message, w, l, is_handled| {
                let Some(window) = window.upgrade() else { return 0 };
                let object: &FerroObject = (*window).upcast();
                // SAFETY: .NET gave the function; the window and the mark live through the call.
                unsafe { tells(object, handle, message, w, l, is_handled) }
            })
        }));
    })
}

/// Says that a window has a platform in .NET, whether that has insets and an input pane, and gives the weak handle of its input method, null for none, which
/// belongs to FerroUI from then on. UI thread only.
///
/// # Safety
/// `input_method` is null or such a handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_top_level_has_platform(object: FerroHandle, has_insets: bool, has_input_pane: bool, input_method: *mut c_void) -> FerroStatus {
    let input_method = NetInputMethod::of(input_method);
    shim::run(|| {
        let window = shim::object::<TopLevel>(object)?;
        let platform = NetPlatform {
            window: window.downgrade(),
            insets: has_insets.then(|| Rc::new(NetInsets { window: window.downgrade(), own: InsetsManagerBase::new() })),
            input_pane: has_input_pane.then(|| Rc::new(NetInputPane { window: window.downgrade(), own: InputPaneBase::new() })),
            input_method,
            placed: Cell::new(None),
        };
        language_binding::give_platform(&window, Rc::new(platform));
        Ok(())
    })
}

/// Calls something with the platform a window has in .NET.
fn with_platform(object: FerroHandle, call: impl FnOnce(&NetPlatform)) -> Outcome<()> {
    let window = shim::object::<TopLevel>(object)?;
    if let Some(platform) = language_binding::given_platform(&window).and_then(|platform| platform.as_any().downcast_ref::<NetPlatform>()) {
        call(platform);
    }
    Ok(())
}

/// The part of the window nothing of the system covers is another one. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_top_level_safe_area_changed(object: FerroHandle, safe_area_padding: FerroBaseThickness) -> FerroStatus {
    shim::run(|| {
        let args = SafeAreaChangedArgs::new(safe_area_padding.into_rust()?);
        with_platform(object, |platform| {
            if let Some(insets) = &platform.insets {
                insets.own.on_safe_area_changed(args);
            }
        })
    })
}

/// The input pane opens or closes: from where, null for none, to where, in how many ticks and with which easing. UI thread only.
///
/// # Safety
/// `start_rect` is null or a rectangle, and `easing` has `easing_length` bytes, or is null for none.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_top_level_input_pane_changed(
    object: FerroHandle,
    is_open: bool,
    start_rect: *const FerroBaseRect,
    end_rect: FerroBaseRect,
    animation_ticks: i64,
    easing: *const c_char,
    easing_length: i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (start_rect, easing) = unsafe { (start_rect.as_ref(), (!easing.is_null()).then(|| shim::text(easing, easing_length)).transpose()?) };
        let args = InputPaneStateEventArgs::with_animation(
            if is_open { InputPaneState::Open } else { InputPaneState::Closed },
            start_rect.copied().map(FerroBaseRect::into_rust).transpose()?,
            end_rect.into_rust()?,
            Duration::from_nanos(u64::try_from(animation_ticks).unwrap_or(0).saturating_mul(100)),
            easing.and_then(easing_of).map(|easing| easing.as_rc().clone()),
        );
        with_platform(object, |platform| {
            if let Some(pane) = &platform.input_pane {
                pane.own.on_state_changed(args);
            }
        })
    })
}

/// Where a window is on the screens, in pixels. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_window_position(object: FerroHandle, out: *mut FerroBasePixelPoint) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(FerroBasePixelPoint::from_rust(&shim::object::<Window>(object)?.position()));
        Ok(())
    })
}

/// Moves a window. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_window_set_position(object: FerroHandle, value: FerroBasePixelPoint) -> FerroStatus {
    shim::run(|| {
        shim::object::<Window>(object)?.set_position(value.into_rust()?);
        Ok(())
    })
}

/// Has the platform do something with a window for the press of a pointer that is being handled; nothing without one.
fn pressed(object: FerroHandle, begin: impl FnOnce(&Window, &PointerPressedEventArgs)) -> FerroStatus {
    shim::run(|| {
        let window = shim::object::<Window>(object)?;
        with_active(|press: &PointerPressedEventArgs| begin(&window, press));
        Ok(())
    })
}

/// Lets the user move a window by the pointer that is pressed. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_window_begin_move_drag(object: FerroHandle) -> FerroStatus {
    pressed(object, |window, press| window.begin_move_drag(press))
}

/// Lets the user resize a window by an edge and the pointer that is pressed. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_window_begin_resize_drag(object: FerroHandle, edge: i32) -> FerroStatus {
    match enums::window_edge_from(edge) {
        Ok(edge) => pressed(object, |window, press| window.begin_resize_drag(edge, press)),
        Err(fault) => shim::run(|| Err(fault)),
    }
}

/// Calls what a window has its own platform call, when it has one.
fn told<C: ?Sized>(callback: Outcome<Option<Rc<C>>>, call: impl FnOnce(&C) -> Outcome<()>) -> FerroStatus {
    shim::run(|| callback?.map_or(Ok(()), |callback| call(&callback)))
}

/// A callback of the platform of a window of any kind.
fn of_top_level<C: ?Sized>(object: FerroHandle, callback: impl FnOnce(&dyn ITopLevelImpl) -> Option<Rc<C>>) -> Outcome<Option<Rc<C>>> {
    Ok(shim::object::<TopLevel>(object)?.platform_impl().and_then(|platform| callback(&*platform)))
}

/// A callback of the platform of a window that can be moved.
fn of_window_base<C: ?Sized>(object: FerroHandle, callback: impl FnOnce(&dyn IWindowBaseImpl) -> Option<Rc<C>>) -> Outcome<Option<Rc<C>>> {
    Ok(shim::object::<WindowBase>(object)?.platform_impl().and_then(|platform| callback(&*platform)))
}

/// A callback of the platform of a window.
fn of_window<C: ?Sized>(object: FerroHandle, callback: impl FnOnce(&dyn IWindowImpl) -> Option<Rc<C>>) -> Outcome<Option<Rc<C>>> {
    Ok(shim::object::<Window>(object)?.platform_impl().and_then(|platform| callback(&*platform)))
}

/// The platform closed the window: the one of FerroUI goes with it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_top_level_handle_closed(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let window = shim::object::<TopLevel>(object)?;
        if let Some(platform) = window.platform_impl() {
            platform.dispose();
            // A platform may say later that it closed.
            window.ensure_closed();
        }
        Ok(())
    })
}

/// The platform gave the window another size. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_top_level_handle_resized(object: FerroHandle, client_size: FerroBaseSize, reason: i32) -> FerroStatus {
    told(of_top_level(object, |platform| platform.resized()), |resized| {
        resized(client_size.into_rust()?, enums::window_resize_reason_from(reason)?);
        Ok(())
    })
}

/// The window is on a screen with another scaling. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_top_level_handle_scaling_changed(object: FerroHandle, scaling: f64) -> FerroStatus {
    told(of_top_level(object, |platform| platform.scaling_changed()), |changed| {
        changed(scaling);
        Ok(())
    })
}

/// The window lost the focus of the platform. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_top_level_handle_lost_focus(object: FerroHandle) -> FerroStatus {
    told(of_top_level(object, |platform| platform.lost_focus()), |lost| {
        lost();
        Ok(())
    })
}

/// The platform gave the window another transparency level. UI thread only.
///
/// # Safety
/// `level` is a text of `level_length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_top_level_handle_transparency_level_changed(object: FerroHandle, level: *const c_char, level_length: i64) -> FerroStatus {
    told(of_top_level(object, |platform| platform.transparency_level_changed()), |changed| {
        // SAFETY: the caller's.
        let level = match unsafe { shim::text(level, level_length)? } {
            "Transparent" => WindowTransparencyLevel::transparent(),
            "Blur" => WindowTransparencyLevel::blur(),
            "AcrylicBlur" => WindowTransparencyLevel::acrylic_blur(),
            "Mica" => WindowTransparencyLevel::mica(),
            _ => WindowTransparencyLevel::none(),
        };
        changed(level);
        Ok(())
    })
}

/// The window is the active one. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_window_base_handle_activated(object: FerroHandle) -> FerroStatus {
    told(of_window_base(object, |platform| platform.activated()), |activated| {
        activated();
        Ok(())
    })
}

/// The window is no longer the active one. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_window_base_handle_deactivated(object: FerroHandle) -> FerroStatus {
    told(of_window_base(object, |platform| platform.deactivated()), |deactivated| {
        deactivated();
        Ok(())
    })
}

/// The window lies somewhere else. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_window_base_handle_position_changed(object: FerroHandle, position: FerroBasePixelPoint) -> FerroStatus {
    told(of_window_base(object, |platform| platform.position_changed()), |changed| {
        changed(position.into_rust()?);
        Ok(())
    })
}

/// The platform asks whether the window may close: whether it may not. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_window_handle_closing(object: FerroHandle, reason: i32, out: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let reason = enums::window_close_reason_from(reason)?;
        out.set(of_window(object, |platform| platform.closing())?.is_some_and(|closing| closing(reason)));
        Ok(())
    })
}

/// The window was made as large as the screen, small, or as it was. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_window_handle_window_state_changed(object: FerroHandle, state: i32) -> FerroStatus {
    told(of_window(object, |platform| platform.window_state_changed()), |changed| {
        changed(enums::window_state_from(state)?);
        Ok(())
    })
}

/// Somebody clicked the window below a dialog. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_window_handle_got_input_when_disabled(object: FerroHandle) -> FerroStatus {
    told(of_window(object, |platform| platform.got_input_when_disabled()), |got| {
        got();
        Ok(())
    })
}

/// What the window draws lies below its title bar, or no longer. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_window_handle_extend_client_area_to_decorations_changed(object: FerroHandle, is_extended: bool) -> FerroStatus {
    told(of_window(object, |platform| platform.extend_client_area_to_decorations_changed()), |changed| {
        changed(is_extended);
        Ok(())
    })
}

/// The platform wants the window to draw its title bar itself, or no longer. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_window_handle_drawn_decorations_request_changed(object: FerroHandle) -> FerroStatus {
    told(of_window(object, |platform| platform.drawn_decorations_request_changed()), |changed| {
        changed();
        Ok(())
    })
}

/// The platform lets the user do other things with the window. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_window_handle_allowed_window_actions_changed(object: FerroHandle, actions: i32) -> FerroStatus {
    told(of_window(object, |platform| platform.allowed_window_actions_changed()), |changed| {
        changed(enums::platform_allowed_window_actions_from(actions)?);
        Ok(())
    })
}

/// Sorts windows by where they are above each other, the topmost one last: `windows` has their handles in that order afterwards. UI thread only.
///
/// # Safety
/// `windows` has `windows_count` handles that can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_window_sort_windows_by_z_order(windows: *mut FerroHandle, windows_count: i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let handles = unsafe { shim::slice_mut(windows, windows_count) }?;
        let given = handles.iter().map(|&handle| Ok((shim::object::<Window>(handle)?, handle))).collect::<Outcome<Vec<_>>>()?;
        let mut sorted = given.iter().map(|(window, _)| window.clone()).collect::<Vec<_>>();
        Window::sort_windows_by_z_order(&mut sorted);
        for (place, window) in handles.iter_mut().zip(&sorted) {
            if let Some((_, handle)) = given.iter().find(|(known, _)| known == window) {
                *place = *handle;
            }
        }
        Ok(())
    })
}

/// Has the frames of a root in the window of another program drawn. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_embeddable_control_root_start_rendering(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::object::<TopLevel>(object)?.start_rendering();
        Ok(())
    })
}

/// Has the frames of a root in the window of another program not drawn any more. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_embeddable_control_root_stop_rendering(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::object::<TopLevel>(object)?.stop_rendering();
        Ok(())
    })
}

/// Closes a root in the window of another program, and lets go of what the platform has of it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_embeddable_control_root_dispose(object: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::object::<EmbeddableControlRoot>(object)?.dispose();
        Ok(())
    })
}

/// Has the platform give the feedback of an element for an action, by the name of the action, and says whether it did; none for a name that is no
/// action. UI thread only.
///
/// # Safety
/// `feedback_action` is a text of `feedback_action_length` bytes, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_platform_feedback_extensions_perform_feedback(
    this: FerroHandle,
    feedback_action: *const c_char,
    feedback_action_length: i64,
    out: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (out, name) = unsafe { (shim::out(out)?, shim::text(feedback_action, feedback_action_length)?) };
        let action = match name {
            "Click" => Some(FeedbackAction::click()),
            "Hold" => Some(FeedbackAction::hold()),
            _ => None,
        };
        let element = shim::object::<InputElement>(this)?;
        out.set(action.is_some_and(|action| element.perform_feedback(action)));
        Ok(())
    })
}

/// Destroys the native control of a handle; nothing for one that only says which control it is. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_i_native_control_host_destroyable_control_handle_destroy(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        if let Some(handle) = opaque::get_rc_dyn::<dyn IPlatformHandle>(this)?.as_native_control_host_destroyable_control_handle() {
            handle.destroy();
        }
        Ok(())
    })
}

/// Sets the native menu exported by an exporter; a zero handle removes it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_i_native_menu_exporter_set_native_menu(this: FerroHandle, menu: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let exporter = opaque::get_rc_dyn::<dyn INativeMenuExporter>(this)?;
        let model = shim::optional_object::<NativeMenu>(menu)?.map(|menu| menu.to_model());
        exporter.set_native_menu(model);
        Ok(())
    })
}

/// The place of the screen the largest part of a rectangle is on, among screens a platform of .NET has; -1 for one that is on none.
///
/// # Safety
/// There are `screens_count` rectangles at `screens`, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_screen_helper_screen_from_rect(
    bounds: FerroBasePixelRect,
    screens: *const FerroBasePixelRect,
    screens_count: i64,
    out: *mut i32,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (screens, out) = unsafe { (shim::slice(screens, screens_count)?, shim::out(out)?) };
        let mut known = Vec::with_capacity(screens.len());
        for bounds in screens {
            let screen = Screen::new(None);
            screen.set_bounds((*bounds).into_rust()?);
            known.push(Rc::new(screen));
        }
        let found = ScreenHelper::screen_from_rect(bounds.into_rust()?, &known);
        out.set(found.and_then(|found| known.iter().position(|screen| Rc::ptr_eq(screen, &found))).map_or(-1, |place| place as i32));
        Ok(())
    })
}

/// Where an element is on the screens, and its top level. An element outside a visual tree is refused. UI thread only.
///
/// # Safety
/// `bounds` and `top_level` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_screens_of_visual(visual: FerroHandle, bounds: *mut FerroBasePixelRect, top_level: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (bounds, top_level) = unsafe { (shim::out(bounds)?, shim::out(top_level)?) };
        let visual = shim::object::<Visual>(visual)?;
        let owner = TopLevel::get_top_level(Some(&visual)).ok_or_else(|| shim::fault(FERRO_INVALID_ARGUMENT, "Control does not belong to a visual tree."))?;
        let from = visual.point_to_screen(visual.bounds().top_left());
        let to = visual.point_to_screen(visual.bounds().bottom_right());
        bounds.set(FerroBasePixelRect::from_rust(&PixelRect::from_points(from, to)));
        top_level.set(shim::handle(&owner)?);
        Ok(())
    })
}
