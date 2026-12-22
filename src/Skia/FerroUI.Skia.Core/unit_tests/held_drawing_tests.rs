//! What a drawing context holds back from its canvas changes no pixel (docs/avalonia-shim-architecture.md, "What the
//! renderer is not told"): random scenes, drawn with the clips that wait for a draw they change and with the glyph
//! runs that are merged, against the same scenes given to the canvas at once.

use crate::composition_effects::rounded_rect_coverage;
use crate::context_canvas::text_pixels;
use crate::drawing_context_impl::{set_coverage_clips_on_raster, CanvasSource, CreateInfo, RecordedLeases};
use crate::held_clips::DeviceTransform;
use super::held_scenes::{draw_scene, runs, Numbers};
use crate::{DrawingContextImpl, GlyphRunImpl};
use ferroui_base::media::text_formatting::GlyphInfo;
use ferroui_base::media::{BaselinePixelAlignment, Color, TextHintingMode, TextOptions, TextRenderingMode};
use ferroui_base::platform::IDrawingContextImpl;
use ferroui_base::{Matrix, Point, Rect, Vector};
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

/// The first pixel two pictures differ at.
fn difference(a: &[u8], b: &[u8]) -> Option<(usize, usize, [u8; 4], [u8; 4])> {
    let pixel = |bytes: &[u8]| [bytes[0], bytes[1], bytes[2], bytes[3]];
    let at = a.chunks_exact(4).zip(b.chunks_exact(4)).position(|(a, b)| a != b)?;
    Some((at % WIDTH as usize, at / WIDTH as usize, pixel(&a[at * 4..]), pixel(&b[at * 4..])))
}

fn context(create_info: CreateInfo) -> DrawingContextImpl {
    DrawingContextImpl::new(
        CreateInfo { dpi: Vector::new(96.0, 96.0), disable_subpixel_text_rendering: true, ..create_info },
        Vec::new(),
    )
}

/// The pictures of a scene drawn through a context that records a frame in `bands` bands.
fn record(seed: u64, runs: &[GlyphRunImpl], bands: usize, holds: bool) -> Vec<sk::Picture> {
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
    draw_scene(&mut context, seed, runs);
    context.dispose();
    assert_eq!(pictures.borrow().len(), bands);
    pictures.take()
}

#[test]
fn clips_that_wait_for_a_draw_they_change_give_the_pixels_of_clips_set_at_once() {
    let runs = runs();
    for seed in 1..=300 {
        let mut drawn = [true, false].map(|holds| {
            let surface = surface();
            let mut context = context(CreateInfo { surface: Some(surface.clone()), ..CreateInfo::default() });
            if !holds {
                context.context_canvas_for_tests().hold_nothing();
            }
            draw_scene(&mut context, seed, &runs);
            context.dispose();
            surface
        });
        let [held, at_once] = &mut drawn;
        assert_eq!(difference(&pixels(held), &pixels(at_once)), None, "scene {seed}");
        assert_eq!(held.canvas().save_count(), 1, "scene {seed}: every state is restored");
    }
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
    for seed in 1..=300 {
        let [held, at_once] = [true, false].map(|holds| {
            let mut surface = surface();
            surface.canvas().clip_shader(everything.clone(), sk::ClipOp::Intersect);
            let mut context = context(CreateInfo { surface: Some(surface.clone()), ..CreateInfo::default() });
            if !holds {
                context.context_canvas_for_tests().hold_nothing();
            }
            draw_scene(&mut context, seed, &runs);
            context.dispose();
            pixels(&mut surface)
        });
        assert_eq!(difference(&held, &at_once), None, "scene {seed}");
        for (operations, holds) in operations.iter_mut().zip([true, false]) {
            *operations += record(seed, &runs, 1, holds)[0].approximate_op_count();
        }
    }
    set_coverage_clips_on_raster(previous);
    assert!(operations[0] < operations[1], "{operations:?} operations held and at once");
}

#[test]
fn a_recorded_frame_with_merged_text_gives_the_pixels_of_its_draws_one_by_one() {
    let runs = runs();
    let mut operations = [0, 0];
    for seed in 1..=300 {
        let play = |pictures: &[sk::Picture]| {
            let mut surface = surface();
            for (picture, (top, bottom)) in pictures.iter().zip(BANDS) {
                let canvas = surface.canvas();
                canvas.save();
                if pictures.len() > 1 {
                    canvas.clip_irect(sk::IRect::new(0, top, WIDTH, bottom), None);
                }
                canvas.draw_picture(picture, None, None);
                canvas.restore();
            }
            pixels(&mut surface)
        };
        let reference = record(seed, &runs, 1, false);
        let one = record(seed, &runs, 1, true);
        let expected = play(&reference);
        assert_eq!(difference(&play(&one), &expected), None, "scene {seed}");
        assert_eq!(difference(&play(&record(seed, &runs, 3, true)), &expected), None, "scene {seed} in bands");
        operations[0] += reference[0].approximate_op_count();
        operations[1] += one[0].approximate_op_count();
    }
    // The scenes do hold back and merge: random ones, whose shapes seldom lie inside each other.
    assert!(operations[1] * 4 < operations[0] * 3, "{operations:?} operations at once and held");
}

/// The pixels a run may touch hold every pixel its masks do.
#[test]
fn the_masks_of_glyphs_stay_within_their_ink() {
    let manager = sk::FontMgr::new();
    let mut typefaces: Vec<sk::Typeface> =
        manager.legacy_make_typeface(None, sk::FontStyle::normal()).into_iter().collect();
    for family in
        ["Helvetica", "Times New Roman", "Arial", "Menlo", "Courier New", "Segoe UI", "DejaVu Sans", "Georgia"]
    {
        typefaces.extend(manager.match_family_style(family, sk::FontStyle::normal()));
        typefaces.extend(manager.match_family_style(family, sk::FontStyle::bold_italic()));
    }
    let mut numbers = Numbers::new(7);
    for typeface in &typefaces {
        for size in [2.0, 3.0, 5.5, 9.0, 12.0, 13.0, 17.0, 24.0, 33.0, 48.0, 70.0] {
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
