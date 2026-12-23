//! What a drawing context holds back from its canvas changes no pixel (docs/dotnet-architecture.md, "What the
//! renderer is not told"): random scenes, drawn with the clips that wait for a draw they change and with the glyph
//! runs that are merged, against the same scenes given to the canvas at once.
//!
//! The raster backend rounds the coverage of a curved edge in one of several ways, which it chooses by the size of
//! the shape and by the clip around it, also when that clip cuts nothing; and the coverage may reach a little into
//! the pixel beside the shape, where a clip of the same box takes it away. Of 4,000 shapes with and without such a
//! clip, drawn by calls of Skia alone, 3,121 differ, by up to 26 steps of a colour. [`assert_same`] allows for that
//! and for no more: a clip that is missing takes its whole edge with it.

use crate::composition_effects::rounded_rect_coverage;
use crate::context_canvas::text_pixels;
use crate::drawing_context_impl::{set_coverage_clips_on_raster, CanvasSource, CreateInfo, RecordedLeases};
use crate::held_clips::DeviceTransform;
use super::held_scenes::{draw_scene, runs, Numbers};
use crate::{DrawingContextImpl, GlyphRunImpl, PictureRenderTarget};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::text_formatting::GlyphInfo;
use ferroui_base::media::{BaselinePixelAlignment, BoxShadows, Color, TextHintingMode, TextOptions, TextRenderingMode};
use ferroui_base::platform::IDrawingContextImpl;
use ferroui_base::{Matrix, Point, Rect, RoundedRect, Vector};
use skia_safe as sk;
use std::cell::RefCell;
use std::rc::Rc;

const WIDTH: i32 = 240;
const HEIGHT: i32 = 210;
const BANDS: [(i32, i32); 3] = [(0, 70), (70, 151), (151, HEIGHT)];

fn surface() -> sk::Surface {
    sk::surfaces::raster_n32_premul((WIDTH, HEIGHT)).expect("a raster surface")
}

fn pixels(surface: &mut sk::Surface) -> Vec<u8> {
    let pixmap = surface.peek_pixels().expect("the pixels of a raster surface");
    pixmap.bytes().expect("the bytes of the pixels").to_vec()
}

/// The steps of a colour that the rounding of an edge may change: an eighth of the coverage.
const ROUNDING: u8 = 32;

/// The pixels of a scene that the rounding of its edges may change.
const ROUNDED_PIXELS: usize = 8;

/// The scenes of 300 in which no edge is rounded in another way.
const MOST_SCENES: usize = 285;

/// Asserts that two pictures are the same but for the rounding of a few pixels at curved edges. Returns whether they
/// are the same in every pixel.
#[track_caller]
fn assert_same(a: &[u8], b: &[u8], what: &str) -> bool {
    let differ = a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate().filter(|(_, (a, b))| a != b);
    let mut count = 0;
    for (at, (a, b)) in differ {
        count += 1;
        let step = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
        let (x, y) = (at % WIDTH as usize, at / WIDTH as usize);
        assert!(step <= ROUNDING, "{what}: {a:?} and {b:?} at {x}, {y}");
        assert!(count <= ROUNDED_PIXELS, "{what}: more than {ROUNDED_PIXELS} pixels differ, the last at {x}, {y}");
    }
    count == 0
}

fn context(create_info: CreateInfo) -> DrawingContextImpl {
    DrawingContextImpl::new(
        CreateInfo { dpi: Vector::new(96.0, 96.0), disable_subpixel_text_rendering: true, ..create_info },
        Vec::new(),
    )
}

/// The pictures of a scene drawn through a context that records a frame in `bands` bands.
fn record(seed: u64, runs: &[GlyphRunImpl], bands: usize, holds: bool) -> Vec<sk::Picture> {
    record_with(bands, holds, |context| draw_scene(context, seed, runs))
}

/// The pictures of what `draw` draws through a context that records a frame in `bands` bands.
fn record_with(bands: usize, holds: bool, draw: impl FnOnce(&mut DrawingContextImpl)) -> Vec<sk::Picture> {
    let bounds = sk::Rect::from_wh(WIDTH as f32, HEIGHT as f32);
    let recorder = || {
        let mut recorder = sk::PictureRecorder::new();
        recorder.begin_recording(bounds, false);
        recorder
    };
    let pictures = Rc::new(RefCell::new(Vec::new()));
    let recorded = pictures.clone();
    let leases = Some(Rc::new(RecordedLeases::new(bounds)));
    let canvas = if bands == 1 {
        CanvasSource::Recorder {
            recorder: recorder(),
            on_finished: Box::new(move |picture| recorded.borrow_mut().extend(picture)),
            leases,
        }
    } else {
        CanvasSource::BandedRecorders {
            recorders: (0..bands).map(|_| recorder()).collect(),
            band_y_bounds: BANDS[..bands].to_vec(),
            active_mask: u8::MAX,
            any_narrowed: false,
            on_finished: Box::new(move |pictures, _| recorded.borrow_mut().extend(pictures.into_iter().flatten())),
            leases,
        }
    };
    let mut context = context(CreateInfo { canvas: Some(canvas), ..CreateInfo::default() });
    // The pictures are played on a raster surface here, which draws a shape and a clip one after the other.
    context.context_canvas_for_tests().set_joins_shapes(false);
    if !holds {
        context.context_canvas_for_tests().hold_nothing();
    }
    draw(&mut context);
    context.dispose();
    assert_eq!(pictures.borrow().len(), bands);
    pictures.take()
}

#[test]
fn clips_that_wait_for_a_draw_they_change_give_the_pixels_of_clips_set_at_once() {
    let runs = runs();
    let mut same = 0;
    for seed in 1..=300 {
        let mut drawn = [true, false].map(|holds| {
            let surface = surface();
            let mut context = context(CreateInfo { surface: Some(surface.clone()), ..CreateInfo::default() });
            let canvas = context.context_canvas_for_tests();
            if holds {
                canvas.hold_clips();
            } else {
                canvas.hold_nothing();
            }
            draw_scene(&mut context, seed, &runs);
            context.dispose();
            surface
        });
        let [held, at_once] = &mut drawn;
        same += usize::from(assert_same(&pixels(held), &pixels(at_once), &format!("scene {seed}")));
        assert_eq!(held.canvas().save_count(), 1, "scene {seed}: every state is restored");
    }
    assert!(same >= MOST_SCENES, "only {same} of 300 scenes are the same in every pixel");
}

/// A surface of the raster backend has every clip at once, and where a clip or a draw is on the device is not worked out for it: only what
/// waits needs that.
#[test]
fn a_canvas_that_is_given_everything_at_once_is_not_asked_for_its_pixels() {
    let runs = runs();
    let brush = ImmutableSolidColorBrush::new(Color::from_uint32(0xff_10_20_30));
    let mut context = context(CreateInfo { surface: Some(surface()), ..CreateInfo::default() });
    for holds in [false, true] {
        if holds {
            context.context_canvas_for_tests().hold_clips();
        }
        context.set_transform(Matrix::create_translation(10.0, 20.0));
        context.push_clip(Rect::new(0.0, 0.0, 50.0, 30.0));
        let bounds = RoundedRect::from_rect(Rect::new(4.0, 4.0, 60.0, 20.0));
        context.draw_rectangle(Some(&brush), None, bounds, &BoxShadows::default());
        context.draw_glyph_run(Some(&brush), &runs[2]);
        assert_eq!(holds, context.context_canvas_for_tests().knows_device());
        context.pop_clip();
    }
    context.dispose();
}

/// The rounded clips that are shaders on a GPU surface, made on a raster surface here, wait as the others do. The
/// surface has such a shader that covers everything: the raster backend works with less precision for a draw without
/// one, and every draw is one under a clip shader so.
#[test]
fn clip_shaders_that_wait_for_a_draw_they_change_give_the_pixels_of_those_set_at_once() {
    let previous = set_coverage_clips_on_raster(true);
    let runs = runs();
    let everything = sk::RRect::new_rect_xy(sk::Rect::new(-1000.0, -1000.0, 1000.0, 1000.0), 8.0, 8.0);
    let everything = rounded_rect_coverage(&everything, &sk::Matrix::new_identity()).expect("runtime effects");
    let mut operations = [0, 0];
    let mut same = 0;
    for seed in 1..=300 {
        let [held, at_once] = [true, false].map(|holds| {
            let mut surface = surface();
            surface.canvas().clip_shader(everything.clone(), sk::ClipOp::Intersect);
            let mut context = context(CreateInfo { surface: Some(surface.clone()), ..CreateInfo::default() });
            let canvas = context.context_canvas_for_tests();
            if holds {
                canvas.hold_clips();
            } else {
                canvas.hold_nothing();
            }
            draw_scene(&mut context, seed, &runs);
            context.dispose();
            pixels(&mut surface)
        });
        same += usize::from(assert_same(&held, &at_once, &format!("scene {seed}")));
        for (operations, holds) in operations.iter_mut().zip([true, false]) {
            *operations += record(seed, &runs, 1, holds)[0].approximate_op_count();
        }
    }
    set_coverage_clips_on_raster(previous);
    assert!(same >= MOST_SCENES, "only {same} of 300 scenes are the same in every pixel");
    assert!(operations[0] < operations[1], "{operations:?} operations held and at once");
}

#[test]
fn a_recorded_frame_with_merged_text_gives_the_pixels_of_its_draws_one_by_one() {
    let runs = runs();
    let mut operations = [0, 0];
    let mut same = 0;
    for seed in 1..=300 {
        // The rows of a band are a clip of their own when the bands are played, whether each has its picture or not.
        let play = |pictures: &[sk::Picture], bands: usize| {
            let mut surface = surface();
            for (index, (top, bottom)) in BANDS.into_iter().enumerate().take(bands) {
                let canvas = surface.canvas();
                canvas.save();
                if bands > 1 {
                    canvas.clip_irect(sk::IRect::new(0, top, WIDTH, bottom), None);
                }
                canvas.draw_picture(pictures.get(index).unwrap_or(&pictures[0]), None, None);
                canvas.restore();
            }
            pixels(&mut surface)
        };
        let reference = record(seed, &runs, 1, false);
        let one = record(seed, &runs, 1, true);
        let three = record(seed, &runs, 3, true);
        let whole = assert_same(&play(&one, 1), &play(&reference, 1), &format!("scene {seed}"));
        let in_bands = assert_same(&play(&three, 3), &play(&reference, 3), &format!("scene {seed} in bands"));
        same += usize::from(whole && in_bands);
        operations[0] += reference[0].approximate_op_count();
        operations[1] += one[0].approximate_op_count();
    }
    assert!(same >= MOST_SCENES, "only {same} of 300 scenes are the same in every pixel");
    // The scenes do hold back and merge, though little: the shapes of random ones seldom lie inside each other.
    assert!(operations[1] < operations[0], "{operations:?} operations at once and held");
}

/// A page of tiles that clip, each with a background and a label inside: a clip reaches the canvas for none of them,
/// and the labels are one draw.
#[test]
fn a_page_of_tiles_that_clip_is_a_matrix_and_a_rectangle_for_each_and_one_text() {
    const TILES: usize = 60;
    let runs = runs();
    let label = &runs[2];
    assert_eq!(label.glyph_indices().len(), "Label".len());
    let operations = [true, false].map(|holds| {
        record_with(1, holds, |context| {
            for tile in 0..TILES {
                let place = Matrix::create_translation((tile % 5 * 48) as f64, (tile / 5 * 16) as f64);
                context.set_transform(place);
                let bounds = Rect::new(0.0, 0.0, 46.0, 14.0);
                context.push_clip(bounds);
                let background = ImmutableSolidColorBrush::new(Color::from_uint32(0xff_e0_e8_f0));
                context.draw_rectangle(Some(&background), None, RoundedRect::from_rect(bounds), &BoxShadows::default());
                context.draw_glyph_run(Some(&ImmutableSolidColorBrush::new(Color::from_uint32(0xff_10_10_10))), label);
                context.pop_clip();
            }
        })[0]
            .approximate_op_count()
    });
    let [held, at_once] = operations;
    assert!(held <= 2 * TILES + 8, "{held} operations for {TILES} tiles");
    assert!(held * 2 < at_once, "{operations:?} operations held and at once");
}

/// A recording for an export may begin anywhere: a shape that is drawn over texts covers them there, too.
#[test]
fn a_shape_covers_the_texts_under_it_in_an_export_that_does_not_begin_at_zero() {
    let runs = runs();
    let ink = ImmutableSolidColorBrush::new(Color::from_uint32(0xff_10_10_10));
    let cover = ImmutableSolidColorBrush::new(Color::from_uint32(0xff_ff_ff_ff));
    for begin in [0.0, 300.0, -300.0] {
        let target = PictureRenderTarget::new(None, None, Vector::new(96.0, 96.0));
        let bounds = Rect::new(begin, begin, f64::from(WIDTH), f64::from(HEIGHT));
        let mut context = target.create_export_drawing_context_with_bounds(bounds, false);
        for (index, run) in runs.iter().enumerate() {
            context.set_transform(Matrix::create_translation(begin + 10.0, begin + 10.0 + 14.0 * index as f64));
            context.draw_glyph_run(Some(&ink), run);
        }
        context.set_transform(Matrix::IDENTITY);
        context.draw_rectangle(Some(&cover), None, RoundedRect::from_rect(bounds), &BoxShadows::default());
        context.dispose();

        let mut surface = surface();
        surface.canvas().clear(sk::Color::WHITE);
        surface.canvas().translate((-begin as f32, -begin as f32));
        surface.canvas().draw_picture(&target.get_picture(), None, None);
        let shown = pixels(&mut surface).chunks_exact(4).filter(|pixel| *pixel != [255; 4]).count();
        assert_eq!(shown, 0, "pixels of the texts over the shape in a recording that begins at {begin}");
    }
}

/// A recording for an export is shown at any size: it has a clip that changes no pixel at its own size, too.
#[test]
fn an_export_that_is_shown_larger_has_the_clips_that_change_no_pixel_at_its_own_size() {
    const SCALE: f64 = 4.0;
    let fill = ImmutableSolidColorBrush::new(Color::from_uint32(0xff_10_10_10));
    let clip = Rect::new(10.4, 10.4, 20.0, 20.0);
    let shape = RoundedRect::from_rect(Rect::new(10.0, 10.0, 20.0, 20.0));
    let target = PictureRenderTarget::new(None, None, Vector::new(96.0, 96.0));
    let bounds = Rect::new(0.0, 0.0, f64::from(WIDTH) / SCALE, f64::from(HEIGHT) / SCALE);
    let mut context = target.create_export_drawing_context_with_bounds(bounds, false);
    context.push_clip(clip);
    context.draw_rectangle(Some(&fill), None, shape, &BoxShadows::default());
    context.pop_clip();
    context.dispose();

    let mut surface = surface();
    surface.canvas().clear(sk::Color::WHITE);
    surface.canvas().scale((SCALE as f32, SCALE as f32));
    surface.canvas().draw_picture(&target.get_picture(), None, None);
    let pixels = pixels(&mut surface);
    // The edge of the clip is at 41.6, that of the shape at 40.
    let shown = |x: usize| pixels[(80 * WIDTH as usize + x) * 4..][..4] != [255; 4];
    assert_eq!([40, 41, 42, 119].map(shown), [false, false, true, true], "the pixels at the edges of the clip and the shape");
}

/// The pixels a run may touch hold every pixel its masks do.
#[test]
fn the_masks_of_glyphs_stay_within_their_ink() {
    let manager = sk::FontMgr::new();
    let mut typefaces: Vec<sk::Typeface> =
        manager.legacy_make_typeface(None, sk::FontStyle::normal()).into_iter().collect();
    for family in [
        "Helvetica",
        "Times New Roman",
        "Arial",
        "Menlo",
        "Courier New",
        "Segoe UI",
        "DejaVu Sans",
        "Georgia",
        "Avenir",
        "Hiragino Sans",
    ] {
        typefaces.extend(manager.match_family_style(family, sk::FontStyle::normal()));
        typefaces.extend(manager.match_family_style(family, sk::FontStyle::bold_italic()));
    }
    let mut numbers = Numbers::new(7);
    for typeface in &typefaces {
        for size in [2.0, 3.0, 5.5, 8.0, 9.0, 10.0, 12.0, 13.0, 14.0, 17.0, 20.0, 24.0, 33.0, 48.0, 70.0] {
            let font = sk::Font::from_typeface(typeface.clone(), size);
            let text = "AgWjy0Q38|_f";
            let mut glyphs = vec![0u16; text.chars().count()];
            font.str_to_glyphs(text, &mut glyphs);
            for hinting in [TextHintingMode::Unspecified, TextHintingMode::None] {
                for (mode, alignment) in [
                    (TextRenderingMode::Antialias, BaselinePixelAlignment::Unspecified),
                    (TextRenderingMode::Antialias, BaselinePixelAlignment::Unaligned),
                    (TextRenderingMode::SubpixelAntialias, BaselinePixelAlignment::Unspecified),
                    (TextRenderingMode::Alias, BaselinePixelAlignment::Unspecified),
                ] {
                    let options = TextOptions {
                        text_rendering_mode: mode,
                        text_hinting_mode: hinting,
                        baseline_pixel_alignment: alignment,
                    };
                    let glyph = glyphs[numbers.below(glyphs.len() as u32) as usize];
                    let origin = Point::new(0.0, 0.0);
                    let run = GlyphRunImpl::from_font(&font, f64::from(size), &[GlyphInfo::new(glyph, 0, 1.0)], origin);
                    let place = [80.0 + numbers.length(9), 90.0 + numbers.length(9)];
                    let device = DeviceTransform::new(Matrix::create_translation(place[0], place[1]));
                    let upright = device.scale_and_offset();
                    let within = text_pixels(&run, options, origin, &device, upright).expect("the pixels are known");

                    let mut surface = surface();
                    let canvas = surface.canvas();
                    canvas.clear(sk::Color::WHITE);
                    canvas.set_matrix(&device.matrix());
                    run.draw(canvas, options, Default::default(), origin, &sk::Paint::default());
                    let pixels = pixels(&mut surface);
                    for (at, pixel) in pixels.chunks_exact(4).enumerate() {
                        let (x, y) = (at as i32 % WIDTH, at as i32 / WIDTH);
                        let inside = x >= within.left && x < within.right && y >= within.top && y < within.bottom;
                        assert!(
                            inside || *pixel == [255; 4],
                            "{} glyph {glyph} at {size} with {options:?}: {pixel:?} at {x}, {y} outside of {within:?}",
                            typeface.family_name()
                        );
                    }
                }
            }
        }
    }
}
