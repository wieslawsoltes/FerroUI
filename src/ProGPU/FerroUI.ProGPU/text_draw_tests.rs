//! Text on the device: glyph runs drawn from the glyph atlas of the engine, checked in the
//! read-back pixels and in what the engine says it uploaded.

use crate::geometry::ProGpuGeometry;
use crate::outline_log;
use crate::{ProGpuDevice, ProGpuDrawingContext, ProGpuEngine, ProGpuFontManager, ProGpuGlyphRun, ProGpuTextShaper, SceneBuilder, TargetFormat};
use ferroui_base::media::immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutableSolidColorBrush};
use ferroui_base::media::text_formatting::{GlyphInfo, TextShaperOptions};
use ferroui_base::media::{BoxShadows, Color, FontSimulations, GlyphTypeface, GradientSpreadMethod, RenderOptions, TextHintingMode, TextOptions, TextRenderingMode};
use ferroui_base::platform::{IDrawingContextImpl, IFontManagerImpl, ITextShaperImpl};
use ferroui_base::utilities::ReadOnlyMemory;
use ferroui_base::{FerroLocator, Matrix, Point, Rect, RelativePoint, RelativeUnit, RoundedRect};
use progpu_native_sys::progpu::progpu_native_scene_frame_metrics;
use std::rc::Rc;
use std::sync::Arc;

const INTER: &[u8] = include_bytes!("../../Skia/FerroUI.Skia/test_assets/assets/Inter-Regular.ttf");

const WIDTH: u32 = 160;
const HEIGHT: u32 = 64;

fn engine() -> Option<ProGpuEngine> {
    match ProGpuDevice::new().and_then(|device| ProGpuEngine::new(&Rc::new(device), TargetFormat::Rgba8)) {
        Ok(engine) => Some(engine),
        Err(error) => {
            crate::skip_or_fail_gpu_test(&error);
            None
        }
    }
}

/// A frame of the tests: the read-back RGBA8 pixels and what the engine says of the frame.
struct Frame {
    pixels: Vec<u8>,
    metrics: progpu_native_scene_frame_metrics,
}

impl Frame {
    fn rgba(&self, x: u32, y: u32) -> [u8; 4] {
        let index = ((y * WIDTH + x) * 4) as usize;
        [self.pixels[index], self.pixels[index + 1], self.pixels[index + 2], self.pixels[index + 3]]
    }

    /// How dark a pixel of black text on white is: 0 for white, 255 for black.
    fn ink(&self, x: u32, y: u32) -> u32 {
        255 - u32::from(self.rgba(x, y)[1])
    }

    /// The ink of a box of pixels.
    fn ink_in(&self, x: std::ops::Range<u32>, y: std::ops::Range<u32>) -> u64 {
        y.flat_map(|row| x.clone().map(move |column| (column, row))).map(|(column, row)| u64::from(self.ink(column, row))).sum()
    }

    /// The horizontal middle of the ink of a box of pixels.
    fn ink_middle(&self, x: std::ops::Range<u32>, y: std::ops::Range<u32>) -> f64 {
        let mut weight = 0.0;
        let mut moment = 0.0;
        for row in y {
            for column in x.clone() {
                let ink = f64::from(self.ink(column, row));
                weight += ink;
                moment += ink * (f64::from(column) + 0.5);
            }
        }
        moment / weight
    }
}

/// Draws with `draw` on a white target of `scene` and renders it with `engine`.
fn render_scene(engine: &ProGpuEngine, scene: SceneBuilder, draw: impl FnOnce(&mut ProGpuDrawingContext)) -> (Frame, SceneBuilder) {
    let mut context = ProGpuDrawingContext::new(scene, None);
    context.clear(Color::from_rgb(255, 255, 255));
    draw(&mut context);
    let (mut scene, error) = context.finish();
    assert!(error.is_none(), "recording: {error:?}");
    (present(engine, &mut scene), scene)
}

/// Renders the recorded `scene` with `engine`.
fn present(engine: &ProGpuEngine, scene: &mut SceneBuilder) -> Frame {
    let stream = scene.build().expect("the stream of the scene").to_vec();
    engine.update_scene(&stream).expect("the scene");
    let device = engine.device();
    let (texture, view) = device.create_target(WIDTH, HEIGHT);
    let metrics = engine.render_scene(scene.scene_id(), scene.generation(), view, WIDTH, HEIGHT, false).expect("the frame");
    let pixels = device.read_rgba8(texture, WIDTH, HEIGHT);
    // SAFETY: the target made above on this device, not used after.
    unsafe { device.release_texture(texture, view) };
    Frame { pixels, metrics }
}

fn render(engine: &ProGpuEngine, draw: impl FnOnce(&mut ProGpuDrawingContext)) -> Frame {
    render_scene(engine, SceneBuilder::new(), draw).0
}

fn glyph_typeface(simulations: FontSimulations) -> Rc<GlyphTypeface> {
    let typeface = ProGpuFontManager::new().try_create_glyph_typeface_from_stream(&mut &INTER[..], simulations).expect("the font is read");
    GlyphTypeface::new(typeface, simulations).expect("the tables of the font are read")
}

/// The run of `text` in Inter at `size`, from `origin`, shaped by the engine.
fn run_with(text: &str, size: f64, origin: Point, simulations: FontSimulations) -> ProGpuGlyphRun {
    let scope = FerroLocator::enter_scope();
    let shaper: Rc<dyn ITextShaperImpl> = Rc::new(ProGpuTextShaper::new());
    FerroLocator::current_mutable().bind::<dyn ITextShaperImpl>().to_constant(shaper.clone());
    let glyph_typeface = glyph_typeface(simulations);
    let units: Vec<u16> = text.encode_utf16().collect();
    let options = TextShaperOptions::with_all(glyph_typeface.clone(), size, 0, None, 0.0, 0.0, None);
    let glyphs: Vec<GlyphInfo> = shaper.shape_text(&ReadOnlyMemory::from_vec(units), &options).glyph_infos().to_vec();
    assert!(!glyphs.is_empty(), "{text:?} has glyphs");
    let run = ProGpuGlyphRun::new(&glyph_typeface, size, &glyphs, origin);
    glyph_typeface.dispose();
    scope.dispose();
    run
}

fn run(text: &str, size: f64, origin: Point) -> ProGpuGlyphRun {
    run_with(text, size, origin, FontSimulations::None)
}

fn black() -> ImmutableSolidColorBrush {
    ImmutableSolidColorBrush::new(Color::from_rgb(0, 0, 0))
}

#[test]
fn text_covers_its_outlines_with_the_weight_of_the_platform() {
    let Some(engine) = engine() else { return };
    let black = black();
    let text = run("Hxg", 40.0, Point::new(8.0, 44.0));
    let atlas = render(&engine, |context| context.draw_glyph_run(Some(&black), &text));
    let geometry = ProGpuGeometry::new(text.outline_path().expect("the outlines of the run"));
    let path = render(&engine, |context| context.draw_geometry(Some(&black), None, geometry.as_ref()));

    let (atlas_ink, path_ink) = (atlas.ink_in(0..WIDTH, 0..HEIGHT), path.ink_in(0..WIDTH, 0..HEIGHT));
    assert!(atlas_ink > 100_000, "the text is drawn: {atlas_ink}");
    let ratio = atlas_ink as f64 / path_ink as f64;
    if cfg!(target_os = "macos") {
        // On macOS, edges expand to match CoreText font smoothing: more ink than plain outlines,
        // and not a bold.
        assert!((1.04..1.25).contains(&ratio), "the ink of the text over the ink of its outlines: {atlas_ink} against {path_ink}");
    } else {
        // On browser, Linux, Windows, and Android, calibrated text preserves true font outlines
        // without CoreText dilation (matching FreeType/DirectWrite/Chrome DOM within 5%).
        assert!((0.95..1.05).contains(&ratio), "the ink of the text over the ink of its outlines: {atlas_ink} against {path_ink}");
    }
    // The text covers its outlines: no pixel has clearly less ink than the fill, and only
    // edges differ. An edge that faces down is where the fill has it; the fill is sampled on
    // a grid of four and the text on a grid of eight, which reads the same edge up to an
    // eighth of a pixel apart, and the coverage transfer bends it by a fortieth more.
    let pixels = || (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y)));
    let lighter: Vec<_> = pixels().filter(|&(x, y)| atlas.ink(x, y) + 40 < path.ink(x, y)).map(|(x, y)| (x, y, atlas.ink(x, y), path.ink(x, y))).collect();
    assert!(lighter.is_empty(), "pixels of the text are lighter than the fill of its outlines: {lighter:?}");
    // The most an edge moves is upwards, not half a pixel at this size.
    let different = pixels().filter(|&(x, y)| atlas.ink(x, y).abs_diff(path.ink(x, y)) > 160).count();
    assert!(different < 8, "{different} pixels of the text are far from the fill of its outlines");
    assert_eq!([255, 255, 255, 255], atlas.rgba(2, 2), "outside the text");
    assert!(atlas.metrics.draw_call_count >= 1, "the run is a draw of the frame");
}

#[test]
fn glyphs_keep_the_quarter_pixel_of_their_place() {
    let Some(engine) = engine() else { return };
    let black = black();
    // Where the left edge of the stem of the l is on a row: the first pixel of full ink, less
    // the ink left of it.
    let left_edge = |frame: &Frame| {
        let full = (0..WIDTH).find(|&x| frame.ink(x, 30) == 255).expect("a stem of full ink");
        f64::from(full) - frame.ink_in(0..full, 30..31) as f64 / 255.0
    };
    let mut edges = Vec::new();
    let mut frames = Vec::new();
    for quarter in 0..5 {
        let text = run("l", 32.0, Point::new(20.0 + f64::from(quarter) * 0.25, 44.0));
        let frame = render(&engine, |context| context.draw_glyph_run(Some(&black), &text));
        edges.push(left_edge(&frame));
        frames.push(frame);
    }
    for (quarter, pair) in edges.windows(2).enumerate() {
        let step = pair[1] - pair[0];
        // The coverage transfer bends the ink of a partly covered pixel by up to a fortieth.
        assert!((0.22..0.28).contains(&step), "a quarter of a pixel moves the ink a quarter of a pixel: step {quarter} is {step} ({edges:?})");
    }
    // A whole pixel on: the same raster, one pixel right.
    for y in 0..HEIGHT {
        for x in 0..WIDTH - 1 {
            assert_eq!(frames[0].rgba(x, y), frames[4].rgba(x + 1, y), "pixel {x},{y}");
        }
    }

    // The baseline is on a whole pixel: a part of a pixel down does not blur the text.
    let above = run("l", 32.0, Point::new(20.0, 44.0));
    let below = run("l", 32.0, Point::new(20.0, 44.3));
    let frame_above = render(&engine, |context| context.draw_glyph_run(Some(&black), &above));
    let frame_below = render(&engine, |context| context.draw_glyph_run(Some(&black), &below));
    assert_eq!(frame_above.pixels, frame_below.pixels);
}

#[test]
fn aliased_text_has_no_grey() {
    let Some(engine) = engine() else { return };
    let black = black();
    let text = run("Rag", 24.0, Point::new(8.3, 40.0));
    let grey = |frame: &Frame| frame.pixels.as_chunks::<4>().0.iter().filter(|pixel| pixel[1] != 0 && pixel[1] != 255).count();
    let smooth = render(&engine, |context| context.draw_glyph_run(Some(&black), &text));
    assert!(grey(&smooth) > 50, "antialiased text has grey edges");

    let by_text_options = render(&engine, |context| {
        context.push_text_options(TextOptions { text_rendering_mode: TextRenderingMode::Alias, ..Default::default() });
        context.draw_glyph_run(Some(&black), &text);
        context.pop_text_options();
    });
    assert_eq!(0, grey(&by_text_options));
    assert!(by_text_options.ink_in(0..WIDTH, 0..HEIGHT) > 20_000, "the aliased text is drawn");

    let by_render_options = render(&engine, |context| {
        context.push_render_options(RenderOptions { text_rendering_mode: TextRenderingMode::Alias, ..Default::default() });
        context.draw_glyph_run(Some(&black), &text);
        context.pop_render_options();
    });
    assert_eq!(by_text_options.pixels, by_render_options.pixels);

    // The text options win over the render options.
    let antialiased_again = render(&engine, |context| {
        context.push_render_options(RenderOptions { text_rendering_mode: TextRenderingMode::Alias, ..Default::default() });
        context.push_text_options(TextOptions { text_rendering_mode: TextRenderingMode::Antialias, ..Default::default() });
        context.draw_glyph_run(Some(&black), &text);
        context.pop_text_options();
        context.pop_render_options();
    });
    assert_eq!(smooth.pixels, antialiased_again.pixels);
}

#[test]
fn unhinted_text_keeps_antialiasing_without_platform_weight() {
    let Some(engine) = engine() else { return };
    let text = run("Rag", 24.0, Point::new(8.3, 40.0));
    let ink = black();
    let calibrated = render(&engine, |context| context.draw_glyph_run(Some(&ink), &text));
    let unhinted = render(&engine, |context| {
        context.push_text_options(TextOptions { text_hinting_mode: TextHintingMode::None, ..Default::default() });
        context.push_text_options(TextOptions { text_rendering_mode: TextRenderingMode::Antialias, ..Default::default() });
        context.draw_glyph_run(Some(&ink), &text);
        context.pop_text_options();
        context.pop_text_options();
    });
    assert_ne!(calibrated.pixels, unhinted.pixels);
    assert!(unhinted.pixels.as_chunks::<4>().0.iter().any(|pixel| (1..255).contains(&pixel[1])));
    let calibrated_again = render(&engine, |context| context.draw_glyph_run(Some(&ink), &text));
    assert_eq!(calibrated.pixels, calibrated_again.pixels);
}

#[test]
fn text_is_clipped_by_a_rotated_clip() {
    let Some(engine) = engine() else { return };
    let text = run("HHHHHHHH", 32.0, Point::new(4.0, 44.0));
    let black = black();
    let whole = render(&engine, |context| context.draw_glyph_run(Some(&black), &text));
    // A square turned by 45 degrees about (80, 32): a diamond that reaches 28 pixels from there.
    let clipped = render(&engine, |context| {
        context.set_transform(Matrix::create_rotation_at(std::f64::consts::FRAC_PI_4, Point::new(80.0, 32.0)));
        context.push_clip(Rect::new(60.0, 12.0, 40.0, 40.0));
        context.set_transform(Matrix::IDENTITY);
        context.draw_glyph_run(Some(&black), &text);
        context.pop_clip();
    });
    // By the distance of a pixel from the middle of the diamond, along both axes together.
    let (mut outside, mut inside, mut cut) = (0u64, 0u64, 0u64);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let distance = (f64::from(x) + 0.5 - 80.0).abs() + (f64::from(y) + 0.5 - 32.0).abs();
            if distance > 30.0 {
                outside += u64::from(clipped.ink(x, y));
                cut += u64::from(whole.ink(x, y));
            } else if distance < 26.0 {
                assert_eq!(whole.ink(x, y), clipped.ink(x, y), "the text in the diamond is as without it, at ({x}, {y})");
                inside += u64::from(clipped.ink(x, y));
            }
        }
    }
    assert_eq!(0, outside, "nothing outside the diamond");
    assert!(inside > 20_000, "the text in the diamond: {inside}");
    assert!(cut > 20_000, "the text the diamond cuts off: {cut}");
    // In the box of the diamond, past its edge: the clip is the diamond, not its bounds.
    assert!(whole.ink_in(52..58, 40..44) + whole.ink_in(102..108, 40..44) > 500, "text in the corners of the box");
    assert_eq!(0, clipped.ink_in(52..58, 40..44) + clipped.ink_in(102..108, 40..44));
}

#[test]
fn text_takes_the_clip_the_colour_and_the_opacity_of_its_brush() {
    let Some(engine) = engine() else { return };
    let text = run("HHHH", 32.0, Point::new(8.0, 44.0));
    let black = black();
    let whole = render(&engine, |context| context.draw_glyph_run(Some(&black), &text));
    let clipped = render(&engine, |context| {
        // The clip is given under a transform; the text is drawn at whole pixels under it.
        context.set_transform(Matrix::create_translation(4.0, 0.0));
        context.push_clip(Rect::new(0.0, 0.0, 40.0, f64::from(HEIGHT)));
        context.set_transform(Matrix::IDENTITY);
        context.draw_glyph_run(Some(&black), &text);
        context.pop_clip();
    });
    assert_eq!(0, clipped.ink_in(44..WIDTH, 0..HEIGHT), "nothing right of the clip");
    assert_eq!(whole.ink_in(0..44, 0..HEIGHT), clipped.ink_in(0..44, 0..HEIGHT), "the text in the clip is as without it");
    assert!(whole.ink_in(44..WIDTH, 0..HEIGHT) > 20_000);

    // The colour of the brush, and its opacity over the white of the target.
    let red = ImmutableSolidColorBrush::new(Color::from_rgb(255, 0, 0));
    let coloured = render(&engine, |context| context.draw_glyph_run(Some(&red), &text));
    let half = ImmutableSolidColorBrush::with_opacity(Color::from_rgb(0, 0, 0), 0.5);
    let faded = render(&engine, |context| context.draw_glyph_run(Some(&half), &text));
    // A pixel in the left stem of the first H.
    let stem = (0..WIDTH).find(|&x| whole.rgba(x, 30) == [0, 0, 0, 255]).expect("a stem of full ink");
    assert_eq!([255, 0, 0, 255], coloured.rgba(stem, 30));
    let grey = faded.rgba(stem, 30);
    assert!((126..=129).contains(&grey[0]) && grey[0] == grey[1] && grey[1] == grey[2], "half the ink: {grey:?}");

    // A brush that is not one colour fills the outlines of the run.
    let gradient = ImmutableLinearGradientBrush::new(
        &[ImmutableGradientStop::new(0.0, Color::from_rgb(255, 0, 0)), ImmutableGradientStop::new(1.0, Color::from_rgb(0, 0, 255))],
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0.0, 0.5, RelativeUnit::Relative)),
        Some(RelativePoint::new(1.0, 0.5, RelativeUnit::Relative)),
        None,
    );
    let shaded = render(&engine, |context| context.draw_glyph_run(Some(&gradient), &text));
    let last_stem = (0..WIDTH).rev().find(|&x| whole.rgba(x, 30) == [0, 0, 0, 255]).expect("a stem of full ink");
    let (first, last) = (shaded.rgba(stem, 30), shaded.rgba(last_stem, 30));
    assert!(first[0] > 200 && first[2] < 60, "the start of the gradient: {first:?}");
    assert!(last[2] > 200 && last[0] < 60, "the end of the gradient: {last:?}");
}

#[test]
fn text_follows_the_transform() {
    let Some(engine) = engine() else { return };
    let black = black();
    let text = run("H", 16.0, Point::new(4.0, 16.0));
    let plain = render(&engine, |context| context.draw_glyph_run(Some(&black), &text));
    let plain_ink = plain.ink_in(0..WIDTH, 0..HEIGHT);

    // A scale and a translation keep the text upright: glyphs at whole pixels, made at the
    // scale.
    let doubled = render(&engine, |context| {
        context.set_transform(Matrix::create_scale(2.0, 2.0) * Matrix::create_translation(40.0, 10.0));
        context.draw_glyph_run(Some(&black), &text);
    });
    let doubled_ink = doubled.ink_in(0..WIDTH, 0..HEIGHT);
    let ratio = doubled_ink as f64 / plain_ink as f64;
    assert!((3.8..4.2).contains(&ratio), "twice the size is four times the ink: {plain_ink} then {doubled_ink}");
    assert_eq!(0, doubled.ink_in(0..46, 0..HEIGHT), "the text is moved");
    assert!(doubled.pixels.as_chunks::<4>().0.contains(&[0, 0, 0, 255]), "the stems of the scaled text are full ink");

    // A quarter turn about the origin of the run: the same ink, lying on its side.
    let turned = render(&engine, |context| {
        context.set_transform(
            Matrix::create_translation(-4.0, -16.0) * Matrix::create_rotation(std::f64::consts::FRAC_PI_2) * Matrix::create_translation(100.0, 20.0),
        );
        context.draw_glyph_run(Some(&black), &text);
    });
    let turned_ink = turned.ink_in(0..WIDTH, 0..HEIGHT);
    let ratio = turned_ink as f64 / plain_ink as f64;
    assert!((0.95..1.05).contains(&ratio), "a turn keeps the ink: {plain_ink} then {turned_ink}");
    // Upright the H is above its baseline and right of its origin; turned a quarter it is right
    // of the origin and below it.
    assert_eq!(turned_ink, turned.ink_in(98..116, 18..36), "the turned text is where the turn puts it");
}

#[test]
fn simulated_styles_are_drawn() {
    let Some(engine) = engine() else { return };
    let black = black();
    let origin = Point::new(20.0, 50.0);
    let regular = run("l", 48.0, origin);
    let bold = run_with("l", 48.0, origin, FontSimulations::Bold);
    let oblique = run_with("l", 48.0, origin, FontSimulations::Oblique);
    let plain = render(&engine, |context| context.draw_glyph_run(Some(&black), &regular));
    let heavy = render(&engine, |context| context.draw_glyph_run(Some(&black), &bold));
    let slanted = render(&engine, |context| context.draw_glyph_run(Some(&black), &oblique));

    let (plain_ink, heavy_ink, slanted_ink) =
        (plain.ink_in(0..WIDTH, 0..HEIGHT), heavy.ink_in(0..WIDTH, 0..HEIGHT), slanted.ink_in(0..WIDTH, 0..HEIGHT));
    // The stem of the l grows by the widening of the simulation: two pixels at 48.
    let stem_height = plain_ink as f64 / 255.0 / (plain.ink_in(0..WIDTH, 30..31) as f64 / 255.0);
    let widening = (heavy_ink - plain_ink) as f64 / 255.0 / stem_height;
    assert!((1.8..2.2).contains(&widening), "a simulated bold is wider by a twenty-fourth of the size: {widening}");
    let middle_shift = (heavy.ink_middle(0..WIDTH, 0..HEIGHT) - plain.ink_middle(0..WIDTH, 0..HEIGHT)).abs();
    assert!(middle_shift < 0.05, "the widening is on both sides: {middle_shift}");

    // The top of a simulated oblique is right of its foot, by the shear.
    let ratio = slanted_ink as f64 / plain_ink as f64;
    assert!((0.97..1.03).contains(&ratio), "a shear keeps the ink: {plain_ink} then {slanted_ink}");
    let lean = slanted.ink_middle(0..WIDTH, 18..22) - slanted.ink_middle(0..WIDTH, 44..48);
    assert!((7.0..8.6).contains(&lean), "26 pixels up lean 7.8 pixels right: {lean}");
    let upright = plain.ink_middle(0..WIDTH, 18..22) - plain.ink_middle(0..WIDTH, 44..48);
    assert!(upright.abs() < 0.05, "the l of the face is upright: {upright}");
}

#[test]
fn a_new_glyph_does_not_rasterize_the_others_again() {
    let Some(engine) = engine() else { return };
    let black = black();
    let first = run("atlas", 24.0, Point::new(8.0, 28.0));
    let second = run("Q", 24.0, Point::new(8.0, 56.0));

    // The first frame makes the rasters of its glyphs.
    let (one, scene) = render_scene(&engine, SceneBuilder::new(), |context| context.draw_glyph_run(Some(&black), &first));
    assert!(one.metrics.coverage_staging_bytes > 0, "the first frame rasterizes its glyphs");

    // The same text again: nothing is rasterized.
    let (again, scene) = render_scene(&engine, scene, |context| context.draw_glyph_run(Some(&black), &first));
    assert_eq!(0, again.metrics.coverage_staging_bytes, "glyphs in the atlas are not rasterized again");
    assert_eq!(one.pixels, again.pixels);

    // A new glyph: its raster only, and the others are drawn as before.
    let (more, scene) = render_scene(&engine, scene, |context| {
        context.draw_glyph_run(Some(&black), &first);
        context.draw_glyph_run(Some(&black), &second);
    });
    assert!(
        more.metrics.coverage_staging_bytes > 0 && more.metrics.coverage_staging_bytes < one.metrics.coverage_staging_bytes / 2,
        "one new glyph is one raster: {} bytes after {}",
        more.metrics.coverage_staging_bytes,
        one.metrics.coverage_staging_bytes
    );
    let row = (WIDTH * 4 * 36) as usize;
    assert_eq!(one.pixels[..row], more.pixels[..row], "the first line is as it was");
    assert!(more.ink_in(0..WIDTH, 36..HEIGHT) > 5_000, "the new glyph is drawn");

    // The first text leaves and comes back: its rasters are still there.
    let (_, scene) = render_scene(&engine, scene, |context| context.draw_glyph_run(Some(&black), &second));
    let (back, _) = render_scene(&engine, scene, |context| context.draw_glyph_run(Some(&black), &first));
    assert_eq!(0, back.metrics.coverage_staging_bytes, "glyphs stay in the atlas while they are not drawn");
    assert_eq!(one.pixels, back.pixels);
}

#[test]
fn an_engine_made_later_draws_the_glyphs_runs_named_before() {
    let Some(first) = engine() else { return };
    let black = black();
    let text = run("later", 24.0, Point::new(8.0, 28.0));
    let one = render(&first, |context| context.draw_glyph_run(Some(&black), &text));
    assert!(one.ink_in(0..WIDTH, 0..HEIGHT) > 20_000, "the text is drawn");

    // The outlines of the run were named before this engine was made: it reads them from the
    // start of the outline log and draws the same run, kept as it is, to the same pixels.
    let Some(second) = engine() else { return };
    let other = render(&second, |context| context.draw_glyph_run(Some(&black), &text));
    assert_eq!(one.pixels, other.pixels);
    assert_eq!(one.metrics.coverage_staging_bytes, other.metrics.coverage_staging_bytes, "each engine rasterizes the glyphs once");

    // And the first engine still holds what it rasterized.
    let again = render(&first, |context| context.draw_glyph_run(Some(&black), &text));
    assert_eq!(0, again.metrics.coverage_staging_bytes);
    assert_eq!(one.pixels, again.pixels);
}

#[test]
fn the_outlines_of_a_face_stay_while_a_scene_draws_them_and_leave_with_the_face() {
    let Some(engine) = engine() else { return };
    let black = black();
    let text = run("face", 24.0, Point::new(8.0, 28.0));
    let (face, instance) = {
        let font = text.font().expect("the run has a face of the engine");
        let outline = font.face.cached_outline(text.glyphs()[0].glyph, &font.coordinates, 0, false).expect("the glyph has an outline");
        (Arc::downgrade(&font.face), outline.key().face)
    };
    let one = render(&engine, |context| context.draw_glyph_run(Some(&black), &text));
    assert!(one.ink_in(0..WIDTH, 0..HEIGHT) > 15_000, "the text is drawn");
    assert!(outline_log::holds(instance), "a drawn run puts its outlines in the log");

    // A scene is recorded and its run is dropped before the scene is rendered: the scene holds
    // the face, so the engine still has the outlines the scene names.
    let mut context = ProGpuDrawingContext::new(SceneBuilder::new(), None);
    context.clear(Color::from_rgb(255, 255, 255));
    context.draw_glyph_run(Some(&black), &text);
    let (mut scene, error) = context.finish();
    assert!(error.is_none(), "recording: {error:?}");
    drop(text);
    assert!(face.upgrade().is_some(), "the scene holds the face it draws");
    assert!(outline_log::holds(instance));
    let held = present(&engine, &mut scene);
    assert_eq!(one.pixels, held.pixels);
    assert_eq!(0, held.metrics.coverage_staging_bytes);

    // The next generation of the scene does not draw the face: the face is dropped and its
    // outlines leave the log.
    scene.begin_generation().expect("the next generation");
    assert!(face.upgrade().is_none(), "nothing holds the face after the scene that drew it");
    assert!(!outline_log::holds(instance), "the outlines of a dropped face leave the log");

    // The same font read again is another face with keys of its own: the engine forgets the
    // dropped face, takes the new outlines and draws the same pixels.
    let text = run("face", 24.0, Point::new(8.0, 28.0));
    let again = render(&engine, |context| context.draw_glyph_run(Some(&black), &text));
    assert_eq!(one.pixels, again.pixels);
    assert!(again.metrics.coverage_staging_bytes > 0, "the glyphs of the new face are rasterized");
}

#[test]
fn an_underline_band_is_crossed_by_descenders_and_not_by_the_rest() {
    use ferroui_base::platform::IGlyphRunImpl;
    // Below the baseline: `p` reaches there and `x` does not.
    let below = run("xpx", 40.0, Point::new(10.0, 50.0)).get_intersections(2.0, 4.0);
    assert_eq!(below.len(), 2, "one glyph in the band: {below:?}");
    let plain = run("x", 40.0, Point::new(10.0, 50.0));
    let advance = plain.bounds().width;
    assert!(below[0] < below[1], "from left to right: {below:?}");
    assert!(f64::from(below[0]) > 0.0 && f64::from(below[1]) < 3.0 * advance, "inside the run: {below:?}");
    // Through the middle of the letters, every glyph is in the band.
    let middle = run("xpx", 40.0, Point::new(10.0, 50.0)).get_intersections(-10.0, -8.0);
    assert_eq!(middle.len(), 6, "three glyphs in the band: {middle:?}");
    // The order of the limits does not matter.
    assert_eq!(below, run("xpx", 40.0, Point::new(10.0, 50.0)).get_intersections(4.0, 2.0));
}

#[test]
fn color_emoji_glyphs_render_visible_colored_pixels() {
    // Regression for #1674: sbix / CBDT / COLR emoji glyphs must render instead of blank space.
    use ferroui_base::media::{FontStretch, FontStyle, FontWeight};
    let Some(engine) = engine() else { return };
    let font_manager = ProGpuFontManager::new();
    let Some(typeface) = font_manager.try_match_character(
        0x1F600,
        FontStyle::Normal,
        FontWeight::Normal,
        FontStretch::Normal,
        None,
        None,
    ) else {
        return;
    };
    let scope = FerroLocator::enter_scope();
    let shaper: Rc<dyn ITextShaperImpl> = Rc::new(ProGpuTextShaper::new());
    FerroLocator::current_mutable().bind::<dyn ITextShaperImpl>().to_constant(shaper.clone());
    let glyph_typeface = GlyphTypeface::new(typeface, FontSimulations::None).expect("emoji glyph typeface");
    let units: Vec<u16> = "😀".encode_utf16().collect();
    let options = TextShaperOptions::with_all(glyph_typeface.clone(), 32.0, 0, None, 0.0, 0.0, None);
    let glyphs: Vec<GlyphInfo> = shaper.shape_text(&ReadOnlyMemory::from_vec(units), &options).glyph_infos().to_vec();
    assert!(!glyphs.is_empty(), "emoji should shape to at least one glyph");
    let emoji_run = ProGpuGlyphRun::new(&glyph_typeface, 32.0, &glyphs, Point::new(16.0, 44.0));
    let black = black();
    let frame = render(&engine, |context| context.draw_glyph_run(Some(&black), &emoji_run));
    glyph_typeface.dispose();
    scope.dispose();

    let mut non_white = 0usize;
    let mut colored = 0usize;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let [r, g, b, _] = frame.rgba(x, y);
            if r < 250 || g < 250 || b < 250 {
                non_white += 1;
            }
            if r.abs_diff(g) > 20 || g.abs_diff(b) > 20 || r.abs_diff(b) > 20 {
                colored += 1;
            }
        }
    }
    assert!(non_white > 100, "emoji glyph should draw visible pixels, got {non_white}");
    if cfg!(target_os = "macos") {
        assert!(colored > 100, "Apple Color Emoji sbix glyph should render in color, got {colored} colored pixels");
    }
}

#[test]
fn try_build_glyph_run_geometry_returns_monochrome_outlines_and_rejects_color_fonts() {
    use ferroui_base::media::{FontStretch, FontStyle, FontWeight, GlyphInfoList, GlyphRun};
    use ferroui_base::platform::IPlatformRenderInterface;

    let scope = FerroLocator::enter_scope();
    let render_interface: Rc<dyn IPlatformRenderInterface> = Rc::new(crate::ProGpuPlatformRenderInterface);
    let font_manager: Rc<dyn IFontManagerImpl> = Rc::new(ProGpuFontManager::new());
    let shaper: Rc<dyn ITextShaperImpl> = Rc::new(ProGpuTextShaper::new());
    FerroLocator::current_mutable().bind::<dyn IPlatformRenderInterface>().to_constant(render_interface.clone());
    FerroLocator::current_mutable().bind::<dyn IFontManagerImpl>().to_constant(font_manager.clone());
    FerroLocator::current_mutable().bind::<dyn ITextShaperImpl>().to_constant(shaper.clone());

    let mono_typeface = font_manager
        .try_create_glyph_typeface(
            &font_manager.get_default_font_family_name(),
            FontStyle::Normal,
            FontWeight::Normal,
            FontStretch::Normal,
        )
        .expect("default monochrome typeface");
    let mono_gt = GlyphTypeface::new(mono_typeface, FontSimulations::None).expect("monochrome glyph typeface");
    let units = ReadOnlyMemory::from_vec("office FerroUI".encode_utf16().collect());
    let options = TextShaperOptions::with_all(mono_gt.clone(), 32.0, 0, None, 0.0, 0.0, None);
    let glyphs: Vec<GlyphInfo> = shaper.shape_text(&units, &options).glyph_infos().to_vec();
    let run = GlyphRun::new(mono_gt.clone(), 32.0, units, GlyphInfoList::from(glyphs), Some(Point::new(0.0, 32.0)), 0);
    let geometry = render_interface
        .try_build_glyph_run_geometry(&run)
        .expect("monochrome run must expose complete outline geometry");
    let path_data = geometry.try_get_path_data().expect("ProGPU outline geometry exposes path data");
    assert!(path_data.fill.is_some(), "monochrome glyph outlines must contain filled contours");
    mono_gt.dispose();

    if let Some(emoji_typeface) = font_manager.try_match_character(
        0x1F600,
        FontStyle::Normal,
        FontWeight::Normal,
        FontStretch::Normal,
        None,
        None,
    ) {
        let emoji_gt = GlyphTypeface::new(emoji_typeface, FontSimulations::None).expect("emoji glyph typeface");
        let emoji_units = ReadOnlyMemory::from_vec("😀".encode_utf16().collect());
        let emoji_options = TextShaperOptions::with_all(emoji_gt.clone(), 32.0, 0, None, 0.0, 0.0, None);
        let emoji_glyphs: Vec<GlyphInfo> = shaper.shape_text(&emoji_units, &emoji_options).glyph_infos().to_vec();
        let emoji_run =
            GlyphRun::new(emoji_gt.clone(), 32.0, emoji_units, GlyphInfoList::from(emoji_glyphs), Some(Point::new(0.0, 32.0)), 0);
        assert!(
            render_interface.try_build_glyph_run_geometry(&emoji_run).is_none(),
            "color/bitmap emoji font must return None from try_build_glyph_run_geometry"
        );
        emoji_gt.dispose();
    }

    scope.dispose();
}

#[test]
fn fractional_target_scaling_snaps_upright_text_instead_of_resampling_free_mipmap() {
    let Some(engine) = engine() else { return };
    let black = black();
    let text = run("Materials", 14.0, Point::new(4.0, 20.0));
    let scale = 1.8;

    let snapped = render(&engine, |context| {
        let mut ctx = std::mem::replace(context, ProGpuDrawingContext::new(SceneBuilder::new(), None))
            .with_target_scaling(scale);
        ctx.set_transform(Matrix::create_scale(scale, scale));
        ctx.draw_glyph_run(Some(&black), &text);
        *context = ctx;
    });
    let free = render(&engine, |context| {
        context.set_transform(Matrix::create_scale(scale, scale));
        context.draw_glyph_run(Some(&black), &text);
    });

    // At 1.8x, snapped text rasterizes directly at 14 * 1.8 = 25.2 px with exact baseline
    // grid alignment instead of bilinearly downsampling a ~32 px Placement::Free mipmap,
    // producing measurably sharper full-ink glyph interiors (higher solid-pixel ratio) and
    // distinct pixel output from the continuous-zoom Placement::Free path.
    let solid_ratio = |frame: &Frame| -> (u64, u64) {
        let mut solid = 0u64;
        let mut lit = 0u64;
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                let ink = frame.ink(x, y);
                if ink > 12 {
                    lit += 1;
                    if ink >= 200 {
                        solid += 1;
                    }
                }
            }
        }
        (solid, lit)
    };
    let (snapped_solid, snapped_lit) = solid_ratio(&snapped);
    let (free_solid, free_lit) = solid_ratio(&free);
    assert!(snapped_lit > 100 && free_lit > 100, "both renders must draw visible text");
    assert_ne!(
        snapped.pixels, free.pixels,
        "1.8x with matching target_scaling must use Placement::Snapped rather than Placement::Free"
    );
    let snapped_pct = snapped_solid as f64 / snapped_lit as f64;
    let free_pct = free_solid as f64 / free_lit as f64;
    assert!(
        snapped_pct > free_pct,
        "snapped 1.8x text should have sharper solid stems than bilinearly resampled Free mipmap: snapped={snapped_pct:.3} ({snapped_solid}/{snapped_lit}) vs free={free_pct:.3} ({free_solid}/{free_lit})"
    );
}

#[test]
fn dark_theme_text_avoids_coretext_bloat_on_non_macos_and_is_monotone() {
    use progpu_native_sys::progpu::progpu_native_color;

    let samples = [
        progpu_native_color { r: 0.0, g: 0.0, b: 0.0, a: 1.0 },
        progpu_native_color { r: 0.25, g: 0.25, b: 0.25, a: 1.0 },
        progpu_native_color { r: 0.50, g: 0.50, b: 0.50, a: 1.0 },
        progpu_native_color { r: 160.0 / 255.0, g: 160.0 / 255.0, b: 168.0 / 255.0, a: 1.0 },
        progpu_native_color { r: 0.85, g: 0.85, b: 0.85, a: 1.0 },
        progpu_native_color { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
    ];
    let transfers: Vec<u32> = samples.iter().copied().map(crate::drawing_context::text_coverage_transfer).collect();
    for pair in transfers.windows(2) {
        assert!(pair[0] <= pair[1], "text_coverage_transfer must be monotone in luminance: {transfers:?}");
    }
    if cfg!(target_os = "macos") {
        assert_eq!(transfers[0], 28);
        assert_eq!(*transfers.last().unwrap(), 56);
    } else {
        assert_eq!(transfers[0], 28);
        assert!(*transfers.last().unwrap() <= 36, "non-macOS white text must avoid CoreText over-emboldening: {transfers:?}");
    }

    let Some(engine) = engine() else { return };
    let text = run("Materials", 16.0, Point::new(8.0, 26.0));
    let bg = Color::from_rgb(20, 20, 24);
    for color in [Color::from_rgb(160, 160, 168), Color::from_rgb(255, 255, 255)] {
        let brush = ImmutableSolidColorBrush::new(color);
        let draw_dark = |hinting: TextHintingMode| {
            let mut context = ProGpuDrawingContext::new(SceneBuilder::new(), None);
            context.clear(bg);
            context.push_text_options(TextOptions { text_hinting_mode: hinting, ..Default::default() });
            context.draw_glyph_run(Some(&brush), &text);
            context.pop_text_options();
            let (mut scene, error) = context.finish();
            assert!(error.is_none(), "recording: {error:?}");
            present(&engine, &mut scene)
        };
        let styled = draw_dark(TextHintingMode::Unspecified);
        let plain = draw_dark(TextHintingMode::None);
        let ink = |frame: &Frame| -> u64 {
            let mut total = 0u64;
            for y in 0..HEIGHT {
                for x in 0..WIDTH {
                    let [r, g, b, _] = frame.rgba(x, y);
                    total += u64::from(r.abs_diff(bg.r)) + u64::from(g.abs_diff(bg.g)) + u64::from(b.abs_diff(bg.b));
                }
            }
            total
        };
        let ratio = ink(&styled) as f64 / ink(&plain).max(1) as f64;
        if cfg!(target_os = "macos") {
            assert!(ratio > 1.08 && ratio < 1.55, "macOS dark text weight ratio: {ratio:.3}");
        } else {
            assert!(
                (0.95..=1.18).contains(&ratio),
                "non-macOS dark text ({color:?}) must match FreeType/Skia weight without CoreText bloat: ratio={ratio:.3}"
            );
        }
    }
}

#[test]
fn canvas_zoom_with_known_target_scaling_does_not_snap_at_quarter_integers() {
    use crate::drawing_context::is_snapped_ui_scale;

    assert!(is_snapped_ui_scale(1.0, Some(1.0)));
    assert!(is_snapped_ui_scale(1.8, Some(1.8)));
    assert!(is_snapped_ui_scale(2.0, Some(2.0)));

    // Continuous canvas zoom sweeping across quarter-integers must stay on Placement::Free
    // when the target DPR is known, preventing zoom-level flicker at 1.25x, 1.5x, 1.75x, 2.0x, ...
    for zoom in [0.5, 0.75, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.0] {
        assert!(!is_snapped_ui_scale(zoom, Some(1.0)), "zoom {zoom} on 1x surface must not snap");
    }
    for zoom in [0.5, 1.0, 1.25, 1.5, 1.75, 2.25, 2.5, 3.0] {
        assert!(!is_snapped_ui_scale(zoom, Some(2.0)), "zoom {zoom} on 2x surface must not snap");
    }

    // Legacy fallback when target scaling is unknown preserves quarter-integer UI snapping.
    assert!(is_snapped_ui_scale(1.0, None));
    assert!(is_snapped_ui_scale(1.25, None));
    assert!(is_snapped_ui_scale(1.5, None));
    assert!(is_snapped_ui_scale(2.0, None));
    assert!(!is_snapped_ui_scale(1.8, None));
}


/// The engine merges plain boxes with the text of a frame, and draws them before the boxes it
/// can not merge (scaled and rounded, turned, with four radii, or of a color between two
/// bytes). What is drawn over such a box stays over it.
#[test]
fn a_box_over_one_that_does_not_merge_with_the_text_stays_over_it() {
    let Some(engine) = engine() else { return };
    let red = ImmutableSolidColorBrush::new(Color::from_rgb(255, 0, 0));
    let blue = ImmutableSolidColorBrush::new(Color::from_rgb(0, 0, 255));
    let none = BoxShadows::default();
    let (scaled, turned) = (Matrix::create_scale(0.63, 0.63), Matrix::create_rotation(0.02));
    let round = RoundedRect::from_radius(Rect::new(0.0, 0.0, 90.0, 40.0), 12.0);
    let mut two_radii = round;
    two_radii.radii_top_left = Default::default();
    let text = run("Text", 12.0, Point::new(4.0, 14.0));
    for (name, under, transform) in [("scaled", round, scaled), ("turned", round, turned), ("two radii", two_radii, Matrix::create_scale(1.0, 1.0))] {
        for clipped in [false, true] {
            let frame = render(&engine, |context| {
                context.draw_glyph_run(Some(&black()), &text);
                context.set_transform(transform * Matrix::create_translation(2.3, 20.4));
                context.draw_rectangle(Some(&red), None, under, &none);
                if clipped {
                    context.push_clip_rounded(under);
                }
                context.draw_rectangle(Some(&blue), None, RoundedRect::from(Rect::new(5.0, 10.0, 60.0, 20.0)), &none);
                if clipped {
                    context.pop_clip();
                }
            });
            assert_eq!([0, 0, 255, 255], frame.rgba(25, 32), "{name}, clipped {clipped}");
        }
    }
}
