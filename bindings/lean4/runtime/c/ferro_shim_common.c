/* FerroUI Lean 4 C11 Shared Shim Runtime (Zero Global Roots).
 *
 * Opens `libferroui_capi` once on first call, resolves symbols lazily per wrapper,
 * maintains thread-local error messages (naming `ferroui.json` for absent symbols),
 * and provides Lean 4.36.0 IO/UTF-16 interop helpers.
 */

#include "ferro_shim_common.h"

static ferro_lib_t g_lib = NULL;
static bool g_lib_tried = false;

static _Thread_local char g_local_err[512];
static _Thread_local FerroStatus g_local_err_code = 0;
bool ferro_g_has_local_err = false;

static void ferro_append_cstr(char *dst, size_t cap, size_t *pos, const char *src) {
    if (!src || cap == 0) return;
    while (*src && *pos + 1 < cap) {
        dst[(*pos)++] = *src++;
    }
    dst[*pos] = '\0';
}

void ferro_set_local_err(FerroStatus code, const char *msg) {
    g_local_err_code = code;
    ferro_g_has_local_err = true;
    size_t pos = 0;
    g_local_err[0] = '\0';
    ferro_append_cstr(g_local_err, sizeof(g_local_err), &pos, msg ? msg : "unknown error");
}

void ferro_set_not_supported(const char *sym) {
    g_local_err_code = FERRO_NOT_SUPPORTED;
    ferro_g_has_local_err = true;
    size_t pos = 0;
    g_local_err[0] = '\0';
    ferro_append_cstr(g_local_err, sizeof(g_local_err), &pos, "symbol '");
    ferro_append_cstr(g_local_err, sizeof(g_local_err), &pos, sym);
    ferro_append_cstr(g_local_err, sizeof(g_local_err), &pos,
                      "' is not exported by the loaded FerroUI library; add its area or function to ferroui.json and rebuild the library");
}

void ferro_clear_local_err_slow(void) {
    g_local_err_code = 0;
    g_local_err[0] = '\0';
    ferro_g_has_local_err = false;
}

const char *ferro_local_err_msg(void) {
    return g_local_err;
}

FerroStatus ferro_local_err_code(void) {
    return g_local_err_code;
}

static ferro_lib_t ferro_open_lib(const char *path) {
#if defined(_WIN32)
    return LoadLibraryA(path);
#else
    return dlopen(path, RTLD_NOW | RTLD_LOCAL);
#endif
}

void *ferro_load_sym(ferro_lib_t lib, const char *name) {
    if (!lib || !name) return NULL;
#if defined(_WIN32)
    return GetProcAddress(lib, name);
#else
    return dlsym(lib, name);
#endif
}

ferro_lib_t ferro_get_lib(void) {
    if (g_lib_tried) return g_lib;
    g_lib_tried = true;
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
    }
    return g_lib;
}

int64_t ferro_consume_io_i64_result(lean_object *res) {
    if (lean_io_result_is_ok(res)) {
        int64_t v = (int64_t)lean_unbox_uint64(lean_io_result_get_value(res));
        lean_dec_ref(res);
        return v;
    }
    lean_io_result_show_error(res);
    lean_dec_ref(res);
    return FERRO_ERROR;
}

int32_t ferro_consume_io_i32_result(lean_object *res) {
    if (lean_io_result_is_ok(res)) {
        int32_t v = (int32_t)lean_unbox_uint32(lean_io_result_get_value(res));
        lean_dec_ref(res);
        return v;
    }
    lean_io_result_show_error(res);
    lean_dec_ref(res);
    return FERRO_ERROR;
}

void ferro_lean_release_obj(void *user_data) {
    if (user_data) lean_dec((lean_object *)user_data);
}

uint16_t *ferro_utf8_to_utf16(const char *utf8, size_t utf8_len, int64_t *out_units) {
    uint16_t *buf = (uint16_t *)malloc((utf8_len + 1) * sizeof(uint16_t));
    if (!buf) {
        *out_units = 0;
        return NULL;
    }
    size_t i = 0, out = 0;
    while (i < utf8_len) {
        uint8_t c = (uint8_t)utf8[i];
        uint32_t cp = 0;
        if (c < 0x80) {
            cp = c;
            i += 1;
        } else if ((c & 0xE0) == 0xC0 && i + 1 < utf8_len) {
            cp = ((uint32_t)(c & 0x1F) << 6) | (uint32_t)(utf8[i + 1] & 0x3F);
            i += 2;
        } else if ((c & 0xF0) == 0xE0 && i + 2 < utf8_len) {
            cp = ((uint32_t)(c & 0x0F) << 12) | ((uint32_t)(utf8[i + 1] & 0x3F) << 6) | (uint32_t)(utf8[i + 2] & 0x3F);
            i += 3;
        } else if ((c & 0xF8) == 0xF0 && i + 3 < utf8_len) {
            cp = ((uint32_t)(c & 0x07) << 18) | ((uint32_t)(utf8[i + 1] & 0x3F) << 12)
                 | ((uint32_t)(utf8[i + 2] & 0x3F) << 6) | (uint32_t)(utf8[i + 3] & 0x3F);
            i += 4;
        } else {
            cp = 0xFFFD;
            i += 1;
        }
        if (cp <= 0xFFFF) {
            buf[out++] = (uint16_t)cp;
        } else {
            cp -= 0x10000;
            buf[out++] = (uint16_t)(0xD800 | (cp >> 10));
            buf[out++] = (uint16_t)(0xDC00 | (cp & 0x3FF));
        }
    }
    buf[out] = 0;
    *out_units = (int64_t)out;
    return buf;
}
