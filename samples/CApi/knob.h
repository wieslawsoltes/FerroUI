/* A knob written in C through the C ABI of FerroUI (docs/c-abi.md, sections 15 and 22): a dial
 * drawn with the calls for custom drawing. A shadow and a radial gradient for its body, an arc
 * built as a path and stroked with round caps for its track and its value (the value with a
 * gradient), a line for its pointer and a text layout, centred with its metrics, for its value.
 * Dragging up or down changes the value (the pointer is captured for the drag, docs/c-abi.md,
 * section 23), and so do the wheel (finer with Shift) and the arrow keys when the knob has the
 * focus. Screen readers see it as a slider with a range value (docs/c-abi.md, section 24): they
 * read its name and value and set it.
 *
 * One registered class on the base Control and one registered property (Value, from 0 to 1, which
 * affects the render). Used by knob.c (a window with knobs). */

#ifndef FERROUI_SAMPLE_KNOB_H
#define FERROUI_SAMPLE_KNOB_H

#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "ferroui.h"

#define KNOB_SIZE 96.0
#define KNOB_PI 3.14159265358979323846

/* The brushes and strokes of every knob, made once (the same parameters are the same IDs). */
typedef struct {
    int64_t backdrop;
    int64_t body;
    int64_t track;
    int64_t value;
    int64_t pointer;
    int64_t text;
    double width;
    double height;
    double drag_y;
    double drag_value;
    int dragging;
} Knob;

static int64_t knob_class;
static int64_t knob_value;

static inline void knob_release(void *data) {
    free(data);
}

static inline FerroStatus knob_create(void *class_data, FerroHandle self) {
    (void)class_data;
    Knob *knob = calloc(1, sizeof *knob);
    if (knob == NULL) return FERRO_ERROR;
    FerroGradientStop body[] = {{0.0, 0xFF5A6270}, {1.0, 0xFF2A2F38}};
    knob->body = ferro_draw_radial_gradient(KNOB_SIZE * 0.4, KNOB_SIZE * 0.35, KNOB_SIZE * 0.6, KNOB_SIZE * 0.6,
                                            KNOB_SIZE * 0.4, KNOB_SIZE * 0.35, body, 2, FERRO_SPREAD_PAD);
    FerroGradientStop value[] = {{0.0, 0xFF2E7D32}, {1.0, 0xFFF9A825}};
    int64_t value_brush = ferro_draw_linear_gradient(0, KNOB_SIZE, KNOB_SIZE, 0, value, 2, FERRO_SPREAD_PAD);
    knob->track = ferro_draw_stroke(ferro_draw_brush(0xFF3C424C), 6, FERRO_CAP_ROUND, FERRO_JOIN_ROUND, 10, NULL, 0, 0);
    knob->value = ferro_draw_stroke(value_brush, 6, FERRO_CAP_ROUND, FERRO_JOIN_ROUND, 10, NULL, 0, 0);
    knob->pointer = ferro_draw_stroke(ferro_draw_brush(0xFFFFFFFF), 3, FERRO_CAP_ROUND, FERRO_JOIN_ROUND, 10, NULL, 0, 0);
    knob->text = ferro_draw_brush(0xFFE0E0E0);
    knob->backdrop = ferro_draw_brush(0xFF1E2127);
    if (knob->body < 0 || knob->track < 0 || knob->value < 0 || knob->pointer < 0) {
        free(knob);
        return FERRO_ERROR;
    }
    ferro_set_bool(self, ferro_property_id("Focusable", -1), true);
    return ferro_object_set_data(self, knob, knob_release);
}

static inline FerroStatus knob_measure(void *data, FerroHandle self, double available_width, double available_height,
                                       double *width, double *height) {
    (void)data;
    (void)self;
    (void)available_width;
    (void)available_height;
    *width = KNOB_SIZE;
    *height = KNOB_SIZE;
    return 0;
}

static inline FerroStatus knob_arrange(void *data, FerroHandle self, double final_width, double final_height,
                                       double *width, double *height) {
    (void)self;
    Knob *knob = data;
    knob->width = final_width;
    knob->height = final_height;
    *width = final_width;
    *height = final_height;
    return 0;
}

/* The angle of a value: the dial runs from 135 degrees to 405 degrees, clockwise from the right. */
static inline double knob_angle(double value) {
    return (135.0 + 270.0 * value) * KNOB_PI / 180.0;
}

/* The arc of the dial from the value 0 to `value`, as a geometry (one figure, not filled). */
static inline FerroHandle knob_arc(double value) {
    double radius = KNOB_SIZE / 2 - 8, center = KNOB_SIZE / 2;
    double start = knob_angle(0), end = knob_angle(value);
    int64_t path = ferro_path_begin(FERRO_FILL_NONZERO);
    if (path < 0) return 0;
    ferro_path_figure(path, center + radius * cos(start), center + radius * sin(start), false);
    ferro_path_arc_to(path, center + radius * cos(end), center + radius * sin(end), radius, radius, 0,
                      value > 2.0 / 3.0, true);
    ferro_path_end_figure(path, false);
    return ferro_path_finish(path);
}

static inline FerroStatus knob_render(void *data, FerroHandle self, int64_t context) {
    Knob *knob = data;
    double value = ferro_get_f64_or(self, knob_value, 0);
    double center = KNOB_SIZE / 2, inner = KNOB_SIZE / 2 - 18;
    /* A dark tile behind the knob, so the light text reads on any theme. */
    FerroStatus status = ferro_draw_rect(context, 0, 0, KNOB_SIZE, KNOB_SIZE, 12, 12, knob->backdrop, 0);
    if (status != FERRO_OK) return status;
    status = ferro_draw_shadow(context, center - inner, center - inner, 2 * inner, 2 * inner, inner,
                                           knob->body, 0x80000000, 0, 3, 8, 0, false);
    if (status != FERRO_OK) return status;
    FerroHandle track = knob_arc(1.0);
    FerroHandle filled = value > 0.001 ? knob_arc(value) : 0;
    if (track != 0) status = ferro_draw_geometry(context, track, 0, knob->track);
    if (filled != 0 && status == FERRO_OK) status = ferro_draw_geometry(context, filled, 0, knob->value);
    ferro_release(track);
    if (filled != 0) ferro_release(filled);
    if (status != FERRO_OK) return status;
    double angle = knob_angle(value);
    status = ferro_draw_line(context, center + 6 * cos(angle), center + 6 * sin(angle), center + (inner - 4) * cos(angle),
                             center + (inner - 4) * sin(angle), knob->pointer);
    if (status != FERRO_OK) return status;
    /* The value, centred under the dial with the metrics of its layout. */
    char text[16];
    snprintf(text, sizeof text, "%d%%", (int)lround(value * 100));
    FerroHandle layout = ferro_text_layout_create(text, -1, NULL, 0, 12, 600, FERRO_FONT_NORMAL);
    if (layout == 0) return ferro_last_error_code();
    FerroTextMetrics metrics = {0};
    status = ferro_text_layout_set_brush(layout, knob->text);
    if (status == FERRO_OK) status = ferro_text_layout_metrics(layout, &metrics);
    if (status == FERRO_OK) {
        status = ferro_draw_text_layout(context, layout, center - metrics.width / 2, KNOB_SIZE - metrics.height);
    }
    ferro_release(layout);
    return status;
}

/* Sets the value, kept from 0 to 1. */
static inline FerroStatus knob_set(FerroHandle self, double value) {
    value = value < 0 ? 0 : value > 1 ? 1 : value;
    FerroStatus status = ferro_set_f64(self, knob_value, value);
    if (status != FERRO_OK) return status;
    /* Screen readers that follow the knob read the new value. */
    ferro_automation_changed(self, FERRO_AUTOMATION_RANGE_VALUE);
    return 1;
}

/* What a screen reader asks: a slider from 0 to 100 percent, which it can set. */
static inline FerroStatus knob_automation(void *data, FerroHandle self, int32_t query, double argument) {
    (void)data;
    switch (query) {
    case FERRO_AUTOMATION_NAME: return ferro_automation_result_text("Knob", -1);
    case FERRO_AUTOMATION_RANGE_VALUE: return ferro_automation_result(ferro_get_f64_or(self, knob_value, 0) * 100);
    case FERRO_AUTOMATION_RANGE_MINIMUM: return ferro_automation_result(0);
    case FERRO_AUTOMATION_RANGE_MAXIMUM: return ferro_automation_result(100);
    case FERRO_AUTOMATION_RANGE_SMALL_CHANGE: return ferro_automation_result(5);
    case FERRO_AUTOMATION_RANGE_LARGE_CHANGE: return ferro_automation_result(20);
    case FERRO_AUTOMATION_SET_RANGE_VALUE: {
        FerroStatus status = knob_set(self, argument / 100);
        return status == 1 ? 0 : status;
    }
    default: return 0;
    }
}

/* A press starts a drag and captures the pointer, so that the drag goes on outside the knob;
 * moving up raises the value; a status of 1 marks the event as handled. */
static inline FerroStatus knob_pointer(void *data, FerroHandle self, int32_t kind, double x, double y, int64_t modifiers) {
    (void)x;
    (void)modifiers;
    Knob *knob = data;
    if (kind == FERRO_POINTER_PRESSED) {
        knob->dragging = 1;
        knob->drag_y = y;
        knob->drag_value = ferro_get_f64_or(self, knob_value, 0);
        ferro_event_capture(self);
        ferro_focus(self);
        return 1;
    }
    if (kind == FERRO_POINTER_RELEASED) {
        knob->dragging = 0;
        ferro_event_capture(0);
        return 1;
    }
    if (!knob->dragging) return 0;
    return knob_set(self, knob->drag_value + (knob->drag_y - y) / 200.0);
}

/* The wheel turns the knob, ten times finer with Shift. */
static inline FerroStatus knob_input(void *data, FerroHandle self, int32_t kind) {
    (void)data;
    if (kind != FERRO_INPUT_WHEEL) return 0;
    double lines = ferro_event_value(FERRO_EVENT_WHEEL_Y);
    double modifiers = ferro_event_value(FERRO_EVENT_MODIFIERS);
    double step = ((int64_t)modifiers & FERRO_MODIFIER_SHIFT) != 0 ? 0.005 : 0.05;
    return knob_set(self, ferro_get_f64_or(self, knob_value, 0) + lines * step);
}

/* The arrow keys turn the knob; a held key repeats. */
static inline FerroStatus knob_key(void *data, FerroHandle self, int32_t kind, int64_t key, int64_t modifiers) {
    (void)data;
    (void)key;
    (void)modifiers;
    if (kind != FERRO_KEY_DOWN) return 0;
    const char *name = ferro_event_key();
    if (name == NULL) return 0;
    double value = ferro_get_f64_or(self, knob_value, 0);
    if (strcmp(name, "Up") == 0 || strcmp(name, "Right") == 0) return knob_set(self, value + 0.05);
    if (strcmp(name, "Down") == 0 || strcmp(name, "Left") == 0) return knob_set(self, value - 0.05);
    return 0;
}

/* Registers the class and its property once; the type ID of the class, or a negative status. */
static inline int64_t knob_register(void) {
    if (knob_class > 0) return knob_class;
    int64_t class_id = ferro_class_register("Knob", -1, FERRO_BASE_CONTROL);
    if (class_id < 0) return class_id;
    knob_value = ferro_property_register(class_id, "Value", -1, FERRO_SIGNAL_F64, 0.5, NULL, FERRO_PROPERTY_AFFECTS_RENDER);
    if (knob_value < 0) return knob_value;
    ferro_class_on_create(class_id, knob_create);
    ferro_class_on_measure(class_id, knob_measure);
    ferro_class_on_arrange(class_id, knob_arrange);
    ferro_class_on_render(class_id, knob_render);
    ferro_class_on_pointer(class_id, knob_pointer);
    ferro_class_on_input(class_id, knob_input);
    ferro_class_on_key(class_id, knob_key);
    ferro_class_set_automation(class_id, FERRO_CONTROL_SLIDER, FERRO_PATTERN_RANGE_VALUE, knob_automation);
    knob_class = class_id;
    return class_id;
}

#endif
