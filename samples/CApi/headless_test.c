/* A golden test of a scene from C through the headless API (docs/c-abi.md, section 27): ferro_headless_init sets
 * the framework up on this thread on the headless platform, with deterministic rendering and no loop; the test
 * builds the scene `form`, renders it, compares its frame in place with the golden PNG and its accessibility tree
 * with the golden snapshot, then drives it with simulated input. No window and no display:
 *
 *   make -C samples/CApi test-headless
 *
 * The goldens are the ones the Rust tests of the API check on macOS, Linux and Windows (samples/CApi/goldens): the
 * scene is built here call for call as there. Its arguments are the folder of the goldens and a folder for what it
 * rendered when a comparison fails (the frame and the image of the differences). Prints one line per check and
 * exits 1 on the first one that fails. */

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ferroui.h"

static const char *goldens;
static const char *out;
static int checks;
static int clicks;

static int64_t on_click(int64_t token, FerroHandle sender, int64_t arg) {
    (void)token;
    (void)sender;
    (void)arg;
    clicks += 1;
    return 0;
}

static void fail(const char *what) {
    fprintf(stderr, "headless_test: %s FAILED (%s)\n", what, ferro_last_error());
    exit(1);
}

static void expect(int ok, const char *what) {
    if (!ok) {
        fail(what);
    }
    checks += 1;
    printf("headless_test: %s: ok\n", what);
}

static FerroHandle create(const char *type) {
    FerroHandle object = ferro_create(ferro_type_id(type, -1));
    if (object == 0) {
        fail(type);
    }
    return object;
}

static void set_str(FerroHandle object, const char *property, const char *value) {
    if (ferro_set_str(object, ferro_property_id(property, -1), value, -1) != FERRO_OK) {
        fail(property);
    }
}

static void set_f64(FerroHandle object, const char *property, double value) {
    if (ferro_set_f64(object, ferro_property_id(property, -1), value) != FERRO_OK) {
        fail(property);
    }
}

static void add(FerroHandle parent, FerroHandle child) {
    if (ferro_add_child(parent, child) != FERRO_OK) {
        fail("ferro_add_child");
    }
}

/* The scene `form` of the goldens, built as headless_tests/main.rs builds it. */
static FerroHandle form_scene(FerroHandle *button, FerroHandle *field) {
    FerroHandle panel = create("StackPanel");
    set_str(panel, "Margin", "16");
    set_f64(panel, "Spacing", 8);
    FerroHandle title = create("TextBlock");
    set_str(title, "Text", "Headless golden");
    set_f64(title, "FontSize", 20);
    add(panel, title);
    *button = create("Button");
    set_str(*button, "Content", "OK");
    set_str(*button, "HorizontalAlignment", "Left");
    add(panel, *button);
    FerroHandle check = create("CheckBox");
    set_str(check, "Content", "Option");
    if (ferro_set_bool(check, ferro_property_id("IsChecked", -1), true) != FERRO_OK) {
        fail("IsChecked");
    }
    add(panel, check);
    *field = create("TextBox");
    set_str(*field, "Text", "deterministic");
    set_f64(*field, "Width", 200);
    set_str(*field, "HorizontalAlignment", "Left");
    add(panel, *field);
    FerroHandle window = create("Window");
    if (ferro_set_handle(window, ferro_property_id("Content", -1), panel) != FERRO_OK) {
        fail("Content");
    }
    expect(ferro_show(window) == FERRO_OK, "ferro_show");
    expect(ferro_headless_resize(window, 320, 200, 1.0) == FERRO_OK, "ferro_headless_resize");
    expect(ferro_headless_render(window) >= 1, "ferro_headless_render: the first frame");
    return window;
}

/* The bytes of a text file, NUL-terminated, or NULL. */
static char *read_text(const char *path) {
    FILE *file = fopen(path, "rb");
    if (file == NULL) {
        return NULL;
    }
    fseek(file, 0, SEEK_END);
    long length = ftell(file);
    fseek(file, 0, SEEK_SET);
    char *text = malloc((size_t)length + 1);
    if (text != NULL && fread(text, 1, (size_t)length, file) == (size_t)length) {
        text[length] = '\0';
        /* The golden ends with a newline; the snapshot does not. */
        while (length > 0 && (text[length - 1] == '\n' || text[length - 1] == '\r')) {
            text[--length] = '\0';
        }
    } else {
        free(text);
        text = NULL;
    }
    fclose(file);
    return text;
}

static char *accessibility(FerroHandle window) {
    int64_t length = 0;
    if (ferro_headless_accessibility(window, NULL, 0, &length) != FERRO_BUFFER_TOO_SMALL) {
        fail("the length of the accessibility tree");
    }
    char *json = malloc((size_t)length + 1);
    if (json == NULL || ferro_headless_accessibility(window, json, length + 1, &length) != FERRO_OK) {
        fail("ferro_headless_accessibility");
    }
    return json;
}

int main(int argc, char **argv) {
    if (argc < 3) {
        fprintf(stderr, "usage: headless_test <goldens folder> <output folder>\n");
        return 2;
    }
    goldens = argv[1];
    out = argv[2];
    char path[1024];

    expect(ferro_headless_init(FERRO_THEME_LIGHT, 0) == FERRO_OK, "ferro_headless_init");
    FerroHandle button = 0, field = 0;
    FerroHandle window = form_scene(&button, &field);

    /* The frame against the golden, in place: no copy of either image. */
    snprintf(path, sizeof path, "%s/form.png", goldens);
    FerroHandle golden = ferro_headless_png_read(path, -1);
    expect(golden != 0, "ferro_headless_png_read: the golden");
    FerroHandle diff = 0;
    int64_t differing = ferro_headless_compare(window, golden, 0, &diff);
    if (differing != 0) {
        snprintf(path, sizeof path, "%s/form.actual.png", out);
        ferro_headless_png_write(window, path, -1);
        snprintf(path, sizeof path, "%s/form.diff.png", out);
        ferro_headless_png_write(diff, path, -1);
        fprintf(stderr, "headless_test: %lld pixels differ from the golden; see %s\n", (long long)differing, out);
    }
    expect(differing == 0, "the frame is the golden, pixel for pixel");
    ferro_release(diff);
    ferro_release(golden);

    /* The frame is shared: a lock maps the memory the renderer wrote, read only, numbered. */
    FerroBuffer buffer;
    int64_t lock = ferro_buffer_lock(window, FERRO_BUFFER_READ, &buffer);
    expect(lock > 0 && buffer.width == 320 && buffer.height == 200, "ferro_buffer_lock: the frame, 320 by 200");
    expect(buffer.generation >= 1, "the frame number");
    expect(ferro_buffer_release(lock) == FERRO_OK, "ferro_buffer_release");

    /* The accessibility tree against the golden snapshot, as text. */
    char *tree = accessibility(window);
    snprintf(path, sizeof path, "%s/form.access.json", goldens);
    char *expected = read_text(path);
    expect(expected != NULL && strcmp(tree, expected) == 0, "the accessibility tree is the golden");
    free(expected);
    free(tree);

    /* Input: a click on the button (at the top left of the stack panel, below the title) clicks it. */
    expect(ferro_subscribe(button, ferro_event_id("Click", -1), on_click, 0) > 0, "ferro_subscribe: Click");
    expect(ferro_headless_pointer(window, FERRO_HEADLESS_MOVE, 24, 64, 0, 0) == FERRO_OK, "a move");
    expect(ferro_headless_pointer(window, FERRO_HEADLESS_PRESS, 24, 64, FERRO_BUTTON_LEFT, 0) == FERRO_OK, "a press");
    expect(ferro_headless_pointer(window, FERRO_HEADLESS_RELEASE, 24, 64, FERRO_BUTTON_LEFT, 0) == FERRO_OK,
           "a release");
    expect(clicks == 1, "the button is clicked");

    /* The focus, and typed text that reaches the focused text box. */
    expect(ferro_focus(field) == FERRO_OK, "ferro_focus: the text box");
    FerroHandle focused = 0;
    expect(ferro_headless_focused(window, &focused) == FERRO_OK && focused == field, "the text box has the focus");
    ferro_release(focused);
    expect(ferro_headless_text(window, "!", -1) == FERRO_OK, "ferro_headless_text");
    char text[64];
    expect(ferro_get_str(field, ferro_property_id("Text", -1), text, sizeof text, NULL) == FERRO_OK
               && strstr(text, "!") != NULL,
           "the typed text is in the text box");

    /* The clock moves only when advanced. */
    expect(ferro_headless_advance(0.5) == FERRO_OK && ferro_headless_time() == 0.5, "ferro_headless_advance");

    expect(ferro_close(window) == FERRO_OK, "ferro_close");
    printf("headless_test: %d checks passed\n", checks);
    return 0;
}
