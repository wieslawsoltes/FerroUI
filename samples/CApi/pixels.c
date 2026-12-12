/* Pixels written in place from C (docs/c-abi.md, section 28): a writeable bitmap that a timer
 * paints every frame through the shared-buffer pattern (lock, write the rows, release), shown by
 * an Image, which scales it smoothly, and by a control written in C, which draws it with
 * ferro_draw_image four times as large without interpolation.
 *
 *   make -C samples/CApi run-pixels
 *
 * FERROUI_SMOKE_EXIT_MS=<n> closes the window after n milliseconds; FERROUI_SAMPLE_SCRIPT=1 checks
 * one painted frame and prints what it found. */

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ferroui.h"

enum { SIZE = 64, ZOOM = 4 };

static void check(int64_t status, const char *what) {
    if (status < 0) {
        fprintf(stderr, "%s failed (%lld): %s\n", what, (long long)status, ferro_last_error());
        exit(1);
    }
}

static FerroHandle create(int64_t type_id) {
    FerroHandle object = ferro_create(type_id);
    if (object == 0) {
        fprintf(stderr, "ferro_create failed: %s\n", ferro_last_error());
        exit(1);
    }
    return object;
}

static int64_t window_type, panel_type, image_type;
static FerroHandle bitmap;
static int64_t frame;

/* Paints one frame of rings into the memory of the bitmap, in its own pixel format. */
static void paint(const FerroBuffer *buffer, int64_t time) {
    int red = buffer->format == FERRO_PIXEL_RGBA8888 ? 0 : 2;
    for (int y = 0; y < buffer->height; y++) {
        uint8_t *row = buffer->data + (size_t)y * (size_t)buffer->stride;
        for (int x = 0; x < buffer->width; x++) {
            double dx = x - SIZE / 2.0, dy = y - SIZE / 2.0;
            double wave = sin(sqrt(dx * dx + dy * dy) / 3.0 - (double)time / 8.0);
            uint8_t *pixel = row + 4 * x;
            pixel[red] = (uint8_t)(128 + 127 * wave);
            pixel[1] = (uint8_t)(96 + 64 * wave);
            pixel[2 - red] = 200;
            pixel[3] = 255;
        }
    }
}

/* Locks the bitmap, paints a frame and releases it: the release raises the generation and
 * invalidates the image and the zoom, which draw the new pixels in the next frame. */
static int64_t on_tick(int64_t token, int64_t elapsed) {
    (void)token;
    (void)elapsed;
    FerroBuffer buffer;
    int64_t lock = ferro_buffer_lock(bitmap, FERRO_BUFFER_WRITE, &buffer);
    if (lock < 0) return 1;
    paint(&buffer, frame++);
    return ferro_buffer_release(lock) == FERRO_OK ? 0 : 1;
}

/* The zoom: a control written in C that draws the bitmap without interpolation. */
static FerroStatus zoom_measure(void *data, FerroHandle self, double available_width, double available_height,
                                double *width, double *height) {
    (void)data;
    (void)self;
    (void)available_width;
    (void)available_height;
    *width = SIZE * ZOOM;
    *height = SIZE * ZOOM;
    return 0;
}

static FerroStatus zoom_render(void *data, FerroHandle self, int64_t context) {
    (void)data;
    (void)self;
    return ferro_draw_image(context, bitmap, 0, 0, 0, 0, 0, 0, SIZE * ZOOM, SIZE * ZOOM, FERRO_INTERPOLATION_NONE);
}

static int64_t on_start(int64_t token) {
    (void)token;
    /* The format the renderer keeps as it is: the bitmap is written in place and drawn with no
     * conversion. The painter writes 32-bit pixels, in either order of red and blue. */
    int64_t native = ferro_bitmap_native_format();
    check(native, "ferro_bitmap_native_format");
    int32_t format = native == FERRO_PIXEL_RGBA8888 ? FERRO_PIXEL_RGBA8888 : FERRO_PIXEL_BGRA8888;
    bitmap = ferro_bitmap_create(SIZE, SIZE, format, FERRO_ALPHA_PREMUL);
    check(bitmap == 0 ? ferro_last_error_code() : 0, "ferro_bitmap_create");
    check(on_tick(0, 0) == 0 ? 0 : FERRO_ERROR, "the first frame");

    int64_t zoom_class = ferro_class_register("PixelZoom", -1, FERRO_BASE_CONTROL);
    check(zoom_class, "ferro_class_register");
    check(ferro_class_on_measure(zoom_class, zoom_measure), "on_measure");
    check(ferro_class_on_render(zoom_class, zoom_render), "on_render");

    FerroHandle window = create(window_type);
    check(ferro_set_str(window, ferro_property_id("Title", -1), "Pixels", -1), "Title");
    check(ferro_set_f64(window, ferro_property_id("Width", -1), 600), "Width");
    check(ferro_set_f64(window, ferro_property_id("Height", -1), 340), "Height");
    FerroHandle panel = create(panel_type);
    check(ferro_set_str(panel, ferro_property_id("Orientation", -1), "Horizontal", -1), "Orientation");
    check(ferro_set_f64(panel, ferro_property_id("Spacing", -1), 24), "Spacing");
    check(ferro_set_str(panel, ferro_property_id("Margin", -1), "24", -1), "Margin");
    FerroHandle image = create(image_type);
    check(ferro_set_handle(image, ferro_property_id("Source", -1), bitmap), "Source");
    check(ferro_set_f64(image, ferro_property_id("Width", -1), SIZE * ZOOM), "Width");
    check(ferro_set_f64(image, ferro_property_id("Height", -1), SIZE * ZOOM), "Height");
    FerroHandle zoom = create(zoom_class);
    check(ferro_add_child(panel, image), "ferro_add_child");
    check(ferro_add_child(panel, zoom), "ferro_add_child");
    check(ferro_add_child(window, panel), "ferro_add_child");
    check(ferro_show(window), "ferro_show");
    if (getenv("FERROUI_SAMPLE_SCRIPT") != NULL) {
        int64_t before = ferro_buffer_generation(bitmap);
        check(on_tick(0, 0) == 0 ? 0 : FERRO_ERROR, "a frame");
        uint8_t pixel[4];
        check(ferro_buffer_read(bitmap, SIZE / 2, SIZE / 2, 1, 1, 4, pixel, sizeof pixel), "ferro_buffer_read");
        int ok = ferro_buffer_generation(bitmap) == before + 1 && pixel[3] == 255;
        printf("script: a frame raised the generation to %lld, the centre is opaque: %s\n",
               (long long)ferro_buffer_generation(bitmap), ok ? "ok" : "FAILED");
        if (!ok) exit(1);
    }
    check(ferro_timer_start(16, on_tick, 0), "ferro_timer_start");
    ferro_release(zoom);
    ferro_release(image);
    ferro_release(panel);
    ferro_release(window);
    return 0;
}

int main(void) {
    window_type = ferro_type_window();
    panel_type = ferro_type_stack_panel();
    image_type = ferro_type_image();
    FerroStatus status = ferro_app_run(NULL, on_start, 0);
    if (status != FERRO_OK) {
        fprintf(stderr, "ferro_app_run failed (%d): %s\n", status, ferro_last_error());
        return 1;
    }
    return 0;
}
