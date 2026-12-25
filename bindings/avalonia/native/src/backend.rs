//! Multi-backend windowing & rendering router, desktop event loop, animation-frame
//! scheduling, custom font loading, direct native brush/transform/layout/bitmap/inline
//! setters, zero-copy headless framebuffer capture, and input simulation for
//! `FerroUI.Avalonia`.

use ferroui_base::layout::Layoutable;
use ferroui_base::media::fonts::{FontCollectionBase, FontCollectionBaseImpl};
use ferroui_base::media::imaging::WriteableBitmap;
use ferroui_base::media::immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutableSolidColorBrush};
use ferroui_base::media::{
    BoxShadow, BoxShadows, Color, FontManager, Geometry, GradientSpreadMethod, IBrush,
    IImage, PenLineCap, RotateTransform, ScaleTransform, TextTrimming,
    Transform, TransformGroup, Transforms, TranslateTransform,
};
use ferroui_base::platform::{AlphaFormat, PixelFormat};
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::utilities::UriRef;
use ferroui_base::{CornerRadius, PixelSize, Rect, Ref, RelativePoint, RelativeUnit, Size, Thickness, Vector, Visual};
use ferroui_capi::{
    ferro_init, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE,
    FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER, FERRO_OK, FERRO_TYPE_MISMATCH,
};
use ferroui_controls::documents::{Inline, InlineCollection, Run, TextElement};
use ferroui_controls::primitives::TemplatedControl;
use ferroui_controls::shapes::{Path as FerroPath, Shape};
use ferroui_controls::{
    AppBuilder, Application, Border, Canvas, ColumnDefinitions, Control, Decorator, Grid, Image, Panel, RowDefinitions,
    ScrollViewer, TextBlock, TopLevel, Window, WindowBaseImpl,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_char;
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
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

// Brush target property slots
pub const FERRO_BRUSH_BACKGROUND: i32 = 0;
pub const FERRO_BRUSH_FOREGROUND: i32 = 1;
pub const FERRO_BRUSH_BORDER: i32 = 2;
pub const FERRO_BRUSH_STROKE: i32 = 3;
pub const FERRO_BRUSH_FILL: i32 = 4;

// Thickness target property slots
pub const FERRO_THICKNESS_MARGIN: i32 = 0;
pub const FERRO_THICKNESS_PADDING: i32 = 1;
pub const FERRO_THICKNESS_BORDER: i32 = 2;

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
static LOOP_STOP: Mutex<Vec<CancellationToken>> = Mutex::new(Vec::new());

/// Animation-frame callback signature invoked by FerroUI's native compositor tick.
pub type FerroAnimFrameFn = Option<unsafe extern "C" fn(token: i64, ticks: i64)>;

/// ScrollChanged callback signature invoked when a native `ScrollViewer` changes extent/viewport/offset.
pub type FerroScrollChangedFn = Option<unsafe extern "C" fn(token: i64, dx: f64, dy: f64, dex: f64, dey: f64, dvx: f64, dvy: f64)>;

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

struct CachedTransform {
    rotate: Ref<RotateTransform>,
    scale: Ref<ScaleTransform>,
    translate: Ref<TranslateTransform>,
    _group: Ref<TransformGroup>,
    last_tx: f64,
    last_ty: f64,
    last_angle: f64,
    last_sx: f64,
    last_sy: f64,
}

struct DynamicFontCollection {
    base: FontCollectionBase,
    key: url::Url,
}

impl FontCollectionBaseImpl for DynamicFontCollection {
    fn base(this: &Self) -> &FontCollectionBase {
        &this.base
    }
    fn key(this: &Self) -> url::Url {
        this.key.clone()
    }
}

ferroui_base::ferro_thread_local! {
    static INITIALIZED: Cell<bool> = const { Cell::new(false) };
    static LAST_PIXELS: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// `(width, height, stride, format)` where `format`: `1 = BGRA8888`, `2 = RGBA8888`.
    static LAST_DIMS: Cell<(u32, u32, u32, u32)> = const { Cell::new((0, 0, 0, 1)) };
    static BRUSH_CACHE: RefCell<HashMap<u32, Rc<dyn IBrush>>> = RefCell::new(HashMap::new());
    static TRANSFORM_CACHE: RefCell<HashMap<FerroHandle, CachedTransform>> = RefCell::new(HashMap::new());
    static BITMAP_TABLE: RefCell<HashMap<u64, Rc<dyn IImage>>> = RefCell::new(HashMap::new());
    static NEXT_BITMAP_ID: Cell<u64> = const { Cell::new(1) };
    static FONT_COLLECTIONS: RefCell<HashMap<String, Rc<DynamicFontCollection>>> = RefCell::new(HashMap::new());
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

/// Normalizes ProGPU / Vulkan software-driver preference strings for Avalonia `UseProGpu` /
/// `ProGPURust` backend capability routing (#2485).
pub fn resolve_progpu_software_driver_policy(raw: Option<&str>) -> &'static str {
    match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
        Some("vrooom" | "google-vrooom" | "google_vrooom") => "vrooom",
        Some("lavapipe" | "llvmpipe" | "mesa" | "mesa-lavapipe") => "lavapipe",
        Some("disallow" | "none" | "hardware" | "hardware-only" | "hw") => "disallow",
        _ => "auto",
    }
}

/// Returns the compile-time and runtime capability bitmask of this native library.
/// Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_capabilities() -> u64 {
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

#[no_mangle]
pub extern "C" fn ferro_avalonia_active_windowing() -> i32 {
    ACTIVE_WINDOWING.load(Ordering::Relaxed)
}

#[no_mangle]
pub extern "C" fn ferro_avalonia_active_renderer() -> i32 {
    ACTIVE_RENDERER.load(Ordering::Relaxed)
}

#[no_mangle]
pub extern "C" fn ferro_avalonia_active_theme() -> i32 {
    ACTIVE_THEME.load(Ordering::Relaxed)
}

fn is_theme_available(theme: i32) -> bool {
    match theme {
        FERRO_THEME_NONE => true,
        #[cfg(feature = "themes-fluent")]
        FERRO_THEME_FLUENT => true,
        #[cfg(feature = "themes-simple")]
        FERRO_THEME_SIMPLE => true,
        #[cfg(feature = "themes-winui")]
        FERRO_THEME_WINUI => true,
        #[cfg(feature = "themes-material")]
        FERRO_THEME_MATERIAL => true,
        #[cfg(feature = "themes-macos")]
        FERRO_THEME_MACOS => true,
        _ => false,
    }
}

fn attach_theme(app: &Application, theme: i32) {
    #[cfg(feature = "themes-fluent")]
    if theme == FERRO_THEME_FLUENT {
        app.styles().add(ferroui_themes_fluent::FluentTheme::new().as_style());
        #[cfg(feature = "color-picker")]
        {
            app.styles().add(ferroui_controls_color_picker::ColorPickerFluentTheme::new().as_style());
        }
        ACTIVE_THEME.store(FERRO_THEME_FLUENT, Ordering::Relaxed);
        return;
    }
    #[cfg(feature = "themes-simple")]
    if theme == FERRO_THEME_SIMPLE {
        app.styles().add(ferroui_themes_simple::SimpleTheme::new().upcast::<ferroui_base::styling::Styles>());
        ACTIVE_THEME.store(FERRO_THEME_SIMPLE, Ordering::Relaxed);
        return;
    }
    #[cfg(feature = "themes-winui")]
    if theme == FERRO_THEME_WINUI {
        app.styles().add(ferroui_themes_winui::WinUITheme::new().as_style());
        ACTIVE_THEME.store(FERRO_THEME_WINUI, Ordering::Relaxed);
        return;
    }
    #[cfg(feature = "themes-material")]
    if theme == FERRO_THEME_MATERIAL {
        app.styles().add(ferroui_themes_material::MaterialTheme::new().as_style());
        ACTIVE_THEME.store(FERRO_THEME_MATERIAL, Ordering::Relaxed);
        return;
    }
    #[cfg(feature = "themes-macos")]
    if theme == FERRO_THEME_MACOS {
        app.styles().add(ferroui_themes_macos::MacOSTheme::new().as_style());
        ACTIVE_THEME.store(FERRO_THEME_MACOS, Ordering::Relaxed);
        return;
    }
    if theme == FERRO_THEME_NONE {
        ACTIVE_THEME.store(FERRO_THEME_NONE, Ordering::Relaxed);
    }
    let _ = (app, theme);
}

/// Switches the active native FerroUI theme at runtime (`FERRO_THEME_*`). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_theme(theme: i32) -> FerroStatus {
    let Some(app) = Application::current() else {
        return FERRO_INVALID_STATE;
    };
    if !is_theme_available(theme) {
        return FERRO_NOT_SUPPORTED;
    }
    app.styles().clear();
    attach_theme(&app, theme);
    FERRO_OK
}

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
        if theme != FERRO_THEME_NONE && theme != ACTIVE_THEME.load(Ordering::Relaxed) {
            let _ = ferro_avalonia_set_theme(theme);
        }
        return FERRO_OK;
    }

    let _ = flags;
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
                let _sw_policy = resolve_progpu_software_driver_policy(
                    std::env::var("PROGPU_SOFTWARE_DRIVER")
                        .ok()
                        .or_else(|| std::env::var("FERROUI_VULKAN_SOFTWARE_DRIVER").ok())
                        .as_deref(),
                );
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
                let _sw_policy = resolve_progpu_software_driver_policy(
                    std::env::var("PROGPU_SOFTWARE_DRIVER")
                        .ok()
                        .or_else(|| std::env::var("FERROUI_VULKAN_SOFTWARE_DRIVER").ok())
                        .as_deref(),
                );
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
        let effective_theme = if theme == FERRO_THEME_NONE {
            FERRO_THEME_FLUENT
        } else {
            theme
        };
        attach_theme(&app, effective_theme);
    }

    INITIALIZED.with(|c| c.set(true));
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
        unsafe { cb(token, ts.ticks()) };
    });
    FERRO_OK
}

/// Returns the render scaling factor of a `TopLevel` handle (defaults to 1.0). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_render_scaling(top_level: FerroHandle) -> f64 {
    let Some(obj) = object_of(top_level) else {
        return 1.0;
    };
    let Some(top) = obj.cast::<TopLevel>() else {
        return 1.0;
    };
    let s = top.render_scaling();
    if s > 0.0 && s.is_finite() { s } else { 1.0 }
}

/// Registers a TrueType/OpenType font face from raw bytes under a custom font collection URI
/// (e.g., `"fonts:Device"`, `"fonts:Mono"`). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_add_font_bytes(
    uri_utf8: *const c_char,
    uri_len: i64,
    bytes: *const u8,
    bytes_len: i64,
) -> FerroStatus {
    if bytes.is_null() || bytes_len <= 0 || bytes_len > (64 * 1024 * 1024) {
        return FERRO_INVALID_ARGUMENT;
    }
    let Some(uri_str) = (unsafe { slice_from_c_str(uri_utf8, uri_len) }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    let data = unsafe { std::slice::from_raw_parts(bytes, bytes_len as usize) }.to_vec();
    let uri_owned = uri_str.to_string();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        // Lookup or create without holding FONT_COLLECTIONS RefCell across add_font_collection.
        let existing = FONT_COLLECTIONS.with(|cell| cell.borrow().get(&uri_owned).cloned());
        let col = if let Some(c) = existing {
            c
        } else {
            let Ok(url) = UriRef::parse_absolute(&uri_owned) else {
                return FERRO_INVALID_ARGUMENT;
            };
            let new_col = Rc::new(DynamicFontCollection { base: FontCollectionBase::new(), key: url });
            FONT_COLLECTIONS.with(|cell| {
                cell.borrow_mut().insert(uri_owned, new_col.clone());
            });
            FontManager::current().add_font_collection(new_col.clone());
            new_col
        };
        let mut cursor = std::io::Cursor::new(data);
        if FontCollectionBase::try_add_glyph_typeface_from_stream(&*col, &mut cursor).is_some() {
            FERRO_OK
        } else {
            FERRO_INVALID_ARGUMENT
        }
    }))
    .unwrap_or(FERRO_INVALID_ARGUMENT)
}

fn apply_brush(obj: &Ref<ferroui_base::FerroObject>, prop_slot: i32, brush: Option<Rc<dyn IBrush>>) -> FerroStatus {
    match prop_slot {
        FERRO_BRUSH_BACKGROUND => {
            if let Some(b) = obj.cast::<Border>() {
                b.set_background(brush);
                return FERRO_OK;
            }
            if let Some(p) = obj.cast::<Panel>() {
                p.set_background(brush);
                return FERRO_OK;
            }
            if let Some(tb) = obj.cast::<TextBlock>() {
                tb.set_background(brush);
                return FERRO_OK;
            }
            if let Some(tc) = obj.cast::<TemplatedControl>() {
                tc.set_background(brush);
                return FERRO_OK;
            }
            if let Some(te) = obj.cast::<TextElement>() {
                te.set_background(brush);
                return FERRO_OK;
            }
            FERRO_TYPE_MISMATCH
        }
        FERRO_BRUSH_FOREGROUND => {
            if let Some(tb) = obj.cast::<TextBlock>() {
                tb.set_foreground(brush);
                return FERRO_OK;
            }
            if let Some(te) = obj.cast::<TextElement>() {
                te.set_foreground(brush);
                return FERRO_OK;
            }
            if let Some(tc) = obj.cast::<TemplatedControl>() {
                tc.set_foreground(brush);
                return FERRO_OK;
            }
            if let Some(c) = obj.cast::<Control>() {
                TextElement::set_foreground_on(&c, brush);
                return FERRO_OK;
            }
            FERRO_TYPE_MISMATCH
        }
        FERRO_BRUSH_BORDER => {
            if let Some(b) = obj.cast::<Border>() {
                b.set_border_brush(brush);
                return FERRO_OK;
            }
            if let Some(tc) = obj.cast::<TemplatedControl>() {
                tc.set_border_brush(brush);
                return FERRO_OK;
            }
            FERRO_TYPE_MISMATCH
        }
        FERRO_BRUSH_STROKE => {
            if let Some(sh) = obj.cast::<Shape>() {
                sh.set_stroke(brush);
                return FERRO_OK;
            }
            FERRO_TYPE_MISMATCH
        }
        FERRO_BRUSH_FILL => {
            if let Some(sh) = obj.cast::<Shape>() {
                sh.set_fill(brush);
                return FERRO_OK;
            }
            FERRO_TYPE_MISMATCH
        }
        _ => FERRO_INVALID_ARGUMENT,
    }
}

/// Fast solid brush setter using a thread-local `IBrush` cache (zero string formatting/parsing).
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_solid_brush(
    handle: FerroHandle,
    prop_slot: i32,
    argb: u32,
    is_null: bool,
) -> FerroStatus {
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let brush = if is_null { None } else { Some(cached_solid_brush(argb)) };
    apply_brush(&obj, prop_slot, brush)
}

/// Sets a `LinearGradientBrush` directly on `handle`'s brush property (`FERRO_BRUSH_*`).
/// UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_linear_gradient(
    handle: FerroHandle,
    prop_slot: i32,
    sx: f64,
    sy: f64,
    start_abs: bool,
    ex: f64,
    ey: f64,
    end_abs: bool,
    spread_method: i32,
    offsets: *const f64,
    argb_colors: *const u32,
    stop_count: i32,
) -> FerroStatus {
    if !sx.is_finite() || !sy.is_finite() || !ex.is_finite() || !ey.is_finite() {
        return FERRO_INVALID_ARGUMENT;
    }
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    if !(0..=4096).contains(&stop_count) || (stop_count > 0 && (offsets.is_null() || argb_colors.is_null())) {
        return FERRO_INVALID_ARGUMENT;
    }
    let sp = RelativePoint::new(
        sx,
        sy,
        if start_abs { RelativeUnit::Absolute } else { RelativeUnit::Relative },
    );
    let ep = RelativePoint::new(
        ex,
        ey,
        if end_abs { RelativeUnit::Absolute } else { RelativeUnit::Relative },
    );
    let spread = match spread_method {
        1 => GradientSpreadMethod::Reflect,
        2 => GradientSpreadMethod::Repeat,
        _ => GradientSpreadMethod::Pad,
    };
    let n = stop_count as usize;
    let mut stops = Vec::with_capacity(n);
    if n > 0 {
        let off_s = unsafe { std::slice::from_raw_parts(offsets, n) };
        let col_s = unsafe { std::slice::from_raw_parts(argb_colors, n) };
        for i in 0..n {
            let off = if off_s[i].is_finite() { off_s[i] } else { 0.0 };
            stops.push(ImmutableGradientStop::new(off, Color::from_uint32(col_s[i])));
        }
    }
    let lgb = ImmutableLinearGradientBrush::new(&stops, 1.0, None, None, spread, Some(sp), Some(ep), None);
    let brush: Rc<dyn IBrush> = Rc::new(lgb);
    apply_brush(&obj, prop_slot, Some(brush))
}

/// Fast `Thickness` setter (`Margin`, `Padding`, `BorderThickness`) with zero string allocation.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_thickness(
    handle: FerroHandle,
    prop_slot: i32,
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
) -> FerroStatus {
    if !left.is_finite() || !top.is_finite() || !right.is_finite() || !bottom.is_finite() {
        return FERRO_INVALID_ARGUMENT;
    }
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let t = Thickness::new(left, top, right, bottom);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match prop_slot {
        FERRO_THICKNESS_MARGIN => {
            if let Some(lay) = obj.cast::<Layoutable>() {
                lay.set_margin(t);
                return FERRO_OK;
            }
            FERRO_TYPE_MISMATCH
        }
        FERRO_THICKNESS_PADDING => {
            if let Some(dec) = obj.cast::<Decorator>() {
                dec.set_padding(t);
                return FERRO_OK;
            }
            if let Some(tc) = obj.cast::<TemplatedControl>() {
                tc.set_padding(t);
                return FERRO_OK;
            }
            if let Some(tb) = obj.cast::<TextBlock>() {
                tb.set_padding(t);
                return FERRO_OK;
            }
            FERRO_TYPE_MISMATCH
        }
        FERRO_THICKNESS_BORDER => {
            if let Some(b) = obj.cast::<Border>() {
                b.set_border_thickness(t);
                return FERRO_OK;
            }
            if let Some(tc) = obj.cast::<TemplatedControl>() {
                tc.set_border_thickness(t);
                return FERRO_OK;
            }
            FERRO_TYPE_MISMATCH
        }
        _ => FERRO_INVALID_ARGUMENT,
    }))
    .unwrap_or(FERRO_INVALID_ARGUMENT)
}

/// Fast `CornerRadius` setter on `Border` or `TemplatedControl`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_corner_radius(
    handle: FerroHandle,
    tl: f64,
    tr: f64,
    br: f64,
    bl: f64,
) -> FerroStatus {
    if !tl.is_finite() || !tr.is_finite() || !br.is_finite() || !bl.is_finite() || tl < 0.0 || tr < 0.0 || br < 0.0 || bl < 0.0 {
        return FERRO_INVALID_ARGUMENT;
    }
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let cr = CornerRadius::new(tl, tr, br, bl);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if let Some(b) = obj.cast::<Border>() {
            b.set_corner_radius(cr);
            return FERRO_OK;
        }
        if let Some(tc) = obj.cast::<TemplatedControl>() {
            tc.set_corner_radius(cr);
            return FERRO_OK;
        }
        FERRO_TYPE_MISMATCH
    }))
    .unwrap_or(FERRO_INVALID_ARGUMENT)
}

/// Fast `BoxShadows` setter on `Border`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_box_shadow(
    handle: FerroHandle,
    offset_x: f64,
    offset_y: f64,
    blur: f64,
    spread: f64,
    argb: u32,
    is_inset: bool,
) -> FerroStatus {
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(b) = obj.cast::<Border>() else {
        return FERRO_TYPE_MISMATCH;
    };
    b.set_box_shadow(BoxShadows::new(BoxShadow {
        offset_x,
        offset_y,
        blur,
        spread,
        color: Color::from_uint32(argb),
        is_inset,
    }));
    FERRO_OK
}

/// Fast in-place compositor `RenderTransform` setter (`Rotate` -> `Scale` -> `Translate`).
/// Reuses cached native transform instances per visual AND skips unchanged components so
/// per-frame animations only invalidate properties that actually changed! UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_transform(
    handle: FerroHandle,
    tx: f64,
    ty: f64,
    angle_deg: f64,
    sx: f64,
    sy: f64,
) -> FerroStatus {
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(vis) = obj.cast::<Visual>() else {
        return FERRO_TYPE_MISMATCH;
    };
    // Clone handles and compute change flags inside TRANSFORM_CACHE, then DROP the RefCell
    // borrow BEFORE calling any FerroUI setters (prevents re-entrant BorrowMutError!).
    let (new_group, rotate, scale, translate, ch_angle, ch_sx, ch_sy, ch_tx, ch_ty) = TRANSFORM_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        if let Some(entry) = map.get_mut(&handle) {
            let ch_angle = entry.last_angle.to_bits() != angle_deg.to_bits();
            let ch_sx = entry.last_sx.to_bits() != sx.to_bits();
            let ch_sy = entry.last_sy.to_bits() != sy.to_bits();
            let ch_tx = entry.last_tx.to_bits() != tx.to_bits();
            let ch_ty = entry.last_ty.to_bits() != ty.to_bits();
            if ch_angle {
                entry.last_angle = angle_deg;
            }
            if ch_sx {
                entry.last_sx = sx;
            }
            if ch_sy {
                entry.last_sy = sy;
            }
            if ch_tx {
                entry.last_tx = tx;
            }
            if ch_ty {
                entry.last_ty = ty;
            }
            (
                None,
                entry.rotate.clone(),
                entry.scale.clone(),
                entry.translate.clone(),
                ch_angle,
                ch_sx,
                ch_sy,
                ch_tx,
                ch_ty,
            )
        } else {
            let rotate = RotateTransform::new();
            let scale = ScaleTransform::new();
            let translate = TranslateTransform::new();
            let group = TransformGroup::new();
            group.set_children(Transforms::from_items([
                rotate.clone().upcast::<Transform>(),
                scale.clone().upcast::<Transform>(),
                translate.clone().upcast::<Transform>(),
            ]));
            let ch_angle = angle_deg.to_bits() != 0.0f64.to_bits();
            let ch_sx = sx.to_bits() != 1.0f64.to_bits();
            let ch_sy = sy.to_bits() != 1.0f64.to_bits();
            let ch_tx = tx.to_bits() != 0.0f64.to_bits();
            let ch_ty = ty.to_bits() != 0.0f64.to_bits();
            map.insert(
                handle,
                CachedTransform {
                    rotate: rotate.clone(),
                    scale: scale.clone(),
                    translate: translate.clone(),
                    _group: group.clone(),
                    last_tx: tx,
                    last_ty: ty,
                    last_angle: angle_deg,
                    last_sx: sx,
                    last_sy: sy,
                },
            );
            (Some(group), rotate, scale, translate, ch_angle, ch_sx, ch_sy, ch_tx, ch_ty)
        }
    });

    if ch_angle {
        rotate.set_angle(angle_deg);
    }
    if ch_sx {
        scale.set_scale_x(sx);
    }
    if ch_sy {
        scale.set_scale_y(sy);
    }
    if ch_tx {
        translate.set_x(tx);
    }
    if ch_ty {
        translate.set_y(ty);
    }
    if let Some(group) = new_group {
        vis.set_render_transform(Some((&group).into()));
    }
    FERRO_OK
}

/// Clears a cached transform entry when a visual is released. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_release_transform_cache(handle: FerroHandle) {
    TRANSFORM_CACHE.with(|cache| {
        cache.borrow_mut().remove(&handle);
    });
}

/// Parses and sets `RowDefinitions` (`is_rows=true`) or `ColumnDefinitions` (`is_rows=false`)
/// on a native `Grid`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_grid_set_defs(
    handle: FerroHandle,
    is_rows: bool,
    spec_utf8: *const c_char,
    len: i64,
) -> FerroStatus {
    let Some(spec) = (unsafe { slice_from_c_str(spec_utf8, len) }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(grid) = obj.cast::<Grid>() else {
        return FERRO_TYPE_MISMATCH;
    };
    if is_rows {
        match RowDefinitions::parse(spec) {
            Ok(defs) => {
                grid.set_row_definitions(defs);
                FERRO_OK
            }
            Err(_) => FERRO_INVALID_ARGUMENT,
        }
    } else {
        match ColumnDefinitions::parse(spec) {
            Ok(defs) => {
                grid.set_column_definitions(defs);
                FERRO_OK
            }
            Err(_) => FERRO_INVALID_ARGUMENT,
        }
    }
}

/// Sets `Grid.Row`, `Grid.Column`, `Grid.RowSpan`, `Grid.ColumnSpan` attached properties.
/// Pass negative values to skip updating a field. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_grid_set_cell(
    child: FerroHandle,
    row: i32,
    col: i32,
    row_span: i32,
    col_span: i32,
) -> FerroStatus {
    let Some(obj) = object_of(child) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(ctrl) = obj.cast::<Control>() else {
        return FERRO_TYPE_MISMATCH;
    };
    if row >= 0 {
        Grid::set_row(&ctrl, row);
    }
    if col >= 0 {
        Grid::set_column(&ctrl, col);
    }
    if row_span > 0 {
        Grid::set_row_span(&ctrl, row_span);
    }
    if col_span > 0 {
        Grid::set_column_span(&ctrl, col_span);
    }
    FERRO_OK
}

/// Sets `Canvas.Left` and `Canvas.Top` (pass `NaN` to skip). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_canvas_set_pos(child: FerroHandle, left: f64, top: f64) -> FerroStatus {
    let Some(obj) = object_of(child) else {
        return FERRO_BAD_HANDLE;
    };
    if !left.is_nan() {
        Canvas::set_left(&obj, left);
    }
    if !top.is_nan() {
        Canvas::set_top(&obj, top);
    }
    FERRO_OK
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

/// Clears all children of a native `Panel`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_panel_clear(parent: FerroHandle) -> FerroStatus {
    let Some(pobj) = object_of(parent) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(panel) = pobj.cast::<Panel>() else {
        return FERRO_TYPE_MISMATCH;
    };
    panel.children().clear();
    FERRO_OK
}

/// Sets `TextTrimming` (`0=None`, `1=CharacterEllipsis`, `2=WordEllipsis`) on a `TextBlock`.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_text_trimming(handle: FerroHandle, mode: i32) -> FerroStatus {
    let Some(obj) = object_of(handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(tb) = obj.cast::<TextBlock>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let trimming = match mode {
        1 => <dyn TextTrimming>::character_ellipsis(),
        2 => <dyn TextTrimming>::word_ellipsis(),
        _ => <dyn TextTrimming>::none(),
    };
    tb.set_text_trimming(trimming);
    FERRO_OK
}

/// Creates a native FerroUI `WriteableBitmap` from raw RGBA8888 pixels and returns a bitmap ID
/// usable with `ferro_avalonia_image_set_bitmap`. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_bitmap_create_rgba(
    width: i32,
    height: i32,
    stride: i32,
    rgba: *const u8,
    len: i64,
    is_opaque: bool,
) -> u64 {
    if width <= 0 || height <= 0 || stride <= 0 || rgba.is_null() || len <= 0 {
        return 0;
    }
    let Some(row_bytes) = (width as usize).checked_mul(4) else {
        return 0;
    };
    let src_stride = stride as usize;
    if src_stride < row_bytes {
        return 0;
    }
    let Some(required) = (height as usize)
        .checked_sub(1)
        .and_then(|h1| h1.checked_mul(src_stride))
        .and_then(|off| off.checked_add(row_bytes))
    else {
        return 0;
    };
    let len_u = len as usize;
    if len_u < required || len_u > isize::MAX as usize {
        return 0;
    }
    use ferroui_base::LocatorExtensions;
    if ferroui_base::FerroLocator::current()
        .get_service::<dyn ferroui_base::platform::IPlatformRenderInterface>()
        .is_none()
    {
        return 0;
    }
    let src = unsafe { std::slice::from_raw_parts(rgba, len_u) };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let bitmap = WriteableBitmap::new(
            PixelSize::new(width, height),
            Vector::new(96.0, 96.0),
            Some(PixelFormat::RGBA8888),
            Some(if is_opaque { AlphaFormat::Opaque } else { AlphaFormat::Unpremul }),
        );
        let locked = bitmap.lock();
        let dst_stride = locked.row_bytes().max(0) as usize;
        locked.with_data(&mut |dst| {
            for y in 0..(height as usize) {
                let s0 = y * src_stride;
                let d0 = y * dst_stride;
                if s0 + row_bytes <= src.len() && d0 + row_bytes <= dst.len() {
                    dst[d0..d0 + row_bytes].copy_from_slice(&src[s0..s0 + row_bytes]);
                }
            }
        });
        locked.dispose();
        let img: Rc<dyn IImage> = Rc::new(bitmap);
        let id = NEXT_BITMAP_ID.with(|c| {
            let v = c.get();
            c.set(v + 1);
            v
        });
        BITMAP_TABLE.with(|t| t.borrow_mut().insert(id, img));
        id
    }))
    .unwrap_or(0)
}

/// Releases a native bitmap created by `ferro_avalonia_bitmap_create_rgba`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_bitmap_release(bitmap_id: u64) {
    if bitmap_id != 0 {
        BITMAP_TABLE.with(|t| {
            t.borrow_mut().remove(&bitmap_id);
        });
    }
}

/// Assigns a native bitmap ID (`0` to clear) to a native `Image` control's `Source`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_image_set_bitmap(image: FerroHandle, bitmap_id: u64) -> FerroStatus {
    let Some(obj) = object_of(image) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(img) = obj.cast::<Image>() else {
        return FERRO_TYPE_MISMATCH;
    };
    if bitmap_id == 0 {
        img.set_source(None);
        return FERRO_OK;
    }
    let found = BITMAP_TABLE.with(|t| t.borrow().get(&bitmap_id).cloned());
    let Some(bmp) = found else {
        return FERRO_BAD_HANDLE;
    };
    img.set_source(Some(bmp));
    FERRO_OK
}

/// Sets a `TextBlock`'s `Inlines` collection from an array of native `Run`/`Inline` handles.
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
    let Some(tb) = obj.cast::<TextBlock>() else {
        return FERRO_TYPE_MISMATCH;
    };
    if count == 0 {
        tb.set_inlines(None);
        return FERRO_OK;
    }
    let handles = unsafe { std::slice::from_raw_parts(inline_handles, count as usize) };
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
    tb.set_inlines(Some(inlines));
    FERRO_OK
}

/// Parses SVG path geometry data and assigns it to a native `Path` shape. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_path_set_data(
    path_handle: FerroHandle,
    svg_utf8: *const c_char,
    len: i64,
    stroke_line_cap: i32,
) -> FerroStatus {
    let Some(obj) = object_of(path_handle) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(p) = obj.cast::<FerroPath>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let Some(svg) = (unsafe { slice_from_c_str(svg_utf8, len) }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    match Geometry::parse(svg) {
        Ok(geo) => {
            p.set_data(geo);
            if stroke_line_cap >= 0 {
                if let Some(sh) = obj.cast::<Shape>() {
                    sh.set_stroke_line_cap(match stroke_line_cap {
                        1 => PenLineCap::Round,
                        2 => PenLineCap::Square,
                        _ => PenLineCap::Flat,
                    });
                }
            }
            FERRO_OK
        }
        Err(_) => FERRO_INVALID_ARGUMENT,
    }
}

/// Sets `ScrollViewer.Offset` directly. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_scroll_set_offset(scroller: FerroHandle, x: f64, y: f64) -> FerroStatus {
    let Some(obj) = object_of(scroller) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(sv) = obj.cast::<ScrollViewer>() else {
        return FERRO_TYPE_MISMATCH;
    };
    sv.set_offset(Vector::new(x, y));
    FERRO_OK
}

/// Calls `ScrollViewer::scroll_to_end()`. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_scroll_to_end(scroller: FerroHandle) -> FerroStatus {
    let Some(obj) = object_of(scroller) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(sv) = obj.cast::<ScrollViewer>() else {
        return FERRO_TYPE_MISMATCH;
    };
    sv.scroll_to_end();
    FERRO_OK
}

/// Subscribes to `ScrollViewer::scroll_changed` with a callback receiving offset/extent/viewport deltas.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_scroll_on_changed(
    scroller: FerroHandle,
    callback: FerroScrollChangedFn,
    token: i64,
) -> FerroStatus {
    let Some(cb) = callback else {
        return FERRO_NULL_POINTER;
    };
    let Some(obj) = object_of(scroller) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(sv) = obj.cast::<ScrollViewer>() else {
        return FERRO_TYPE_MISMATCH;
    };
    let _ = sv.scroll_changed(move |_, e| {
        let od = e.offset_delta();
        let ed = e.extent_delta();
        let vd = e.viewport_delta();
        unsafe { cb(token, od.x, od.y, ed.x, ed.y, vd.x, vd.y) };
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

/// Shows a window directly in headless or non-loop mode (`Window::show` + dispatcher jobs).
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_window_show(window: FerroHandle) -> FerroStatus {
    let Some(obj) = object_of(window) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(win) = obj.cast::<Window>() else {
        return FERRO_TYPE_MISMATCH;
    };
    WindowBaseImpl::show(&*win);
    Dispatcher::ui_thread().run_jobs(None);
    FERRO_OK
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
