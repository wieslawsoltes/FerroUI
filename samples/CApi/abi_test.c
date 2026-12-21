/* Tests of the C ABI of FerroUI, from C (docs/c-abi.md, section 9): status codes, the UI thread
 * rule, bad handles, ID lookups, string lengths, values, children, events, posted work, getters
 * with a fallback, timers, the data of the event being handled and the focus, frames, signals
 * shared through memory (section 14), a control written in C (section 15), asynchronous
 * operations (section 21), the platform services (section 22), collections (section 23), themes
 * and resources (section 24), screens, windows and system settings (section 25), diagnostics
 * (section 26), the shared-buffer pattern of images (section 32), text and geometry for custom
 * drawing (section 33), the data of input events (section 34), the accessibility of classes
 * written in C (section 35) and animations on the manual clock (section 36). No
 * window is opened: the thread is made the UI thread with ferro_init and driven with
 * ferro_run_jobs, so the tests run without a display and without the desktop platform.
 *
 *   make -C samples/CApi test */

#define _POSIX_C_SOURCE 200809L

#include <math.h>
#include <pthread.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#include "ferroui.h"
#include "ferroui_helpers.h"
#include "gauge.h"

static int failures;
static int checks;

#define CHECK(condition)                                                                         \
    do {                                                                                         \
        checks++;                                                                                \
        if (!(condition)) {                                                                      \
            failures++;                                                                          \
            fprintf(stderr, "%s:%d: CHECK(%s) failed; last error: %s\n", __FILE__, __LINE__,    \
                    #condition, ferro_last_error());                                             \
        }                                                                                        \
    } while (0)

#define CHECK_STATUS(expected, call) CHECK((call) == (expected))

static FerroHandle create(const char *type) {
    FerroHandle object = ferro_create(ferro_type_id(type, -1));
    CHECK(object != 0);
    return object;
}

static int64_t prop(const char *name) {
    return ferro_property_id(name, -1);
}

static void test_ids(void) {
    int64_t button = ferro_type_id("Button", -1);
    CHECK(button > 0);
    CHECK(ferro_type_id("Button", 6) == button);
    CHECK(ferro_type_id("ButtonXYZ", 6) == button);
    CHECK(ferro_type_id("FerroUI.Controls.Button", -1) == button);
    CHECK(ferro_type_id("NoSuchType", -1) == FERRO_NOT_FOUND);
    CHECK(ferro_last_error_code() == FERRO_NOT_FOUND);
    CHECK(strstr(ferro_last_error(), "NoSuchType") != NULL);
    CHECK(ferro_property_id("Text", -1) == ferro_property_id("Text", 4));
    CHECK(ferro_property_id("Text", -1) > 0);
    CHECK(ferro_property_id(NULL, 0) == FERRO_INVALID_ARGUMENT);
    CHECK(ferro_property_id(NULL, 2) == FERRO_NULL_POINTER);
    CHECK(ferro_event_id("Click", -1) > 0);
    const char not_utf8[] = {'a', (char)0xff, 0};
    CHECK(ferro_property_id(not_utf8, -1) == FERRO_INVALID_UTF8);
}

static void test_handles(void) {
    FerroHandle text = create("TextBlock");
    CHECK(ferro_type_of(text) == ferro_type_id("TextBlock", -1));
    CHECK_STATUS(FERRO_OK, ferro_retain(text));
    CHECK_STATUS(FERRO_OK, ferro_release(text));
    CHECK_STATUS(FERRO_OK, ferro_release(text));
    CHECK_STATUS(FERRO_BAD_HANDLE, ferro_release(text));
    CHECK_STATUS(FERRO_BAD_HANDLE, ferro_set_f64(text, prop("FontSize"), 10));
    CHECK_STATUS(FERRO_BAD_HANDLE, ferro_release(0));
    CHECK_STATUS(FERRO_BAD_HANDLE, ferro_set_f64((FerroHandle)0x123456789ull, prop("FontSize"), 10));
    CHECK(ferro_create(0) == 0);
    CHECK(ferro_last_error_code() == FERRO_NOT_FOUND);
}

static void test_values(void) {
    FerroHandle text = create("TextBlock");
    CHECK_STATUS(FERRO_OK, ferro_set_str(text, prop("Text"), "Hello, World!", -1));
    int64_t length = -1;
    char small[4];
    CHECK_STATUS(FERRO_BUFFER_TOO_SMALL, ferro_get_str(text, prop("Text"), small, sizeof small, &length));
    CHECK(length == 13);
    CHECK_STATUS(FERRO_BUFFER_TOO_SMALL, ferro_get_str(text, prop("Text"), NULL, 0, &length));
    char buffer[32];
    CHECK_STATUS(FERRO_OK, ferro_get_str(text, prop("Text"), buffer, sizeof buffer, &length));
    CHECK(strcmp(buffer, "Hello, World!") == 0);
    /* A length takes that many bytes of the string. */
    CHECK_STATUS(FERRO_OK, ferro_set_str(text, prop("Text"), "Hello, World!", 5));
    CHECK(strcmp(ferro_get_cstr(text, prop("Text")), "Hello") == 0);

    double size = 0;
    CHECK_STATUS(FERRO_OK, ferro_set_f64(text, prop("FontSize"), 28));
    CHECK_STATUS(FERRO_OK, ferro_get_f64(text, prop("FontSize"), &size));
    CHECK(size == 28);
    bool enabled = true;
    CHECK_STATUS(FERRO_OK, ferro_set_bool(text, prop("IsEnabled"), false));
    CHECK_STATUS(FERRO_OK, ferro_get_bool(text, prop("IsEnabled"), &enabled));
    CHECK(!enabled);
    int64_t row = 0;
    CHECK_STATUS(FERRO_OK, ferro_set_i64(text, prop("Grid.Row"), 3));
    CHECK_STATUS(FERRO_OK, ferro_get_i64(text, prop("Grid.Row"), &row));
    CHECK(row == 3);
    CHECK_STATUS(FERRO_INVALID_VALUE, ferro_set_i64(text, prop("Grid.Row"), -1));
    CHECK_STATUS(FERRO_READ_ONLY, ferro_set_f64(text, prop("Bounds"), 1));
    CHECK_STATUS(FERRO_NOT_FOUND, ferro_set_f64(text, prop("Orientation"), 1));
    CHECK_STATUS(FERRO_NULL_POINTER, ferro_get_f64(text, prop("FontSize"), NULL));

    FerroHandle panel = create("StackPanel");
    CHECK_STATUS(FERRO_OK, ferro_set_str(panel, prop("Orientation"), "Horizontal", -1));
    CHECK(strcmp(ferro_get_cstr(panel, prop("Orientation")), "Horizontal") == 0);
    CHECK_STATUS(FERRO_TYPE_MISMATCH, ferro_set_handle(text, prop("FontSize"), panel));
    ferro_release(panel);
    ferro_release(text);
}

/* Tagged values and batches (#2110): many properties of many objects in one call. */
static FerroValueRecord value_record(FerroHandle object, const char *property, FerroValue value) {
    FerroValueRecord record = {object, prop(property), value, 1, 0};
    return record;
}

static int64_t value_events;

static int64_t on_click_values(int64_t token, FerroHandle sender, const FerroValue *args, int64_t count) {
    CHECK(token == 5 && sender != 0);
    CHECK(count == 1);
    CHECK(args[0].kind == FERRO_VALUE_TEXT);
    CHECK(args[0].data.text.length == 2 && memcmp(args[0].data.text.data, "Go", 2) == 0);
    value_events += 1;
    return 0;
}

static void test_tagged_values(void) {
    _Static_assert(sizeof(FerroValue) == 40, "FerroValue is 40 bytes");
    _Static_assert(sizeof(FerroValueRecord) == 64, "FerroValueRecord is 64 bytes");
    FerroHandle text = create("TextBlock");
    FerroValue size = {.kind = FERRO_VALUE_F64, .data.number = 19};
    FerroValue words = {.kind = FERRO_VALUE_TEXT, .data.text = {"Batched", -1}};
    FerroValue margin = {.kind = FERRO_VALUE_THICKNESS, .data.thickness = {1, 2, 3, 4}};
    FerroValue color = {.kind = FERRO_VALUE_COLOR, .data.integer = 0xFF336699};
    FerroValue bad_row = {.kind = FERRO_VALUE_I64, .data.integer = -1};
    FerroValueRecord records[] = {
        value_record(text, "FontSize", size), value_record(text, "Text", words),
        value_record(text, "Margin", margin), value_record(text, "Background", color),
        value_record(text, "Grid.Row", bad_row),
    };
    CHECK(ferro_set_values(records, 5) == 1);
    CHECK(records[0].status == FERRO_OK && records[3].status == FERRO_OK);
    CHECK(records[4].status == FERRO_INVALID_VALUE);
    CHECK(strcmp(ferro_get_cstr(text, prop("Text")), "Batched") == 0);

    FerroValue any = {.kind = FERRO_VALUE_NULL};
    FerroValueRecord reads[] = {
        value_record(text, "FontSize", any), value_record(text, "Text", any),
        value_record(text, "Margin", any), value_record(text, "Background", any),
    };
    CHECK(ferro_get_values(reads, 4) == 0);
    CHECK(reads[0].value.kind == FERRO_VALUE_F64 && reads[0].value.data.number == 19);
    CHECK(reads[1].value.kind == FERRO_VALUE_TEXT && strcmp(reads[1].value.data.text.data, "Batched") == 0);
    CHECK(reads[2].value.kind == FERRO_VALUE_THICKNESS && reads[2].value.data.thickness.bottom == 4);
    CHECK(reads[3].value.kind == FERRO_VALUE_COLOR && reads[3].value.data.integer == 0xFF336699);

    FerroValue one;
    CHECK_STATUS(FERRO_OK, ferro_get_value(text, prop("FontSize"), FERRO_VALUE_F64, &one));
    CHECK(one.data.number == 19);
    CHECK_STATUS(FERRO_NULL_POINTER, ferro_set_value(text, prop("FontSize"), NULL));
    CHECK(ferro_set_values(NULL, 1) == FERRO_NULL_POINTER);

    FerroHandle button = create("Button");
    CHECK_STATUS(FERRO_OK, ferro_set_str(button, prop("Content"), "Go", -1));
    int64_t subscription = ferro_subscribe_values(button, ferro_event_id("Click", -1), prop("Content"), on_click_values, 5);
    CHECK(subscription > 0);
    CHECK_STATUS(FERRO_OK, ferro_raise(button, ferro_event_id("Click", -1)));
    CHECK(value_events == 1);
    CHECK_STATUS(FERRO_OK, ferro_unsubscribe(subscription));
    ferro_release(button);
    ferro_release(text);
}

/* The function table (#2111): one symbol, every call, and what the library has. */
static void test_api_table(void) {
    const FerroApi *api = NULL;
    CHECK_STATUS(FERRO_OK, ferro_get_api(FERRO_ABI_VERSION, &api));
    CHECK(api != NULL);
    CHECK(api->size == sizeof(FerroApi));
    CHECK(api->version == FERRO_ABI_VERSION);
    CHECK(api->fingerprint == ferro_api_fingerprint());
    CHECK((api->features & FERRO_FEATURE_API_TABLE) != 0);
    CHECK(api->features == ferro_api_features());
    CHECK(api->abi_version != NULL && api->abi_version() == FERRO_ABI_VERSION);
    FerroHandle text = api->create(api->type_id("TextBlock", -1));
    CHECK(text != 0);
    CHECK_STATUS(FERRO_OK, api->set_f64(text, prop("FontSize"), 23));
    CHECK(ferro_get_f64_or(text, prop("FontSize"), 0) == 23);
    CHECK_STATUS(FERRO_OK, api->release(text));
    CHECK((api->set_values != NULL) == ((api->features & FERRO_FEATURE_VALUES) != 0));
    const FerroApi *none = NULL;
    CHECK_STATUS(FERRO_NOT_SUPPORTED, ferro_get_api(FERRO_ABI_VERSION + 1, &none));
    CHECK(none == NULL);
}

/* Handle lifetimes for garbage-collected languages (#2112). */
static int64_t destroyed;

static void destroy_wrapper(void *data) {
    destroyed += (int64_t)(intptr_t)data;
}

static void *finalizer_thread(void *argument) {
    FerroHandle handle = *(FerroHandle *)argument;
    CHECK(!ferro_is_ui_thread());
    CHECK_STATUS(FERRO_OK, ferro_release_any(handle));
    return NULL;
}

static void test_lifetimes(void) {
    FerroHandle text = create("TextBlock");
    pthread_t thread;
    CHECK(pthread_create(&thread, NULL, finalizer_thread, &text) == 0);
    pthread_join(thread, NULL);
    CHECK(ferro_release_pending() == 1);
    CHECK(ferro_release_drain() == 1);
    CHECK(ferro_retain(text) == FERRO_BAD_HANDLE);
    CHECK_STATUS(FERRO_OK, ferro_run_jobs());

    FerroHandle button = create("Button");
    FerroHandle content = create("TextBlock");
    CHECK_STATUS(FERRO_OK, ferro_set_handle(button, prop("Content"), content));
    int64_t weak = ferro_weak_new(content);
    CHECK(weak > 0);
    CHECK_STATUS(FERRO_OK, ferro_wrapper_set(content, (void *)(intptr_t)7, destroy_wrapper));
    CHECK_STATUS(FERRO_OK, ferro_release(content));
    FerroHandle again = ferro_weak_get(weak);
    CHECK(again != 0);
    CHECK(ferro_wrapper_get(again) == (void *)(intptr_t)7);
    CHECK_STATUS(FERRO_OK, ferro_release(again));
    CHECK(ferro_handle_count() > 0);
    int64_t types[4], counts[4];
    CHECK(ferro_handle_counts(4, types, counts) >= 1);
    CHECK_STATUS(FERRO_OK, ferro_release(button));
    CHECK(destroyed == 7);
    CHECK(ferro_weak_get(weak) == 0);
    CHECK_STATUS(FERRO_OK, ferro_weak_free(weak));
}

/* Host integration (#2113): an asset of a scheme of the host, and frames paced by the host. */
static FerroStatus asset_loader(int64_t token, const char *uri, int64_t length, int64_t request) {
    (void)token;
    if (length == (int64_t)strlen("capp://hello") && memcmp(uri, "capp://hello", (size_t)length) == 0) {
        return ferro_asset_add_bytes(request, (const uint8_t *)"hi", 2);
    }
    return FERRO_NOT_FOUND;
}

static int64_t fetched;

static int64_t asset_done(int64_t token, int64_t request, FerroStatus status) {
    CHECK(token == 3 && request > 0 && status == FERRO_OK);
    fetched += 1;
    return 0;
}

static int64_t frame_requests;

static void frame_request(int64_t token) {
    frame_requests += token;
}

static void test_host(void) {
    CHECK_STATUS(FERRO_OK, ferro_asset_scheme("capp", -1, asset_loader, 0));
    CHECK(ferro_asset_fetch("capp://hello", -1, asset_done, 3) > 0);
    CHECK(fetched == 0);
    CHECK_STATUS(FERRO_OK, ferro_run_jobs());
    CHECK(fetched == 1);
    CHECK_STATUS(FERRO_OK, ferro_asset_evict("capp://hello", -1));
    CHECK(ferro_asset_fetch("nobody://x", -1, NULL, 0) < 0);
    CHECK_STATUS(FERRO_INVALID_ARGUMENT, ferro_asset_scheme("not a scheme", -1, asset_loader, 0));

    CHECK_STATUS(FERRO_OK, ferro_app_frames_from_host(frame_request, 1));
    CHECK_STATUS(FERRO_INVALID_STATE, ferro_app_frames_from_host(frame_request, 1));
    CHECK(ferro_app_frame(16000) == 0);
    CHECK(!ferro_app_wants_frame());
}

/* ferroui_helpers.h and compiled markup (#2114). */
static FerroStatus helpers_try(FerroHandle object) {
    FERRO_TRY(ferro_set_f64(object, FERRO_PROP("FontSize"), 21));
    FERRO_TRY(ferro_set_i64(object, FERRO_PROP("Grid.Row"), -1));
    return FERRO_OK;
}

static int64_t helper_clicks;

static int64_t on_helper_click(int64_t token, FerroHandle sender, int64_t arg) {
    (void)sender;
    (void)arg;
    helper_clicks += token;
    return 0;
}

static void test_helpers(void) {
    int64_t text_id = FERRO_PROP("Text");
    CHECK(text_id == ferro_property_id("Text", -1));
    CHECK(FERRO_TYPE("Button") == ferro_type_id("Button", -1));
    {
        FERRO_AUTO FerroHandle block = ferro_new_text_block("helped");
        CHECK(block != 0);
        CHECK(strcmp(ferro_get_cstr(block, text_id), "helped") == 0);
        CHECK(helpers_try(block) == FERRO_INVALID_VALUE);
        CHECK(ferro_get_f64_or(block, FERRO_PROP("FontSize"), 0) == 21);
        CHECK_STATUS(FERRO_OK, ferro_set_str(block, text_id, FERRO_STR("literal")));
        CHECK(strcmp(ferro_get_cstr(block, text_id), "literal") == 0);
        FerroValueRecord records[] = {
            ferro_record(block, FERRO_PROP("Margin"), ferro_value_thickness(1, 2, 3, 4)),
            ferro_record(block, FERRO_PROP("Text"), ferro_value_text("from a value")),
        };
        CHECK(ferro_set_values(records, 2) == 0);
        CHECK(strcmp(ferro_get_cstr(block, text_id), "from a value") == 0);
    }
    FerroHandle children[2] = {ferro_new_text_block("one"), ferro_new_button("two", on_helper_click, 2)};
    FERRO_AUTO FerroHandle panel = ferro_new_panel("StackPanel", children, 2);
    CHECK(panel != 0);
    /* A window needs the platform, which this library may not have: a border holds the panel. */
    FERRO_AUTO FerroHandle border = ferro_new("Border");
    CHECK(border != 0);
    CHECK_STATUS(FERRO_OK, ferro_add_child(border, panel));
    FerroHandle taken = ferro_take(&panel);
    CHECK(panel == 0 && taken != 0);
    CHECK_STATUS(FERRO_OK, ferro_release(taken));
    CHECK(ferro_compiled_load("ferres://NoSuchAssembly/Main.xaml", -1, NULL, 0, NULL) == 0);
}

static int64_t clicks;

static int64_t on_click(int64_t token, FerroHandle sender, int64_t arg) {
    CHECK(arg == 0);
    clicks += token;
    /* A call back into the ABI from inside a handler. */
    CHECK_STATUS(FERRO_OK, ferro_set_str(sender, prop("Content"), "Clicked", -1));
    return 0;
}

static int released;

static int64_t on_click_data(void *user_data, FerroHandle sender, int64_t arg) {
    (void)sender;
    (void)arg;
    *(int *)user_data += 1;
    return 1; /* handled */
}

static void release_data(void *user_data) {
    (void)user_data;
    released++;
}

static void test_tree_and_events(void) {
    FerroHandle panel = create("StackPanel");
    FerroHandle button = create("Button");
    FerroHandle text = create("TextBlock");
    CHECK_STATUS(FERRO_OK, ferro_add_child(panel, button));
    CHECK_STATUS(FERRO_NOT_SUPPORTED, ferro_add_child(text, button));
    CHECK_STATUS(FERRO_OK, ferro_add_child(button, text));
    CHECK_STATUS(FERRO_INVALID_STATE, ferro_add_child(button, text));

    int64_t click = ferro_event_id("Click", -1);
    int64_t subscription = ferro_subscribe(button, click, on_click, 5);
    CHECK(subscription > 0);
    CHECK_STATUS(FERRO_OK, ferro_raise(button, click));
    CHECK(clicks == 5);
    CHECK(strcmp(ferro_get_cstr(button, prop("Content")), "Clicked") == 0);

    int count = 0;
    int64_t with_data = ferro_subscribe_data(panel, ferro_event_id("Button.Click", -1), on_click_data, &count, release_data);
    CHECK(with_data > 0);
    CHECK_STATUS(FERRO_OK, ferro_raise(button, click));
    CHECK(clicks == 10);
    CHECK(count == 1);
    CHECK_STATUS(FERRO_OK, ferro_unsubscribe(with_data));
    CHECK(released == 1);
    CHECK_STATUS(FERRO_OK, ferro_unsubscribe(subscription));
    CHECK_STATUS(FERRO_NOT_FOUND, ferro_unsubscribe(subscription));
    CHECK(ferro_subscribe(button, ferro_event_id("NoSuchEvent", -1), on_click, 0) == FERRO_NOT_FOUND);

    ferro_release(text);
    ferro_release(button);
    ferro_release(panel);
}

static FerroHandle shared_handle;
static int64_t posted;

static int64_t on_posted(int64_t token) {
    CHECK(ferro_is_ui_thread());
    posted += token;
    return 0;
}

static void *other_thread(void *argument) {
    (void)argument;
    CHECK(!ferro_is_ui_thread());
    CHECK_STATUS(FERRO_WRONG_THREAD, ferro_set_f64(shared_handle, prop("FontSize"), 3));
    CHECK_STATUS(FERRO_WRONG_THREAD, ferro_release(shared_handle));
    CHECK(ferro_create(ferro_type_id("Button", -1)) == 0);
    CHECK(ferro_last_error_code() == FERRO_WRONG_THREAD);
    CHECK_STATUS(FERRO_WRONG_THREAD, ferro_init());
    CHECK_STATUS(FERRO_WRONG_THREAD, ferro_run_jobs());
    /* IDs and posting work on any thread. */
    CHECK(ferro_type_id("TextBlock", -1) > 0);
    CHECK_STATUS(FERRO_OK, ferro_post(on_posted, 7));
    CHECK_STATUS(FERRO_NULL_POINTER, ferro_post(NULL, 0));
    return NULL;
}

static void test_threads(void) {
    shared_handle = create("TextBlock");
    pthread_t thread;
    CHECK(pthread_create(&thread, NULL, other_thread, NULL) == 0);
    pthread_join(thread, NULL);
    CHECK(posted == 0);
    CHECK_STATUS(FERRO_OK, ferro_run_jobs());
    CHECK(posted == 7);
    CHECK_STATUS(FERRO_OK, ferro_release(shared_handle));
}

/* Getters that return the value, for languages that cannot pass a pointer to a result. */
static void test_getters_with_a_fallback(void) {
    FerroHandle text = create("TextBlock");
    CHECK_STATUS(FERRO_OK, ferro_set_f64(text, prop("FontSize"), 17));
    CHECK(ferro_get_f64_or(text, prop("FontSize"), -1) == 17);
    CHECK(ferro_get_f64_or(text, prop("NoSuchProperty"), -1) == -1);
    CHECK(ferro_last_error_code() == FERRO_NOT_FOUND);
    CHECK_STATUS(FERRO_OK, ferro_set_i64(text, prop("Grid.Row"), 4));
    CHECK(ferro_get_i64_or(text, prop("Grid.Row"), -1) == 4);
    CHECK(ferro_get_i64_or(0, prop("Grid.Row"), -1) == -1);
    CHECK(ferro_last_error_code() == FERRO_BAD_HANDLE);
    CHECK_STATUS(FERRO_OK, ferro_set_bool(text, prop("IsEnabled"), false));
    CHECK(!ferro_get_bool_or(text, prop("IsEnabled"), true));
    CHECK(ferro_get_bool_or(text, prop("Text"), true));
    CHECK(ferro_last_error_code() == FERRO_TYPE_MISMATCH);
    ferro_release(text);
}

static int64_t ticks;
static int64_t elapsed;

static int64_t on_tick(int64_t token, int64_t microseconds) {
    CHECK(ferro_is_ui_thread());
    ticks++;
    elapsed += microseconds;
    /* The token is the number of ticks after which the timer stops itself. */
    return ticks >= token ? 1 : 0;
}

static int64_t nothing(int64_t token) {
    (void)token;
    return 0;
}

/* Waits for `ms` milliseconds and runs the work of the UI thread, the timers that are due
 * included. */
static void run_for(long ms) {
    struct timespec wait = {ms / 1000, (ms % 1000) * 1000000L};
    nanosleep(&wait, NULL);
    CHECK_STATUS(FERRO_OK, ferro_post(nothing, 0));
    CHECK_STATUS(FERRO_OK, ferro_run_jobs());
}

static void test_timers(void) {
    int64_t timer = ferro_timer_start(2, on_tick, 3);
    CHECK(timer > 0);
    for (int i = 0; i < 50 && ticks < 3; i++) {
        run_for(10);
    }
    CHECK(ticks == 3);
    CHECK(elapsed >= 3 * 2000);
    run_for(20);
    CHECK(ticks == 3);
    CHECK_STATUS(FERRO_NOT_FOUND, ferro_timer_stop(timer));
    timer = ferro_timer_start(1000, on_tick, 100);
    CHECK(timer > 0);
    CHECK_STATUS(FERRO_OK, ferro_timer_stop(timer));
    CHECK(ferro_timer_start(0, on_tick, 0) == FERRO_INVALID_ARGUMENT);
    CHECK(ferro_timer_start(10, NULL, 0) == FERRO_NULL_POINTER);
}

static int64_t event_data_in_click;

static int64_t on_click_reads_event_data(int64_t token, FerroHandle sender, int64_t arg) {
    (void)token;
    (void)sender;
    (void)arg;
    /* A click carries no pointer position, no button and no key. */
    if (isnan(ferro_event_x(0)) && ferro_last_error_code() == FERRO_NOT_SUPPORTED &&
        ferro_event_button() == FERRO_NOT_SUPPORTED && ferro_event_key() == NULL) {
        event_data_in_click++;
    }
    return 0;
}

static void test_event_data_and_focus(void) {
    CHECK(isnan(ferro_event_y(0)));
    CHECK(ferro_last_error_code() == FERRO_INVALID_STATE);
    CHECK(ferro_event_button() == FERRO_INVALID_STATE);
    CHECK(ferro_event_key() == NULL);
    FerroHandle button = create("Button");
    int64_t click = ferro_event_id("Click", -1);
    CHECK(ferro_subscribe(button, click, on_click_reads_event_data, 0) > 0);
    CHECK_STATUS(FERRO_OK, ferro_raise(button, click));
    CHECK(event_data_in_click == 1);
    /* Not in a window: no focus. */
    CHECK_STATUS(FERRO_INVALID_STATE, ferro_focus(button));
    CHECK_STATUS(FERRO_BAD_HANDLE, ferro_focus(0));
    ferro_release(button);
}

static int64_t frame_tags;

static int64_t on_frame_event(int64_t tag, FerroHandle sender, int64_t arg) {
    (void)sender;
    (void)arg;
    frame_tags += tag;
    return 0;
}

/* Frames: the scalar writer, a commit, a second commit that patches, the dispatcher of tags, and
 * the same frame as bytes of the layout of the API model. */
static void test_frames(void) {
    FerroHandle root = create("StackPanel");
    int64_t text = prop("Text");
    int64_t block = ferro_type_id("TextBlock", -1);
    int64_t click = ferro_event_id("Click", -1);
    CHECK_STATUS(FERRO_OK, ferro_frame_dispatcher(on_frame_event));
    for (int count = 0; count < 2; count++) {
        char label[32];
        snprintf(label, sizeof label, "Count %d", count);
        CHECK_STATUS(FERRO_OK, ferro_frame_begin());
        CHECK_STATUS(FERRO_OK, ferro_frame_open(block, 1));
        CHECK_STATUS(FERRO_OK, ferro_frame_str(text, label, -1));
        CHECK_STATUS(FERRO_OK, ferro_frame_close());
        CHECK_STATUS(FERRO_OK, ferro_frame_open(ferro_type_id("Button", -1), 2));
        CHECK_STATUS(FERRO_OK, ferro_frame_str(prop("Content"), "+", -1));
        CHECK_STATUS(FERRO_OK, ferro_frame_on(click, 10 + count, 0));
        CHECK_STATUS(FERRO_OK, ferro_frame_close());
        CHECK_STATUS(FERRO_OK, ferro_frame_commit(root));
    }
    FerroHandle label = ferro_frame_find(root, 1);
    CHECK(label != 0);
    CHECK(strcmp(ferro_get_cstr(label, text), "Count 1") == 0);
    FerroHandle button = ferro_frame_find(root, 2);
    CHECK_STATUS(FERRO_OK, ferro_raise(button, click));
    CHECK(frame_tags == 11);
    CHECK(ferro_frame_dispatch(5, 0, 0) == 0);
    CHECK(frame_tags == 16);
    CHECK_STATUS(FERRO_OK, ferro_release(button));
    CHECK_STATUS(FERRO_OK, ferro_release(label));

    /* The same element as bytes: OPEN(type, key), TEXT(property, length, bytes), CLOSE. */
    int64_t words[] = {
        1 | (24ll << 32), block, 1,
        3 | (32ll << 32), text, 5, 0,
        2 | (8ll << 32),
    };
    memcpy(&words[6], "bytes\0\0\0", 8);
    CHECK_STATUS(FERRO_OK, ferro_frame_commit_bytes(root, (const uint8_t *)words, sizeof words));
    label = ferro_frame_find(root, 1);
    CHECK(strcmp(ferro_get_cstr(label, text), "bytes") == 0);
    CHECK(ferro_frame_find(root, 2) == 0);
    CHECK_STATUS(FERRO_OK, ferro_release(label));
    CHECK_STATUS(FERRO_INVALID_STATE, ferro_frame_commit_bytes(root, (const uint8_t *)words, 3 * 8));
    CHECK_STATUS(FERRO_OK, ferro_frame_clear(root));
    CHECK_STATUS(FERRO_OK, ferro_frame_dispatcher(NULL));
    CHECK(ferro_api_fingerprint() != 0);
    CHECK_STATUS(FERRO_OK, ferro_release(root));
}

/* Signals shared through memory (docs/c-abi.md, section 14): a store and its dirty bit, applied to
 * a bound property; a watched property read with a load; a bind record of a frame. */
static void test_signals(void) {
    const FerroSignalTable *table = ferro_signal_table(128);
    CHECK(table != NULL && table->layout == FERRO_SIGNAL_LAYOUT && table->capacity % 64 == 0);
    _Atomic uint64_t *values = (_Atomic uint64_t *)table->values;
    _Atomic uint64_t *dirty = (_Atomic uint64_t *)table->dirty;
    _Atomic uint64_t *changed = (_Atomic uint64_t *)table->changed;
    FerroHandle block = create("TextBlock");
    int64_t size = ferro_signal_new(FERRO_SIGNAL_F64);
    CHECK(size >= 0);
    CHECK_STATUS(FERRO_OK, ferro_signal_set_f64(size, 14.0));
    CHECK(ferro_signal_bind(size, block, prop("FontSize")) > 0);
    CHECK(ferro_get_f64_or(block, prop("FontSize"), 0) == 14.0);
    /* The store of a language that writes memory: the value, then the bit with release order. */
    double next = 22.0;
    uint64_t bits;
    memcpy(&bits, &next, sizeof bits);
    atomic_store_explicit(&values[size], bits, memory_order_relaxed);
    atomic_fetch_or_explicit(&dirty[size / 64], 1ull << (size % 64), memory_order_release);
    CHECK(ferro_signals_apply() >= 1);
    CHECK(ferro_get_f64_or(block, prop("FontSize"), 0) == 22.0);
    CHECK_STATUS(FERRO_INVALID_ARGUMENT, ferro_signal_set_f64(1 << 30, 1.0));
    CHECK_STATUS(FERRO_TYPE_MISMATCH, ferro_signal_set_i64(size, 1));

    /* A watched text: typed into the box, read from the slot. */
    FerroHandle box = create("TextBox");
    int64_t typed = ferro_signal_new(FERRO_SIGNAL_TEXT);
    CHECK(ferro_signal_watch(typed, box, prop("Text")) > 0);
    int64_t version = ferro_signal_version(typed);
    CHECK_STATUS(FERRO_OK, ferro_set_str(box, prop("Text"), "typed", -1));
    CHECK(ferro_signal_version(typed) == version + 1);
    CHECK(atomic_load_explicit(&values[typed], memory_order_acquire) == 5);
    CHECK((atomic_load_explicit(&changed[typed / 64], memory_order_acquire) >> (typed % 64)) & 1);
    CHECK(strcmp(ferro_signal_get_cstr(typed), "typed") == 0);

    /* A bind record: the property follows the slot with no new frame. */
    FerroHandle root = create("Border");
    CHECK_STATUS(FERRO_OK, ferro_frame_begin());
    CHECK_STATUS(FERRO_OK, ferro_frame_open(ferro_type_id("TextBlock", -1), 1));
    CHECK_STATUS(FERRO_OK, ferro_frame_bind(prop("FontSize"), size));
    CHECK_STATUS(FERRO_OK, ferro_frame_close());
    CHECK_STATUS(FERRO_OK, ferro_frame_commit(root));
    FerroHandle framed = ferro_frame_find(root, 1);
    CHECK(ferro_get_f64_or(framed, prop("FontSize"), 0) == 22.0);
    CHECK_STATUS(FERRO_OK, ferro_signal_set_f64(size, 30.0));
    CHECK(ferro_signals_apply() == 1);
    CHECK(ferro_get_f64_or(framed, prop("FontSize"), 0) == 30.0);
    CHECK(ferro_get_f64_or(block, prop("FontSize"), 0) == 30.0);
    CHECK_STATUS(FERRO_OK, ferro_release(framed));
    CHECK_STATUS(FERRO_OK, ferro_frame_clear(root));

    CHECK_STATUS(FERRO_OK, ferro_signal_free(typed));
    CHECK_STATUS(FERRO_OK, ferro_signal_free(size));
    CHECK_STATUS(FERRO_OK, ferro_release(box));
    CHECK_STATUS(FERRO_OK, ferro_release(block));
    CHECK_STATUS(FERRO_OK, ferro_release(root));
}

/* A control written in C (gauge.h, docs/c-abi.md, section 15): created by its type ID and in a
 * frame, measured and arranged through its callbacks, with its data and its registered property. */
static void test_controls(void) {
    CHECK(gauge_register() > 0);
    CHECK(gauge_register() == gauge_class);
    CHECK(ferro_type_id("Gauge", -1) == gauge_class);
    FerroHandle gauge = ferro_create(gauge_class);
    CHECK(gauge != 0);
    CHECK(ferro_type_of(gauge) == gauge_class);
    Gauge *data = ferro_object_data(gauge);
    CHECK(data != NULL && data->track > 0 && data->fill > 0);
    CHECK_STATUS(FERRO_OK, ferro_layout_measure(gauge, 1000, 1000));
    CHECK(ferro_layout_desired_width(gauge) == 160 && ferro_layout_desired_height(gauge) == 16);
    CHECK_STATUS(FERRO_OK, ferro_layout_measure(gauge, 100, 1000));
    CHECK(ferro_layout_desired_width(gauge) == 100);
    CHECK_STATUS(FERRO_OK, ferro_layout_arrange(gauge, 0, 0, 120, 16));
    CHECK(data->width == 120 && data->height == 16);
    CHECK(ferro_get_f64_or(gauge, gauge_level, -1) == 0.5);
    CHECK_STATUS(FERRO_OK, ferro_set_f64(gauge, gauge_level, 0.75));
    CHECK(ferro_get_f64_or(gauge, gauge_level, -1) == 0.75);
    FerroHandle other = create("TextBlock");
    CHECK_STATUS(FERRO_NOT_FOUND, ferro_set_f64(other, gauge_level, 0.5));
    CHECK_STATUS(FERRO_OK, ferro_release(other));

    FerroHandle root = create("Border");
    CHECK_STATUS(FERRO_OK, ferro_frame_begin());
    CHECK_STATUS(FERRO_OK, ferro_frame_open(gauge_class, 1));
    CHECK_STATUS(FERRO_OK, ferro_frame_f64(gauge_level, 0.1));
    CHECK_STATUS(FERRO_OK, ferro_frame_close());
    CHECK_STATUS(FERRO_OK, ferro_frame_commit(root));
    FerroHandle framed = ferro_frame_find(root, 1);
    CHECK(ferro_type_of(framed) == gauge_class && ferro_get_f64_or(framed, gauge_level, -1) == 0.1);
    CHECK_STATUS(FERRO_OK, ferro_release(framed));
    CHECK_STATUS(FERRO_OK, ferro_frame_clear(root));
    CHECK_STATUS(FERRO_OK, ferro_release(root));
    CHECK_STATUS(FERRO_OK, ferro_release(gauge));
}

static int64_t completed_status = 1;
static int64_t completed_count;
static double reported_progress = -1;

static int64_t on_completed(int64_t token, int64_t operation, FerroStatus status) {
    CHECK(ferro_is_ui_thread());
    CHECK(token == 77);
    CHECK(operation > 0);
    completed_status = status;
    completed_count++;
    return 0;
}

static int64_t on_operation_progress(int64_t token, int64_t operation, double progress) {
    (void)token;
    (void)operation;
    reported_progress = progress;
    return 0;
}

static void test_operations(void) {
    /* An operation of the caller: completed from C, its callback from the dispatcher. */
    int64_t operation = ferro_operation_new();
    CHECK(operation > 0);
    CHECK_STATUS(FERRO_PENDING, ferro_operation_status(operation));
    CHECK_STATUS(FERRO_OK, ferro_operation_on_complete(operation, on_completed, 77));
    CHECK_STATUS(FERRO_OK, ferro_operation_on_progress(operation, on_operation_progress, 0));
    CHECK_STATUS(FERRO_OK, ferro_operation_set_progress(operation, 0.5));
    CHECK(ferro_operation_progress(operation) == 0.5);
    CHECK_STATUS(FERRO_OK, ferro_operation_add_str(operation, "picked.txt", -1));
    CHECK_STATUS(FERRO_OK, ferro_operation_set_value(operation, 1));
    CHECK_STATUS(FERRO_OK, ferro_operation_complete(operation, FERRO_OK, NULL, 0));
    CHECK(completed_count == 0);
    CHECK_STATUS(FERRO_OK, ferro_run_jobs());
    CHECK(reported_progress == 0.5);
    CHECK(completed_count == 1);
    CHECK(completed_status == FERRO_OK);
    CHECK(ferro_operation_value(operation) == 1);
    CHECK(ferro_operation_count(operation) == 1);
    const char *text = ferro_operation_cstr(operation, 0);
    CHECK(text != NULL && strcmp(text, "picked.txt") == 0);
    char buffer[32];
    int64_t length = 0;
    CHECK_STATUS(FERRO_OK, ferro_operation_str(operation, 0, buffer, sizeof buffer, &length));
    CHECK(length == 10 && strcmp(buffer, "picked.txt") == 0);
    const uint8_t *bytes = NULL;
    CHECK_STATUS(FERRO_OK, ferro_operation_bytes(operation, 0, &bytes, &length));
    CHECK(length == 10 && memcmp(bytes, "picked.txt", 10) == 0);
    CHECK(strcmp(ferro_operation_error(operation), "") == 0);
    CHECK_STATUS(FERRO_OK, ferro_operation_release(operation));
    CHECK_STATUS(FERRO_NOT_FOUND, ferro_operation_status(operation));

    /* A cancel: FERRO_CANCELED, also for a callback attached after the end. */
    operation = ferro_operation_new();
    CHECK_STATUS(FERRO_OK, ferro_operation_cancel(operation));
    CHECK_STATUS(FERRO_CANCELED, ferro_operation_status(operation));
    CHECK_STATUS(FERRO_INVALID_STATE, ferro_operation_cancel(operation));
    CHECK_STATUS(FERRO_OK, ferro_operation_on_complete(operation, on_completed, 77));
    CHECK(completed_count == 1);
    CHECK_STATUS(FERRO_OK, ferro_run_jobs());
    CHECK(completed_count == 2);
    CHECK(completed_status == FERRO_CANCELED);
    CHECK(ferro_operation_count(operation) == FERRO_CANCELED);
    CHECK_STATUS(FERRO_OK, ferro_operation_release(operation));

    /* A failure with a message; a release before the end drops the callback. */
    operation = ferro_operation_new();
    CHECK_STATUS(FERRO_OK, ferro_operation_complete(operation, FERRO_NOT_SUPPORTED, "not here", -1));
    CHECK(strcmp(ferro_operation_error(operation), "not here") == 0);
    CHECK_STATUS(FERRO_OK, ferro_operation_release(operation));
    operation = ferro_operation_new();
    CHECK_STATUS(FERRO_OK, ferro_operation_on_complete(operation, on_completed, 77));
    CHECK_STATUS(FERRO_OK, ferro_operation_release(operation));
    CHECK_STATUS(FERRO_OK, ferro_run_jobs());
    CHECK(completed_count == 2);
}

static void test_services(void) {
    /* A data object: text, bytes in a format of the application, a file. */
    int64_t data = ferro_data_new();
    CHECK(data > 0);
    CHECK_STATUS(FERRO_OK, ferro_data_add_text(data, "hello", -1));
    const uint8_t track[3] = {1, 2, 3};
    CHECK_STATUS(FERRO_OK, ferro_data_add_bytes(data, FERRO_FORMAT_APPLICATION, "com.example.track", -1, track, 3));
    CHECK_STATUS(FERRO_INVALID_ARGUMENT, ferro_data_add_bytes(data, FERRO_FORMAT_APPLICATION, "no spaces", -1, track, 3));
    CHECK_STATUS(FERRO_OK, ferro_data_add_file(data, "/tmp/track.wav", -1));
    CHECK(strcmp(ferro_data_text(data), "hello") == 0);
    CHECK(ferro_data_contains(data, FERRO_FORMAT_APPLICATION, "com.example.track", -1));
    const uint8_t *bytes = NULL;
    int64_t length = 0;
    CHECK_STATUS(FERRO_OK, ferro_data_bytes(data, FERRO_FORMAT_APPLICATION, "com.example.track", -1, &bytes, &length));
    CHECK(length == 3 && bytes[2] == 3);
    CHECK(ferro_data_file_count(data) == 1);
    CHECK(strstr(ferro_data_file(data, 0), "track.wav") != NULL);
    CHECK(ferro_data_format_count(data) == 3);
    CHECK_STATUS(FERRO_OK, ferro_data_release(data));

    /* The services of a window: an element that is in none is refused at once, and the
     * clipboard takes the data over all the same. */
    FerroHandle button = create("Button");
    CHECK(ferro_clipboard_get_text(button) == FERRO_INVALID_STATE);
    data = ferro_data_new();
    CHECK(ferro_clipboard_set(button, data) == FERRO_INVALID_STATE);
    CHECK_STATUS(FERRO_NOT_FOUND, ferro_data_release(data));
    CHECK(ferro_pick_files(button, "Open", -1, "Audio|*.wav;*.flac", -1, true) == FERRO_INVALID_STATE);
    CHECK(ferro_launch_uri(button, "https://example.com", -1) == FERRO_INVALID_STATE);
    CHECK_STATUS(FERRO_OK, ferro_release(button));

    /* A drop target. */
    FerroHandle target = create("Border");
    CHECK_STATUS(FERRO_OK, ferro_drag_allow(target, true));
    CHECK(ferro_subscribe(target, ferro_event_id("DragDrop.Drop", -1), on_click, 0) > 0);
    CHECK_STATUS(FERRO_OK, ferro_release(target));

    /* A drag starts from the handler of a pointer press only. */
    data = ferro_data_new();
    CHECK(ferro_drag_start(data, FERRO_DRAG_COPY) == FERRO_INVALID_STATE);
    CHECK(ferro_event_drag_data() == FERRO_INVALID_STATE);

    /* Notifications: the library without the desktop platform has no service of its own. */
    CHECK(!ferro_notifications_supported());
    CHECK(ferro_notification_show("Title", -1, NULL, 0, NULL, 0) == FERRO_NOT_SUPPORTED);
    CHECK_STATUS(FERRO_OK, ferro_notification_on_invoked(NULL, 0));
}

static int64_t executed;

static int64_t on_execute(int64_t token, int64_t parameter) {
    executed = token + parameter;
    return 0;
}

static int64_t never(int64_t token, int64_t parameter) {
    (void)token;
    (void)parameter;
    return 0;
}

static FerroHandle make_row(int64_t token, int64_t key, FerroHandle existing) {
    (void)token;
    (void)key;
    return existing != 0 ? existing : ferro_create(ferro_type_id("TextBlock", -1));
}

static void test_collections(void) {
    /* A list of keys feeds a list box; each change notifies it. */
    int64_t list = ferro_list_new(FERRO_LIST_KEYS);
    CHECK(list > 0);
    const int64_t keys[3] = {10, 20, 30};
    CHECK_STATUS(FERRO_OK, ferro_list_insert(list, 0, keys, 3));
    FerroHandle box = create("ListBox");
    CHECK_STATUS(FERRO_OK, ferro_set_str(box, prop("SelectionMode"), "Multiple", -1));
    CHECK_STATUS(FERRO_OK, ferro_items_set_list(box, list));
    CHECK_STATUS(FERRO_OK, ferro_items_set_template(box, make_row, NULL, 0));
    CHECK_STATUS(FERRO_OK, ferro_list_move(list, 2, 0));
    CHECK(ferro_list_key(list, 0) == 30);
    CHECK_STATUS(FERRO_OK, ferro_list_remove(list, 1, 1));
    CHECK(ferro_list_count(list) == 2);
    CHECK_STATUS(FERRO_INVALID_ARGUMENT, ferro_list_remove(list, 1, 5));
    CHECK_STATUS(FERRO_OK, ferro_selection_select(box, 1));
    CHECK(ferro_selection_count(box) == 1);
    CHECK(ferro_list_key(list, ferro_selection_index(box, 0)) == 20);
    CHECK_STATUS(FERRO_OK, ferro_selection_clear(box));
    CHECK_STATUS(FERRO_OK, ferro_list_release(list));
    CHECK_STATUS(FERRO_OK, ferro_release(box));

    /* A list of texts. */
    list = ferro_list_new(FERRO_LIST_TEXT);
    CHECK_STATUS(FERRO_OK, ferro_list_insert_text(list, 0, "first", -1));
    CHECK(strcmp(ferro_list_text(list, 0), "first") == 0);
    CHECK_STATUS(FERRO_TYPE_MISMATCH, ferro_list_insert(list, 0, keys, 1));
    CHECK_STATUS(FERRO_OK, ferro_list_release(list));

    /* A command on a button. */
    int64_t command = ferro_command_new(on_execute, never, 40);
    CHECK(command > 0);
    FerroHandle button = create("Button");
    CHECK_STATUS(FERRO_OK, ferro_command_attach(button, prop("Command"), command));
    CHECK_STATUS(FERRO_OK, ferro_command_changed(command));
    CHECK_STATUS(FERRO_OK, ferro_command_release(command));
    CHECK_STATUS(FERRO_NOT_FOUND, ferro_command_changed(command));
    CHECK_STATUS(FERRO_OK, ferro_release(button));
    CHECK(executed == 0);
}

static void test_theming(void) {
    FerroHandle scope = create("ThemeVariantScope");
    FerroHandle border = create("Border");
    CHECK_STATUS(FERRO_OK, ferro_add_child(scope, border));
    CHECK_STATUS(FERRO_OK, ferro_theme_set_variant(scope, "Dark", -1));
    CHECK(strcmp(ferro_theme_variant(border), "Dark") == 0);
    CHECK_STATUS(FERRO_OK, ferro_resource_set_color(scope, "TrackColor", -1, 0xFF336699));
    int64_t argb = 0;
    CHECK_STATUS(FERRO_OK, ferro_resource_find_color(border, "TrackColor", -1, &argb));
    CHECK(argb == 0xFF336699);
    CHECK_STATUS(FERRO_NOT_FOUND, ferro_resource_find_color(border, "Missing", -1, &argb));
    CHECK_STATUS(FERRO_OK, ferro_style_class_add(border, "meter", -1));
    CHECK(ferro_style_class_has(border, "meter", -1));
    CHECK_STATUS(FERRO_OK, ferro_pseudo_class_set(border, ":recording", -1, true));
    CHECK(ferro_style_class_has(border, ":recording", -1));
    FerroHandle styles = create("Styles");
    CHECK_STATUS(FERRO_OK, ferro_styles_add(border, styles));
    CHECK_STATUS(FERRO_OK, ferro_styles_remove(border, styles));
    CHECK_STATUS(FERRO_OK, ferro_release(styles));
    CHECK_STATUS(FERRO_OK, ferro_release(border));
    CHECK_STATUS(FERRO_OK, ferro_release(scope));
}

static void test_system(void) {
    FerroHandle button = create("Button");
    int64_t x = 0, y = 0;
    double width = 0, height = 0;
    CHECK_STATUS(FERRO_TYPE_MISMATCH, ferro_window_position(button, &x, &y));
    CHECK_STATUS(FERRO_INVALID_STATE, ferro_window_client_size(button, &width, &height, NULL));
    CHECK(ferro_screen_count(button) == FERRO_INVALID_STATE);
    CHECK(ferro_window_on_closing(button, on_click, 0) == FERRO_TYPE_MISMATCH);
    CHECK_STATUS(FERRO_OK, ferro_release(button));
    int64_t dark = ferro_system_setting(FERRO_SETTING_DARK_MODE);
    CHECK(dark == 0 || dark == 1 || dark == FERRO_NOT_SUPPORTED);
    CHECK(ferro_system_setting(99) == FERRO_INVALID_ARGUMENT || ferro_system_setting(99) == FERRO_NOT_SUPPORTED);
}

static int64_t log_records;

static int64_t on_log(int64_t token, int64_t level, const char *area, const char *message) {
    (void)token;
    (void)level;
    (void)area;
    (void)message;
    log_records++;
    return 0;
}

static void test_diagnostics(void) {
    CHECK_STATUS(FERRO_OK, ferro_log_set_sink(on_log, 0, FERRO_LOG_WARNING));
    CHECK_STATUS(FERRO_INVALID_ARGUMENT, ferro_log_set_sink(on_log, 0, 9));
    CHECK_STATUS(FERRO_OK, ferro_log_set_sink(NULL, 0, FERRO_LOG_VERBOSE));
    CHECK_STATUS(FERRO_BAD_HANDLE, ferro_release(0));
    CHECK(ferro_last_error_location() != NULL);
    FerroHandle button = create("Button");
    CHECK_STATUS(FERRO_INVALID_STATE, ferro_diagnostics_set_overlays(button, FERRO_OVERLAY_FPS));
    CHECK_STATUS(FERRO_INVALID_STATE, ferro_devtools_attach(button, NULL, 0));
    CHECK_STATUS(FERRO_OK, ferro_release(button));
    CHECK(log_records >= 0);
}

/* Images and the shared-buffer pattern (docs/c-abi.md, section 32): the layout of FerroBuffer, the
 * checks of a lock, and bitmaps, which need the renderer of an application (without one, as here,
 * a bitmap is FERRO_NOT_SUPPORTED, never a crash). */
static void *lock_on_other_thread(void *argument) {
    FerroHandle object = *(FerroHandle *)argument;
    CHECK(ferro_buffer_lock(object, FERRO_BUFFER_READ, NULL) == FERRO_WRONG_THREAD);
    CHECK(ferro_buffer_release(1) == FERRO_WRONG_THREAD);
    return NULL;
}

static void test_images(void) {
    CHECK(sizeof(FerroBuffer) == 48);
    CHECK(offsetof(FerroBuffer, data) == 24);
    CHECK(offsetof(FerroBuffer, length) == 32);
    CHECK(offsetof(FerroBuffer, generation) == 40);
    FerroHandle bitmap = ferro_bitmap_create(16, 16, FERRO_PIXEL_BGRA8888, FERRO_ALPHA_PREMUL);
    if (bitmap == 0) {
        CHECK(ferro_last_error_code() == FERRO_NOT_SUPPORTED);
        CHECK(ferro_bitmap_native_format() == FERRO_NOT_SUPPORTED);
    } else {
        /* A library with a renderer: the whole pattern. */
        FerroBuffer buffer;
        int64_t lock = ferro_buffer_lock(bitmap, FERRO_BUFFER_WRITE, &buffer);
        CHECK(lock > 0);
        CHECK(buffer.layout == FERRO_BUFFER_LAYOUT && buffer.width == 16 && buffer.height == 16);
        CHECK(buffer.stride >= 64 && buffer.length == (int64_t)buffer.stride * 16);
        memset(buffer.data, 0x80, (size_t)buffer.length);
        CHECK_STATUS(FERRO_OK, ferro_buffer_release(lock));
        CHECK(ferro_buffer_generation(bitmap) == 2);
        CHECK_STATUS(FERRO_OK, ferro_release(bitmap));
    }
    CHECK(ferro_bitmap_create(0, 16, FERRO_PIXEL_BGRA8888, FERRO_ALPHA_PREMUL) == 0);
    CHECK(ferro_last_error_code() == FERRO_INVALID_ARGUMENT);
    FerroHandle button = create("Button");
    CHECK(ferro_buffer_lock(button, FERRO_BUFFER_READ, NULL) == FERRO_NOT_SUPPORTED);
    CHECK(ferro_buffer_lock(button, 0, NULL) == FERRO_INVALID_ARGUMENT);
    CHECK(ferro_buffer_release(0) == FERRO_NOT_FOUND);
    CHECK(ferro_bitmap_pixel_width(button) == FERRO_TYPE_MISMATCH);
    pthread_t thread;
    CHECK(pthread_create(&thread, NULL, lock_on_other_thread, &button) == 0);
    pthread_join(thread, NULL);
    CHECK_STATUS(FERRO_OK, ferro_release(button));
}

/* Text and geometry for custom drawing (docs/c-abi.md, section 33): gradients and strokes are IDs of
 * the drawing calls, made without a renderer; paths are built without one and become geometries with
 * one; text needs the fonts of a platform (FERRO_NOT_SUPPORTED here, never a crash). */
static void test_text_and_geometry(void) {
    CHECK(sizeof(FerroRect) == 32 && sizeof(FerroTextMetrics) == 48 && sizeof(FerroTextLine) == 56);
    CHECK(sizeof(FerroGradientStop) == 16);
    FerroGradientStop stops[] = {{0.0, 0xFF000000}, {1.0, 0xFFFFFFFF}};
    int64_t linear = ferro_draw_linear_gradient(0, 0, 100, 0, stops, 2, FERRO_SPREAD_PAD);
    CHECK(linear > 0);
    CHECK(ferro_draw_linear_gradient(0, 0, 100, 0, stops, 2, FERRO_SPREAD_PAD) == linear);
    CHECK(ferro_draw_radial_gradient(50, 50, 40, 40, 50, 50, stops, 2, FERRO_SPREAD_PAD) > 0);
    CHECK(ferro_draw_conic_gradient(50, 50, 0, stops, 2, FERRO_SPREAD_REPEAT) > 0);
    CHECK(ferro_draw_linear_gradient(0, 0, 1, 0, stops, 1, FERRO_SPREAD_PAD) == FERRO_INVALID_ARGUMENT);
    double dashes[] = {2, 1};
    int64_t stroke = ferro_draw_stroke(linear, 2, FERRO_CAP_ROUND, FERRO_JOIN_BEVEL, 10, dashes, 2, 0);
    CHECK(stroke > 0);
    CHECK(ferro_draw_stroke(linear, 2, FERRO_CAP_ROUND, FERRO_JOIN_BEVEL, 10, dashes, 2, 0) == stroke);
    int64_t path = ferro_path_begin(FERRO_FILL_EVEN_ODD);
    CHECK(path > 0);
    CHECK_STATUS(FERRO_OK, ferro_path_figure(path, 0, 0, true));
    CHECK_STATUS(FERRO_OK, ferro_path_line_to(path, 10, 0));
    CHECK_STATUS(FERRO_OK, ferro_path_arc_to(path, 0, 10, 10, 10, 0, false, true));
    CHECK_STATUS(FERRO_OK, ferro_path_end_figure(path, true));
    FerroHandle geometry = ferro_path_finish(path);
    if (geometry != 0) {
        CHECK(ferro_geometry_contains(geometry, 2, 2) == 1);
        CHECK_STATUS(FERRO_OK, ferro_release(geometry));
    } else {
        CHECK(ferro_last_error_code() == FERRO_NOT_SUPPORTED);
    }
    CHECK(ferro_path_line_to(path, 1, 1) == FERRO_NOT_FOUND);
    FerroHandle layout = ferro_text_layout_create("Hello", -1, NULL, 0, 12, 400, FERRO_FONT_NORMAL);
    if (layout != 0) {
        FerroTextMetrics metrics;
        CHECK_STATUS(FERRO_OK, ferro_text_layout_metrics(layout, &metrics));
        CHECK(metrics.line_count == 1 && metrics.width > 0);
        CHECK_STATUS(FERRO_OK, ferro_release(layout));
    } else {
        CHECK(ferro_last_error_code() == FERRO_NOT_SUPPORTED);
    }
}

/* The data of input events (docs/c-abi.md, section 34): routes, the handled flag and the original
 * element from a handler, and the checks outside one. */
static int64_t routed_seen;

static int64_t on_routed_click(int64_t token, FerroHandle sender, int64_t arg) {
    (void)arg;
    FerroHandle source = ferro_event_source();
    if (token == 1) {
        /* The first handler marks the click handled; the second sees it because it asked to. */
        CHECK_STATUS(FERRO_OK, ferro_event_set_handled(true));
    } else {
        CHECK(ferro_event_value(FERRO_EVENT_HANDLED) == 1);
        CHECK(ferro_event_value(FERRO_EVENT_ROUTE) == FERRO_ROUTE_BUBBLE ||
              ferro_event_value(FERRO_EVENT_ROUTE) == FERRO_ROUTE_DIRECT);
    }
    CHECK(source == sender);
    if (source != 0) ferro_release(source);
    routed_seen += token;
    return 0;
}

static void test_input(void) {
    CHECK(isnan(ferro_event_value(FERRO_EVENT_KEY)));
    CHECK(ferro_last_error_code() == FERRO_INVALID_STATE);
    CHECK(ferro_event_text() == NULL);
    CHECK_STATUS(FERRO_INVALID_STATE, ferro_event_set_handled(true));
    FerroHandle button = create("Button");
    int64_t click = ferro_event_id("Click", -1);
    int64_t first = ferro_subscribe(button, click, on_routed_click, 1);
    int64_t second = ferro_subscribe_routes(button, click, FERRO_ROUTE_DIRECT | FERRO_ROUTE_BUBBLE, true, on_routed_click, 2);
    int64_t skipped = ferro_subscribe(button, click, on_routed_click, 100);
    CHECK(first > 0 && second > 0 && skipped > 0);
    routed_seen = 0;
    CHECK_STATUS(FERRO_OK, ferro_raise(button, click));
    CHECK(routed_seen == 3);
    CHECK(ferro_subscribe_routes(button, click, 0, false, on_routed_click, 0) == FERRO_INVALID_ARGUMENT);
    CHECK_STATUS(FERRO_INVALID_ARGUMENT, ferro_focus_move(button, 99));
    CHECK_STATUS(FERRO_OK, ferro_release(button));
}

/* Accessibility of a class written in C (docs/c-abi.md, section 35): the checks of the calls; the
 * peer and its patterns are tested in Rust, where the screen reader's side can be reached. */
static FerroStatus automation_answers(void *data, FerroHandle object, int32_t query, double argument) {
    (void)data;
    (void)object;
    (void)argument;
    return query == FERRO_AUTOMATION_NAME ? ferro_automation_result_text("Dial", -1) : 0;
}

static void test_accessibility(void) {
    int64_t dial = ferro_class_register("CDialA11y", -1, FERRO_BASE_CONTROL);
    CHECK(dial > 0);
    CHECK_STATUS(FERRO_OK, ferro_class_set_automation(dial, FERRO_CONTROL_SLIDER, FERRO_PATTERN_RANGE_VALUE,
                                                      automation_answers));
    CHECK_STATUS(FERRO_INVALID_ARGUMENT, ferro_class_set_automation(dial, 1000, 0, automation_answers));
    CHECK_STATUS(FERRO_INVALID_STATE, ferro_automation_result(1));
    FerroHandle object = ferro_create(dial);
    CHECK(object != 0);
    CHECK_STATUS(FERRO_OK, ferro_automation_changed(object, FERRO_AUTOMATION_RANGE_VALUE));
    CHECK_STATUS(FERRO_OK, ferro_automation_announce(object, "50 percent", -1, FERRO_LIVE_POLITE));
    CHECK_STATUS(FERRO_INVALID_ARGUMENT, ferro_automation_announce(object, "x", -1, 7));
    CHECK_STATUS(FERRO_OK, ferro_release(object));
}

/* Animations on the manual clock (docs/c-abi.md, section 36): a run that the test advances, pauses,
 * seeks and that completes. */
static int64_t animation_done;

static int64_t on_animation_done(int64_t token, int64_t run) {
    (void)run;
    animation_done += token;
    return 0;
}

static void test_animations(void) {
    CHECK_STATUS(FERRO_OK, ferro_animation_clock_manual(true));
    FerroHandle text = create("TextBlock");
    int64_t opacity = prop("Opacity");
    FerroHandle fade = ferro_animation_create(1.0);
    CHECK(fade != 0);
    CHECK_STATUS(FERRO_OK, ferro_animation_key_frame(fade, 0, opacity, 0));
    CHECK_STATUS(FERRO_OK, ferro_animation_key_frame(fade, 1, opacity, 1));
    CHECK_STATUS(FERRO_OK, ferro_animation_set_easing(fade, "LinearEasing", -1));
    CHECK_STATUS(FERRO_OK, ferro_animation_set_timing(fade, 0, 1, FERRO_DIRECTION_NORMAL, FERRO_ANIMATION_FILL_FORWARD, 1));
    animation_done = 0;
    int64_t run = ferro_animation_start(fade, text, on_animation_done, 5);
    CHECK(run > 0);
    CHECK_STATUS(FERRO_OK, ferro_animation_clock_advance(0));
    CHECK_STATUS(FERRO_OK, ferro_animation_clock_advance(0.25));
    CHECK(fabs(ferro_get_f64_or(text, opacity, -1) - 0.25) < 1e-6);
    CHECK_STATUS(FERRO_OK, ferro_animation_pause(run));
    CHECK_STATUS(FERRO_OK, ferro_animation_clock_advance(0.5));
    CHECK(fabs(ferro_get_f64_or(text, opacity, -1) - 0.25) < 1e-6);
    CHECK_STATUS(FERRO_OK, ferro_animation_resume(run));
    CHECK_STATUS(FERRO_OK, ferro_animation_seek(run, 0.9));
    CHECK(fabs(ferro_get_f64_or(text, opacity, -1) - 0.9) < 1e-6);
    CHECK_STATUS(FERRO_OK, ferro_animation_clock_advance(0.5));
    CHECK(animation_done == 5);
    CHECK(ferro_animation_stop(run) == FERRO_NOT_FOUND);
    CHECK_STATUS(FERRO_OK, ferro_transition_add(text, opacity, 0.2, 0, "CubicEaseOut", -1));
    CHECK_STATUS(FERRO_OK, ferro_transition_clear(text));
    CHECK_STATUS(FERRO_OK, ferro_animation_clock_manual(false));
    CHECK_STATUS(FERRO_INVALID_STATE, ferro_animation_clock_advance(1));
    CHECK_STATUS(FERRO_OK, ferro_release(fade));
    CHECK_STATUS(FERRO_OK, ferro_release(text));
}

/* The items of a native menu through ferro_add_child and ferro_remove_child, and the application's name. */
static void test_native_menus(void) {
    FerroHandle bar = create("NativeMenu");
    FerroHandle file = create("NativeMenuItem");
    FerroHandle edit = create("NativeMenuItem");
    FerroHandle file_menu = create("NativeMenu");
    FerroHandle save = create("NativeMenuItem");
    FerroHandle separator = create("NativeMenuItemSeparator");
    FerroHandle other = create("NativeMenu");
    FerroHandle button = create("Button");
    FerroHandle panel = create("StackPanel");
    CHECK_STATUS(FERRO_OK, ferro_set_str(file, prop("Header"), "File", -1));
    CHECK_STATUS(FERRO_OK, ferro_add_child(bar, file));
    CHECK_STATUS(FERRO_OK, ferro_add_child(bar, edit));
    CHECK_STATUS(FERRO_OK, ferro_add_child(file_menu, save));
    CHECK_STATUS(FERRO_OK, ferro_add_child(file_menu, separator));
    CHECK_STATUS(FERRO_OK, ferro_set_handle(file, prop("Menu"), file_menu));
    /* An item belongs to one menu; a menu holds menu items only, and a panel no menu item. */
    CHECK_STATUS(FERRO_INVALID_STATE, ferro_add_child(bar, file));
    CHECK_STATUS(FERRO_INVALID_STATE, ferro_add_child(other, save));
    CHECK_STATUS(FERRO_TYPE_MISMATCH, ferro_add_child(bar, button));
    CHECK_STATUS(FERRO_TYPE_MISMATCH, ferro_add_child(bar, other));
    CHECK_STATUS(FERRO_TYPE_MISMATCH, ferro_add_child(panel, save));
    /* The item whose submenu holds the menu cannot go into it. */
    CHECK_STATUS(FERRO_OK, ferro_remove_child(bar, file));
    CHECK_STATUS(FERRO_INVALID_VALUE, ferro_add_child(file_menu, file));
    CHECK_STATUS(FERRO_OK, ferro_add_child(bar, file));
    /* Removing: each item once, then it is not there; a removed item joins another menu. */
    CHECK_STATUS(FERRO_OK, ferro_remove_child(bar, edit));
    CHECK_STATUS(FERRO_NOT_FOUND, ferro_remove_child(bar, edit));
    CHECK_STATUS(FERRO_OK, ferro_add_child(other, edit));
    CHECK_STATUS(FERRO_OK, ferro_remove_child(file_menu, separator));
    CHECK_STATUS(FERRO_TYPE_MISMATCH, ferro_remove_child(bar, button));
    /* The name of the application. */
    CHECK_STATUS(FERRO_INVALID_ARGUMENT, ferro_app_set_name("  ", -1));
    CHECK_STATUS(FERRO_NULL_POINTER, ferro_app_set_name(NULL, 4));
    CHECK_STATUS(FERRO_OK, ferro_app_set_name("Studio", -1));
    FerroHandle handles[] = {bar, file, edit, file_menu, save, separator, other, button, panel};
    for (size_t i = 0; i < sizeof handles / sizeof handles[0]; i++) {
        CHECK_STATUS(FERRO_OK, ferro_release(handles[i]));
    }
}

int main(void) {
    CHECK(ferro_abi_version() == FERRO_ABI_VERSION);
    CHECK(!ferro_is_ui_thread());
    CHECK(ferro_create(ferro_type_id("Button", -1)) == 0);
    CHECK(ferro_last_error_code() == FERRO_NOT_INITIALIZED);
    CHECK_STATUS(FERRO_OK, ferro_init());
    CHECK_STATUS(FERRO_OK, ferro_init());
    CHECK(ferro_is_ui_thread());
    CHECK_STATUS(FERRO_INVALID_ARGUMENT, ferro_app_run((const void *)1, NULL, 0));

    test_ids();
    test_handles();
    test_values();
    test_tree_and_events();
    test_threads();
    test_getters_with_a_fallback();
    test_timers();
    test_event_data_and_focus();
    test_frames();
    test_signals();
    test_controls();
    test_operations();
    test_services();
    test_collections();
    test_theming();
    test_system();
    test_diagnostics();
    test_tagged_values();
    test_api_table();
    test_lifetimes();
    test_host();
    test_helpers();
    test_images();
    test_text_and_geometry();
    test_input();
    test_accessibility();
    test_animations();
    test_native_menus();

    if (failures != 0) {
        fprintf(stderr, "abi_test: %d of %d checks failed\n", failures, checks);
        return 1;
    }
    printf("abi_test: %d checks passed\n", checks);
    return 0;
}
