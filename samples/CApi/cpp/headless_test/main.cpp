// A golden test of a scene from C++ through the headless API of the C++ bindings (docs/c-abi.md,
// section 27): the scene `form` of samples/CApi/goldens, built call for call as the Rust tests build
// it, compared in place with the golden PNG and its accessibility tree with the golden snapshot. No
// window and no display:
//
//   make -C samples/CApi test-headless-cpp
//
// Its arguments are the folder of the goldens and a folder for what it rendered when a comparison
// fails.

#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <sstream>
#include <string>

#include "ferroui.hpp"

using namespace ferroui;

static int checks = 0;

#define CHECK(condition)                                                                    \
    do {                                                                                    \
        checks += 1;                                                                        \
        if (!(condition)) {                                                                 \
            std::fprintf(stderr, "%s:%d: failed: %s (%s)\n", __FILE__, __LINE__, #condition, \
                         ferro_last_error());                                               \
            std::exit(1);                                                                   \
        }                                                                                   \
    } while (false)

static Object create(const char* type) {
    Object object(detail::Adopt{}, ferro_create(ferro_type_id(type, -1)));
    CHECK(static_cast<bool>(object));
    return object;
}

static void set(const Object& object, const char* property, const char* value) {
    CHECK(ferro_set_str(object.handle(), ferro_property_id(property, -1), value, -1) == FERRO_OK);
}

static void set(const Object& object, const char* property, double value) {
    CHECK(ferro_set_f64(object.handle(), ferro_property_id(property, -1), value) == FERRO_OK);
}

// The scene `form` of the goldens.
static Object form_scene() {
    Object panel = create("StackPanel");
    set(panel, "Margin", "16");
    set(panel, "Spacing", 8.0);
    Object title = create("TextBlock");
    set(title, "Text", "Headless golden");
    set(title, "FontSize", 20.0);
    CHECK(ferro_add_child(panel.handle(), title.handle()) == FERRO_OK);
    Object button = create("Button");
    set(button, "Content", "OK");
    set(button, "HorizontalAlignment", "Left");
    CHECK(ferro_add_child(panel.handle(), button.handle()) == FERRO_OK);
    Object check = create("CheckBox");
    set(check, "Content", "Option");
    CHECK(ferro_set_bool(check.handle(), ferro_property_id("IsChecked", -1), true) == FERRO_OK);
    CHECK(ferro_add_child(panel.handle(), check.handle()) == FERRO_OK);
    Object field = create("TextBox");
    set(field, "Text", "deterministic");
    set(field, "Width", 200.0);
    set(field, "HorizontalAlignment", "Left");
    CHECK(ferro_add_child(panel.handle(), field.handle()) == FERRO_OK);
    Object window = create("Window");
    CHECK(ferro_set_handle(window.handle(), ferro_property_id("Content", -1), panel.handle()) == FERRO_OK);
    CHECK(ferro_show(window.handle()) == FERRO_OK);
    headless::resize(window, 320, 200);
    CHECK(headless::render(window) >= 1);
    return window;
}

static std::string read_text(const std::string& path) {
    std::ifstream file(path, std::ios::binary);
    std::stringstream text;
    text << file.rdbuf();
    std::string content = text.str();
    while (!content.empty() && (content.back() == '\n' || content.back() == '\r')) {
        content.pop_back();
    }
    return content;
}

int main(int argc, char** argv) {
    if (argc < 3) {
        std::fprintf(stderr, "usage: headless_test_cpp <goldens folder> <output folder>\n");
        return 2;
    }
    const std::string goldens = argv[1];
    const std::string out = argv[2];

    headless::init();
    Object window = form_scene();

    Bitmap golden = headless::png_read(goldens + "/form.png");
    CHECK(static_cast<bool>(golden));
    Bitmap diff;
    std::int64_t differing = headless::compare(window, golden, 0, &diff);
    if (differing != 0) {
        headless::png_write(window, out + "/form.actual.cpp.png");
        headless::png_write(diff, out + "/form.diff.cpp.png");
        std::fprintf(stderr, "headless_test_cpp: %lld pixels differ; see %s\n", static_cast<long long>(differing),
                     out.c_str());
    }
    CHECK(differing == 0);

    // The frame through the shared-buffer pattern: no copy, read only, numbered.
    {
        BufferLock lock(window, FERRO_BUFFER_READ);
        CHECK(lock.buffer().width == 320 && lock.buffer().height == 200);
        CHECK(lock.buffer().generation >= 1);
    }

    CHECK(headless::accessibility(window) == read_text(goldens + "/form.access.json"));

    headless::advance(0.5);
    CHECK(ferro_headless_time() == 0.5);
    CHECK(ferro_close(window.handle()) == FERRO_OK);
    std::printf("headless_test_cpp: %d checks passed\n", checks);
    return 0;
}
