//! Multi-backend windowing & rendering router, desktop event loop, animation-frame
//! scheduling, custom font loading, and direct native brush/transform/layout/bitmap/inline
//! setters for `FerroUI.DotNet`.

use crate::managed::not_supported;
use crate::offered::{Renderer, Theme, Wanted, Windowing, RENDERERS, THEMES, WINDOWING};
use ferroui_base::layout::Layoutable;
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::IBrush;
use ferroui_base::platform::IPlatformRenderInterface;
use ferroui_base::styling::{IStyle, Styles};
#[cfg(feature = "headless")]
use ferroui_base::threading::Dispatcher;
use ferroui_base::{FerroLocator, LocatorExtensions, Rect, Size, TypeInfo, Visual};
use ferroui_capi::{
    call, ferro_init, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE,
    FERRO_NULL_POINTER, FERRO_OK, FERRO_TYPE_MISMATCH,
};
use ferroui_controls::documents::{Inline, InlineCollection, Run, Span};
use ferroui_controls::{
    AppBuilder, Application, TextBlock, TopLevel, Window, WindowBaseImpl,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::OnceLock;

// Windowing backend identifiers
pub const FERRO_WINDOWING_AUTO: i32 = 0;
pub const FERRO_WINDOWING_HEADLESS: i32 = 1;
pub const FERRO_WINDOWING_X11: i32 = 2;
pub const FERRO_WINDOWING_WAYLAND: i32 = 3;
pub const FERRO_WINDOWING_WIN32: i32 = 4;
pub const FERRO_WINDOWING_MACOS_NATIVE: i32 = 5;
pub const FERRO_WINDOWING_ANDROID: i32 = 6;
pub const FERRO_WINDOWING_IOS: i32 = 7;
pub const FERRO_WINDOWING_BROWSER: i32 = 8;
pub const FERRO_WINDOWING_LINUX_FRAMEBUFFER: i32 = 9;
pub const FERRO_WINDOWING_HEADLESS_VNC: i32 = 10;
pub const FERRO_WINDOWING_WINUI: i32 = 11;
/// The window of a previewer, whose frames go to the designer over its connection (`managed_previewer.rs`).
pub const FERRO_WINDOWING_PREVIEWER: i32 = 12;
/// From this bit on `windowing` of [`ferro_avalonia_init_backend`] has the number, and one, of the window system that is used where the first one
/// cannot be started; 0 for none.
const WINDOWING_OR_SHIFT: i32 = 16;

// Rendering backend identifiers
pub const FERRO_RENDERER_AUTO: i32 = 0;
pub const FERRO_RENDERER_SKIA: i32 = 1;
pub const FERRO_RENDERER_VELLO_CPU: i32 = 2;
pub const FERRO_RENDERER_VELLO_HYBRID: i32 = 3;
pub const FERRO_RENDERER_VELLO_GPU: i32 = 4;
pub const FERRO_RENDERER_PROGPU: i32 = 5;
pub const FERRO_RENDERER_PROGPU_RUST: i32 = 6;
pub const FERRO_RENDERER_QUARTZ: i32 = 7;
pub const FERRO_RENDERER_DIRECT2D: i32 = 8;
pub const FERRO_RENDERER_VULKAN: i32 = 9;
pub const FERRO_RENDERER_METAL: i32 = 10;
pub const FERRO_RENDERER_OPENGL: i32 = 11;
pub const FERRO_RENDERER_HEADLESS_STUB: i32 = 12;

// Theme identifiers
pub const FERRO_THEME_NONE: i32 = 0;
pub const FERRO_THEME_FLUENT: i32 = 1;
pub const FERRO_THEME_SIMPLE: i32 = 2;
pub const FERRO_THEME_WINUI: i32 = 3;
pub const FERRO_THEME_MATERIAL: i32 = 4;
pub const FERRO_THEME_MACOS: i32 = 5;

// Capability bitmask flags
pub const FERRO_CAP_SHARED_SIGNALS: u64 = 1 << 0;
pub const FERRO_CAP_SHARED_RING: u64 = 1 << 1;
pub const FERRO_CAP_SHARED_FRAMES: u64 = 1 << 2;
pub const FERRO_CAP_HEADLESS: u64 = 1 << 3;
pub const FERRO_CAP_SKIA: u64 = 1 << 4;
pub const FERRO_CAP_VELLO: u64 = 1 << 5;
pub const FERRO_CAP_PROGPU: u64 = 1 << 6;
pub const FERRO_CAP_PROGPU_RUST: u64 = 1 << 7;
pub const FERRO_CAP_QUARTZ: u64 = 1 << 8;
pub const FERRO_CAP_DIRECT2D: u64 = 1 << 9;
pub const FERRO_CAP_X11: u64 = 1 << 10;
pub const FERRO_CAP_WAYLAND: u64 = 1 << 11;
pub const FERRO_CAP_WIN32: u64 = 1 << 12;
pub const FERRO_CAP_MACOS_NATIVE: u64 = 1 << 13;
pub const FERRO_CAP_LINUX_FB: u64 = 1 << 14;
pub const FERRO_CAP_ANDROID: u64 = 1 << 15;
pub const FERRO_CAP_THEME_FLUENT: u64 = 1 << 16;
pub const FERRO_CAP_THEME_SIMPLE: u64 = 1 << 17;
pub const FERRO_CAP_THEME_WINUI: u64 = 1 << 18;
pub const FERRO_CAP_THEME_MATERIAL: u64 = 1 << 19;
pub const FERRO_CAP_THEME_MACOS: u64 = 1 << 20;
pub const FERRO_CAP_COLOR_PICKER: u64 = 1 << 22;
pub const FERRO_CAP_RUNTIME_MARKUP: u64 = 1 << 24;
pub const FERRO_CAP_SKIA_CAPI: u64 = 1 << 25;
pub const FERRO_CAP_SKIA_CUSTOM_DRAW: u64 = 1 << 26;
pub const FERRO_CAP_IOS: u64 = 1 << 27;
pub const FERRO_CAP_BROWSER: u64 = 1 << 28;

static ACTIVE_WINDOWING: AtomicI32 = AtomicI32::new(FERRO_WINDOWING_AUTO);
static ACTIVE_RENDERER: AtomicI32 = AtomicI32::new(FERRO_RENDERER_AUTO);
static ACTIVE_THEME: AtomicI32 = AtomicI32::new(FERRO_THEME_NONE);

/// Animation-frame callback signature invoked by FerroUI's native compositor tick.
pub type FerroAnimFrameFn = Option<unsafe extern "C" fn(token: i64, ticks: i64)>;

ferroui_base::ferro_thread_local! {
    static INITIALIZED: Cell<bool> = const { Cell::new(false) };
    static BRUSH_CACHE: RefCell<HashMap<u32, Rc<dyn IBrush>>> = RefCell::new(HashMap::new());
}

#[inline]
pub(crate) fn cached_solid_brush(argb: u32) -> Rc<dyn IBrush> {
    BRUSH_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(existing) = map.get(&argb) {
            return existing.clone();
        }
        let b: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::from_uint32(argb));
        if map.len() < 4096 {
            map.insert(argb, b.clone());
        }
        b
    })
}

/// Returns the compile-time and runtime capability bitmask of this native library.
/// Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_capabilities() -> u64 {
    let _leaf = crate::managed::leaf();
    let mut caps = FERRO_CAP_SHARED_SIGNALS | FERRO_CAP_SHARED_RING | FERRO_CAP_SHARED_FRAMES | FERRO_CAP_RUNTIME_MARKUP;
    #[cfg(feature = "headless")]
    {
        caps |= FERRO_CAP_HEADLESS;
    }
    #[cfg(feature = "skia")]
    {
        caps |= FERRO_CAP_SKIA;
    }
    #[cfg(feature = "skiasharp")]
    {
        caps |= FERRO_CAP_SKIA_CAPI | FERRO_CAP_SKIA_CUSTOM_DRAW;
    }
    #[cfg(feature = "vello")]
    {
        caps |= FERRO_CAP_VELLO;
    }
    #[cfg(feature = "progpu")]
    {
        caps |= FERRO_CAP_PROGPU;
    }
    #[cfg(feature = "progpu-rust")]
    {
        caps |= FERRO_CAP_PROGPU_RUST;
    }
    #[cfg(all(feature = "quartz", any(target_os = "macos", target_os = "ios")))]
    {
        caps |= FERRO_CAP_QUARTZ;
    }
    #[cfg(all(feature = "direct2d", windows))]
    {
        caps |= FERRO_CAP_DIRECT2D;
    }
    #[cfg(all(target_os = "linux", feature = "x11"))]
    {
        caps |= FERRO_CAP_X11;
    }
    #[cfg(all(target_os = "linux", feature = "wayland"))]
    {
        caps |= FERRO_CAP_WAYLAND;
    }
    #[cfg(all(target_os = "linux", feature = "linuxfb"))]
    {
        caps |= FERRO_CAP_LINUX_FB;
    }
    #[cfg(all(windows, feature = "win32"))]
    {
        caps |= FERRO_CAP_WIN32;
    }
    #[cfg(all(target_os = "macos", feature = "macos-native"))]
    {
        caps |= FERRO_CAP_MACOS_NATIVE;
    }
    #[cfg(all(target_os = "android", feature = "android"))]
    {
        caps |= FERRO_CAP_ANDROID;
    }
    #[cfg(all(target_os = "ios", feature = "ios"))]
    {
        caps |= FERRO_CAP_IOS;
    }
    #[cfg(all(target_arch = "wasm32", feature = "browser"))]
    {
        caps |= FERRO_CAP_BROWSER;
    }
    #[cfg(feature = "themes-fluent")]
    {
        caps |= FERRO_CAP_THEME_FLUENT;
    }
    #[cfg(feature = "themes-simple")]
    {
        caps |= FERRO_CAP_THEME_SIMPLE;
    }
    #[cfg(feature = "themes-winui")]
    {
        caps |= FERRO_CAP_THEME_WINUI;
    }
    #[cfg(feature = "themes-material")]
    {
        caps |= FERRO_CAP_THEME_MATERIAL;
    }
    #[cfg(feature = "themes-macos")]
    {
        caps |= FERRO_CAP_THEME_MACOS;
    }
    #[cfg(feature = "color-picker")]
    {
        caps |= FERRO_CAP_COLOR_PICKER;
    }
    caps
}

/// The windowing backend the application runs on (`FERRO_WINDOWING_*`). Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_active_windowing() -> i32 {
    let _leaf = crate::managed::leaf();
    ACTIVE_WINDOWING.load(Ordering::Relaxed)
}

/// The rendering backend its windows are drawn with (`FERRO_RENDERER_*`). Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_active_renderer() -> i32 {
    let _leaf = crate::managed::leaf();
    ACTIVE_RENDERER.load(Ordering::Relaxed)
}

/// Makes the renderer the application draws with for another thread; empty until one is chosen.
pub(crate) static ON_THREAD: OnceLock<fn() -> Rc<dyn IPlatformRenderInterface>> = OnceLock::new();

/// Gives this thread the renderer the application draws with, where it has none: a bitmap is made and read on any thread, and each thread has
/// services of its own. Nothing happens while the application has no renderer.
pub(crate) fn with_renderer() {
    let has_one = FerroLocator::current().get_service::<dyn IPlatformRenderInterface>().is_some();
    if let (false, Some(on_thread)) = (has_one, ON_THREAD.get()) {
        FerroLocator::current_mutable().bind::<dyn IPlatformRenderInterface>().to_constant(on_thread());
    }
}

/// The class of a theme of FerroUI, which is a list of styles; none where it was not offered.
fn theme_class(theme: i32) -> Option<&'static TypeInfo> {
    THEMES.find(|one| one.number == theme).map(Theme::class)
}

/// The type of a class of .NET that only a library with its theme has, by its name: the theme or its palette. Null for any other. Any thread.
///
/// # Safety
/// `name` has `length` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_theme_type(name: *const u8, length: i32) -> *const TypeInfo {
    // SAFETY: the caller's.
    let name = unsafe { std::slice::from_raw_parts(name, length as usize) };
    THEMES.iter().find_map(|theme| theme.class_named(name)).map_or(std::ptr::null(), |class| class as *const TypeInfo)
}

/// The theme that is asked first of those in a list of styles: the last one.
fn theme_in(styles: &Styles) -> Option<i32> {
    styles.snapshot().iter().rev().find_map(|style| {
        let object = style.as_object()?;
        let class = object.get_type();
        THEMES.find(|theme| theme.classes[0].is_assignable_from(class)).map(|theme| theme.number).or_else(|| theme_in(object.downcast_ref::<Styles>()?))
    })
}

/// The theme of FerroUI in the styles of the application (`FERRO_THEME_*`). Any thread: one without an application gets the last answer.
#[no_mangle]
pub extern "C" fn ferro_avalonia_active_theme() -> i32 {
    if let Some(app) = Application::current() {
        ACTIVE_THEME.store(theme_in(&app.styles()).unwrap_or(FERRO_THEME_NONE), Ordering::Relaxed);
    }
    ACTIVE_THEME.load(Ordering::Relaxed)
}

ferroui_base::ferro_thread_local! {
    /// The theme FerroUI is configured with, and what the styles of the application have for it.
    static GIVEN: RefCell<(i32, Vec<Rc<dyn IStyle>>)> = const { RefCell::new((FERRO_THEME_NONE, Vec::new())) };
}

/// Gives the application the theme FerroUI is configured with, in the place of the one it was given before. It comes before the styles of the
/// application, which has the last word. A theme an application adds to its styles itself does not come here.
fn give_theme(app: &Application, theme: i32) {
    if GIVEN.with(|given| given.borrow().0 == theme) {
        return;
    }
    ferroui_base::start_time!(Theme);
    let made = theme_class(theme).and_then(TypeInfo::default_constructor).and_then(|make| crate::managed_styles::style_in(&make()));
    let made: Vec<Rc<dyn IStyle>> = made.into_iter().chain((theme == FERRO_THEME_FLUENT).then(crate::beside::fluent_styles).into_iter().flatten()).collect();
    let (_, before) = GIVEN.with(|given| given.replace((theme, made.clone())));
    let styles = app.styles();
    for style in before {
        styles.remove(style);
    }
    styles.insert_range(0, made);
}

/// Configures FerroUI with another of its themes (`FERRO_THEME_*`), 0 for none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_theme(theme: i32) -> FerroStatus {
    let Some(app) = Application::current() else {
        return FERRO_INVALID_STATE;
    };
    if theme != FERRO_THEME_NONE && theme_class(theme).is_none() {
        return not_supported("this library has no such theme");
    }
    call(|| give_theme(&app, theme))
}

/// The window system an application gets that asks for none: what the environment says, the one of the system, or the first that was offered.
fn resolve_windowing_auto() -> i32 {
    if let Ok(env) = std::env::var("FERROUI_WINDOWING") {
        let named = match env.trim().to_ascii_lowercase().as_str() {
            "headless" => FERRO_WINDOWING_HEADLESS,
            "x11" => FERRO_WINDOWING_X11,
            "wayland" => FERRO_WINDOWING_WAYLAND,
            "linuxfb" | "fbdev" => FERRO_WINDOWING_LINUX_FRAMEBUFFER,
            "win32" | "windows" => FERRO_WINDOWING_WIN32,
            "macos" | "cocoa" | "native" => FERRO_WINDOWING_MACOS_NATIVE,
            "android" => FERRO_WINDOWING_ANDROID,
            "ios" | "uikit" => FERRO_WINDOWING_IOS,
            "browser" | "wasm" => FERRO_WINDOWING_BROWSER,
            _ => FERRO_WINDOWING_AUTO,
        };
        if named != FERRO_WINDOWING_AUTO {
            return named;
        }
    }
    let of_the_system = [
        FERRO_WINDOWING_WIN32,
        FERRO_WINDOWING_MACOS_NATIVE,
        FERRO_WINDOWING_ANDROID,
        FERRO_WINDOWING_IOS,
        FERRO_WINDOWING_BROWSER,
        FERRO_WINDOWING_X11,
        FERRO_WINDOWING_WAYLAND,
    ];
    let has_screen = |number: i32| match number {
        FERRO_WINDOWING_X11 => std::env::var_os("DISPLAY").is_some(),
        FERRO_WINDOWING_WAYLAND => std::env::var_os("WAYLAND_DISPLAY").is_some(),
        _ => true,
    };
    of_the_system.into_iter().find(|&number| WINDOWING.find(|one| one.number == number).is_some() && has_screen(number)).unwrap_or(FERRO_WINDOWING_HEADLESS)
}

/// The renderer an application gets that asks for none: what the environment says, or the first there is in this order.
fn resolve_renderer_auto() -> i32 {
    if let Ok(env) = std::env::var("FERROUI_RENDERER") {
        match env.trim().to_ascii_lowercase().as_str() {
            "skia" => return FERRO_RENDERER_SKIA,
            "vello" | "vello-cpu" => return FERRO_RENDERER_VELLO_CPU,
            "vello-hybrid" => return FERRO_RENDERER_VELLO_HYBRID,
            "vello-gpu" => return FERRO_RENDERER_VELLO_GPU,
            "progpu" => return FERRO_RENDERER_PROGPU,
            "progpu-rust" => return FERRO_RENDERER_PROGPU_RUST,
            "quartz" => return FERRO_RENDERER_QUARTZ,
            "direct2d" | "d2d" => return FERRO_RENDERER_DIRECT2D,
            "stub" | "headless" => return FERRO_RENDERER_HEADLESS_STUB,
            _ => {}
        }
    }
    [FERRO_RENDERER_SKIA, FERRO_RENDERER_DIRECT2D, FERRO_RENDERER_QUARTZ, FERRO_RENDERER_VELLO_CPU, FERRO_RENDERER_PROGPU_RUST]
        .into_iter()
        .find(|number| renderer(*number).is_some())
        .unwrap_or(FERRO_RENDERER_HEADLESS_STUB)
}

fn renderer(number: i32) -> Option<&'static Renderer> {
    RENDERERS.find(|one| one.numbers.contains(&number))
}

/// The renderer an application gets that asks for `asked`, as far as it has one.
pub(crate) fn renderer_of(asked: i32) -> Option<&'static Renderer> {
    renderer(if asked == FERRO_RENDERER_AUTO { resolve_renderer_auto() } else { asked })
}

/// The window system an application gets that asks for `windowing` ([`ferro_avalonia_init_backend`]): the platform without a screen where the program
/// is without that one.
pub(crate) fn system_of(windowing: i32) -> Option<&'static Windowing> {
    let asked = windowing & ((1 << WINDOWING_OR_SHIFT) - 1);
    let number = if asked == FERRO_WINDOWING_AUTO { resolve_windowing_auto() } else { asked };
    WINDOWING.find(|one| one.number == number).or_else(|| WINDOWING.find(|one| one.number == FERRO_WINDOWING_HEADLESS))
}

/// Initializes FerroUI with explicit windowing backend, rendering backend, and theme
/// without entering a blocking OS event loop: the dispatcher does that. Idempotent once initialized. UI thread only.
///
/// `windowing` is one of `FERRO_WINDOWING_*`, plus 65536 times the number, and one, of the one that is used where that cannot be started, as with
/// Wayland where there is no compositor. What cannot be started otherwise is the status, with the reason as its text.
///
/// `headless_options` are those of the platform without a screen, which reads them for as long as it is in use (`members_headless.rs`), the output
/// an application is shown on without a window system (`members_framebuffer.rs`), a previewer (`managed_previewer.rs`), or 0.
#[no_mangle]
pub extern "C" fn ferro_avalonia_init_backend(
    windowing: i32,
    renderer: i32,
    theme: i32,
    headless_options: FerroHandle,
) -> FerroStatus {
    let st = ferro_init();
    if st != FERRO_OK {
        return st;
    }
    if INITIALIZED.with(|c| c.get()) {
        if theme != FERRO_THEME_NONE {
            let _ = ferro_avalonia_set_theme(theme);
        }
        return FERRO_OK;
    }

    let mut builder = AppBuilder::configure::<Application>();

    let asked = if renderer == FERRO_RENDERER_AUTO { resolve_renderer_auto() } else { renderer };
    let is_not_drawn = asked == FERRO_RENDERER_HEADLESS_STUB;
    let wanted = Wanted { is_not_drawn, headless_options };

    let resolved = |number: i32| if number == FERRO_WINDOWING_AUTO { resolve_windowing_auto() } else { number };
    let Some(system) = system_of(windowing) else {
        return not_supported("this program has no platform for this system");
    };
    // The one in its place is chosen first: it is what the builder has when the other one is chosen.
    let or = Some((windowing >> WINDOWING_OR_SHIFT) - 1).filter(|number| *number >= 0).map(resolved).filter(|number| *number != system.number);
    if let Some(or) = or.and_then(|number| WINDOWING.find(|one| one.number == number)) {
        builder = match (or.used_by)(builder, &wanted) {
            Ok(builder) => builder,
            Err(status) => return status,
        };
        if let Some(start) = builder.windowing_subsystem_initializer() {
            let name = builder.windowing_subsystem_name().unwrap_or_default();
            builder = builder.use_windowing_subsystem(
                move || {
                    ACTIVE_WINDOWING.store(or.number, Ordering::Relaxed);
                    start();
                },
                &name,
            );
        }
    }
    builder = match (system.used_by)(builder, &wanted) {
        Ok(builder) => builder,
        Err(status) => return status,
    };
    let active_win = system.number;

    let active_ren = if is_not_drawn {
        FERRO_RENDERER_HEADLESS_STUB
    } else {
        // These are renderers of their own: what was asked for, or nothing. For the others the first there is stands in.
        let is_one = matches!(asked, FERRO_RENDERER_VELLO_CPU..=FERRO_RENDERER_DIRECT2D);
        let number = if is_one || self::renderer(asked).is_some() { asked } else { resolve_renderer_auto() };
        let Some(renderer) = self::renderer(number) else {
            return not_supported("this program does not have the renderer");
        };
        builder = (renderer.used_by)(builder);
        ON_THREAD.get_or_init(|| renderer.on_thread);
        number
    };

    ACTIVE_WINDOWING.store(active_win, Ordering::Relaxed);
    ACTIVE_RENDERER.store(active_ren, Ordering::Relaxed);
    let started = call(|| {
        ferroui_base::unless_refused!(builder.setup_without_starting(), return);
        if let Some(app) = Application::current() {
            give_theme(&app, theme);
            crate::managed_resources::adopt();
        }
    });
    if started != FERRO_OK {
        return started;
    }

    INITIALIZED.with(|c| c.set(true));
    FERRO_OK
}

/// Schedules a native compositor animation-frame callback on `top_level` (`Window`/`TopLevel`).
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_request_animation_frame(
    top_level: FerroHandle,
    callback: FerroAnimFrameFn,
    token: i64,
) -> FerroStatus {
    let Some(cb) = callback else {
        return FERRO_NULL_POINTER;
    };
    let Some(obj) = object_of(top_level) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(top) = obj.cast::<TopLevel>() else {
        return FERRO_TYPE_MISMATCH;
    };
    top.request_animation_frame(move |ts| {
        crate::managed_released::if_waiting();
        unsafe { cb(token, ts.ticks()) };
    });
    FERRO_OK
}

/// Returns the render scaling factor of a `TopLevel` handle (defaults to 1.0). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_render_scaling(top_level: FerroHandle) -> f64 {
    let _leaf = crate::managed::leaf();
    let Some(obj) = object_of(top_level) else {
        return 1.0;
    };
    let Some(top) = obj.cast::<TopLevel>() else {
        return 1.0;
    };
    let s = top.render_scaling();
    if s > 0.0 && s.is_finite() { s } else { 1.0 }
}

/// Sets the `Inlines` of a `TextBlock` or of a `Span` from an array of native `Run`/`Inline` handles.
/// UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_textblock_set_inlines(
    tb_handle: FerroHandle,
    inline_handles: *const FerroHandle,
    count: i32,
) -> FerroStatus {
    if count < 0 || (count > 0 && inline_handles.is_null()) {
        return FERRO_INVALID_ARGUMENT;
    }
    let Some(obj) = object_of(tb_handle) else {
        return FERRO_BAD_HANDLE;
    };
    let (block, span) = (obj.cast::<TextBlock>(), obj.cast::<Span>());
    if block.is_none() && span.is_none() {
        return FERRO_TYPE_MISMATCH;
    }
    // .NET has the list the runs are from.
    let place = if block.is_some() { TextBlock::inlines_property().as_property() } else { Span::inlines_property().as_property() };
    if let Some(tb) = block.as_ref().filter(|_| count == 0) {
        crate::store::taking(&obj, place, || tb.set_inlines(None));
        return FERRO_OK;
    }
    // SAFETY: the caller's; no array is needed for no elements.
    let handles = if count == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(inline_handles, count as usize) } };
    let inlines = InlineCollection::new();
    for &h in handles {
        if let Some(iobj) = object_of(h) {
            if let Some(run) = iobj.cast::<Run>() {
                inlines.add(run.upcast::<Inline>());
            } else if let Some(inl) = iobj.cast::<Inline>() {
                inlines.add(inl);
            }
        }
    }
    crate::store::taking(&obj, place, || {
        if let Some(tb) = block {
            tb.set_inlines(Some(inlines));
        } else if let Some(span) = span {
            span.set_inlines(inlines);
        }
    });
    FERRO_OK
}

/// Direct fast invalidation (`kind`: 0=Visual, 1=Measure, 2=Arrange) without flushing the command ring.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_invalidate(handle: FerroHandle, kind: i32) -> FerroStatus {
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    match kind {
        0 => {
            if let Some(vis) = obj.cast::<Visual>() {
                vis.invalidate_visual();
            }
        }
        1 => {
            if let Some(lay) = obj.cast::<Layoutable>() {
                lay.invalidate_measure();
            }
        }
        2 => {
            if let Some(lay) = obj.cast::<Layoutable>() {
                lay.invalidate_arrange();
            }
        }
        _ => return FERRO_INVALID_ARGUMENT,
    }
    FERRO_OK
}

/// Runs the jobs that wait, for the caller of an exported function: what they refuse is told to it.
#[cfg(feature = "headless")]
pub(crate) fn run_jobs() {
    ferroui_base::refusal::for_caller(None, || Dispatcher::ui_thread().run_jobs(None));
}

/// What the platform without a screen does with a window that is shown (`offered.rs`): a program without that platform has none of it.
pub(crate) static SHOWN: OnceLock<fn(&Window)> = OnceLock::new();

/// Shows a window, over `owner` unless that is `0`. The jobs that wait
/// run later, as in the original: some are of the application. A window of the headless platform is active and drawn at once, as
/// nothing runs its jobs but the application; one with an owner waits for them. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_show(window: FerroHandle, owner: FerroHandle) -> FerroStatus {
    let Some(win) = object_of(window).and_then(|object| object.cast::<Window>()) else {
        return FERRO_BAD_HANDLE;
    };
    let owner = object_of(owner).and_then(|object| object.cast::<Window>());
    crate::managed::status_of(|| {
        match &owner {
            Some(owner) => win.show_with_owner(owner),
            None => {
                WindowBaseImpl::show(&*win);
                if let Some(shown) = SHOWN.get() {
                    shown(&win);
                }
            }
        }
    })
}

/// Shows a window as a dialog of `owner`, whose input it takes until it closes. The jobs that wait run later. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_show_dialog(window: FerroHandle, owner: FerroHandle) -> FerroStatus {
    let window_of = |handle| object_of(handle).and_then(|object| object.cast::<Window>());
    let (Some(win), Some(owner)) = (window_of(window), window_of(owner)) else {
        return FERRO_BAD_HANDLE;
    };
    crate::managed::status_of(|| drop(win.show_dialog(&owner)))
}

/// Runs native `Layoutable::measure(Size::new(width, height))` on any `Layoutable` handle, which refuses a size that is not a number.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_element_measure(handle: FerroHandle, width: f64, height: f64) -> FerroStatus {
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(lay) = obj.cast::<Layoutable>() else {
        return FERRO_TYPE_MISMATCH;
    };
    crate::managed::status_of(|| lay.measure(Size::new(width, height)))
}

/// Runs native `Layoutable::arrange(Rect::new(x, y, width, height))` on any `Layoutable` handle, which refuses what is no place.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_element_arrange(
    handle: FerroHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> FerroStatus {
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(lay) = obj.cast::<Layoutable>() else {
        return FERRO_TYPE_MISMATCH;
    };
    crate::managed::status_of(|| lay.arrange(Rect::new(x, y, width, height)))
}

/// Runs the pending layout of the window or root an element is in (`Layoutable::update_layout`), without
/// running any other job of the dispatcher. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_element_update_layout(handle: FerroHandle) -> FerroStatus {
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(lay) = obj.cast::<Layoutable>() else {
        return FERRO_TYPE_MISMATCH;
    };
    crate::managed::status_of(|| lay.update_layout())
}

/// Reads the current layout `Bounds` (`x, y, width, height`) of any `Visual` handle.
/// UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_element_bounds(
    handle: FerroHandle,
    x: *mut f64,
    y: *mut f64,
    w: *mut f64,
    h: *mut f64,
) -> FerroStatus {
    let _leaf = crate::managed::leaf();
    if x.is_null() || y.is_null() || w.is_null() || h.is_null() {
        return FERRO_NULL_POINTER;
    }
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(vis) = obj.cast::<Visual>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let b = vis.bounds();
    unsafe {
        *x = b.x;
        *y = b.y;
        *w = b.width;
        *h = b.height;
    }
    FERRO_OK
}

#[cfg(all(test, feature = "themes-simple"))]
pub(crate) mod tests {
    use super::*;
    use crate::managed_styles::{ferro_avalonia_list_change, style_in};
    use ferroui_base::controls::{ResourceDictionary, ResourceKey};
    use ferroui_base::styling::Style;
    use ferroui_base::{FerroObject, Upcast};
    use ferroui_capi::handle_of;
    use ferroui_controls::{Border, Button};

    /// A theme is asked in the element whose styles it is in, and nowhere else. Needs the UI thread: called by `tests::on_the_ui_thread` of the crate.
    pub(crate) fn a_theme_works_where_it_is() {
        assert_eq!(ferro_init(), FERRO_OK);
        crate::offered::ferro_avalonia_offer_theme_simple();
        let name = "SimpleTheme";
        // SAFETY: the text lives through the call, and a type lives as long as the program.
        let class = unsafe { &*ferro_avalonia_theme_type(name.as_ptr(), name.len() as i32) };
        assert_eq!(theme_class(FERRO_THEME_SIMPLE).map(TypeInfo::name), Some(class.name()));
        let theme = class.create_instance().expect("a theme");
        let (inner, beside) = (Border::new(), Border::new());
        let has_theme = |element: &Border| element.try_get_resource(&ResourceKey::Type(Button::TYPE), None).is_some();
        inner.styles().add(style_in(&theme).expect("a style"));
        assert_eq!((has_theme(&inner), has_theme(&beside)), (true, false));

        // What a program adds comes after the styles of the theme.
        let styles = theme.downcast_ref::<Styles>().expect("a list of styles");
        let (own, added) = (styles.count(), Style::new());
        let (address, handle) = (std::ptr::from_ref::<FerroObject>(&theme), handle_of(added.clone().upcast()).expect("a handle"));
        // SAFETY: the theme and the handle live through the calls.
        unsafe {
            assert_eq!(ferro_avalonia_list_change(address, 1, -1, 0, 0, &handle, 1), FERRO_OK);
            assert_eq!(styles.count(), own + 1);
            assert!(styles.get(own).as_object().is_some_and(|last| std::ptr::eq(last, (*added).upcast())));
            assert_eq!(ferro_avalonia_list_change(address, 0, 0, 1, -1, std::ptr::null(), 0), FERRO_OK);
            assert_eq!(styles.count(), own);
        }
        // Its dictionary is asked first, and the theme keeps what it has.
        let dictionary = ResourceDictionary::new();
        dictionary.add_value("Mine", 1.0);
        // SAFETY: the theme and the dictionary live through the call.
        assert_eq!(unsafe { crate::managed_resources::ferro_avalonia_resources_set(address, handle_of(dictionary.upcast()).expect("a handle")) }, FERRO_OK);
        assert!(has_theme(&inner) && inner.try_get_resource(&ResourceKey::from("Mine"), None).is_some());
        inner.styles().clear();
        assert!(!has_theme(&inner));
    }
}
