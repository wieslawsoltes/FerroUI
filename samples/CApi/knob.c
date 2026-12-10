/* A window with knobs, a control written in C and drawn with the calls for custom drawing
 * (knob.h, docs/c-abi.md, section 21): gradients, strokes, a path, a shadow and a text layout.
 * Drag a knob up or down to change its value; the first one sweeps by itself, animated.
 *
 *   make -C samples/CApi run-knob
 *
 * FERROUI_SMOKE_EXIT_MS=<n> closes the window after n milliseconds; FERROUI_SAMPLE_SCRIPT=1 measures
 * a text and a knob and prints what it found. */

#include <stdio.h>
#include <stdlib.h>

#include "knob.h"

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

static int64_t window_type, panel_type;

static int64_t on_start(int64_t token) {
    (void)token;
    check(knob_register(), "knob_register");
    FerroHandle window = create(window_type);
    check(ferro_set_str(window, ferro_property_id("Title", -1), "Knobs", -1), "Title");
    check(ferro_set_f64(window, ferro_property_id("Width", -1), 420), "Width");
    check(ferro_set_f64(window, ferro_property_id("Height", -1), 200), "Height");
    check(ferro_set_str(window, ferro_property_id("Background", -1), "#FF1E2127", -1), "Background");
    FerroHandle panel = create(panel_type);
    check(ferro_set_str(panel, ferro_property_id("Orientation", -1), "Horizontal", -1), "Orientation");
    check(ferro_set_f64(panel, ferro_property_id("Spacing", -1), 24), "Spacing");
    check(ferro_set_str(panel, ferro_property_id("Margin", -1), "24", -1), "Margin");
    FerroHandle knobs[3];
    for (int n = 0; n < 3; n++) {
        knobs[n] = create(knob_class);
        check(ferro_set_f64(knobs[n], knob_value, 0.2 + 0.3 * n), "Value");
        static const char *names[] = {"Gain", "Pan", "Mix"};
        check(ferro_set_str(knobs[n], ferro_property_id("AutomationProperties.Name", -1), names[n], -1), "Name");
        check(ferro_add_child(panel, knobs[n]), "ferro_add_child");
    }
    check(ferro_add_child(window, panel), "ferro_add_child");
    /* The first knob sweeps back and forth by itself (docs/c-abi.md, section 24): an animation of
     * its registered Value, eased, alternating, until the window closes. */
    FerroHandle sweep = ferro_animation_create(2.0);
    check(sweep == 0 ? ferro_last_error_code() : 0, "ferro_animation_create");
    check(ferro_animation_key_frame(sweep, 0, knob_value, 0.1), "key frame");
    check(ferro_animation_key_frame(sweep, 1, knob_value, 0.9), "key frame");
    check(ferro_animation_set_easing(sweep, "SineEaseInOut", -1), "easing");
    check(ferro_animation_set_timing(sweep, 0.5, 0, FERRO_DIRECTION_ALTERNATE, FERRO_ANIMATION_FILL_NONE, 1), "timing");
    check(ferro_animation_start(sweep, knobs[0], NULL, 0), "ferro_animation_start");
    ferro_release(sweep);
    check(ferro_show(window), "ferro_show");
    if (getenv("FERROUI_SAMPLE_SCRIPT") != NULL) {
        double width = 0, height = 0;
        check(ferro_text_measure("100%", -1, 12, &width, &height), "ferro_text_measure");
        check(ferro_layout_measure(window, 420, 200), "measure");
        double knob = ferro_layout_desired_width(knobs[0]);
        int ok = width > 0 && height > 0 && knob == KNOB_SIZE;
        printf("script: a value is %.1f by %.1f, a knob measures %.0f wide: %s\n", width, height, knob, ok ? "ok" : "FAILED");
        if (!ok) exit(1);
    }
    for (int n = 0; n < 3; n++) ferro_release(knobs[n]);
    ferro_release(panel);
    ferro_release(window);
    return 0;
}

int main(void) {
    window_type = ferro_type_window();
    panel_type = ferro_type_stack_panel();
    FerroStatus status = ferro_app_run(NULL, on_start, 0);
    if (status != FERRO_OK) {
        fprintf(stderr, "ferro_app_run failed (%d): %s\n", status, ferro_last_error());
        return 1;
    }
    return 0;
}
