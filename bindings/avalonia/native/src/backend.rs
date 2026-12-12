//! Multi-backend windowing & rendering router, zero-copy shared-memory headless
//! framebuffer capture, layout/bounds inspection, and input simulation for
//! `FerroUI.Avalonia`.

use ferroui_base::layout::Layoutable;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{Rect, Size, Visual};
use ferroui_capi::{
    ferro_init, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE,
    FERRO_NOT_SUPPORTED, FERRO_NULL_POINTER, FERRO_OK, FERRO_TYPE_MISMATCH,
};
use ferroui_controls::{AppBuilder, Application, Window, WindowBaseImpl};
use std::cell::{Cell, RefCell};
use std::ffi::c_char;
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};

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
pub const FERRO_CAP_THEME_FLUENT: u64 = 1 << 16;
pub const FERRO_CAP_THEME_SIMPLE: u64 = 1 << 17;
pub const FERRO_CAP_THEME_WINUI: u64 = 1 << 18;
pub const FERRO_CAP_THEME_MATERIAL: u64 = 1 << 19;
pub const FERRO_CAP_THEME_MACOS: u64 = 1 << 20;
pub const FERRO_CAP_FONTS_INTER: u64 = 1 << 21;
pub const FERRO_CAP_COLOR_PICKER: u64 = 1 << 22;
pub const FERRO_CAP_PNG_CAPTURE: u64 = 1 << 23;
pub const FERRO_CAP_RUNTIME_MARKUP: u64 = 1 << 24;

static ACTIVE_WINDOWING: AtomicI32 = AtomicI32::new(FERRO_WINDOWING_AUTO);
static ACTIVE_RENDERER: AtomicI32 = AtomicI32::new(FERRO_RENDERER_AUTO);
static ACTIVE_THEME: AtomicI32 = AtomicI32::new(FERRO_THEME_NONE);
static FRAME_GEN: AtomicU64 = AtomicU64::new(0);

/// Zero-copy shared-memory framebuffer descriptor returned to .NET 11.
/// `data` points to `len` BGRA8888 bytes owned by the library and remains valid
/// until the next capture call on the UI thread.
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
    static LAST_DIMS: Cell<(u32, u32, u32)> = const { Cell::new((0, 0, 0)) };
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
        caps |= FERRO_CAP_SKIA;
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
    #[cfg(all(feature = "ferroui-quartz", target_os = "macos"))]
    {
        caps |= FERRO_CAP_QUARTZ;
    }
    #[cfg(all(feature = "ferroui-direct2d", windows))]
    {
        caps |= FERRO_CAP_DIRECT2D;
    }
    #[cfg(all(target_os = "linux", any(feature = "desktop", feature = "ferroui-x11")))]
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
    #[cfg(all(windows, any(feature = "desktop", feature = "ferroui-win32")))]
    {
        caps |= FERRO_CAP_WIN32;
    }
    #[cfg(all(target_os = "macos", any(feature = "desktop", feature = "ferroui-native")))]
    {
        caps |= FERRO_CAP_MACOS_NATIVE;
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

/// Returns the active windowing backend ID (`FERRO_WINDOWING_*`). Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_active_windowing() -> i32 {
    ACTIVE_WINDOWING.load(Ordering::Relaxed)
}

/// Returns the active rendering backend ID (`FERRO_RENDERER_*`). Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_active_renderer() -> i32 {
    ACTIVE_RENDERER.load(Ordering::Relaxed)
}

/// Returns the active theme ID (`FERRO_THEME_*`). Never fails. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_active_theme() -> i32 {
    ACTIVE_THEME.load(Ordering::Relaxed)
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
    let _ = (app, theme);
}

/// Switches the active native FerroUI theme at runtime (`FERRO_THEME_*`). UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_set_theme(theme: i32) -> FerroStatus {
    let Some(app) = Application::current() else {
        return FERRO_INVALID_STATE;
    };
    app.styles().clear();
    attach_theme(&app, theme);
    FERRO_OK
}

/// Initializes FerroUI with explicit windowing backend, rendering backend, and theme
/// without entering a blocking OS event loop (for headless rendering, .NET-driven loops,
/// or immediate ControlCatalog execution). Idempotent once initialized. UI thread only.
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

    // Select windowing backend
    let chosen_win = match windowing {
        FERRO_WINDOWING_AUTO => {
            #[cfg(feature = "headless")]
            {
                FERRO_WINDOWING_HEADLESS
            }
            #[cfg(not(feature = "headless"))]
            {
                FERRO_WINDOWING_X11
            }
        }
        other => other,
    };

    match chosen_win {
        FERRO_WINDOWING_HEADLESS => {
            #[cfg(feature = "headless")]
            {
                use ferroui_headless::{FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions};
                let use_stub = renderer == FERRO_RENDERER_HEADLESS_STUB;
                let opts = FerroHeadlessPlatformOptions {
                    use_headless_drawing: use_stub,
                    ..FerroHeadlessPlatformOptions::default()
                };
                builder = builder.use_headless(opts);
                ACTIVE_WINDOWING.store(FERRO_WINDOWING_HEADLESS, Ordering::Relaxed);
            }
            #[cfg(not(feature = "headless"))]
            return FERRO_NOT_SUPPORTED;
        }
        #[cfg(all(target_os = "linux", feature = "wayland"))]
        FERRO_WINDOWING_WAYLAND => {
            use ferroui_wayland::FerroWaylandPlatformExtensions;
            builder = builder.use_wayland_with_fallback();
            ACTIVE_WINDOWING.store(FERRO_WINDOWING_WAYLAND, Ordering::Relaxed);
        }
        #[cfg(all(target_os = "linux", feature = "desktop"))]
        FERRO_WINDOWING_X11 => {
            use ferroui_desktop::AppBuilderDesktopExtensions;
            builder = builder.use_platform_detect();
            ACTIVE_WINDOWING.store(FERRO_WINDOWING_X11, Ordering::Relaxed);
        }
        _ => {
            #[cfg(feature = "headless")]
            {
                use ferroui_headless::{FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions};
                builder = builder.use_headless(FerroHeadlessPlatformOptions {
                    use_headless_drawing: renderer == FERRO_RENDERER_HEADLESS_STUB,
                    ..FerroHeadlessPlatformOptions::default()
                });
                ACTIVE_WINDOWING.store(FERRO_WINDOWING_HEADLESS, Ordering::Relaxed);
            }
            #[cfg(not(feature = "headless"))]
            return FERRO_NOT_SUPPORTED;
        }
    }

    // Select rendering backend
    let chosen_ren = match renderer {
        FERRO_RENDERER_AUTO => {
            #[cfg(feature = "skia")]
            {
                FERRO_RENDERER_SKIA
            }
            #[cfg(all(not(feature = "skia"), feature = "vello"))]
            {
                FERRO_RENDERER_VELLO_CPU
            }
            #[cfg(all(not(feature = "skia"), not(feature = "vello")))]
            {
                FERRO_RENDERER_HEADLESS_STUB
            }
        }
        other => other,
    };

    match chosen_ren {
        FERRO_RENDERER_SKIA => {
            #[cfg(feature = "skia")]
            {
                use ferroui_skia::SkiaApplicationExtensions;
                builder = builder.use_skia();
                ACTIVE_RENDERER.store(FERRO_RENDERER_SKIA, Ordering::Relaxed);
            }
            #[cfg(all(not(feature = "skia"), feature = "vello"))]
            {
                use ferroui_vello::VelloApplicationExtensions;
                builder = builder.use_vello();
                ACTIVE_RENDERER.store(FERRO_RENDERER_VELLO_CPU, Ordering::Relaxed);
            }
            #[cfg(all(not(feature = "skia"), not(feature = "vello")))]
            return FERRO_NOT_SUPPORTED;
        }
        FERRO_RENDERER_VELLO_CPU | FERRO_RENDERER_VELLO_HYBRID | FERRO_RENDERER_VELLO_GPU => {
            #[cfg(feature = "vello")]
            {
                use ferroui_vello::VelloApplicationExtensions;
                builder = builder.use_vello();
                ACTIVE_RENDERER.store(chosen_ren, Ordering::Relaxed);
            }
            #[cfg(not(feature = "vello"))]
            return FERRO_NOT_SUPPORTED;
        }
        FERRO_RENDERER_PROGPU => {
            #[cfg(feature = "progpu")]
            {
                use ferroui_progpu::ProGpuApplicationExtensions;
                builder = builder.use_progpu();
                ACTIVE_RENDERER.store(FERRO_RENDERER_PROGPU, Ordering::Relaxed);
            }
            #[cfg(not(feature = "progpu"))]
            return FERRO_NOT_SUPPORTED;
        }
        FERRO_RENDERER_PROGPU_RUST => {
            #[cfg(feature = "progpu-rust")]
            {
                use ferroui_progpu_rust::ProGpuRustApplicationExtensions;
                builder = builder.use_progpu_rust();
                ACTIVE_RENDERER.store(FERRO_RENDERER_PROGPU_RUST, Ordering::Relaxed);
            }
            #[cfg(not(feature = "progpu-rust"))]
            return FERRO_NOT_SUPPORTED;
        }
        FERRO_RENDERER_HEADLESS_STUB => {
            ACTIVE_RENDERER.store(FERRO_RENDERER_HEADLESS_STUB, Ordering::Relaxed);
        }
        _ => {
            #[cfg(feature = "vello")]
            {
                use ferroui_vello::VelloApplicationExtensions;
                builder = builder.use_vello();
                ACTIVE_RENDERER.store(FERRO_RENDERER_VELLO_CPU, Ordering::Relaxed);
            }
            #[cfg(all(not(feature = "vello"), feature = "skia"))]
            {
                use ferroui_skia::SkiaApplicationExtensions;
                builder = builder.use_skia();
                ACTIVE_RENDERER.store(FERRO_RENDERER_SKIA, Ordering::Relaxed);
            }
        }
    }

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
    if !(width > 0.0 && height > 0.0) {
        return FERRO_INVALID_ARGUMENT;
    }
    let Some(obj) = object_of(window) else {
        return FERRO_BAD_HANDLE;
    };
    let Some(lay) = obj.cast::<Layoutable>() else {
        return FERRO_TYPE_MISMATCH;
    };
    lay.measure(Size::new(width, height));
    lay.arrange(Rect::new(0.0, 0.0, width, height));
    Dispatcher::ui_thread().run_jobs(None);
    FERRO_OK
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

fn fnv1a_and_non_blank(bytes: &[u8]) -> (u64, u64) {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut non_blank: u64 = 0;
    for chunk in bytes.chunks_exact(4) {
        let px = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        if px != 0 {
            non_blank += 1;
        }
        hash ^= u64::from(px);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (non_blank, hash)
}

/// Renders a headless window using FerroUI's active rendering backend and populates `out`
/// with a direct pointer to the BGRA8888 pixel buffer (zero copy on the .NET side via
/// `ReadOnlySpan<byte>`). UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_window_render_capture(
    window: FerroHandle,
    out: *mut FerroAvaloniaFramebuffer,
) -> FerroStatus {
    if out.is_null() {
        return FERRO_NULL_POINTER;
    }
    #[cfg(not(feature = "headless"))]
    {
        let _ = window;
        return FERRO_NOT_SUPPORTED;
    }
    #[cfg(feature = "headless")]
    {
        use ferroui_controls::TopLevel;
        use ferroui_headless::HeadlessWindowExtensions;

        let Some(obj) = object_of(window) else {
            return FERRO_BAD_HANDLE;
        };
        let Some(top) = obj.cast::<TopLevel>() else {
            return FERRO_TYPE_MISMATCH;
        };
        Dispatcher::ui_thread().run_jobs(None);
        let Some(bitmap) = top.capture_rendered_frame() else {
            return FERRO_INVALID_STATE;
        };
        let locked = bitmap.lock();
        let size = locked.size();
        let stride = locked.row_bytes().max(0) as u32;
        let width = size.width.max(0) as u32;
        let height = size.height.max(0) as u32;
        let total = (stride as usize).saturating_mul(height as usize);
        let mut non_blank = 0u64;
        let mut checksum = 0u64;
        let mut ptr: *const u8 = std::ptr::null();

        LAST_PIXELS.with(|cell| {
            let mut dst = cell.borrow_mut();
            dst.resize(total, 0);
            locked.with_data(&mut |src| {
                let n = src.len().min(dst.len());
                dst[..n].copy_from_slice(&src[..n]);
            });
            let (nb, cs) = fnv1a_and_non_blank(&dst);
            non_blank = nb;
            checksum = cs;
            ptr = dst.as_ptr();
        });
        locked.dispose();
        LAST_DIMS.with(|d| d.set((width, height, stride)));

        let gen = FRAME_GEN.fetch_add(1, Ordering::Relaxed) + 1;
        unsafe {
            *out = FerroAvaloniaFramebuffer {
                width,
                height,
                stride,
                format: 1, // BGRA8888
                generation: gen,
                data: ptr,
                len: total,
                non_blank_pixels: non_blank,
                checksum,
            };
        }
        FERRO_OK
    }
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
        let bytes = if length < 0 {
            unsafe { std::ffi::CStr::from_ptr(path) }.to_bytes()
        } else {
            unsafe { std::slice::from_raw_parts(path.cast::<u8>(), length as usize) }
        };
        let Ok(path_str) = std::str::from_utf8(bytes) else {
            return FERRO_INVALID_ARGUMENT;
        };
        let (width, height, stride) = LAST_DIMS.with(|d| d.get());
        if width == 0 || height == 0 {
            return FERRO_INVALID_STATE;
        }
        let mut rgba = Vec::with_capacity((width as usize) * (height as usize) * 4);
        LAST_PIXELS.with(|cell| {
            let src = cell.borrow();
            for row in 0..(height as usize) {
                let row_start = row * (stride as usize);
                for col in 0..(width as usize) {
                    let i = row_start + col * 4;
                    if i + 4 <= src.len() {
                        // BGRA -> RGBA
                        rgba.push(src[i + 2]);
                        rgba.push(src[i + 1]);
                        rgba.push(src[i]);
                        rgba.push(src[i + 3]);
                    }
                }
            }
        });
        let Ok(file) = std::fs::File::create(path_str) else {
            return ferroui_capi::FERRO_ERROR;
        };
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let Ok(mut writer) = encoder.write_header() else {
            return ferroui_capi::FERRO_ERROR;
        };
        if writer.write_image_data(&rgba).is_err() {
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
        use ferroui_controls::TopLevel;
        use ferroui_headless::HeadlessWindowExtensions;

        let Some(obj) = object_of(window) else {
            return FERRO_BAD_HANDLE;
        };
        let Some(top) = obj.cast::<TopLevel>() else {
            return FERRO_TYPE_MISMATCH;
        };
        let pt = Point::new(x, y);
        let btn = match button {
            1 => MouseButton::Left,
            2 => MouseButton::Right,
            3 => MouseButton::Middle,
            _ => MouseButton::Left,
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
        use ferroui_controls::TopLevel;
        use ferroui_headless::HeadlessWindowExtensions;

        let Some(obj) = object_of(window) else {
            return FERRO_BAD_HANDLE;
        };
        let Some(top) = obj.cast::<TopLevel>() else {
            return FERRO_TYPE_MISMATCH;
        };
        let bytes = if length < 0 {
            unsafe { std::ffi::CStr::from_ptr(text) }.to_bytes()
        } else {
            unsafe { std::slice::from_raw_parts(text.cast::<u8>(), length as usize) }
        };
        let Ok(s) = std::str::from_utf8(bytes) else {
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
