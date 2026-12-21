// The tests of the C++ bindings over the library (no window, no display):
//
//   make -C samples/CApi test-cpp CARGO_FLAGS="--no-default-features --features type-tables"

#include <cstdio>
#include <cstdlib>
#include <stdexcept>
#include <string>
#include <utility>

#include "ferroui.hpp"
#include "ferroui_abi.hpp"

using namespace ferroui;

static int checks = 0;

#define CHECK(condition)                                                          \
    do {                                                                          \
        checks += 1;                                                              \
        if (!(condition)) {                                                       \
            std::fprintf(stderr, "%s:%d: failed: %s\n", __FILE__, __LINE__, #condition); \
            std::exit(1);                                                         \
        }                                                                         \
    } while (false)

static std::int64_t event(const char* name) {
    return ferro_event_id(name, -1);
}

static void test_values() {
    auto text = TextBlock::create();
    CHECK(static_cast<bool>(text));
    // Writes chain on the type of the object, through the members of its bases.
    text.text("Hello").font_size(20).opacity(0.5).is_visible(false);
    CHECK(text.text() == "Hello");
    CHECK(text.font_size() == 20.0);
    CHECK(text.opacity() == 0.5);
    CHECK(!text.is_visible());

    // A text longer than the first buffer of the getter, and one with an inner NUL-free UTF-8.
    const std::string longer(500, 'x');
    text.text(longer);
    CHECK(text.text() == longer);
    text.text("Za\xC5\xBC\xC3\xB3\xC5\x82\xC4\x87");
    CHECK(text.text() == "Za\xC5\xBC\xC3\xB3\xC5\x82\xC4\x87");

    auto button = Button::create();
    button.horizontal_alignment(HorizontalAlignment::Center);
    CHECK(button.horizontal_alignment() == HorizontalAlignment::Center);
}

static void test_content_and_children() {
    auto button = Button::create();
    button.content("Click me");
    CHECK(button.content() == "Click me");

    auto inner = TextBlock::create();
    button.content(inner);
    CHECK(button.content_object().handle() == inner.handle());

    auto panel = StackPanel::create();
    auto child = Border::create();
    panel.spacing(4).add_child(child);
    CHECK(ferro_panel_child_count(panel.handle()) == 1);
    panel.remove_child(child);
    CHECK(ferro_panel_child_count(panel.handle()) == 0);
}

static void test_attached_properties() {
    auto grid = Grid::create();
    auto child = Border::create();
    grid.add_child(child);
    Grid::set_row(child, 2);
    Grid::set_column(child, 1);
    CHECK(Grid::get_row(child) == 2);
    CHECK(Grid::get_column(child) == 1);
}

static void test_handles() {
    auto first = Border::create();
    auto handle = first.handle();
    {
        Border copy = first;
        CHECK(copy.handle() == handle);
        Border moved = std::move(copy);
        CHECK(moved.handle() == handle);
        CHECK(!copy);
    }
    // The copies released their references: the object is still there.
    first.width(10);
    CHECK(first.width() == 10.0);

    // The same object through another wrapper.
    auto control = first.as<Control>();
    CHECK(control.handle() == handle);
    CHECK(control.width() == 10.0);
}

static void test_events() {
    auto button = Button::create();
    const auto click = event("Click");
    int clicks = 0;
    button.on_click([&clicks](Button& sender) {
        clicks += 1;
        sender.content("Clicked");
    });
    CHECK(ferro_raise(button.handle(), click) == FERRO_OK);
    CHECK(clicks == 1);
    CHECK(button.content() == "Clicked");

    // A subscription ends with its value.
    int counted = 0;
    {
        Subscription subscription = button.subscribe_click([&counted](Button&) { counted += 1; });
        CHECK(ferro_raise(button.handle(), click) == FERRO_OK);
        CHECK(counted == 1);
    }
    CHECK(ferro_raise(button.handle(), click) == FERRO_OK);
    CHECK(counted == 1);
    CHECK(clicks == 3);

    // What a handler throws stops at the boundary of the C ABI.
    button.on_click([](Button&) { throw std::runtime_error("thrown by the handler"); });
    CHECK(ferro_raise(button.handle(), click) == FERRO_OK);
    CHECK(clicks == 4);
}

static void test_errors() {
    auto border = Border::create();
    bool thrown = false;
    try {
        // `Text` is not a property of a border.
        TextBlock wrong = border.as<TextBlock>();
        wrong.text("no");
    } catch (const Error& error) {
        thrown = true;
        CHECK(error.status() == FERRO_NOT_FOUND);
        CHECK(std::string(error.what()).find("Text") != std::string::npos);
    }
    CHECK(thrown);
}

#ifndef FERROUI_TRIMMED
static std::int64_t completed_with = 0;

static std::int64_t on_operation_complete(std::int64_t token, std::int64_t, FerroStatus status) {
    completed_with = token * 100 + status;
    return 0;
}

// An asynchronous operation (docs/c-abi.md, section 21): completed by the host here, as a picker
// or a read of the clipboard is completed by the platform.
static void test_operations() {
    std::int64_t operation = ferro_operation_new();
    CHECK(operation > 0);
    CHECK(ferro_operation_status(operation) == FERRO_PENDING);
    CHECK(ferro_operation_on_complete(operation, on_operation_complete, 5) == FERRO_OK);
    CHECK(ferro_operation_add_str(operation, "picked.wav", -1) == FERRO_OK);
    CHECK(ferro_operation_complete(operation, FERRO_OK, nullptr, 0) == FERRO_OK);
    CHECK(completed_with == 0);
    CHECK(ferro_run_jobs() == FERRO_OK);
    CHECK(completed_with == 500);
    CHECK(std::string(ferro_operation_cstr(operation, 0)) == "picked.wav");
    CHECK(ferro_operation_release(operation) == FERRO_OK);
}

// A data object in several formats (docs/c-abi.md, section 22): what the clipboard and a drag carry.
static void test_data() {
    std::int64_t data = ferro_data_new();
    CHECK(data > 0);
    CHECK(ferro_data_add_text(data, "hello", -1) == FERRO_OK);
    const std::uint8_t track[3] = {1, 2, 3};
    CHECK(ferro_data_add_bytes(data, FERRO_FORMAT_APPLICATION, "com.example.track", -1, track, 3) == FERRO_OK);
    CHECK(std::string(ferro_data_text(data)) == "hello");
    CHECK(ferro_data_contains(data, FERRO_FORMAT_APPLICATION, "com.example.track", -1));
    const std::uint8_t* bytes = nullptr;
    std::int64_t length = 0;
    CHECK(ferro_data_bytes(data, FERRO_FORMAT_APPLICATION, "com.example.track", -1, &bytes, &length) == FERRO_OK);
    CHECK(length == 3 && bytes[2] == 3);
    CHECK(ferro_data_release(data) == FERRO_OK);
}

// A list of keys feeding a list box, and its selection (docs/c-abi.md, section 23).
static void test_lists() {
    std::int64_t list = ferro_list_new(FERRO_LIST_KEYS);
    CHECK(list > 0);
    const std::int64_t keys[3] = {10, 20, 30};
    CHECK(ferro_list_insert(list, 0, keys, 3) == FERRO_OK);
    FerroHandle box = ferro_create(ferro_type_id("ListBox", -1));
    CHECK(box != 0);
    CHECK(ferro_items_set_list(box, list) == FERRO_OK);
    CHECK(ferro_list_move(list, 2, 0) == FERRO_OK);
    CHECK(ferro_selection_select(box, 1) == FERRO_OK);
    CHECK(ferro_selection_count(box) == 1);
    CHECK(ferro_list_key(list, ferro_selection_index(box, 0)) == 10);
    CHECK(ferro_list_release(list) == FERRO_OK);
    CHECK(ferro_release(box) == FERRO_OK);
}

// A theme variant and a resource found for custom drawing (docs/c-abi.md, section 24).
static void test_theming() {
    FerroHandle scope = ferro_create(ferro_type_id("ThemeVariantScope", -1));
    FerroHandle border = ferro_create(ferro_type_id("Border", -1));
    CHECK(ferro_add_child(scope, border) == FERRO_OK);
    CHECK(ferro_theme_set_variant(scope, "Dark", -1) == FERRO_OK);
    CHECK(std::string(ferro_theme_variant(border)) == "Dark");
    CHECK(ferro_resource_set_color(scope, "TrackColor", -1, 0xFF336699) == FERRO_OK);
    std::int64_t argb = 0;
    CHECK(ferro_resource_find_color(border, "TrackColor", -1, &argb) == FERRO_OK);
    CHECK(argb == 0xFF336699);
    CHECK(ferro_style_class_add(border, "meter", -1) == FERRO_OK);
    CHECK(ferro_style_class_has(border, "meter", -1));
    CHECK(ferro_release(border) == FERRO_OK);
    CHECK(ferro_release(scope) == FERRO_OK);
}

// A system setting (docs/c-abi.md, section 25): there is no platform in this test.
static void test_system() {
    std::int64_t dark = ferro_system_setting(FERRO_SETTING_DARK_MODE);
    CHECK(dark == 0 || dark == 1 || dark == FERRO_NOT_SUPPORTED);
    FerroHandle button = ferro_create(ferro_type_id("Button", -1));
    CHECK(ferro_screen_count(button) == FERRO_INVALID_STATE);
    CHECK(ferro_release(button) == FERRO_OK);
}

static std::int64_t on_log(std::int64_t, std::int64_t, const char*, const char*) {
    return 0;
}

// The log sink (docs/c-abi.md, section 26).
static void test_diagnostics() {
    CHECK(ferro_log_set_sink(on_log, 0, FERRO_LOG_WARNING) == FERRO_OK);
    CHECK(ferro_log_set_sink(nullptr, 0, FERRO_LOG_VERBOSE) == FERRO_OK);
    CHECK(ferro_release(0) == FERRO_BAD_HANDLE);
    CHECK(ferro_last_error_location() != nullptr);
}

// Bitmaps belong to the renderer of an application: without one (these tests) they throw with their
// status, never crash; with one, the whole shared-buffer pattern (docs/c-abi.md, section 32).
static void test_images() {
    try {
        auto bitmap = Bitmap::create(8, 8);
        {
            auto lock = bitmap.lock();
            CHECK(lock.buffer().width == 8 && lock.buffer().stride >= 32);
            lock.row(0)[0] = 7;
        }
        CHECK(bitmap.generation() == 2);
        std::uint8_t pixel[4] = {};
        bitmap.read_pixels(0, 0, 1, 1, pixel, sizeof pixel, 4);
        CHECK(pixel[0] == 7);
    } catch (const Error& error) {
        CHECK(error.status() == FERRO_NOT_SUPPORTED);
    }
    auto button = Button::create();
    bool thrown = false;
    try {
        BufferLock lock(button);
    } catch (const Error& error) {
        thrown = true;
        CHECK(error.status() == FERRO_NOT_SUPPORTED);
    }
    CHECK(thrown);
}

// The data of the event being handled, from a handler (docs/c-abi.md, section 34).
static void test_event_data() {
    auto button = Button::create();
    double handled = -1;
    bool from_source = false;
    button.on_click([&](Button& sender) {
        handled = current_event::value(FERRO_EVENT_HANDLED);
        from_source = current_event::source().handle() == sender.handle();
        current_event::set_handled();
    });
    CHECK(ferro_raise(button.handle(), ferro_event_id("Click", -1)) == FERRO_OK);
    CHECK(handled == 0.0 && from_source);
    CHECK(current_event::value(FERRO_EVENT_KEY) != current_event::value(FERRO_EVENT_KEY));
}

// An animation on the manual clock (docs/c-abi.md, section 36).
static void test_animations() {
    CHECK(ferro_animation_clock_manual(true) == FERRO_OK);
    auto text = TextBlock::create();
    std::int64_t opacity = ferro_property_id("Opacity", -1);
    auto fade = KeyFrameAnimation::create(1.0).key_frame(0, opacity, 0).key_frame(1, opacity, 1).easing("LinearEasing");
    auto run = fade.start(text);
    CHECK(ferro_animation_clock_advance(0) == FERRO_OK);
    CHECK(ferro_animation_clock_advance(0.5) == FERRO_OK);
    CHECK(text.opacity() > 0.49 && text.opacity() < 0.51);
    run.stop();
    CHECK(text.opacity() == 1.0);
    CHECK(ferro_animation_clock_manual(false) == FERRO_OK);
}
#endif

static void test_model_v2_and_trimmed() {
    CHECK(has_symbol("ferro_init"));
    CHECK(!has_symbol("ferro_nonexistent_trimmed_symbol"));
    CHECK(generated::FERRO_CONTROLS_CLICK_MODE_PRESS == 1);
    generated::FerroBaseThickness thickness{1.0, 2.0, 3.0, 4.0};
    CHECK(thickness.left == 1.0 && thickness.bottom == 4.0);
#ifdef FERROUI_TRIMMED
    CHECK(!has_symbol("ferro_operation_new"));
#endif

    if (has_symbol("ferro_operation_new")) {
        auto op = Operation::create();
        CHECK(op.status() == FERRO_PENDING);
        op.set_progress(0.5);
        CHECK(op.progress() > 0.49 && op.progress() < 0.51);
        op.set_value(42);
        op.complete(FERRO_OK);
        CHECK(op.status() == FERRO_OK);
        CHECK(op.value() == 42);
        op.release();
    } else {
        bool caught = false;
        try {
            (void)Operation::create();
        } catch (const Error& err) {
            caught = err.status() == FERRO_NOT_SUPPORTED &&
                     std::string(err.what()).find("ferroui.json") != std::string::npos;
        }
        CHECK(caught);
    }

    SliceView<float> empty_slice(nullptr, 0, sizeof(float), 0);
    CHECK(empty_slice.span().empty());
    empty_slice.release();

    if (!has_symbol("ferro_border_set_border_thickness")) {
        bool caught = false;
        try {
            (void)generated::ferro_border_set_border_thickness(0, thickness);
        } catch (const Error& err) {
            caught = err.status() == FERRO_NOT_SUPPORTED &&
                     std::string(err.what()).find("ferroui.json") != std::string::npos;
        }
        CHECK(caught);
    }
}

static void test_signals_and_frames() {
    // Shared-memory lock-free signals with equality short-circuiting and BatchScope.
    SignalTable signals(128);
    auto font_sig = signals.create_f64(14.0);
    auto count_sig = signals.create_i64(7);
    auto vis_sig = signals.create_bool(true);
    CHECK(font_sig.get() == 14.0);
    CHECK(count_sig.get() == 7);
    CHECK(vis_sig.get() == true);

    // Identical write short-circuits cleanly (returns false, zero invalidation).
    CHECK(!font_sig.set_if_changed(14.0));
    CHECK(font_sig.set_if_changed(18.5));
    CHECK(font_sig.get() == 18.5);

    auto text = TextBlock::create();
    auto binding = font_sig.bind(text, props::font_size);
    {
        BatchScope batch;
        font_sig.set(22.0);
        // Inside BatchScope, signals.apply() defers until outermost scope exits.
        CHECK(signals.apply() == 0);
    }
    CHECK(text.font_size() == 22.0);
    Signal<double>::unbind(binding);

    // Binary FrameEncoder committing a retained tree with a bound signal in one C ABI call.
    auto root = Border::create();
    FrameEncoder frame;
    frame.open(types::StackPanel, 10)
        .f64(props::spacing, 6.0)
        .open(types::TextBlock, 1)
            .str(props::text, "FrameText")
            .bind(props::font_size, font_sig.slot())
        .close()
    .close();
    CHECK(frame.size() > 0 && (frame.size() % 8) == 0);
    frame.commit(root);
    auto panel_obj = FrameEncoder::find(root, 10);
    CHECK(static_cast<bool>(panel_obj));
    CHECK(abi::controls::panel_child_count(panel_obj.handle()) == 1);
    auto child_obj = FrameEncoder::find(root, 1);
    CHECK(static_cast<bool>(child_obj));
    TextBlock child_tb = child_obj.as<TextBlock>();
    CHECK(child_tb.text() == "FrameText");
    font_sig.set(30.0);
    CHECK(signals.apply() >= 1);
    CHECK(child_tb.font_size() == 30.0);
    FrameEncoder::clear(root);

    font_sig.free();
    count_sig.free();
    vis_sig.free();
}

static void test_full_abi_namespaces() {
    CHECK(abi::core::abi_version() == FERRO_ABI_VERSION);
    if (has_symbol("ferro_operation_new")) {
        std::int64_t op = abi::operations::operation_new();
        CHECK(op > 0);
        CHECK(abi::operations::operation_status(op) == FERRO_PENDING);
        CHECK(abi::operations::operation_release(op) == FERRO_OK);
    } else {
        bool caught = false;
        try {
            (void)abi::operations::operation_new();
        } catch (const Error& err) {
            caught = err.status() == FERRO_NOT_SUPPORTED &&
                     std::string(err.what()).find("ferroui.json") != std::string::npos;
        }
        CHECK(caught);
    }
}

int main() {
    if (ferro_init() != FERRO_OK) {
        std::fprintf(stderr, "ferro_init: %s\n", ferro_last_error());
        return 1;
    }
    try {
        check_library();
        test_values();
        test_content_and_children();
        test_attached_properties();
        test_handles();
        test_events();
        test_errors();
        test_signals_and_frames();
        test_full_abi_namespaces();
#ifndef FERROUI_TRIMMED
        test_diagnostics();
        test_system();
        test_theming();
        test_lists();
        test_data();
        test_operations();
        test_images();
        test_event_data();
        test_animations();
#endif
        test_model_v2_and_trimmed();
    } catch (const std::exception& error) {
        std::fprintf(stderr, "unexpected: %s\n", error.what());
        return 1;
    }
    std::printf("ok: %d checks\n", checks);
    return 0;
}
