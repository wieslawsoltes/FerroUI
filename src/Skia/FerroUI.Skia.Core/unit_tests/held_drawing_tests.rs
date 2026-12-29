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
use crate::drawing_context_impl::{set_coverage_clips_on_raster, CanvasSource, CreateInfo, FrameEnd, RecordedLeases};
use crate::gpu::ISkiaGpu;
use crate::glyph_run_impl::{blob_draws, DrawnTexts, Place};
use crate::held_clips::DeviceTransform;
use crate::native_lease_tests::MockGpu;
use super::held_scenes::{draw_scene, runs, Numbers};
use crate::{DrawingContextImpl, GlyphRunImpl, PictureRenderTarget};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::text_formatting::GlyphInfo;
use ferroui_base::media::{BaselinePixelAlignment, BoxShadows, Color, TextHintingMode, TextOptions, TextRenderingMode};
use ferroui_base::platform::IDrawingContextImpl;
use ferroui_base::{Matrix, Point, Rect, RoundedRect, Vector};
use skia_safe as sk;
use std::cell::{Cell, RefCell};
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
fn clips_and_text_that_wait_on_a_surface_give_the_pixels_of_those_drawn_at_once() {
    let runs = runs();
    let mut same = 0;
    for seed in 1..=300 {
        let mut drawn = [true, false].map(|holds| {
            let surface = surface();
            let mut context = context(CreateInfo { surface: Some(surface.clone()), ..CreateInfo::default() });
            let canvas = context.context_canvas_for_tests();
            if holds {
                canvas.hold_clips();
                canvas.merge_text();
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

/// The typefaces of the machine that the scalers draw in different ways, and the ones of the scenes the frames are
/// counted with.
fn typefaces() -> Vec<sk::Typeface> {
    let manager = sk::FontMgr::new();
    let mut typefaces: Vec<sk::Typeface> =
        manager.legacy_make_typeface(None, sk::FontStyle::normal()).into_iter().collect();
    typefaces.extend([ROBOTO, ROBOTO_BOLD].map(from_file));
    for family in [
        ".AppleSystemUIFont",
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
    typefaces
}

const ROBOTO: &[u8] = include_bytes!("../../../FerroUI.Themes.Material/Assets/Roboto-Regular.ttf");
const ROBOTO_BOLD: &[u8] = include_bytes!("../../../FerroUI.Themes.Material/Assets/Roboto-Bold.ttf");

fn from_file(bytes: &[u8]) -> sk::Typeface {
    sk::FontMgr::new().new_from_data(sk::Data::new_copy(bytes), None).expect("the font loads")
}

/// The glyphs of `text` with the widths of the font.
fn glyphs_of(font: &sk::Font, text: &str) -> Vec<GlyphInfo> {
    let mut glyphs = vec![0u16; text.chars().count()];
    font.str_to_glyphs(text, &mut glyphs);
    let mut widths = vec![0f32; glyphs.len()];
    font.get_widths(&glyphs, &mut widths);
    let glyphs = glyphs.iter().zip(widths).enumerate();
    glyphs.map(|(cluster, (glyph, width))| GlyphInfo::new(*glyph, cluster as i32, f64::from(width))).collect()
}

/// Draws a run at a place of a surface that is large enough for it. Returns by how many pixels it reaches further
/// than it may to the left, above, to the right and below, when it does.
fn pixels_outside(font: &sk::Font, glyphs: &[GlyphInfo], options: TextOptions, fraction: [f64; 2]) -> Option<String> {
    let size = font.size();
    let origin = Point::new(0.0, 0.0);
    let run = GlyphRunImpl::from_font(font, f64::from(size), glyphs, origin);
    let margin = f64::from(size).mul_add(1.5, 8.0).ceil();
    let width: f64 = glyphs.iter().map(|glyph| glyph.glyph_advance).sum();
    let extent = ((width + 2.0 * margin).ceil() as i32, (2.0 * margin) as i32);
    let device =
        DeviceTransform::new(Matrix::create_translation(margin + fraction[0], (1.2 * margin).floor() + fraction[1]));
    let within = text_pixels(&run, options, origin, &device, device.scale_and_offset()).expect("the pixels are known");

    // Text for subpixels is only drawn so where their order is known.
    let props = sk::SurfaceProps::new(sk::SurfacePropsFlags::empty(), sk::PixelGeometry::RGBH);
    let mut surface = sk::surfaces::raster(&sk::ImageInfo::new_n32_premul(extent, None), None, Some(&props))
        .expect("a raster surface");
    let canvas = surface.canvas();
    canvas.clear(sk::Color::WHITE);
    canvas.set_matrix(&device.matrix());
    run.draw(canvas, options, Default::default(), origin, &sk::Paint::default());
    let pixels = pixels(&mut surface);
    let row = extent.0 as usize * 4;
    let mut outside = [0; 4];
    for (y, line) in pixels.chunks_exact(row).enumerate() {
        // Most lines are untouched.
        if line.iter().all(|byte| *byte == 255) {
            continue;
        }
        for (x, pixel) in line.chunks_exact(4).enumerate() {
            if *pixel != [255; 4] {
                let (x, y) = (x as i32, y as i32);
                let beyond = [within.left - x, within.top - y, x + 1 - within.right, y + 1 - within.bottom];
                outside = std::array::from_fn(|side| outside[side].max(beyond[side]));
            }
        }
    }
    (outside != [0; 4]).then(|| {
        let TextOptions { text_rendering_mode: mode, text_hinting_mode: hinting, .. } = options;
        let (family, glyphs) = (font.typeface().family_name(), run.glyph_indices());
        format!("{family} {glyphs:?} at {size} {mode:?} {hinting:?} {fraction:?}: {outside:?}")
    })
}

/// Asserts that no run reached further than it may, and says all that did.
#[track_caller]
fn assert_none_outside(outside: &[String]) {
    let first = outside.iter().take(60).map(String::as_str).collect::<Vec<_>>().join("\n");
    assert!(outside.is_empty(), "{} runs reach outside of their pixels:\n{first}", outside.len());
}

/// The options that change what the scaler draws, or where Skia puts it.
fn text_options() -> impl Iterator<Item = TextOptions> {
    [TextHintingMode::Unspecified, TextHintingMode::None].into_iter().flat_map(|text_hinting_mode| {
        [
            (TextRenderingMode::Antialias, BaselinePixelAlignment::Unspecified),
            (TextRenderingMode::Antialias, BaselinePixelAlignment::Unaligned),
            (TextRenderingMode::SubpixelAntialias, BaselinePixelAlignment::Unspecified),
            (TextRenderingMode::Alias, BaselinePixelAlignment::Unspecified),
        ]
        .map(|(text_rendering_mode, baseline_pixel_alignment)| TextOptions {
            text_rendering_mode,
            text_hinting_mode,
            baseline_pixel_alignment,
        })
    })
}

const SIZES: [f32; 24] = [
    2.0, 2.4, 3.0, 3.9, 4.5, 5.5, 6.5, 7.0, 7.5, 8.0, 8.7, 9.0, 10.0, 12.0, 13.0, 14.0, 15.0, 17.0, 18.0, 20.0, 24.0,
    33.0, 48.0, 70.0,
];

/// The pixels a glyph may touch hold every pixel its mask does.
#[test]
fn the_masks_of_glyphs_stay_within_their_ink() {
    let mut numbers = Numbers::new(7);
    let mut outside = Vec::new();
    for typeface in typefaces() {
        for size in SIZES {
            let font = sk::Font::from_typeface(typeface.clone(), size);
            for glyph in glyphs_of(&font, "AgWjy0Q38|_fTCvwpt2%") {
                for options in text_options() {
                    let fraction = [numbers.length(1), numbers.length(1)];
                    outside.extend(pixels_outside(&font, &[glyph], options, fraction));
                }
            }
        }
    }
    assert_none_outside(&outside);
}

/// The programs of the fonts move the edges as they like, so the scaler is asked for the masks. It is asked for those
/// of upright text that is as wide as it is high.
#[cfg(not(target_vendor = "apple"))]
#[test]
fn the_masks_of_hinted_text_are_only_known_where_the_scaler_is_asked() {
    let font = sk::Font::from_typeface(from_file(ROBOTO), 20.0);
    let glyphs = glyphs_of(&font, "Hinted");
    let run = GlyphRunImpl::from_font(&font, 20.0, &glyphs, Point::new(0.0, 0.0));
    let pixels = |transform: Matrix, text_hinting_mode: TextHintingMode| {
        let device = DeviceTransform::new(transform);
        let options =
            TextOptions { text_rendering_mode: TextRenderingMode::Antialias, text_hinting_mode, ..Default::default() };
        text_pixels(&run, options, Point::new(0.0, 0.0), &device, device.scale_and_offset())
    };
    let turned = Matrix::new(0.0, 1.0, -1.0, 0.0, 50.0, 50.0);
    for (transform, is_known) in [
        (Matrix::create_translation(50.0, 50.0), true),
        (Matrix::create_scale(1.5, 1.5), true),
        (Matrix::create_scale(10.0, 10.0), true),
        (Matrix::create_scale(1.5, 1.0), false),
        (Matrix::create_scale(-1.0, 1.0), false),
        (turned, false),
        (Matrix::create_rotation(0.3), true),
    ] {
        let hinted = pixels(transform, TextHintingMode::Strong);
        assert_eq!(is_known, hinted.is_some(), "{transform:?}");
        #[cfg(not(windows))]
        assert!(pixels(transform, TextHintingMode::None).is_some(), "{transform:?}");
    }
}

/// Skia moves each glyph of a run along the baseline to a place of its own, and the pixels of the run hold them all.
#[test]
fn the_masks_of_a_run_stay_within_its_ink() {
    let mut numbers = Numbers::new(11);
    let mut outside = Vec::new();
    for typeface in typefaces() {
        for size in SIZES {
            let font = sk::Font::from_typeface(typeface.clone(), size);
            for text in ["jfA", "0f", "fjj|", "W_"] {
                let mut glyphs = glyphs_of(&font, text);
                for glyph in &mut glyphs {
                    // Next to each other, or nearly on one place: then the second may be the one that reaches furthest.
                    glyph.glyph_advance = [glyph.glyph_advance, 0.06, 0.13][numbers.below(3) as usize];
                }
                for options in text_options() {
                    let fraction = f64::from(numbers.below(64)) / 64.0;
                    outside.extend(pixels_outside(&font, &glyphs, options, [fraction, 0.0]));
                }
            }
        }
    }
    assert_none_outside(&outside);
}

/// Whether the masks of `glyphs` are in a box at 200 percent, as the scaler of the system tells it: whole pixels around each glyph, which Skia moves
/// to a quarter of a pixel along the baseline.
fn are_masks_within(area: Rect, font: &sk::Font, glyphs: &[GlyphInfo]) -> bool {
    let ids: Vec<u16> = glyphs.iter().map(|glyph| glyph.glyph_index).collect();
    let mut masks = vec![sk::Rect::default(); ids.len()];
    font.with_size(2.0 * font.size()).expect("a size").get_bounds(&ids, &mut masks, None);
    let baseline = f64::from((-2.0 * font.metrics().1.ascent + 0.5).floor());
    let mut position = 0.0;
    glyphs.iter().zip(masks).all(|(glyph, mask)| {
        let x = ((2.0 * position + 0.125) * 4.0_f64).floor() / 4.0;
        position += glyph.glyph_advance;
        x + f64::from(mask.left) >= 0.0
            && x + f64::from(mask.right) <= 2.0 * area.width
            && baseline + f64::from(mask.top) >= 0.0
            && baseline + f64::from(mask.bottom) <= 2.0 * area.height
    })
}

/// The numbers of a list of tiles.
struct Numbered {
    all: usize,
    /// How many are in their boxes, as the scaler of the system tells it.
    in_box: usize,
    /// Those that do not wait for the others.
    alone: Vec<String>,
}

/// Draws a list of tiles of `width` by `height` points on a display at 200 percent. Each clips to its rounded shape,
/// and its two numbers of 2 to 9 pixels to the em to the boxes the layout gives them, which fit them.
fn draw_tiles(context: &mut DrawingContextImpl, [width, height]: [f64; 2]) -> Numbered {
    let columns = (f64::from(WIDTH) / 2.0 / (width + 1.0)) as usize;
    let rows = (f64::from(HEIGHT) / 2.0 / (height + 1.0)) as usize;
    let typeface = from_file(ROBOTO);
    let ink = ImmutableSolidColorBrush::new(Color::from_uint32(0xff_10_10_10));
    let fill = ImmutableSolidColorBrush::new(Color::from_uint32(0xff_e0_e8_f0));
    // The layout rounds a length up to a whole pixel of the display.
    let to_pixels = |length: f64| (length * 2.0).ceil() / 2.0;
    // The hinting of the scalers of other systems moves the edges of a glyph, and needs more room.
    let hinting =
        if cfg!(target_vendor = "apple") { TextHintingMode::Unspecified } else { TextHintingMode::None };
    let mut numbers = Numbered { all: 2 * columns * rows, in_box: 0, alone: Vec::new() };
    context.push_text_options(TextOptions { text_hinting_mode: hinting, ..Default::default() });
    for index in 0..columns * rows {
        let place = [(index % columns) as f64 * (width + 1.0), (index / columns) as f64 * (height + 1.0)];
        let at = |x: f64, y: f64| {
            Matrix::create_translation(place[0] + x, place[1] + y) * Matrix::create_scale(2.0, 2.0)
        };
        context.set_transform(at(0.0, 0.0));
        let bounds = RoundedRect::from_radius(Rect::new(0.0, 0.0, width, height), 1.0);
        context.push_clip_rounded(bounds);
        context.draw_rectangle(Some(&fill), None, bounds, &BoxShadows::default());
        let padding = to_pixels(0.06 * height);
        let mut top = padding;
        let sizes = [0.30 * height, 0.26 * height];
        for (text, size) in [format!("{:05}", index * 131), format!("{:03}", index * 7)].iter().zip(sizes) {
            let mut font = sk::Font::from_typeface(typeface.clone(), size as f32);
            // The widths and the metrics of a text do not depend on the pixels.
            font.set_subpixel(true).set_hinting(sk::FontHinting::None).set_linear_metrics(true);
            let glyphs = glyphs_of(&font, text);
            let width: f64 = glyphs.iter().map(|glyph| glyph.glyph_advance).sum();
            let (_, metrics) = font.metrics();
            let line = f64::from(metrics.descent - metrics.ascent);
            context.set_transform(at(padding, top));
            let area = Rect::new(0.0, 0.0, to_pixels(width), to_pixels(line));
            context.push_clip(area);
            let in_box = are_masks_within(area, &font, &glyphs);
            numbers.in_box += usize::from(in_box);
            let waiting = context.context_canvas_for_tests().waiting_texts();
            let run = GlyphRunImpl::from_font(&font, size, &glyphs, Point::new(0.0, f64::from(-metrics.ascent)));
            context.draw_glyph_run(Some(&ink), &run);
            if context.context_canvas_for_tests().waiting_texts() <= waiting {
                numbers.alone.push(format!("{text} of {size}, in its box: {in_box}"));
            }
            context.pop_clip();
            top += area.height;
        }
        context.set_transform(at(0.0, 0.0));
        context.pop_clip();
    }
    context.pop_text_options();
    numbers
}

/// None of the clips of small numbers in boxes that fit them changes a pixel, so the numbers wait for each other and
/// are drawn together, in a frame that is recorded in bands and in one that is drawn directly. They only do while the
/// room that is taken around the ink of a text is not more than its masks need: with a pixel too much no text of an
/// application is inside its box, and each is drawn alone with a clip.
///
/// The scaler of Windows is asked for the masks, without hinting as well (`tells_of_masks`), and tells whole pixels. A number whose last glyph is
/// moved by a quarter of a pixel may then reach over its box; all that are in their boxes by what the scaler tells are to be drawn together.
#[test]
fn the_numbers_of_a_list_of_tiles_are_drawn_together() {
    for tile in [[7.5, 7.5], [5.0, 4.0], [20.5, 14.5]] {
        let mut drawn = Vec::new();
        record_with(3, true, |context| {
            let texts = draw_tiles(context, tile);
            drawn.push((texts, context.context_canvas_for_tests().waiting_texts()));
        });
        let mut context = context(CreateInfo { surface: Some(surface()), ..CreateInfo::default() });
        context.context_canvas_for_tests().hold_clips();
        context.context_canvas_for_tests().merge_text();
        let texts = draw_tiles(&mut context, tile);
        drawn.push((texts, context.context_canvas_for_tests().waiting_texts()));
        context.dispose();
        for (Numbered { all, in_box, alone }, joined) in drawn {
            let texts = if cfg!(windows) { in_box } else { all };
            assert!(texts * 2 > all, "{texts} of {all} texts of tiles of {tile:?} are in their boxes");
            assert!(joined * 10 >= texts * 9, "{joined} of {texts} texts of tiles of {tile:?} are drawn together, not {alone:?}");
        }
    }
}

/// A long text that stays where it is costs less by itself, from half the length on where the frame is not recorded.
#[test]
fn only_short_texts_wait_for_each_other() {
    let font = sk::Font::from_typeface(from_file(ROBOTO), 6.0);
    let ink = ImmutableSolidColorBrush::new(Color::from_uint32(0xff_20_40_60));
    let waiting = |context: &mut DrawingContextImpl| {
        // Each below the one before, so that none is drawn for another one.
        [(24, 10.0), (25, 20.0), (48, 30.0), (49, 40.0)].map(|(letters, line)| {
            let before = context.context_canvas_for_tests().waiting_texts();
            let glyphs = glyphs_of(&font, &"i".repeat(letters));
            let run = GlyphRunImpl::from_font(&font, 6.0, &glyphs, Point::new(4.0, line));
            context.draw_glyph_run(Some(&ink), &run);
            context.context_canvas_for_tests().waiting_texts() > before
        })
    };
    let mut context = context(CreateInfo { surface: Some(surface()), ..CreateInfo::default() });
    context.context_canvas_for_tests().hold_clips();
    context.context_canvas_for_tests().merge_text();
    assert_eq!(waiting(&mut context), [true, false, false, false]);
    context.dispose();
    let mut recorded = [false; 4];
    record_with(3, true, |context| recorded = waiting(context));
    assert_eq!(recorded, [true, true, true, false]);
}

/// The text of a frame waits on a surface that is read when the frame has ended, and not on the render target of an
/// application, which can be read in between.
#[test]
fn text_waits_where_nothing_reads_the_surface_before_the_end() {
    let frame = |flush_gpu| FrameEnd::Surface { version: Rc::new(Cell::new(1)), drawn: None, flush_gpu };
    assert!(frame(None).shows_the_surface());
    assert!(!frame(Some(Rc::new(MockGpu) as Rc<dyn ISkiaGpu>)).shows_the_surface());
}

/// Draws 100 frames with a text, in each at the places `places` gives for it, and compares the pixels with those of the
/// text blob. Returns how many blobs were drawn, and how many entries Skia makes for them.
fn frames_of_a_text(places: impl Fn(u32) -> Vec<Matrix>) -> (usize, usize) {
    let font = sk::Font::from_typeface(from_file(ROBOTO), 14.0);
    let glyphs = glyphs_of(&font, "Text 42");
    let origin = Point::new(3.0, 12.0);
    let new_run = || GlyphRunImpl::from_font(&font, 14.0, &glyphs, origin);
    let (run, expected) = (new_run(), new_run());
    let ink = ImmutableSolidColorBrush::new(Color::from_uint32(0xff_20_40_60));
    let options = |matrix: &Matrix| {
        let linear = DeviceTransform::new(*matrix).linear();
        let options = TextOptions { text_rendering_mode: TextRenderingMode::Antialias, ..TextOptions::default() };
        options.for_device_transform(linear[0], linear[1], linear[2], linear[3])
    };
    blob_draws::of(|| {
        for frame in 0..100 {
            let (mut drawn, mut blobs) = (surface(), surface());
            let mut context = context(CreateInfo { surface: Some(drawn.clone()), ..CreateInfo::default() });
            context.context_canvas_for_tests().hold_clips();
            for matrix in places(frame) {
                context.set_transform(matrix);
                context.draw_glyph_run(Some(&ink), &run);

                let blob = expected.get_text_blob(options(&matrix), Default::default()).expect("the text has glyphs");
                let mut paint = sk::Paint::default();
                paint.set_color(0xff_20_40_60).set_anti_alias(true);
                blobs.canvas().set_matrix(&DeviceTransform::new(matrix).matrix());
                blobs.canvas().draw_text_blob(blob, (origin.x as f32, origin.y as f32), &paint);
            }
            context.dispose();
            assert_same(&pixels(&mut drawn), &pixels(&mut blobs), &format!("frame {frame}"));
        }
    })
}

/// Skia keeps an entry for each place a text blob was drawn at. A text that turns or moves by parts of a pixel leaves
/// none, and one that is still, or scrolls by whole pixels, is found from its second frame on.
#[test]
fn a_text_that_moves_leaves_nothing_in_the_cache_of_texts() {
    let turned = |frame: u32| {
        Matrix::create_rotation(0.01 + f64::from(frame) * 0.007) * Matrix::create_translation(100.0, 60.0)
    };
    let at = Matrix::create_translation;
    assert_eq!(frames_of_a_text(|frame| vec![turned(frame)]), (0, 0), "a text that turns");
    assert_eq!(
        frames_of_a_text(|frame| vec![at(10.0 + f64::from(frame) * 0.37, 50.25)]),
        (0, 0),
        "a text that moves by parts of a pixel"
    );
    assert_eq!(frames_of_a_text(|_| vec![at(10.25, 50.5)]), (99, 1), "a text that is still");
    assert_eq!(
        frames_of_a_text(|frame| vec![at(10.25, 150.5 - f64::from(frame))]),
        (99, 1),
        "a text that scrolls by whole pixels"
    );
    // Frame 50 is the first in which it is still.
    assert_eq!(frames_of_a_text(|frame| vec![turned(frame.min(50))]), (49, 1), "a text that stops");
    assert_eq!(
        frames_of_a_text(|_| vec![at(11.0, 51.5), at(10.25, 50.5), turned(3)]),
        (297, 3),
        "a text that is drawn three times in a frame"
    );
}

/// Text blocks with the same text share a run, so a frame may draw one at many places. Those that are still are found in
/// Skia's cache from their second frame on, however many there are and whatever else the run is drawn at.
#[test]
fn a_text_at_many_places_stays_in_the_cache_of_texts() {
    const PLACES: u32 = 12;
    let still = |index: u32| {
        let index = f64::from(index);
        Matrix::create_translation(5.0 + index * 10.0 + index / 16.0, 20.0 + index * 5.0 + index / 32.0)
    };
    let turned = |frame: u32, index: u32| {
        Matrix::create_rotation(0.01 + f64::from(frame * PLACES + index) * 0.0007)
            * Matrix::create_translation(60.0 + f64::from(index), 60.0)
    };
    assert_eq!(frames_of_a_text(|_| (0..PLACES).map(still).collect()), (99 * 12, 12), "twelve that are still");
    // `DrawnTexts` knows a text by 16 bits, and the run lies at another address each time: about one of 100 starts has a text among the 1,200
    // that turn which is taken for one that was drawn. It is one more blob and one more entry.
    let is_met = |(blobs, entries): (usize, usize), (found, places): (usize, usize), what: &str| {
        let by_chance = blobs.checked_sub(found).expect(what);
        assert!(by_chance <= 2 && entries == places + by_chance, "{what}: {blobs} blobs and {entries} entries");
    };
    is_met(frames_of_a_text(|frame| (0..PLACES).map(|index| turned(frame, index)).collect()), (0, 0), "twelve that turn");
    is_met(
        frames_of_a_text(|frame| (0..PLACES).flat_map(|index| [turned(frame, index), still(index)]).collect()),
        (99 * 12, 12),
        "twelve that are still beside twelve that turn",
    );
    // Each of the two halves is drawn in 50 of the 100 frames.
    assert_eq!(
        frames_of_a_text(|frame| (0..PLACES / 2).map(|index| still(index * 2 + frame % 2)).collect()),
        (49 * 12, 12),
        "frames that draw a part of the window"
    );
}

/// As many texts as Skia's cache has room for are known in each frame after the first, beside others that move.
#[test]
fn the_memory_of_drawn_texts_holds_those_of_the_cache() {
    const STILL: usize = 8000;
    const MOVING: usize = 588;
    let mut drawn = DrawnTexts::default();
    // Runs are as far apart as the allocator puts them, and are only told from each other here.
    let run = |index: usize| std::ptr::without_provenance::<GlyphRunImpl>(0x1_0000_0000 + index * 0x180);
    let upright = Place::new([1.0, 0.0, 0.0, 1.0], [0.25, 0.5]);
    for frame in 0..30 {
        let known = (0..STILL).filter(|&index| drawn.note(run(index), upright)).count();
        assert_eq!(known, if frame == 0 { 0 } else { STILL }, "still texts of frame {frame}");
        let angle = 0.01 + frame as f32 * 0.01;
        let turned = Place::new([angle.cos(), angle.sin(), -angle.sin(), angle.cos()], [0.25, 0.5]);
        let known = (0..MOVING).filter(|&index| drawn.note(run(STILL + index), turned)).count();
        assert!(known <= 2, "{known} texts that turned are taken for still ones in frame {frame}");
    }
}

/// Skia keeps a text that is drawn from paths or distance fields once for all places: it goes on finding it.
#[test]
fn only_a_text_of_masks_has_places() {
    let origin = Point::new(3.0, 12.0);
    let place = |matrix: Matrix, size| DeviceTransform::new(matrix).place_of_text(size, origin);
    let turned = |angle: f64| Matrix::create_rotation(angle) * Matrix::create_scale(2.0, 2.0);
    assert!(place(turned(0.1), 14.0).is_some());
    assert_ne!(place(turned(0.1), 14.0), place(turned(0.2), 14.0));
    assert_eq!(place(turned(0.1), 100.0), None);
    let perspective = Matrix::new_3x3(1.0, 0.0, 0.001, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0);
    assert_eq!(place(perspective, 14.0), None);
}
