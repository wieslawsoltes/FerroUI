/* FerroUI Lean 4 C11 FFI Shim (docs/c-abi.md, docs/bindings-design.md).
 *
 * Bridges Lean 4.36.0's native C runtime (`lean/lean.h`) to FerroUI's C ABI (`libferroui_capi`):
 * - Dynamic loading via dlopen / LoadLibraryA (FERROUI_LIBRARY or platform default name)
 * - Flat cached function-pointer table resolved once at startup (zero lookup per call)
 * - Zero-copy UTF-8 String passing (`lean_string_cstr` + length)
 * - Zero-copy ByteArray frame commits (`ferro_frame_commit_bytes`)
 * - Mapped shared-memory FerroSignalTable with direct C11 atomic loads/stores
 * - Single trampoline per callback kind (events, timers, dispatcher, custom controls)
 * - Graceful FERRO_NOT_SUPPORTED (-12) naming `ferroui.json` for absent symbols in trimmed libs
 */

#include <lean/lean.h>

#include <stdbool.h>
#include <stdint.h>

#if defined(_WIN32)
   typedef void *ferro_lib_t;
   __declspec(dllimport) void * __stdcall LoadLibraryA(const char *lpLibFileName);
   __declspec(dllimport) void * __stdcall GetProcAddress(void *hModule, const char *lpProcName);
   __declspec(dllimport) int __stdcall QueryPerformanceFrequency(int64_t *lpFrequency);
   __declspec(dllimport) int __stdcall QueryPerformanceCounter(int64_t *lpPerformanceCount);
   extern void *malloc(size_t);
   extern void *calloc(size_t, size_t);
   extern void free(void *);
   extern void *memcpy(void *, const void *, size_t);
   extern char *getenv(const char *);
   static ferro_lib_t ferro_open_lib(const char *path) { return LoadLibraryA(path); }
   static void *ferro_load_sym(ferro_lib_t lib, const char *name) { return GetProcAddress(lib, name); }
#else
#  include <dlfcn.h>
#  include <stdlib.h>
#  include <string.h>
#  include <time.h>
   typedef void *ferro_lib_t;
   static ferro_lib_t ferro_open_lib(const char *path) { return dlopen(path, RTLD_NOW | RTLD_LOCAL); }
   static void *ferro_load_sym(ferro_lib_t lib, const char *name) { return dlsym(lib, name); }
#endif

#if defined(__STDC_NO_ATOMICS__) || defined(_MSC_VER)
#  define FERRO_ATOMIC_LOAD_ACQ(p) (*(volatile uint64_t *)(p))
#  define FERRO_ATOMIC_STORE_REL(p, v) (*(volatile uint64_t *)(p) = (v))
#  define FERRO_ATOMIC_OR_REL(p, m) (*(volatile uint64_t *)(p) |= (m))
#  define FERRO_ATOMIC_AND_ACQ_REL(p, m) ({ uint64_t _o = *(volatile uint64_t *)(p); *(volatile uint64_t *)(p) = _o & (m); _o; })
#else
#  include <stdatomic.h>
#  define FERRO_ATOMIC_LOAD_ACQ(p) atomic_load_explicit((_Atomic uint64_t *)(p), memory_order_acquire)
#  define FERRO_ATOMIC_STORE_REL(p, v) atomic_store_explicit((_Atomic uint64_t *)(p), (v), memory_order_release)
#  define FERRO_ATOMIC_OR_REL(p, m) atomic_fetch_or_explicit((_Atomic uint64_t *)(p), (m), memory_order_release)
#  define FERRO_ATOMIC_AND_ACQ_REL(p, m) atomic_fetch_and_explicit((_Atomic uint64_t *)(p), (m), memory_order_acq_rel)
#endif

typedef uint64_t FerroHandle;
typedef int32_t FerroStatus;

#define FERRO_OK 0
#define FERRO_ERROR (-1)
#define FERRO_NOT_SUPPORTED (-12)
#define FERRO_BUFFER_TOO_SMALL (-14)

typedef int64_t (*FerroStartFn)(int64_t token);
typedef int64_t (*FerroEventFn)(int64_t token, FerroHandle sender, int64_t arg);
typedef int64_t (*FerroEventDataFn)(void *user_data, FerroHandle sender, int64_t arg);
typedef void (*FerroReleaseFn)(void *user_data);
typedef void (*FerroPostDataFn)(void *user_data);
typedef int64_t (*FerroTimerFn)(int64_t token, int64_t elapsed);
typedef FerroStatus (*FerroCreateFn)(void *class_data, FerroHandle self);
typedef FerroStatus (*FerroLayoutFn)(void *data, FerroHandle self, double aw, double ah, double *w, double *h);
typedef FerroStatus (*FerroRenderFn)(void *data, FerroHandle self, int64_t context);
typedef FerroStatus (*FerroPointerFn)(void *data, FerroHandle self, int32_t kind, double x, double y, int64_t mods);

typedef struct {
    uint32_t layout;
    uint32_t capacity;
    uint64_t *values;
    uint64_t *versions;
    uint64_t *dirty;
    uint64_t *changed;
    const uint32_t *kinds;
} FerroSignalTable;

typedef struct {
    double left;
    double top;
    double right;
    double bottom;
} FerroBaseThickness;

typedef struct {
    int32_t (*abi_version)(void);
    int64_t (*api_fingerprint)(void);
    int64_t (*selection_fingerprint)(void);
    FerroStatus (*init)(void);
    const char *(*last_error)(void);
    FerroStatus (*last_error_code)(void);
    void (*clear_error)(void);
    bool (*is_ui_thread)(void);
    FerroStatus (*run_jobs)(void);
    int64_t (*type_id)(const char *, int64_t);
    int64_t (*property_id)(const char *, int64_t);
    int64_t (*event_id)(const char *, int64_t);
    FerroHandle (*create)(int64_t);
    FerroStatus (*retain)(FerroHandle);
    FerroStatus (*release)(FerroHandle);
    FerroStatus (*add_child)(FerroHandle, FerroHandle);
    FerroStatus (*remove_child)(FerroHandle, FerroHandle);
    FerroStatus (*clear)(FerroHandle, int64_t);
    FerroStatus (*show)(FerroHandle);
    FerroStatus (*close)(FerroHandle);
    FerroStatus (*focus)(FerroHandle);
    FerroStatus (*raise)(FerroHandle, int64_t);
    FerroStatus (*quit)(void);
    FerroStatus (*app_run)(const void *, FerroStartFn, int64_t);
    FerroStatus (*app_set_name)(const char *, int64_t);
    FerroStatus (*app_init_hosted)(int64_t);
    FerroStatus (*app_pump)(int64_t);
    FerroStatus (*post_data)(FerroPostDataFn, void *);
    FerroStatus (*set_f64)(FerroHandle, int64_t, double);
    FerroStatus (*set_i64)(FerroHandle, int64_t, int64_t);
    FerroStatus (*set_bool)(FerroHandle, int64_t, bool);
    FerroStatus (*set_handle)(FerroHandle, int64_t, FerroHandle);
    FerroStatus (*set_str)(FerroHandle, int64_t, const char *, int64_t);
    double (*get_f64_or)(FerroHandle, int64_t, double);
    int64_t (*get_i64_or)(FerroHandle, int64_t, int64_t);
    bool (*get_bool_or)(FerroHandle, int64_t, bool);
    FerroStatus (*get_handle)(FerroHandle, int64_t, FerroHandle *);
    FerroStatus (*get_str)(FerroHandle, int64_t, char *, int64_t, int64_t *);
    const char *(*get_cstr)(FerroHandle, int64_t);
    int64_t (*subscribe_data)(FerroHandle, int64_t, FerroEventDataFn, void *, FerroReleaseFn);
    FerroStatus (*unsubscribe)(int64_t);
    int64_t (*timer_start)(int64_t, FerroTimerFn, int64_t);
    FerroStatus (*timer_stop)(int64_t);
    double (*event_x)(FerroHandle);
    double (*event_y)(FerroHandle);
    int64_t (*event_button)(void);
    const char *(*event_key)(void);
    /* Frames */
    FerroStatus (*frame_commit_bytes)(FerroHandle, const uint8_t *, int64_t);
    FerroStatus (*frame_dispatcher)(FerroEventFn);
    int64_t (*frame_dispatch)(int64_t, FerroHandle, int64_t);
    int64_t (*subscribe_dispatch)(FerroHandle, int64_t, int64_t);
    const char *(*frame_event_text)(void);
    double (*frame_event_f64)(void);
    FerroHandle (*frame_find)(FerroHandle, int64_t);
    FerroStatus (*frame_clear)(FerroHandle);
    int64_t (*frame_reuse)(FerroHandle, int64_t, int64_t, int64_t);
    /* Signals */
    const FerroSignalTable *(*signal_table)(int64_t);
    FerroStatus (*signals_init)(int64_t);
    int64_t (*signal_new)(int32_t);
    FerroStatus (*signal_free)(int64_t);
    FerroStatus (*signal_set_f64)(int64_t, double);
    FerroStatus (*signal_set_i64)(int64_t, int64_t);
    FerroStatus (*signal_set_bool)(int64_t, bool);
    FerroStatus (*signal_set_str)(int64_t, const char *, int64_t);
    double (*signal_get_f64)(int64_t);
    int64_t (*signal_get_i64)(int64_t);
    bool (*signal_get_bool)(int64_t);
    const char *(*signal_get_cstr)(int64_t);
    int64_t (*signal_version)(int64_t);
    bool (*signal_take_changed)(int64_t);
    int64_t (*signal_bind)(int64_t, FerroHandle, int64_t);
    int64_t (*signal_watch)(int64_t, FerroHandle, int64_t);
    FerroStatus (*signal_unbind)(int64_t);
    int64_t (*signals_apply)(void);
    /* Custom Controls & Drawing */
    int64_t (*class_register)(const char *, int64_t, int32_t);
    int64_t (*property_register)(int64_t, const char *, int64_t, int32_t, double, const char *, int64_t);
    FerroStatus (*class_on_create)(int64_t, FerroCreateFn);
    FerroStatus (*class_on_measure)(int64_t, FerroLayoutFn);
    FerroStatus (*class_on_arrange)(int64_t, FerroLayoutFn);
    FerroStatus (*class_on_render)(int64_t, FerroRenderFn);
    FerroStatus (*class_on_pointer)(int64_t, FerroPointerFn);
    FerroStatus (*class_set_data)(int64_t, void *);
    FerroStatus (*object_set_data)(FerroHandle, void *, FerroReleaseFn);
    int64_t (*draw_brush)(int64_t);
    int64_t (*draw_pen)(int64_t, double);
    FerroStatus (*draw_rect)(int64_t, double, double, double, double, double, double, int64_t, int64_t);
    FerroStatus (*draw_ellipse)(int64_t, double, double, double, double, int64_t, int64_t);
    FerroStatus (*draw_line)(int64_t, double, double, double, double, int64_t);
    FerroStatus (*draw_text)(int64_t, const char *, int64_t, double, double, double, int64_t);
    FerroStatus (*draw_push_clip)(int64_t, double, double, double, double);
    FerroStatus (*draw_push_opacity)(int64_t, double);
    FerroStatus (*draw_pop)(int64_t);
    /* Capture, Headless, Markup */
    FerroStatus (*window_capture_png)(FerroHandle, const char *, int64_t);
    FerroStatus (*window_client_size)(FerroHandle, double *, double *, double *);
    FerroStatus (*headless_init)(int32_t, int64_t);
    int64_t (*headless_render)(FerroHandle);
    FerroStatus (*headless_png_write)(FerroHandle, const char *, int64_t);
    FerroHandle (*headless_capture)(FerroHandle, double);
    FerroHandle (*markup_load)(const char *, int64_t);
    FerroHandle (*markup_find)(FerroHandle, const char *, int64_t);
    /* Model-v2 showcase optional symbols */
    FerroStatus (*v2_bidi_is_ltr)(const char *, int64_t, bool *);
    FerroStatus (*v2_button_set_click_mode)(FerroHandle, int32_t);
    FerroStatus (*v2_border_set_thickness)(FerroHandle, FerroBaseThickness);
} FerroSyms;

static ferro_lib_t g_lib = NULL;
static FerroSyms g_s;
static bool g_loaded = false;
static const FerroSignalTable *g_sig_table = NULL;

static _Thread_local char g_local_err[512];
static _Thread_local FerroStatus g_local_err_code = 0;

static void ferro_append_cstr(char *dst, size_t cap, size_t *pos, const char *src) {
    if (!src || cap == 0) return;
    while (*src && *pos + 1 < cap) {
        dst[(*pos)++] = *src++;
    }
    dst[*pos] = '\0';
}

static void ferro_set_local_err(FerroStatus code, const char *msg) {
    g_local_err_code = code;
    size_t pos = 0;
    g_local_err[0] = '\0';
    ferro_append_cstr(g_local_err, sizeof(g_local_err), &pos, msg ? msg : "unknown error");
}

static void ferro_set_not_supported(const char *sym) {
    g_local_err_code = FERRO_NOT_SUPPORTED;
    size_t pos = 0;
    g_local_err[0] = '\0';
    ferro_append_cstr(g_local_err, sizeof(g_local_err), &pos, "symbol '");
    ferro_append_cstr(g_local_err, sizeof(g_local_err), &pos, sym);
    ferro_append_cstr(g_local_err, sizeof(g_local_err), &pos,
                      "' is not exported by the loaded FerroUI library; add its area or function to ferroui.json and rebuild the library");
}

static void ferro_clear_local_err(void) {
    g_local_err_code = 0;
    g_local_err[0] = '\0';
}

#define LOAD_SYM(field, name) do { *(void **)(&g_s.field) = ferro_load_sym(g_lib, name); } while (0)

static bool ferro_ensure_loaded(void) {
    if (g_loaded) return g_lib != NULL;
    g_loaded = true;
    const char *env_path = getenv("FERROUI_LIBRARY");
    if (env_path && env_path[0] != '\0') {
        g_lib = ferro_open_lib(env_path);
    }
    if (!g_lib) {
#if defined(__APPLE__)
        const char *candidates[] = {
            "libferroui_capi.dylib",
            "./libferroui_capi.dylib",
            "target/fast-release/libferroui_capi.dylib",
            "target/release/libferroui_capi.dylib",
            "target/debug/libferroui_capi.dylib",
            NULL
        };
#elif defined(_WIN32)
        const char *candidates[] = {
            "ferroui_capi.dll",
            ".\\ferroui_capi.dll",
            "target\\fast-release\\ferroui_capi.dll",
            "target\\release\\ferroui_capi.dll",
            "target\\debug\\ferroui_capi.dll",
            NULL
        };
#else
        const char *candidates[] = {
            "libferroui_capi.so",
            "./libferroui_capi.so",
            "target/fast-release/libferroui_capi.so",
            "target/release/libferroui_capi.so",
            "target/debug/libferroui_capi.so",
            NULL
        };
#endif
        for (int i = 0; candidates[i] != NULL && !g_lib; i++) {
            g_lib = ferro_open_lib(candidates[i]);
        }
    }
    if (!g_lib) {
        ferro_set_local_err(FERRO_ERROR, "could not load libferroui_capi (set FERROUI_LIBRARY)");
        return false;
    }

    LOAD_SYM(abi_version, "ferro_abi_version");
    LOAD_SYM(api_fingerprint, "ferro_api_fingerprint");
    LOAD_SYM(selection_fingerprint, "ferro_selection_fingerprint");
    LOAD_SYM(init, "ferro_init");
    LOAD_SYM(last_error, "ferro_last_error");
    LOAD_SYM(last_error_code, "ferro_last_error_code");
    LOAD_SYM(clear_error, "ferro_clear_error");
    LOAD_SYM(is_ui_thread, "ferro_is_ui_thread");
    LOAD_SYM(run_jobs, "ferro_run_jobs");
    LOAD_SYM(type_id, "ferro_type_id");
    LOAD_SYM(property_id, "ferro_property_id");
    LOAD_SYM(event_id, "ferro_event_id");
    LOAD_SYM(create, "ferro_create");
    LOAD_SYM(retain, "ferro_retain");
    LOAD_SYM(release, "ferro_release");
    LOAD_SYM(add_child, "ferro_add_child");
    LOAD_SYM(remove_child, "ferro_remove_child");
    LOAD_SYM(clear, "ferro_clear");
    LOAD_SYM(show, "ferro_show");
    LOAD_SYM(close, "ferro_close");
    LOAD_SYM(focus, "ferro_focus");
    LOAD_SYM(raise, "ferro_raise");
    LOAD_SYM(quit, "ferro_quit");
    LOAD_SYM(app_run, "ferro_app_run");
    LOAD_SYM(app_set_name, "ferro_app_set_name");
    LOAD_SYM(app_init_hosted, "ferro_app_init_hosted");
    LOAD_SYM(app_pump, "ferro_app_pump");
    LOAD_SYM(post_data, "ferro_post_data");
    LOAD_SYM(set_f64, "ferro_set_f64");
    LOAD_SYM(set_i64, "ferro_set_i64");
    LOAD_SYM(set_bool, "ferro_set_bool");
    LOAD_SYM(set_handle, "ferro_set_handle");
    LOAD_SYM(set_str, "ferro_set_str");
    LOAD_SYM(get_f64_or, "ferro_get_f64_or");
    LOAD_SYM(get_i64_or, "ferro_get_i64_or");
    LOAD_SYM(get_bool_or, "ferro_get_bool_or");
    LOAD_SYM(get_handle, "ferro_get_handle");
    LOAD_SYM(get_str, "ferro_get_str");
    LOAD_SYM(get_cstr, "ferro_get_cstr");
    LOAD_SYM(subscribe_data, "ferro_subscribe_data");
    LOAD_SYM(unsubscribe, "ferro_unsubscribe");
    LOAD_SYM(timer_start, "ferro_timer_start");
    LOAD_SYM(timer_stop, "ferro_timer_stop");
    LOAD_SYM(event_x, "ferro_event_x");
    LOAD_SYM(event_y, "ferro_event_y");
    LOAD_SYM(event_button, "ferro_event_button");
    LOAD_SYM(event_key, "ferro_event_key");
    LOAD_SYM(frame_commit_bytes, "ferro_frame_commit_bytes");
    LOAD_SYM(frame_dispatcher, "ferro_frame_dispatcher");
    LOAD_SYM(frame_dispatch, "ferro_frame_dispatch");
    LOAD_SYM(subscribe_dispatch, "ferro_subscribe_dispatch");
    LOAD_SYM(frame_event_text, "ferro_frame_event_text");
    LOAD_SYM(frame_event_f64, "ferro_frame_event_f64");
    LOAD_SYM(frame_find, "ferro_frame_find");
    LOAD_SYM(frame_clear, "ferro_frame_clear");
    LOAD_SYM(frame_reuse, "ferro_frame_reuse");
    LOAD_SYM(signal_table, "ferro_signal_table");
    LOAD_SYM(signals_init, "ferro_signals_init");
    LOAD_SYM(signal_new, "ferro_signal_new");
    LOAD_SYM(signal_free, "ferro_signal_free");
    LOAD_SYM(signal_set_f64, "ferro_signal_set_f64");
    LOAD_SYM(signal_set_i64, "ferro_signal_set_i64");
    LOAD_SYM(signal_set_bool, "ferro_signal_set_bool");
    LOAD_SYM(signal_set_str, "ferro_signal_set_str");
    LOAD_SYM(signal_get_f64, "ferro_signal_get_f64");
    LOAD_SYM(signal_get_i64, "ferro_signal_get_i64");
    LOAD_SYM(signal_get_bool, "ferro_signal_get_bool");
    LOAD_SYM(signal_get_cstr, "ferro_signal_get_cstr");
    LOAD_SYM(signal_version, "ferro_signal_version");
    LOAD_SYM(signal_take_changed, "ferro_signal_take_changed");
    LOAD_SYM(signal_bind, "ferro_signal_bind");
    LOAD_SYM(signal_watch, "ferro_signal_watch");
    LOAD_SYM(signal_unbind, "ferro_signal_unbind");
    LOAD_SYM(signals_apply, "ferro_signals_apply");
    LOAD_SYM(class_register, "ferro_class_register");
    LOAD_SYM(property_register, "ferro_property_register");
    LOAD_SYM(class_on_create, "ferro_class_on_create");
    LOAD_SYM(class_on_measure, "ferro_class_on_measure");
    LOAD_SYM(class_on_arrange, "ferro_class_on_arrange");
    LOAD_SYM(class_on_render, "ferro_class_on_render");
    LOAD_SYM(class_on_pointer, "ferro_class_on_pointer");
    LOAD_SYM(class_set_data, "ferro_class_set_data");
    LOAD_SYM(object_set_data, "ferro_object_set_data");
    LOAD_SYM(draw_brush, "ferro_draw_brush");
    LOAD_SYM(draw_pen, "ferro_draw_pen");
    LOAD_SYM(draw_rect, "ferro_draw_rect");
    LOAD_SYM(draw_ellipse, "ferro_draw_ellipse");
    LOAD_SYM(draw_line, "ferro_draw_line");
    LOAD_SYM(draw_text, "ferro_draw_text");
    LOAD_SYM(draw_push_clip, "ferro_draw_push_clip");
    LOAD_SYM(draw_push_opacity, "ferro_draw_push_opacity");
    LOAD_SYM(draw_pop, "ferro_draw_pop");
    LOAD_SYM(window_capture_png, "ferro_window_capture_png");
    LOAD_SYM(window_client_size, "ferro_window_client_size");
    LOAD_SYM(headless_init, "ferro_headless_init");
    LOAD_SYM(headless_render, "ferro_headless_render");
    LOAD_SYM(headless_png_write, "ferro_headless_png_write");
    LOAD_SYM(headless_capture, "ferro_headless_capture");
    LOAD_SYM(markup_load, "ferro_markup_load");
    LOAD_SYM(markup_find, "ferro_markup_find");
    LOAD_SYM(v2_bidi_is_ltr, "ferro_bidi_algorithm_is_left_to_right_text");
    LOAD_SYM(v2_button_set_click_mode, "ferro_button_set_click_mode");
    LOAD_SYM(v2_border_set_thickness, "ferro_border_set_border_thickness");
    return true;
}

static inline lean_obj_res ok_i32(int32_t v) { return lean_io_result_mk_ok(lean_box_uint32((uint32_t)v)); }
static inline lean_obj_res ok_i64(int64_t v) { return lean_io_result_mk_ok(lean_box_uint64((uint64_t)v)); }
static inline lean_obj_res ok_u64(uint64_t v) { return lean_io_result_mk_ok(lean_box_uint64(v)); }
static inline lean_obj_res ok_f64(double v) { return lean_io_result_mk_ok(lean_box_float(v)); }
static inline lean_obj_res ok_bool(bool v) { return lean_io_result_mk_ok(lean_box(v ? 1 : 0)); }
static inline lean_obj_res ok_unit(void) { return lean_io_result_mk_ok(lean_box(0)); }
static inline lean_obj_res ok_cstr(const char *s) { return lean_io_result_mk_ok(lean_mk_string(s ? s : "")); }

static int64_t consume_io_i64_result(lean_object *res) {
    if (lean_io_result_is_ok(res)) {
        int64_t v = (int64_t)lean_unbox_uint64(lean_io_result_get_value(res));
        lean_dec_ref(res);
        return v;
    }
    lean_io_result_show_error(res);
    lean_dec_ref(res);
    return FERRO_ERROR;
}

static int32_t consume_io_i32_result(lean_object *res) {
    if (lean_io_result_is_ok(res)) {
        int32_t v = (int32_t)lean_unbox_uint32(lean_io_result_get_value(res));
        lean_dec_ref(res);
        return v;
    }
    lean_io_result_show_error(res);
    lean_dec_ref(res);
    return FERRO_ERROR;
}

/* ---- Core ABI ---- */

LEAN_EXPORT lean_obj_res ferro_lean_abi_version(void) {
    if (!ferro_ensure_loaded() || !g_s.abi_version) return ok_i32(0);
    return ok_i32(g_s.abi_version());
}

LEAN_EXPORT lean_obj_res ferro_lean_api_fingerprint(void) {
    if (!ferro_ensure_loaded() || !g_s.api_fingerprint) return ok_i64(0);
    return ok_i64(g_s.api_fingerprint());
}

LEAN_EXPORT lean_obj_res ferro_lean_selection_fingerprint(void) {
    if (!ferro_ensure_loaded() || !g_s.selection_fingerprint) return ok_i64(0);
    return ok_i64(g_s.selection_fingerprint());
}

LEAN_EXPORT lean_obj_res ferro_lean_init(void) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.init) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.init());
}

LEAN_EXPORT lean_obj_res ferro_lean_last_error(void) {
    if (g_local_err_code != 0) return ok_cstr(g_local_err);
    if (!ferro_ensure_loaded() || !g_s.last_error) return ok_cstr("library not loaded");
    return ok_cstr(g_s.last_error());
}

LEAN_EXPORT lean_obj_res ferro_lean_last_error_code(void) {
    if (g_local_err_code != 0) return ok_i32(g_local_err_code);
    if (!ferro_ensure_loaded() || !g_s.last_error_code) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.last_error_code());
}

LEAN_EXPORT lean_obj_res ferro_lean_clear_error(void) {
    ferro_clear_local_err();
    if (ferro_ensure_loaded() && g_s.clear_error) g_s.clear_error();
    return ok_unit();
}

LEAN_EXPORT lean_obj_res ferro_lean_is_ui_thread(void) {
    if (!ferro_ensure_loaded() || !g_s.is_ui_thread) return ok_bool(false);
    return ok_bool(g_s.is_ui_thread());
}

LEAN_EXPORT lean_obj_res ferro_lean_run_jobs(void) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.run_jobs) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.run_jobs());
}

LEAN_EXPORT lean_obj_res ferro_lean_type_id(b_lean_obj_arg name) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.type_id) return ok_i64(FERRO_ERROR);
    return ok_i64(g_s.type_id(lean_string_cstr(name), (int64_t)(lean_string_size(name) - 1)));
}

LEAN_EXPORT lean_obj_res ferro_lean_property_id(b_lean_obj_arg name) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.property_id) return ok_i64(FERRO_ERROR);
    return ok_i64(g_s.property_id(lean_string_cstr(name), (int64_t)(lean_string_size(name) - 1)));
}

LEAN_EXPORT lean_obj_res ferro_lean_event_id(b_lean_obj_arg name) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.event_id) return ok_i64(FERRO_ERROR);
    return ok_i64(g_s.event_id(lean_string_cstr(name), (int64_t)(lean_string_size(name) - 1)));
}

LEAN_EXPORT lean_obj_res ferro_lean_register_type_entry(b_lean_obj_arg entry_name) {
    if (!ferro_ensure_loaded()) return ok_i64(0);
    typedef int64_t (*entry_fn_t)(void);
    entry_fn_t fn = NULL;
    *(void **)(&fn) = ferro_load_sym(g_lib, lean_string_cstr(entry_name));
    if (!fn) return ok_i64(0);
    return ok_i64(fn());
}

LEAN_EXPORT lean_obj_res ferro_lean_has_symbol(b_lean_obj_arg sym_name) {
    if (!ferro_ensure_loaded()) return ok_bool(false);
    return ok_bool(ferro_load_sym(g_lib, lean_string_cstr(sym_name)) != NULL);
}

LEAN_EXPORT lean_obj_res ferro_lean_create(uint64_t type_id) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.create) return ok_u64(0);
    return ok_u64(g_s.create((int64_t)type_id));
}

LEAN_EXPORT lean_obj_res ferro_lean_retain(uint64_t obj) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.retain) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.retain(obj));
}

LEAN_EXPORT lean_obj_res ferro_lean_release(uint64_t obj) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.release) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.release(obj));
}

LEAN_EXPORT lean_obj_res ferro_lean_add_child(uint64_t parent, uint64_t child) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.add_child) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.add_child(parent, child));
}

LEAN_EXPORT lean_obj_res ferro_lean_remove_child(uint64_t parent, uint64_t child) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.remove_child) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.remove_child(parent, child));
}

LEAN_EXPORT lean_obj_res ferro_lean_clear(uint64_t obj, uint64_t prop) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.clear) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.clear(obj, (int64_t)prop));
}

LEAN_EXPORT lean_obj_res ferro_lean_show(uint64_t win) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.show) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.show(win));
}

LEAN_EXPORT lean_obj_res ferro_lean_close(uint64_t win) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.close) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.close(win));
}

LEAN_EXPORT lean_obj_res ferro_lean_focus(uint64_t obj) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.focus) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.focus(obj));
}

LEAN_EXPORT lean_obj_res ferro_lean_raise(uint64_t obj, uint64_t ev) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.raise) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.raise(obj, (int64_t)ev));
}

LEAN_EXPORT lean_obj_res ferro_lean_quit(void) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.quit) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.quit());
}

LEAN_EXPORT lean_obj_res ferro_lean_app_set_name(b_lean_obj_arg name) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) return ok_i32(FERRO_ERROR);
    if (!g_s.app_set_name) { ferro_set_not_supported("ferro_app_set_name"); return ok_i32(FERRO_NOT_SUPPORTED); }
    return ok_i32(g_s.app_set_name(lean_string_cstr(name), (int64_t)(lean_string_size(name) - 1)));
}

LEAN_EXPORT lean_obj_res ferro_lean_app_init_hosted(uint64_t flags) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) return ok_i32(FERRO_ERROR);
    if (!g_s.app_init_hosted) { ferro_set_not_supported("ferro_app_init_hosted"); return ok_i32(FERRO_NOT_SUPPORTED); }
    return ok_i32(g_s.app_init_hosted((int64_t)flags));
}

LEAN_EXPORT lean_obj_res ferro_lean_app_pump(uint64_t timeout_ms) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) return ok_i32(FERRO_ERROR);
    if (!g_s.app_pump) { ferro_set_not_supported("ferro_app_pump"); return ok_i32(FERRO_NOT_SUPPORTED); }
    return ok_i32(g_s.app_pump((int64_t)timeout_ms));
}

/* ---- Scalar & String Property Getters/Setters ---- */

LEAN_EXPORT lean_obj_res ferro_lean_set_f64(uint64_t obj, uint64_t prop, double val) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.set_f64) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.set_f64(obj, (int64_t)prop, val));
}

LEAN_EXPORT lean_obj_res ferro_lean_set_i64(uint64_t obj, uint64_t prop, uint64_t val) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.set_i64) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.set_i64(obj, (int64_t)prop, (int64_t)val));
}

LEAN_EXPORT lean_obj_res ferro_lean_set_bool(uint64_t obj, uint64_t prop, uint8_t val) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.set_bool) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.set_bool(obj, (int64_t)prop, val != 0));
}

LEAN_EXPORT lean_obj_res ferro_lean_set_handle(uint64_t obj, uint64_t prop, uint64_t val) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.set_handle) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.set_handle(obj, (int64_t)prop, val));
}

LEAN_EXPORT lean_obj_res ferro_lean_set_str(uint64_t obj, uint64_t prop, b_lean_obj_arg val) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.set_str) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.set_str(obj, (int64_t)prop, lean_string_cstr(val), (int64_t)(lean_string_size(val) - 1)));
}

LEAN_EXPORT lean_obj_res ferro_lean_get_f64_or(uint64_t obj, uint64_t prop, double fallback) {
    if (!ferro_ensure_loaded() || !g_s.get_f64_or) return ok_f64(fallback);
    return ok_f64(g_s.get_f64_or(obj, (int64_t)prop, fallback));
}

LEAN_EXPORT lean_obj_res ferro_lean_get_i64_or(uint64_t obj, uint64_t prop, uint64_t fallback) {
    if (!ferro_ensure_loaded() || !g_s.get_i64_or) return ok_i64((int64_t)fallback);
    return ok_i64(g_s.get_i64_or(obj, (int64_t)prop, (int64_t)fallback));
}

LEAN_EXPORT lean_obj_res ferro_lean_get_bool_or(uint64_t obj, uint64_t prop, uint8_t fallback) {
    if (!ferro_ensure_loaded() || !g_s.get_bool_or) return ok_bool(fallback != 0);
    return ok_bool(g_s.get_bool_or(obj, (int64_t)prop, fallback != 0));
}

LEAN_EXPORT lean_obj_res ferro_lean_get_handle(uint64_t obj, uint64_t prop) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.get_handle) return ok_u64(0);
    FerroHandle out = 0;
    FerroStatus st = g_s.get_handle(obj, (int64_t)prop, &out);
    return ok_u64(st == FERRO_OK ? out : 0);
}

LEAN_EXPORT lean_obj_res ferro_lean_get_str(uint64_t obj, uint64_t prop) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.get_str) return ok_cstr("");
    char stack_buf[512];
    int64_t needed = 0;
    FerroStatus st = g_s.get_str(obj, (int64_t)prop, stack_buf, (int64_t)sizeof(stack_buf), &needed);
    if (st == FERRO_OK) {
        return lean_io_result_mk_ok(lean_mk_string_from_bytes(stack_buf, (size_t)needed));
    }
    if (st == FERRO_BUFFER_TOO_SMALL && needed > 0) {
        char *heap = (char *)malloc((size_t)needed + 1);
        if (!heap) return ok_cstr("");
        int64_t actual = 0;
        st = g_s.get_str(obj, (int64_t)prop, heap, needed + 1, &actual);
        lean_object *s = (st == FERRO_OK) ? lean_mk_string_from_bytes(heap, (size_t)actual) : lean_mk_string("");
        free(heap);
        return lean_io_result_mk_ok(s);
    }
    return ok_cstr("");
}

/* ---- Callbacks (App, Events, Timers, Post) ---- */

static lean_object *g_start_cb = NULL;

static int64_t ferro_start_trampoline(int64_t token) {
    (void)token;
    if (!g_start_cb) return 0;
    lean_object *cb = g_start_cb;
    g_start_cb = NULL;
    lean_object *res = lean_apply_1(cb, lean_box(0));
    return consume_io_i64_result(res);
}

LEAN_EXPORT lean_obj_res ferro_lean_app_run(lean_obj_arg on_start) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.app_run) {
        lean_dec(on_start);
        return ok_i32(FERRO_ERROR);
    }
    if (g_start_cb) lean_dec(g_start_cb);
    g_start_cb = on_start;
    FerroStatus st = g_s.app_run(NULL, ferro_start_trampoline, 0);
    if (g_start_cb) {
        lean_dec(g_start_cb);
        g_start_cb = NULL;
    }
    return ok_i32(st);
}

static int64_t ferro_event_data_trampoline(void *user_data, FerroHandle sender, int64_t arg) {
    lean_object *cb = (lean_object *)user_data;
    if (!cb) return 0;
    lean_inc(cb);
    lean_object *res = lean_apply_3(cb, lean_box_uint64(sender), lean_box_uint64((uint64_t)arg), lean_box(0));
    return consume_io_i64_result(res);
}

static void ferro_lean_release_obj(void *user_data) {
    if (user_data) lean_dec((lean_object *)user_data);
}

LEAN_EXPORT lean_obj_res ferro_lean_subscribe(uint64_t obj, uint64_t ev, lean_obj_arg cb) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.subscribe_data) {
        lean_dec(cb);
        return ok_i64(FERRO_ERROR);
    }
    int64_t sub = g_s.subscribe_data(obj, (int64_t)ev, ferro_event_data_trampoline, (void *)cb, ferro_lean_release_obj);
    return ok_i64(sub);
}

LEAN_EXPORT lean_obj_res ferro_lean_unsubscribe(uint64_t sub) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.unsubscribe) return ok_i32(FERRO_ERROR);
    return ok_i32(g_s.unsubscribe((int64_t)sub));
}

#define MAX_TIMERS 256
static lean_object *g_timer_cbs[MAX_TIMERS];
static int64_t g_timer_ids[MAX_TIMERS];

static int64_t ferro_timer_trampoline(int64_t slot, int64_t elapsed) {
    if (slot < 0 || slot >= MAX_TIMERS || !g_timer_cbs[slot]) return 1;
    lean_object *cb = g_timer_cbs[slot];
    lean_inc(cb);
    lean_object *res = lean_apply_2(cb, lean_box_uint64((uint64_t)elapsed), lean_box(0));
    int64_t stop = consume_io_i64_result(res);
    if (stop != 0) {
        lean_dec(g_timer_cbs[slot]);
        g_timer_cbs[slot] = NULL;
        g_timer_ids[slot] = 0;
    }
    return stop;
}

LEAN_EXPORT lean_obj_res ferro_lean_timer_start(uint64_t interval_ms, lean_obj_arg cb) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.timer_start) {
        lean_dec(cb);
        return ok_i64(FERRO_ERROR);
    }
    int slot = -1;
    for (int i = 0; i < MAX_TIMERS; i++) {
        if (!g_timer_cbs[i]) { slot = i; break; }
    }
    if (slot < 0) {
        lean_dec(cb);
        ferro_set_local_err(FERRO_ERROR, "maximum active Lean timers exceeded");
        return ok_i64(FERRO_ERROR);
    }
    g_timer_cbs[slot] = cb;
    int64_t tid = g_s.timer_start((int64_t)interval_ms, ferro_timer_trampoline, (int64_t)slot);
    if (tid <= 0) {
        lean_dec(cb);
        g_timer_cbs[slot] = NULL;
        return ok_i64(tid);
    }
    g_timer_ids[slot] = tid;
    return ok_i64(tid);
}

LEAN_EXPORT lean_obj_res ferro_lean_timer_stop(uint64_t timer_id) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.timer_stop) return ok_i32(FERRO_ERROR);
    FerroStatus st = g_s.timer_stop((int64_t)timer_id);
    for (int i = 0; i < MAX_TIMERS; i++) {
        if (g_timer_ids[i] == (int64_t)timer_id) {
            if (g_timer_cbs[i]) { lean_dec(g_timer_cbs[i]); g_timer_cbs[i] = NULL; }
            g_timer_ids[i] = 0;
            break;
        }
    }
    return ok_i32(st);
}

static void ferro_post_trampoline(void *user_data) {
    lean_object *cb = (lean_object *)user_data;
    if (!cb) return;
    lean_object *res = lean_apply_1(cb, lean_box(0));
    if (lean_io_result_is_error(res)) lean_io_result_show_error(res);
    lean_dec_ref(res);
}

LEAN_EXPORT lean_obj_res ferro_lean_post(lean_obj_arg cb) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.post_data) {
        lean_dec(cb);
        return ok_i32(FERRO_ERROR);
    }
    FerroStatus st = g_s.post_data(ferro_post_trampoline, (void *)cb);
    if (st != FERRO_OK) lean_dec(cb);
    return ok_i32(st);
}

LEAN_EXPORT lean_obj_res ferro_lean_event_x(uint64_t rel) {
    if (!ferro_ensure_loaded() || !g_s.event_x) return ok_f64(0.0);
    return ok_f64(g_s.event_x(rel));
}

LEAN_EXPORT lean_obj_res ferro_lean_event_y(uint64_t rel) {
    if (!ferro_ensure_loaded() || !g_s.event_y) return ok_f64(0.0);
    return ok_f64(g_s.event_y(rel));
}

LEAN_EXPORT lean_obj_res ferro_lean_event_button(void) {
    if (!ferro_ensure_loaded() || !g_s.event_button) return ok_i64(0);
    return ok_i64(g_s.event_button());
}

LEAN_EXPORT lean_obj_res ferro_lean_event_key(void) {
    if (!ferro_ensure_loaded() || !g_s.event_key) return ok_cstr("");
    return ok_cstr(g_s.event_key());
}

/* ---- High-Performance Frames ---- */

static lean_object *g_frame_dispatcher_cb = NULL;

static int64_t ferro_frame_dispatcher_trampoline(int64_t tag, FerroHandle sender, int64_t arg) {
    if (!g_frame_dispatcher_cb) return 0;
    lean_inc(g_frame_dispatcher_cb);
    lean_object *res = lean_apply_4(
        g_frame_dispatcher_cb,
        lean_box_uint64((uint64_t)tag),
        lean_box_uint64(sender),
        lean_box_uint64((uint64_t)arg),
        lean_box(0)
    );
    return consume_io_i64_result(res);
}

LEAN_EXPORT lean_obj_res ferro_lean_frame_commit_bytes(uint64_t root, b_lean_obj_arg bytes) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) return ok_i32(FERRO_ERROR);
    if (!g_s.frame_commit_bytes) { ferro_set_not_supported("ferro_frame_commit_bytes"); return ok_i32(FERRO_NOT_SUPPORTED); }
    const uint8_t *ptr = lean_sarray_cptr(bytes);
    int64_t len = (int64_t)lean_sarray_size(bytes);
    return ok_i32(g_s.frame_commit_bytes(root, ptr, len));
}

LEAN_EXPORT lean_obj_res ferro_lean_frame_set_dispatcher(lean_obj_arg cb) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) { lean_dec(cb); return ok_i32(FERRO_ERROR); }
    if (!g_s.frame_dispatcher) { lean_dec(cb); ferro_set_not_supported("ferro_frame_dispatcher"); return ok_i32(FERRO_NOT_SUPPORTED); }
    if (g_frame_dispatcher_cb) lean_dec(g_frame_dispatcher_cb);
    g_frame_dispatcher_cb = cb;
    return ok_i32(g_s.frame_dispatcher(ferro_frame_dispatcher_trampoline));
}

LEAN_EXPORT lean_obj_res ferro_lean_frame_dispatch(uint64_t tag, uint64_t sender, uint64_t arg) {
    if (!ferro_ensure_loaded() || !g_s.frame_dispatch) return ok_i64(FERRO_NOT_SUPPORTED);
    return ok_i64(g_s.frame_dispatch((int64_t)tag, sender, (int64_t)arg));
}

LEAN_EXPORT lean_obj_res ferro_lean_subscribe_dispatch(uint64_t obj, uint64_t ev, uint64_t tag) {
    if (!ferro_ensure_loaded() || !g_s.subscribe_dispatch) return ok_i64(FERRO_NOT_SUPPORTED);
    return ok_i64(g_s.subscribe_dispatch(obj, (int64_t)ev, (int64_t)tag));
}

LEAN_EXPORT lean_obj_res ferro_lean_frame_event_text(void) {
    if (!ferro_ensure_loaded() || !g_s.frame_event_text) return ok_cstr("");
    return ok_cstr(g_s.frame_event_text());
}

LEAN_EXPORT lean_obj_res ferro_lean_frame_event_f64(void) {
    if (!ferro_ensure_loaded() || !g_s.frame_event_f64) return ok_f64(0.0);
    return ok_f64(g_s.frame_event_f64());
}

LEAN_EXPORT lean_obj_res ferro_lean_frame_find(uint64_t root, uint64_t key) {
    if (!ferro_ensure_loaded() || !g_s.frame_find) return ok_u64(0);
    return ok_u64(g_s.frame_find(root, (int64_t)key));
}

LEAN_EXPORT lean_obj_res ferro_lean_frame_clear(uint64_t root) {
    if (!ferro_ensure_loaded() || !g_s.frame_clear) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.frame_clear(root));
}

LEAN_EXPORT lean_obj_res ferro_lean_frame_reuse(uint64_t root, uint64_t key, uint64_t ver, uint64_t tag_base) {
    if (!ferro_ensure_loaded() || !g_s.frame_reuse) return ok_i64(FERRO_NOT_SUPPORTED);
    return ok_i64(g_s.frame_reuse(root, (int64_t)key, (int64_t)ver, (int64_t)tag_base));
}

/* ---- Shared-Memory Signal Table (Zero-FFI Hot Path!) ---- */

LEAN_EXPORT lean_obj_res ferro_lean_signals_init(uint64_t capacity) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) return ok_i32(FERRO_ERROR);
    if (!g_s.signal_table) { ferro_set_not_supported("ferro_signal_table"); return ok_i32(FERRO_NOT_SUPPORTED); }
    g_sig_table = g_s.signal_table((int64_t)capacity);
    return ok_i32(g_sig_table != NULL ? FERRO_OK : FERRO_ERROR);
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_new(uint32_t kind) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) return ok_i64(FERRO_ERROR);
    if (!g_s.signal_new) { ferro_set_not_supported("ferro_signal_new"); return ok_i64(FERRO_NOT_SUPPORTED); }
    if (!g_sig_table && g_s.signal_table) g_sig_table = g_s.signal_table(1024);
    return ok_i64(g_s.signal_new((int32_t)kind));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_free(uint64_t slot) {
    if (!ferro_ensure_loaded() || !g_s.signal_free) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.signal_free((int64_t)slot));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_set_f64(uint64_t slot_u, double val) {
    int64_t slot = (int64_t)slot_u;
    if (g_sig_table && slot >= 0 && (uint32_t)slot < g_sig_table->capacity) {
        uint64_t bits = 0;
        memcpy(&bits, &val, sizeof(bits));
        FERRO_ATOMIC_STORE_REL(&g_sig_table->values[slot], bits);
        FERRO_ATOMIC_OR_REL(&g_sig_table->dirty[slot >> 6], ((uint64_t)1) << (slot & 63));
        return ok_i32(FERRO_OK);
    }
    if (!ferro_ensure_loaded() || !g_s.signal_set_f64) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.signal_set_f64(slot, val));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_set_i64(uint64_t slot_u, uint64_t val) {
    int64_t slot = (int64_t)slot_u;
    if (g_sig_table && slot >= 0 && (uint32_t)slot < g_sig_table->capacity) {
        FERRO_ATOMIC_STORE_REL(&g_sig_table->values[slot], val);
        FERRO_ATOMIC_OR_REL(&g_sig_table->dirty[slot >> 6], ((uint64_t)1) << (slot & 63));
        return ok_i32(FERRO_OK);
    }
    if (!ferro_ensure_loaded() || !g_s.signal_set_i64) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.signal_set_i64(slot, (int64_t)val));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_set_bool(uint64_t slot_u, uint8_t val) {
    int64_t slot = (int64_t)slot_u;
    if (g_sig_table && slot >= 0 && (uint32_t)slot < g_sig_table->capacity) {
        FERRO_ATOMIC_STORE_REL(&g_sig_table->values[slot], val ? 1ULL : 0ULL);
        FERRO_ATOMIC_OR_REL(&g_sig_table->dirty[slot >> 6], ((uint64_t)1) << (slot & 63));
        return ok_i32(FERRO_OK);
    }
    if (!ferro_ensure_loaded() || !g_s.signal_set_bool) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.signal_set_bool(slot, val != 0));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_set_str(uint64_t slot_u, b_lean_obj_arg val) {
    if (!ferro_ensure_loaded() || !g_s.signal_set_str) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.signal_set_str((int64_t)slot_u, lean_string_cstr(val), (int64_t)(lean_string_size(val) - 1)));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_get_f64(uint64_t slot_u) {
    int64_t slot = (int64_t)slot_u;
    if (g_sig_table && slot >= 0 && (uint32_t)slot < g_sig_table->capacity) {
        uint64_t bits = FERRO_ATOMIC_LOAD_ACQ(&g_sig_table->values[slot]);
        double v = 0.0;
        memcpy(&v, &bits, sizeof(v));
        return ok_f64(v);
    }
    if (!ferro_ensure_loaded() || !g_s.signal_get_f64) return ok_f64(0.0);
    return ok_f64(g_s.signal_get_f64(slot));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_get_i64(uint64_t slot_u) {
    int64_t slot = (int64_t)slot_u;
    if (g_sig_table && slot >= 0 && (uint32_t)slot < g_sig_table->capacity) {
        return ok_i64((int64_t)FERRO_ATOMIC_LOAD_ACQ(&g_sig_table->values[slot]));
    }
    if (!ferro_ensure_loaded() || !g_s.signal_get_i64) return ok_i64(0);
    return ok_i64(g_s.signal_get_i64(slot));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_get_bool(uint64_t slot_u) {
    int64_t slot = (int64_t)slot_u;
    if (g_sig_table && slot >= 0 && (uint32_t)slot < g_sig_table->capacity) {
        return ok_bool(FERRO_ATOMIC_LOAD_ACQ(&g_sig_table->values[slot]) != 0);
    }
    if (!ferro_ensure_loaded() || !g_s.signal_get_bool) return ok_bool(false);
    return ok_bool(g_s.signal_get_bool(slot));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_get_str(uint64_t slot_u) {
    if (!ferro_ensure_loaded() || !g_s.signal_get_cstr) return ok_cstr("");
    return ok_cstr(g_s.signal_get_cstr((int64_t)slot_u));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_version(uint64_t slot_u) {
    int64_t slot = (int64_t)slot_u;
    if (g_sig_table && slot >= 0 && (uint32_t)slot < g_sig_table->capacity) {
        return ok_i64((int64_t)FERRO_ATOMIC_LOAD_ACQ(&g_sig_table->versions[slot]));
    }
    if (!ferro_ensure_loaded() || !g_s.signal_version) return ok_i64(0);
    return ok_i64(g_s.signal_version(slot));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_take_changed(uint64_t slot_u) {
    int64_t slot = (int64_t)slot_u;
    if (g_sig_table && slot >= 0 && (uint32_t)slot < g_sig_table->capacity) {
        uint64_t mask = ((uint64_t)1) << (slot & 63);
        uint64_t prev = FERRO_ATOMIC_AND_ACQ_REL(&g_sig_table->changed[slot >> 6], ~mask);
        return ok_bool((prev & mask) != 0);
    }
    if (!ferro_ensure_loaded() || !g_s.signal_take_changed) return ok_bool(false);
    return ok_bool(g_s.signal_take_changed(slot));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_bind(uint64_t slot, uint64_t obj, uint64_t prop) {
    if (!ferro_ensure_loaded() || !g_s.signal_bind) return ok_i64(FERRO_NOT_SUPPORTED);
    return ok_i64(g_s.signal_bind((int64_t)slot, obj, (int64_t)prop));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_watch(uint64_t slot, uint64_t obj, uint64_t prop) {
    if (!ferro_ensure_loaded() || !g_s.signal_watch) return ok_i64(FERRO_NOT_SUPPORTED);
    return ok_i64(g_s.signal_watch((int64_t)slot, obj, (int64_t)prop));
}

LEAN_EXPORT lean_obj_res ferro_lean_signal_unbind(uint64_t binding) {
    if (!ferro_ensure_loaded() || !g_s.signal_unbind) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.signal_unbind((int64_t)binding));
}

LEAN_EXPORT lean_obj_res ferro_lean_signals_apply(void) {
    if (!ferro_ensure_loaded() || !g_s.signals_apply) return ok_i64(FERRO_NOT_SUPPORTED);
    return ok_i64(g_s.signals_apply());
}

/* ---- Custom Controls & Drawing ---- */

typedef struct {
    lean_object *on_measure;
    lean_object *on_arrange;
    lean_object *on_render;
    lean_object *on_pointer;
} LeanClassVTable;

static FerroStatus lean_ctrl_create(void *class_data, FerroHandle self) {
    if (!g_s.object_set_data) return FERRO_OK;
    return g_s.object_set_data(self, class_data, NULL);
}

static FerroStatus lean_ctrl_measure(void *data, FerroHandle self, double aw, double ah, double *w, double *h) {
    LeanClassVTable *vt = (LeanClassVTable *)data;
    if (!vt || !vt->on_measure) { *w = aw; *h = ah; return FERRO_OK; }
    lean_inc(vt->on_measure);
    lean_object *res = lean_apply_4(vt->on_measure, lean_box_uint64(self), lean_box_float(aw), lean_box_float(ah), lean_box(0));
    if (lean_io_result_is_ok(res)) {
        lean_object *pair = lean_io_result_get_value(res);
        *w = lean_unbox_float(lean_ctor_get(pair, 0));
        *h = lean_unbox_float(lean_ctor_get(pair, 1));
        lean_dec_ref(res);
        return FERRO_OK;
    }
    lean_io_result_show_error(res);
    lean_dec_ref(res);
    return FERRO_ERROR;
}

static FerroStatus lean_ctrl_arrange(void *data, FerroHandle self, double fw, double fh, double *w, double *h) {
    LeanClassVTable *vt = (LeanClassVTable *)data;
    if (!vt || !vt->on_arrange) { *w = fw; *h = fh; return FERRO_OK; }
    lean_inc(vt->on_arrange);
    lean_object *res = lean_apply_4(vt->on_arrange, lean_box_uint64(self), lean_box_float(fw), lean_box_float(fh), lean_box(0));
    if (lean_io_result_is_ok(res)) {
        lean_object *pair = lean_io_result_get_value(res);
        *w = lean_unbox_float(lean_ctor_get(pair, 0));
        *h = lean_unbox_float(lean_ctor_get(pair, 1));
        lean_dec_ref(res);
        return FERRO_OK;
    }
    lean_io_result_show_error(res);
    lean_dec_ref(res);
    return FERRO_ERROR;
}

static FerroStatus lean_ctrl_render(void *data, FerroHandle self, int64_t ctx) {
    LeanClassVTable *vt = (LeanClassVTable *)data;
    if (!vt || !vt->on_render) return FERRO_OK;
    lean_inc(vt->on_render);
    lean_object *res = lean_apply_3(vt->on_render, lean_box_uint64(self), lean_box_uint64((uint64_t)ctx), lean_box(0));
    return consume_io_i32_result(res);
}

static FerroStatus lean_ctrl_pointer(void *data, FerroHandle self, int32_t kind, double x, double y, int64_t mods) {
    LeanClassVTable *vt = (LeanClassVTable *)data;
    if (!vt || !vt->on_pointer) return 0;
    lean_inc(vt->on_pointer);
    lean_object *res = lean_apply_6(
        vt->on_pointer,
        lean_box_uint64(self),
        lean_box_uint32((uint32_t)kind),
        lean_box_float(x),
        lean_box_float(y),
        lean_box_uint64((uint64_t)mods),
        lean_box(0)
    );
    return consume_io_i32_result(res);
}

LEAN_EXPORT lean_obj_res ferro_lean_class_register(b_lean_obj_arg name, uint32_t base) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.class_register) return ok_i64(FERRO_NOT_SUPPORTED);
    return ok_i64(g_s.class_register(lean_string_cstr(name), (int64_t)(lean_string_size(name) - 1), (int32_t)base));
}

LEAN_EXPORT lean_obj_res ferro_lean_property_register(
    uint64_t owner, b_lean_obj_arg name, uint32_t kind, double def_num, b_lean_obj_arg def_text, uint64_t flags
) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded() || !g_s.property_register) return ok_i64(FERRO_NOT_SUPPORTED);
    const char *txt = lean_string_size(def_text) > 1 ? lean_string_cstr(def_text) : NULL;
    return ok_i64(g_s.property_register((int64_t)owner, lean_string_cstr(name),
                                        (int64_t)(lean_string_size(name) - 1), (int32_t)kind,
                                        def_num, txt, (int64_t)flags));
}

LEAN_EXPORT lean_obj_res ferro_lean_class_set_callbacks(
    uint64_t class_id_u,
    lean_obj_arg on_measure,
    lean_obj_arg on_arrange,
    lean_obj_arg on_render,
    lean_obj_arg on_pointer
) {
    ferro_clear_local_err();
    int64_t class_id = (int64_t)class_id_u;
    if (!ferro_ensure_loaded() || !g_s.class_set_data || !g_s.class_on_create) {
        lean_dec(on_measure); lean_dec(on_arrange); lean_dec(on_render); lean_dec(on_pointer);
        return ok_i32(FERRO_NOT_SUPPORTED);
    }
    LeanClassVTable *vt = (LeanClassVTable *)calloc(1, sizeof(LeanClassVTable));
    if (!vt) {
        lean_dec(on_measure); lean_dec(on_arrange); lean_dec(on_render); lean_dec(on_pointer);
        return ok_i32(FERRO_ERROR);
    }
    vt->on_measure = on_measure;
    vt->on_arrange = on_arrange;
    vt->on_render = on_render;
    vt->on_pointer = on_pointer;
    g_s.class_set_data(class_id, vt);
    g_s.class_on_create(class_id, lean_ctrl_create);
    if (g_s.class_on_measure) g_s.class_on_measure(class_id, lean_ctrl_measure);
    if (g_s.class_on_arrange) g_s.class_on_arrange(class_id, lean_ctrl_arrange);
    if (g_s.class_on_render) g_s.class_on_render(class_id, lean_ctrl_render);
    if (g_s.class_on_pointer) g_s.class_on_pointer(class_id, lean_ctrl_pointer);
    return ok_i32(FERRO_OK);
}

LEAN_EXPORT lean_obj_res ferro_lean_draw_brush(uint64_t argb) {
    if (!ferro_ensure_loaded() || !g_s.draw_brush) return ok_i64(0);
    return ok_i64(g_s.draw_brush((int64_t)argb));
}

LEAN_EXPORT lean_obj_res ferro_lean_draw_pen(uint64_t argb, double thickness) {
    if (!ferro_ensure_loaded() || !g_s.draw_pen) return ok_i64(0);
    return ok_i64(g_s.draw_pen((int64_t)argb, thickness));
}

LEAN_EXPORT lean_obj_res ferro_lean_draw_rect(
    uint64_t ctx, double x, double y, double w, double h, double rx, double ry, uint64_t brush, uint64_t pen
) {
    if (!ferro_ensure_loaded() || !g_s.draw_rect) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.draw_rect((int64_t)ctx, x, y, w, h, rx, ry, (int64_t)brush, (int64_t)pen));
}

LEAN_EXPORT lean_obj_res ferro_lean_draw_ellipse(
    uint64_t ctx, double x, double y, double w, double h, uint64_t brush, uint64_t pen
) {
    if (!ferro_ensure_loaded() || !g_s.draw_ellipse) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.draw_ellipse((int64_t)ctx, x, y, w, h, (int64_t)brush, (int64_t)pen));
}

LEAN_EXPORT lean_obj_res ferro_lean_draw_line(
    uint64_t ctx, double x1, double y1, double x2, double y2, uint64_t pen
) {
    if (!ferro_ensure_loaded() || !g_s.draw_line) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.draw_line((int64_t)ctx, x1, y1, x2, y2, (int64_t)pen));
}

LEAN_EXPORT lean_obj_res ferro_lean_draw_text(
    uint64_t ctx, b_lean_obj_arg text, double x, double y, double size, uint64_t brush
) {
    if (!ferro_ensure_loaded() || !g_s.draw_text) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.draw_text((int64_t)ctx, lean_string_cstr(text), (int64_t)(lean_string_size(text) - 1), x, y, size, (int64_t)brush));
}

LEAN_EXPORT lean_obj_res ferro_lean_draw_push_clip(uint64_t ctx, double x, double y, double w, double h) {
    if (!ferro_ensure_loaded() || !g_s.draw_push_clip) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.draw_push_clip((int64_t)ctx, x, y, w, h));
}

LEAN_EXPORT lean_obj_res ferro_lean_draw_push_opacity(uint64_t ctx, double opacity) {
    if (!ferro_ensure_loaded() || !g_s.draw_push_opacity) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.draw_push_opacity((int64_t)ctx, opacity));
}

LEAN_EXPORT lean_obj_res ferro_lean_draw_pop(uint64_t ctx) {
    if (!ferro_ensure_loaded() || !g_s.draw_pop) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.draw_pop((int64_t)ctx));
}

/* ---- Capture, Headless, Markup ---- */

LEAN_EXPORT lean_obj_res ferro_lean_window_capture_png(uint64_t win, b_lean_obj_arg path) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) return ok_i32(FERRO_ERROR);
    if (!g_s.window_capture_png) { ferro_set_not_supported("ferro_window_capture_png"); return ok_i32(FERRO_NOT_SUPPORTED); }
    return ok_i32(g_s.window_capture_png(win, lean_string_cstr(path), (int64_t)(lean_string_size(path) - 1)));
}

LEAN_EXPORT lean_obj_res ferro_lean_window_client_size(uint64_t win) {
    double w = 0.0, h = 0.0, s = 1.0;
    if (ferro_ensure_loaded() && g_s.window_client_size) {
        g_s.window_client_size(win, &w, &h, &s);
    }
    lean_object *inner = lean_alloc_ctor(0, 2, 0);
    lean_ctor_set(inner, 0, lean_box_float(h));
    lean_ctor_set(inner, 1, lean_box_float(s));
    lean_object *outer = lean_alloc_ctor(0, 2, 0);
    lean_ctor_set(outer, 0, lean_box_float(w));
    lean_ctor_set(outer, 1, inner);
    return lean_io_result_mk_ok(outer);
}

LEAN_EXPORT lean_obj_res ferro_lean_headless_init(uint32_t theme, uint64_t accent) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) return ok_i32(FERRO_ERROR);
    if (!g_s.headless_init) { ferro_set_not_supported("ferro_headless_init"); return ok_i32(FERRO_NOT_SUPPORTED); }
    return ok_i32(g_s.headless_init((int32_t)theme, (int64_t)accent));
}

LEAN_EXPORT lean_obj_res ferro_lean_headless_render(uint64_t win) {
    if (!ferro_ensure_loaded() || !g_s.headless_render) return ok_i64(FERRO_NOT_SUPPORTED);
    return ok_i64(g_s.headless_render(win));
}

LEAN_EXPORT lean_obj_res ferro_lean_headless_png_write(uint64_t obj, b_lean_obj_arg path) {
    if (!ferro_ensure_loaded() || !g_s.headless_png_write) return ok_i32(FERRO_NOT_SUPPORTED);
    return ok_i32(g_s.headless_png_write(obj, lean_string_cstr(path), (int64_t)(lean_string_size(path) - 1)));
}

LEAN_EXPORT lean_obj_res ferro_lean_headless_capture(uint64_t elem, double scale) {
    if (!ferro_ensure_loaded() || !g_s.headless_capture) return ok_u64(0);
    return ok_u64(g_s.headless_capture(elem, scale));
}

LEAN_EXPORT lean_obj_res ferro_lean_markup_load(b_lean_obj_arg xaml) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) return ok_u64(0);
    if (!g_s.markup_load) { ferro_set_not_supported("ferro_markup_load"); return ok_u64(0); }
    return ok_u64(g_s.markup_load(lean_string_cstr(xaml), (int64_t)(lean_string_size(xaml) - 1)));
}

LEAN_EXPORT lean_obj_res ferro_lean_markup_find(uint64_t root, b_lean_obj_arg name) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) return ok_u64(0);
    if (!g_s.markup_find) { ferro_set_not_supported("ferro_markup_find"); return ok_u64(0); }
    return ok_u64(g_s.markup_find(root, lean_string_cstr(name), (int64_t)(lean_string_size(name) - 1)));
}

/* ---- Model-v2 Showcase Generated Functions (Lazy Trimmed-Library Safe) ---- */

LEAN_EXPORT lean_obj_res ferro_lean_v2_bidi_is_ltr(b_lean_obj_arg text) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) return ok_i32(FERRO_ERROR);
    if (!g_s.v2_bidi_is_ltr) {
        ferro_set_not_supported("ferro_bidi_algorithm_is_left_to_right_text");
        return ok_i32(FERRO_NOT_SUPPORTED);
    }
    bool out = false;
    FerroStatus st = g_s.v2_bidi_is_ltr(lean_string_cstr(text), (int64_t)(lean_string_size(text) - 1), &out);
    if (st != FERRO_OK) return ok_i32(st);
    return ok_i32(out ? 1 : 0);
}

LEAN_EXPORT lean_obj_res ferro_lean_v2_button_set_click_mode(uint64_t btn, uint32_t mode) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) return ok_i32(FERRO_ERROR);
    if (!g_s.v2_button_set_click_mode) {
        ferro_set_not_supported("ferro_button_set_click_mode");
        return ok_i32(FERRO_NOT_SUPPORTED);
    }
    return ok_i32(g_s.v2_button_set_click_mode(btn, (int32_t)mode));
}

LEAN_EXPORT lean_obj_res ferro_lean_v2_border_set_thickness(
    uint64_t border, double left, double top, double right, double bottom
) {
    ferro_clear_local_err();
    if (!ferro_ensure_loaded()) return ok_i32(FERRO_ERROR);
    if (!g_s.v2_border_set_thickness) {
        ferro_set_not_supported("ferro_border_set_border_thickness");
        return ok_i32(FERRO_NOT_SUPPORTED);
    }
    FerroBaseThickness t = { left, top, right, bottom };
    return ok_i32(g_s.v2_border_set_thickness(border, t));
}

/* ---- High-Resolution Monotonic Clock (Nanoseconds) for Benchmarks ---- */

LEAN_EXPORT lean_obj_res ferro_lean_mono_ns(void) {
#if defined(_WIN32)
    int64_t freq = 1, count = 0;
    QueryPerformanceFrequency(&freq);
    QueryPerformanceCounter(&count);
    uint64_t ns = (uint64_t)((double)count * 1e9 / (double)freq);
    return ok_u64(ns);
#else
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return ok_u64((uint64_t)ts.tv_sec * 1000000000ULL + (uint64_t)ts.tv_nsec);
#endif
}
