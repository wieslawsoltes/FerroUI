//! Text and geometry for custom drawing (docs/c-abi.md, section 29; #2074): text layouts, their
//! metrics, lines and hit testing, gradients, strokes, paths and geometries, and drawing them.
//!
//! The tests run with the text harness of the framework: synthetic fonts whose glyphs are all half
//! an em wide (the advance at a size of 10 is 5, a line is 11 high), a shaper with one glyph per
//! character and a render interface whose geometries are their bounds.

use super::support::*;
use crate::*;
use ferroui_base::media::text_formatting::testing::{advance, line_height, TextTestScope};
use ferroui_base::media::DrawingContext;
use ferroui_base::rendering::composition::drawing::RenderDataDrawingContext;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};

fn layout(text: &str, size: f64) -> FerroHandle {
    // SAFETY: a pointer and the length of a Rust string; NULL is the default family.
    let handle = unsafe {
        ferro_text_layout_create(text.as_ptr().cast(), text.len() as i64, std::ptr::null(), 0, size, 400, FERRO_FONT_NORMAL)
    };
    assert_ne!(handle, 0, "{}", last_error());
    handle
}

fn metrics(layout: FerroHandle) -> FerroTextMetrics {
    let mut metrics = FerroTextMetrics::default();
    // SAFETY: a pointer to a local.
    assert_eq!(unsafe { ferro_text_layout_metrics(layout, &mut metrics) }, FERRO_OK, "{}", last_error());
    metrics
}

fn line(layout: FerroHandle, index: i64) -> FerroTextLine {
    let mut line = FerroTextLine::default();
    // SAFETY: a pointer to a local.
    assert_eq!(unsafe { ferro_text_layout_line(layout, index, &mut line) }, FERRO_OK, "{}", last_error());
    line
}

#[test]
fn text_needs_the_fonts_of_a_platform() {
    ui(|| {
        let text = "Hello";
        // SAFETY: a pointer and the length of a Rust string.
        let handle = unsafe { ferro_text_layout_create(text.as_ptr().cast(), 5, std::ptr::null(), 0, 10.0, 400, 0) };
        assert_eq!(handle, 0);
        assert_eq!(ferro_last_error_code(), FERRO_NOT_SUPPORTED, "{}", last_error());
    });
}

#[test]
fn the_structures_have_the_layout_of_the_header() {
    assert_eq!(std::mem::size_of::<FerroRect>(), 32);
    assert_eq!(std::mem::size_of::<FerroTextMetrics>(), 48);
    assert_eq!(std::mem::size_of::<FerroTextLine>(), 56);
    assert_eq!(std::mem::size_of::<FerroGradientStop>(), 16);
}

#[test]
fn a_layout_measures_wraps_and_has_lines() {
    ui(|| {
        let _fonts = TextTestScope::new();
        let text = layout("Hello world", 10.0);
        let measured = metrics(text);
        assert_eq!(measured.line_count, 1);
        assert!((measured.width - 11.0 * advance(10.0)).abs() < 1e-6, "{}", measured.width);
        assert!((measured.height - line_height(10.0)).abs() < 1e-6, "{}", measured.height);
        assert!((ferro_text_layout_width(text) - measured.width).abs() < 1e-9);
        assert!((ferro_text_layout_height(text) - measured.height).abs() < 1e-9);

        // Wrapped at 30: "Hello " and "world".
        assert_eq!(ferro_text_layout_set_max_size(text, 30.0, 0.0), FERRO_OK);
        assert_eq!(ferro_text_layout_set_wrapping(text, FERRO_TEXT_WRAP), FERRO_OK);
        assert_eq!(metrics(text).line_count, 2);
        let first = line(text, 0);
        let second = line(text, 1);
        assert_eq!((first.start, first.length), (0, 6));
        assert_eq!((second.start, second.length), (6, 5));
        assert!(second.y > first.y);
        let mut missing = FerroTextLine::default();
        // SAFETY: a pointer to a local.
        assert_eq!(unsafe { ferro_text_layout_line(text, 2, &mut missing) }, FERRO_INVALID_ARGUMENT);

        // The other settings are checked and lay the text out again.
        assert_eq!(ferro_text_layout_set_alignment(text, FERRO_TEXT_ALIGN_RIGHT), FERRO_OK);
        assert_eq!(ferro_text_layout_set_trimming(text, FERRO_TEXT_TRIM_CHARACTER), FERRO_OK);
        assert_eq!(ferro_text_layout_set_lines(text, 20.0, 1), FERRO_OK);
        let limited = metrics(text);
        assert_eq!(limited.line_count, 1);
        assert!((limited.height - 20.0).abs() < 1e-6, "{}", limited.height);
        assert_eq!(ferro_text_layout_set_wrapping(text, 9), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_text_layout_set_alignment(text, 9), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_text_layout_set_trimming(text, 9), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_text_layout_set_max_size(text, -1.0, 0.0), FERRO_INVALID_ARGUMENT);
        assert_eq!(ferro_release(text), FERRO_OK);
    });
}

#[test]
fn positions_are_byte_offsets_into_the_utf8_text() {
    // What the layout answers, read on the UI thread and checked here, where a failure shows them.
    let seen = ui(|| {
        let _fonts = TextTestScope::new();
        // "Zaż!": `ż` takes two bytes, the text five.
        let text = layout("Zaż!", 10.0);
        let step = advance(10.0);
        let mut caret = FerroRect::default();
        let mut seen = Vec::new();
        // SAFETY: a pointer to a local, or NULL where the call refuses it.
        unsafe {
            seen.push(("caret at 2", f64::from(ferro_text_layout_caret_rect(text, 2, &mut caret)), caret.x / step));
            seen.push(("caret at 4", f64::from(ferro_text_layout_caret_rect(text, 4, &mut caret)), caret.x / step));
            seen.push(("caret inside", f64::from(ferro_text_layout_caret_rect(text, 3, &mut caret)), 0.0));
            seen.push(("caret past", f64::from(ferro_text_layout_caret_rect(text, 9, &mut caret)), 0.0));
            seen.push(("caret null", f64::from(ferro_text_layout_caret_rect(text, 2, std::ptr::null_mut())), 0.0));
        }
        let mut flags = 0;
        // SAFETY: a pointer to a local.
        let before = unsafe { ferro_text_layout_hit_test(text, 2.0 * step + 1.0, 5.0, &mut flags) };
        seen.push(("hit before", before as f64, f64::from(flags)));
        // SAFETY: a pointer to a local.
        let after = unsafe { ferro_text_layout_hit_test(text, 3.0 * step - 1.0, 5.0, &mut flags) };
        seen.push(("hit after", after as f64, f64::from(flags)));
        // SAFETY: NULL flags are allowed.
        let end = unsafe { ferro_text_layout_hit_test(text, 1000.0, 5.0, std::ptr::null_mut()) };
        seen.push(("hit end", end as f64, 0.0));
        // SAFETY: NULL with a capacity of 0 asks for the number.
        let count = unsafe { ferro_text_layout_range_rects(text, 0, 4, std::ptr::null_mut(), 0) };
        let mut rects = vec![FerroRect::default(); count.max(0) as usize];
        // SAFETY: a buffer of `count` rectangles.
        let written = unsafe { ferro_text_layout_range_rects(text, 0, 4, rects.as_mut_ptr(), count.max(0)) };
        seen.push(("range", written as f64, rects.iter().map(|rect| rect.width).sum::<f64>() / step));
        assert_eq!(ferro_release(text), FERRO_OK);
        seen
    });
    let ok = f64::from(FERRO_OK);
    let invalid = f64::from(FERRO_INVALID_ARGUMENT);
    let expected = [
        ("caret at 2", ok, 2.0),
        ("caret at 4", ok, 3.0),
        ("caret inside", invalid, 0.0),
        ("caret past", invalid, 0.0),
        ("caret null", f64::from(FERRO_NULL_POINTER), 0.0),
    ];
    for (what, code, value) in expected {
        let found = seen.iter().find(|(name, _, _)| *name == what).expect("measured");
        assert_eq!(found.1, code, "{what}: {seen:?}");
        assert!((found.2 - value).abs() < 1e-6, "{what}: {seen:?}");
    }
    // A hit on the first half of `ż` is the caret before it (byte 2), on the second half the one
    // after it (byte 4, trailing); past the end, the end of the text.
    let hit = |what: &str| seen.iter().find(|(name, _, _)| *name == what).copied().expect("measured");
    assert_eq!(hit("hit before").1, 2.0, "{seen:?}");
    assert_ne!(hit("hit before").2 as i32 & FERRO_HIT_INSIDE, 0, "{seen:?}");
    assert_eq!(hit("hit after").1, 4.0, "{seen:?}");
    assert_ne!(hit("hit after").2 as i32 & FERRO_HIT_TRAILING, 0, "{seen:?}");
    assert_eq!(hit("hit end").1, 5.0, "{seen:?}");
    assert!(hit("range").1 >= 1.0 && (hit("range").2 - 3.0).abs() < 1e-6, "{seen:?}");
}

#[test]
fn text_is_measured_on_one_line() {
    ui(|| {
        let _fonts = TextTestScope::new();
        let (mut width, mut height) = (0.0, 0.0);
        // SAFETY: a NUL-terminated literal and pointers to locals.
        let code = unsafe { ferro_text_measure(c"abcd".as_ptr(), -1, 10.0, &mut width, &mut height) };
        assert_eq!(code, FERRO_OK, "{}", last_error());
        assert!((width - 4.0 * advance(10.0)).abs() < 1e-6, "{width}");
        assert!((height - line_height(10.0)).abs() < 1e-6, "{height}");
        // SAFETY: as above.
        unsafe {
            assert_eq!(ferro_text_measure(c"abcd".as_ptr(), -1, 0.0, &mut width, &mut height), FERRO_INVALID_ARGUMENT);
            assert_eq!(ferro_text_measure(c"abcd".as_ptr(), -1, 10.0, std::ptr::null_mut(), &mut height), FERRO_NULL_POINTER);
        }
    });
}

#[test]
fn gradients_and_strokes_are_ids_of_the_drawing_calls() {
    ui(|| {
        let stops = [FerroGradientStop { offset: 0.0, argb: 0xFF00_0000 }, FerroGradientStop { offset: 1.0, argb: 0xFFFF_FFFF }];
        // SAFETY: two stops.
        unsafe {
            let linear = ferro_draw_linear_gradient(0.0, 0.0, 100.0, 0.0, stops.as_ptr(), 2, FERRO_SPREAD_PAD);
            assert!(linear > 0, "{}", last_error());
            assert_eq!(ferro_draw_linear_gradient(0.0, 0.0, 100.0, 0.0, stops.as_ptr(), 2, FERRO_SPREAD_PAD), linear);
            assert_ne!(ferro_draw_linear_gradient(0.0, 0.0, 50.0, 0.0, stops.as_ptr(), 2, FERRO_SPREAD_PAD), linear);
            let radial = ferro_draw_radial_gradient(50.0, 50.0, 40.0, 30.0, 50.0, 50.0, stops.as_ptr(), 2, FERRO_SPREAD_REFLECT);
            assert!(radial > 0 && radial != linear, "{}", last_error());
            let conic = ferro_draw_conic_gradient(50.0, 50.0, 90.0, stops.as_ptr(), 2, FERRO_SPREAD_REPEAT);
            assert!(conic > 0, "{}", last_error());
            assert_eq!(ferro_draw_linear_gradient(0.0, 0.0, 1.0, 0.0, stops.as_ptr(), 1, 0), i64::from(FERRO_INVALID_ARGUMENT));
            assert_eq!(ferro_draw_linear_gradient(0.0, 0.0, 1.0, 0.0, stops.as_ptr(), 2, 7), i64::from(FERRO_INVALID_ARGUMENT));
            assert_eq!(ferro_draw_linear_gradient(0.0, 0.0, 1.0, 0.0, std::ptr::null(), 2, 0), i64::from(FERRO_NULL_POINTER));

            let dashes = [2.0, 1.0];
            let stroke = ferro_draw_stroke(linear, 3.0, FERRO_CAP_ROUND, FERRO_JOIN_ROUND, 10.0, dashes.as_ptr(), 2, 0.5);
            assert!(stroke > 0, "{}", last_error());
            assert_eq!(ferro_draw_stroke(linear, 3.0, FERRO_CAP_ROUND, FERRO_JOIN_ROUND, 10.0, dashes.as_ptr(), 2, 0.5), stroke);
            let solid = ferro_draw_stroke(ferro_draw_brush(0xFF11_2233), 2.0, FERRO_CAP_FLAT, FERRO_JOIN_MITER, 4.0, std::ptr::null(), 0, 0.0);
            assert!(solid > 0 && solid != stroke, "{}", last_error());
            assert_eq!(ferro_draw_stroke(linear, 3.0, 9, 0, 10.0, std::ptr::null(), 0, 0.0), i64::from(FERRO_INVALID_ARGUMENT));
            assert_eq!(ferro_draw_stroke(999_999, 3.0, 0, 0, 10.0, std::ptr::null(), 0, 0.0), i64::from(FERRO_INVALID_ARGUMENT));
        }
        // A brush object: an ID for the object, the same for the same object.
        let brush = create("SolidColorBrush");
        assert_eq!(set_str(brush, "Color", "Red"), FERRO_OK, "{}", last_error());
        let id = ferro_draw_brush_object(brush);
        assert!(id > 0, "{}", last_error());
        assert_eq!(ferro_draw_brush_object(brush), id);
        let button = create("Button");
        assert_eq!(ferro_draw_brush_object(button), i64::from(FERRO_TYPE_MISMATCH));
        assert_eq!(ferro_release(button), FERRO_OK);
        assert_eq!(ferro_release(brush), FERRO_OK);
    });
}

#[test]
fn paths_and_geometries_are_built_measured_and_hit_tested() {
    ui(|| {
        let _renderer = TextTestScope::new();
        let path = ferro_path_begin(FERRO_FILL_NONZERO);
        assert!(path > 0, "{}", last_error());
        assert_eq!(ferro_path_figure(path, 10.0, 10.0, true), FERRO_OK);
        assert_eq!(ferro_path_line_to(path, 50.0, 10.0), FERRO_OK);
        assert_eq!(ferro_path_quadratic_to(path, 60.0, 30.0, 50.0, 50.0), FERRO_OK);
        assert_eq!(ferro_path_cubic_to(path, 40.0, 60.0, 20.0, 60.0, 10.0, 50.0), FERRO_OK);
        assert_eq!(ferro_path_arc_to(path, 10.0, 10.0, 20.0, 20.0, 0.0, false, true), FERRO_OK);
        assert_eq!(ferro_path_end_figure(path, true), FERRO_OK);
        assert_eq!(ferro_path_line_to(path, f64::NAN, 0.0), FERRO_INVALID_ARGUMENT);
        let geometry = ferro_path_finish(path);
        assert_ne!(geometry, 0, "{}", last_error());
        assert_eq!(ferro_path_line_to(path, 1.0, 1.0), FERRO_NOT_FOUND, "a finished path is gone");
        assert_eq!(ferro_path_finish(path), 0);
        assert_eq!(ferro_path_begin(5), i64::from(FERRO_INVALID_ARGUMENT));

        let rectangle = ferro_geometry_rectangle(0.0, 0.0, 20.0, 10.0, 0.0, 0.0);
        assert_ne!(rectangle, 0, "{}", last_error());
        let mut bounds = FerroRect::default();
        // SAFETY: a pointer to a local.
        assert_eq!(unsafe { ferro_geometry_bounds(rectangle, &mut bounds) }, FERRO_OK);
        assert_eq!((bounds.x, bounds.y, bounds.width, bounds.height), (0.0, 0.0, 20.0, 10.0));
        assert_eq!(ferro_geometry_contains(rectangle, 5.0, 5.0), 1);
        assert_eq!(ferro_geometry_contains(rectangle, 25.0, 5.0), 0);
        let pen = ferro_draw_pen(0xFF00_0000, 4.0);
        // SAFETY: a pointer to a local.
        assert_eq!(unsafe { ferro_geometry_stroke_bounds(rectangle, pen, &mut bounds) }, FERRO_OK);
        assert_eq!((bounds.x, bounds.width), (-2.0, 24.0));
        assert_eq!(ferro_geometry_stroke_contains(rectangle, pen, 0.5, 5.0), 1);
        assert_eq!(ferro_geometry_stroke_contains(rectangle, pen, 10.0, 5.0), 0);

        let ellipse = ferro_geometry_ellipse(30.0, 0.0, 10.0, 10.0);
        assert_ne!(ellipse, 0, "{}", last_error());
        let combined = ferro_geometry_combine(rectangle, ellipse, FERRO_COMBINE_UNION);
        assert_ne!(combined, 0, "{}", last_error());
        // SAFETY: a pointer to a local.
        assert_eq!(unsafe { ferro_geometry_bounds(combined, &mut bounds) }, FERRO_OK);
        assert_eq!(bounds.width, 40.0);
        assert_eq!(ferro_geometry_combine(rectangle, ellipse, 9), 0);
        // SAFETY: a NUL-terminated literal.
        let parsed = unsafe { ferro_geometry_parse(c"M 0,0 L 10,0 L 10,10 Z".as_ptr(), -1) };
        assert_ne!(parsed, 0, "{}", last_error());
        // SAFETY: a NUL-terminated literal.
        assert_eq!(unsafe { ferro_geometry_parse(c"M 0,0 Q".as_ptr(), -1) }, 0);
        assert_eq!(ferro_last_error_code(), FERRO_INVALID_VALUE);
        // A geometry is an object: it goes into properties.
        let shape = create("Path");
        assert_eq!(ferro_set_handle(shape, property_id("Data"), parsed), FERRO_OK, "{}", last_error());
        let button = create("Button");
        assert_eq!(ferro_geometry_contains(button, 0.0, 0.0), FERRO_TYPE_MISMATCH);
        for handle in [geometry, rectangle, ellipse, combined, parsed, shape, button] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}

static TEXT: AtomicU64 = AtomicU64::new(0);
static GEOMETRY: AtomicU64 = AtomicU64::new(0);
static BRUSH: AtomicI64 = AtomicI64::new(0);
static PEN: AtomicI64 = AtomicI64::new(0);
static DRAWN: AtomicI64 = AtomicI64::new(0);

unsafe extern "C" fn render(_data: *mut c_void, _object: FerroHandle, context: i64) -> FerroStatus {
    let (brush, pen) = (BRUSH.load(Ordering::Relaxed), PEN.load(Ordering::Relaxed));
    let geometry = GEOMETRY.load(Ordering::Relaxed);
    let mut code = ferro_draw_shadow(context, 0.0, 0.0, 40.0, 20.0, 4.0, brush, 0x8000_0000, 2.0, 2.0, 6.0, 0.0, false);
    code = code.min(ferro_draw_push_geometry_clip(context, geometry));
    code = code.min(ferro_draw_geometry(context, geometry, brush, pen));
    code = code.min(ferro_draw_pop(context));
    code = code.min(ferro_draw_push_blur(context, 3.0, 0.0, 0.0, 40.0, 20.0));
    code = code.min(ferro_draw_push_drop_shadow(context, 1.0, 1.0, 2.0, 0xFF00_0000, 0.0, 0.0, 40.0, 20.0));
    code = code.min(ferro_draw_text_layout(context, TEXT.load(Ordering::Relaxed), 2.0, 2.0));
    code = code.min(ferro_draw_pop(context));
    code = code.min(ferro_draw_pop(context));
    DRAWN.store(i64::from(code), Ordering::Relaxed);
    code
}

#[test]
fn a_render_callback_draws_text_geometry_gradients_and_effects() {
    ui(|| {
        let _fonts = TextTestScope::new();
        let stops = [FerroGradientStop { offset: 0.0, argb: 0xFFFF_0000 }, FerroGradientStop { offset: 1.0, argb: 0xFF00_00FF }];
        // SAFETY: two stops.
        let brush = unsafe { ferro_draw_linear_gradient(0.0, 0.0, 40.0, 0.0, stops.as_ptr(), 2, FERRO_SPREAD_PAD) };
        // SAFETY: no dashes.
        let pen = unsafe { ferro_draw_stroke(brush, 2.0, FERRO_CAP_ROUND, FERRO_JOIN_ROUND, 10.0, std::ptr::null(), 0, 0.0) };
        assert!(brush > 0 && pen > 0, "{}", last_error());
        BRUSH.store(brush, Ordering::Relaxed);
        PEN.store(pen, Ordering::Relaxed);
        let text = layout("Knob", 12.0);
        assert_eq!(ferro_text_layout_set_brush(text, brush), FERRO_OK, "{}", last_error());
        assert_eq!(ferro_text_layout_set_brush(text, 999_999), FERRO_INVALID_ARGUMENT);
        TEXT.store(text, Ordering::Relaxed);
        let geometry = ferro_geometry_ellipse(0.0, 0.0, 40.0, 20.0);
        GEOMETRY.store(geometry, Ordering::Relaxed);
        let name = "CDial";
        // SAFETY: a pointer and the length of a Rust string.
        let class = unsafe { ferro_class_register(name.as_ptr().cast(), name.len() as i64, FERRO_BASE_CONTROL) };
        assert!(class > 0, "{}", last_error());
        assert_eq!(ferro_class_on_render(class, Some(render)), FERRO_OK);
        let object = ferro_create(class);
        let visual = object_of(object).and_then(|o| o.cast::<ferroui_base::Visual>()).expect("a visual");
        let mut recorder = RenderDataDrawingContext::new(None);
        {
            let mut context = DrawingContext::new(&mut recorder);
            visual.render(&mut context);
        }
        assert_eq!(DRAWN.load(Ordering::Relaxed), i64::from(FERRO_OK), "{}", last_error());
        assert!(!recorder.recorded_nothing());
        assert_eq!(ferro_draw_geometry(1, geometry, brush, 0), FERRO_INVALID_STATE);
        drop(visual);
        for handle in [object, text, geometry] {
            assert_eq!(ferro_release(handle), FERRO_OK);
        }
    });
}
