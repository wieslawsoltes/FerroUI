/* FerroUI Lean 4 C11 Shared Shim Header (Zero Global Roots, Per-Function Lazy Resolution).
 *
 * Included by every per-area translation unit (`ferro_shim_<area>.c`).
 * Zero references to any `ferro_*` symbol live here so static archive linking
 * (`libferro_lean_shim.a`) + `-ffunction-sections -fdata-sections` + `-Wl,-dead_strip` /
 * `-Wl,--gc-sections` eliminates every uncalled area and symbol from the final binary.
 */

#ifndef FERRO_LEAN_SHIM_COMMON_H
#define FERRO_LEAN_SHIM_COMMON_H

#include <lean/lean.h>

#include <stdbool.h>
#include <stddef.h>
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
extern void *memset(void *, int, size_t);
extern size_t strlen(const char *);
extern char *getenv(const char *);
#else
#include <dlfcn.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
typedef void *ferro_lib_t;
#endif

#if defined(__GNUC__) || defined(__clang__)
#  define FERRO_UNLIKELY(x) __builtin_expect(!!(x), 0)
#else
#  define FERRO_UNLIKELY(x) (x)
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

/* ---- Exact C ABI Struct Layouts (src/FerroUI.CApi/include/ferroui.h) ---- */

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
    const char *data;
    int64_t length;
} FerroStr;

typedef struct {
    double x;
    double y;
} FerroPoint;

typedef struct {
    double width;
    double height;
} FerroSize;

typedef struct {
    double x;
    double y;
    double width;
    double height;
} FerroRect;

typedef struct {
    double left;
    double top;
    double right;
    double bottom;
} FerroThickness;

typedef struct {
    uint8_t *data;
    int64_t length;
    int64_t lock;
} FerroBufferView;

typedef union {
    int64_t integer;
    double number;
    FerroHandle handle;
    FerroStr text;
    FerroPoint point;
    FerroSize size;
    FerroRect rect;
    FerroThickness thickness;
    FerroBufferView buffer;
} FerroValueData;

typedef struct {
    int32_t kind;
    int32_t reserved;
    FerroValueData data;
} FerroValue;

typedef struct {
    FerroHandle object;
    int64_t property;
    FerroValue value;
    FerroStatus status;
    int32_t reserved;
} FerroValueRecord;

typedef struct {
    uint32_t layout;
    int32_t format;
    int32_t alpha;
    int32_t width;
    int32_t height;
    int32_t stride;
    uint8_t *data;
    int64_t length;
    uint64_t generation;
} FerroBuffer;

typedef struct {
    double offset;
    int64_t argb;
} FerroGradientStop;

typedef struct {
    double width;
    double height;
    double width_with_whitespace;
    double baseline;
    double extent;
    int32_t line_count;
    int32_t truncated;
} FerroTextMetrics;

typedef struct {
    int64_t start;
    int64_t length;
    double x;
    double y;
    double width;
    double height;
    double baseline;
} FerroTextLine;

/* ---- Exact C ABI Callback Typedefs ---- */

typedef int64_t (*FerroAnimationFn)(int64_t token, int64_t run);
typedef int64_t (*FerroStartFn)(int64_t token);
typedef FerroStatus (*FerroAssetFn)(int64_t token, const char *uri, int64_t length, int64_t request);
typedef void (*FerroReleaseFn)(void *user_data);
typedef int64_t (*FerroAssetDoneFn)(int64_t token, int64_t request, FerroStatus status);
typedef void (*FerroWakeFn)(int64_t token);
typedef int64_t (*FerroClockFn)(int64_t token);
typedef int64_t (*FerroEventFn)(int64_t token, FerroHandle sender, int64_t arg);
typedef int64_t (*FerroEventDataFn)(void *user_data, FerroHandle sender, int64_t arg);
typedef FerroStatus (*FerroCreateFn)(void *class_data, FerroHandle object);
typedef FerroStatus (*FerroLayoutFn)(void *data, FerroHandle object, double aw, double ah, double *w, double *h);
typedef FerroStatus (*FerroRenderFn)(void *data, FerroHandle object, int64_t context);
typedef FerroStatus (*FerroNotifyFn)(void *data, FerroHandle object, int64_t arg);
typedef FerroStatus (*FerroPointerFn)(void *data, FerroHandle object, int32_t kind, double x, double y, int64_t modifiers);
typedef FerroStatus (*FerroKeyFn)(void *data, FerroHandle object, int32_t kind, int64_t key, int64_t modifiers);
typedef void (*FerroReleaseDataFn)(void *data);
typedef int64_t (*FerroEventValuesFn)(int64_t token, FerroHandle sender, const FerroValue *args, int64_t count);
typedef int64_t (*FerroPostFn)(int64_t token);
typedef void (*FerroPostDataFn)(void *user_data);
typedef int64_t (*FerroTimerFn)(int64_t token, int64_t elapsed);
typedef FerroHandle (*FerroTemplateFn)(int64_t token, int64_t key, FerroHandle existing);
typedef int64_t (*FerroChildrenFn)(int64_t token, int64_t key);
typedef int64_t (*FerroCommandFn)(int64_t token, int64_t parameter);
typedef int64_t (*FerroLogFn)(int64_t token, int64_t level, const char *area, const char *message);
typedef int64_t (*FerroCompletionFn)(int64_t token, int64_t operation, FerroStatus status);
typedef int64_t (*FerroCompletionDataFn)(void *user_data, int64_t operation, FerroStatus status);
typedef int64_t (*FerroProgressFn)(int64_t token, int64_t operation, double progress);
typedef FerroStatus (*FerroInputFn)(void *data, FerroHandle object, int32_t kind);
typedef FerroStatus (*FerroAutomationFn)(void *data, FerroHandle object, int32_t query, double argument);
typedef FerroHandle (*FerroFocusAdornerFn)(void *user_data, FerroHandle control);

/* ---- Shared Dynamic Loader, Local Error State & Lean Boxing Helpers ---- */

ferro_lib_t ferro_get_lib(void);
void *ferro_load_sym(ferro_lib_t lib, const char *name);
void ferro_set_local_err(FerroStatus code, const char *msg);
void ferro_set_not_supported(const char *sym);
extern bool ferro_g_has_local_err;
void ferro_clear_local_err_slow(void);
static inline void ferro_clear_local_err(void) {
    if (FERRO_UNLIKELY(ferro_g_has_local_err)) {
        ferro_clear_local_err_slow();
    }
}
const char *ferro_local_err_msg(void);
FerroStatus ferro_local_err_code(void);

int64_t ferro_consume_io_i64_result(lean_object *res);
int32_t ferro_consume_io_i32_result(lean_object *res);
void ferro_lean_release_obj(void *user_data);

/* Per-function zero-global-root lazy symbol resolution.
 * Each wrapper caches its own symbol pointer in a local static inside its own
 * `-ffunction-sections -fdata-sections` section so unused functions and symbol
 * name strings are completely dead-stripped by the linker. */
#define FERRO_RESOLVE(ret_ty, var, args_paren, sym_name) \
    static ret_ty (*var) args_paren = NULL; \
    if (FERRO_UNLIKELY((var) == NULL)) { \
        ferro_lib_t _flib = ferro_get_lib(); \
        if (_flib) { *(void **)(&(var)) = ferro_load_sym(_flib, (sym_name)); } \
    }

static inline lean_obj_res ok_i32(int32_t v) { return lean_io_result_mk_ok(lean_box_uint32((uint32_t)v)); }
static inline lean_obj_res ok_u32(uint32_t v) { return lean_io_result_mk_ok(lean_box_uint32(v)); }
static inline lean_obj_res ok_i64(int64_t v) { return lean_io_result_mk_ok(lean_box_uint64((uint64_t)v)); }
static inline lean_obj_res ok_u64(uint64_t v) { return lean_io_result_mk_ok(lean_box_uint64(v)); }
static inline lean_obj_res ok_usize(size_t v) { return lean_io_result_mk_ok(lean_box_usize(v)); }
static inline lean_obj_res ok_f64(double v) { return lean_io_result_mk_ok(lean_box_float(v)); }
static inline lean_obj_res ok_bool(bool v) { return lean_io_result_mk_ok(lean_box(v ? 1 : 0)); }
static inline lean_obj_res ok_unit(void) { return lean_io_result_mk_ok(lean_box(0)); }
static inline lean_obj_res ok_cstr(const char *s) { return lean_io_result_mk_ok(lean_mk_string(s ? s : "")); }

static inline lean_obj_res ferro_mk_pair(lean_obj_arg a, lean_obj_arg b) {
    lean_object *p = lean_alloc_ctor(0, 2, 0);
    lean_ctor_set(p, 0, a);
    lean_ctor_set(p, 1, b);
    return p;
}

static inline lean_obj_res ferro_mk_bytes(const void *src, size_t len) {
    lean_object *ba = lean_alloc_sarray(1, len, len);
    if (len > 0 && src != NULL) {
        memcpy(lean_sarray_cptr(ba), src, len);
    }
    return ba;
}

static inline lean_obj_res ok_bytes(const void *src, size_t len) {
    return lean_io_result_mk_ok(ferro_mk_bytes(src, len));
}

/* Convert a Lean UTF-8 String to a freshly allocated UTF-16LE buffer (caller frees). */
uint16_t *ferro_utf8_to_utf16(const char *utf8, size_t utf8_len, int64_t *out_units);

#endif /* FERRO_LEAN_SHIM_COMMON_H */
