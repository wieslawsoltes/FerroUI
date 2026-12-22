//! Multi-backend windowing & rendering router, desktop event loop, animation-frame
//! scheduling, custom font loading, direct native brush/transform/layout/bitmap/inline
//! setters, zero-copy headless framebuffer capture, and input simulation for
//! `FerroUI.Avalonia`.

use ferroui_base::layout::Layoutable;
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::IBrush;
use ferroui_base::platform::PixelFormat;
use ferroui_base::styling::{IStyle, Styles};
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::{Rect, Ref, Size, TypeInfo, Visual};
use ferroui_capi::{
    call, ferro_init, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE,
    FERRO_NOT_FOUND, FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER, FERRO_OK, FERRO_TYPE_MISMATCH,
};
use ferroui_controls::documents::{Inline, InlineCollection, Run, Span};
use ferroui_controls::{
    AppBuilder, Application, Control, Panel, TextBlock, TopLevel, Window, WindowBaseImpl,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_char;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::Mutex;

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
pub const FERRO_CAP_FONTS_INTER: u64 = 1 << 21;
pub const FERRO_CAP_COLOR_PICKER: u64 = 1 << 22;
pub const FERRO_CAP_PNG_CAPTURE: u64 = 1 << 23;
pub const FERRO_CAP_RUNTIME_MARKUP: u64 = 1 << 24;
pub const FERRO_CAP_SKIA_CAPI: u64 = 1 << 25;
pub const FERRO_CAP_SKIA_CUSTOM_DRAW: u64 = 1 << 26;
pub const FERRO_CAP_IOS: u64 = 1 << 27;
pub const FERRO_CAP_BROWSER: u64 = 1 << 28;

static ACTIVE_WINDOWING: AtomicI32 = AtomicI32::new(FERRO_WINDOWING_AUTO);
static ACTIVE_RENDERER: AtomicI32 = AtomicI32::new(FERRO_RENDERER_AUTO);
static ACTIVE_THEME: AtomicI32 = AtomicI32::new(FERRO_THEME_NONE);
static FRAME_GEN: AtomicU64 = AtomicU64::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);

/// Whether a thread is the UI thread and has its platform (any thread).
pub(crate) fn is_running() -> bool {
    RUNNING.load(Ordering::Acquire)
}
static LOOP_STOP: Mutex<Vec<CancellationToken>> = Mutex::new(Vec::new());

/// Animation-frame callback signature invoked by FerroUI's native compositor tick.
pub type FerroAnimFrameFn = Option<unsafe extern "C" fn(token: i64, ticks: i64)>;

/// Zero-copy shared-memory framebuffer descriptor returned to .NET 11.
/// `data` points to `len` pixel bytes (`format`: `1 = BGRA8888`, `2 = RGBA8888`)
/// owned by the library and remains valid until the next capture call on the UI thread.
#[repr(C)]
pub struct FerroAvaloniaFramebuffer {
    pub width: u32,
    pub height: u32,
    pub stride: u32,
    pub format: u32,
    pub generation: u64,
    pub data: *const u8,
    pub len: usize,
    pub non_blank_pixels: u64,
    pub checksum: u64,
}

ferroui_base::ferro_thread_local! {
    static INITIALIZED: Cell<bool> = const { Cell::new(false) };
    static LAST_PIXELS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// `(width, height, stride, format)` where `format`: `1 = BGRA8888`, `2 = RGBA8888`.
    static LAST_DIMS: Cell<(u32, u32, u32, u32)> = const { Cell::new((0, 0, 0, 1)) };
    static BRUSH_CACHE: RefCell<HashMap<u32, Rc<dyn IBrush>>> = RefCell::new(HashMap::new());
    #[cfg(all(target_os = "linux", feature = "linuxfb"))]
    static LINUXFB_LIFETIME: RefCell<Option<Rc<ferroui_linuxframebuffer::LinuxFramebufferLifetime>>> = const { RefCell::new(None) };
}

#[inline]
unsafe fn slice_from_c_str<'a>(ptr: *const c_char, length: i64) -> Option<&'a str> {
    if ptr.is_null() {
        return None;
    }
    let bytes = if length < 0 {
        unsafe { std::ffi::CStr::from_ptr(ptr) }.to_bytes()
    } else if length > i32::MAX as i64 {
        return None;
    } else {
        unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), length as usize) }
    };
    std::str::from_utf8(bytes).ok()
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
        caps |= FERRO_CAP_SKIA | FERRO_CAP_SKIA_CAPI | FERRO_CAP_SKIA_CUSTOM_DRAW;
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
    #[cfg(feature = "fonts-inter")]
    {
        caps |= FERRO_CAP_FONTS_INTER;
    }
    #[cfg(feature = "color-picker")]
    {
        caps |= FERRO_CAP_COLOR_PICKER;
    }
    #[cfg(feature = "png-capture")]
    {
        caps |= FERRO_CAP_PNG_CAPTURE;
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

/// The class of a theme of FerroUI, which is a list of styles; none where the library has none.
fn theme_class(theme: i32) -> Option<&'static TypeInfo> {
    match theme {
        #[cfg(feature = "themes-fluent")]
        FERRO_THEME_FLUENT => Some(ferroui_themes_fluent::FluentTheme::TYPE),
        #[cfg(feature = "themes-simple")]
        FERRO_THEME_SIMPLE => Some(ferroui_themes_simple::SimpleTheme::TYPE),
        #[cfg(feature = "themes-winui")]
        FERRO_THEME_WINUI => Some(ferroui_themes_winui::WinUITheme::TYPE),
        #[cfg(feature = "themes-material")]
        FERRO_THEME_MATERIAL => Some(ferroui_themes_material::MaterialTheme::TYPE),
        #[cfg(feature = "themes-macos")]
        FERRO_THEME_MACOS => Some(ferroui_themes_macos::MacOSTheme::TYPE),
        _ => None,
    }
}

fn theme_classes() -> impl Iterator<Item = (i32, &'static TypeInfo)> {
    (FERRO_THEME_FLUENT..=FERRO_THEME_MACOS).filter_map(|theme| Some((theme, theme_class(theme)?)))
}

/// The type of a class of .NET that only a library with its theme has, by its name: the theme or its palette. Null for any other. Any thread.
///
/// # Safety
/// `name` has `length` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_theme_type(name: *const u8, length: i32) -> *const TypeInfo {
    // SAFETY: the caller's.
    let name = unsafe { std::slice::from_raw_parts(name, length as usize) };
    let classes = theme_classes().map(|(_, class)| class);
    #[cfg(feature = "themes-fluent")]
    let classes = classes.chain([ferroui_themes_fluent::ColorPaletteResources::TYPE]);
    classes.into_iter().find(|class| class.name().as_bytes() == name).map_or(std::ptr::null(), |class| class as *const TypeInfo)
}

/// The theme that is asked first of those in a list of styles: the last one.
fn theme_in(styles: &Styles) -> Option<i32> {
    styles.snapshot().iter().rev().find_map(|style| {
        let object = style.as_object()?;
        let class = object.get_type();
        theme_classes().find(|(_, theme)| theme.is_assignable_from(class)).map(|(theme, _)| theme).or_else(|| theme_in(object.downcast_ref::<Styles>()?))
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
    let made = theme_class(theme).and_then(TypeInfo::default_constructor).and_then(|make| crate::managed_styles::style_in(&make()));
    #[cfg(all(feature = "themes-fluent", feature = "color-picker"))]
    let made = made.into_iter().chain((theme == FERRO_THEME_FLUENT).then(|| ferroui_controls_color_picker::ColorPickerFluentTheme::new().as_style()));
    let made: Vec<Rc<dyn IStyle>> = made.into_iter().collect();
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
        return FERRO_NOT_SUPPORTED;
    }
    call(|| give_theme(&app, theme))
}

// Each system returns its own window system above the fallbacks.
#[allow(unreachable_code)]
fn resolve_windowing_auto() -> i32 {
    if let Ok(env) = std::env::var("FERROUI_WINDOWING") {
        match env.trim().to_ascii_lowercase().as_str() {
            "headless" => return FERRO_WINDOWING_HEADLESS,
            "x11" => return FERRO_WINDOWING_X11,
            "wayland" => return FERRO_WINDOWING_WAYLAND,
            "linuxfb" | "fbdev" => return FERRO_WINDOWING_LINUX_FRAMEBUFFER,
            "win32" | "windows" => return FERRO_WINDOWING_WIN32,
            "macos" | "cocoa" | "native" => return FERRO_WINDOWING_MACOS_NATIVE,
            "android" => return FERRO_WINDOWING_ANDROID,
            "ios" | "uikit" => return FERRO_WINDOWING_IOS,
            "browser" | "wasm" => return FERRO_WINDOWING_BROWSER,
            _ => {}
        }
    }
    #[cfg(all(windows, feature = "win32"))]
    {
        return FERRO_WINDOWING_WIN32;
    }
    #[cfg(all(target_os = "macos", feature = "macos-native"))]
    {
        return FERRO_WINDOWING_MACOS_NATIVE;
    }
    #[cfg(all(target_os = "android", feature = "android"))]
    {
        return FERRO_WINDOWING_ANDROID;
    }
    #[cfg(all(target_os = "ios", feature = "ios"))]
    {
        return FERRO_WINDOWING_IOS;
    }
    #[cfg(all(target_arch = "wasm32", feature = "browser"))]
    {
        return FERRO_WINDOWING_BROWSER;
    }
    #[cfg(all(target_os = "linux", feature = "x11"))]
    {
        if std::env::var_os("DISPLAY").is_some() {
            return FERRO_WINDOWING_X11;
        }
    }
    #[cfg(all(target_os = "linux", feature = "wayland"))]
    {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            return FERRO_WINDOWING_WAYLAND;
        }
    }
    #[cfg(feature = "headless")]
    {
        FERRO_WINDOWING_HEADLESS
    }
    #[cfg(not(feature = "headless"))]
    {
        FERRO_WINDOWING_X11
    }
}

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
    #[cfg(feature = "skia")]
    {
        return FERRO_RENDERER_SKIA;
    }
    #[cfg(all(not(feature = "skia"), windows, feature = "direct2d"))]
    {
        return FERRO_RENDERER_DIRECT2D;
    }
    #[cfg(all(not(feature = "skia"), any(target_os = "macos", target_os = "ios"), feature = "quartz"))]
    {
        return FERRO_RENDERER_QUARTZ;
    }
    #[cfg(all(not(feature = "skia"), feature = "vello"))]
    {
        return FERRO_RENDERER_VELLO_CPU;
    }
    #[cfg(all(not(feature = "skia"), not(feature = "vello"), feature = "progpu-rust"))]
    {
        return FERRO_RENDERER_PROGPU_RUST;
    }
    #[allow(unreachable_code)]
    FERRO_RENDERER_HEADLESS_STUB
}

/// `flags` of [`ferro_avalonia_init_backend`]: windows of the headless platform stay where they are.
const FERRO_HEADLESS_FIXED: u64 = 1;
/// Places of the headless platform are in units, not in pixels.
const FERRO_HEADLESS_LOGICAL: u64 = 2;
/// Popups of the headless platform have windows of their own.
const FERRO_HEADLESS_POPUPS: u64 = 4;
/// The windows of the headless platform have one mouse, or with the next bit each its own; with neither it is as the platform decides.
const FERRO_HEADLESS_ONE_MOUSE: u64 = 8;
const FERRO_HEADLESS_OWN_MOUSE: u64 = 16;

/// Initializes FerroUI with explicit windowing backend, rendering backend, and theme
/// without entering a blocking OS event loop. Call `ferro_avalonia_run_loop` afterwards
/// to enter the OS desktop event loop. Idempotent once initialized. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_init_backend(
    windowing: i32,
    renderer: i32,
    theme: i32,
    flags: u64,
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

    #[cfg(feature = "fonts-inter")]
    {
        use ferroui_fonts_inter::AppBuilderExtension;
        builder = builder.with_inter_font();
    }

    let chosen_win = if windowing == FERRO_WINDOWING_AUTO {
        resolve_windowing_auto()
    } else {
        windowing
    };

    let chosen_ren = if renderer == FERRO_RENDERER_AUTO {
        resolve_renderer_auto()
    } else {
        renderer
    };

    let active_win: i32;
    match chosen_win {
        FERRO_WINDOWING_HEADLESS => {
            #[cfg(feature = "headless")]
            {
                use ferroui_headless::{FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions};
                let use_stub = chosen_ren == FERRO_RENDERER_HEADLESS_STUB;
                let opts = FerroHeadlessPlatformOptions {
                    use_headless_drawing: use_stub,
                    supports_window_positioning: flags & FERRO_HEADLESS_FIXED == 0,
                    use_logical_desktop_coordinates: flags & FERRO_HEADLESS_LOGICAL != 0,
                    overlay_popups: flags & FERRO_HEADLESS_POPUPS == 0,
                    use_shared_mouse_device: (flags & (FERRO_HEADLESS_ONE_MOUSE | FERRO_HEADLESS_OWN_MOUSE) != 0).then_some(flags & FERRO_HEADLESS_ONE_MOUSE != 0),
                    ..FerroHeadlessPlatformOptions::default()
                };
                builder = builder.use_headless(opts);
                active_win = FERRO_WINDOWING_HEADLESS;
            }
            #[cfg(not(feature = "headless"))]
            return FERRO_NOT_SUPPORTED;
        }
        #[cfg(all(target_os = "linux", feature = "wayland"))]
        FERRO_WINDOWING_WAYLAND => {
            use ferroui_wayland::FerroWaylandPlatformExtensions;
            builder = builder.use_wayland_with_fallback();
            active_win = FERRO_WINDOWING_WAYLAND;
        }
        #[cfg(all(target_os = "linux", feature = "linuxfb"))]
        FERRO_WINDOWING_LINUX_FRAMEBUFFER => {
            use ferroui_linuxframebuffer::output::FbdevOutput;
            use ferroui_linuxframebuffer::LinuxFramebufferPlatformExtensions;
            let Ok(output) = FbdevOutput::with_format(None, None) else {
                return FERRO_NOT_SUPPORTED;
            };
            let lifetime = builder.use_linux_framebuffer(output, None);
            LINUXFB_LIFETIME.with(|slot| *slot.borrow_mut() = Some(lifetime));
            active_win = FERRO_WINDOWING_LINUX_FRAMEBUFFER;
        }
        #[cfg(all(target_os = "linux", feature = "x11"))]
        FERRO_WINDOWING_X11 => {
            use ferroui_x11::FerroX11PlatformExtensions;
            builder = builder.use_x11();
            active_win = FERRO_WINDOWING_X11;
        }
        #[cfg(all(windows, feature = "win32"))]
        FERRO_WINDOWING_WIN32 => {
            use ferroui_win32::Win32ApplicationExtensions;
            builder = builder.use_win32();
            active_win = FERRO_WINDOWING_WIN32;
        }
        #[cfg(all(target_os = "macos", feature = "macos-native"))]
        FERRO_WINDOWING_MACOS_NATIVE => {
            use ferroui_native::FerroNativePlatformExtensions;
            builder = builder.use_ferro_native();
            active_win = FERRO_WINDOWING_MACOS_NATIVE;
        }
        #[cfg(all(target_os = "android", feature = "android"))]
        FERRO_WINDOWING_ANDROID => {
            use ferroui_android::AndroidApplicationExtensions;
            builder = builder.use_android();
            active_win = FERRO_WINDOWING_ANDROID;
        }
        #[cfg(all(target_os = "ios", feature = "ios"))]
        FERRO_WINDOWING_IOS => {
            use ferroui_ios::IosApplicationExtensions;
            builder = builder.use_ios();
            active_win = FERRO_WINDOWING_IOS;
        }
        #[cfg(all(target_arch = "wasm32", feature = "browser"))]
        FERRO_WINDOWING_BROWSER => {
            use ferroui_browser::BrowserAppBuilder;
            builder = builder.use_browser();
            active_win = FERRO_WINDOWING_BROWSER;
        }
        _ => {
            #[cfg(feature = "headless")]
            {
                use ferroui_headless::{FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions};
                builder = builder.use_headless(FerroHeadlessPlatformOptions {
                    use_headless_drawing: chosen_ren == FERRO_RENDERER_HEADLESS_STUB,
                    ..FerroHeadlessPlatformOptions::default()
                });
                active_win = FERRO_WINDOWING_HEADLESS;
            }
            #[cfg(not(feature = "headless"))]
            return FERRO_NOT_SUPPORTED;
        }
    }

    #[allow(unused_mut)]
    let mut uses_system_text_shaper = false;
    let active_ren: i32;
    match chosen_ren {
        FERRO_RENDERER_SKIA => {
            #[cfg(feature = "skia")]
            {
                use ferroui_skia::SkiaApplicationExtensions;
                builder = builder.use_skia();
                active_ren = FERRO_RENDERER_SKIA;
            }
            #[cfg(all(not(feature = "skia"), feature = "vello"))]
            {
                use ferroui_vello::VelloApplicationExtensions;
                builder = builder.use_vello();
                active_ren = FERRO_RENDERER_VELLO_CPU;
            }
            #[cfg(all(not(feature = "skia"), not(feature = "vello")))]
            return FERRO_NOT_SUPPORTED;
        }
        FERRO_RENDERER_VELLO_CPU | FERRO_RENDERER_VELLO_HYBRID | FERRO_RENDERER_VELLO_GPU => {
            #[cfg(feature = "vello")]
            {
                use ferroui_vello::VelloApplicationExtensions;
                builder = builder.use_vello();
                active_ren = chosen_ren;
            }
            #[cfg(not(feature = "vello"))]
            return FERRO_NOT_SUPPORTED;
        }
        FERRO_RENDERER_PROGPU => {
            #[cfg(feature = "progpu")]
            {
                use ferroui_progpu::ProGpuApplicationExtensions;
                builder = builder.use_progpu();
                active_ren = FERRO_RENDERER_PROGPU;
            }
            #[cfg(not(feature = "progpu"))]
            return FERRO_NOT_SUPPORTED;
        }
        FERRO_RENDERER_PROGPU_RUST => {
            #[cfg(feature = "progpu-rust")]
            {
                use ferroui_progpu_rust::ProGpuRustApplicationExtensions;
                builder = builder.use_progpu_rust();
                active_ren = FERRO_RENDERER_PROGPU_RUST;
            }
            #[cfg(not(feature = "progpu-rust"))]
            return FERRO_NOT_SUPPORTED;
        }
        #[cfg(all(any(target_os = "macos", target_os = "ios"), feature = "quartz"))]
        FERRO_RENDERER_QUARTZ => {
            use ferroui_quartz::QuartzApplicationExtensions;
            builder = builder.use_quartz();
            uses_system_text_shaper = true;
            active_ren = FERRO_RENDERER_QUARTZ;
        }
        #[cfg(all(windows, feature = "direct2d"))]
        FERRO_RENDERER_DIRECT2D => {
            use ferroui_direct2d::Direct2DApplicationExtensions;
            builder = builder.use_direct2d();
            uses_system_text_shaper = true;
            active_ren = FERRO_RENDERER_DIRECT2D;
        }
        FERRO_RENDERER_HEADLESS_STUB => {
            active_ren = FERRO_RENDERER_HEADLESS_STUB;
        }
        _ => {
            #[cfg(feature = "skia")]
            {
                use ferroui_skia::SkiaApplicationExtensions;
                builder = builder.use_skia();
                active_ren = FERRO_RENDERER_SKIA;
            }
            #[cfg(all(not(feature = "skia"), feature = "vello"))]
            {
                use ferroui_vello::VelloApplicationExtensions;
                builder = builder.use_vello();
                active_ren = FERRO_RENDERER_VELLO_CPU;
            }
            #[cfg(all(not(feature = "skia"), not(feature = "vello")))]
            return FERRO_NOT_SUPPORTED;
        }
    }

    #[cfg(any(feature = "headless", feature = "skia", feature = "vello", feature = "progpu", feature = "progpu-rust"))]
    if chosen_ren != FERRO_RENDERER_HEADLESS_STUB && !uses_system_text_shaper {
        use ferroui_harfbuzz::HarfBuzzApplicationExtensions;
        builder = builder.use_harfbuzz();
    }
    let _ = uses_system_text_shaper;

    ACTIVE_WINDOWING.store(active_win, Ordering::Relaxed);
    ACTIVE_RENDERER.store(active_ren, Ordering::Relaxed);
    builder.setup_without_starting();

    if let Some(app) = Application::current() {
        give_theme(&app, theme);
        crate::managed_resources::adopt();
    }

    INITIALIZED.with(|c| c.set(true));
    RUNNING.store(true, Ordering::Release);
    FERRO_OK
}

/// Shows `window` (if non-zero) and enters FerroUI's native desktop event loop until
/// `window` closes or `ferro_avalonia_stop_loop()` is invoked. In Headless mode,
/// shows the window and returns immediately. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_run_loop(window: FerroHandle) -> FerroStatus {
    let Some(app) = Application::current() else {
        return FERRO_INVALID_STATE;
    };
    let stop = CancellationToken::new();
    struct LoopStopGuard;
    impl Drop for LoopStopGuard {
        fn drop(&mut self) {
            if let Ok(mut guard) = LOOP_STOP.lock() {
                guard.pop();
            }
        }
    }
    if let Ok(mut guard) = LOOP_STOP.lock() {
        guard.push(stop.clone());
    }
    let _loop_guard = LoopStopGuard;

    if window != 0 {
        let Some(obj) = object_of(window) else {
            return FERRO_BAD_HANDLE;
        };
        let Some(win) = obj.cast::<Window>() else {
            return FERRO_TYPE_MISMATCH;
        };
        let stop_on_close = stop.clone();
        win.closed(move || {
            stop_on_close.cancel();
        })
        .detach();
        WindowBaseImpl::show(&*win);
    }

    if ACTIVE_WINDOWING.load(Ordering::Relaxed) == FERRO_WINDOWING_HEADLESS {
        Dispatcher::ui_thread().run_jobs(None);
        return FERRO_OK;
    }

    app.run_with_token(&stop);
    FERRO_OK
}

/// Stops the running `ferro_avalonia_run_loop`. Safe to call from any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_stop_loop() -> FerroStatus {
    if let Ok(guard) = LOOP_STOP.lock() {
        if let Some(tok) = guard.last() {
            tok.cancel();
        }
    }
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

/// Inserts `child` at `index` inside a native `Panel`'s `Children` collection. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_panel_insert_child(
    parent: FerroHandle,
    index: i32,
    child: FerroHandle,
) -> FerroStatus {
    let Some(pobj) = object_of(parent) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(cobj) = object_of(child) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(panel) = pobj.cast::<Panel>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let Some(ctrl) = cobj.cast::<Control>() else {
        return FERRO_TYPE_MISMATCH;
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let children = panel.children();
        let idx = (index.max(0) as usize).min(children.count());
        children.insert(idx, ctrl);
        FERRO_OK
    }))
    .unwrap_or(FERRO_INVALID_STATE)
}

/// Moves a child inside a native `Panel` from `old_index` to `new_index` without detachment.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_panel_move_child(
    parent: FerroHandle,
    old_index: i32,
    new_index: i32,
) -> FerroStatus {
    let Some(pobj) = object_of(parent) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(panel) = pobj.cast::<Panel>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let children = panel.children();
    let len = children.count();
    if old_index < 0 || new_index < 0 || (old_index as usize) >= len || (new_index as usize) >= len {
        return FERRO_INVALID_ARGUMENT;
    }
    children.move_item(old_index as usize, new_index as usize);
    FERRO_OK
}

/// Removes `count` children of a native `Panel` from `index` on, at once: one by one the others would move up for each. They go from `first`
/// to `last`, or nothing is removed (`FERRO_NOT_FOUND`): the panel may have lost some already. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_panel_remove_range(parent: FerroHandle, index: i32, count: i32, first: FerroHandle, last: FerroHandle) -> FerroStatus {
    let Some(pobj) = object_of(parent) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(panel) = pobj.cast::<Panel>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let children = panel.children();
    let (Ok(index), Ok(count)) = (usize::try_from(index), usize::try_from(count)) else {
        return FERRO_INVALID_ARGUMENT;
    };
    let is_at = |at: usize, child| at < children.count() && object_of(child).and_then(|child| child.cast::<Control>()).is_some_and(|child| children.get(at).ptr_eq(&child));
    if count == 0 || !is_at(index, first) || index.checked_add(count - 1).is_none_or(|at| !is_at(at, last)) {
        return FERRO_NOT_FOUND;
    }
    call(|| children.remove_range(index, count))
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
    if let Some(tb) = block.as_ref().filter(|_| count == 0) {
        tb.set_inlines(None);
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
    if let Some(tb) = block {
        tb.set_inlines(Some(inlines));
    } else if let Some(span) = span {
        span.set_inlines(inlines);
    }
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

/// Shows a window, over `owner` unless that is `0`; a modal one takes the input of its owner until it closes. The jobs that wait
/// run later, as in the original: some are of the application. A window of the headless platform is active and drawn at once, as
/// nothing runs its jobs but the application; one with an owner waits for them. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_show(window: FerroHandle, owner: FerroHandle, is_modal: bool) -> FerroStatus {
    let Some(win) = object_of(window).and_then(|object| object.cast::<Window>()) else {
        return FERRO_BAD_HANDLE;
    };
    let owner = object_of(owner).and_then(|object| object.cast::<Window>());
    crate::managed::status_of(|| {
        match &owner {
            Some(owner) if is_modal => drop(win.show_dialog(owner)),
            Some(owner) => win.show_with_owner(owner),
            None => WindowBaseImpl::show(&*win),
        }
        #[cfg(feature = "headless")]
        if owner.is_none() && ferroui_headless::is_headless_window(&win) {
            Dispatcher::ui_thread().run_jobs(None);
            // The jobs gave the compositor what is to draw; without a frame a hit test would wait for the next tick of the clock.
            ferroui_headless::FerroHeadlessPlatform::force_render_timer_tick(1);
        }
    })
}

/// Runs explicit Measure + Arrange on a window or layoutable element at `width` x `height`.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_layout(window: FerroHandle, width: f64, height: f64) -> FerroStatus {
    if !(width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0) {
        return FERRO_INVALID_ARGUMENT;
    }
    let Some(obj) = object_of(window) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(lay) = obj.cast::<Layoutable>() else {
        return FERRO_TYPE_MISMATCH;
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        lay.measure(Size::new(width, height));
        lay.arrange(Rect::new(0.0, 0.0, width, height));
        Dispatcher::ui_thread().run_jobs(None);
    }))
    .map(|_| FERRO_OK)
    .unwrap_or(ferroui_capi::FERRO_ERROR)
}

/// Runs native `Layoutable::measure(Size::new(width, height))` on any `Layoutable` handle.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_element_measure(handle: FerroHandle, width: f64, height: f64) -> FerroStatus {
    if width.is_nan() || height.is_nan() {
        return FERRO_INVALID_ARGUMENT;
    }
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(lay) = obj.cast::<Layoutable>() else {
        return FERRO_TYPE_MISMATCH;
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        lay.measure(Size::new(width, height));
    }))
    .map(|_| FERRO_OK)
    .unwrap_or(ferroui_capi::FERRO_ERROR)
}

/// Runs native `Layoutable::arrange(Rect::new(x, y, width, height))` on any `Layoutable` handle.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_element_arrange(
    handle: FerroHandle,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
) -> FerroStatus {
    if !x.is_finite() || !y.is_finite() || !width.is_finite() || !height.is_finite() {
        return FERRO_INVALID_ARGUMENT;
    }
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(lay) = obj.cast::<Layoutable>() else {
        return FERRO_TYPE_MISMATCH;
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        lay.arrange(Rect::new(x, y, width, height));
    }))
    .map(|_| FERRO_OK)
    .unwrap_or(ferroui_capi::FERRO_ERROR)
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
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| lay.update_layout()))
        .map(|_| FERRO_OK)
        .unwrap_or(ferroui_capi::FERRO_ERROR)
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

/// Reads the current `DesiredSize` (`width, height`) of any `Layoutable` handle.
/// UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_element_desired_size(
    handle: FerroHandle,
    w: *mut f64,
    h: *mut f64,
) -> FerroStatus {
    let _leaf = crate::managed::leaf();
    if w.is_null() || h.is_null() {
        return FERRO_NULL_POINTER;
    }
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(lay) = obj.cast::<Layoutable>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let d = lay.desired_size();
    unsafe {
        *w = d.width;
        *h = d.height;
    }
    FERRO_OK
}

fn fnv1a_and_non_blank(bytes: &[u8], width: usize, height: usize, stride: usize) -> (u64, u64) {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut non_blank: u64 = 0;
    let row_bytes = width.saturating_mul(4);
    for row in 0..height {
        let start = row.saturating_mul(stride);
        let end = start.saturating_add(row_bytes);
        if end > bytes.len() {
            break;
        }
        for chunk in bytes[start..end].as_chunks::<4>().0 {
            let px = u32::from_le_bytes(*chunk);
            if px != 0 {
                non_blank += 1;
            }
            hash ^= u64::from(px);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
    (non_blank, hash)
}

unsafe fn render_capture_impl(
    window: FerroHandle,
    out: *mut FerroAvaloniaFramebuffer,
    compute_stats: bool,
) -> FerroStatus {
    if out.is_null() {
        return FERRO_NULL_POINTER;
    }
    #[cfg(not(feature = "headless"))]
    {
        let _ = (window, compute_stats);
        return FERRO_NOT_SUPPORTED;
    }
    #[cfg(feature = "headless")]
    {
        use ferroui_base::platform::ILockedFramebuffer;
        use ferroui_headless::HeadlessWindowExtensions;

        let Some(obj) = object_of(window) else {
            return FERRO_BAD_HANDLE;
        };
        let Some(top) = obj.cast::<TopLevel>() else {
            return FERRO_TYPE_MISMATCH;
        };
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            Dispatcher::ui_thread().run_jobs(None);
            let Some(bitmap) = top.capture_rendered_frame() else {
                return FERRO_INVALID_STATE;
            };
            let locked = bitmap.lock();
            struct LockedGuard(Rc<dyn ILockedFramebuffer>);
            impl Drop for LockedGuard {
                fn drop(&mut self) {
                    self.0.dispose();
                }
            }
            let locked_guard = LockedGuard(locked);
            let size = locked_guard.0.size();
            let stride = locked_guard.0.row_bytes().max(0) as u32;
            let width = size.width.max(0) as u32;
            let height = size.height.max(0) as u32;
            let format: u32 = if locked_guard.0.format() == PixelFormat::RGBA8888 {
                2 // RGBA8888
            } else {
                1 // BGRA8888
            };
            let total = (stride as usize).saturating_mul(height as usize);
            let mut non_blank = 0u64;
            let mut checksum = 0u64;
            let mut ptr: *const u8 = std::ptr::null();

            LAST_PIXELS.with(|cell| {
                let mut dst = cell.borrow_mut();
                dst.resize(total, 0);
                locked_guard.0.with_data(&mut |src| {
                    let n = src.len().min(dst.len());
                    dst[..n].copy_from_slice(&src[..n]);
                });
                if compute_stats {
                    let (nb, cs) = fnv1a_and_non_blank(&dst, width as usize, height as usize, stride as usize);
                    non_blank = nb;
                    checksum = cs;
                }
                ptr = dst.as_ptr();
            });
            drop(locked_guard);
            LAST_DIMS.with(|d| d.set((width, height, stride, format)));

            let gen = FRAME_GEN.fetch_add(1, Ordering::Relaxed) + 1;
            unsafe {
                *out = FerroAvaloniaFramebuffer {
                    width,
                    height,
                    stride,
                    format,
                    generation: gen,
                    data: ptr,
                    len: total,
                    non_blank_pixels: non_blank,
                    checksum,
                };
            }
            FERRO_OK
        }))
        .unwrap_or(ferroui_capi::FERRO_ERROR)
    }
}

/// Renders a headless window using FerroUI's active rendering backend, populates `out`
/// with a direct pointer to the captured pixel buffer (`format`: `1=BGRA8888`, `2=RGBA8888`),
/// and computes non-blank + checksum stats. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_window_render_capture(
    window: FerroHandle,
    out: *mut FerroAvaloniaFramebuffer,
) -> FerroStatus {
    unsafe { render_capture_impl(window, out, true) }
}

/// Fast headless render capture skipping per-pixel FNV-1a checksum scan (benchmark hot path).
/// UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_window_render_fast(
    window: FerroHandle,
    out: *mut FerroAvaloniaFramebuffer,
) -> FerroStatus {
    unsafe { render_capture_impl(window, out, false) }
}

/// Encodes the last captured framebuffer to a PNG file at `path` (UTF-8). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_save_last_png(path: *const c_char, length: i64) -> FerroStatus {
    if path.is_null() {
        return FERRO_NULL_POINTER;
    }
    #[cfg(not(feature = "png-capture"))]
    {
        let _ = length;
        return FERRO_NOT_SUPPORTED;
    }
    #[cfg(feature = "png-capture")]
    {
        let Some(path_str) = (unsafe { slice_from_c_str(path, length) }) else {
            return FERRO_INVALID_ARGUMENT;
        };
        let (width, height, stride, format) = LAST_DIMS.with(|d| d.get());
        if width == 0 || height == 0 {
            return FERRO_INVALID_STATE;
        }
        let Some(row_bytes) = (width as usize).checked_mul(4) else {
            return ferroui_capi::FERRO_INVALID_ARGUMENT;
        };
        let Some(expected) = row_bytes.checked_mul(height as usize) else {
            return ferroui_capi::FERRO_INVALID_ARGUMENT;
        };
        let Ok(file) = std::fs::File::create(path_str) else {
            return ferroui_capi::FERRO_ERROR;
        };
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let Ok(mut writer) = encoder.write_header() else {
            return ferroui_capi::FERRO_ERROR;
        };

        // Zero-copy fast path when framebuffer is already tightly packed RGBA8888!
        if format == 2 && (stride as usize) == row_bytes {
            let ok = LAST_PIXELS.with(|cell| {
                let src = cell.borrow();
                src.len() >= expected && writer.write_image_data(&src[..expected]).is_ok()
            });
            return if ok { FERRO_OK } else { ferroui_capi::FERRO_ERROR };
        }

        let mut rgba = Vec::with_capacity(expected);
        LAST_PIXELS.with(|cell| {
            let src = cell.borrow();
            if format == 2 {
                // RGBA8888 with stride padding: copy rows directly without swizzle.
                for row in 0..(height as usize) {
                    let Some(row_start) = row.checked_mul(stride as usize) else { break; };
                    if let Some(end) = row_start.checked_add(row_bytes) {
                        if end <= src.len() {
                            rgba.extend_from_slice(&src[row_start..end]);
                        }
                    }
                }
            } else {
                // BGRA8888 -> RGBA8888 swizzle.
                for row in 0..(height as usize) {
                    let Some(row_start) = row.checked_mul(stride as usize) else { break; };
                    for col in 0..(width as usize) {
                        let Some(i) = row_start.checked_add(col * 4) else { break; };
                        if let Some(end) = i.checked_add(4) {
                            if end <= src.len() {
                                rgba.push(src[i + 2]);
                                rgba.push(src[i + 1]);
                                rgba.push(src[i]);
                                rgba.push(src[i + 3]);
                            }
                        }
                    }
                }
            }
        });
        if rgba.len() != expected || writer.write_image_data(&rgba).is_err() {
            return ferroui_capi::FERRO_ERROR;
        }
        FERRO_OK
    }
}

#[cfg(feature = "headless")]
fn headless_top_level(window: FerroHandle) -> Result<Ref<TopLevel>, FerroStatus> {
    object_of(window).ok_or(FERRO_BAD_HANDLE)?.cast::<TopLevel>().ok_or(FERRO_TYPE_MISMATCH)
}

/// Turns the wheel over a headless window. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_headless_wheel(window: FerroHandle, x: f64, y: f64, dx: f64, dy: f64, modifiers: u32) -> FerroStatus {
    #[cfg(not(feature = "headless"))]
    {
        let _ = (window, x, y, dx, dy, modifiers);
        FERRO_NOT_SUPPORTED
    }
    #[cfg(feature = "headless")]
    {
        use ferroui_base::{input::RawInputModifiers, Point, Vector};
        use ferroui_headless::HeadlessWindowExtensions;
        let top = match headless_top_level(window) {
            Ok(top) => top,
            Err(status) => return status,
        };
        let modifiers = RawInputModifiers::from_bits_truncate(modifiers as i32);
        ferroui_capi::call(|| top.mouse_wheel(Point::new(x, y), Vector::new(dx, dy), modifiers))
    }
}

/// A touch of a headless window: `action` 1 begins the contact with this number, 2 moves it, 3 ends it, 4
/// cancels it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_headless_touch(window: FerroHandle, action: i32, contact: i32, x: f64, y: f64, modifiers: u32) -> FerroStatus {
    #[cfg(not(feature = "headless"))]
    {
        let _ = (window, action, contact, x, y, modifiers);
        FERRO_NOT_SUPPORTED
    }
    #[cfg(feature = "headless")]
    {
        use ferroui_base::{input::RawInputModifiers, Point};
        use ferroui_headless::{HeadlessWindowExtensions, IHeadlessTouchPointer};
        use std::{cell::RefCell, collections::HashMap, rc::Rc};
        ferroui_base::ferro_thread_local! {
            static CONTACTS: RefCell<HashMap<i32, Rc<dyn IHeadlessTouchPointer>>> = RefCell::new(HashMap::new());
        }
        let top = match headless_top_level(window) {
            Ok(top) => top,
            Err(status) => return status,
        };
        let modifiers = RawInputModifiers::from_bits_truncate(modifiers as i32);
        let point = Point::new(x, y);
        let known = CONTACTS.with(|all| if action == 2 { all.borrow().get(&contact).cloned() } else { all.borrow_mut().remove(&contact) });
        ferroui_capi::call(|| match (action, known) {
            (1, _) => {
                let pointer = top.touch_begin(point, modifiers);
                CONTACTS.with(|all| all.borrow_mut().insert(contact, pointer));
            }
            (2, Some(pointer)) => top.touch_move(&*pointer, point, modifiers),
            (3, Some(pointer)) => top.touch_end(&*pointer, point, modifiers),
            (_, Some(pointer)) => pointer.dispose(),
            (_, None) => {}
        })
    }
}

/// Presses or releases a key in a headless window; `key` 0 with a `physical_key`: the one a keyboard of the
/// United States has there. UI thread only.
///
/// # Safety
/// `symbol` is null or has `length` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_headless_key(
    window: FerroHandle,
    down: bool,
    key: i32,
    physical_key: i32,
    modifiers: u32,
    symbol: *const c_char,
    length: i64,
) -> FerroStatus {
    #[cfg(not(feature = "headless"))]
    {
        let _ = (window, down, key, physical_key, modifiers, symbol, length);
        FERRO_NOT_SUPPORTED
    }
    #[cfg(feature = "headless")]
    {
        use ferroui_base::input::{Key, PhysicalKey, RawInputModifiers};
        use ferroui_headless::HeadlessWindowExtensions;
        let top = match headless_top_level(window) {
            Ok(top) => top,
            Err(status) => return status,
        };
        let (Some(key), Some(physical)) = (Key::from_value(key), PhysicalKey::from_value(physical_key)) else {
            return FERRO_INVALID_ARGUMENT;
        };
        let modifiers = RawInputModifiers::from_bits_truncate(modifiers as i32);
        let symbol = if symbol.is_null() {
            None
        } else {
            // SAFETY: the caller's.
            let bytes = unsafe { std::slice::from_raw_parts(symbol.cast::<u8>(), usize::try_from(length).unwrap_or(0)) };
            Some(String::from_utf8_lossy(bytes))
        };
        ferroui_capi::call(|| match (key == Key::None, down) {
            (true, true) => top.key_press_qwerty(physical, modifiers),
            (true, false) => top.key_release_qwerty(physical, modifiers),
            (false, true) => top.key_press(key, modifiers, physical, symbol.as_deref()),
            (false, false) => top.key_release(key, modifiers, physical, symbol.as_deref()),
        })
    }
}

/// Injects a headless mouse press (`kind=1`), move (`kind=2`), or release (`kind=3`)
/// on a `Window`/`TopLevel` handle. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_headless_mouse(
    window: FerroHandle,
    kind: i32,
    x: f64,
    y: f64,
    button: i32,
    modifiers: u32,
) -> FerroStatus {
    #[cfg(not(feature = "headless"))]
    {
        let _ = (window, kind, x, y, button, modifiers);
        return FERRO_NOT_SUPPORTED;
    }
    #[cfg(feature = "headless")]
    {
        use ferroui_base::input::{MouseButton, RawInputModifiers};
        use ferroui_base::Point;
        use ferroui_headless::HeadlessWindowExtensions;

        if !x.is_finite() || !y.is_finite() {
            return FERRO_INVALID_ARGUMENT;
        }
        let Some(obj) = object_of(window) else {
            return FERRO_BAD_HANDLE;
        };
        let Some(top) = obj.cast::<TopLevel>() else {
            return FERRO_TYPE_MISMATCH;
        };
        let pt = Point::new(x, y);
        let btn = match button {
            0 => MouseButton::None,
            1 => MouseButton::Left,
            2 => MouseButton::Right,
            3 => MouseButton::Middle,
            4 => MouseButton::XButton1,
            5 => MouseButton::XButton2,
            _ => MouseButton::None,
        };
        let mods = RawInputModifiers::from_bits_truncate(modifiers as i32);
        match kind {
            1 => top.mouse_down(pt, btn, mods),
            2 => top.mouse_move(pt, mods),
            3 => top.mouse_up(pt, btn, mods),
            _ => return FERRO_INVALID_ARGUMENT,
        }
        FERRO_OK
    }
}

/// Injects headless UTF-8 text input into a `Window`/`TopLevel` handle. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_headless_text_input(
    window: FerroHandle,
    text: *const c_char,
    length: i64,
) -> FerroStatus {
    if text.is_null() {
        return FERRO_NULL_POINTER;
    }
    #[cfg(not(feature = "headless"))]
    {
        let _ = (window, length);
        return FERRO_NOT_SUPPORTED;
    }
    #[cfg(feature = "headless")]
    {
        use ferroui_headless::HeadlessWindowExtensions;

        let Some(obj) = object_of(window) else {
            return FERRO_BAD_HANDLE;
        };
        let Some(top) = obj.cast::<TopLevel>() else {
            return FERRO_TYPE_MISMATCH;
        };
        let Some(s) = (unsafe { slice_from_c_str(text, length) }) else {
            return FERRO_INVALID_ARGUMENT;
        };
        top.key_text_input(s);
        FERRO_OK
    }
}

/// Forces `count` headless render timer ticks and runs UI dispatcher jobs. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_headless_tick(count: i32) -> FerroStatus {
    #[cfg(feature = "headless")]
    {
        ferroui_headless::FerroHeadlessPlatform::force_render_timer_tick(count.max(1));
    }
    let _ = count;
    Dispatcher::ui_thread().run_jobs(None);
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
