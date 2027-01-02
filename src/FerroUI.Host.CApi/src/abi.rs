//! Stable C ABI (`#[repr(C)]`) definitions matching `include/ferroui_host.h` bit-for-bit.

#![allow(dead_code)]

use std::mem::{align_of, size_of};

pub const FERRO_HOST_ABI_VERSION: u32 = 1;
pub const FERRO_HOST_HANDLE_NULL: FerroHostHandle = 0;

pub const FERRO_HOST_EVENT_RING_MAGIC: u32 = 0x3145_4846; // 'FHE1' little-endian
pub const FERRO_HOST_EVENT_RING_VERSION: u32 = 1;
pub const FERRO_HOST_SCENE_RING_MAGIC: u32 = 0x3153_4846; // 'FHS1' little-endian
pub const FERRO_HOST_SCENE_RING_VERSION: u32 = 1;

/// Generational opaque handle (`0` = null).
/// Lower 32 bits = 1-based slot index; upper 32 bits = non-zero generation counter.
pub type FerroHostHandle = u64;

/// C ABI status code (`0` = OK, negative = error).
pub type FerroHostStatus = i32;

pub const FERRO_HOST_OK: FerroHostStatus = 0;
pub const FERRO_HOST_ERR_INVALID_HANDLE: FerroHostStatus = -1;
pub const FERRO_HOST_ERR_INVALID_ARG: FerroHostStatus = -2;
pub const FERRO_HOST_ERR_UNSUPPORTED: FerroHostStatus = -3;
pub const FERRO_HOST_ERR_BUFFER_TOO_SMALL: FerroHostStatus = -4;
pub const FERRO_HOST_ERR_BACKEND_ERROR: FerroHostStatus = -5;
pub const FERRO_HOST_ERR_PANIC_CAUGHT: FerroHostStatus = -6;
pub const FERRO_HOST_ERR_ABI_MISMATCH: FerroHostStatus = -7;

// Capability bitmask flags returned by `ferro_host_capabilities()`.
pub const FERRO_HOST_CAP_WIN_HEADLESS: u64 = 1 << 0;
pub const FERRO_HOST_CAP_WIN_X11: u64 = 1 << 1;
pub const FERRO_HOST_CAP_WIN_WAYLAND: u64 = 1 << 2;
pub const FERRO_HOST_CAP_WIN_WIN32: u64 = 1 << 3;
pub const FERRO_HOST_CAP_WIN_MACOS: u64 = 1 << 4;
pub const FERRO_HOST_CAP_WIN_VNC: u64 = 1 << 5;
pub const FERRO_HOST_CAP_REN_VELLO_CPU: u64 = 1 << 8;
pub const FERRO_HOST_CAP_REN_VELLO_HYBRID: u64 = 1 << 9;
pub const FERRO_HOST_CAP_REN_VELLO_GPU: u64 = 1 << 10;
pub const FERRO_HOST_CAP_REN_SKIA: u64 = 1 << 11;
pub const FERRO_HOST_CAP_REN_DIRECT2D: u64 = 1 << 12;
pub const FERRO_HOST_CAP_REN_QUARTZ: u64 = 1 << 13;
pub const FERRO_HOST_CAP_REN_PROGPU: u64 = 1 << 14;
pub const FERRO_HOST_CAP_REN_PROGPU_RUST: u64 = 1 << 15;
pub const FERRO_HOST_CAP_TEXT_HARFBUZZ: u64 = 1 << 16;
pub const FERRO_HOST_CAP_COMPOSITOR_RETAINED: u64 = 1 << 17;
pub const FERRO_HOST_CAP_WIN_LINUXFB: u64 = 1 << 18;
pub const FERRO_HOST_CAP_WIN_IOS: u64 = 1 << 19;
pub const FERRO_HOST_CAP_WIN_ANDROID: u64 = 1 << 20;
pub const FERRO_HOST_CAP_WIN_BROWSER: u64 = 1 << 21;
pub const FERRO_HOST_CAP_REN_SKIA_GRAPHITE: u64 = 1 << 22;
pub const FERRO_HOST_CAP_MOBILE_NATIVE: u64 = 1 << 23;
pub const FERRO_HOST_CAP_ASYNC_DIALOGS: u64 = 1 << 24;
pub const FERRO_HOST_CAP_DRAG_DROP: u64 = 1 << 25;
pub const FERRO_HOST_CAP_RAW_SURFACE_REBIND: u64 = 1 << 26;
pub const FERRO_HOST_CAP_BITMAP_UPDATE: u64 = 1 << 27;
pub const FERRO_HOST_CAP_DISPLAY_LISTS: u64 = 1 << 28;
pub const FERRO_HOST_CAP_INLINE_PATH_BATCH: u64 = 1 << 29;
pub const FERRO_HOST_CAP_SCROLL_BLIT: u64 = 1 << 30;
pub const FERRO_HOST_CAP_EXTERNAL_TEXTURES: u64 = 1 << 31;

// Window backend enum constants.
pub const FERRO_HOST_WIN_AUTO: u32 = 0;
pub const FERRO_HOST_WIN_HEADLESS: u32 = 1;
pub const FERRO_HOST_WIN_WIN32: u32 = 2;
pub const FERRO_HOST_WIN_MACOS: u32 = 3;
pub const FERRO_HOST_WIN_WAYLAND: u32 = 4;
pub const FERRO_HOST_WIN_X11: u32 = 5;
pub const FERRO_HOST_WIN_VNC: u32 = 6;
pub const FERRO_HOST_WIN_LINUXFB: u32 = 7;
pub const FERRO_HOST_WIN_IOS: u32 = 8;
pub const FERRO_HOST_WIN_ANDROID: u32 = 9;
pub const FERRO_HOST_WIN_BROWSER: u32 = 10;

// Render backend enum constants.
pub const FERRO_HOST_REN_AUTO: u32 = 0;
pub const FERRO_HOST_REN_VELLO_CPU: u32 = 1;
pub const FERRO_HOST_REN_VELLO_HYBRID: u32 = 2;
pub const FERRO_HOST_REN_VELLO_GPU: u32 = 3;
pub const FERRO_HOST_REN_SKIA: u32 = 4;
pub const FERRO_HOST_REN_DIRECT2D: u32 = 5;
pub const FERRO_HOST_REN_QUARTZ: u32 = 6;
pub const FERRO_HOST_REN_PROGPU: u32 = 7;
pub const FERRO_HOST_REN_PROGPU_RUST: u32 = 8;
pub const FERRO_HOST_REN_SOFTWARE_HEADLESS: u32 = 9;
pub const FERRO_HOST_REN_SKIA_GRAPHITE: u32 = 10;

// Window state enum constants.
pub const FERRO_HOST_WINDOW_STATE_NORMAL: u32 = 0;
pub const FERRO_HOST_WINDOW_STATE_MINIMIZED: u32 = 1;
pub const FERRO_HOST_WINDOW_STATE_MAXIMIZED: u32 = 2;
pub const FERRO_HOST_WINDOW_STATE_FULLSCREEN: u32 = 3;

// Window decorations enum constants.
pub const FERRO_HOST_DECORATIONS_NONE: u32 = 0;
pub const FERRO_HOST_DECORATIONS_BORDER_ONLY: u32 = 1;
pub const FERRO_HOST_DECORATIONS_FULL: u32 = 2;

// Window descriptor creation flags.
pub const FERRO_HOST_WINDOW_FLAG_RESIZABLE: u32 = 1 << 0;
pub const FERRO_HOST_WINDOW_FLAG_MINIMIZABLE: u32 = 1 << 1;
pub const FERRO_HOST_WINDOW_FLAG_MAXIMIZABLE: u32 = 1 << 2;
pub const FERRO_HOST_WINDOW_FLAG_VISIBLE: u32 = 1 << 3;
pub const FERRO_HOST_WINDOW_FLAG_TOPMOST: u32 = 1 << 4;
pub const FERRO_HOST_WINDOW_FLAG_SHOW_IN_TASKBAR: u32 = 1 << 5;
pub const FERRO_HOST_WINDOW_FLAG_EXTEND_CLIENT_AREA: u32 = 1 << 6;
pub const FERRO_HOST_WINDOW_FLAG_HAS_POSITION: u32 = 1 << 7;
pub const FERRO_HOST_WINDOW_FLAG_TRANSPARENT: u32 = 1 << 8;
pub const FERRO_HOST_WINDOW_FLAG_POPUP: u32 = 1 << 9;
pub const FERRO_HOST_WINDOW_FLAG_INPUT_TRANSPARENT: u32 = 1 << 10;
pub const FERRO_HOST_WINDOW_FLAG_NON_ACTIVATING: u32 = 1 << 11;

// Z-order modes for `window_set_z_order`.
pub const FERRO_HOST_ZORDER_FRONT_ACTIVATE: u32 = 0;
pub const FERRO_HOST_ZORDER_FRONT_NO_ACTIVATE: u32 = 1;
pub const FERRO_HOST_ZORDER_BACK: u32 = 2;

// Raw window handle kinds.
pub const FERRO_HOST_RAW_WIN_NONE: u32 = 0;
pub const FERRO_HOST_RAW_WIN_WIN32: u32 = 1;
pub const FERRO_HOST_RAW_WIN_APPKIT: u32 = 2;
pub const FERRO_HOST_RAW_WIN_UIKIT: u32 = 3;
pub const FERRO_HOST_RAW_WIN_WAYLAND: u32 = 4;
pub const FERRO_HOST_RAW_WIN_XLIB: u32 = 5;
pub const FERRO_HOST_RAW_WIN_XCB: u32 = 6;
pub const FERRO_HOST_RAW_WIN_ANDROID_NDK: u32 = 7;
pub const FERRO_HOST_RAW_WIN_WEB_CANVAS: u32 = 8;
pub const FERRO_HOST_RAW_WIN_DRM_GBM: u32 = 9;
pub const FERRO_HOST_RAW_WIN_METAL_LAYER: u32 = 10;
pub const FERRO_HOST_RAW_WIN_WEB_SELECTOR: u32 = 11;

// Raw display handle kinds.
pub const FERRO_HOST_RAW_DISP_NONE: u32 = 0;
pub const FERRO_HOST_RAW_DISP_WINDOWS: u32 = 1;
pub const FERRO_HOST_RAW_DISP_APPKIT: u32 = 2;
pub const FERRO_HOST_RAW_DISP_UIKIT: u32 = 3;
pub const FERRO_HOST_RAW_DISP_WAYLAND: u32 = 4;
pub const FERRO_HOST_RAW_DISP_XLIB: u32 = 5;
pub const FERRO_HOST_RAW_DISP_XCB: u32 = 6;
pub const FERRO_HOST_RAW_DISP_ANDROID: u32 = 7;
pub const FERRO_HOST_RAW_DISP_WEB: u32 = 8;
pub const FERRO_HOST_RAW_DISP_DRM: u32 = 9;

// Event kinds inside 'FHE1' ring.
pub const FERRO_HOST_EVT_NONE: u32 = 0;
pub const FERRO_HOST_EVT_RESIZED: u32 = 1;
pub const FERRO_HOST_EVT_MOVED: u32 = 2;
pub const FERRO_HOST_EVT_SCALE_FACTOR_CHANGED: u32 = 3;
pub const FERRO_HOST_EVT_FOCUSED: u32 = 4;
pub const FERRO_HOST_EVT_CLOSE_REQUESTED: u32 = 5;
pub const FERRO_HOST_EVT_REDRAW_REQUESTED: u32 = 6;
pub const FERRO_HOST_EVT_WINDOW_STATE_CHANGED: u32 = 7;
pub const FERRO_HOST_EVT_KEY: u32 = 8;
pub const FERRO_HOST_EVT_TEXT_INPUT: u32 = 9;
pub const FERRO_HOST_EVT_POINTER_MOVED: u32 = 10;
pub const FERRO_HOST_EVT_POINTER_BUTTON: u32 = 11;
pub const FERRO_HOST_EVT_POINTER_WHEEL: u32 = 12;
pub const FERRO_HOST_EVT_POINTER_ENTERED: u32 = 13;
pub const FERRO_HOST_EVT_POINTER_LEFT: u32 = 14;
pub const FERRO_HOST_EVT_IME: u32 = 15;
pub const FERRO_HOST_EVT_USER_EVENT: u32 = 16;
pub const FERRO_HOST_EVT_DESTROYED: u32 = 17;
pub const FERRO_HOST_EVT_RESUMED: u32 = 18;
pub const FERRO_HOST_EVT_EXITING: u32 = 19;
pub const FERRO_HOST_EVT_POINTER_CANCEL: u32 = 20;
pub const FERRO_HOST_EVT_TOUCH: u32 = 21;
pub const FERRO_HOST_EVT_PINCH_GESTURE: u32 = 22;
pub const FERRO_HOST_EVT_SUSPENDED: u32 = 23;
pub const FERRO_HOST_EVT_MEMORY_WARNING: u32 = 24;
pub const FERRO_HOST_EVT_THEME_CHANGED: u32 = 25;
pub const FERRO_HOST_EVT_INSETS_CHANGED: u32 = 26;
pub const FERRO_HOST_EVT_INPUT_PANE_CHANGED: u32 = 27;
pub const FERRO_HOST_EVT_BACK_REQUESTED: u32 = 28;
pub const FERRO_HOST_EVT_ASYNC_RESULT: u32 = 29;
pub const FERRO_HOST_EVT_DRAG_DROP: u32 = 30;

// IME sub-kinds.
pub const FERRO_HOST_IME_ENABLED: u32 = 0;
pub const FERRO_HOST_IME_PREEDIT: u32 = 1;
pub const FERRO_HOST_IME_COMMIT: u32 = 2;
pub const FERRO_HOST_IME_DISABLED: u32 = 3;

// Visual kinds.
pub const FERRO_HOST_VISUAL_CONTAINER: u32 = 0;
pub const FERRO_HOST_VISUAL_DRAW_LIST: u32 = 1;
pub const FERRO_HOST_VISUAL_SOLID_COLOR: u32 = 2;
pub const FERRO_HOST_VISUAL_LAYER: u32 = 3;

// 'FHS1' command opcodes.
pub const OP_VISUAL_CREATE: u8 = 0x01;
pub const OP_VISUAL_DESTROY: u8 = 0x02;
pub const OP_TARGET_SET_ROOT: u8 = 0x03;
pub const OP_VISUAL_CLEAR_CHILDREN: u8 = 0x04;
pub const OP_VISUAL_ADD_CHILD: u8 = 0x05;
pub const OP_VISUAL_REMOVE_CHILD: u8 = 0x06;
pub const OP_VISUAL_SET_BOUNDS: u8 = 0x07;
pub const OP_VISUAL_SET_TRANSFORM: u8 = 0x08;
pub const OP_VISUAL_SET_OPACITY: u8 = 0x09;
pub const OP_VISUAL_SET_VISIBLE: u8 = 0x0A;
pub const OP_VISUAL_SET_CLIP_RECT: u8 = 0x0B;
pub const OP_VISUAL_SET_SOLID_COLOR: u8 = 0x0C;
pub const OP_VISUAL_BEGIN_DRAW_LIST: u8 = 0x0D;
pub const OP_VISUAL_END_DRAW_LIST: u8 = 0x0E;
pub const OP_VISUAL_SET_TAG: u8 = 0x0F;
pub const OP_VISUAL_SET_HIT_TEST_VISIBLE: u8 = 0x10;
pub const OP_VISUAL_SET_BLUR_EFFECT: u8 = 0x11;
pub const OP_VISUAL_SET_DROP_SHADOW: u8 = 0x12;
pub const OP_TARGET_SET_CLEAR_COLOR: u8 = 0x13;
pub const OP_VISUAL_SET_CLIP_GEOMETRY: u8 = 0x14;
pub const OP_VISUAL_UPDATE_BATCH: u8 = 0x15;
pub const OP_VISUAL_SET_CHILDREN: u8 = 0x17;
pub const OP_VISUAL_SET_DISPLAY_LIST: u8 = 0x18;
pub const OP_VISUAL_SCROLL_OFFSET: u8 = 0x19;

// Bitmask flags for `OP_VISUAL_UPDATE_BATCH` (`0x15`).
pub const FERRO_HOST_UPDATE_BOUNDS: u32 = 1 << 0;
pub const FERRO_HOST_UPDATE_TRANSFORM: u32 = 1 << 1;
pub const FERRO_HOST_UPDATE_OPACITY: u32 = 1 << 2;
pub const FERRO_HOST_UPDATE_VISIBLE: u32 = 1 << 3;
pub const FERRO_HOST_UPDATE_CLIP_RECT: u32 = 1 << 4;
pub const FERRO_HOST_UPDATE_SOLID_COLOR: u32 = 1 << 5;
pub const FERRO_HOST_UPDATE_TAG: u32 = 1 << 6;
pub const FERRO_HOST_UPDATE_HIT_TEST_VISIBLE: u32 = 1 << 7;
pub const FERRO_HOST_UPDATE_CLIP_GEOMETRY: u32 = 1 << 8;
pub const FERRO_HOST_UPDATE_BLUR_EFFECT: u32 = 1 << 9;
pub const FERRO_HOST_UPDATE_DROP_SHADOW: u32 = 1 << 10;
pub const FERRO_HOST_UPDATE_DISPLAY_LIST: u32 = 1 << 11;

pub const OP_DRAW_CLEAR: u8 = 0x30;
pub const OP_DRAW_RECT: u8 = 0x31;
pub const OP_DRAW_ELLIPSE: u8 = 0x32;
pub const OP_DRAW_LINE: u8 = 0x33;
pub const OP_DRAW_GEOMETRY: u8 = 0x34;
pub const OP_DRAW_BITMAP: u8 = 0x35;
pub const OP_DRAW_TEXT_UTF8: u8 = 0x36;
pub const OP_DRAW_GLYPH_RUN: u8 = 0x37;
pub const OP_DRAW_LINEAR_GRADIENT_RECT: u8 = 0x38;
pub const OP_DRAW_UI_QUADS: u8 = 0x39;
pub const OP_DRAW_RADIAL_GRADIENT_RECT: u8 = 0x3A;
pub const OP_DRAW_GRADIENT_GEOMETRY: u8 = 0x3B;
pub const OP_DRAW_STROKE_GEOMETRY_EXT: u8 = 0x3C;
pub const OP_DRAW_ROUNDED_RECT_EXT: u8 = 0x3D;

pub const OP_PUSH_CLIP_RECT: u8 = 0x40;
pub const OP_PUSH_CLIP_GEOMETRY: u8 = 0x41;
pub const OP_PUSH_TRANSFORM: u8 = 0x42;
pub const OP_PUSH_OPACITY: u8 = 0x43;
pub const OP_PUSH_BLEND_MODE: u8 = 0x44;
pub const OP_POP: u8 = 0x45;
pub const OP_PUSH_OPACITY_MASK_GRADIENT: u8 = 0x46;
pub const OP_PUSH_OPACITY_MASK_BITMAP: u8 = 0x47;
pub const OP_DRAW_POSITIONED_GLYPHS: u8 = 0x5B;
pub const OP_DRAW_POLYLINE: u8 = 0x5C;
pub const OP_DRAW_PATH_INLINE: u8 = 0x5D;
pub const OP_DRAW_DISPLAY_LIST: u8 = 0x5E;

pub const OP_COMMIT_AND_RENDER: u8 = 0x70;

// Geometry path verbs.
pub const FERRO_HOST_VERB_MOVE_TO: u8 = 0;
pub const FERRO_HOST_VERB_LINE_TO: u8 = 1;
pub const FERRO_HOST_VERB_QUAD_TO: u8 = 2;
pub const FERRO_HOST_VERB_CUBIC_TO: u8 = 3;
pub const FERRO_HOST_VERB_ARC_TO: u8 = 4;
pub const FERRO_HOST_VERB_CLOSE: u8 = 5;

// Fill rules.
pub const FERRO_HOST_FILL_EVEN_ODD: u32 = 0;
pub const FERRO_HOST_FILL_NON_ZERO: u32 = 1;

// Geometry combine modes.
pub const FERRO_HOST_COMBINE_UNION: u32 = 0;
pub const FERRO_HOST_COMBINE_INTERSECT: u32 = 1;
pub const FERRO_HOST_COMBINE_XOR: u32 = 2;
pub const FERRO_HOST_COMBINE_EXCLUDE: u32 = 3;

// Compositor config flags.
pub const FERRO_HOST_COMPOSITOR_FLAG_DISABLE_DIRTY_RECTS: u32 = 1 << 0;
pub const FERRO_HOST_COMPOSITOR_FLAG_DISABLE_OCCLUSION: u32 = 1 << 1;
pub const FERRO_HOST_COMPOSITOR_FLAG_FORCE_FULL_REDRAW: u32 = 1 << 2;

// Animation properties.
pub const FERRO_HOST_ANIM_PROP_ALL: u32 = 0;
pub const FERRO_HOST_ANIM_PROP_X: u32 = 1;
pub const FERRO_HOST_ANIM_PROP_Y: u32 = 2;
pub const FERRO_HOST_ANIM_PROP_WIDTH: u32 = 3;
pub const FERRO_HOST_ANIM_PROP_HEIGHT: u32 = 4;
pub const FERRO_HOST_ANIM_PROP_OPACITY: u32 = 5;
pub const FERRO_HOST_ANIM_PROP_TRANSLATE_X: u32 = 6;
pub const FERRO_HOST_ANIM_PROP_TRANSLATE_Y: u32 = 7;
pub const FERRO_HOST_ANIM_PROP_SCALE_X: u32 = 8;
pub const FERRO_HOST_ANIM_PROP_SCALE_Y: u32 = 9;
pub const FERRO_HOST_ANIM_PROP_ROTATION_RAD: u32 = 10;

// Animation easing kinds.
pub const FERRO_HOST_EASING_LINEAR: u32 = 0;
pub const FERRO_HOST_EASING_EASE_IN_QUAD: u32 = 1;
pub const FERRO_HOST_EASING_EASE_OUT_QUAD: u32 = 2;
pub const FERRO_HOST_EASING_EASE_IN_OUT_QUAD: u32 = 3;
pub const FERRO_HOST_EASING_EASE_IN_CUBIC: u32 = 4;
pub const FERRO_HOST_EASING_EASE_OUT_CUBIC: u32 = 5;
pub const FERRO_HOST_EASING_EASE_IN_OUT_CUBIC: u32 = 6;
pub const FERRO_HOST_EASING_EASE_OUT_EXPO: u32 = 7;

/// Unpacks a `0xRRGGBBAA` packed RGBA8 color into a `ferroui_graphics_contracts::Color`.
#[inline]
pub const fn unpack_rgba8(rgba8: u32) -> ferroui_graphics_contracts::Color {
    let r = ((rgba8 >> 24) & 0xFF) as u8;
    let g = ((rgba8 >> 16) & 0xFF) as u8;
    let b = ((rgba8 >> 8) & 0xFF) as u8;
    let a = (rgba8 & 0xFF) as u8;
    ferroui_graphics_contracts::Color::from_argb(a, r, g, b)
}

/// Packs `(r, g, b, a)` into `0xRRGGBBAA`.
#[inline]
pub const fn pack_rgba8(r: u8, g: u8, b: u8, a: u8) -> u32 {
    ((r as u32) << 24) | ((g as u32) << 16) | ((b as u32) << 8) | (a as u32)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct FerroHostEventRingHeader {
    pub magic: u32,
    pub version: u32,
    pub event_count: u32,
    pub total_bytes: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct FerroHostEventRecord {
    pub kind: u32,
    pub flags: u32,
    pub window: FerroHostHandle,
    pub timestamp_ms: u64,
    pub u64_0: u64,
    pub u64_1: u64,
    pub f32_0: f32,
    pub f32_1: f32,
    pub f32_2: f32,
    pub f32_3: f32,
    pub i32_0: i32,
    pub i32_1: i32,
    pub text_len: u32,
    pub text_utf8: [u8; 28],
}

impl Default for FerroHostEventRecord {
    fn default() -> Self {
        Self {
            kind: FERRO_HOST_EVT_NONE,
            flags: 0,
            window: FERRO_HOST_HANDLE_NULL,
            timestamp_ms: 0,
            u64_0: 0,
            u64_1: 0,
            f32_0: 0.0,
            f32_1: 0.0,
            f32_2: 0.0,
            f32_3: 0.0,
            i32_0: 0,
            i32_1: 0,
            text_len: 0,
            text_utf8: [0u8; 28],
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct FerroHostSceneRingHeader {
    pub magic: u32,
    pub version: u32,
    pub op_count: u32,
    pub total_bytes: u32,
}

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct FerroHostWindowDesc {
    pub struct_size: u32,
    pub flags: u32,
    pub title_utf8: *const u8,
    pub title_len: u32,
    pub decorations: u32,
    pub width: f32,
    pub height: f32,
    pub min_width: f32,
    pub min_height: f32,
    pub max_width: f32,
    pub max_height: f32,
    pub x: i32,
    pub y: i32,
    pub initial_state: u32,
    pub _reserved: u32,
}

impl Default for FerroHostWindowDesc {
    fn default() -> Self {
        Self {
            struct_size: size_of::<Self>() as u32,
            flags: FERRO_HOST_WINDOW_FLAG_RESIZABLE
                | FERRO_HOST_WINDOW_FLAG_MINIMIZABLE
                | FERRO_HOST_WINDOW_FLAG_MAXIMIZABLE
                | FERRO_HOST_WINDOW_FLAG_VISIBLE
                | FERRO_HOST_WINDOW_FLAG_SHOW_IN_TASKBAR,
            title_utf8: std::ptr::null(),
            title_len: 0,
            decorations: FERRO_HOST_DECORATIONS_FULL,
            width: 800.0,
            height: 600.0,
            min_width: 0.0,
            min_height: 0.0,
            max_width: 0.0,
            max_height: 0.0,
            x: 0,
            y: 0,
            initial_state: FERRO_HOST_WINDOW_STATE_NORMAL,
            _reserved: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct FerroHostWindowMetrics {
    pub logical_width: f32,
    pub logical_height: f32,
    pub physical_width: u32,
    pub physical_height: u32,
    pub scale_factor: f32,
    pub desktop_scaling: f32,
    pub pos_x: i32,
    pub pos_y: i32,
    pub window_state: u32,
    pub flags: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct FerroHostRawHandles {
    pub window_kind: u32,
    pub display_kind: u32,
    pub window_ptr: u64,
    pub extra_ptr: u64,
    pub display_ptr: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct FerroHostScreenInfo {
    pub bounds_x: i32,
    pub bounds_y: i32,
    pub bounds_w: i32,
    pub bounds_h: i32,
    pub work_x: i32,
    pub work_y: i32,
    pub work_w: i32,
    pub work_h: i32,
    pub scaling: f32,
    pub is_primary: u32,
    pub orientation: u32,
    pub _pad: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct FerroHostRendererConfig {
    pub struct_size: u32,
    pub flags: u32,
    pub max_gpu_cache_bytes: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct FerroHostCompositorConfig {
    pub struct_size: u32,
    pub flags: u32,
    pub max_dirty_rects: u32,
    pub _reserved: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct FerroHostFrameStats {
    pub dirty_rect_count: u32,
    pub visuals_rendered: u32,
    pub visuals_culled: u32,
    pub draw_ops_executed: u32,
    pub frame_time_us: u64,
    pub active_animations: u32,
    pub full_redraw: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct FerroHostHitResult {
    pub visual_id: u32,
    pub _pad: u32,
    pub user_tag: u64,
    pub local_x: f32,
    pub local_y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct FerroHostRectF {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct FerroHostTextMetrics {
    pub width: f32,
    pub height: f32,
    pub ascent: f32,
    pub descent: f32,
    pub line_height: f32,
    pub line_count: u32,
}

// Insets flags.
pub const FERRO_HOST_INSETS_FLAG_EDGE_TO_EDGE: u32 = 1 << 0;
pub const FERRO_HOST_INSETS_FLAG_SYSTEM_BAR_VISIBLE: u32 = 1 << 1;
pub const FERRO_HOST_INSETS_FLAG_INPUT_PANE_OPEN: u32 = 1 << 2;

/// 48-byte safe-area, system-bar, and virtual-keyboard (IME) occlusion snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct FerroHostInsets {
    pub struct_size: u32,
    pub flags: u32,
    pub safe_left: f32,
    pub safe_top: f32,
    pub safe_right: f32,
    pub safe_bottom: f32,
    pub ime_x: f32,
    pub ime_y: f32,
    pub ime_width: f32,
    pub ime_height: f32,
    pub system_bar_rgba8: u32,
    pub _reserved: u32,
}

// Text input option flags.
pub const FERRO_HOST_TEXT_INPUT_FLAG_MULTILINE: u32 = 1 << 0;
pub const FERRO_HOST_TEXT_INPUT_FLAG_LOWERCASE: u32 = 1 << 1;
pub const FERRO_HOST_TEXT_INPUT_FLAG_UPPERCASE: u32 = 1 << 2;
pub const FERRO_HOST_TEXT_INPUT_FLAG_AUTO_CAP: u32 = 1 << 3;
pub const FERRO_HOST_TEXT_INPUT_FLAG_SENSITIVE: u32 = 1 << 4;
pub const FERRO_HOST_TEXT_INPUT_FLAG_HAS_SUGGESTIONS: u32 = 1 << 5;
pub const FERRO_HOST_TEXT_INPUT_FLAG_SHOW_SUGGESTIONS: u32 = 1 << 6;

/// 32-byte soft keyboard / IME configuration descriptor.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct FerroHostTextInputOptions {
    pub struct_size: u32,
    pub content_type: u32,
    pub return_key_type: u32,
    pub flags: u32,
    pub caret_x: f32,
    pub caret_y: f32,
    pub caret_w: f32,
    pub caret_h: f32,
}

// Theme info flags.
pub const FERRO_HOST_THEME_FLAG_DARK: u32 = 1 << 0;
pub const FERRO_HOST_THEME_FLAG_HIGH_CONTRAST: u32 = 1 << 1;
pub const FERRO_HOST_THEME_FLAG_REDUCED_MOTION: u32 = 1 << 2;
pub const FERRO_HOST_THEME_FLAG_TRANSPARENCY_ENABLED: u32 = 1 << 3;
pub const FERRO_HOST_THEME_FLAG_BOLD_TEXT: u32 = 1 << 4;
pub const FERRO_HOST_THEME_FLAG_AUTO_HIDE_SCROLLBARS: u32 = 1 << 5;
pub const FERRO_HOST_THEME_FLAG_ENERGY_SAVER: u32 = 1 << 6;

/// 32-byte synchronous system theme, accent, and accessibility preferences snapshot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[repr(C)]
pub struct FerroHostThemeInfo {
    pub struct_size: u32,
    pub flags: u32,
    pub accent_rgba8: u32,
    pub accent2_rgba8: u32,
    pub accent3_rgba8: u32,
    pub text_scale_factor: f32,
    pub contrast_level: u32,
    pub _reserved: u32,
}

// File dialog kinds.
pub const FERRO_HOST_FILE_DIALOG_OPEN_FILE: u32 = 0;
pub const FERRO_HOST_FILE_DIALOG_OPEN_FILES: u32 = 1;
pub const FERRO_HOST_FILE_DIALOG_SAVE_FILE: u32 = 2;
pub const FERRO_HOST_FILE_DIALOG_PICK_FOLDER: u32 = 3;

/// Descriptor for non-blocking native file/folder picker requests (`platform_open_file_dialog_async`).
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct FerroHostFileDialogDesc {
    pub struct_size: u32,
    pub kind: u32,
    pub flags: u32,
    pub title_len: u32,
    pub title_utf8: *const u8,
    pub suggested_name_utf8: *const u8,
    pub suggested_name_len: u32,
    pub filters_len: u32,
    pub filters_utf8: *const u8,
    pub initial_dir_utf8: *const u8,
    pub initial_dir_len: u32,
    pub _reserved: u32,
}

impl Default for FerroHostFileDialogDesc {
    fn default() -> Self {
        Self {
            struct_size: size_of::<Self>() as u32,
            kind: FERRO_HOST_FILE_DIALOG_OPEN_FILE,
            flags: 0,
            title_len: 0,
            title_utf8: std::ptr::null(),
            suggested_name_utf8: std::ptr::null(),
            suggested_name_len: 0,
            filters_len: 0,
            filters_utf8: std::ptr::null(),
            initial_dir_utf8: std::ptr::null(),
            initial_dir_len: 0,
            _reserved: 0,
        }
    }
}

// ============================================================================
// Host C ABI v1.5 Marquee Hit-Test & Zero-Copy External Texture Types
// ============================================================================

// Marquee hit-test modes (`target_hit_test_rect`).
pub const FERRO_HOST_HIT_TEST_RECT_WINDOW: u32 = 0;
pub const FERRO_HOST_HIT_TEST_RECT_CROSSING: u32 = 1;

// Native external texture handle kinds.
pub const FERRO_HOST_EXT_TEX_HANDLE_NONE: u32 = 0;
pub const FERRO_HOST_EXT_TEX_HANDLE_IOSURFACE: u32 = 1;
pub const FERRO_HOST_EXT_TEX_HANDLE_DMABUF: u32 = 2;
pub const FERRO_HOST_EXT_TEX_HANDLE_AHARDWAREBUFFER: u32 = 3;
pub const FERRO_HOST_EXT_TEX_HANDLE_DXGI_SHARED_HANDLE: u32 = 4;
pub const FERRO_HOST_EXT_TEX_HANDLE_DAWN_SHARED_MEMORY: u32 = 5;
pub const FERRO_HOST_EXT_TEX_HANDLE_SAME_DEVICE_VIEW: u32 = 6;
pub const FERRO_HOST_EXT_TEX_HANDLE_WEBGPU_VIDEO_FRAME: u32 = 7;

// External texture pixel formats.
pub const FERRO_HOST_EXT_TEX_FORMAT_UNKNOWN: u32 = 0;
pub const FERRO_HOST_EXT_TEX_FORMAT_RGBA8: u32 = 1;
pub const FERRO_HOST_EXT_TEX_FORMAT_BGRA8: u32 = 2;
pub const FERRO_HOST_EXT_TEX_FORMAT_NV12: u32 = 3;
pub const FERRO_HOST_EXT_TEX_FORMAT_P010: u32 = 4;
pub const FERRO_HOST_EXT_TEX_FORMAT_RGBA16F: u32 = 5;

// External texture color spaces.
pub const FERRO_HOST_EXT_TEX_COLOR_SRGB: u32 = 0;
pub const FERRO_HOST_EXT_TEX_COLOR_BT601_LIMITED: u32 = 1;
pub const FERRO_HOST_EXT_TEX_COLOR_BT601_FULL: u32 = 2;
pub const FERRO_HOST_EXT_TEX_COLOR_BT709_LIMITED: u32 = 3;
pub const FERRO_HOST_EXT_TEX_COLOR_BT709_FULL: u32 = 4;
pub const FERRO_HOST_EXT_TEX_COLOR_BT2020_PQ_LIMITED: u32 = 5;
pub const FERRO_HOST_EXT_TEX_COLOR_BT2020_PQ_FULL: u32 = 6;

// External texture GPU synchronization fence kinds.
pub const FERRO_HOST_EXT_TEX_FENCE_NONE: u32 = 0;
pub const FERRO_HOST_EXT_TEX_FENCE_METAL_SHARED_EVENT: u32 = 1;
pub const FERRO_HOST_EXT_TEX_FENCE_SYNC_FD: u32 = 2;
pub const FERRO_HOST_EXT_TEX_FENCE_DXGI_KEYED_MUTEX: u32 = 3;
pub const FERRO_HOST_EXT_TEX_FENCE_D3D12_FENCE_NT_HANDLE: u32 = 4;
pub const FERRO_HOST_EXT_TEX_FENCE_DAWN_SHARED_FENCE: u32 = 5;

// External texture bitflags (`FerroHostExternalTextureDesc.flags`).
pub const FERRO_HOST_EXT_TEX_FLAG_NONE: u32 = 0;
pub const FERRO_HOST_EXT_TEX_FLAG_PREMULTIPLIED_ALPHA: u32 = 1 << 0;
pub const FERRO_HOST_EXT_TEX_FLAG_IS_INITIALIZED: u32 = 1 << 1;
pub const FERRO_HOST_EXT_TEX_FLAG_USES_KEYED_MUTEX: u32 = 1 << 2;
pub const FERRO_HOST_EXT_TEX_FLAG_UNFILTERABLE_PLANAR: u32 = 1 << 3;
pub const FERRO_HOST_EXT_TEX_FLAG_ORIGIN_BOTTOM_LEFT: u32 = 1 << 4;
pub const FERRO_HOST_EXT_TEX_FLAG_FLIP_X: u32 = 1 << 5;
pub const FERRO_HOST_EXT_TEX_FLAG_FLIP_Y: u32 = 1 << 6;
pub const FERRO_HOST_EXT_TEX_FLAG_ROTATION_90: u32 = 1 << 7;
pub const FERRO_HOST_EXT_TEX_FLAG_ROTATION_180: u32 = 2 << 7;
pub const FERRO_HOST_EXT_TEX_FLAG_ROTATION_270: u32 = 3 << 7;
pub const FERRO_HOST_EXT_TEX_FLAG_ROTATION_MASK: u32 = 3 << 7;

/// Frozen 96-byte, 8-byte aligned, zero-padding descriptor for Host C ABI v1.5 zero-copy
/// external texture import (`ferro_host_external_texture_import` / `update_lease`).
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct FerroHostExternalTextureDesc {
    pub struct_size: u32,            // offset 0  (4) — must be 96
    pub handle_kind: u32,            // offset 4  (4)
    pub pixel_format: u32,           // offset 8  (4)
    pub color_space: u32,            // offset 12 (4)
    pub width: u32,                  // offset 16 (4)
    pub height: u32,                 // offset 20 (4)
    pub primary_handle: u64,         // offset 24 (8)
    pub secondary_handle: u64,       // offset 32 (8)
    pub primary_stride: u32,         // offset 40 (4)
    pub secondary_stride: u32,       // offset 44 (4)
    pub drm_fourcc: u32,             // offset 48 (4)
    pub fence_kind: u32,             // offset 52 (4)
    pub drm_modifier: u64,           // offset 56 (8)
    pub fence_handle: u64,           // offset 64 (8)
    pub acquire_key: u64,            // offset 72 (8)
    pub release_key: u64,            // offset 80 (8)
    pub hdr_max_luminance_nits: f32, // offset 88 (4)
    pub flags: u32,                  // offset 92 (4)
}

impl Default for FerroHostExternalTextureDesc {
    fn default() -> Self {
        Self {
            struct_size: 96,
            handle_kind: FERRO_HOST_EXT_TEX_HANDLE_NONE,
            pixel_format: FERRO_HOST_EXT_TEX_FORMAT_UNKNOWN,
            color_space: FERRO_HOST_EXT_TEX_COLOR_SRGB,
            width: 0,
            height: 0,
            primary_handle: 0,
            secondary_handle: 0,
            primary_stride: 0,
            secondary_stride: 0,
            drm_fourcc: 0,
            fence_kind: FERRO_HOST_EXT_TEX_FENCE_NONE,
            drm_modifier: 0,
            fence_handle: 0,
            acquire_key: 0,
            release_key: 0,
            hdr_max_luminance_nits: 0.0,
            flags: FERRO_HOST_EXT_TEX_FLAG_NONE,
        }
    }
}

/// Versioned C ABI function-pointer table returned by `ferro_host_get_api`.
#[repr(C)]
pub struct FerroHostApi {
    pub abi_version: u32,
    pub struct_size: u32,

    // 1..3: Capabilities, Handle Lifetime & Diagnostics
    pub capabilities: extern "C" fn() -> u64,
    pub release_any: extern "C" fn(FerroHostHandle),
    pub last_error_utf8: unsafe extern "C" fn(*mut u8, u32) -> u32,

    // 4..7: Event Loop & 'FHE1' Event Ring
    pub event_loop_create: unsafe extern "C" fn(u32, *mut FerroHostHandle) -> FerroHostStatus,
    pub event_loop_pump:
        unsafe extern "C" fn(FerroHostHandle, u32, *mut u8, u32, *mut u32) -> FerroHostStatus,
    pub event_loop_wake: extern "C" fn(FerroHostHandle) -> FerroHostStatus,
    pub event_loop_post_user_event: extern "C" fn(FerroHostHandle, u64, u64) -> FerroHostStatus,

    // 8..28: Windows, Raw Handles, Screens & Clipboard
    pub window_create: unsafe extern "C" fn(
        FerroHostHandle,
        *const FerroHostWindowDesc,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,
    pub window_show: extern "C" fn(FerroHostHandle) -> FerroHostStatus,
    pub window_hide: extern "C" fn(FerroHostHandle) -> FerroHostStatus,
    pub window_set_title_utf8: unsafe extern "C" fn(FerroHostHandle, *const u8, u32) -> FerroHostStatus,
    pub window_set_size: extern "C" fn(FerroHostHandle, f32, f32) -> FerroHostStatus,
    pub window_set_position: extern "C" fn(FerroHostHandle, i32, i32) -> FerroHostStatus,
    pub window_set_state: extern "C" fn(FerroHostHandle, u32) -> FerroHostStatus,
    pub window_set_decorations: extern "C" fn(FerroHostHandle, u32) -> FerroHostStatus,
    pub window_set_topmost: extern "C" fn(FerroHostHandle, u32) -> FerroHostStatus,
    pub window_set_enabled: extern "C" fn(FerroHostHandle, u32) -> FerroHostStatus,
    pub window_set_parent: extern "C" fn(FerroHostHandle, FerroHostHandle) -> FerroHostStatus,
    pub window_set_cursor: extern "C" fn(FerroHostHandle, u32) -> FerroHostStatus,
    pub window_set_custom_cursor_rgba:
        unsafe extern "C" fn(FerroHostHandle, u32, u32, i32, i32, *const u8, u32) -> FerroHostStatus,
    pub window_set_icon_rgba:
        unsafe extern "C" fn(FerroHostHandle, u32, u32, *const u8, u32) -> FerroHostStatus,
    pub window_set_ime_rect: extern "C" fn(FerroHostHandle, f32, f32, f32, f32) -> FerroHostStatus,
    pub window_request_redraw: extern "C" fn(FerroHostHandle) -> FerroHostStatus,
    pub window_get_metrics:
        unsafe extern "C" fn(FerroHostHandle, *mut FerroHostWindowMetrics) -> FerroHostStatus,
    pub window_get_raw_handles:
        unsafe extern "C" fn(FerroHostHandle, *mut FerroHostRawHandles) -> FerroHostStatus,
    pub screens_enumerate: unsafe extern "C" fn(
        FerroHostHandle,
        *mut FerroHostScreenInfo,
        u32,
        *mut u32,
    ) -> FerroHostStatus,
    pub clipboard_get_text_utf8:
        unsafe extern "C" fn(FerroHostHandle, *mut u8, u32, *mut u32) -> FerroHostStatus,
    pub clipboard_set_text_utf8:
        unsafe extern "C" fn(FerroHostHandle, *const u8, u32) -> FerroHostStatus,

    // 29..39: Renderer, Retained Compositor, Targets & 'FHS1' Ring
    pub renderer_create: unsafe extern "C" fn(
        u32,
        *const FerroHostRendererConfig,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,
    pub renderer_get_backend: unsafe extern "C" fn(FerroHostHandle, *mut u32) -> FerroHostStatus,
    pub compositor_create: unsafe extern "C" fn(
        FerroHostHandle,
        *const FerroHostCompositorConfig,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,
    pub target_create_for_window: unsafe extern "C" fn(
        FerroHostHandle,
        FerroHostHandle,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,
    pub target_create_offscreen: unsafe extern "C" fn(
        FerroHostHandle,
        u32,
        u32,
        f32,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,
    pub target_resize: extern "C" fn(FerroHostHandle, u32, u32, f32) -> FerroHostStatus,
    pub compositor_submit_ring: unsafe extern "C" fn(
        FerroHostHandle,
        FerroHostHandle,
        *const u8,
        u32,
    ) -> FerroHostStatus,
    pub compositor_render_frame: unsafe extern "C" fn(
        FerroHostHandle,
        FerroHostHandle,
        f64,
        *mut FerroHostFrameStats,
    ) -> FerroHostStatus,
    pub target_read_pixels_rgba: unsafe extern "C" fn(
        FerroHostHandle,
        *mut u8,
        u32,
        *mut u32,
        *mut u32,
        *mut u32,
    ) -> FerroHostStatus,
    pub target_encode_png:
        unsafe extern "C" fn(FerroHostHandle, *mut u8, u32, *mut u32) -> FerroHostStatus,
    pub target_hit_test_point: unsafe extern "C" fn(
        FerroHostHandle,
        f32,
        f32,
        *mut FerroHostHitResult,
        u32,
        *mut u32,
    ) -> FerroHostStatus,

    // 40..48: Bitmaps, Geometries, Text Measurement & Glyph Runs
    pub bitmap_create_rgba: unsafe extern "C" fn(
        FerroHostHandle,
        u32,
        u32,
        u32,
        *const u8,
        u32,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,
    pub bitmap_decode: unsafe extern "C" fn(
        FerroHostHandle,
        *const u8,
        u32,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,
    pub bitmap_get_size:
        unsafe extern "C" fn(FerroHostHandle, *mut u32, *mut u32) -> FerroHostStatus,
    pub geometry_create_path: unsafe extern "C" fn(
        FerroHostHandle,
        *const u8,
        u32,
        *const f32,
        u32,
        u32,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,
    pub geometry_combine: unsafe extern "C" fn(
        FerroHostHandle,
        FerroHostHandle,
        FerroHostHandle,
        u32,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,
    pub geometry_hit_test:
        unsafe extern "C" fn(FerroHostHandle, f32, f32, f32, *mut u32) -> FerroHostStatus,
    pub geometry_get_bounds:
        unsafe extern "C" fn(FerroHostHandle, *mut FerroHostRectF) -> FerroHostStatus,
    pub text_measure_utf8: unsafe extern "C" fn(
        FerroHostHandle,
        *const u8,
        u32,
        f32,
        u32,
        u32,
        *const u8,
        u32,
        f32,
        *mut FerroHostTextMetrics,
    ) -> FerroHostStatus,
    pub glyph_run_create_utf8: unsafe extern "C" fn(
        FerroHostHandle,
        *const u8,
        u32,
        f32,
        u32,
        u32,
        *const u8,
        u32,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,

    // 49..51: Declarative Visual Animations
    pub animation_start_scalar: extern "C" fn(
        FerroHostHandle,
        FerroHostHandle,
        u32,
        u32,
        f32,
        f32,
        f64,
        u32,
    ) -> FerroHostStatus,
    pub animation_start_spring: extern "C" fn(
        FerroHostHandle,
        FerroHostHandle,
        u32,
        u32,
        f32,
        f32,
        f32,
        f32,
        f32,
        f32,
    ) -> FerroHostStatus,
    pub animation_stop: extern "C" fn(FerroHostHandle, FerroHostHandle, u32, u32) -> FerroHostStatus,

    // 52..61: Additive Windowing, Chrome, Font & Positioned GlyphRun Extensions
    // (Appended after original 51 slots; callers verify `struct_size` before dereferencing.)
    pub window_activate: extern "C" fn(FerroHostHandle) -> FerroHostStatus,
    pub window_set_ime_active: extern "C" fn(FerroHostHandle, u32) -> FerroHostStatus,
    pub window_set_size_constraints:
        extern "C" fn(FerroHostHandle, f32, f32, f32, f32) -> FerroHostStatus,
    pub window_set_opacity: extern "C" fn(FerroHostHandle, f32) -> FerroHostStatus,
    pub window_set_chrome_flags: extern "C" fn(FerroHostHandle, u32, u32) -> FerroHostStatus,
    pub window_set_z_order: extern "C" fn(FerroHostHandle, u32) -> FerroHostStatus,
    pub window_point_to_screen:
        unsafe extern "C" fn(FerroHostHandle, f32, f32, *mut i32, *mut i32) -> FerroHostStatus,
    pub window_begin_move_drag: extern "C" fn(FerroHostHandle) -> FerroHostStatus,
    pub font_load_bytes: unsafe extern "C" fn(
        FerroHostHandle,
        *const u8,
        u32,
        u32,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,
    pub glyph_run_create_positioned: unsafe extern "C" fn(
        FerroHostHandle,
        FerroHostHandle,
        f32,
        *const u16,
        *const f32,
        *const f32,
        u32,
        f32,
        f32,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,

    // 62..64: Additive Fused Frame Submit+Render, External Raw Surface & Batch Destroy
    pub compositor_submit_and_render_ring: unsafe extern "C" fn(
        FerroHostHandle,
        FerroHostHandle,
        *const u8,
        u32,
        f64,
        *mut FerroHostFrameStats,
    ) -> FerroHostStatus,
    pub target_create_for_raw_handle: unsafe extern "C" fn(
        FerroHostHandle,
        *const FerroHostRawHandles,
        u32,
        u32,
        f32,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,
    pub destroy_batch: unsafe extern "C" fn(*const FerroHostHandle, u32) -> FerroHostStatus,

    // 65..74: Additive Mobile, Browser & Native Platform Integration Extensions (v1.3)
    pub target_set_raw_handle: unsafe extern "C" fn(
        FerroHostHandle,
        *const FerroHostRawHandles,
        u32,
        u32,
        f32,
    ) -> FerroHostStatus,
    pub event_loop_inject_events: unsafe extern "C" fn(
        FerroHostHandle,
        *const FerroHostEventRecord,
        u32,
    ) -> FerroHostStatus,
    pub window_get_insets:
        unsafe extern "C" fn(FerroHostHandle, *mut FerroHostInsets) -> FerroHostStatus,
    pub window_set_text_input_options: unsafe extern "C" fn(
        FerroHostHandle,
        *const FerroHostTextInputOptions,
    ) -> FerroHostStatus,
    pub platform_get_theme:
        unsafe extern "C" fn(FerroHostHandle, *mut FerroHostThemeInfo) -> FerroHostStatus,
    pub window_set_back_handled: extern "C" fn(FerroHostHandle, u32) -> FerroHostStatus,
    pub platform_launch_uri_utf8:
        unsafe extern "C" fn(FerroHostHandle, *const u8, u32) -> FerroHostStatus,
    pub window_haptic_feedback: extern "C" fn(FerroHostHandle, u32, u32) -> FerroHostStatus,
    pub platform_open_file_dialog_async: unsafe extern "C" fn(
        FerroHostHandle,
        FerroHostHandle,
        *const FerroHostFileDialogDesc,
        *mut u64,
    ) -> FerroHostStatus,
    pub async_result_read: unsafe extern "C" fn(
        FerroHostHandle,
        u64,
        *mut u8,
        u32,
        *mut u32,
    ) -> FerroHostStatus,

    // 75..76: Additive In-Place Bitmap Update & Retained DisplayList Extensions (v1.4)
    pub bitmap_update_rgba: unsafe extern "C" fn(
        FerroHostHandle,
        FerroHostHandle,
        u32,
        u32,
        u32,
        u32,
        u32,
        *const u8,
        u32,
    ) -> FerroHostStatus,
    pub display_list_create_from_ring: unsafe extern "C" fn(
        FerroHostHandle,
        *const u8,
        u32,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,

    // 77..80: Additive Zero-Copy External Texture & Marquee Hit-Test Rect Extensions (v1.5)
    pub external_texture_import: unsafe extern "C" fn(
        FerroHostHandle,
        *const FerroHostExternalTextureDesc,
        *mut FerroHostHandle,
    ) -> FerroHostStatus,
    pub external_texture_update_lease: unsafe extern "C" fn(
        FerroHostHandle,
        FerroHostHandle,
        *const FerroHostExternalTextureDesc,
    ) -> FerroHostStatus,
    pub external_texture_release:
        extern "C" fn(FerroHostHandle, FerroHostHandle) -> FerroHostStatus,
    pub target_hit_test_rect: unsafe extern "C" fn(
        FerroHostHandle,
        f32,
        f32,
        f32,
        f32,
        u32,
        *mut FerroHostHitResult,
        u32,
        *mut u32,
    ) -> FerroHostStatus,
}

// Compile-time ABI layout verification against `include/ferroui_host.h`.
const _: () = {
    assert!(size_of::<FerroHostEventRingHeader>() == 16);
    assert!(align_of::<FerroHostEventRingHeader>() == 4);
    assert!(size_of::<FerroHostEventRecord>() == 96);
    assert!(align_of::<FerroHostEventRecord>() == 8);
    assert!(size_of::<FerroHostSceneRingHeader>() == 16);
    assert!(align_of::<FerroHostSceneRingHeader>() == 4);
    assert!(size_of::<FerroHostWindowMetrics>() == 40);
    assert!(size_of::<FerroHostRawHandles>() == 32);
    assert!(align_of::<FerroHostRawHandles>() == 8);
    assert!(size_of::<FerroHostScreenInfo>() == 48);
    assert!(size_of::<FerroHostRendererConfig>() == 16);
    assert!(size_of::<FerroHostCompositorConfig>() == 16);
    assert!(size_of::<FerroHostFrameStats>() == 32);
    assert!(align_of::<FerroHostFrameStats>() == 8);
    assert!(size_of::<FerroHostHitResult>() == 24);
    assert!(align_of::<FerroHostHitResult>() == 8);
    assert!(size_of::<FerroHostRectF>() == 16);
    assert!(size_of::<FerroHostTextMetrics>() == 24);
    assert!(size_of::<FerroHostInsets>() == 48);
    assert!(align_of::<FerroHostInsets>() == 4);
    assert!(size_of::<FerroHostTextInputOptions>() == 32);
    assert!(align_of::<FerroHostTextInputOptions>() == 4);
    assert!(size_of::<FerroHostThemeInfo>() == 32);
    assert!(align_of::<FerroHostThemeInfo>() == 4);
    assert!(size_of::<FerroHostExternalTextureDesc>() == 96);
    assert!(align_of::<FerroHostExternalTextureDesc>() == 8);
    assert!(std::mem::offset_of!(FerroHostExternalTextureDesc, primary_handle) == 24);
    assert!(std::mem::offset_of!(FerroHostExternalTextureDesc, drm_modifier) == 56);
    assert!(std::mem::offset_of!(FerroHostExternalTextureDesc, hdr_max_luminance_nits) == 88);
    assert!(std::mem::offset_of!(FerroHostExternalTextureDesc, flags) == 92);
    assert!(size_of::<FerroHostApi>() == 8 + 80 * size_of::<usize>());
    #[cfg(target_pointer_width = "64")]
    assert!(size_of::<FerroHostWindowDesc>() == 64);
    #[cfg(target_pointer_width = "64")]
    assert!(size_of::<FerroHostFileDialogDesc>() == 64);
    #[cfg(target_pointer_width = "32")]
    assert!(size_of::<FerroHostFileDialogDesc>() == 48);
};
