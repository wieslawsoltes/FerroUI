/* The headless capture of the C ABI (docs/c-abi.md, section 26): with FERROUI_HEADLESS=1, ferro_app_run runs on
 * the headless platform (Skia on the CPU, the embedded Inter family) and ferro_window_capture_png writes the
 * window's frame as a PNG. No window and no display:
 *
 *   make -C samples/CApi test-capture
 *
 * Writes its PNGs to the folder of its first argument. Prints one line per check and exits 1 on the first one
 * that fails. */

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ferroui.h"

static const char *folder;
static int64_t window_type, panel_type, text_type;
static int checks;

static void fail(const char *what) {
    fprintf(stderr, "capture_test: %s FAILED (%s)\n", what, ferro_last_error());
    exit(1);
}

static void expect(int ok, const char *what) {
    if (!ok) {
        fail(what);
    }
    checks += 1;
    printf("capture_test: %s: ok\n", what);
}

static FerroHandle create(int64_t type) {
    FerroHandle object = ferro_create(type);
    if (object == 0) {
        fail("ferro_create");
    }
    return object;
}

static FerroStatus capture(FerroHandle window, const char *name, char *path, size_t size) {
    snprintf(path, size, "%s/%s", folder, name);
    return ferro_window_capture_png(window, path, -1);
}

/* The bytes of the file at `path`; `*length` is set. */
static unsigned char *read_file(const char *path, long *length) {
    FILE *file = fopen(path, "rb");
    if (file == NULL) {
        return NULL;
    }
    fseek(file, 0, SEEK_END);
    *length = ftell(file);
    fseek(file, 0, SEEK_SET);
    unsigned char *bytes = malloc((size_t)*length);
    if (bytes == NULL || fread(bytes, 1, (size_t)*length, file) != (size_t)*length) {
        free(bytes);
        bytes = NULL;
    }
    fclose(file);
    return bytes;
}

static uint32_t big_endian(const unsigned char *bytes) {
    return ((uint32_t)bytes[0] << 24) | ((uint32_t)bytes[1] << 16) | ((uint32_t)bytes[2] << 8) | bytes[3];
}

/* Whether the file at `path` is a PNG of `width` by `height` pixels (its signature and IHDR chunk). */
static int png_of(const char *path, uint32_t width, uint32_t height) {
    static const unsigned char signature[8] = {0x89, 'P', 'N', 'G', '\r', '\n', 0x1a, '\n'};
    long length = 0;
    unsigned char *bytes = read_file(path, &length);
    int ok = bytes != NULL && length > 33 && memcmp(bytes, signature, 8) == 0 && memcmp(bytes + 12, "IHDR", 4) == 0 &&
             big_endian(bytes + 16) == width && big_endian(bytes + 20) == height;
    free(bytes);
    return ok;
}

/* Whether the files at `a` and `b` hold the same bytes. */
static int same_bytes(const char *a, const char *b) {
    long length_a = 0, length_b = 0;
    unsigned char *bytes_a = read_file(a, &length_a);
    unsigned char *bytes_b = read_file(b, &length_b);
    int same = bytes_a != NULL && bytes_b != NULL && length_a == length_b && memcmp(bytes_a, bytes_b, (size_t)length_a) == 0;
    free(bytes_a);
    free(bytes_b);
    return same;
}

static int64_t on_start(int64_t token) {
    (void)token;
    char first[1024], again[1024], changed[1024], path[1024];
    FerroHandle window = create(window_type);
    expect(ferro_set_f64(window, ferro_property_id("Width", -1), 320) == FERRO_OK, "the window is 320 wide");
    expect(ferro_set_f64(window, ferro_property_id("Height", -1), 200) == FERRO_OK, "the window is 200 high");
    FerroHandle panel = create(panel_type);
    FerroHandle text = create(text_type);
    int64_t text_id = ferro_property_id("Text", -1);
    expect(ferro_set_str(text, text_id, "Hello, capture!", -1) == FERRO_OK, "the text is set");
    expect(ferro_set_f64(text, ferro_property_id("FontSize", -1), 24) == FERRO_OK, "the font size is set");
    expect(ferro_add_child(panel, text) == FERRO_OK, "the text is in the panel");
    expect(ferro_add_child(window, panel) == FERRO_OK, "the panel is in the window");

    expect(capture(window, "hidden.png", path, sizeof path) == FERRO_INVALID_STATE, "a window not shown is refused");
    expect(ferro_show(window) == FERRO_OK, "the window is shown");
    expect(ferro_window_capture_png(window, "", 0) == FERRO_INVALID_ARGUMENT, "an empty path is refused");
    expect(ferro_window_capture_png(window, NULL, -1) == FERRO_NULL_POINTER, "a NULL path is refused");
    expect(ferro_window_capture_png(text, "text.png", -1) == FERRO_TYPE_MISMATCH, "a text block is not a window");
    expect(ferro_window_capture_png(0, "none.png", -1) == FERRO_BAD_HANDLE, "a bad handle is refused");
    snprintf(path, sizeof path, "%s/no/such/folder/frame.png", folder);
    expect(ferro_window_capture_png(window, path, -1) == FERRO_ERROR, "an unwritable path is an error");

    expect(capture(window, "first.png", first, sizeof first) == FERRO_OK, "the first frame is captured");
    expect(png_of(first, 320, 200), "the first frame is a 320 by 200 PNG");
    expect(capture(window, "again.png", again, sizeof again) == FERRO_OK, "the same frame is captured again");
    expect(same_bytes(first, again), "the same window captures to the same bytes");
    expect(ferro_set_str(text, text_id, "Changed!", -1) == FERRO_OK, "the text is changed");
    expect(capture(window, "changed.png", changed, sizeof changed) == FERRO_OK, "the changed frame is captured");
    expect(png_of(changed, 320, 200), "the changed frame is a 320 by 200 PNG");
    expect(!same_bytes(first, changed), "the changed text changes the pixels");
    expect(ferro_set_f64(window, ferro_property_id("Width", -1), 480) == FERRO_OK, "the window is resized");
    expect(capture(window, "wider.png", path, sizeof path) == FERRO_OK, "the resized frame is captured");
    expect(png_of(path, 480, 200), "the resized frame is a 480 by 200 PNG");

    ferro_release(text);
    ferro_release(panel);
    expect(ferro_close(window) == FERRO_OK, "the window closes");
    ferro_release(window);
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 2) {
        fprintf(stderr, "capture_test <folder>\n");
        return 2;
    }
    folder = argv[1];
    window_type = ferro_type_window();
    panel_type = ferro_type_stack_panel();
    text_type = ferro_type_text_block();
    const char *headless = getenv("FERROUI_HEADLESS");
    if (headless == NULL || strcmp(headless, "1") != 0) {
        fprintf(stderr, "capture_test runs with FERROUI_HEADLESS=1\n");
        return 2;
    }
    FerroStatus status = ferro_app_run(NULL, on_start, 0);
    if (status != FERRO_OK) {
        fprintf(stderr, "ferro_app_run failed (%d): %s\n", status, ferro_last_error());
        return 1;
    }
    printf("capture_test: %d checks passed\n", checks);
    return 0;
}
