/*
 * FerroUI Host C ABI (ferroui-host-capi)
 *
 * Self-contained C99 header defining the standalone ADR-1 host C ABI for:
 *   - Multi-backend OS windowing & 'FHE1' zero-allocation event ring
 *   - Multi-backend 2D rendering (Vello, Skia, Direct2D, Quartz, ProGPU, ProGPU.Rust)
 *   - Retained visual-tree compositor with Y-X banded dirty rects, occlusion culling,
 *     scalar/spring animations, hit-testing, and 'FHS1' zero-allocation command ring
 *   - Bitmaps, vector geometries, and UTF-8 text measurement / glyph runs
 *   - Lock-free deferred handle release (safe from GC finalizer threads)
 *
 * Color format convention:
 *   All packed `rgba8` uint32_t values use 0xRRGGBBAA bit layout:
 *     r = (c >> 24) & 0xFF, g = (c >> 16) & 0xFF, b = (c >> 8) & 0xFF, a = c & 0xFF.
 *   Use FERRO_HOST_RGBA(r, g, b, a) to construct packed colors.
 *   A value of 0 (0x00000000) denotes transparent / no fill / no stroke.
 */

#ifndef FERROUI_HOST_H
#define FERROUI_HOST_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ============================================================================
 * 1. Versioning, Handles, Status Codes & Capabilities
 * ============================================================================ */

#define FERRO_HOST_ABI_VERSION          1u
#define FERRO_HOST_HANDLE_NULL          ((FerroHostHandle)0ULL)

#define FERRO_HOST_EVENT_RING_MAGIC     0x31454846u /* 'FHE1' little-endian */
#define FERRO_HOST_EVENT_RING_VERSION   1u
#define FERRO_HOST_SCENE_RING_MAGIC     0x31534846u /* 'FHS1' little-endian */
#define FERRO_HOST_SCENE_RING_VERSION   1u

#define FERRO_HOST_RGBA(r, g, b, a) \
    ((((uint32_t)(r) & 0xFFu) << 24) | (((uint32_t)(g) & 0xFFu) << 16) | \
     (((uint32_t)(b) & 0xFFu) << 8)  | ((uint32_t)(a) & 0xFFu))

/* Generational opaque handle: lower 32 bits = slot index (>= 1), upper 32 bits = generation (>= 1). */
typedef uint64_t FerroHostHandle;

/* Status codes: 0 = OK, negative = error. */
typedef int32_t FerroHostStatus;

enum {
    FERRO_HOST_OK                   =  0,
    FERRO_HOST_ERR_INVALID_HANDLE   = -1,
    FERRO_HOST_ERR_INVALID_ARG      = -2,
    FERRO_HOST_ERR_UNSUPPORTED      = -3,
    FERRO_HOST_ERR_BUFFER_TOO_SMALL = -4,
    FERRO_HOST_ERR_BACKEND_ERROR    = -5,
    FERRO_HOST_ERR_PANIC_CAUGHT     = -6,
    FERRO_HOST_ERR_ABI_MISMATCH     = -7,
};

/* Capability bitmask returned by ferro_host_capabilities(). */
#define FERRO_HOST_CAP_WIN_HEADLESS        (1ULL << 0)
#define FERRO_HOST_CAP_WIN_X11             (1ULL << 1)
#define FERRO_HOST_CAP_WIN_WAYLAND         (1ULL << 2)
#define FERRO_HOST_CAP_WIN_WIN32           (1ULL << 3)
#define FERRO_HOST_CAP_WIN_MACOS           (1ULL << 4)
#define FERRO_HOST_CAP_WIN_VNC             (1ULL << 5)
#define FERRO_HOST_CAP_REN_VELLO_CPU       (1ULL << 8)
#define FERRO_HOST_CAP_REN_VELLO_HYBRID    (1ULL << 9)
#define FERRO_HOST_CAP_REN_VELLO_GPU       (1ULL << 10)
#define FERRO_HOST_CAP_REN_SKIA            (1ULL << 11)
#define FERRO_HOST_CAP_REN_DIRECT2D        (1ULL << 12)
#define FERRO_HOST_CAP_REN_QUARTZ          (1ULL << 13)
#define FERRO_HOST_CAP_REN_PROGPU          (1ULL << 14)
#define FERRO_HOST_CAP_REN_PROGPU_RUST     (1ULL << 15)
#define FERRO_HOST_CAP_TEXT_HARFBUZZ       (1ULL << 16)
#define FERRO_HOST_CAP_COMPOSITOR_RETAINED (1ULL << 17)
#define FERRO_HOST_CAP_WIN_LINUXFB         (1ULL << 18)
#define FERRO_HOST_CAP_WIN_IOS             (1ULL << 19)
#define FERRO_HOST_CAP_WIN_ANDROID         (1ULL << 20)
#define FERRO_HOST_CAP_WIN_BROWSER         (1ULL << 21)
#define FERRO_HOST_CAP_REN_SKIA_GRAPHITE   (1ULL << 22)
#define FERRO_HOST_CAP_MOBILE_NATIVE       (1ULL << 23)
#define FERRO_HOST_CAP_ASYNC_DIALOGS       (1ULL << 24)
#define FERRO_HOST_CAP_DRAG_DROP           (1ULL << 25)
#define FERRO_HOST_CAP_RAW_SURFACE_REBIND  (1ULL << 26)
#define FERRO_HOST_CAP_BITMAP_UPDATE       (1ULL << 27)
#define FERRO_HOST_CAP_DISPLAY_LISTS       (1ULL << 28)
#define FERRO_HOST_CAP_INLINE_PATH_BATCH   (1ULL << 29)
#define FERRO_HOST_CAP_SCROLL_BLIT         (1ULL << 30)
#define FERRO_HOST_CAP_EXTERNAL_TEXTURES   (1ULL << 31)

/* ============================================================================
 * 2. Backend & Windowing Enums
 * ============================================================================ */

typedef enum FerroHostWindowBackend {
    FERRO_HOST_WIN_AUTO    = 0,
    FERRO_HOST_WIN_HEADLESS = 1,
    FERRO_HOST_WIN_WIN32   = 2,
    FERRO_HOST_WIN_MACOS   = 3,
    FERRO_HOST_WIN_WAYLAND = 4,
    FERRO_HOST_WIN_X11     = 5,
    FERRO_HOST_WIN_VNC     = 6,
    FERRO_HOST_WIN_LINUXFB = 7,
    FERRO_HOST_WIN_IOS     = 8,
    FERRO_HOST_WIN_ANDROID = 9,
    FERRO_HOST_WIN_BROWSER = 10,
} FerroHostWindowBackend;

typedef enum FerroHostRenderBackend {
    FERRO_HOST_REN_AUTO              = 0,
    FERRO_HOST_REN_VELLO_CPU         = 1,
    FERRO_HOST_REN_VELLO_HYBRID      = 2,
    FERRO_HOST_REN_VELLO_GPU         = 3,
    FERRO_HOST_REN_SKIA              = 4,
    FERRO_HOST_REN_DIRECT2D          = 5,
    FERRO_HOST_REN_QUARTZ            = 6,
    FERRO_HOST_REN_PROGPU            = 7,
    FERRO_HOST_REN_PROGPU_RUST       = 8,
    FERRO_HOST_REN_SOFTWARE_HEADLESS = 9,
    FERRO_HOST_REN_SKIA_GRAPHITE     = 10,
} FerroHostRenderBackend;

typedef enum FerroHostWindowState {
    FERRO_HOST_WINDOW_STATE_NORMAL     = 0,
    FERRO_HOST_WINDOW_STATE_MINIMIZED  = 1,
    FERRO_HOST_WINDOW_STATE_MAXIMIZED  = 2,
    FERRO_HOST_WINDOW_STATE_FULLSCREEN = 3,
} FerroHostWindowState;

typedef enum FerroHostWindowDecorations {
    FERRO_HOST_DECORATIONS_NONE        = 0,
    FERRO_HOST_DECORATIONS_BORDER_ONLY = 1,
    FERRO_HOST_DECORATIONS_FULL        = 2,
} FerroHostWindowDecorations;

enum {
    FERRO_HOST_WINDOW_FLAG_RESIZABLE          = 1u << 0,
    FERRO_HOST_WINDOW_FLAG_MINIMIZABLE        = 1u << 1,
    FERRO_HOST_WINDOW_FLAG_MAXIMIZABLE        = 1u << 2,
    FERRO_HOST_WINDOW_FLAG_VISIBLE            = 1u << 3,
    FERRO_HOST_WINDOW_FLAG_TOPMOST            = 1u << 4,
    FERRO_HOST_WINDOW_FLAG_SHOW_IN_TASKBAR    = 1u << 5,
    FERRO_HOST_WINDOW_FLAG_EXTEND_CLIENT_AREA = 1u << 6,
    FERRO_HOST_WINDOW_FLAG_HAS_POSITION       = 1u << 7,
    FERRO_HOST_WINDOW_FLAG_TRANSPARENT        = 1u << 8,
    FERRO_HOST_WINDOW_FLAG_POPUP              = 1u << 9,
    FERRO_HOST_WINDOW_FLAG_INPUT_TRANSPARENT  = 1u << 10,
    FERRO_HOST_WINDOW_FLAG_NON_ACTIVATING     = 1u << 11,
};

typedef enum FerroHostZOrderMode {
    FERRO_HOST_ZORDER_FRONT_ACTIVATE    = 0,
    FERRO_HOST_ZORDER_FRONT_NO_ACTIVATE = 1,
    FERRO_HOST_ZORDER_BACK              = 2,
} FerroHostZOrderMode;

typedef enum FerroHostStandardCursor {
    FERRO_HOST_CURSOR_ARROW               = 0,
    FERRO_HOST_CURSOR_IBEAM               = 1,
    FERRO_HOST_CURSOR_WAIT                = 2,
    FERRO_HOST_CURSOR_CROSS               = 3,
    FERRO_HOST_CURSOR_UP_ARROW            = 4,
    FERRO_HOST_CURSOR_SIZE_WEST_EAST      = 5,
    FERRO_HOST_CURSOR_SIZE_NORTH_SOUTH    = 6,
    FERRO_HOST_CURSOR_SIZE_ALL            = 7,
    FERRO_HOST_CURSOR_NO                  = 8,
    FERRO_HOST_CURSOR_HAND                = 9,
    FERRO_HOST_CURSOR_APP_STARTING        = 10,
    FERRO_HOST_CURSOR_HELP                = 11,
    FERRO_HOST_CURSOR_TOP_SIDE            = 12,
    FERRO_HOST_CURSOR_BOTTOM_SIDE         = 13,
    FERRO_HOST_CURSOR_LEFT_SIDE           = 14,
    FERRO_HOST_CURSOR_RIGHT_SIDE          = 15,
    FERRO_HOST_CURSOR_TOP_LEFT_CORNER     = 16,
    FERRO_HOST_CURSOR_TOP_RIGHT_CORNER    = 17,
    FERRO_HOST_CURSOR_BOTTOM_LEFT_CORNER  = 18,
    FERRO_HOST_CURSOR_BOTTOM_RIGHT_CORNER = 19,
    FERRO_HOST_CURSOR_DRAG_MOVE           = 20,
    FERRO_HOST_CURSOR_DRAG_COPY           = 21,
    FERRO_HOST_CURSOR_DRAG_LINK           = 22,
    FERRO_HOST_CURSOR_NONE                = 23,
} FerroHostStandardCursor;

typedef enum FerroHostRawWindowKind {
    FERRO_HOST_RAW_WIN_NONE        = 0,
    FERRO_HOST_RAW_WIN_WIN32       = 1, /* window_ptr = HWND, extra_ptr = HINSTANCE */
    FERRO_HOST_RAW_WIN_APPKIT      = 2, /* window_ptr = NSView */
    FERRO_HOST_RAW_WIN_UIKIT       = 3, /* window_ptr = UIView */
    FERRO_HOST_RAW_WIN_WAYLAND     = 4, /* window_ptr = wl_surface */
    FERRO_HOST_RAW_WIN_XLIB        = 5, /* window_ptr = XID (Window), extra_ptr = visual_id */
    FERRO_HOST_RAW_WIN_XCB         = 6, /* window_ptr = xcb_window_t, extra_ptr = visual_id */
    FERRO_HOST_RAW_WIN_ANDROID_NDK = 7, /* window_ptr = ANativeWindow */
    FERRO_HOST_RAW_WIN_WEB_CANVAS   = 8,  /* window_ptr = canvas id */
    FERRO_HOST_RAW_WIN_DRM_GBM      = 9,  /* window_ptr = plane/gbm ptr */
    FERRO_HOST_RAW_WIN_METAL_LAYER  = 10, /* window_ptr = CAMetalLayer* */
    FERRO_HOST_RAW_WIN_WEB_SELECTOR = 11, /* window_ptr = canvas selector/id */
} FerroHostRawWindowKind;

typedef enum FerroHostRawDisplayKind {
    FERRO_HOST_RAW_DISP_NONE    = 0,
    FERRO_HOST_RAW_DISP_WINDOWS = 1,
    FERRO_HOST_RAW_DISP_APPKIT  = 2,
    FERRO_HOST_RAW_DISP_UIKIT   = 3,
    FERRO_HOST_RAW_DISP_WAYLAND = 4, /* display_ptr = wl_display */
    FERRO_HOST_RAW_DISP_XLIB    = 5, /* display_ptr = Display* */
    FERRO_HOST_RAW_DISP_XCB     = 6, /* display_ptr = xcb_connection_t* */
    FERRO_HOST_RAW_DISP_ANDROID = 7,
    FERRO_HOST_RAW_DISP_WEB     = 8,
    FERRO_HOST_RAW_DISP_DRM     = 9, /* display_ptr = fd */
} FerroHostRawDisplayKind;

/* ============================================================================
 * 3. 'FHE1' Event Ring Types
 * ============================================================================ */

typedef enum FerroHostEventKind {
    FERRO_HOST_EVT_NONE                 = 0,
    FERRO_HOST_EVT_RESIZED              = 1,
    FERRO_HOST_EVT_MOVED                = 2,
    FERRO_HOST_EVT_SCALE_FACTOR_CHANGED = 3,
    FERRO_HOST_EVT_FOCUSED              = 4,
    FERRO_HOST_EVT_CLOSE_REQUESTED      = 5,
    FERRO_HOST_EVT_REDRAW_REQUESTED     = 6,
    FERRO_HOST_EVT_WINDOW_STATE_CHANGED = 7,
    FERRO_HOST_EVT_KEY                  = 8,
    FERRO_HOST_EVT_TEXT_INPUT           = 9,
    FERRO_HOST_EVT_POINTER_MOVED        = 10,
    FERRO_HOST_EVT_POINTER_BUTTON       = 11,
    FERRO_HOST_EVT_POINTER_WHEEL        = 12,
    FERRO_HOST_EVT_POINTER_ENTERED      = 13,
    FERRO_HOST_EVT_POINTER_LEFT         = 14,
    FERRO_HOST_EVT_IME                  = 15,
    FERRO_HOST_EVT_USER_EVENT           = 16,
    FERRO_HOST_EVT_DESTROYED            = 17,
    FERRO_HOST_EVT_RESUMED              = 18,
    FERRO_HOST_EVT_EXITING              = 19,
    FERRO_HOST_EVT_POINTER_CANCEL       = 20,
    FERRO_HOST_EVT_TOUCH                = 21,
    FERRO_HOST_EVT_PINCH_GESTURE        = 22,
    FERRO_HOST_EVT_SUSPENDED            = 23,
    FERRO_HOST_EVT_MEMORY_WARNING       = 24,
    FERRO_HOST_EVT_THEME_CHANGED        = 25,
    FERRO_HOST_EVT_INSETS_CHANGED       = 26,
    FERRO_HOST_EVT_INPUT_PANE_CHANGED   = 27,
    FERRO_HOST_EVT_BACK_REQUESTED       = 28,
    FERRO_HOST_EVT_ASYNC_RESULT         = 29,
    FERRO_HOST_EVT_DRAG_DROP            = 30,
} FerroHostEventKind;

typedef enum FerroHostImeKind {
    FERRO_HOST_IME_ENABLED  = 0,
    FERRO_HOST_IME_PREEDIT  = 1,
    FERRO_HOST_IME_COMMIT   = 2,
    FERRO_HOST_IME_DISABLED = 3,
} FerroHostImeKind;

/* 16-byte header at offset 0 of an 'FHE1' event ring buffer. */
typedef struct FerroHostEventRingHeader {
    uint32_t magic;       /* FERRO_HOST_EVENT_RING_MAGIC (0x31454846) */
    uint32_t version;     /* FERRO_HOST_EVENT_RING_VERSION (1) */
    uint32_t event_count; /* Number of FerroHostEventRecord entries following */
    uint32_t total_bytes; /* 16 + event_count * sizeof(FerroHostEventRecord) */
} FerroHostEventRingHeader;

/* 96-byte, 8-byte aligned POD event record inside an 'FHE1' event ring.
 *
 * Per-event field mapping:
 *   RESIZED:              f32_0=logical_w, f32_1=logical_h, i32_0=phys_w, i32_1=phys_h, flags=reason
 *   MOVED:                i32_0=pos_x, i32_1=pos_y
 *   SCALE_FACTOR_CHANGED: u64_0=f64_bits(scale), f32_0=new_w, f32_1=new_h, f32_2=(float)scale
 *   FOCUSED:              flags=(focused ? 1 : 0)
 *   CLOSE_REQUESTED:      flags=close_reason
 *   REDRAW_REQUESTED:     f32_0=dirty_x, f32_1=dirty_y, f32_2=dirty_w, f32_3=dirty_h
 *   WINDOW_STATE_CHANGED: flags=window_state, i32_0=(occluded ? 1 : 0)
 *   KEY:                  flags=(state & 1) | (modifiers << 4), i32_0=key, i32_1=physical_key, u64_1=device_id
 *   TEXT_INPUT:           text_len=utf8_len (<=28), text_utf8[0..text_len]=UTF-8 bytes
 *   POINTER_MOVED:        f32_0=x, f32_1=y, flags=modifiers, u64_0=pointer_id, i32_0=device_kind
 *   POINTER_BUTTON:       f32_0=x, f32_1=y, flags=(state & 1) | (modifiers << 4), i32_0=button, u64_0=pointer_id
 *   POINTER_WHEEL:        f32_0=x, f32_1=y, f32_2=delta_x, f32_3=delta_y, flags=modifiers, u64_0=pointer_id
 *   POINTER_ENTERED/LEFT: f32_0=x, f32_1=y, flags=modifiers, u64_0=pointer_id
 *   IME:                  flags=FerroHostImeKind, i32_0=cursor_start, i32_1=cursor_end, text_len/text_utf8=text
 *   USER_EVENT:           u64_0=tag, u64_1=payload
 */
typedef struct FerroHostEventRecord {
    uint32_t        kind;
    uint32_t        flags;
    FerroHostHandle window;
    uint64_t        timestamp_ms;
    uint64_t        u64_0;
    uint64_t        u64_1;
    float           f32_0;
    float           f32_1;
    float           f32_2;
    float           f32_3;
    int32_t         i32_0;
    int32_t         i32_1;
    uint32_t        text_len;
    uint8_t         text_utf8[28];
} FerroHostEventRecord;

/* ============================================================================
 * 4. 'FHS1' Retained Scene & Draw Command Ring Format
 * ============================================================================ */

/* 16-byte header at offset 0 of an 'FHS1' command ring buffer. */
typedef struct FerroHostSceneRingHeader {
    uint32_t magic;       /* FERRO_HOST_SCENE_RING_MAGIC (0x31534846) */
    uint32_t version;     /* FERRO_HOST_SCENE_RING_VERSION (1) */
    uint32_t op_count;    /* Number of commands encoded in buffer */
    uint32_t total_bytes; /* Total byte length including this 16-byte header */
} FerroHostSceneRingHeader;

/* Command header packing (4 bytes, 4-byte aligned):
 *   word0 = (op & 0xFF) | ((flags & 0xFF) << 8) | ((size_words & 0xFFFF) << 16)
 *   - If size_words > 0: total command size INCLUDING word0 is (size_words * 4) bytes.
 *   - If size_words == 0: followed by u32 extended_total_bytes (>= 8, multiple of 4)
 *     specifying total command size INCLUDING word0 and extended_total_bytes.
 */
#define FERRO_HOST_CMD_HEADER(op, flags, size_words) \
    (((uint32_t)(op) & 0xFFu) | (((uint32_t)(flags) & 0xFFu) << 8) | (((uint32_t)(size_words) & 0xFFFFu) << 16))

typedef enum FerroHostVisualKind {
    FERRO_HOST_VISUAL_CONTAINER   = 0,
    FERRO_HOST_VISUAL_DRAW_LIST   = 1,
    FERRO_HOST_VISUAL_SOLID_COLOR = 2,
    FERRO_HOST_VISUAL_LAYER       = 3,
} FerroHostVisualKind;

typedef enum FerroHostSceneOp {
    /* Retained compositor scene ops (0x01..0x2F) */
    FERRO_HOST_OP_VISUAL_CREATE               = 0x01, /* u32 visual_id, u32 kind */
    FERRO_HOST_OP_VISUAL_DESTROY              = 0x02, /* u32 visual_id */
    FERRO_HOST_OP_TARGET_SET_ROOT             = 0x03, /* u32 visual_id */
    FERRO_HOST_OP_VISUAL_CLEAR_CHILDREN       = 0x04, /* u32 parent_id */
    FERRO_HOST_OP_VISUAL_ADD_CHILD            = 0x05, /* u32 parent_id, u32 child_id, i32 z_index */
    FERRO_HOST_OP_VISUAL_REMOVE_CHILD         = 0x06, /* u32 parent_id, u32 child_id */
    FERRO_HOST_OP_VISUAL_SET_BOUNDS           = 0x07, /* u32 visual_id, f32 x, y, w, h */
    FERRO_HOST_OP_VISUAL_SET_TRANSFORM        = 0x08, /* u32 visual_id, f32 m11, m12, m21, m22, m31, m32 */
    FERRO_HOST_OP_VISUAL_SET_OPACITY          = 0x09, /* u32 visual_id, f32 opacity */
    FERRO_HOST_OP_VISUAL_SET_VISIBLE          = 0x0A, /* u32 visual_id, u32 visible */
    FERRO_HOST_OP_VISUAL_SET_CLIP_RECT        = 0x0B, /* u32 visual_id, u32 has_clip, f32 x, y, w, h, rx, ry */
    FERRO_HOST_OP_VISUAL_SET_SOLID_COLOR      = 0x0C, /* u32 visual_id, u32 rgba8 */
    FERRO_HOST_OP_VISUAL_BEGIN_DRAW_LIST      = 0x0D, /* u32 visual_id */
    FERRO_HOST_OP_VISUAL_END_DRAW_LIST        = 0x0E, /* (no payload) */
    FERRO_HOST_OP_VISUAL_SET_TAG              = 0x0F, /* u32 visual_id, u64 user_tag */
    FERRO_HOST_OP_VISUAL_SET_HIT_TEST_VISIBLE = 0x10, /* u32 visual_id, u32 hit_test_visible */
    FERRO_HOST_OP_VISUAL_SET_BLUR_EFFECT      = 0x11, /* u32 visual_id, f32 radius */
    FERRO_HOST_OP_VISUAL_SET_DROP_SHADOW      = 0x12, /* u32 visual_id, f32 dx, dy, blur, u32 rgba8 */
    FERRO_HOST_OP_TARGET_SET_CLEAR_COLOR      = 0x13, /* u32 rgba8 */
    FERRO_HOST_OP_VISUAL_SET_CLIP_GEOMETRY    = 0x14, /* u32 visual_id, u64 geom_handle (0 clears) */
    FERRO_HOST_OP_VISUAL_UPDATE_BATCH         = 0x15, /* u32 visual_id, u32 field_mask, ...present fields in bit order */
    FERRO_HOST_OP_VISUAL_SET_CHILDREN         = 0x17, /* u32 parent_id, u32 count, [u32 child_id, i32 z_index]... */
    FERRO_HOST_OP_VISUAL_SET_DISPLAY_LIST     = 0x18, /* u32 visual_id, u64 display_list_handle (0 clears) */
    FERRO_HOST_OP_VISUAL_SCROLL_OFFSET        = 0x19, /* u32 visual_id, f32 dx, dy, clip_x, clip_y, clip_w, clip_h */

    /* Immediate / draw-list 2D ops (0x30..0x5F) */
    FERRO_HOST_OP_DRAW_CLEAR                  = 0x30, /* u32 rgba8 */
    FERRO_HOST_OP_DRAW_RECT                   = 0x31, /* f32 x, y, w, h, rx, ry, u32 fill_rgba8, stroke_rgba8, f32 stroke_w */
    FERRO_HOST_OP_DRAW_ELLIPSE                = 0x32, /* f32 cx, cy, rx, ry, u32 fill_rgba8, stroke_rgba8, f32 stroke_w */
    FERRO_HOST_OP_DRAW_LINE                   = 0x33, /* f32 x1, y1, x2, y2, u32 stroke_rgba8, f32 stroke_w, u32 cap_flags */
    FERRO_HOST_OP_DRAW_GEOMETRY               = 0x34, /* u64 geom_handle, u32 fill_rgba8, stroke_rgba8, f32 stroke_w */
    FERRO_HOST_OP_DRAW_BITMAP                 = 0x35, /* u64 bitmap_handle, f32 sx, sy, sw, sh, dx, dy, dw, dh, opacity */
    FERRO_HOST_OP_DRAW_TEXT_UTF8              = 0x36, /* f32 x, y, max_w, font_size, u32 rgba8, weight, slant, family_len, text_len, bytes... */
    FERRO_HOST_OP_DRAW_GLYPH_RUN              = 0x37, /* u64 glyph_run_handle, f32 x, y, u32 rgba8 */
    FERRO_HOST_OP_DRAW_LINEAR_GRADIENT_RECT   = 0x38, /* f32 x, y, w, h, rx, ry, x0, y0, x1, y1, u32 stop_count, [f32 off, u32 rgba8]... */
    FERRO_HOST_OP_DRAW_UI_QUADS               = 0x39, /* u32 count, [120-byte UiQuad]... */
    FERRO_HOST_OP_DRAW_RADIAL_GRADIENT_RECT   = 0x3A, /* f32 x,y,w,h,rx,ry, cx,cy,ox,oy,grx,gry, u32 spread, stop_count, stops... */
    FERRO_HOST_OP_DRAW_GRADIENT_GEOMETRY      = 0x3B, /* u64 geom_handle, u32 is_radial, spread, f32 p0..p5, u32 stop_count, stops... */
    FERRO_HOST_OP_DRAW_STROKE_GEOMETRY_EXT    = 0x3C, /* u64 geom_handle, u32 rgba8, f32 width, u32 cap, join, f32 miter, dash_off, u32 dash_cnt, dashes... */
    FERRO_HOST_OP_DRAW_ROUNDED_RECT_EXT       = 0x3D, /* f32 x,y,w,h, tl,tr,br,bl, u32 fill, stroke, f32 sw, u32 cap, join, f32 miter, dash_off, u32 dash_cnt, dashes... */
    FERRO_HOST_OP_PUSH_CLIP_RECT              = 0x40, /* f32 x, y, w, h, rx, ry */
    FERRO_HOST_OP_PUSH_CLIP_GEOMETRY          = 0x41, /* u64 geom_handle */
    FERRO_HOST_OP_PUSH_TRANSFORM              = 0x42, /* f32 m11, m12, m21, m22, m31, m32 */
    FERRO_HOST_OP_PUSH_OPACITY                = 0x43, /* f32 opacity */
    FERRO_HOST_OP_PUSH_BLEND_MODE             = 0x44, /* u32 blend_mode */
    FERRO_HOST_OP_POP                         = 0x45, /* u32 count */
    FERRO_HOST_OP_PUSH_OPACITY_MASK_GRADIENT  = 0x46, /* f32 x,y,w,h, x0,y0,x1,y1, u32 spread, stop_count, stops... */
    FERRO_HOST_OP_PUSH_OPACITY_MASK_BITMAP    = 0x47, /* u64 bmp_handle, f32 x,y,w,h, opacity */
    FERRO_HOST_OP_DRAW_POSITIONED_GLYPHS      = 0x5B, /* u64 font, f32 size, bx, by, u32 rgba8, count, flags, u16 ids[], [pad2], [f32 adv[]], [f32 off_xy[]] */
    FERRO_HOST_OP_DRAW_POLYLINE               = 0x5C, /* u32 rgba8, f32 width, u32 cap_join_closed_flags, u32 point_count, f32 xy[point_count*2] */
    FERRO_HOST_OP_DRAW_PATH_INLINE            = 0x5D, /* u32 fill_rgba8, stroke_rgba8, f32 stroke_w, u32 flags, f32 miter, u32 verb_cnt, coord_cnt, u8 verbs[pad4], f32 coords[] */
    FERRO_HOST_OP_DRAW_DISPLAY_LIST           = 0x5E, /* u64 display_list_handle, f32 tx, ty, opacity */

    /* Frame commit op (0x70) */
    FERRO_HOST_OP_COMMIT_AND_RENDER           = 0x70, /* f64 timestamp_sec */
} FerroHostSceneOp;

/* Geometry path verbs for ferro_host_geometry_create_path. */
typedef enum FerroHostPathVerb {
    FERRO_HOST_VERB_MOVE_TO  = 0, /* 2 floats: x, y */
    FERRO_HOST_VERB_LINE_TO  = 1, /* 2 floats: x, y */
    FERRO_HOST_VERB_QUAD_TO  = 2, /* 4 floats: cx, cy, x, y */
    FERRO_HOST_VERB_CUBIC_TO = 3, /* 6 floats: c1x, c1y, c2x, c2y, x, y */
    FERRO_HOST_VERB_ARC_TO   = 4, /* 7 floats: x, y, rx, ry, rot_deg, large_arc, sweep_cw */
    FERRO_HOST_VERB_CLOSE    = 5, /* 0 floats */
} FerroHostPathVerb;

typedef enum FerroHostFillRule {
    FERRO_HOST_FILL_EVEN_ODD = 0,
    FERRO_HOST_FILL_NON_ZERO = 1,
} FerroHostFillRule;

typedef enum FerroHostGeometryCombineMode {
    FERRO_HOST_COMBINE_UNION     = 0,
    FERRO_HOST_COMBINE_INTERSECT = 1,
    FERRO_HOST_COMBINE_XOR       = 2,
    FERRO_HOST_COMBINE_EXCLUDE   = 3,
} FerroHostGeometryCombineMode;

/* Animation property & easing enums. */
typedef enum FerroHostAnimProperty {
    FERRO_HOST_ANIM_PROP_ALL          = 0, /* for animation_stop: stop all properties */
    FERRO_HOST_ANIM_PROP_X            = 1,
    FERRO_HOST_ANIM_PROP_Y            = 2,
    FERRO_HOST_ANIM_PROP_WIDTH        = 3,
    FERRO_HOST_ANIM_PROP_HEIGHT       = 4,
    FERRO_HOST_ANIM_PROP_OPACITY      = 5,
    FERRO_HOST_ANIM_PROP_TRANSLATE_X  = 6,
    FERRO_HOST_ANIM_PROP_TRANSLATE_Y  = 7,
    FERRO_HOST_ANIM_PROP_SCALE_X      = 8,
    FERRO_HOST_ANIM_PROP_SCALE_Y      = 9,
    FERRO_HOST_ANIM_PROP_ROTATION_RAD = 10,
} FerroHostAnimProperty;

typedef enum FerroHostEasingKind {
    FERRO_HOST_EASING_LINEAR           = 0,
    FERRO_HOST_EASING_EASE_IN_QUAD     = 1,
    FERRO_HOST_EASING_EASE_OUT_QUAD    = 2,
    FERRO_HOST_EASING_EASE_IN_OUT_QUAD = 3,
    FERRO_HOST_EASING_EASE_IN_CUBIC    = 4,
    FERRO_HOST_EASING_EASE_OUT_CUBIC   = 5,
    FERRO_HOST_EASING_EASE_IN_OUT_CUBIC = 6,
    FERRO_HOST_EASING_EASE_OUT_EXPO    = 7,
} FerroHostEasingKind;

/* ============================================================================
 * 5. Configuration & Output Structs
 * ============================================================================ */

typedef struct FerroHostWindowDesc {
    uint32_t       struct_size;
    uint32_t       flags;
    const uint8_t* title_utf8;
    uint32_t       title_len;
    uint32_t       decorations;
    float          width;
    float          height;
    float          min_width;
    float          min_height;
    float          max_width;
    float          max_height;
    int32_t        x;
    int32_t        y;
    uint32_t       initial_state;
    uint32_t       _reserved;
} FerroHostWindowDesc;

typedef struct FerroHostWindowMetrics {
    float    logical_width;
    float    logical_height;
    uint32_t physical_width;
    uint32_t physical_height;
    float    scale_factor;
    float    desktop_scaling;
    int32_t  pos_x;
    int32_t  pos_y;
    uint32_t window_state;
    uint32_t flags;
} FerroHostWindowMetrics;

typedef struct FerroHostRawHandles {
    uint32_t window_kind;
    uint32_t display_kind;
    uint64_t window_ptr;
    uint64_t extra_ptr;
    uint64_t display_ptr;
} FerroHostRawHandles;

typedef struct FerroHostScreenInfo {
    int32_t  bounds_x;
    int32_t  bounds_y;
    int32_t  bounds_w;
    int32_t  bounds_h;
    int32_t  work_x;
    int32_t  work_y;
    int32_t  work_w;
    int32_t  work_h;
    float    scaling;
    uint32_t is_primary;
    uint32_t orientation;
    uint32_t _pad;
} FerroHostScreenInfo;

typedef struct FerroHostRendererConfig {
    uint32_t struct_size;
    uint32_t flags;
    uint64_t max_gpu_cache_bytes;
} FerroHostRendererConfig;

enum {
    FERRO_HOST_COMPOSITOR_FLAG_DISABLE_DIRTY_RECTS = 1u << 0,
    FERRO_HOST_COMPOSITOR_FLAG_DISABLE_OCCLUSION   = 1u << 1,
    FERRO_HOST_COMPOSITOR_FLAG_FORCE_FULL_REDRAW   = 1u << 2,
};

typedef struct FerroHostCompositorConfig {
    uint32_t struct_size;
    uint32_t flags;
    uint32_t max_dirty_rects;
    uint32_t _reserved;
} FerroHostCompositorConfig;

typedef struct FerroHostFrameStats {
    uint32_t dirty_rect_count;
    uint32_t visuals_rendered;
    uint32_t visuals_culled;
    uint32_t draw_ops_executed;
    uint64_t frame_time_us;
    uint32_t active_animations;
    uint32_t full_redraw;
} FerroHostFrameStats;

typedef struct FerroHostHitResult {
    uint32_t visual_id;
    uint32_t _pad;
    uint64_t user_tag;
    float    local_x;
    float    local_y;
} FerroHostHitResult;

typedef struct FerroHostRectF {
    float x;
    float y;
    float width;
    float height;
} FerroHostRectF;

typedef struct FerroHostTextMetrics {
    float    width;
    float    height;
    float    ascent;
    float    descent;
    float    line_height;
    uint32_t line_count;
} FerroHostTextMetrics;

enum {
    FERRO_HOST_INSETS_FLAG_EDGE_TO_EDGE       = 1u << 0,
    FERRO_HOST_INSETS_FLAG_SYSTEM_BAR_VISIBLE = 1u << 1,
    FERRO_HOST_INSETS_FLAG_INPUT_PANE_OPEN    = 1u << 2,
};

typedef struct FerroHostInsets {
    uint32_t struct_size;
    uint32_t flags;
    float    safe_left;
    float    safe_top;
    float    safe_right;
    float    safe_bottom;
    float    ime_x;
    float    ime_y;
    float    ime_width;
    float    ime_height;
    uint32_t system_bar_rgba8;
    uint32_t _reserved;
} FerroHostInsets;

enum {
    FERRO_HOST_TEXT_INPUT_FLAG_MULTILINE        = 1u << 0,
    FERRO_HOST_TEXT_INPUT_FLAG_LOWERCASE        = 1u << 1,
    FERRO_HOST_TEXT_INPUT_FLAG_UPPERCASE        = 1u << 2,
    FERRO_HOST_TEXT_INPUT_FLAG_AUTO_CAP         = 1u << 3,
    FERRO_HOST_TEXT_INPUT_FLAG_SENSITIVE        = 1u << 4,
    FERRO_HOST_TEXT_INPUT_FLAG_HAS_SUGGESTIONS  = 1u << 5,
    FERRO_HOST_TEXT_INPUT_FLAG_SHOW_SUGGESTIONS = 1u << 6,
};

typedef struct FerroHostTextInputOptions {
    uint32_t struct_size;
    uint32_t content_type;
    uint32_t return_key_type;
    uint32_t flags;
    float    caret_x;
    float    caret_y;
    float    caret_w;
    float    caret_h;
} FerroHostTextInputOptions;

enum {
    FERRO_HOST_THEME_FLAG_DARK                 = 1u << 0,
    FERRO_HOST_THEME_FLAG_HIGH_CONTRAST        = 1u << 1,
    FERRO_HOST_THEME_FLAG_REDUCED_MOTION       = 1u << 2,
    FERRO_HOST_THEME_FLAG_TRANSPARENCY_ENABLED = 1u << 3,
    FERRO_HOST_THEME_FLAG_BOLD_TEXT            = 1u << 4,
    FERRO_HOST_THEME_FLAG_AUTO_HIDE_SCROLLBARS = 1u << 5,
    FERRO_HOST_THEME_FLAG_ENERGY_SAVER         = 1u << 6,
};

typedef struct FerroHostThemeInfo {
    uint32_t struct_size;
    uint32_t flags;
    uint32_t accent_rgba8;
    uint32_t accent2_rgba8;
    uint32_t accent3_rgba8;
    float    text_scale_factor;
    uint32_t contrast_level;
    uint32_t _reserved;
} FerroHostThemeInfo;

typedef enum FerroHostFileDialogKind {
    FERRO_HOST_FILE_DIALOG_OPEN_FILE   = 0,
    FERRO_HOST_FILE_DIALOG_OPEN_FILES  = 1,
    FERRO_HOST_FILE_DIALOG_SAVE_FILE   = 2,
    FERRO_HOST_FILE_DIALOG_PICK_FOLDER = 3,
} FerroHostFileDialogKind;

typedef struct FerroHostFileDialogDesc {
    uint32_t       struct_size;
    uint32_t       kind;
    uint32_t       flags;
    uint32_t       title_len;
    const uint8_t* title_utf8;
    const uint8_t* suggested_name_utf8;
    uint32_t       suggested_name_len;
    uint32_t       filters_len;
    const uint8_t* filters_utf8;
    const uint8_t* initial_dir_utf8;
    uint32_t       initial_dir_len;
    uint32_t       _reserved;
} FerroHostFileDialogDesc;

/* Marquee hit-test modes (`target_hit_test_rect`). */
typedef enum FerroHostHitTestRectMode {
    FERRO_HOST_HIT_TEST_RECT_WINDOW   = 0,
    FERRO_HOST_HIT_TEST_RECT_CROSSING = 1,
} FerroHostHitTestRectMode;

/* Host C ABI v1.5 zero-copy external texture enums & flags. */
typedef enum FerroHostExternalTextureHandleKind {
    FERRO_HOST_EXT_TEX_HANDLE_NONE               = 0,
    FERRO_HOST_EXT_TEX_HANDLE_IOSURFACE          = 1,
    FERRO_HOST_EXT_TEX_HANDLE_DMABUF             = 2,
    FERRO_HOST_EXT_TEX_HANDLE_AHARDWAREBUFFER    = 3,
    FERRO_HOST_EXT_TEX_HANDLE_DXGI_SHARED_HANDLE = 4,
    FERRO_HOST_EXT_TEX_HANDLE_DAWN_SHARED_MEMORY = 5,
    FERRO_HOST_EXT_TEX_HANDLE_SAME_DEVICE_VIEW   = 6,
    FERRO_HOST_EXT_TEX_HANDLE_WEBGPU_VIDEO_FRAME = 7,
} FerroHostExternalTextureHandleKind;

typedef enum FerroHostExternalPixelFormat {
    FERRO_HOST_EXT_TEX_FORMAT_UNKNOWN = 0,
    FERRO_HOST_EXT_TEX_FORMAT_RGBA8   = 1,
    FERRO_HOST_EXT_TEX_FORMAT_BGRA8   = 2,
    FERRO_HOST_EXT_TEX_FORMAT_NV12    = 3,
    FERRO_HOST_EXT_TEX_FORMAT_P010    = 4,
    FERRO_HOST_EXT_TEX_FORMAT_RGBA16F = 5,
} FerroHostExternalPixelFormat;

typedef enum FerroHostExternalColorSpace {
    FERRO_HOST_EXT_TEX_COLOR_SRGB              = 0,
    FERRO_HOST_EXT_TEX_COLOR_BT601_LIMITED     = 1,
    FERRO_HOST_EXT_TEX_COLOR_BT601_FULL        = 2,
    FERRO_HOST_EXT_TEX_COLOR_BT709_LIMITED     = 3,
    FERRO_HOST_EXT_TEX_COLOR_BT709_FULL        = 4,
    FERRO_HOST_EXT_TEX_COLOR_BT2020_PQ_LIMITED = 5,
    FERRO_HOST_EXT_TEX_COLOR_BT2020_PQ_FULL    = 6,
} FerroHostExternalColorSpace;

typedef enum FerroHostExternalFenceKind {
    FERRO_HOST_EXT_TEX_FENCE_NONE                 = 0,
    FERRO_HOST_EXT_TEX_FENCE_METAL_SHARED_EVENT   = 1,
    FERRO_HOST_EXT_TEX_FENCE_SYNC_FD              = 2,
    FERRO_HOST_EXT_TEX_FENCE_DXGI_KEYED_MUTEX     = 3,
    FERRO_HOST_EXT_TEX_FENCE_D3D12_FENCE_NT_HANDLE = 4,
    FERRO_HOST_EXT_TEX_FENCE_DAWN_SHARED_FENCE    = 5,
} FerroHostExternalFenceKind;

enum {
    FERRO_HOST_EXT_TEX_FLAG_NONE                = 0u,
    FERRO_HOST_EXT_TEX_FLAG_PREMULTIPLIED_ALPHA = 1u << 0,
    FERRO_HOST_EXT_TEX_FLAG_IS_INITIALIZED      = 1u << 1,
    FERRO_HOST_EXT_TEX_FLAG_USES_KEYED_MUTEX    = 1u << 2,
    FERRO_HOST_EXT_TEX_FLAG_UNFILTERABLE_PLANAR = 1u << 3,
    FERRO_HOST_EXT_TEX_FLAG_ORIGIN_BOTTOM_LEFT  = 1u << 4,
    FERRO_HOST_EXT_TEX_FLAG_FLIP_X              = 1u << 5,
    FERRO_HOST_EXT_TEX_FLAG_FLIP_Y              = 1u << 6,
    FERRO_HOST_EXT_TEX_FLAG_ROTATION_90         = 1u << 7,
    FERRO_HOST_EXT_TEX_FLAG_ROTATION_180        = 2u << 7,
    FERRO_HOST_EXT_TEX_FLAG_ROTATION_270        = 3u << 7,
    FERRO_HOST_EXT_TEX_FLAG_ROTATION_MASK       = 3u << 7,
};

/* Frozen 96-byte, 8-byte aligned, zero-padding descriptor for Host C ABI v1.5 zero-copy
 * external texture import (`ferro_host_external_texture_import` / `update_lease`). */
typedef struct FerroHostExternalTextureDesc {
    uint32_t struct_size;            /* offset 0  (4) — must be 96 */
    uint32_t handle_kind;            /* offset 4  (4) */
    uint32_t pixel_format;           /* offset 8  (4) */
    uint32_t color_space;            /* offset 12 (4) */
    uint32_t width;                  /* offset 16 (4) */
    uint32_t height;                 /* offset 20 (4) */
    uint64_t primary_handle;         /* offset 24 (8) */
    uint64_t secondary_handle;       /* offset 32 (8) */
    uint32_t primary_stride;         /* offset 40 (4) */
    uint32_t secondary_stride;       /* offset 44 (4) */
    uint32_t drm_fourcc;             /* offset 48 (4) */
    uint32_t fence_kind;             /* offset 52 (4) */
    uint64_t drm_modifier;           /* offset 56 (8) */
    uint64_t fence_handle;           /* offset 64 (8) */
    uint64_t acquire_key;            /* offset 72 (8) */
    uint64_t release_key;            /* offset 80 (8) */
    float    hdr_max_luminance_nits; /* offset 88 (4) */
    uint32_t flags;                  /* offset 92 (4) */
} FerroHostExternalTextureDesc;

/* ============================================================================
 * 6. Versioned Function-Pointer API Table (FerroHostApi)
 * ============================================================================ */

typedef struct FerroHostApi {
    uint32_t abi_version;
    uint32_t struct_size;

    /* 1..3: Capabilities, Handle Lifetime & Diagnostics */
    uint64_t (*capabilities)(void);
    void (*release_any)(FerroHostHandle handle);
    uint32_t (*last_error_utf8)(uint8_t* out_buf, uint32_t capacity);

    /* 4..7: Event Loop & 'FHE1' Event Ring */
    FerroHostStatus (*event_loop_create)(uint32_t window_backend, FerroHostHandle* out_loop);
    FerroHostStatus (*event_loop_pump)(
        FerroHostHandle loop,
        uint32_t timeout_ms,
        uint8_t* out_ring,
        uint32_t ring_capacity,
        uint32_t* out_bytes_written);
    FerroHostStatus (*event_loop_wake)(FerroHostHandle loop);
    FerroHostStatus (*event_loop_post_user_event)(FerroHostHandle loop, uint64_t tag, uint64_t payload);

    /* 8..28: Windows, Raw Handles, Screens & Clipboard */
    FerroHostStatus (*window_create)(
        FerroHostHandle loop,
        const FerroHostWindowDesc* desc,
        FerroHostHandle* out_window);
    FerroHostStatus (*window_show)(FerroHostHandle win);
    FerroHostStatus (*window_hide)(FerroHostHandle win);
    FerroHostStatus (*window_set_title_utf8)(FerroHostHandle win, const uint8_t* utf8, uint32_t len);
    FerroHostStatus (*window_set_size)(FerroHostHandle win, float width, float height);
    FerroHostStatus (*window_set_position)(FerroHostHandle win, int32_t x, int32_t y);
    FerroHostStatus (*window_set_state)(FerroHostHandle win, uint32_t state);
    FerroHostStatus (*window_set_decorations)(FerroHostHandle win, uint32_t decorations);
    FerroHostStatus (*window_set_topmost)(FerroHostHandle win, uint32_t topmost);
    FerroHostStatus (*window_set_enabled)(FerroHostHandle win, uint32_t enabled);
    FerroHostStatus (*window_set_parent)(FerroHostHandle win, FerroHostHandle parent_win);
    FerroHostStatus (*window_set_cursor)(FerroHostHandle win, uint32_t standard_cursor);
    FerroHostStatus (*window_set_custom_cursor_rgba)(
        FerroHostHandle win,
        uint32_t width,
        uint32_t height,
        int32_t hotspot_x,
        int32_t hotspot_y,
        const uint8_t* rgba,
        uint32_t rgba_len);
    FerroHostStatus (*window_set_icon_rgba)(
        FerroHostHandle win,
        uint32_t width,
        uint32_t height,
        const uint8_t* rgba,
        uint32_t rgba_len);
    FerroHostStatus (*window_set_ime_rect)(FerroHostHandle win, float x, float y, float width, float height);
    FerroHostStatus (*window_request_redraw)(FerroHostHandle win);
    FerroHostStatus (*window_get_metrics)(FerroHostHandle win, FerroHostWindowMetrics* out_metrics);
    FerroHostStatus (*window_get_raw_handles)(FerroHostHandle win, FerroHostRawHandles* out_handles);
    FerroHostStatus (*screens_enumerate)(
        FerroHostHandle loop,
        FerroHostScreenInfo* out_screens,
        uint32_t cap,
        uint32_t* out_count);
    FerroHostStatus (*clipboard_get_text_utf8)(
        FerroHostHandle loop,
        uint8_t* out_buf,
        uint32_t cap,
        uint32_t* out_len);
    FerroHostStatus (*clipboard_set_text_utf8)(FerroHostHandle loop, const uint8_t* utf8, uint32_t len);

    /* 29..39: Renderer, Retained Compositor, Targets & 'FHS1' Ring */
    FerroHostStatus (*renderer_create)(
        uint32_t render_backend,
        const FerroHostRendererConfig* cfg,
        FerroHostHandle* out_renderer);
    FerroHostStatus (*renderer_get_backend)(FerroHostHandle renderer, uint32_t* out_backend);
    FerroHostStatus (*compositor_create)(
        FerroHostHandle renderer,
        const FerroHostCompositorConfig* cfg,
        FerroHostHandle* out_compositor);
    FerroHostStatus (*target_create_for_window)(
        FerroHostHandle compositor,
        FerroHostHandle window,
        FerroHostHandle* out_target);
    FerroHostStatus (*target_create_offscreen)(
        FerroHostHandle compositor,
        uint32_t width,
        uint32_t height,
        float scale,
        FerroHostHandle* out_target);
    FerroHostStatus (*target_resize)(FerroHostHandle target, uint32_t width, uint32_t height, float scale);
    FerroHostStatus (*compositor_submit_ring)(
        FerroHostHandle compositor,
        FerroHostHandle target,
        const uint8_t* ring_ptr,
        uint32_t ring_bytes);
    FerroHostStatus (*compositor_render_frame)(
        FerroHostHandle compositor,
        FerroHostHandle target,
        double timestamp_sec,
        FerroHostFrameStats* out_stats);
    FerroHostStatus (*target_read_pixels_rgba)(
        FerroHostHandle target,
        uint8_t* out_rgba,
        uint32_t capacity,
        uint32_t* out_w,
        uint32_t* out_h,
        uint32_t* out_stride);
    FerroHostStatus (*target_encode_png)(
        FerroHostHandle target,
        uint8_t* out_png,
        uint32_t capacity,
        uint32_t* out_len);
    FerroHostStatus (*target_hit_test_point)(
        FerroHostHandle target,
        float x,
        float y,
        FerroHostHitResult* out_hits,
        uint32_t cap,
        uint32_t* out_count);

    /* 40..48: Bitmaps, Geometries, Text Measurement & Glyph Runs */
    FerroHostStatus (*bitmap_create_rgba)(
        FerroHostHandle renderer,
        uint32_t width,
        uint32_t height,
        uint32_t stride,
        const uint8_t* rgba,
        uint32_t rgba_len,
        FerroHostHandle* out_bitmap);
    FerroHostStatus (*bitmap_decode)(
        FerroHostHandle renderer,
        const uint8_t* encoded_bytes,
        uint32_t encoded_len,
        FerroHostHandle* out_bitmap);
    FerroHostStatus (*bitmap_get_size)(FerroHostHandle bitmap, uint32_t* out_width, uint32_t* out_height);
    FerroHostStatus (*geometry_create_path)(
        FerroHostHandle renderer,
        const uint8_t* verbs,
        uint32_t verb_count,
        const float* coords,
        uint32_t coord_count,
        uint32_t fill_rule,
        FerroHostHandle* out_geometry);
    FerroHostStatus (*geometry_combine)(
        FerroHostHandle renderer,
        FerroHostHandle geom_a,
        FerroHostHandle geom_b,
        uint32_t combine_mode,
        FerroHostHandle* out_geometry);
    FerroHostStatus (*geometry_hit_test)(
        FerroHostHandle geometry,
        float x,
        float y,
        float stroke_width,
        uint32_t* out_hit);
    FerroHostStatus (*geometry_get_bounds)(FerroHostHandle geometry, FerroHostRectF* out_bounds);
    FerroHostStatus (*text_measure_utf8)(
        FerroHostHandle renderer,
        const uint8_t* family_utf8,
        uint32_t family_len,
        float font_size,
        uint32_t weight,
        uint32_t slant,
        const uint8_t* text_utf8,
        uint32_t text_len,
        float max_width,
        FerroHostTextMetrics* out_metrics);
    FerroHostStatus (*glyph_run_create_utf8)(
        FerroHostHandle renderer,
        const uint8_t* family_utf8,
        uint32_t family_len,
        float font_size,
        uint32_t weight,
        uint32_t slant,
        const uint8_t* text_utf8,
        uint32_t text_len,
        FerroHostHandle* out_glyph_run);

    /* 49..51: Declarative Visual Animations */
    FerroHostStatus (*animation_start_scalar)(
        FerroHostHandle compositor,
        FerroHostHandle target,
        uint32_t visual_id,
        uint32_t property_id,
        float from,
        float to,
        double duration_sec,
        uint32_t easing_kind);
    FerroHostStatus (*animation_start_spring)(
        FerroHostHandle compositor,
        FerroHostHandle target,
        uint32_t visual_id,
        uint32_t property_id,
        float from,
        float to,
        float initial_velocity,
        float stiffness,
        float damping,
        float mass);
    FerroHostStatus (*animation_stop)(
        FerroHostHandle compositor,
        FerroHostHandle target,
        uint32_t visual_id,
        uint32_t property_id);

    /* 52..61: Additive Windowing, Chrome, Font & Positioned GlyphRun Extensions */
    FerroHostStatus (*window_activate)(FerroHostHandle win);
    FerroHostStatus (*window_set_ime_active)(FerroHostHandle win, uint32_t active);
    FerroHostStatus (*window_set_size_constraints)(
        FerroHostHandle win,
        float min_w,
        float min_h,
        float max_w,
        float max_h);
    FerroHostStatus (*window_set_opacity)(FerroHostHandle win, float opacity);
    FerroHostStatus (*window_set_chrome_flags)(FerroHostHandle win, uint32_t mask, uint32_t values);
    FerroHostStatus (*window_set_z_order)(FerroHostHandle win, uint32_t mode);
    FerroHostStatus (*window_point_to_screen)(
        FerroHostHandle win,
        float client_x,
        float client_y,
        int32_t* out_screen_x,
        int32_t* out_screen_y);
    FerroHostStatus (*window_begin_move_drag)(FerroHostHandle win);
    FerroHostStatus (*font_load_bytes)(
        FerroHostHandle renderer,
        const uint8_t* data,
        uint32_t len,
        uint32_t face_index,
        FerroHostHandle* out_font);
    FerroHostStatus (*glyph_run_create_positioned)(
        FerroHostHandle renderer,
        FerroHostHandle font_handle,
        float font_size,
        const uint16_t* glyph_ids,
        const float* advances,
        const float* offsets_xy,
        uint32_t glyph_count,
        float baseline_x,
        float baseline_y,
        FerroHostHandle* out_glyph_run);

    /* 62..64: Additive Fused Frame Submit+Render, External Raw Surface & Batch Destroy */
    FerroHostStatus (*compositor_submit_and_render_ring)(
        FerroHostHandle compositor,
        FerroHostHandle target,
        const uint8_t* ring_ptr,
        uint32_t ring_bytes,
        double timestamp_sec,
        FerroHostFrameStats* out_stats);
    FerroHostStatus (*target_create_for_raw_handle)(
        FerroHostHandle compositor,
        const FerroHostRawHandles* raw_handles,
        uint32_t width,
        uint32_t height,
        float scale,
        FerroHostHandle* out_target);
    FerroHostStatus (*destroy_batch)(
        const FerroHostHandle* handles,
        uint32_t count);

    /* 65..74: Additive Mobile, Browser & Native Platform Integration Extensions (v1.3) */
    FerroHostStatus (*target_set_raw_handle)(
        FerroHostHandle target,
        const FerroHostRawHandles* raw_handles,
        uint32_t width,
        uint32_t height,
        float scale);
    FerroHostStatus (*event_loop_inject_events)(
        FerroHostHandle loop,
        const FerroHostEventRecord* events,
        uint32_t count);
    FerroHostStatus (*window_get_insets)(
        FerroHostHandle win,
        FerroHostInsets* out_insets);
    FerroHostStatus (*window_set_text_input_options)(
        FerroHostHandle win,
        const FerroHostTextInputOptions* options);
    FerroHostStatus (*platform_get_theme)(
        FerroHostHandle loop,
        FerroHostThemeInfo* out_theme);
    FerroHostStatus (*window_set_back_handled)(
        FerroHostHandle win,
        uint32_t can_go_back);
    FerroHostStatus (*platform_launch_uri_utf8)(
        FerroHostHandle loop,
        const uint8_t* uri_utf8,
        uint32_t uri_len);
    FerroHostStatus (*window_haptic_feedback)(
        FerroHostHandle win,
        uint32_t action_code,
        uint32_t feedback_type);
    FerroHostStatus (*platform_open_file_dialog_async)(
        FerroHostHandle loop,
        FerroHostHandle owner_window,
        const FerroHostFileDialogDesc* desc,
        uint64_t* out_request_id);
    FerroHostStatus (*async_result_read)(
        FerroHostHandle loop,
        uint64_t request_id,
        uint8_t* out_buf,
        uint32_t cap,
        uint32_t* out_len);

    /* 75..76: Additive In-Place Bitmap Update & Retained DisplayList Extensions (v1.4) */
    FerroHostStatus (*bitmap_update_rgba)(
        FerroHostHandle renderer,
        FerroHostHandle bitmap,
        uint32_t x,
        uint32_t y,
        uint32_t width,
        uint32_t height,
        uint32_t stride_bytes,
        const uint8_t* rgba,
        uint32_t rgba_len);
    FerroHostStatus (*display_list_create_from_ring)(
        FerroHostHandle compositor,
        const uint8_t* ring_ptr,
        uint32_t ring_bytes,
        FerroHostHandle* out_display_list);

    /* 77..80: Additive Zero-Copy External Texture & Marquee Hit-Test Rect Extensions (v1.5) */
    FerroHostStatus (*external_texture_import)(
        FerroHostHandle renderer,
        const FerroHostExternalTextureDesc* desc,
        FerroHostHandle* out_bitmap);
    FerroHostStatus (*external_texture_update_lease)(
        FerroHostHandle renderer,
        FerroHostHandle bitmap,
        const FerroHostExternalTextureDesc* desc);
    FerroHostStatus (*external_texture_release)(
        FerroHostHandle renderer,
        FerroHostHandle bitmap);
    FerroHostStatus (*target_hit_test_rect)(
        FerroHostHandle target,
        float x,
        float y,
        float width,
        float height,
        uint32_t crossing_mode,
        FerroHostHitResult* out_hits,
        uint32_t capacity,
        uint32_t* out_total);
} FerroHostApi;

#if defined(__cplusplus) && (__cplusplus >= 201103L)
#define FERRO_HOST_STATIC_ASSERT(cond, msg) static_assert((cond), msg)
#elif defined(__STDC_VERSION__) && (__STDC_VERSION__ >= 201112L)
#define FERRO_HOST_STATIC_ASSERT(cond, msg) _Static_assert((cond), msg)
#endif

#ifdef FERRO_HOST_STATIC_ASSERT
FERRO_HOST_STATIC_ASSERT(sizeof(FerroHostExternalTextureDesc) == 96,
                         "FerroHostExternalTextureDesc must be 96 bytes");
FERRO_HOST_STATIC_ASSERT(offsetof(FerroHostExternalTextureDesc, primary_handle) == 24,
                         "FerroHostExternalTextureDesc.primary_handle offset must be 24");
FERRO_HOST_STATIC_ASSERT(offsetof(FerroHostExternalTextureDesc, drm_modifier) == 56,
                         "FerroHostExternalTextureDesc.drm_modifier offset must be 56");
FERRO_HOST_STATIC_ASSERT(offsetof(FerroHostExternalTextureDesc, hdr_max_luminance_nits) == 88,
                         "FerroHostExternalTextureDesc.hdr_max_luminance_nits offset must be 88");
FERRO_HOST_STATIC_ASSERT(offsetof(FerroHostExternalTextureDesc, flags) == 92,
                         "FerroHostExternalTextureDesc.flags offset must be 92");
FERRO_HOST_STATIC_ASSERT(sizeof(FerroHostApi) == 8 + 80 * sizeof(void*),
                         "FerroHostApi must match 8 + 80 function pointer slots");
#undef FERRO_HOST_STATIC_ASSERT
#endif

/* ============================================================================
 * 7. Direct Exported C Entry Points
 * ============================================================================ */

const FerroHostApi* ferro_host_get_api(uint32_t abi_version);
uint64_t            ferro_host_capabilities(void);
void                ferro_host_release_any(FerroHostHandle handle);
uint32_t            ferro_host_last_error_utf8(uint8_t* out_buf, uint32_t capacity);

FerroHostStatus ferro_host_event_loop_create(uint32_t window_backend, FerroHostHandle* out_loop);
FerroHostStatus ferro_host_event_loop_pump(
    FerroHostHandle loop,
    uint32_t timeout_ms,
    uint8_t* out_ring,
    uint32_t ring_capacity,
    uint32_t* out_bytes_written);
FerroHostStatus ferro_host_event_loop_wake(FerroHostHandle loop);
FerroHostStatus ferro_host_event_loop_post_user_event(FerroHostHandle loop, uint64_t tag, uint64_t payload);

FerroHostStatus ferro_host_window_create(
    FerroHostHandle loop,
    const FerroHostWindowDesc* desc,
    FerroHostHandle* out_window);
FerroHostStatus ferro_host_window_show(FerroHostHandle win);
FerroHostStatus ferro_host_window_hide(FerroHostHandle win);
FerroHostStatus ferro_host_window_set_title_utf8(FerroHostHandle win, const uint8_t* utf8, uint32_t len);
FerroHostStatus ferro_host_window_set_size(FerroHostHandle win, float width, float height);
FerroHostStatus ferro_host_window_set_position(FerroHostHandle win, int32_t x, int32_t y);
FerroHostStatus ferro_host_window_set_state(FerroHostHandle win, uint32_t state);
FerroHostStatus ferro_host_window_set_decorations(FerroHostHandle win, uint32_t decorations);
FerroHostStatus ferro_host_window_set_topmost(FerroHostHandle win, uint32_t topmost);
FerroHostStatus ferro_host_window_set_enabled(FerroHostHandle win, uint32_t enabled);
FerroHostStatus ferro_host_window_set_parent(FerroHostHandle win, FerroHostHandle parent_win);
FerroHostStatus ferro_host_window_set_cursor(FerroHostHandle win, uint32_t standard_cursor);
FerroHostStatus ferro_host_window_set_custom_cursor_rgba(
    FerroHostHandle win,
    uint32_t width,
    uint32_t height,
    int32_t hotspot_x,
    int32_t hotspot_y,
    const uint8_t* rgba,
    uint32_t rgba_len);
FerroHostStatus ferro_host_window_set_icon_rgba(
    FerroHostHandle win,
    uint32_t width,
    uint32_t height,
    const uint8_t* rgba,
    uint32_t rgba_len);
FerroHostStatus ferro_host_window_set_ime_rect(FerroHostHandle win, float x, float y, float width, float height);
FerroHostStatus ferro_host_window_request_redraw(FerroHostHandle win);
FerroHostStatus ferro_host_window_get_metrics(FerroHostHandle win, FerroHostWindowMetrics* out_metrics);
FerroHostStatus ferro_host_window_get_raw_handles(FerroHostHandle win, FerroHostRawHandles* out_handles);
FerroHostStatus ferro_host_screens_enumerate(
    FerroHostHandle loop,
    FerroHostScreenInfo* out_screens,
    uint32_t cap,
    uint32_t* out_count);
FerroHostStatus ferro_host_clipboard_get_text_utf8(
    FerroHostHandle loop,
    uint8_t* out_buf,
    uint32_t cap,
    uint32_t* out_len);
FerroHostStatus ferro_host_clipboard_set_text_utf8(FerroHostHandle loop, const uint8_t* utf8, uint32_t len);

FerroHostStatus ferro_host_renderer_create(
    uint32_t render_backend,
    const FerroHostRendererConfig* cfg,
    FerroHostHandle* out_renderer);
FerroHostStatus ferro_host_renderer_get_backend(FerroHostHandle renderer, uint32_t* out_backend);
FerroHostStatus ferro_host_compositor_create(
    FerroHostHandle renderer,
    const FerroHostCompositorConfig* cfg,
    FerroHostHandle* out_compositor);
FerroHostStatus ferro_host_target_create_for_window(
    FerroHostHandle compositor,
    FerroHostHandle window,
    FerroHostHandle* out_target);
FerroHostStatus ferro_host_target_create_offscreen(
    FerroHostHandle compositor,
    uint32_t width,
    uint32_t height,
    float scale,
    FerroHostHandle* out_target);
FerroHostStatus ferro_host_target_resize(FerroHostHandle target, uint32_t width, uint32_t height, float scale);
FerroHostStatus ferro_host_compositor_submit_ring(
    FerroHostHandle compositor,
    FerroHostHandle target,
    const uint8_t* ring_ptr,
    uint32_t ring_bytes);
FerroHostStatus ferro_host_compositor_render_frame(
    FerroHostHandle compositor,
    FerroHostHandle target,
    double timestamp_sec,
    FerroHostFrameStats* out_stats);
FerroHostStatus ferro_host_target_read_pixels_rgba(
    FerroHostHandle target,
    uint8_t* out_rgba,
    uint32_t capacity,
    uint32_t* out_w,
    uint32_t* out_h,
    uint32_t* out_stride);
FerroHostStatus ferro_host_target_encode_png(
    FerroHostHandle target,
    uint8_t* out_png,
    uint32_t capacity,
    uint32_t* out_len);
FerroHostStatus ferro_host_target_hit_test_point(
    FerroHostHandle target,
    float x,
    float y,
    FerroHostHitResult* out_hits,
    uint32_t cap,
    uint32_t* out_count);

FerroHostStatus ferro_host_bitmap_create_rgba(
    FerroHostHandle renderer,
    uint32_t width,
    uint32_t height,
    uint32_t stride,
    const uint8_t* rgba,
    uint32_t rgba_len,
    FerroHostHandle* out_bitmap);
FerroHostStatus ferro_host_bitmap_decode(
    FerroHostHandle renderer,
    const uint8_t* encoded_bytes,
    uint32_t encoded_len,
    FerroHostHandle* out_bitmap);
FerroHostStatus ferro_host_bitmap_get_size(FerroHostHandle bitmap, uint32_t* out_width, uint32_t* out_height);
FerroHostStatus ferro_host_geometry_create_path(
    FerroHostHandle renderer,
    const uint8_t* verbs,
    uint32_t verb_count,
    const float* coords,
    uint32_t coord_count,
    uint32_t fill_rule,
    FerroHostHandle* out_geometry);
FerroHostStatus ferro_host_geometry_combine(
    FerroHostHandle renderer,
    FerroHostHandle geom_a,
    FerroHostHandle geom_b,
    uint32_t combine_mode,
    FerroHostHandle* out_geometry);
FerroHostStatus ferro_host_geometry_hit_test(
    FerroHostHandle geometry,
    float x,
    float y,
    float stroke_width,
    uint32_t* out_hit);
FerroHostStatus ferro_host_geometry_get_bounds(FerroHostHandle geometry, FerroHostRectF* out_bounds);
FerroHostStatus ferro_host_text_measure_utf8(
    FerroHostHandle renderer,
    const uint8_t* family_utf8,
    uint32_t family_len,
    float font_size,
    uint32_t weight,
    uint32_t slant,
    const uint8_t* text_utf8,
    uint32_t text_len,
    float max_width,
    FerroHostTextMetrics* out_metrics);
FerroHostStatus ferro_host_glyph_run_create_utf8(
    FerroHostHandle renderer,
    const uint8_t* family_utf8,
    uint32_t family_len,
    float font_size,
    uint32_t weight,
    uint32_t slant,
    const uint8_t* text_utf8,
    uint32_t text_len,
    FerroHostHandle* out_glyph_run);

FerroHostStatus ferro_host_animation_start_scalar(
    FerroHostHandle compositor,
    FerroHostHandle target,
    uint32_t visual_id,
    uint32_t property_id,
    float from,
    float to,
    double duration_sec,
    uint32_t easing_kind);
FerroHostStatus ferro_host_animation_start_spring(
    FerroHostHandle compositor,
    FerroHostHandle target,
    uint32_t visual_id,
    uint32_t property_id,
    float from,
    float to,
    float initial_velocity,
    float stiffness,
    float damping,
    float mass);
FerroHostStatus ferro_host_animation_stop(
    FerroHostHandle compositor,
    FerroHostHandle target,
    uint32_t visual_id,
    uint32_t property_id);

FerroHostStatus ferro_host_window_activate(FerroHostHandle win);
FerroHostStatus ferro_host_window_set_ime_active(FerroHostHandle win, uint32_t active);
FerroHostStatus ferro_host_window_set_size_constraints(
    FerroHostHandle win,
    float min_w,
    float min_h,
    float max_w,
    float max_h);
FerroHostStatus ferro_host_window_set_opacity(FerroHostHandle win, float opacity);
FerroHostStatus ferro_host_window_set_chrome_flags(FerroHostHandle win, uint32_t mask, uint32_t values);
FerroHostStatus ferro_host_window_set_z_order(FerroHostHandle win, uint32_t mode);
FerroHostStatus ferro_host_window_point_to_screen(
    FerroHostHandle win,
    float client_x,
    float client_y,
    int32_t* out_screen_x,
    int32_t* out_screen_y);
FerroHostStatus ferro_host_window_begin_move_drag(FerroHostHandle win);
FerroHostStatus ferro_host_font_load_bytes(
    FerroHostHandle renderer,
    const uint8_t* data,
    uint32_t len,
    uint32_t face_index,
    FerroHostHandle* out_font);
FerroHostStatus ferro_host_glyph_run_create_positioned(
    FerroHostHandle renderer,
    FerroHostHandle font_handle,
    float font_size,
    const uint16_t* glyph_ids,
    const float* advances,
    const float* offsets_xy,
    uint32_t glyph_count,
    float baseline_x,
    float baseline_y,
    FerroHostHandle* out_glyph_run);
FerroHostStatus ferro_host_compositor_submit_and_render_ring(
    FerroHostHandle compositor,
    FerroHostHandle target,
    const uint8_t* ring_ptr,
    uint32_t ring_bytes,
    double timestamp_sec,
    FerroHostFrameStats* out_stats);
FerroHostStatus ferro_host_target_create_for_raw_handle(
    FerroHostHandle compositor,
    const FerroHostRawHandles* raw_handles,
    uint32_t width,
    uint32_t height,
    float scale,
    FerroHostHandle* out_target);
FerroHostStatus ferro_host_destroy_batch(
    const FerroHostHandle* handles,
    uint32_t count);

FerroHostStatus ferro_host_target_set_raw_handle(
    FerroHostHandle target,
    const FerroHostRawHandles* raw_handles,
    uint32_t width,
    uint32_t height,
    float scale);
FerroHostStatus ferro_host_event_loop_inject_events(
    FerroHostHandle loop,
    const FerroHostEventRecord* events,
    uint32_t count);
FerroHostStatus ferro_host_window_get_insets(
    FerroHostHandle win,
    FerroHostInsets* out_insets);
FerroHostStatus ferro_host_window_set_text_input_options(
    FerroHostHandle win,
    const FerroHostTextInputOptions* options);
FerroHostStatus ferro_host_platform_get_theme(
    FerroHostHandle loop,
    FerroHostThemeInfo* out_theme);
FerroHostStatus ferro_host_window_set_back_handled(
    FerroHostHandle win,
    uint32_t can_go_back);
FerroHostStatus ferro_host_platform_launch_uri_utf8(
    FerroHostHandle loop,
    const uint8_t* uri_utf8,
    uint32_t uri_len);
FerroHostStatus ferro_host_window_haptic_feedback(
    FerroHostHandle win,
    uint32_t action_code,
    uint32_t feedback_type);
FerroHostStatus ferro_host_platform_open_file_dialog_async(
    FerroHostHandle loop,
    FerroHostHandle owner_window,
    const FerroHostFileDialogDesc* desc,
    uint64_t* out_request_id);
FerroHostStatus ferro_host_async_result_read(
    FerroHostHandle loop,
    uint64_t request_id,
    uint8_t* out_buf,
    uint32_t cap,
    uint32_t* out_len);

FerroHostStatus ferro_host_bitmap_update_rgba(
    FerroHostHandle renderer,
    FerroHostHandle bitmap,
    uint32_t x,
    uint32_t y,
    uint32_t width,
    uint32_t height,
    uint32_t stride_bytes,
    const uint8_t* rgba,
    uint32_t rgba_len);
FerroHostStatus ferro_host_display_list_create_from_ring(
    FerroHostHandle compositor,
    const uint8_t* ring_ptr,
    uint32_t ring_bytes,
    FerroHostHandle* out_display_list);

FerroHostStatus ferro_host_external_texture_import(
    FerroHostHandle renderer,
    const FerroHostExternalTextureDesc* desc,
    FerroHostHandle* out_bitmap);
FerroHostStatus ferro_host_external_texture_update_lease(
    FerroHostHandle renderer,
    FerroHostHandle bitmap,
    const FerroHostExternalTextureDesc* desc);
FerroHostStatus ferro_host_external_texture_release(
    FerroHostHandle renderer,
    FerroHostHandle bitmap);
FerroHostStatus ferro_host_target_hit_test_rect(
    FerroHostHandle target,
    float x,
    float y,
    float width,
    float height,
    uint32_t crossing_mode,
    FerroHostHitResult* out_hits,
    uint32_t capacity,
    uint32_t* out_total);

#ifdef __cplusplus
}
#endif

#endif /* FERROUI_HOST_H */
