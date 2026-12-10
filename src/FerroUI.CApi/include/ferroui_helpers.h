/* Convenience helpers for C over the C ABI of FerroUI (docs/c-abi.md, section 30.2).
 *
 * Hand-written, not generated: static inline functions and macros on top of ferroui.h, which
 * compile to the calls they stand for, so a program that uses them pays nothing for them.
 *
 *   #include "ferroui_helpers.h"
 *
 *   FERRO_AUTO FerroHandle text = ferro_new_text_block("Hello");     released at the end of the scope
 *   FERRO_TRY(ferro_set_f64(text, FERRO_PROP("FontSize"), 20));      returns the status on a failure
 *   ferro_set_str(text, FERRO_PROP("Text"), FERRO_STR("Hi"));        a literal with its length
 */

#ifndef FERROUI_HELPERS_H
#define FERROUI_HELPERS_H

#include "ferroui.h"

#ifdef __cplusplus
extern "C" {
#endif

/* ---- strings and IDs -------------------------------------------------------------------------- */

/* A string literal and its length in bytes, as two arguments: ferro_set_str(object, property,
 * FERRO_STR("Text")). The length is known at compile time, so the library does not measure it. */
#define FERRO_STR(literal) (literal), ((int64_t)(sizeof(literal) - 1))

/* The ID of a class, a property or an event named by a literal. Each use looks the name up: keep
 * the ID in a variable for a call that runs often. */
#define FERRO_TYPE(name) ferro_type_id(FERRO_STR(name))
#define FERRO_PROP(name) ferro_property_id(FERRO_STR(name))
#define FERRO_EVENT(name) ferro_event_id(FERRO_STR(name))

/* ---- statuses --------------------------------------------------------------------------------- */

/* Evaluates a call that returns a status (or a negative status among IDs and counts) and returns
 * it from the enclosing function when it is a failure. */
#define FERRO_TRY(call)                                                                            \
    do {                                                                                           \
        int64_t ferro_try_status_ = (int64_t)(call);                                               \
        if (ferro_try_status_ < 0) return (FerroStatus)ferro_try_status_;                          \
    } while (0)

/* Evaluates a call that returns a status (or an ID or a count) and jumps to `label` when it is a
 * failure. */
#define FERRO_CHECK(call, label)                                                                   \
    do {                                                                                           \
        if ((int64_t)(call) < 0) goto label;                                                       \
    } while (0)

/* Evaluates a call that returns a handle and jumps to `label` when it is 0 (the failure is the
 * last error: ferro_last_error()). */
#define FERRO_CHECK_HANDLE(call, label)                                                            \
    do {                                                                                           \
        if ((call) == 0) goto label;                                                               \
    } while (0)

/* ---- handles released with their scope ---------------------------------------------------------- */

/* Gives back the reference of `*handle` (nothing for 0): the cleanup function of FERRO_AUTO. */
static inline void ferro_release_at(FerroHandle *handle) {
    if (*handle != 0) {
        ferro_release(*handle);
        *handle = 0;
    }
}

/* Moves a handle out of a FERRO_AUTO variable: the variable no longer releases it. */
static inline FerroHandle ferro_take(FerroHandle *handle) {
    FerroHandle taken = *handle;
    *handle = 0;
    return taken;
}

/* A variable whose handle is released when the scope ends, on compilers with the cleanup
 * attribute (GCC, Clang). Elsewhere it is a plain variable, and the program releases it. */
#if defined(__GNUC__) || defined(__clang__)
#define FERRO_AUTO __attribute__((cleanup(ferro_release_at)))
#else
#define FERRO_AUTO
#endif

/* ---- builders of common trees --------------------------------------------------------------------- */

/* An object of the class named `type`: its handle with one reference, or 0. */
static inline FerroHandle ferro_new(const char *type) {
    return ferro_create(ferro_type_id(type, -1));
}

/* A text block that shows `text`. */
static inline FerroHandle ferro_new_text_block(const char *text) {
    FerroHandle block = ferro_new("TextBlock");
    if (block != 0 && ferro_set_str(block, ferro_property_id(FERRO_STR("Text")), text, -1) != FERRO_OK) {
        ferro_release_at(&block);
    }
    return block;
}

/* A button with `content` as its text, and `on_click` (may be 0) subscribed to its clicks. */
static inline FerroHandle ferro_new_button(const char *content, FerroEventFn on_click, int64_t token) {
    FerroHandle button = ferro_new("Button");
    if (button == 0) return 0;
    if (ferro_set_str(button, ferro_property_id(FERRO_STR("Content")), content, -1) != FERRO_OK ||
        (on_click && ferro_subscribe(button, ferro_event_id(FERRO_STR("Click")), on_click, token) < 0)) {
        ferro_release_at(&button);
    }
    return button;
}

/* A panel of the class `type` (StackPanel, WrapPanel, ...) with `count` children. The panel holds
 * the children: their references are given back, also when the call fails. */
static inline FerroHandle ferro_new_panel(const char *type, const FerroHandle *children, int64_t count) {
    FerroHandle panel = ferro_new(type);
    for (int64_t index = 0; index < count; index++) {
        if (panel != 0 && ferro_add_child(panel, children[index]) != FERRO_OK) {
            ferro_release_at(&panel);
        }
        if (children[index] != 0) ferro_release(children[index]);
    }
    return panel;
}

/* A window with `title` and `content` (whose reference it takes over; 0 for none). */
static inline FerroHandle ferro_new_window(const char *title, FerroHandle content) {
    FerroHandle window = ferro_new("Window");
    if (window != 0 && (ferro_set_str(window, ferro_property_id(FERRO_STR("Title")), title, -1) != FERRO_OK ||
                        (content != 0 && ferro_add_child(window, content) != FERRO_OK))) {
        ferro_release_at(&window);
    }
    if (content != 0) ferro_release(content);
    return window;
}

/* ---- tagged values (section 26) ------------------------------------------------------------------ */

static inline FerroValue ferro_value_f64(double number) {
    FerroValue value;
    value.kind = FERRO_VALUE_F64;
    value.reserved = 0;
    value.data.number = number;
    return value;
}

static inline FerroValue ferro_value_i64(int64_t integer) {
    FerroValue value;
    value.kind = FERRO_VALUE_I64;
    value.reserved = 0;
    value.data.integer = integer;
    return value;
}

static inline FerroValue ferro_value_bool(bool flag) {
    FerroValue value;
    value.kind = FERRO_VALUE_BOOL;
    value.reserved = 0;
    value.data.integer = flag ? 1 : 0;
    return value;
}

/* Text borrowed until the call that takes the value returns; NUL-terminated. */
static inline FerroValue ferro_value_text(const char *text) {
    FerroValue value;
    value.kind = FERRO_VALUE_TEXT;
    value.reserved = 0;
    value.data.text.data = text;
    value.data.text.length = -1;
    return value;
}

static inline FerroValue ferro_value_handle(FerroHandle handle) {
    FerroValue value;
    value.kind = FERRO_VALUE_HANDLE;
    value.reserved = 0;
    value.data.handle = handle;
    return value;
}

/* A colour as 0xAARRGGBB. */
static inline FerroValue ferro_value_color(uint32_t argb) {
    FerroValue value;
    value.kind = FERRO_VALUE_COLOR;
    value.reserved = 0;
    value.data.integer = (int64_t)argb;
    return value;
}

static inline FerroValue ferro_value_thickness(double left, double top, double right, double bottom) {
    FerroValue value;
    value.kind = FERRO_VALUE_THICKNESS;
    value.reserved = 0;
    value.data.thickness.left = left;
    value.data.thickness.top = top;
    value.data.thickness.right = right;
    value.data.thickness.bottom = bottom;
    return value;
}

/* A record of ferro_set_values: `property` is an ID. */
static inline FerroValueRecord ferro_record(FerroHandle object, int64_t property, FerroValue value) {
    FerroValueRecord record;
    record.object = object;
    record.property = property;
    record.value = value;
    record.status = FERRO_OK;
    record.reserved = 0;
    return record;
}

#ifdef __cplusplus
}
#endif

#endif /* FERROUI_HELPERS_H */
