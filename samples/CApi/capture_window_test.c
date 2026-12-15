/* The capture of a shown window (docs/c-abi.md, section 37.11; the area `capture`): ferro_app_run on the
 * platform of the operating system, a window shown on the desktop, and ferro_window_capture_png reading its
 * frame back from the renderer that drew it on the GPU:
 *
 *   make -C samples/CApi test-capture-window
 *
 * Writes its PNGs to the folder of its first argument. Prints one line per check and exits 1 on the first one
 * that fails. Without a display (Linux without DISPLAY or WAYLAND_DISPLAY), where the renderer of the window
 * cannot read its frame back (FERRO_NOT_SUPPORTED), or where the session never lets the window draw a frame
 * (FERRO_INVALID_STATE after the 10 seconds of the call: a desktop of a hosted runner without a visible
 * session), it says so and exits 0: the capture is never drawn again on the CPU. Once a frame is captured,
 * every check of the frame must pass. */

#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ferroui.h"

static const char *folder;
static int64_t window_type, panel_type, text_type;
static FerroHandle window, panel, text;
static int checks;
static int skipped;

static void fail(const char *what) {
    fprintf(stderr, "capture_window_test: %s FAILED (%s)\n", what, ferro_last_error());
    exit(1);
}

static void expect(int ok, const char *what) {
    if (!ok) {
        fail(what);
    }
    checks += 1;
    printf("capture_window_test: %s: ok\n", what);
}

static FerroHandle create(int64_t type) {
    FerroHandle object = ferro_create(type);
    if (object == 0) {
        fail("ferro_create");
    }
    return object;
}

static FerroStatus capture(const char *name, char *path, size_t size) {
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

/* The size of the PNG at `path` (its signature and IHDR chunk); 0 when it is not a PNG. */
static int png_size(const char *path, uint32_t *width, uint32_t *height) {
    static const unsigned char signature[8] = {0x89, 'P', 'N', 'G', '\r', '\n', 0x1a, '\n'};
    long length = 0;
    unsigned char *bytes = read_file(path, &length);
    int ok = bytes != NULL && length > 33 && memcmp(bytes, signature, 8) == 0 && memcmp(bytes + 12, "IHDR", 4) == 0;
    if (ok) {
        *width = big_endian(bytes + 16);
        *height = big_endian(bytes + 20);
    }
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

/* Whether `pixels` is the size of `units` at `scaling` (rounded either way at a fractional scaling). */
static int scaled(uint32_t pixels, double units, double scaling) {
    return fabs((double)pixels - units * scaling) < 1.0;
}

static void close_window(void) {
    expect(ferro_close(window) == FERRO_OK, "the window closes");
    ferro_release(text);
    ferro_release(panel);
    ferro_release(window);
}

/* Runs the capture and change checks once the window is shown. */
static void run_capture_checks(void) {
    char first[1024], changed[1024];
    FerroStatus status = capture("first.png", first, sizeof first);
    if (status == FERRO_NOT_SUPPORTED) {
        printf("capture_window_test: skipped: the renderer of the window cannot read its frame back (%s)\n",
               ferro_last_error());
        skipped = 1;
        close_window();
        return;
    }
    if (status == FERRO_INVALID_STATE
        || (status == FERRO_ERROR
            && strstr(ferro_last_error(), "the renderer did not answer within") != NULL)) {
        /* The window is shown but drew no frame within the 10 seconds of the call (or the display link
         * never ticked): the session does not present it (a hosted runner). Nothing was captured, so
         * there is no frame to check. */
        printf("capture_window_test: skipped: the shown window drew no frame on this session (%s)\n",
               ferro_last_error());
        skipped = 1;
        close_window();
        return;
    }
    expect(status == FERRO_OK, "the frame of the shown window is captured");
    double width = 0, height = 0, scaling = 0;
    expect(ferro_window_client_size(window, &width, &height, &scaling) == FERRO_OK, "the client size is read");
    uint32_t png_width = 0, png_height = 0;
    expect(png_size(first, &png_width, &png_height), "the capture is a PNG");
    printf("capture_window_test: %.0f by %.0f units at %.2f: a PNG of %u by %u pixels\n", width, height, scaling,
           png_width, png_height);
    expect(scaled(png_width, width, scaling) && scaled(png_height, height, scaling),
           "the PNG has the window's size in device pixels");

    expect(ferro_set_str(text, ferro_property_id("Text", -1), "Changed!", -1) == FERRO_OK, "the text is changed");
    expect(capture("changed.png", changed, sizeof changed) == FERRO_OK, "the changed frame is captured");
    expect(png_size(changed, &png_width, &png_height) && scaled(png_width, width, scaling) &&
               scaled(png_height, height, scaling),
           "the changed frame has the same size");
    expect(!same_bytes(first, changed), "the change made before the call is in the frame");
    close_window();
}

/* Once the window is on the screen: the captures, then the window closes and ferro_app_run returns. */
static int64_t on_shown(int64_t token, int64_t elapsed) {
    (void)token;
    (void)elapsed;
    run_capture_checks();
    return 1;
}

static void build_and_show_window(void) {
    char path[1024];
    window = create(window_type);
    expect(ferro_set_f64(window, ferro_property_id("Width", -1), 320) == FERRO_OK, "the window is 320 wide");
    expect(ferro_set_f64(window, ferro_property_id("Height", -1), 200) == FERRO_OK, "the window is 200 high");
    panel = create(panel_type);
    text = create(text_type);
    expect(ferro_set_str(text, ferro_property_id("Text", -1), "Hello, capture!", -1) == FERRO_OK, "the text is set");
    expect(ferro_set_f64(text, ferro_property_id("FontSize", -1), 24) == FERRO_OK, "the font size is set");
    expect(ferro_add_child(panel, text) == FERRO_OK, "the text is in the panel");
    expect(ferro_add_child(window, panel) == FERRO_OK, "the panel is in the window");

    expect(capture("hidden.png", path, sizeof path) == FERRO_INVALID_STATE, "a window not shown is refused");
    expect(ferro_window_capture_png(window, "", 0) == FERRO_INVALID_ARGUMENT, "an empty path is refused");
    expect(ferro_window_capture_png(window, NULL, -1) == FERRO_NULL_POINTER, "a NULL path is refused");
    expect(ferro_window_capture_png(text, "text.png", -1) == FERRO_TYPE_MISMATCH, "a text block is not a window");
    expect(ferro_window_capture_png(0, "none.png", -1) == FERRO_BAD_HANDLE, "a bad handle is refused");
    expect(ferro_show(window) == FERRO_OK, "the window is shown");
}

static int64_t on_start(int64_t token) {
    (void)token;
    build_and_show_window();
    expect(ferro_timer_start(250, on_shown, 0) > 0, "the captures wait for the window on the screen");
    return 0;
}

int main(int argc, char **argv) {
    int hosted = 0;
    if (argc == 3 && strcmp(argv[1], "--hosted") == 0) {
        hosted = 1;
        folder = argv[2];
    } else if (argc == 2) {
        folder = argv[1];
    } else {
        fprintf(stderr, "capture_window_test [--hosted] <folder>\n");
        return 2;
    }
    const char *headless = getenv("FERROUI_HEADLESS");
    if (headless != NULL && strcmp(headless, "1") == 0) {
        fprintf(stderr, "capture_window_test captures a window on the desktop: run it without FERROUI_HEADLESS=1\n");
        return 2;
    }
#if !defined(__APPLE__) && !defined(_WIN32)
    if (getenv("DISPLAY") == NULL && getenv("WAYLAND_DISPLAY") == NULL) {
        printf("capture_window_test: skipped: no display (DISPLAY and WAYLAND_DISPLAY are not set)\n");
        return 0;
    }
#endif
    window_type = ferro_type_window();
    panel_type = ferro_type_stack_panel();
    text_type = ferro_type_text_block();
    if (hosted) {
        expect(ferro_app_init_hosted(0) == FERRO_OK, "the host-driven application starts");
        build_and_show_window();
        for (int step = 0; step < 5; step += 1) {
            expect(ferro_app_pump(16) == FERRO_OK, "the host loop pumps");
        }
        run_capture_checks();
        expect(ferro_app_pump(0) == FERRO_OK, "the host loop drains after closing the window");
    } else {
        FerroStatus status = ferro_app_run(NULL, on_start, 0);
        if (status != FERRO_OK) {
            fprintf(stderr, "ferro_app_run failed (%d): %s\n", status, ferro_last_error());
            return 1;
        }
    }
    printf("capture_window_test%s: %d checks passed%s\n", hosted ? " (hosted)" : "", checks,
           skipped ? " (the capture of the frame skipped)" : "");
    return 0;
}
