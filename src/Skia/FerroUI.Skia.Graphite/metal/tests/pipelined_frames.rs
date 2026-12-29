//! The frames of a pipelined frame layer (`gpu/graphite/pipelined_layer.rs`,
//! docs/porting/desktop-performance.md, section 9.33) against the frames of
//! an ordinary layer of the same context.
//!
//! A pipelined frame is the frame played once per band under the clip of the
//! band, and that is all it is: the ordinary layer that draws the same frame
//! band by band, under the same clips, with the recorder of the context,
//! shows the same bytes, whichever threads drew the pipelined one
//! ([`Layers::draw`]). A frame the pipelined layer draws directly is compared
//! with the frame the ordinary layer draws as it always does
//! ([`Layers::draw_unclipped`]).
//!
//! What a clip costs is Skia's and is the same in every frame that is drawn
//! under one, a partial redraw of a dirty rectangle included: where a clip
//! cuts a shape, a shaded fill may round a channel the other way and the
//! coverage of an antialiased edge that crosses the boundary may differ in
//! the pixel at the crossing. The last test of the file measures it.

use super::device_work::{count, Load};
use super::*;
use crate::graphite::{band_clips, band_count, GraphiteGrContext, PipelinedLayerSurface, FRAME_IS_WAITED_FOR, LONG_RECORDING};
use ferroui_skia_core::gpu::{ISkiaGpu, ISkiaGrContext, ISkiaSurface};
use ferroui_skia_core::{
    CanvasSource, GlyphRunImpl, ISkiaApiLeaseFeature, SkiaFramePipelining, SkiaOptions, TextRenderingSettings,
    DEFAULT_FRAME_PIPELINING_BANDS, MAX_FRAME_PIPELINING_BANDS,
};
use ferroui_rendering_contracts::media::text_formatting::GlyphInfo;
use ferroui_rendering_contracts::{Matrix, Point};

mod moved_pixels;
#[path = "../../../FerroUI.Skia.Core/unit_tests/pixels_within_a_frame.rs"]
mod pixels_within_a_frame;
mod shadows;

const WIDTH: i32 = 320;
const HEIGHT: i32 = 256;
/// The row the two bands of a layer of [`HEIGHT`] rows meet at.
const SEAM: f64 = 128.0;
/// The bands of the layers of most tests: the default of the options.
const BANDS: usize = DEFAULT_FRAME_PIPELINING_BANDS;

/// An ordinary layer and a pipelined layer of one context.
struct Layers {
    context: ferroui_skia_core::SkiaContext,
    gpu: Rc<dyn ISkiaGpu>,
    gr_context: Rc<GraphiteGrContext>,
    ordinary: SurfaceRenderTarget,
    pipelined: SurfaceRenderTarget,
    /// The surface of `pipelined`.
    surface: Rc<PipelinedLayerSurface>,
}

fn create_info(gpu: &Rc<dyn ISkiaGpu>, gr_context: &Rc<GraphiteGrContext>) -> SurfaceRenderTargetCreateInfo {
    SurfaceRenderTargetCreateInfo {
        width: WIDTH,
        height: HEIGHT,
        dpi: Vector::new(96.0, 96.0),
        format: None,
        disable_text_lcd_rendering: false,
        text_rendering: TextRenderingSettings::default(),
        gr_context: Some(gr_context.clone()),
        gpu: Some(gpu.clone()),
        frame_text_rendering: None,
        disable_manual_fbo: true,
        session: None,
        use_scaled_drawing: false,
    }
}

impl Layers {
    /// The layers, the pipelined one with the given mode and the default
    /// number of bands.
    fn new(device: &Rc<TestMetalDevice>, mode: SkiaFramePipelining) -> Self {
        Self::with_bands(device, mode, BANDS)
    }

    /// The layers, the pipelined one with the given mode, asked to divide
    /// its frames into `bands` bands.
    fn with_bands(device: &Rc<TestMetalDevice>, mode: SkiaFramePipelining, bands: usize) -> Self {
        let metal_gpu = crate::metal::SkiaMetalGpu::new(device.clone(), None, None);
        let gr_context = metal_gpu.gr_context();
        let gpu: Rc<dyn ISkiaGpu> = metal_gpu;
        let context = ferroui_skia_core::SkiaContext::new(Some(gpu.clone()));

        let ordinary = SurfaceRenderTarget::new(create_info(&gpu, &gr_context));
        let info = create_info(&gpu, &gr_context);
        let surface = Rc::new(
            PipelinedLayerSurface::try_new(
                &gr_context,
                device.device(),
                PixelSize::new(WIDTH, HEIGHT),
                &info.text_rendering.surface_props(),
                mode,
                bands,
            )
            .expect("a layer that can be divided"),
        );
        let pipelined = SurfaceRenderTarget::with_surface(info, surface.clone());

        Self { context, gpu, gr_context, ordinary, pipelined, surface }
    }

    /// Another pipelined layer of the context, asked for `bands` bands.
    fn add_pipelined(
        &self,
        device: &Rc<TestMetalDevice>,
        bands: usize,
    ) -> (SurfaceRenderTarget, Rc<PipelinedLayerSurface>) {
        let info = create_info(&self.gpu, &self.gr_context);
        let surface = Rc::new(
            PipelinedLayerSurface::try_new(
                &self.gr_context,
                device.device(),
                PixelSize::new(WIDTH, HEIGHT),
                &info.text_rendering.surface_props(),
                SkiaFramePipelining::On,
                bands,
            )
            .expect("a layer that can be divided"),
        );
        (SurfaceRenderTarget::with_surface(info, surface.clone()), surface)
    }

    /// Draws one frame of each layer, a frame the pipelined layer hands to
    /// its threads. The ordinary layer draws it as the threads do, with the
    /// recorder of the context: once per band, under the clip of the band,
    /// each band a recording of its own, as the recording of a thread is
    /// (Graphite draws a recording in passes of its own, and what it draws
    /// at an antialiased edge depends on the draws that share the pass: a
    /// pass with a draw that needs multisampling is multisampled as a whole).
    ///
    /// That is also why the reference on Metal cannot be the frame drawn in one
    /// recording with no band clip: its passes hold the draws of every band, so
    /// an antialiased edge in one band can come out differently from the edge
    /// of the band recording (measured: 103 pixels by up to 41 steps, along a
    /// line far from the band edges). And the reference bands are bounded to
    /// their rows as the pipelined bands are ([`Layers::draw_ordinary_band`]):
    /// a band of the ordinary layer drawn under its clip alone wrote one pixel
    /// into the next band on Metal and on lavapipe, so the band drawn last won
    /// it and the reference depended on the order of its bands.
    fn draw(&self, draw: impl Fn(&mut dyn IDrawingContextImpl)) {
        self.draw_ordinary_in_clips(&self.surface.band_clips(), true, &draw);

        let mut drawing_context = self.pipelined.create_drawing_context();
        draw(&mut *drawing_context);
        drawing_context.dispose();
    }

    /// Draws one frame of the ordinary layer band by band, in `bands` bands:
    /// each band a recording of its own, or the frame one recording.
    fn draw_ordinary_in_bands(&self, bands: usize, apart: bool, draw: &impl Fn(&mut dyn IDrawingContextImpl)) {
        self.draw_ordinary_in_clips(&band_clips((WIDTH, HEIGHT), bands), apart, draw);
    }

    /// Draws one frame of the ordinary layer under each of `clips`: each a
    /// recording of its own, or the frame one recording.
    fn draw_ordinary_in_clips(
        &self,
        clips: &[(usize, skia_safe::IRect)],
        apart: bool,
        draw: &impl Fn(&mut dyn IDrawingContextImpl),
    ) {
        if apart {
            for (_, clip) in clips {
                self.draw_ordinary_band(*clip, draw);
            }
            return;
        }
        for clips in [clips] {
            let mut drawing_context = self.ordinary.create_drawing_context();
            let feature = drawing_context
                .get_feature(TypeId::of::<dyn ISkiaApiLeaseFeature>())
                .and_then(|feature| feature.downcast_ref::<Rc<dyn ISkiaApiLeaseFeature>>().cloned())
                .expect("the drawing context of a layer leases the Skia API");
            let with_canvas = |use_canvas: &mut dyn FnMut(&skia_safe::Canvas)| {
                let lease = feature.lease();
                lease.with_sk_canvas(use_canvas);
                lease.dispose();
            };
            for (_, clip) in clips {
                with_canvas(&mut |canvas| {
                    canvas.save();
                    canvas.clip_rect(skia_safe::Rect::from(*clip), skia_safe::ClipOp::Intersect, false);
                });
                draw(&mut *drawing_context);
                with_canvas(&mut |canvas| {
                    canvas.restore();
                });
            }
            drawing_context.dispose();
            self.gr_context.flush();
        }
    }

    /// Draws one band of a frame on the ordinary layer as a band of the pipelined layer is drawn: in a recording of
    /// its own, under the clip of the band, on a layer that holds what the ordinary layer holds, and of what it
    /// draws only the band's rows go onto the ordinary layer. A pixel the band's draws write across its clip
    /// (see [`Layers::draw`]) is left out, so the reference does not depend on the order of the bands.
    fn draw_ordinary_band(&self, clip: skia_safe::IRect, draw: &impl Fn(&mut dyn IDrawingContextImpl)) {
        let whole = Rect::new(0.0, 0.0, WIDTH as f64, HEIGHT as f64);
        // What the ordinary layer holds, copied onto a scratch layer of the context (premultiplied, onto
        // transparent pixels: the same bytes).
        let scratch = SurfaceRenderTarget::new(create_info(&self.gpu, &self.gr_context));
        let before = self.ordinary.create_non_affined_snapshot();
        let mut drawing_context = scratch.create_drawing_context();
        drawing_context.clear(Colors::TRANSPARENT);
        drawing_context.draw_bitmap(&*before, 1.0, whole, whole);
        drawing_context.dispose();
        self.gr_context.flush();

        // The band, in a recording of its own under its clip.
        let mut drawing_context = scratch.create_drawing_context();
        let feature = drawing_context
            .get_feature(TypeId::of::<dyn ISkiaApiLeaseFeature>())
            .and_then(|feature| feature.downcast_ref::<Rc<dyn ISkiaApiLeaseFeature>>().cloned())
            .expect("the drawing context of a layer leases the Skia API");
        let with_canvas = |use_canvas: &mut dyn FnMut(&skia_safe::Canvas)| {
            let lease = feature.lease();
            lease.with_sk_canvas(use_canvas);
            lease.dispose();
        };
        with_canvas(&mut |canvas| {
            canvas.save();
            canvas.clip_rect(skia_safe::Rect::from(clip), skia_safe::ClipOp::Intersect, false);
        });
        draw(&mut *drawing_context);
        with_canvas(&mut |canvas| {
            canvas.restore();
        });
        drawing_context.dispose();
        self.gr_context.flush();

        // The band's rows of the scratch layer onto the ordinary layer, replacing its pixels there.
        let after = scratch.create_non_affined_snapshot();
        let rows = Rect::new(clip.left as f64, clip.top as f64, clip.width() as f64, clip.height() as f64);
        let mut drawing_context = self.ordinary.create_drawing_context();
        drawing_context.push_clip(rows);
        drawing_context.clear(Colors::TRANSPARENT);
        drawing_context.draw_bitmap(&*after, 1.0, whole, whole);
        drawing_context.pop_clip();
        drawing_context.dispose();
        self.gr_context.flush();
        scratch.dispose();
    }

    /// Draws one frame of each layer, the ordinary one as it always draws: a
    /// frame the pipelined layer draws directly.
    fn draw_unclipped(&self, draw: impl Fn(&mut dyn IDrawingContextImpl)) {
        for layer in [&self.ordinary, &self.pipelined] {
            let mut drawing_context = layer.create_drawing_context();
            draw(&mut *drawing_context);
            drawing_context.dispose();
        }
    }

    /// Whether the threads are playing a frame of the pipelined layer.
    fn is_pending(&self) -> bool {
        self.pipelined.has_pending_frame()
    }

    /// Reads both layers back and compares every byte.
    fn assert_same_pixels(&self, what: &str) {
        self.assert_pixels_within(what, 0, 0);
    }

    /// Reads both layers back and compares them: at most `pixels` of them
    /// may differ, by at most `step` in a channel.
    fn assert_pixels_within(&self, what: &str, pixels: usize, step: u8) {
        let ordinary = bytes(&self.ordinary);
        let pipelined = bytes(&self.pipelined);
        assert_eq!(ordinary.len(), pipelined.len());
        assert!(ordinary.iter().any(|byte| *byte != ordinary[0]), "{what}: the frame shows something");

        let mut different = 0usize;
        let mut largest = 0u8;
        let mut first = Vec::new();
        for (index, (a, b)) in ordinary.chunks_exact(4).zip(pipelined.chunks_exact(4)).enumerate() {
            if a != b {
                different += 1;
                largest = a.iter().zip(b).fold(largest, |largest, (a, b)| largest.max(a.abs_diff(*b)));
                if first.len() < 16 {
                    first.push((index % WIDTH as usize, index / WIDTH as usize, a.to_vec(), b.to_vec()));
                }
            }
        }
        assert!(
            different <= pixels && largest <= step,
            "{what}: {different} pixels differ, by {largest} at most; the first at {first:?} (x, y, ordinary, pipelined)"
        );
    }

    fn dispose(self) {
        self.pipelined.dispose();
        self.ordinary.dispose();
        self.context.dispose();
    }
}

/// The premultiplied pixels of a layer, read back from the GPU, row by row
/// without padding.
fn bytes(layer: &SurfaceRenderTarget) -> Vec<u8> {
    let snapshot = layer.create_non_affined_snapshot();
    let bitmap = snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();
    let image = bitmap.image();
    let pixmap = image.peek_pixels().expect("the snapshot is a raster image");
    let is_bgra = pixmap.color_type() == skia_safe::ColorType::BGRA8888;
    let row_bytes = pixmap.row_bytes();
    let all = pixmap.bytes().expect("the snapshot has pixels");
    let mut rows = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for row in all.chunks(row_bytes).take(HEIGHT as usize) {
        if is_bgra {
            for px in row[..(WIDTH * 4) as usize].chunks_exact(4) {
                rows.extend_from_slice(&[px[2], px[1], px[0], px[3]]);
            }
        } else {
            rows.extend_from_slice(&row[..(WIDTH * 4) as usize]);
        }
    }
    rows
}

fn solid(color: u32) -> ImmutableSolidColorBrush {
    ImmutableSolidColorBrush::from_uint32(color)
}

fn gradient() -> ImmutableLinearGradientBrush {
    ImmutableLinearGradientBrush::new(
        &[
            ImmutableGradientStop::new(0.0, Colors::BLUE),
            ImmutableGradientStop::new(0.5, Colors::LIME),
            ImmutableGradientStop::new(1.0, Colors::RED),
        ],
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0.0, 0.0, RelativeUnit::Relative)),
        Some(RelativePoint::new(1.0, 1.0, RelativeUnit::Relative)),
        None,
    )
}

/// A run of glyphs of the default typeface of the machine with its baseline
/// at `origin`; `None` on a machine without fonts.
fn glyph_run(text: &str, size: f32, origin: Point) -> Option<GlyphRunImpl> {
    let typeface = skia_safe::FontMgr::new().legacy_make_typeface(None, skia_safe::FontStyle::normal())?;
    let font = skia_safe::Font::from_typeface(typeface, size);
    let mut glyph_ids = vec![0u16; text.chars().count()];
    font.str_to_glyphs(text, &mut glyph_ids);
    let mut widths = vec![0f32; glyph_ids.len()];
    font.get_widths(&glyph_ids, &mut widths);
    let glyphs: Vec<GlyphInfo> = glyph_ids
        .iter()
        .zip(widths)
        .enumerate()
        .map(|(cluster, (glyph_index, width))| GlyphInfo::new(*glyph_index, cluster as i32, f64::from(width)))
        .collect();
    Some(GlyphRunImpl::from_font(&font, f64::from(size), &glyphs, origin))
}

/// A frame with every kind of drawing a window draws, antialiased, with
/// content on both sides of the row the bands meet at and across it.
fn draw_scene(context: &mut dyn IDrawingContextImpl) {
    context.clear(Colors::WHITE);

    // Filled and stroked shapes across the seam.
    context.draw_rectangle(
        Some(&solid(0xff2060c0)),
        None,
        RoundedRect::from_rect(Rect::new(8.5, 100.25, 60.0, 70.5)),
        &BoxShadows::default(),
    );
    context.draw_rectangle(
        Some(&gradient()),
        Some(&ImmutablePen::from_uint32(0xff102030, 3.0)),
        RoundedRect::from_radius(Rect::new(80.0, 90.0, 90.0, 80.0), 14.0),
        &BoxShadows::default(),
    );
    context.draw_ellipse(
        Some(&solid(0xc0e04020)),
        Some(&ImmutablePen::from_uint32(0xff000000, 1.5)),
        Rect::new(180.0, 96.0, 70.0, 64.0),
    );
    context.draw_line(
        Some(&ImmutablePen::from_uint32(0xff008040, 2.0)),
        Point::new(4.0, 20.0),
        Point::new(316.0, 250.0),
    );
    context.draw_line(
        Some(&ImmutablePen::from_uint32(0xff804000, 1.0)),
        Point::new(0.0, SEAM),
        Point::new(320.0, SEAM),
    );

    // A shadow that spreads across the seam.
    context.draw_rectangle(
        Some(&solid(0xfff0f0f0)),
        None,
        RoundedRect::from_radius(Rect::new(250.0, 110.0, 56.0, 30.0), 6.0),
        &BoxShadows::parse("0 4 12 2 #a0000000").unwrap(),
    );

    // Images, scaled, on both sides of the seam.
    let bitmap = two_tone_bitmap();
    let source = Rect::new(0.0, 0.0, 4.0, 4.0);
    context.draw_bitmap(&*bitmap, 1.0, source, Rect::new(10.0, 10.0, 48.0, 48.0));
    context.draw_bitmap(&*bitmap, 0.6, source, Rect::new(260.0, 104.0, 50.0, 50.0));

    // Text above, below and on the seam.
    for (text, size, origin) in [
        ("Frames in bands", 18.0, Point::new(70.0, 40.0)),
        ("Hxgjpqy 0123", 28.0, Point::new(20.0, SEAM + 9.0)),
        ("below the seam", 13.0, Point::new(120.0, 230.0)),
    ] {
        if let Some(run) = glyph_run(text, size, origin) {
            context.draw_glyph_run(Some(&solid(0xff101010)), &run);
        }
    }

    // A layer with opacity, a rounded clip and a rotation, all across the seam.
    context.push_opacity(0.55, Some(Rect::new(30.0, 60.0, 200.0, 150.0)));
    context.push_clip_rounded(RoundedRect::from_radius(Rect::new(40.5, 70.5, 180.0, 130.0), 22.0));
    let transform = context.transform();
    context.set_transform(Matrix::create_rotation_at(0.3, Point::new(130.0, SEAM)));
    context.draw_rectangle(
        Some(&gradient()),
        Some(&ImmutablePen::from_uint32(0xff400080, 2.5)),
        RoundedRect::from_radius(Rect::new(60.0, 80.0, 150.0, 100.0), 9.0),
        &BoxShadows::default(),
    );
    context.set_transform(transform);
    context.pop_clip();
    context.pop_opacity();
}

/// What a second frame draws on top of the first: a part of the layer only,
/// across the seam.
fn draw_update(context: &mut dyn IDrawingContextImpl) {
    context.push_clip(Rect::new(96.0, 84.0, 120.0, 90.0));
    context.clear(Color::from_uint32(0xfff8f4e0));
    context.draw_ellipse(Some(&solid(0xff2080a0)), None, Rect::new(100.0, 90.0, 110.0, 78.0));
    if let Some(run) = glyph_run("second", 22.0, Point::new(112.0, SEAM + 7.0)) {
        context.draw_glyph_run(Some(&solid(0xffffffff)), &run);
    }
    context.pop_clip();
}

#[test]
fn a_pipelined_frame_shows_what_the_layer_draws_band_by_band() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);

    layers.draw(draw_scene);
    assert!(layers.is_pending(), "the frame is with the threads when its drawing context is disposed");

    layers.assert_same_pixels("the first frame");
    assert!(!layers.is_pending(), "a read of the layer receives the frame");

    layers.dispose();
}

#[test]
fn the_frames_of_a_pipelined_layer_follow_each_other_in_order() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);

    // The second frame is drawn while the threads play the first, and keeps
    // what the first drew outside its clip.
    layers.draw(draw_scene);
    layers.draw(draw_update);
    assert!(layers.is_pending());
    layers.assert_same_pixels("the second frame over the first");

    // And again after a read: the layer draws over what was received.
    layers.draw(draw_scene);
    layers.draw(draw_update);
    layers.draw(draw_update);
    layers.assert_same_pixels("the fifth frame");

    layers.dispose();
}

#[test]
fn a_pending_frame_is_completed_on_request() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);

    assert!(!layers.is_pending(), "a new layer has no frame");
    layers.pipelined.complete_pending_frame();

    layers.draw(draw_scene);
    assert!(layers.is_pending());
    layers.pipelined.complete_pending_frame();
    assert!(!layers.is_pending());
    assert!(!layers.surface.has_pending_frame());
    layers.assert_same_pixels("the completed frame");

    // An ordinary layer never has one.
    assert!(!layers.ordinary.has_pending_frame());
    layers.ordinary.complete_pending_frame();

    layers.dispose();
}

#[test]
fn a_frame_with_an_image_filter_is_drawn_by_the_recorder_of_the_context() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);

    let blurred = |context: &mut dyn IDrawingContextImpl| {
        draw_scene(context);
        let blur = ferroui_rendering_contracts::media::ImmutableBlurEffect::new(6.0);
        let bounds = Rect::new(40.0, 80.0, 200.0, 100.0);
        context.as_drawing_context_impl_with_effects().expect("effects").push_effect(Some(bounds), &blur);
        context.draw_ellipse(Some(&solid(0xff2040e0)), None, Rect::new(70.0, 100.0, 140.0, 60.0));
        context.as_drawing_context_impl_with_effects().expect("effects").pop_effect();
    };
    layers.draw_unclipped(blurred);
    assert!(!layers.is_pending(), "a frame with an image filter is not handed to the threads");
    layers.assert_same_pixels("the frame with a blur");

    // The frames after it are pipelined again when the options ask for it always.
    layers.draw(draw_update);
    assert!(layers.is_pending());
    layers.assert_same_pixels("the frame after the blur");

    layers.dispose();
}

#[test]
fn a_frame_that_leases_the_skia_api_is_drawn_by_the_recorder_of_the_context() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);

    let leased = |context: &mut dyn IDrawingContextImpl| {
        draw_scene(context);
        let feature = context
            .get_feature(TypeId::of::<dyn ISkiaApiLeaseFeature>())
            .and_then(|feature| feature.downcast_ref::<Rc<dyn ISkiaApiLeaseFeature>>().cloned())
            .expect("the drawing context of a layer leases the Skia API");
        let lease = feature.lease();
        let mut paint = skia_safe::Paint::default();
        paint.set_anti_alias(true);
        paint.set_color(skia_safe::Color::from_argb(255, 200, 30, 120));
        lease.with_sk_canvas(&mut |canvas| {
            canvas.draw_circle((160.0, SEAM as f32), 44.5, &paint);
        });
        lease.dispose();
        // What is drawn after the lease is drawn over it.
        context.draw_rectangle(
            Some(&solid(0x80ffffff)),
            None,
            RoundedRect::from_rect(Rect::new(150.0, 100.0, 60.0, 56.0)),
            &BoxShadows::default(),
        );
    };
    layers.draw_unclipped(leased);
    assert!(!layers.is_pending(), "a frame with a lease is not handed to the threads");
    layers.assert_same_pixels("the frame with a lease");

    layers.dispose();
}

#[test]
fn only_a_layer_that_hands_its_frames_to_threads_is_drawn_ahead_of_its_target() {
    // desktop-performance.md, section 9.51: the frame of such a layer is
    // recorded before the target is asked for its next drawable.
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    assert!(layers.pipelined.draws_ahead_of_target());
    assert!(!layers.ordinary.draws_ahead_of_target());
    layers.dispose();

    // The cost of a direct frame is measured to the end of its last flush:
    // it stays inside the drawing context of the target.
    let layers = Layers::new(&device, SkiaFramePipelining::Adaptive);
    layers.draw_unclipped(draw_scene);
    assert!(!layers.pipelined.draws_ahead_of_target());
    layers.dispose();
}

#[test]
fn an_adaptive_layer_draws_its_first_frames_directly() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::Adaptive);

    for _ in 0..3 {
        layers.draw_unclipped(draw_scene);
        assert!(!layers.is_pending(), "nothing is known about the frames of the stream yet");
    }
    layers.draw_unclipped(draw_update);
    assert!(!layers.is_pending());
    layers.assert_same_pixels("the direct frames of an adaptive layer");

    layers.dispose();
}

#[test]
fn a_layer_is_ordinary_when_pipelining_is_off_or_the_layer_is_too_low() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let gpu = crate::metal::SkiaMetalGpu::new(device.clone(), None, None);
    let gr_context = gpu.gr_context();
    let props = TextRenderingSettings::default().surface_props();
    let size = PixelSize::new(WIDTH, HEIGHT);

    let off =
        PipelinedLayerSurface::try_new(&gr_context, device.device(), size, &props, SkiaFramePipelining::Off, BANDS);
    assert!(off.is_none());
    let low = PipelinedLayerSurface::try_new(
        &gr_context,
        device.device(),
        PixelSize::new(WIDTH, 100),
        &props,
        SkiaFramePipelining::On,
        BANDS,
    );
    assert!(low.is_none(), "two bands need 64 rows each");
    let no_device = PipelinedLayerSurface::try_new(
        &gr_context,
        std::ptr::null_mut(),
        size,
        &props,
        SkiaFramePipelining::On,
        BANDS,
    );
    assert!(no_device.is_none());

    let layer =
        PipelinedLayerSurface::try_new(&gr_context, device.device(), size, &props, SkiaFramePipelining::On, BANDS)
            .expect("a layer");
    layer.dispose();
    assert!(layer.begin_recorded_frame().is_none(), "a disposed layer records no frame");

    let context = ferroui_skia_core::SkiaContext::new(Some(gpu));
    context.dispose();
}

#[test]
fn a_layer_disposed_with_a_frame_pending_leaves_the_context_usable() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);

    layers.draw(draw_scene);
    assert!(layers.is_pending());
    layers.pipelined.dispose();
    assert!(!layers.is_pending());

    // The ordinary layer of the context still draws and reads back.
    let mut drawing_context = layers.ordinary.create_drawing_context();
    drawing_context.clear(Colors::BLUE);
    drawing_context.dispose();
    let pixels = bytes(&layers.ordinary);
    assert_eq!(&[0, 0, 255, 255], &rgba(&pixels[..4]));

    layers.ordinary.dispose();
    layers.context.dispose();
}

#[test]
fn a_frame_in_any_number_of_bands_shows_what_the_layer_draws_band_by_band() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };

    // One band is the whole frame on one thread; four are as many as a
    // layer of this height has room for.
    for bands in [1, 3, 4] {
        let layers = Layers::with_bands(&device, SkiaFramePipelining::On, bands);
        assert_eq!(bands, layers.surface.bands());

        layers.draw(draw_scene);
        assert!(layers.is_pending(), "{bands} bands: the frame is with the threads");
        layers.assert_same_pixels(&format!("{bands} bands: the first frame"));

        layers.draw(draw_update);
        layers.draw(draw_scene);
        layers.draw(draw_update);
        layers.assert_same_pixels(&format!("{bands} bands: the fourth frame"));

        layers.dispose();
    }
}

/// Draws a frame on the processor: what the frame shows, whatever a GPU makes of it.
fn raster_bytes(draw: impl Fn(&mut dyn IDrawingContextImpl)) -> Vec<u8> {
    let layer = SurfaceRenderTarget::new(SurfaceRenderTargetCreateInfo {
        width: WIDTH,
        height: HEIGHT,
        dpi: Vector::new(96.0, 96.0),
        format: None,
        disable_text_lcd_rendering: false,
        text_rendering: TextRenderingSettings::default(),
        gr_context: None,
        gpu: None,
        frame_text_rendering: None,
        disable_manual_fbo: true,
        session: None,
        use_scaled_drawing: false,
    });
    let mut drawing_context = layer.create_drawing_context();
    draw(&mut *drawing_context);
    drawing_context.dispose();

    let info =
        skia_safe::ImageInfo::new((WIDTH, HEIGHT), ColorType::RGBA8888, skia_safe::AlphaType::Premul, None);
    let mut pixels = vec![0u8; (WIDTH * HEIGHT * 4) as usize];
    let caching = skia_safe::image::CachingHint::Allow;
    assert!(layer.snapshot_image().read_pixels(&info, &mut pixels, (WIDTH * 4) as usize, (0, 0), caching));
    layer.dispose();
    pixels
}

/// The pixels with nothing but their own color around them in `picture`: no edge of a shape is there, so what a
/// backend makes of an edge does not matter.
fn pixels_without_an_edge(picture: &[u8]) -> Vec<usize> {
    let at = |x: i32, y: i32| &picture[((y * WIDTH + x) * 4) as usize..][..4];
    let is_plain = |x: i32, y: i32| {
        let around = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy)));
        around.into_iter().all(|(x1, y1)| at(x1, y1).iter().zip(at(x, y)).all(|(a, b)| a.abs_diff(*b) <= 6))
    };
    let inner = (1..HEIGHT - 1).flat_map(|y| (1..WIDTH - 1).map(move |x| (x, y)));
    inner.filter(|(x, y)| is_plain(*x, *y)).map(|(x, y)| (y * WIDTH + x) as usize).collect()
}

/// The clips a recorded frame holds back and the glyph runs it merges show what the same random scenes show when the
/// canvas is given everything at once, as the ordinary layer is, whose drawing context leases the Skia API.
///
/// Not every byte is the same: Graphite draws an antialiased edge with other means when it has fewer clips to apply.
/// And where many clips lie inside each other it lets a draw reach a few pixels outside of them, in 14 of 400 scenes
/// on the ordinary layer and in 11 of them here. So a third picture says what is right, that of the raster backend:
/// away from its edges no pixel is wrong that the ordinary layer has right.
#[test]
fn a_pipelined_frame_that_holds_back_clips_and_merges_text_shows_what_is_drawn_at_once() {
    use super::held_scenes::{draw_scene, runs};
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    const STEP: u8 = 40;
    let runs = runs();
    for bands in [1, 3] {
        let layers = Layers::with_bands(&device, SkiaFramePipelining::On, bands);
        for seed in 1..=100 {
            layers.draw(|context| draw_scene(context, seed, &runs));
            let raster = raster_bytes(|context| draw_scene(context, seed, &runs));
            let (ordinary, pipelined) = (bytes(&layers.ordinary), bytes(&layers.pipelined));
            let is_right = |picture: &[u8], at: usize| {
                let pixel = at * 4..at * 4 + 4;
                picture[pixel.clone()].iter().zip(&raster[pixel]).all(|(a, b)| a.abs_diff(*b) <= STEP)
            };
            let plain = pixels_without_an_edge(&raster);
            assert!(plain.len() > 1000, "scene {seed}: most of a scene is no edge");
            let wrong = plain.into_iter().find(|at| is_right(&ordinary, *at) && !is_right(&pipelined, *at));
            let wrong = wrong.map(|at| (at % WIDTH as usize, at / WIDTH as usize));
            assert_eq!(wrong, None, "scene {seed} in {bands} bands: the first pixel that only the pipelined frame has wrong");
        }
        layers.dispose();
    }
}

/// How many pixels of the scene a band that is a pass of its own may draw
/// otherwise than a frame that is one pass, and by how much in a channel:
/// the antialiased edges of the shapes Graphite draws with coverage it
/// computes, in the bands without a draw that needs multisampling.
const OWN_PASS_PIXELS: usize = (WIDTH * HEIGHT / 200) as usize;
const OWN_PASS_STEP: u8 = 96;

#[test]
fn a_band_is_drawn_as_a_frame_with_its_draws_alone_is() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::with_bands(&device, SkiaFramePipelining::On, 4);

    // The stroked ellipse of the scene needs multisampling, and lies in the
    // second and the third band of four. A frame that is one recording is
    // multisampled as a whole; of a pipelined frame, the bands with the
    // ellipse are.
    layers.draw_ordinary_in_bands(4, false, &draw_scene);
    let mut drawing_context = layers.pipelined.create_drawing_context();
    draw_scene(&mut *drawing_context);
    drawing_context.dispose();
    assert!(layers.is_pending());

    let ordinary = bytes(&layers.ordinary);
    let pipelined = bytes(&layers.pipelined);
    let mut different = 0usize;
    let mut largest = 0u8;
    for (band, clip) in band_clips((WIDTH, HEIGHT), 4) {
        let rows = (clip.top() * WIDTH * 4) as usize..(clip.bottom() * WIDTH * 4) as usize;
        let (ordinary, pipelined) = (&ordinary[rows.clone()], &pipelined[rows]);
        if band == 1 || band == 2 {
            // The single-recording reference (`apart = false`) clips each band on its canvas
            // without `fTargetClip`, so an antialiased clip in an adjacent band can bleed one
            // pixel onto a seam row (`Layers::draw`). Every interior row must be bit-identical.
            let mut seam_diffs = 0usize;
            for (i, (a, b)) in ordinary.chunks_exact(4).zip(pipelined.chunks_exact(4)).enumerate() {
                if a != b {
                    let y = clip.top() + (i as i32) / WIDTH;
                    let on_seam = y == clip.top() || y == clip.bottom() - 1;
                    assert!(
                        on_seam,
                        "band {band} has the draw that needs multisampling in both frames (interior row {y} differs)"
                    );
                    seam_diffs += 1;
                }
            }
            assert!(
                seam_diffs <= 1,
                "band {band} has {seam_diffs} differing seam pixels (expected at most 1 from adjacent-band clip bleed)"
            );
            continue;
        }
        for (a, b) in ordinary.chunks_exact(4).zip(pipelined.chunks_exact(4)) {
            if a != b {
                different += 1;
                largest = a.iter().zip(b).fold(largest, |largest, (a, b)| largest.max(a.abs_diff(*b)));
            }
        }
    }
    assert!(
        different <= OWN_PASS_PIXELS && largest <= OWN_PASS_STEP,
        "{different} pixels of the bands without the ellipse differ, by {largest} at most"
    );

    layers.dispose();
}

#[test]
fn a_layer_has_the_bands_it_is_asked_for_as_far_as_they_fit_it() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };

    // Eight bands of 64 rows do not fit 256 rows: the layer has four.
    let layers = Layers::with_bands(&device, SkiaFramePipelining::On, 8);
    assert_eq!(4, layers.surface.bands());
    layers.draw(draw_scene);
    layers.assert_same_pixels("eight bands asked for, four drawn");
    layers.dispose();

    let gpu = crate::metal::SkiaMetalGpu::new(device.clone(), None, None);
    let gr_context = gpu.gr_context();
    let props = TextRenderingSettings::default().surface_props();
    let layer = |height: i32, bands: usize| {
        PipelinedLayerSurface::try_new(
            &gr_context,
            device.device(),
            PixelSize::new(WIDTH, height),
            &props,
            SkiaFramePipelining::On,
            bands,
        )
    };
    // A layer asked to be divided that has room for one band is ordinary;
    // a layer asked for one band needs room for that one.
    assert!(layer(100, 4).is_none());
    let one = layer(100, 1).expect("one band of 100 rows");
    assert_eq!(1, one.bands());
    one.dispose();
    assert!(layer(63, 1).is_none());
    let three = layer(200, 8).expect("three bands of 66 rows");
    assert_eq!(3, three.bands());
    three.dispose();

    let context = ferroui_skia_core::SkiaContext::new(Some(gpu));
    context.dispose();
}

#[test]
fn a_layer_has_no_more_bands_than_its_context_has_threads() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };

    // The first layer that pipelines a frame makes the threads: three, a number of its own (a
    // layer with the default number makes as many as it may come to take, which follows the
    // machine).
    let layers = Layers::with_bands(&device, SkiaFramePipelining::On, 3);
    layers.draw(draw_scene);
    layers.assert_same_pixels("the frame of the first layer");

    // A layer of the same context that asks for four draws in three.
    let (second, surface) = layers.add_pipelined(&device, 4);
    assert_eq!(4, surface.bands());
    layers.draw_ordinary_in_bands(3, true, &draw_scene);
    let mut drawing_context = second.create_drawing_context();
    draw_scene(&mut *drawing_context);
    drawing_context.dispose();
    assert!(second.has_pending_frame());
    assert!(bytes(&layers.ordinary) == bytes(&second), "the frame of the second layer is drawn in three bands");

    second.dispose();
    layers.dispose();
}

#[test]
fn the_options_ask_for_two_bands_by_default_and_for_sixteen_at_most() {
    assert_eq!(2, DEFAULT_FRAME_PIPELINING_BANDS);
    assert_eq!(DEFAULT_FRAME_PIPELINING_BANDS, SkiaOptions::default().effective_frame_pipelining_bands());

    let asked = |bands: usize| {
        SkiaOptions { frame_pipelining_bands: bands, ..SkiaOptions::default() }.effective_frame_pipelining_bands()
    };
    assert_eq!(1, asked(0));
    assert_eq!(1, asked(1));
    assert_eq!(8, asked(8));
    assert_eq!(MAX_FRAME_PIPELINING_BANDS, asked(64));
}

#[test]
fn the_bands_of_a_layer_are_disjoint_and_cover_it() {
    for height in [64, 100, 255, 256, 1080, 2161] {
        for asked in 1..=MAX_FRAME_PIPELINING_BANDS {
            let Some(bands) = band_count(height, asked) else {
                assert!(height / 64 < asked.min(2) as i32, "{height} rows have room for {asked} bands");
                continue;
            };
            assert!(bands <= asked && bands as i32 * 64 <= height);
            assert!(bands == asked || bands == (height / 64) as usize);

            let clips = band_clips((WIDTH, height), bands);
            assert_eq!(bands, clips.len());
            let mut top = 0;
            for (index, (band, clip)) in clips.iter().enumerate() {
                assert_eq!(index, *band);
                assert_eq!((0, top, WIDTH), (clip.left(), clip.top(), clip.right()));
                assert!(clip.height() >= 64, "{height} rows in {bands} bands: a band of {} rows", clip.height());
                top = clip.bottom();
            }
            assert_eq!(height, top);
        }
    }
}

/// The scene, and over it 30,000 small rectangles in the rows from 150 to 254: the lower band of two equal
/// bands draws all of them, and takes several times as long as the bands of a frame have to work to be moved
/// (`MIN_BALANCED_COST`), on a fast machine with nothing else to do as well. They lie on whole pixels and have
/// square corners, so no pixel of them is antialiased: Skia draws the antialiased edges of thousands of small
/// shapes that overlap a few levels differently from one run to the next (with rounded corners at fractions of
/// a pixel, the ordinary layer against its own frame before in 4 of 64 runs, and the two layers in 6 of 39),
/// and the layers are compared byte by byte.
fn draw_scene_with_a_heavy_lower_part(context: &mut dyn IDrawingContextImpl) {
    draw_scene(context);
    for index in 0..30_000u32 {
        let (column, row) = (f64::from(index % 60), f64::from(index / 60 % 100));
        let bounds = Rect::new(column * 5.0, 150.0 + row, 6.0, 5.0);
        let color = 0xff00_0000 | (index.wrapping_mul(2_654_435_761) >> 8);
        let shape = RoundedRect::from_radius(bounds, 0.0);
        context.draw_rectangle(Some(&solid(color)), None, shape, &BoxShadows::default());
    }
}

#[test]
fn the_bands_move_to_the_rows_that_cost_and_every_frame_is_drawn_as_before() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    let equal = band_clips((WIDTH, HEIGHT), BANDS);
    assert_eq!(layers.surface.band_clips(), equal, "a layer begins with equal bands");

    // Each frame is received before the next is drawn, so both layers draw a frame under the same bands, and
    // each frame is compared: the frames before the bands move, the frame that moves them and those after.
    for frame in 0..24 {
        layers.draw(draw_scene_with_a_heavy_lower_part);
        layers.pipelined.complete_pending_frame();
        layers.assert_same_pixels(&format!("frame {frame}, bands {:?}", layers.surface.band_clips()));
    }
    let moved = layers.surface.band_clips();
    assert_eq!(moved.len(), equal.len());
    assert!(moved[0].1.bottom() > equal[0].1.bottom(), "the upper band grew: {moved:?}");
    assert_eq!((moved[0].1.top(), moved[0].1.bottom()), (0, moved[1].1.top()));
    assert_eq!(moved[1].1.bottom(), HEIGHT);
    assert!(moved[1].1.height() >= 64, "{moved:?}");

    // Frames that follow each other, and that keep what the frame before drew, under the moved bands.
    layers.draw(draw_scene);
    layers.draw(draw_update);
    layers.assert_same_pixels("an update over a frame, after the bands moved");

    layers.dispose();
}

/// How many pixels of the scene a frame drawn under the clips of the bands
/// may show differently from the frame drawn under no clip: one in two
/// thousand. Seven of the 81,920 did when this was written.
const CLIPPED_PIXELS: usize = (WIDTH * HEIGHT / 2000) as usize;

/// By how much a channel of such a pixel may differ: a sixteenth of the
/// range. The largest step was 6 of 255 when this was written, in the pixel
/// where the antialiased edge of a rectangle crosses the row the bands meet
/// at; the others were single steps inside a gradient the clip cuts.
const CLIPPED_STEP: u8 = 16;

/// What a clip costs in Skia, with or without a pipeline: the frame under the
/// clips of the bands against the frame under no clip. A partial redraw, which
/// draws under the clip of its dirty rectangle, differs from a full one in the
/// same way.
#[test]
fn a_pipelined_frame_differs_from_an_unclipped_frame_as_any_clipped_frame_does() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);

    layers.draw_unclipped(draw_scene);
    assert!(layers.is_pending());
    layers.assert_pixels_within("the frame in bands against the frame under no clip", CLIPPED_PIXELS, CLIPPED_STEP);

    layers.dispose();
}

/// A pixel of a read-back in RGBA order, whichever order the native 32-bit
/// colour type has.
fn rgba(pixel: &[u8]) -> [u8; 4] {
    if ColorType::N32 == ColorType::BGRA8888 {
        [pixel[2], pixel[1], pixel[0], pixel[3]]
    } else {
        [pixel[0], pixel[1], pixel[2], pixel[3]]
    }
}

#[test]
fn the_bands_inserted_after_a_flush_are_submitted_when_the_next_frame_begins() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    layers.draw(draw_scene);
    assert!(layers.is_pending());
    // The frame is shown (blitted and flushed): the threads insert its bands after that flush.
    let mut window = layers.ordinary.create_drawing_context();
    layers.pipelined.blit(&mut *window);
    window.dispose();
    layers.gr_context.flush();
    layers.pipelined.complete_pending_frame();
    assert!(layers.gr_context.take_unsubmitted_band_inserts() > 0, "the inserted bands wait for a submit");

    // The next frame submits what was inserted since, at its beginning.
    layers.draw(draw_scene);
    let mut window = layers.ordinary.create_drawing_context();
    layers.pipelined.blit(&mut *window);
    window.dispose();
    layers.gr_context.flush();
    layers.pipelined.complete_pending_frame();
    layers.gr_context.submit_inserted_bands();
    assert_eq!(0, layers.gr_context.take_unsubmitted_band_inserts());
    layers.dispose();
}

/// A frame takes the bands of the frame before along in its own command buffer. They get one of their own only while a frame is recorded that
/// takes long, as the frame before it did: the GPU draws them meanwhile.
#[test]
fn the_bands_go_to_the_gpu_with_the_next_frame_unless_that_takes_long() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    let target = window(&layers, WIDTH, HEIGHT);
    let area = Rect::new(96.0, 84.0, 120.0, 90.0);
    // The command buffers of a frame of a rectangle, and how long it took to its flush.
    let frame = |recording: std::time::Duration| {
        let mut took = std::time::Duration::ZERO;
        let work = count(&device, || {
            let begun = std::time::Instant::now();
            let mut context = layers.pipelined.create_drawing_context();
            context.draw_rectangle(Some(&solid(0xff2080a0)), None, RoundedRect::from_rect(area), &BoxShadows::default());
            std::thread::sleep(recording);
            context.dispose();
            assert!(layers.is_pending());
            let mut context = target.create_drawing_context();
            layers.pipelined.blit(&mut *context);
            context.dispose();
            layers.gr_context.flush();
            took = begun.elapsed();
            layers.pipelined.complete_pending_frame();
        });
        (work.commits, took)
    };
    let mut before = frame(std::time::Duration::ZERO).1;
    let mut short = 0;
    for _ in 0..64 {
        let (commits, took) = frame(std::time::Duration::ZERO);
        // Any frame may take long on a machine that is busy.
        if before < LONG_RECORDING {
            short += 1;
            assert_eq!(1, commits, "a frame after one of {before:?}");
        }
        before = took;
    }
    assert!(short > 0, "all of 64 frames of a rectangle took {LONG_RECORDING:?} or longer, the last {before:?}");

    frame(LONG_RECORDING);
    assert_eq!(2, frame(LONG_RECORDING).0, "the bands are drawn while the frame is recorded");
    target.dispose();
    layers.dispose();
}

/// Keeps the GPU from what is committed to the queue of a device from now on, for as long as it lives.
struct Hold(Id);

impl Hold {
    fn new(device: &TestMetalDevice) -> Self {
        let _pool = crate::metal::AutoReleasePool::new();
        // SAFETY: the device and its queue are valid; the methods are called with their signatures. The event has a reference of its own.
        let event = unsafe {
            let wait: unsafe extern "C" fn(Id, Sel, Id, u64) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            let event = send(device.device, sel(b"newSharedEvent\0"));
            let commands = send(device.queue, sel(b"commandBuffer\0"));
            wait(commands, sel(b"encodeWaitForEvent:value:\0"), event, 1);
            send(commands, sel(b"commit\0"));
            event
        };
        Self(event)
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        // SAFETY: the event is valid until its reference is given back here, and the method is called with its signature.
        unsafe {
            let signal: unsafe extern "C" fn(Id, Sel, u64) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
            signal(self.0, sel(b"setSignaledValue:\0"), 1);
            send(self.0, sel(b"release\0"));
        }
    }
}

/// While the frames wait for the GPU, the bands go to it at once, however short the frames are: it is still at the work of a frame, or the
/// window took the last one only when it was drawn. A window that waits for the display before it gives a texture finds the GPU done.
#[test]
fn the_bands_go_to_the_gpu_at_once_while_it_is_behind() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    let size = PixelSize::new(WIDTH, HEIGHT);
    // SAFETY: the device is valid; the texture is released below, when nothing draws onto it any more.
    let texture = unsafe { create_texture(device.device, WIDTH as usize, HEIGHT as usize) };
    let waits = Waits::default();
    let surface: std::sync::Arc<dyn IPlatformRenderSurface> = std::sync::Arc::new(TextureSurface {
        texture: texture as usize,
        size,
        presented: Default::default(),
        waits: waits.clone(),
    });
    let window = layers.context.create_render_target(std::slice::from_ref(&surface));
    let scene_info = RenderTargetSceneInfo::new(size, 1.0, CompositionTransparencyLevel::None);
    let draw = || {
        let (mut target, _) = window.create_drawing_context(&scene_info);
        let mut context = layers.pipelined.create_drawing_context();
        let area = RoundedRect::from_rect(Rect::new(96.0, 84.0, 120.0, 90.0));
        context.draw_rectangle(Some(&solid(0xff2080a0)), None, area, &BoxShadows::default());
        context.dispose();
        assert!(layers.is_pending());
        layers.pipelined.blit(&mut *target);
        target.dispose();
        layers.pipelined.complete_pending_frame();
    };
    // The command buffers of a frame, which begins when the GPU has nothing left to do. The window waits that long before it gives the
    // texture, and after the flush.
    let frame = |wait: [std::time::Duration; 2]| {
        for (place, wait) in waits.0.iter().zip(wait) {
            place.store(wait.as_micros() as u64, std::sync::atomic::Ordering::SeqCst);
        }
        count(&device, draw).commits
    };
    let (none, wait) = (std::time::Duration::ZERO, 4 * FRAME_IS_WAITED_FOR);
    // Any step may take long on a machine that is busy, but not in all of them.
    let goes_along = |wait: [std::time::Duration; 2]| (0..64).any(|_| frame(wait) == 1);
    frame([none; 2]);
    assert!(goes_along([none; 2]), "the bands go along with the next frame");
    assert!(goes_along([wait, none]), "the window waits for the display");

    frame([none, wait]);
    assert_eq!(2, frame([none; 2]), "the window took the frame before when it was drawn");

    // Whether a frame is drawn is known with the bindings of FerroUI alone.
    if cfg!(ferro_skia_graphite_shims) {
        let hold = Hold::new(&device);
        draw();
        let work = count(&device, || {
            draw();
            drop(hold);
        });
        assert_eq!(2, work.commits, "the GPU is still to draw the frame before");
    }
    window.dispose();
    layers.dispose();
    // SAFETY: balances the +1 of `newTextureWithDescriptor:`; nothing references the texture any more.
    unsafe { send(texture, sel(b"release\0")) };
}

/// A surface that is drawn for a frame while the frame is drawn goes to the GPU with the frame, before what reads it: in no command buffer of
/// its own, whoever draws the frame. One that is drawn by itself is sent when its drawing ends.
#[test]
fn a_surface_drawn_within_a_frame_is_sent_with_the_frame() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let (area, green) = (Rect::new(0.0, 0.0, 64.0, 48.0), [0x22, 0xc5, 0x5e, 0xff]);
    for (is_pipelined, in_bands) in [(false, false), (true, false), (true, true)] {
        let layers = Layers::new(&device, SkiaFramePipelining::On);
        let layer = if is_pipelined { &layers.pipelined } else { &layers.ordinary };
        let surface = || {
            let surface = layers.context.create_offscreen_render_target(PixelSize::new(64, 48), Vector::new(1.0, 1.0), true);
            let mut context = surface.create_drawing_context();
            context.draw_rectangle(Some(&solid(0xff22c55e)), None, RoundedRect::from_rect(area), &BoxShadows::default());
            context.dispose();
            surface
        };
        let target = window(&layers, WIDTH, HEIGHT);
        let frame = |surfaces: bool| {
            let draw = |context: &mut dyn IDrawingContextImpl| {
                draw_scene(context);
                if surfaces {
                    let surface = surface();
                    context.draw_bitmap(&*surface, 1.0, area, Rect::new(150.0, 110.0, 64.0, 48.0));
                    surface.dispose();
                }
            };
            if !in_bands || !layer.record_in_bands(None, &mut |_, context| draw(context)) {
                let mut context = layer.create_drawing_context();
                draw(&mut *context);
                context.dispose();
            }
            assert_eq!(is_pipelined, layers.is_pending());
            let mut context = target.create_drawing_context();
            layer.blit(&mut *context);
            context.dispose();
            layers.gr_context.flush();
            layer.complete_pending_frame();
        };
        (0..4).for_each(|_| frame(true));
        // The least of a few: a frame that takes long sends the bands of the one before by themselves.
        let commits = |surfaces| (0..8).map(|_| count(&device, || frame(surfaces)).commits).min();
        assert_eq!(commits(false), commits(true), "pipelined: {is_pipelined}, in bands: {in_bands}");

        let shown = bytes(layer);
        for (x, y) in [(151, 111), (180, 127), (180, 128), (213, 157)] {
            let at = ((y * WIDTH + x) * 4) as usize;
            assert_eq!(green, shown[at..][..4], "pipelined: {is_pipelined}, in bands: {in_bands}, at {x}, {y}");
        }
        layers.gr_context.flush();
        let alone = count(&device, || surface().dispose());
        assert_eq!(1, alone.commits, "{alone:?}");
        target.dispose();
        layers.dispose();
    }
}

/// The same as on Ganesh (`metal/tests.rs` of its crate).
#[test]
fn pixels_of_a_surface_drawn_within_a_frame_are_sent_before_they_leave() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    let window = create_info(&layers.gpu, &layers.gr_context);
    pixels_within_a_frame::check(&layers.context, window, || layers.gr_context.flush_count());
    layers.dispose();
}

/// Whether nobody else has the picture.
fn is_only_holder(picture: &skia_safe::Picture) -> bool {
    // SAFETY: a handle of a picture is `repr(transparent)` over the pointer to the native picture, which begins
    // with its reference count.
    unsafe {
        let native = *(picture as *const skia_safe::Picture).cast::<*const skia_bindings::SkRefCntBase>();
        skia_bindings::C_SkRefCntBase_unique(native)
    }
}

/// The pictures of a frame go with the next frame to the threads, which destroy them: the render thread
/// only receives the answers. Where no frame follows, nothing is kept.
#[test]
fn the_bands_destroy_the_pictures_of_the_frame_before() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    for by_band in [true, false] {
        let layers = Layers::new(&device, SkiaFramePipelining::On);
        let target = window(&layers, WIDTH, HEIGHT);
        // Records a frame and returns its pictures.
        let frame = || {
            let mut pictures = Vec::new();
            let mut record = |source: CanvasSource| {
                let CanvasSource::Recorder { mut recorder, on_finished, .. } = source else { panic!("a recorder") };
                recorder.recording_canvas().expect("a canvas").clear(skia_safe::Color::GREEN);
                let picture = recorder.finish_recording_as_picture(None);
                pictures.extend(picture.clone());
                on_finished(picture);
            };
            if by_band {
                assert!(layers.surface.record_in_bands(None, &mut |_, source| record(source)));
            } else {
                record(layers.surface.begin_recorded_frame().expect("a recorded frame"));
            }
            assert!(layers.is_pending());
            pictures
        };
        let show = || {
            let mut context = target.create_drawing_context();
            layers.pipelined.blit(&mut *context);
            context.dispose();
            layers.gr_context.flush();
        };
        let first = frame();
        assert_eq!(if by_band { BANDS } else { 1 }, first.len());
        show();
        // The first frame is received, and its pictures wait in the threads until they are told to insert the
        // second one.
        let second = frame();
        assert!(!first.iter().any(is_only_holder), "by band: {by_band}: the render thread let go of a picture");
        show();
        layers.pipelined.complete_pending_frame();
        assert!(second.iter().all(is_only_holder), "by band: {by_band}: a picture is kept although no frame follows");
        target.dispose();
        // The end of the context waits for the threads.
        layers.dispose();
        assert!(first.iter().all(is_only_holder), "by band: {by_band}: the threads kept a picture");
    }
}

/// A target of `width` by `height` pixels on the context of the layers, filled with an opaque colour.
fn window(layers: &Layers, width: i32, height: i32) -> SurfaceRenderTarget {
    let info = SurfaceRenderTargetCreateInfo { width, height, ..create_info(&layers.gpu, &layers.gr_context) };
    let target = SurfaceRenderTarget::new(info);
    let mut context = target.create_drawing_context();
    context.clear(Colors::MAGENTA);
    context.dispose();
    target
}

#[test]
fn a_layer_that_covers_its_target_replaces_its_pixels_as_a_clear_and_a_blit_do() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    // A frame with transparent parts: what the layer replaces the target's pixels with includes them.
    layers.draw(|context| {
        context.clear(Colors::TRANSPARENT);
        draw_update(context);
    });
    layers.pipelined.complete_pending_frame();

    let replaced = window(&layers, WIDTH, HEIGHT);
    let mut context = replaced.create_drawing_context();
    assert!(layers.pipelined.blit_replacing(&mut *context), "the layer covers the target");
    context.dispose();

    let blended = window(&layers, WIDTH, HEIGHT);
    let mut context = blended.create_drawing_context();
    context.clear(Colors::TRANSPARENT);
    layers.pipelined.blit(&mut *context);
    context.dispose();

    let (replaced_bytes, blended_bytes) = (bytes(&replaced), bytes(&blended));
    assert!(replaced_bytes == blended_bytes, "the pixels of a clear and a blit");
    assert!(replaced_bytes.chunks_exact(4).any(|pixel| pixel[3] == 0), "transparent pixels are replaced too");
    replaced.dispose();
    blended.dispose();
    layers.dispose();
}

/// A window that held opaque pixels after the layer was drawn onto it under `transform`: with the
/// blit that replaces them, or with a clear and the blit over it.
fn window_with_the_layer(layers: &Layers, transform: Matrix, replacing: bool) -> Vec<u8> {
    let target = window(layers, WIDTH, HEIGHT);
    let mut context = target.create_drawing_context();
    context.set_transform(transform);
    if replacing {
        assert!(layers.pipelined.blit_replacing(&mut *context), "the layer covers the target");
    } else {
        context.clear(Colors::TRANSPARENT);
        layers.pipelined.blit(&mut *context);
    }
    // What is drawn after the layer (an overlay) is under the transform there was.
    let overlay = RoundedRect::from(Rect::new(10.0, 10.0, 20.0, 20.0));
    context.draw_rectangle(Some(&solid(0xff2563eb)), None, overlay, &BoxShadows::default());
    context.dispose();
    let shown = bytes(&target);
    target.dispose();
    shown
}

/// A frame with a transparent ground and shapes that are half transparent, at `scale`.
fn draw_translucent(scale: f64) -> impl Fn(&mut dyn IDrawingContextImpl) {
    move |context: &mut dyn IDrawingContextImpl| {
        context.set_transform(Matrix::create_scale(scale, scale));
        context.clear(Colors::TRANSPARENT);
        let shape = |x: f64, y: f64| RoundedRect::from_radius(Rect::new(x, y, 90.5, 60.5), 9.0);
        context.draw_rectangle(Some(&solid(0x80dc2626)), None, shape(12.0, 14.0), &BoxShadows::default());
        context.draw_rectangle(Some(&solid(0x4016a34a)), None, shape(60.0, 40.0), &BoxShadows::default());
        context.draw_ellipse(Some(&solid(0x01ffffff)), None, Rect::new(100.0, 80.0, 70.0, 50.0));
        context.set_transform(Matrix::IDENTITY);
    }
}

/// What the window shows is what a clear and the layer over it show, to the byte: under a layer that is
/// transparent and half transparent in places, at a scale that is not whole, and after a frame that
/// changed a part of the layer only.
#[test]
fn a_replaced_window_shows_the_layer_to_the_byte() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    let same = |what: &str, transform: Matrix| {
        layers.pipelined.complete_pending_frame();
        let replaced = window_with_the_layer(&layers, transform, true);
        let blended = window_with_the_layer(&layers, transform, false);
        let different = replaced.chunks_exact(4).zip(blended.chunks_exact(4)).filter(|(a, b)| a != b).count();
        assert_eq!(0, different, "{what}: pixels that differ");
        let count = |alpha: std::ops::RangeInclusive<u8>| {
            replaced.chunks_exact(4).filter(|pixel| alpha.contains(&pixel[3])).count()
        };
        assert!(count(0..=0) > 0 && count(1..=254) > 0, "{what}: the window is transparent and half transparent");
        replaced
    };

    layers.draw(draw_translucent(1.0));
    let whole = same("a transparent window", Matrix::IDENTITY);

    // A frame of some rows: the others are those of the frame before.
    layers.draw(draw_rows(150.0, 200.0, 0x80dc2626));
    let part = same("a frame of a part", Matrix::IDENTITY);
    let row = (WIDTH * 4) as usize;
    assert!(whole[..150 * row] == part[..150 * row], "the rows the frame did not change");
    assert!(whole[150 * row..200 * row] != part[150 * row..200 * row], "the rows it changed");

    layers.draw(draw_translucent(1.5));
    same("a window at a scale of 1.5", Matrix::create_scale(1.5, 1.5));
    layers.dispose();
}

/// While a window is resized its layer is of another size for a frame. The layer then replaces nothing
/// and draws nothing, and the clear and the blit that follow show it with nothing of the frame before.
#[test]
fn a_layer_of_another_size_than_the_window_leaves_it_to_the_clear() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    layers.draw(draw_translucent(1.0));
    layers.pipelined.complete_pending_frame();
    for (width, height) in [(WIDTH + 40, HEIGHT + 24), (WIDTH - 40, HEIGHT - 24), (WIDTH, HEIGHT + 1)] {
        let target = window(&layers, width, height);
        let mut context = target.create_drawing_context();
        assert!(!layers.pipelined.blit_replacing(&mut *context), "{width} by {height}");
        context.dispose();
        assert_eq!((255, 0, 255, 255), window_pixel(&target, width - 1, height - 1), "nothing is drawn");

        let mut context = target.create_drawing_context();
        context.clear(Colors::TRANSPARENT);
        layers.pipelined.blit(&mut *context);
        context.dispose();
        assert_eq!((0, 0, 0, 0), window_pixel(&target, width - 1, height - 1), "nothing of the frame before");
        assert_eq!(window_pixel(&layers.pipelined, 30, 30), window_pixel(&target, 30, 30), "the layer is shown");
        target.dispose();
    }
    layers.dispose();
}

fn window_pixel(target: &SurfaceRenderTarget, x: i32, y: i32) -> (u8, u8, u8, u8) {
    let snapshot = target.create_non_affined_snapshot();
    pixel(snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap(), x, y)
}

/// The canvas of a window has no colour space today. Should one get it, the layer is converted by the
/// fill as it is by the image: the same bytes with the colour space of the layer, with another transfer
/// function and with other primaries.
#[test]
fn a_replaced_window_with_a_colour_space_shows_the_layer_as_the_blit_does() {
    use skia_safe::{AlphaType, ColorSpace, ImageInfo};
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    layers.draw(draw_translucent(1.0));
    layers.pipelined.complete_pending_frame();
    let shown = |space: Option<ColorSpace>, replacing: bool| {
        let info = ImageInfo::new((WIDTH, HEIGHT), ColorType::BGRA8888, AlphaType::Premul, space);
        let mut target = layers
            .gr_context
            .with_recorder(|recorder| surfaces::render_target(recorder, &info, skia_safe::gpu::Mipmapped::No, None, None))
            .expect("a target with the colour space");
        let canvas = target.canvas();
        canvas.clear(skia_safe::Color::MAGENTA);
        if replacing {
            assert!(layers.surface.blit_replacing(canvas));
        } else {
            canvas.clear(skia_safe::Color::TRANSPARENT);
            layers.surface.blit(canvas);
        }
        let image = layers.gr_context.snapshot_to_raster(&mut target).expect("the target can be read back");
        image.peek_pixels().and_then(|pixels| pixels.bytes().map(<[u8]>::to_vec)).expect("its pixels")
    };
    let spaces = [
        ("none", None),
        ("sRGB", Some(ColorSpace::new_srgb())),
        ("linear", Some(ColorSpace::new_srgb_linear())),
        ("other primaries", Some(ColorSpace::new_srgb().with_color_spin())),
    ];
    let untagged = shown(None, true);
    for (name, space) in spaces {
        let converts = space.as_ref().is_some_and(|space| !space.is_srgb());
        let replaced = shown(space.clone(), true);
        assert!(replaced == shown(space, false), "{name}: the fill and the blit");
        assert_eq!(converts, replaced != untagged, "{name}: the layer is converted");
    }
    layers.dispose();
}

/// How long the GPU works on a frame of a window of 2560 by 1640 pixels, with the layer drawn onto the
/// window as an image that replaces it (which reads the window) and as the fill (which does not), in
/// turns. For a report; run it alone:
/// `cargo test -p ferroui-skia-graphite --features metal --release -- --ignored --nocapture gpu_time_of`.
#[test]
#[ignore = "prints times of the GPU"]
fn gpu_time_of_a_window_frame() {
    use skia_safe::{BlendMode, Paint, SamplingOptions, TileMode};
    const WINDOW: (i32, i32) = (2560, 1640);
    const VIDEO: (i32, i32) = (1920, 1080);
    const FRAMES: usize = 120;
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let gpu = crate::metal::SkiaMetalGpu::new(device.clone(), None, None);
    let gr_context = gpu.gr_context();
    let info = skia_safe::ImageInfo::new(WINDOW, ColorType::BGRA8888, skia_safe::AlphaType::Premul, None);
    let surface = || {
        gr_context
            .with_recorder(|recorder| surfaces::render_target(recorder, &info, skia_safe::gpu::Mipmapped::No, None, None))
            .expect("a surface")
    };
    let (mut layer, mut window) = (surface(), surface());
    let pixels = vec![0x7f_u8; (VIDEO.0 * VIDEO.1 * 4) as usize];
    let picture = || {
        let info = skia_safe::ImageInfo::new(VIDEO, ColorType::BGRA8888, skia_safe::AlphaType::Opaque, None);
        skia_safe::images::raster_from_data(&info, skia_safe::Data::new_copy(&pixels), (VIDEO.0 * 4) as usize)
            .expect("a picture")
    };
    let mut frame = |index: usize, video: bool, fill: bool| {
        let picture = video.then(&picture);
        count(&device, || {
            let canvas = layer.canvas();
            if let Some(picture) = picture {
                let picture = gr_context.drawable_image(&picture, false);
                canvas.draw_image(&picture, (320.0, 280.0), None);
            } else {
                let mut paint = Paint::default();
                paint.set_color(skia_safe::Color::from_rgb(index as u8, 90, 200));
                canvas.draw_rect(skia_safe::Rect::from_xywh(100.0, 100.0, 200.0, 24.0), &paint);
            }
            let image = surfaces::as_image(&layer).expect("the image of the layer");
            let canvas = window.canvas();
            let mut paint = Paint::default();
            paint.set_blend_mode(BlendMode::Src);
            if fill {
                paint.set_shader(image.to_shader((TileMode::Clamp, TileMode::Clamp), SamplingOptions::default(), None));
                canvas.draw_paint(&paint);
            } else {
                canvas.draw_image(&image, (0.0, 0.0), Some(&paint));
            }
            drop(image);
            gr_context.flush();
        })
        .gpu_seconds
    };
    for video in [false, true] {
        (0..40).for_each(|index| {
            frame(index, video, index % 2 == 0);
        });
        let (mut images, mut fills) = (Vec::new(), Vec::new());
        for index in 0..FRAMES {
            images.push(frame(index, video, false));
            fills.push(frame(index, video, true));
        }
        let median = |times: &mut Vec<f64>| {
            times.sort_by(f64::total_cmp);
            (times[FRAMES / 2] * 1e6, times[FRAMES / 10] * 1e6, times[FRAMES * 9 / 10] * 1e6)
        };
        let what = if video { "a video of 1920 by 1080" } else { "a small change" };
        println!("GPU time of a frame with {what}, in microseconds (median, tenth and ninetieth of {FRAMES}):");
        println!("  the layer as an image: {:?}", median(&mut images));
        println!("  the layer as a fill:   {:?}", median(&mut fills));
    }
}

/// What a window's target held is not read when the layer replaces all of it: a tile-based GPU reads
/// the whole target into its tiles for a pass that begins with its pixels.
#[test]
fn a_target_the_layer_replaces_is_not_read() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    layers.draw(draw_scene);
    layers.pipelined.complete_pending_frame();
    let target = window(&layers, WIDTH, HEIGHT);
    layers.gr_context.flush();

    let frame = |replacing: bool| {
        let work = count(&device, || {
            let mut context = target.create_drawing_context();
            if replacing {
                assert!(layers.pipelined.blit_replacing(&mut *context), "the layer covers the target");
            } else {
                layers.pipelined.blit(&mut *context);
            }
            context.dispose();
            layers.gr_context.flush();
        });
        assert_eq!(1, work.passes.len(), "the draw of the layer is one pass: {work:?}");
        assert_eq!((WIDTH as usize, HEIGHT as usize), (work.passes[0].width, work.passes[0].height));
        work.passes[0]
    };
    assert_eq!(Load::Load, frame(false).load, "a layer that is blended needs the pixels under it");
    let replacing = frame(true);
    assert_eq!(Load::DontCare, replacing.load, "a layer that replaces every pixel needs none of them");
    assert_eq!(1, replacing.samples);

    target.dispose();
    layers.dispose();
}

/// An ordinary layer that is drawn in every frame goes onto the window as the texture it is: the frame is one pass onto the layer and one onto the
/// window, in either form of the blit, and the layer is not copied for it. What is drawn on the layer afterwards is not in the window.
#[test]
fn an_ordinary_layer_is_drawn_onto_the_window_without_a_copy_of_it() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::Adaptive);
    let layer = &layers.ordinary;
    let target = window(&layers, WIDTH, HEIGHT);
    let submit = || {
        layers.gr_context.flush();
        assert!(layers.gr_context.shared_context().expect("the context is alive").lock().submit_and_wait());
    };
    let fill = |color: u32| {
        let mut context = layer.create_drawing_context();
        context.clear(Color::from_uint32(color));
        context.dispose();
    };
    for replacing in [false, true] {
        let frame = |color: u32| {
            fill(color);
            let mut context = target.create_drawing_context();
            if replacing {
                assert!(layer.blit_replacing(&mut *context), "the layer covers the target");
            } else {
                layer.blit(&mut *context);
            }
            context.dispose();
        };
        (0..4).for_each(|_| {
            frame(0xff2060c0);
            submit();
        });
        let work = count(&device, || {
            frame(0xff2060c0);
            submit();
        });
        assert_eq!(0, work.copies, "the layer is copied, replacing: {replacing}: {work:?}");
        assert_eq!(2, work.passes.len(), "replacing: {replacing}: {work:?}");
        assert!(work.textures.is_empty(), "replacing: {replacing}: {work:?}");
        fill(0xffc02010);
        submit();
        assert_eq!((0x20, 0x60, 0xc0, 0xff), window_pixel(&target, 100, 100), "replacing: {replacing}");
        // The layer is drawn on again before the GPU has the frame.
        frame(0xffc02010);
        fill(0xff108030);
        submit();
        assert_eq!((0xc0, 0x20, 0x10, 0xff), window_pixel(&target, 100, 100), "replacing: {replacing}");
    }
    target.dispose();
    layers.dispose();
}

/// A frame of a window as the compositor draws it: the layer the target's context makes, the rows that
/// change on it, the layer onto the target. Drawn directly it is two passes, one onto the layer, which
/// reads what the layer holds, and one onto the window, which reads nothing of it; one command buffer;
/// and it makes neither a texture nor a buffer once the frames before it have made them.
#[test]
fn a_direct_frame_of_a_window_is_two_passes_and_makes_nothing_new() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let size = PixelSize::new(WIDTH, HEIGHT);
    // SAFETY: the device is valid; the texture is released below, when nothing draws onto it any more.
    let texture = unsafe { create_texture(device.device, WIDTH as usize, HEIGHT as usize) };
    let surface: std::sync::Arc<dyn IPlatformRenderSurface> =
        std::sync::Arc::new(TextureSurface { texture: texture as usize, size, presented: Default::default(), waits: Waits::default() });
    let gpu = crate::metal::SkiaMetalGpu::new(device.clone(), None, None);
    let gr_context = gpu.gr_context();
    let context = ferroui_skia_core::SkiaContext::new(Some(gpu));
    let render_target = context.create_render_target(std::slice::from_ref(&surface));
    let scene_info = RenderTargetSceneInfo::new(size, 1.0, CompositionTransparencyLevel::None);
    let layer: RefCell<Option<Rc<dyn IDrawingContextLayerImpl>>> = RefCell::new(None);

    let frame = |row: f64| {
        let (mut target, _) = render_target.create_drawing_context(&scene_info);
        let layer = layer.borrow_mut().get_or_insert_with(|| target.create_layer(size)).clone();
        let mut frame = layer.create_drawing_context();
        frame.push_clip(Rect::new(0.0, row, WIDTH as f64, 24.0));
        frame.clear(Colors::TRANSPARENT);
        let bar = RoundedRect::from_radius(Rect::new(8.5, row + 4.0, 200.0, 16.0), 4.0);
        frame.draw_rectangle(Some(&gradient()), None, bar, &BoxShadows::default());
        frame.pop_clip();
        frame.dispose();
        assert!(layer.blit_replacing(&mut *target), "the layer covers the window");
        target.dispose();
        let context = gr_context.shared_context().expect("the context is alive");
        assert!(context.lock().submit_and_wait());
    };
    (0..24).for_each(|index| frame(f64::from(index) * 4.0));

    let work = count(&device, || frame(16.0));
    let passes: Vec<_> = work.passes.iter().map(|pass| (pass.texture == texture as usize, pass.load)).collect();
    assert_eq!(vec![(false, Load::Load), (true, Load::DontCare)], passes, "{work:?}");
    // The wait of the test submits as well, with nothing to run.
    assert!(work.commits <= 2, "{work:?}");
    assert!(work.textures.is_empty() && work.buffers.is_empty(), "{work:?}");

    if let Some(layer) = layer.take() {
        layer.dispose();
    }
    render_target.dispose();
    context.dispose();
    drop(gr_context);
    // SAFETY: balances the +1 of `newTextureWithDescriptor:`; Skia no longer references the texture.
    unsafe { send(texture, sel(b"release\0")) };
}

#[test]
fn a_layer_that_does_not_cover_its_target_is_cleared_and_blitted_as_before() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    layers.draw(draw_scene);
    layers.pipelined.complete_pending_frame();

    // A larger target, and a target with a clip.
    let larger = window(&layers, WIDTH + 16, HEIGHT);
    let mut context = larger.create_drawing_context();
    assert!(!layers.pipelined.blit_replacing(&mut *context));
    context.dispose();
    let clipped = window(&layers, WIDTH, HEIGHT);
    let mut context = clipped.create_drawing_context();
    context.push_clip(Rect::new(0.0, 0.0, 10.0, 10.0));
    assert!(!layers.pipelined.blit_replacing(&mut *context));
    context.pop_clip();
    context.dispose();

    larger.dispose();
    clipped.dispose();
    layers.dispose();
}

/// A frame that changes the rows from `top` to `bottom` only: what it draws is clipped to them, as
/// the compositor clips a frame to its dirty area.
fn draw_rows(top: f64, bottom: f64, color: u32) -> impl Fn(&mut dyn IDrawingContextImpl) {
    move |context: &mut dyn IDrawingContextImpl| {
        let rows = Rect::new(0.0, top, WIDTH as f64, bottom - top);
        context.push_clip(rows);
        context.clear(Colors::TRANSPARENT);
        let brush = solid(color);
        let rect = RoundedRect::from(Rect::new(20.0, top + 2.0, 120.0, 40.0));
        context.draw_rectangle(Some(&brush), None, rect, &BoxShadows::default());
        context.pop_clip();
    }
}

#[test]
fn a_frame_that_changes_one_band_plays_that_band_and_keeps_the_others() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    layers.draw(draw_scene);

    // A change in the top band, then in the bottom band, then in both, frame after frame, each frame told the rows
    // it changes: the bands it does not touch keep what the frames before drew.
    let frames: [(f64, f64, u32); 4] =
        [(10.0, 60.0, 0xFF2563EB), (150.0, 200.0, 0xFFDC2626), (100.0, 160.0, 0xFF16A34A), (12.0, 58.0, 0xFF9333EA)];
    for (frame, (top, bottom, color)) in frames.into_iter().enumerate() {
        layers.pipelined.set_frame_dirty_rows(Some((top as i32 - 1, bottom as i32 + 1)));
        layers.draw(draw_rows(top, bottom, color));
        layers.assert_same_pixels(&format!("frame {frame} of rows {top} to {bottom}"));
    }
    // And a frame without rows plays every band.
    layers.draw(draw_update);
    layers.assert_same_pixels("a frame of every band");
    layers.dispose();
}


/// Frames that change rows of one band only and are late are played in bands of their own inside those rows
/// (section 9.146): each draws the shapes in its rows, and together they show what the ordinary layer shows,
/// recorded as one picture and recorded band by band.
#[test]
fn the_rows_of_late_frames_are_drawn_in_bands_of_their_own_and_show_the_same() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    layers.draw(draw_scene);
    let whole = layers.surface.band_clips();
    assert_eq!(whole.len(), 2);

    // The rows of the upper band without its first and its last two.
    let rows = (2, HEIGHT / 2 - 2);
    let micros = std::time::Duration::from_micros;
    let clips = layers.surface.band_clips_after_late_frames(rows, micros(14_200), micros(14_400));
    assert_eq!(clips.len(), 2, "{clips:?}");
    assert_eq!((clips[0].1.top(), clips[1].1.bottom()), (0, HEIGHT / 2), "inside the upper band");
    assert_eq!(clips[0].1.bottom(), clips[1].1.top());

    // Lines of small boxes over a gradient, all inside the rows; a line crosses the row the bands meet at.
    let lines: Vec<Rect> = (0..12 * 20)
        .map(|index| Rect::new(8.0 + f64::from(index % 20) * 15.0, 3.0 + f64::from(index / 20) * 10.0, 12.0, 8.0))
        .collect();
    let draw_lines = |context: &mut dyn IDrawingContextImpl, strip: Option<ferroui_rendering_contracts::platform::LtrbRect>| -> usize {
        let area = Rect::new(0.0, f64::from(rows.0), f64::from(WIDTH), f64::from(rows.1 - rows.0));
        context.push_clip(area);
        context.clear(Colors::TRANSPARENT);
        let none = BoxShadows::default();
        context.draw_rectangle(Some(&gradient()), None, RoundedRect::from(area), &none);
        let brush = solid(0xFF0F766E);
        let mut drawn = 0;
        for line in &lines {
            if strip.is_none_or(|strip| line.y < strip.bottom && line.y + line.height > strip.top) {
                context.draw_rectangle(Some(&brush), None, RoundedRect::from_radius(*line, 2.0), &none);
                drawn += 1;
            }
        }
        context.pop_clip();
        drawn
    };

    // One picture for the bands.
    layers.draw_ordinary_in_clips(&clips, true, &|context| {
        draw_lines(context, None);
    });
    layers.pipelined.set_frame_dirty_rows(Some(rows));
    let mut drawing_context = layers.pipelined.create_drawing_context();
    draw_lines(&mut *drawing_context, None);
    drawing_context.dispose();
    layers.assert_same_pixels("a picture of the rows, in bands of their own");

    // A picture for each band, over the scene again.
    layers.draw(draw_scene);
    layers.draw_ordinary_in_clips(&clips, true, &|context| {
        draw_lines(context, None);
    });
    let mut drawn = Vec::new();
    let handled = layers.pipelined.record_in_bands(Some(rows), &mut |bounds, context| {
        drawn.push(draw_lines(context, Some(bounds)));
    });
    assert!(handled);
    assert_eq!(drawn.len(), 2, "a picture for each band");
    let most = drawn.iter().copied().max().unwrap_or_default();
    assert!(most * 10 <= lines.len() * 6, "{drawn:?} of {} boxes: about half in each band", lines.len());
    assert!(drawn.iter().sum::<usize>() <= lines.len() + 20, "{drawn:?}: one line in both at most");
    layers.assert_same_pixels("a picture for each band of the rows");

    // The bands of whole frames are where they were.
    assert_eq!(layers.surface.band_clips(), whole);
    layers.draw(draw_scene);
    layers.assert_same_pixels("a whole frame after them");
    layers.dispose();
}

#[test]
fn bands_inserted_from_deferred_canvases_in_completion_order_show_the_frames() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    for bands in [2, 4] {
        let layers = Layers::with_bands(&device, SkiaFramePipelining::On, bands);
        // Before the first pipelined frame makes the threads.
        layers.gr_context.set_band_insert_for_tests(crate::graphite::BandInsert::Deferred);
        // The scene has antialiased edges and text across the rows the bands meet at; each band is its own
        // recording (on a deferred canvas of the layer's size under the band's clip), so a pixel at an edge may
        // differ as between any two clipped frames (the module's note): at most a row of them, by a few steps.
        layers.draw(draw_scene);
        layers.assert_pixels_within(&format!("the first frame in {bands} bands"), WIDTH as usize * (bands - 1), 8);
        layers.draw(draw_update);
        layers.draw(draw_update);
        layers.assert_pixels_within(&format!("the third frame in {bands} bands"), WIDTH as usize * (bands - 1), 8);
        layers.dispose();
    }
}

/// Shapes that cross every row where the bands meet, antialiased: a stroked line from the top to the bottom of
/// the layer, rounded rectangles and ellipses across each edge of 2 and 4 bands, a wide stroke, and text.
fn draw_shapes_across_the_band_edges(context: &mut dyn IDrawingContextImpl) {
    context.clear(Colors::WHITE);
    context.draw_line(
        Some(&ImmutablePen::from_uint32(0xff008040, 2.0)),
        Point::new(4.0, 6.0),
        Point::new(316.0, 250.0),
    );
    context.draw_line(
        Some(&ImmutablePen::from_uint32(0xff400080, 9.0)),
        Point::new(300.0, 2.0),
        Point::new(20.0, 254.0),
    );
    for (index, edge) in [64.0, 128.0, 192.0].into_iter().enumerate() {
        let left = 10.0 + index as f64 * 100.0;
        context.draw_ellipse(
            Some(&solid(0xc0e04020)),
            Some(&ImmutablePen::from_uint32(0xff000000, 1.5)),
            Rect::new(left, edge - 21.25, 70.0, 43.5),
        );
        context.draw_rectangle(
            Some(&solid(0xff2060c0)),
            Some(&ImmutablePen::from_uint32(0xff102030, 3.0)),
            RoundedRect::from_radius(Rect::new(left + 30.5, edge - 9.75, 52.0, 19.5), 7.0),
            &BoxShadows::default(),
        );
        if let Some(run) = glyph_run("Hxgjpqy", 22.0, Point::new(left, edge + 7.0)) {
            context.draw_glyph_run(Some(&solid(0xff101010)), &run);
        }
    }
}

/// A shape that crosses a band edge is drawn by the bands of the pipelined layer as the bands of the reference
/// draw it, each in a recording of its own and bounded to its rows ([`Layers::draw`]), in both insertion orders
/// (#1363): on a canvas of the band's size such shapes differed along their whole length on Graphite Vulkan, and a
/// band whose draws reached a row across its clip made the frame depend on the order of the insertions.
#[test]
fn bands_draw_the_shapes_across_their_edges_as_the_bands_of_the_reference() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    use crate::graphite::BandInsert;
    for insert in [BandInsert::Ordered, BandInsert::Deferred] {
        for bands in [2, 4] {
            let layers = Layers::with_bands(&device, SkiaFramePipelining::On, bands);
            layers.gr_context.set_band_insert_for_tests(insert);
            let scenes: [(&str, &dyn Fn(&mut dyn IDrawingContextImpl)); 2] =
                [("shapes across the edges", &draw_shapes_across_the_band_edges), ("the scene", &draw_scene)];
            for (name, scene) in scenes {
                layers.draw(scene);
                layers.pipelined.complete_pending_frame();
                let what = format!("{insert:?}: {name} in {bands} bands against the reference bands");
                layers.assert_pixels_within(&what, WIDTH as usize * (bands - 1), 8);
            }
            layers.dispose();
        }
    }
}

/// A band of the pipelined layer writes no pixel outside its rows, in both insertion orders: a frame whose dirty
/// rows are those of one band plays that band alone, on a layer filled with a colour the scene does not draw.
#[test]
fn a_pipelined_band_writes_no_pixel_outside_its_rows() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    use crate::graphite::BandInsert;
    let fill = |context: &mut dyn IDrawingContextImpl| context.clear(Color::from_uint32(0xff00ff00));
    for insert in [BandInsert::Ordered, BandInsert::Deferred] {
        for bands in [2, 4] {
            let layers = Layers::with_bands(&device, SkiaFramePipelining::On, bands);
            layers.gr_context.set_band_insert_for_tests(insert);
            for (index, clip) in layers.surface.band_clips() {
                let mut drawing_context = layers.pipelined.create_drawing_context();
                fill(&mut *drawing_context);
                drawing_context.dispose();
                layers.pipelined.complete_pending_frame();
                let before = bytes(&layers.pipelined);
                layers.pipelined.set_frame_dirty_rows(Some((clip.top, clip.bottom)));
                let mut drawing_context = layers.pipelined.create_drawing_context();
                draw_scene(&mut *drawing_context);
                drawing_context.dispose();
                layers.pipelined.complete_pending_frame();
                let after = bytes(&layers.pipelined);
                let outside: Vec<_> = before
                    .chunks_exact(4)
                    .zip(after.chunks_exact(4))
                    .enumerate()
                    .map(|(pixel, (a, b))| ((pixel % WIDTH as usize) as i32, (pixel / WIDTH as usize) as i32, a, b))
                    .filter(|(_, y, a, b)| (*y < clip.top || *y >= clip.bottom) && a != b)
                    .map(|(x, y, a, b)| (x, y, a.to_vec(), b.to_vec()))
                    .take(12)
                    .collect();
                let rows = (clip.top, clip.bottom);
                let what = format!("{insert:?}, band {index} of {bands} (rows {rows:?})");
                assert!(outside.is_empty(), "{what} wrote outside: {outside:?}");
            }
            layers.dispose();
        }
    }
}

/// The two insertion orders show the same frame: each band is bounded to its rows at the insertion, so no pixel
/// depends on which band went in last.
#[test]
fn ordered_and_completion_order_bands_show_the_same_frame() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    use crate::graphite::BandInsert;
    for bands in [2, 4] {
        let ordered = Layers::with_bands(&device, SkiaFramePipelining::On, bands);
        ordered.gr_context.set_band_insert_for_tests(BandInsert::Ordered);
        let completion = Layers::with_bands(&device, SkiaFramePipelining::On, bands);
        completion.gr_context.set_band_insert_for_tests(BandInsert::Deferred);
        for scene in [&draw_scene as &dyn Fn(&mut dyn IDrawingContextImpl), &draw_shapes_across_the_band_edges] {
            for layers in [&ordered, &completion] {
                let mut drawing_context = layers.pipelined.create_drawing_context();
                scene(&mut *drawing_context);
                drawing_context.dispose();
                layers.pipelined.complete_pending_frame();
            }
            let (one, other) = (bytes(&ordered.pipelined), bytes(&completion.pipelined));
            let different = one.chunks_exact(4).zip(other.chunks_exact(4)).filter(|(a, b)| a != b).count();
            assert_eq!(different, 0, "{bands} bands: pixels that differ between the insertion orders");
        }
        ordered.dispose();
        completion.dispose();
    }
}

/// Blurred shadows across the rows where 2 and 4 bands meet: a small blur and one that reaches far across the
/// edges.
fn draw_shadows_across_the_band_edges(blur: f64) -> impl Fn(&mut dyn IDrawingContextImpl) {
    move |context: &mut dyn IDrawingContextImpl| {
        context.clear(Colors::WHITE);
        let shadow = BoxShadows::parse(&format!("3 5 {blur} 2 #b0000000")).unwrap();
        for (index, edge) in [64.0, 128.0, 192.0].into_iter().enumerate() {
            let left = 20.0 + index as f64 * 100.0;
            context.draw_rectangle(
                Some(&solid(0xfff0f0f0)),
                None,
                RoundedRect::from_radius(Rect::new(left, edge - 14.5, 60.0, 29.0), 6.0),
                &shadow,
            );
        }
    }
}

/// A blurred shadow that crosses a band edge is drawn as the bands of the reference draw it (each bounded to its
/// rows, [`Layers::draw`]), in the default order and in completion order, whether its blur is small or reaches far
/// across the edges.
#[test]
fn blurred_shadows_across_the_band_edges_are_drawn_as_on_the_ordinary_layer() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    for insert in [crate::graphite::BandInsert::Ordered, crate::graphite::BandInsert::Deferred] {
        for (bands, blur) in [(2, 6.0), (4, 6.0), (2, 40.0), (4, 40.0)] {
            let layers = Layers::with_bands(&device, SkiaFramePipelining::On, bands);
            layers.gr_context.set_band_insert_for_tests(insert);
            layers.draw(draw_shadows_across_the_band_edges(blur));
            let what = format!("{insert:?}: shadows blurred by {blur} across the edges of {bands} bands");
            layers.assert_pixels_within(&what, WIDTH as usize * (bands - 1), 8);
            // A frame after it, on what the first left.
            layers.draw(draw_update);
            layers.assert_pixels_within(&format!("{what}, then an update"), WIDTH as usize * (bands - 1), 8);
            layers.dispose();
        }
    }
}

/// Recording a pipelined frame one band at a time (`IDrawingContextLayerImpl::record_in_bands`,
/// #1364) produces the same pixels as recording a whole-frame picture while only invoking
/// draws that intersect each band's strip.
#[test]
fn per_band_recording_matches_whole_frame_pixels_and_culls_out_of_band_draws() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let draw_rects = |context: &mut dyn IDrawingContextImpl, strip: Option<ferroui_rendering_contracts::platform::LtrbRect>| {
        if let Some(strip) = strip {
            context.push_clip(strip.to_rect());
        }
        context.clear(Colors::WHITE);
        let rects = [
            (Rect::new(10.0, 12.0, 200.0, 36.0), 0xFF2563EB),
            (Rect::new(20.0, 74.0, 220.0, 38.0), 0xFFDC2626),
            (Rect::new(30.0, 138.0, 210.0, 38.0), 0xFF16A34A),
            (Rect::new(40.0, 202.0, 200.0, 38.0), 0xFF9333EA),
            // A shape spanning two band seams.
            (Rect::new(250.0, 40.0, 40.0, 180.0), 0xFFD97706),
        ];
        for (rect, color) in rects {
            let intersects = strip.is_none_or(|s| rect.y < s.bottom + 1.0 && rect.y + rect.height > s.top - 1.0);
            if intersects {
                context.draw_rectangle(Some(&solid(color)), None, RoundedRect::from(rect), &BoxShadows::default());
            }
        }
        if strip.is_some() {
            context.pop_clip();
        }
    };

    for bands in [2, 4] {
        let layers = Layers::with_bands(&device, SkiaFramePipelining::On, bands);
        let mut bands_drawn = 0usize;
        let handled = layers.pipelined.record_in_bands(None, &mut |band_bounds, context| {
            bands_drawn += 1;
            draw_rects(context, Some(band_bounds));
        });
        assert!(handled, "{bands} bands: record_in_bands must handle a pipelined frame");
        assert_eq!(bands_drawn, bands, "{bands} bands: expected one recording pass per band");

        layers.draw_ordinary_in_clips(&layers.surface.band_clips(), true, &|ctx| draw_rects(ctx, None));
        layers.assert_same_pixels(&format!("{bands} bands: per-band recording"));

        // A partial dirty-rows update should only invoke the intersecting bands and preserve the rest.
        if bands == 4 {
            let mut dirty_bands_drawn = 0usize;
            let update = |context: &mut dyn IDrawingContextImpl, strip: Option<ferroui_rendering_contracts::platform::LtrbRect>| {
                if let Some(strip) = strip {
                    context.push_clip(strip.to_rect());
                }
                context.draw_rectangle(
                    Some(&solid(0xFF0EA5E9)),
                    None,
                    RoundedRect::from(Rect::new(80.0, 90.0, 120.0, 80.0)),
                    &BoxShadows::default(),
                );
                if strip.is_some() {
                    context.pop_clip();
                }
            };
            let handled_partial = layers.pipelined.record_in_bands(Some((80, 175)), &mut |band_bounds, context| {
                dirty_bands_drawn += 1;
                update(context, Some(band_bounds));
            });
            assert!(handled_partial, "4 bands partial dirty rows must be handled");
            assert_eq!(dirty_bands_drawn, 2, "rows 80..175 span bands 1 and 2 only");
            let dirty_clips: Vec<_> =
                layers.surface.band_clips().into_iter().filter(|(_, c)| c.bottom > 80 && c.top < 175).collect();
            layers.draw_ordinary_in_clips(&dirty_clips, true, &|ctx| update(ctx, None));
            layers.assert_same_pixels("4 bands: partial dirty-rows per-band recording");
        }
        layers.dispose();
    }
}
