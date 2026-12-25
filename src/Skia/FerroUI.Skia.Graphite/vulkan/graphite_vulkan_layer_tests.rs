//! The pipelined frame layer on Graphite Vulkan (#1365, part 3) against an ordinary layer of the
//! same context, on the Vulkan implementation of the machine (lavapipe in the CI job
//! `graphite-vulkan.yml`).
//!
//! On Vulkan the band threads draw on no shared target: each band is a recording of its own, on a
//! deferred canvas of the layer's size under the band's clip, which its insertion places on the
//! layer's image bounded to the band's rows (`fTargetClip`), in the default order or in completion
//! order. The frames are compared with the true frame: an ordinary layer drawing the same frame in one
//! recording with no band clip, within the tolerance of the Metal tests (at most a row of pixels per
//! band edge, by at most [`STEP`]).
//!
//! What the first runs on lavapipe showed (`diagnostic_where_the_frames_of_lavapipe_differ`): the
//! ordinary path draws a frame the same way twice, band by band and in one recording, and a pipelined
//! layer of one band matches the ordinary layer exactly. With 2 and 4 bands on canvases of the band's
//! size, the shapes that cross a band edge (the stroked line across the layer, a rounded rectangle)
//! were antialiased up to 19 steps apart along the whole shape; the canvases have the layer's size
//! since, so that such a shape is cut by the clip inside the target, as on the ordinary layer. And the
//! ordinary layer drawn band by band depended on the order of its bands at two pixels per edge: a band of
//! the scene wrote one pixel across its integer clip that is not antialiased
//! (`diagnostic_what_a_band_writes_outside_its_rows`), so the band drawn last won it. That is why the
//! insertion bounds each band to its rows, and why the reference is one recording.
//!
//! Without a Vulkan loader or device the tests print why they do nothing and pass; with
//! `FERROUI_VULKAN_TEST_REQUIRE=1` they fail instead.

use super::GraphiteVulkanSkiaGpu;
use crate::graphite::{GraphiteGrContext, PipelinedLayerSurface};
use ferroui_skia_core::gpu::{ISkiaGpu, ISkiaGrContext};
use ferroui_skia_core::{
    GlyphRunImpl, ISkiaApiLeaseFeature, ImmutableBitmap, SkiaFramePipelining, SurfaceRenderTarget,
    SurfaceRenderTargetCreateInfo, TextRenderingSettings,
};
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::text_formatting::GlyphInfo;
use ferroui_base::media::{BoxShadows, Colors};
use ferroui_base::platform::{
    IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, IOptionalFeatureProvider, IPlatformGraphics,
    IPlatformRenderInterfaceContext,
};
use ferroui_base::{PixelSize, Point, Rect, RoundedRect, Vector};
use ferroui_vulkan::ash::{self, vk};
use ferroui_vulkan::{
    IVulkanPlatformGraphicsContext, VkGetInstanceProcAddressDelegate, VulkanInstanceCreationOptions, VulkanOptions,
    VulkanPlatformGraphics, VulkanPlatformSpecificOptions,
};
use std::any::TypeId;
use std::ffi::CString;
use std::rc::Rc;
use std::sync::Arc;

#[path = "../../FerroUI.Skia.Core/unit_tests/moved_scenes.rs"]
mod moved_scenes;

const WIDTH: i32 = 320;
const HEIGHT: i32 = 256;

/// By how much a channel of a pixel may differ between the pipelined and the ordinary layer, as on Metal
/// (`gpu/metal/tests/pipelined_frames.rs`).
const STEP: u8 = 8;

fn skip(reason: &str) {
    if std::env::var("FERROUI_VULKAN_TEST_REQUIRE").is_ok_and(|value| value == "1") {
        panic!("{reason} (FERROUI_VULKAN_TEST_REQUIRE=1)");
    }
    eprintln!("passed over: {reason}");
}

fn loader() -> Result<VkGetInstanceProcAddressDelegate, String> {
    // SAFETY: the library that is opened is the Vulkan loader, whose initialisation has no
    // preconditions.
    let entry = unsafe { ash::Entry::load() }.map_err(|error| format!("no Vulkan loader: {error}"))?;
    let entry = Arc::new(entry);
    Ok(Arc::new(move |instance: isize, name: &str| {
        let Ok(name) = CString::new(name) else { return 0 };
        // SAFETY: the name is a zero-terminated string and the instance is null or an instance of
        // this loader, which the entry keeps open.
        let address = unsafe {
            (entry.static_fn().get_instance_proc_addr)(vk::Handle::from_raw(instance as u64), name.as_ptr())
        };
        address.map_or(0, |address| address as usize as isize)
    }))
}

/// A Vulkan context of the machine without a window system, the Graphite GPU of its device and the
/// Skia context of the GPU, which disposes the GPU (and the Vulkan context with it) when it is disposed.
fn graphite_gpu() -> Option<(ferroui_skia_core::SkiaContext, Rc<GraphiteVulkanSkiaGpu>)> {
    let loader = match loader() {
        Ok(loader) => loader,
        Err(reason) => {
            skip(&reason);
            return None;
        }
    };
    let platform_options =
        VulkanPlatformSpecificOptions { get_proc_address_delegate: Some(loader), ..Default::default() };
    let mut options = VulkanOptions {
        vulkan_instance_creation_options: VulkanInstanceCreationOptions {
            application_name: Some("ferroui-skia Graphite Vulkan tests".to_string()),
            require_surface_extension: false,
            ..Default::default()
        },
        ..Default::default()
    };
    options.vulkan_device_creation_options.require_swapchain_extension = false;
    let Some(graphics) = VulkanPlatformGraphics::try_create(&options, platform_options) else {
        skip("the Vulkan implementation has no instance or no device");
        return None;
    };
    let context = graphics.create_context();
    let features: &dyn IOptionalFeatureProvider = &*context;
    let vulkan = features.try_get::<dyn IVulkanPlatformGraphicsContext>().expect("the context is a Vulkan context");
    let Some(gpu) = GraphiteVulkanSkiaGpu::try_new(vulkan, None) else {
        skip("Skia makes no Graphite context for the device");
        return None;
    };
    let skia_gpu: Rc<dyn ISkiaGpu> = gpu.clone();
    Some((ferroui_skia_core::SkiaContext::new(Some(skia_gpu)), gpu))
}

fn create_info(
    gpu: &Rc<dyn ISkiaGpu>,
    gr_context: &Rc<GraphiteGrContext>,
    width: i32,
    height: i32,
) -> SurfaceRenderTargetCreateInfo {
    SurfaceRenderTargetCreateInfo {
        width,
        height,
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

/// An ordinary layer and a pipelined layer of one Graphite Vulkan context.
struct Layers {
    gpu: Rc<GraphiteVulkanSkiaGpu>,
    gr_context: Rc<GraphiteGrContext>,
    size: (i32, i32),
    ordinary: SurfaceRenderTarget,
    /// The band reference: the frame drawn band by band, each band in a recording of its own bounded to its rows,
    /// as on Metal (`gpu/metal/tests/pipelined_frames.rs`), so that both platforms run the same band check.
    banded: SurfaceRenderTarget,
    pipelined: SurfaceRenderTarget,
    surface: Rc<PipelinedLayerSurface>,
}

impl Layers {
    fn new(gpu: &Rc<GraphiteVulkanSkiaGpu>, bands: usize, width: i32, height: i32) -> Self {
        let gr_context = gpu.gr_context();
        let skia_gpu: Rc<dyn ISkiaGpu> = gpu.clone();
        let ordinary = SurfaceRenderTarget::new(create_info(&skia_gpu, &gr_context, width, height));
        let banded = SurfaceRenderTarget::new(create_info(&skia_gpu, &gr_context, width, height));
        let info = create_info(&skia_gpu, &gr_context, width, height);
        let surface = Rc::new(
            gpu.try_create_pipelined_layer(
                PixelSize::new(width, height),
                &info.text_rendering.surface_props(),
                SkiaFramePipelining::On,
                bands,
            )
            .expect("a layer that can be divided, on an image of the device"),
        );
        let pipelined = SurfaceRenderTarget::with_surface(info, surface.clone());
        Self { gpu: gpu.clone(), gr_context, size: (width, height), ordinary, banded, pipelined, surface }
    }

    /// One frame of each layer: the pipelined one hands it to its threads, the ordinary one draws the true
    /// frame, in one recording with no band clip.
    fn draw(&self, draw: impl Fn(&mut dyn IDrawingContextImpl)) {
        // The true frame: one recording with no band clip.
        let whole = [(0, skia_safe::IRect::from_wh(self.size.0, self.size.1))];
        self.draw_ordinary(&self.ordinary, &whole, &draw);
        // The band reference, under the bands the pipelined layer is about to draw.
        for (_, clip) in self.surface.band_clips() {
            self.draw_bounded_band(&self.banded, clip, &draw);
        }

        let mut drawing_context = self.pipelined.create_drawing_context();
        draw(&mut *drawing_context);
        drawing_context.dispose();
    }

    /// Draws one band of a frame on `target` as a band of the pipelined layer is drawn: in a recording of its own,
    /// under the clip of the band, on a scratch layer that holds what `target` holds, and of what it draws only the
    /// band's rows go onto `target`. A pixel the band's draws write across its clip is left out.
    fn draw_bounded_band(
        &self,
        target: &SurfaceRenderTarget,
        clip: skia_safe::IRect,
        draw: &impl Fn(&mut dyn IDrawingContextImpl),
    ) {
        let whole = Rect::new(0.0, 0.0, self.size.0 as f64, self.size.1 as f64);
        let scratch = self.another_ordinary();
        let before = target.create_non_affined_snapshot();
        let mut drawing_context = scratch.create_drawing_context();
        drawing_context.clear(Colors::TRANSPARENT);
        drawing_context.draw_bitmap(&*before, 1.0, whole, whole);
        drawing_context.dispose();
        self.gr_context.flush();
        self.draw_ordinary(&scratch, &[(0, clip)], draw);
        let after = scratch.create_non_affined_snapshot();
        let rows = Rect::new(clip.left as f64, clip.top as f64, clip.width() as f64, clip.height() as f64);
        let mut drawing_context = target.create_drawing_context();
        drawing_context.push_clip(rows);
        drawing_context.clear(Colors::TRANSPARENT);
        drawing_context.draw_bitmap(&*after, 1.0, whole, whole);
        drawing_context.pop_clip();
        drawing_context.dispose();
        self.gr_context.flush();
        scratch.dispose();
    }

    /// Draws a frame on an ordinary layer of the context under each of `clips`, each a recording of its own.
    fn draw_ordinary(
        &self,
        layer: &SurfaceRenderTarget,
        clips: &[(usize, skia_safe::IRect)],
        draw: &impl Fn(&mut dyn IDrawingContextImpl),
    ) {
        for (_, clip) in clips.iter().copied() {
            let mut drawing_context = layer.create_drawing_context();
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
        }
    }

    /// Another ordinary layer of the size of the layers, on the same context.
    fn another_ordinary(&self) -> SurfaceRenderTarget {
        let skia_gpu: Rc<dyn ISkiaGpu> = self.gpu.clone();
        SurfaceRenderTarget::new(create_info(&skia_gpu, &self.gr_context, self.size.0, self.size.1))
    }

    /// Reads both layers back: at most `pixels` of them may differ, by at most `step` in a channel.
    fn assert_pixels_within(&self, what: &str, pixels: usize, step: u8) {
        let ordinary = bytes(&self.ordinary, self.size);
        let pipelined = bytes(&self.pipelined, self.size);
        assert!(ordinary.iter().any(|byte| *byte != ordinary[0]), "{what}: the frame shows something");
        let Difference { pixels: different, step: largest, first } = difference(&ordinary, &pipelined, self.size.0);
        assert!(
            different <= pixels && largest <= step,
            "{what}: {different} pixels differ, by {largest} at most; \
             the first at {first:?} (x, y, ordinary, pipelined)"
        );
        // The same limits against the band reference.
        let banded = bytes(&self.banded, self.size);
        let Difference { pixels: different, step: largest, first } = difference(&banded, &pipelined, self.size.0);
        assert!(
            different <= pixels && largest <= step,
            "{what}, against the band reference: {different} pixels differ, by {largest} at most; \
             the first at {first:?} (x, y, banded, pipelined)"
        );
    }

    fn dispose(self) {
        self.pipelined.dispose();
        self.banded.dispose();
        self.ordinary.dispose();
        // The flush after a layer was let go of destroys its image once the GPU has finished with it.
        self.gr_context.flush();
    }
}

/// What differs between two frames of `width` pixels a row: how many pixels, by how much in a channel at most,
/// and the first of them (x, y, one, other).
struct Difference {
    pixels: usize,
    step: u8,
    first: Vec<(usize, usize, Vec<u8>, Vec<u8>)>,
}

fn difference(one: &[u8], other: &[u8], width: i32) -> Difference {
    assert_eq!(one.len(), other.len());
    let width = width as usize;
    let mut found = Difference { pixels: 0, step: 0, first: Vec::new() };
    for (index, (a, b)) in one.chunks_exact(4).zip(other.chunks_exact(4)).enumerate() {
        if a != b {
            found.pixels += 1;
            found.step = a.iter().zip(b).fold(found.step, |largest, (a, b)| largest.max(a.abs_diff(*b)));
            if found.first.len() < 24 {
                found.first.push((index % width, index / width, a.to_vec(), b.to_vec()));
            }
        }
    }
    found
}

/// Prints what differs between two frames, with the distance of each listed pixel to the nearest row where
/// two bands meet (`edges`), for the diagnosis of the CI job.
fn report(what: &str, found: &Difference, edges: &[i32]) {
    let near: Vec<(usize, usize, i32)> = found
        .first
        .iter()
        .map(|(x, y, ..)| (*x, *y, edges.iter().map(|edge| (*y as i32 - edge).abs()).min().unwrap_or(i32::MAX)))
        .collect();
    eprintln!(
        "diagnostic {what}: {} pixels differ, by {} at most; (x, y, rows to the nearest band edge) {near:?}; \
         pixels (x, y, one, other) {:?}",
        found.pixels, found.step, found.first
    );
}

/// The rows where the bands of a layer meet.
fn edges(clips: &[(usize, skia_safe::IRect)]) -> Vec<i32> {
    clips.iter().skip(1).map(|(_, clip)| clip.top).collect()
}

/// The premultiplied pixels of a layer, read back from the GPU, row by row without padding.
fn bytes(layer: &SurfaceRenderTarget, (width, height): (i32, i32)) -> Vec<u8> {
    let snapshot = layer.create_non_affined_snapshot();
    let bitmap = snapshot.as_any().downcast_ref::<ImmutableBitmap>().unwrap();
    let image = bitmap.image();
    let pixmap = image.peek_pixels().expect("the snapshot is a raster image");
    let row_bytes = pixmap.row_bytes();
    let all = pixmap.bytes().expect("the snapshot has pixels");
    let mut rows = Vec::with_capacity((width * height * 4) as usize);
    for row in all.chunks(row_bytes).take(height as usize) {
        rows.extend_from_slice(&row[..(width * 4) as usize]);
    }
    rows
}

fn solid(color: u32) -> ImmutableSolidColorBrush {
    ImmutableSolidColorBrush::from_uint32(color)
}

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

/// Antialiased shapes, a line and text across every row bands of the layer can meet at (the
/// quarters and the half of its height).
fn draw_scene(context: &mut dyn IDrawingContextImpl) {
    context.clear(Colors::WHITE);
    for (index, seam) in [64.0, 128.0, 192.0].into_iter().enumerate() {
        let left = 10.0 + index as f64 * 100.0;
        context.draw_ellipse(
            Some(&solid(0xc0e04020)),
            Some(&ImmutablePen::from_uint32(0xff000000, 1.5)),
            Rect::new(left, seam - 21.25, 70.0, 43.5),
        );
        context.draw_rectangle(
            Some(&solid(0xff2060c0)),
            None,
            RoundedRect::from_radius(Rect::new(left + 30.5, seam - 9.75, 52.0, 19.5), 7.0),
            &BoxShadows::default(),
        );
        if let Some(run) = glyph_run("Hxgjpqy", 22.0, Point::new(left, seam + 7.0)) {
            context.draw_glyph_run(Some(&solid(0xff101010)), &run);
        }
    }
    context.draw_line(
        Some(&ImmutablePen::from_uint32(0xff008040, 2.0)),
        Point::new(4.0, 6.0),
        Point::new(316.0, 250.0),
    );
}

/// What a later frame draws on top: part of the layer, across the half of its height.
fn draw_update(context: &mut dyn IDrawingContextImpl) {
    context.push_clip(Rect::new(96.0, 84.0, 120.0, 90.0));
    context.clear(ferroui_base::media::Color::from_uint32(0xfff8f4e0));
    context.draw_ellipse(Some(&solid(0xff2080a0)), None, Rect::new(100.0, 90.0, 110.0, 78.0));
    context.pop_clip();
}

#[test]
fn bands_on_graphite_vulkan_draw_on_no_shared_target_and_show_the_frames() {
    for bands in [2, 4] {
        // A context of its own for each count: the threads of a context are as many as its first layer asked for.
        let Some((context, gpu)) = graphite_gpu() else { return };
        let layers = Layers::new(&gpu, bands, WIDTH, HEIGHT);
        let tolerance = WIDTH as usize * (bands - 1);
        layers.draw(draw_scene);
        layers.assert_pixels_within(&format!("the first frame in {bands} bands"), tolerance, STEP);
        layers.draw(draw_update);
        layers.draw(draw_update);
        layers.assert_pixels_within(&format!("the third frame in {bands} bands"), tolerance, STEP);
        layers.dispose();
        context.dispose();
    }
}

/// The pixels a scroll moves, on a layer that is drawn by the recorder of the context, and on one whose frames the threads draw: they are moved
/// after the frame before and in front of the bands.
#[test]
fn moved_pixels_of_a_layer_on_vulkan_are_the_bytes_that_were_there() {
    let Some((context, gpu)) = graphite_gpu() else { return };
    let gr_context = gpu.gr_context();
    let skia_gpu: Rc<dyn ISkiaGpu> = gpu.clone();
    let info = || moved_scenes::sized(create_info(&skia_gpu, &gr_context, 0, 0));
    let ordinary = SurfaceRenderTarget::new(info());
    moved_scenes::check_moved_pixels(&ordinary);
    ordinary.dispose();
    for mode in [SkiaFramePipelining::Adaptive, SkiaFramePipelining::On] {
        let info = info();
        let size = PixelSize::new(info.width, info.height);
        let surface = gpu.try_create_pipelined_layer(size, &info.text_rendering.surface_props(), mode, 2);
        let layer = SurfaceRenderTarget::with_surface(info, Rc::new(surface.expect("a layer that can be divided")));
        moved_scenes::check_moved_pixels(&layer);
        layer.dispose();
    }
    gr_context.flush();
    context.dispose();
}

#[test]
fn a_resized_layer_is_drawn_on_a_new_image_after_the_old_one_was_let_go_of() {
    let Some((context, gpu)) = graphite_gpu() else { return };
    // A window that grows and shrinks: each size a layer of its own, on an image of its own, and the
    // image of the layer before goes with the flush after it was let go of.
    for (width, height) in [(WIDTH, HEIGHT), (WIDTH + 64, HEIGHT + 80), (WIDTH - 40, HEIGHT - 64)] {
        let layers = Layers::new(&gpu, 2, width, height);
        layers.draw(draw_scene);
        layers.draw(draw_update);
        layers.assert_pixels_within(&format!("a frame at {width} x {height}"), width as usize, STEP);
        layers.dispose();
    }
    // The context goes on drawing after the images went.
    let layers = Layers::new(&gpu, 2, WIDTH, HEIGHT);
    layers.draw(draw_scene);
    layers.assert_pixels_within("a frame after the resizes", WIDTH as usize, STEP);
    layers.dispose();
    assert!(!gpu.gr_context().is_lost());
    context.dispose();
}

#[test]
fn a_layer_disposed_with_a_frame_pending_leaves_the_vulkan_context_usable() {
    let Some((context, gpu)) = graphite_gpu() else { return };
    let layers = Layers::new(&gpu, 2, WIDTH, HEIGHT);
    let mut drawing_context = layers.pipelined.create_drawing_context();
    draw_scene(&mut *drawing_context);
    drawing_context.dispose();
    // The frame may still be in the threads; the layer goes before it was read.
    layers.dispose();
    let layers = Layers::new(&gpu, 2, WIDTH, HEIGHT);
    layers.draw(draw_scene);
    layers.assert_pixels_within("a frame of a new layer", WIDTH as usize, STEP);
    layers.dispose();
    context.dispose();
}

/// Shapes that cross every row where 2 or 4 bands meet, antialiased: a thin and a wide stroked line from the top
/// to the bottom of the layer, rounded rectangles, ellipses and text across each edge.
fn draw_shapes_across_the_band_edges(context: &mut dyn IDrawingContextImpl) {
    context.clear(Colors::WHITE);
    let (thin, wide) = (ImmutablePen::from_uint32(0xff008040, 2.0), ImmutablePen::from_uint32(0xff400080, 9.0));
    context.draw_line(Some(&thin), Point::new(4.0, 6.0), Point::new(316.0, 250.0));
    context.draw_line(Some(&wide), Point::new(300.0, 2.0), Point::new(20.0, 254.0));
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

/// A shape that crosses a band edge is drawn by each band as the band of an ordinary layer draws it: on canvases
/// of the band's size such shapes differed by up to 19 steps along their whole length (see the module).
#[test]
fn bands_draw_the_shapes_across_their_edges_as_the_ordinary_layer() {
    for bands in [2, 4] {
        let Some((context, gpu)) = graphite_gpu() else { return };
        let layers = Layers::new(&gpu, bands, WIDTH, HEIGHT);
        layers.draw(draw_shapes_across_the_band_edges);
        let what = format!("shapes across the edges of {bands} bands");
        layers.assert_pixels_within(&what, WIDTH as usize * (bands - 1), STEP);
        layers.dispose();
        context.dispose();
    }
}

/// Two pipelined layers of one context (two windows of one compositor): the one that goes releases its own image
/// and the surfaces the threads wrapped it in, and the other keeps drawing on the same threads.
#[test]
fn a_layer_that_goes_leaves_the_other_layer_of_the_context_drawing() {
    let Some((context, gpu)) = graphite_gpu() else { return };
    let staying = Layers::new(&gpu, 2, WIDTH, HEIGHT);
    let going = Layers::new(&gpu, 2, WIDTH - 32, HEIGHT - 16);
    staying.draw(draw_scene);
    going.draw(draw_scene);
    // The layer goes with a frame in the threads.
    let mut drawing_context = going.pipelined.create_drawing_context();
    draw_update(&mut *drawing_context);
    drawing_context.dispose();
    going.dispose();
    for frame in 0..3 {
        staying.draw(draw_update);
        staying.assert_pixels_within(&format!("frame {frame} of the layer that stays"), WIDTH as usize, STEP);
    }
    staying.dispose();
    assert!(!gpu.gr_context().is_lost());
    context.dispose();
}

/// Two Skia contexts on one Vulkan device (two compositors whose platform shares its device): each has a GPU, a
/// Graphite context and band threads of its own, and disposing one leaves the other drawing. Here both share
/// even the Vulkan context object, whose disposal releases only what the context made for itself (its external
/// objects feature, which the Graphite GPU does not use); the device stays.
#[test]
fn disposing_one_skia_context_leaves_another_on_the_same_device_drawing() {
    let Some((first, first_gpu)) = graphite_gpu() else { return };
    let Some(second_gpu) = GraphiteVulkanSkiaGpu::try_new(first_gpu.vulkan().clone(), None) else {
        return skip("Skia makes no second Graphite context for the device");
    };
    let skia_gpu: Rc<dyn ISkiaGpu> = second_gpu.clone();
    let second = ferroui_skia_core::SkiaContext::new(Some(skia_gpu));
    let first_layers = Layers::new(&first_gpu, 2, WIDTH, HEIGHT);
    let second_layers = Layers::new(&second_gpu, 2, WIDTH, HEIGHT);
    first_layers.draw(draw_scene);
    second_layers.draw(draw_scene);
    first_layers.dispose();
    first.dispose();
    for frame in 0..3 {
        second_layers.draw(draw_update);
        second_layers.assert_pixels_within(&format!("frame {frame} of the context that stays"), WIDTH as usize, STEP);
    }
    second_layers.dispose();
    assert!(!second_gpu.gr_context().is_lost());
    second.dispose();
}

/// Diagnosis (printed by the CI job, nothing asserted): whether the ordinary path of lavapipe draws the same frame
/// the same way twice, band by band and in one recording; how one recording under the clips of the bands differs
/// from one without them; how a pipelined layer of one band (no band edge) differs from the ordinary layer; and,
/// for 2 and 4 bands, where the pixels that differ lie against the band edges.
#[test]
fn diagnostic_where_the_frames_of_lavapipe_differ() {
    for bands in [1, 2, 4] {
        let Some((context, gpu)) = graphite_gpu() else { return };
        let layers = Layers::new(&gpu, bands, WIDTH, HEIGHT);
        let clips = layers.surface.band_clips();
        let whole = vec![(0, skia_safe::IRect::from_wh(WIDTH, HEIGHT))];
        let edges = edges(&clips);

        layers.draw(draw_scene);
        let ordinary = bytes(&layers.ordinary, layers.size);
        let pipelined = bytes(&layers.pipelined, layers.size);
        let compare = |what: &str, one: &[u8], other: &[u8]| {
            report(&format!("{bands} bands: {what}"), &difference(one, other, WIDTH), &edges)
        };
        compare("pipelined against ordinary", &ordinary, &pipelined);

        let again = layers.another_ordinary();
        layers.draw_ordinary(&again, &clips, &draw_scene);
        let twice = bytes(&again, layers.size);
        compare("ordinary band by band, twice", &ordinary, &twice);

        // The same bands drawn bottom first: whether the order the band recordings go in changes a pixel.
        let reversed = layers.another_ordinary();
        let backwards: Vec<_> = clips.iter().rev().copied().collect();
        layers.draw_ordinary(&reversed, &backwards, &draw_scene);
        let bottom_first = bytes(&reversed, layers.size);
        compare("ordinary band by band, bottom band first, against top first", &ordinary, &bottom_first);
        compare("pipelined against ordinary bottom band first", &pipelined, &bottom_first);
        reversed.dispose();

        let once = layers.another_ordinary();
        layers.draw_ordinary(&once, &whole, &draw_scene);
        let unbanded = bytes(&once, layers.size);
        let other = layers.another_ordinary();
        layers.draw_ordinary(&other, &whole, &draw_scene);
        let unbanded_twice = bytes(&other, layers.size);
        compare("ordinary in one recording, twice", &unbanded, &unbanded_twice);
        compare("ordinary band by band against one recording", &ordinary, &unbanded);
        compare("pipelined against one recording", &pipelined, &unbanded);

        for layer in [again, once, other] {
            layer.dispose();
        }
        layers.dispose();
        context.dispose();
    }
}

/// The colour the layers of the diagnosis of what a band writes are filled with before a band is drawn.
const SENTINEL: u32 = 0xff00ff00;

/// Diagnosis (printed, nothing asserted): what one band of the ordinary path writes outside its rows. Each band is
/// drawn alone, under its integer clip that is not antialiased, on a layer filled with [`SENTINEL`]; every pixel
/// outside the band's rows that is not the sentinel any more was written by the band. Per shape of the scene, to
/// find the draw that writes across its clip.
#[test]
fn diagnostic_what_a_band_writes_outside_its_rows() {
    let Some((context, gpu)) = graphite_gpu() else { return };
    let layers = Layers::new(&gpu, 2, WIDTH, HEIGHT);
    let clips = layers.surface.band_clips();
    let whole = vec![(0, skia_safe::IRect::from_wh(WIDTH, HEIGHT))];
    let fill = |context: &mut dyn IDrawingContextImpl| context.clear(ferroui_base::media::Color::from_uint32(SENTINEL));
    let rounded = |context: &mut dyn IDrawingContextImpl| {
        context.draw_rectangle(
            Some(&solid(0xff2060c0)),
            None,
            RoundedRect::from_radius(Rect::new(140.5, 118.25, 52.0, 19.5), 7.0),
            &BoxShadows::default(),
        );
    };
    let ellipse = |context: &mut dyn IDrawingContextImpl| {
        context.draw_ellipse(
            Some(&solid(0xc0e04020)),
            Some(&ImmutablePen::from_uint32(0xff000000, 1.5)),
            Rect::new(110.0, 106.75, 70.0, 43.5),
        );
    };
    let line = |context: &mut dyn IDrawingContextImpl| {
        let pen = ImmutablePen::from_uint32(0xff008040, 2.0);
        context.draw_line(Some(&pen), Point::new(4.0, 6.0), Point::new(316.0, 250.0));
    };
    let text = |context: &mut dyn IDrawingContextImpl| {
        if let Some(run) = glyph_run("Hxgjpqy", 22.0, Point::new(110.0, 135.0)) {
            context.draw_glyph_run(Some(&solid(0xff101010)), &run);
        }
    };
    let scene = |context: &mut dyn IDrawingContextImpl| draw_scene(context);
    // The rotated rectangle of the scene, under the rounded clip and the opacity layer of the scene, apart and
    // together.
    let rotated = |context: &mut dyn IDrawingContextImpl, opacity: bool, rounded_clip: bool| {
        if opacity {
            context.push_opacity(0.55, Some(Rect::new(30.0, 60.0, 200.0, 150.0)));
        }
        if rounded_clip {
            context.push_clip_rounded(RoundedRect::from_radius(Rect::new(40.5, 70.5, 180.0, 130.0), 22.0));
        }
        let transform = context.transform();
        context.set_transform(ferroui_base::Matrix::create_rotation_at(0.3, Point::new(130.0, 128.0)));
        context.draw_rectangle(
            Some(&solid(0xff2060c0)),
            Some(&ImmutablePen::from_uint32(0xff400080, 2.5)),
            RoundedRect::from_radius(Rect::new(60.0, 80.0, 150.0, 100.0), 9.0),
            &BoxShadows::default(),
        );
        context.set_transform(transform);
        if rounded_clip {
            context.pop_clip();
        }
        if opacity {
            context.pop_opacity();
        }
    };
    let rotated_alone = |context: &mut dyn IDrawingContextImpl| rotated(context, false, false);
    let rotated_clipped = |context: &mut dyn IDrawingContextImpl| rotated(context, false, true);
    let rotated_in_layer = |context: &mut dyn IDrawingContextImpl| rotated(context, true, false);
    let rotated_both = |context: &mut dyn IDrawingContextImpl| rotated(context, true, true);
    let shapes: [(&str, &dyn Fn(&mut dyn IDrawingContextImpl)); 9] = [
        ("the scene", &scene),
        ("a rotated rectangle", &rotated_alone),
        ("a rotated rectangle under a rounded clip", &rotated_clipped),
        ("a rotated rectangle in an opacity layer", &rotated_in_layer),
        ("a rotated rectangle under a rounded clip in an opacity layer", &rotated_both),
        ("a rounded rectangle", &rounded),
        ("an ellipse", &ellipse),
        ("a line", &line),
        ("text", &text),
    ];
    let sentinel = SENTINEL.to_be_bytes();
    // Premultiplied BGRA or RGBA in memory: green and alpha are where they are in both.
    for (name, shape) in shapes {
        for (index, clip) in clips.iter().copied() {
            let layer = layers.another_ordinary();
            layers.draw_ordinary(&layer, &whole, &fill);
            let reference = bytes(&layer, layers.size);
            layers.draw_ordinary(&layer, &[(index, clip)], &|context: &mut dyn IDrawingContextImpl| shape(context));
            let drawn = bytes(&layer, layers.size);
            let mut outside = Vec::new();
            for (pixel, (before, after)) in reference.chunks_exact(4).zip(drawn.chunks_exact(4)).enumerate() {
                let (x, y) = ((pixel % WIDTH as usize) as i32, (pixel / WIDTH as usize) as i32);
                if (y < clip.top || y >= clip.bottom) && before != after {
                    outside.push((x, y, before.to_vec(), after.to_vec()));
                }
            }
            eprintln!(
                "diagnostic {name}, band {index} (rows {} to {}): {} pixels outside its rows written; the first {:?} \\
                 (the fill is {:?} as ARGB)",
                clip.top,
                clip.bottom,
                outside.len(),
                &outside[..outside.len().min(12)],
                sentinel
            );
            layer.dispose();
        }
    }
    layers.dispose();
    context.dispose();
}

/// A band of the pipelined layer writes no pixel outside its rows, in the default order and in completion order:
/// a frame whose dirty rows are those of one band plays that band alone, on a layer filled with [`SENTINEL`].
#[test]
fn a_pipelined_band_writes_no_pixel_outside_its_rows() {
    use crate::graphite::BandInsert;
    for insert in [BandInsert::Ordered, BandInsert::Deferred] {
        for bands in [2, 4] {
            let Some((context, gpu)) = graphite_gpu() else { return };
            let layers = Layers::new(&gpu, bands, WIDTH, HEIGHT);
            layers.gr_context.set_band_insert_for_tests(insert);
            for (index, clip) in layers.surface.band_clips() {
                let mut drawing_context = layers.pipelined.create_drawing_context();
                drawing_context.clear(ferroui_base::media::Color::from_uint32(SENTINEL));
                drawing_context.dispose();
                assert!(layers.pipelined.has_pending_frame(), "the fill was pipelined");
                layers.pipelined.complete_pending_frame();
                let before = bytes(&layers.pipelined, layers.size);
                layers.pipelined.set_frame_dirty_rows(Some((clip.top, clip.bottom)));
                let mut drawing_context = layers.pipelined.create_drawing_context();
                draw_scene(&mut *drawing_context);
                drawing_context.dispose();
                assert!(layers.pipelined.has_pending_frame(), "the band was pipelined");
                layers.pipelined.complete_pending_frame();
                let after = bytes(&layers.pipelined, layers.size);
                let outside = before
                    .chunks_exact(4)
                    .zip(after.chunks_exact(4))
                    .enumerate()
                    .filter(|(pixel, (a, b))| {
                        let y = (pixel / WIDTH as usize) as i32;
                        (y < clip.top || y >= clip.bottom) && a != b
                    })
                    .count();
                assert_eq!(outside, 0, "{insert:?}, band {index} of {bands}: pixels written outside its rows");
            }
            layers.dispose();
            context.dispose();
        }
    }
}

/// The default order and completion order show the same frame: each band is bounded to its rows at the insertion,
/// so no pixel depends on which band went in last.
#[test]
fn ordered_and_completion_order_bands_show_the_same_frame() {
    use crate::graphite::BandInsert;
    for bands in [2, 4] {
        let Some((ordered_context, ordered_gpu)) = graphite_gpu() else { return };
        let Some((completion_context, completion_gpu)) = graphite_gpu() else { return };
        let ordered = Layers::new(&ordered_gpu, bands, WIDTH, HEIGHT);
        ordered.gr_context.set_band_insert_for_tests(BandInsert::Ordered);
        let completion = Layers::new(&completion_gpu, bands, WIDTH, HEIGHT);
        completion.gr_context.set_band_insert_for_tests(BandInsert::Deferred);
        let scenes: [&dyn Fn(&mut dyn IDrawingContextImpl); 2] = [&draw_scene, &draw_shapes_across_the_band_edges];
        for scene in scenes {
            for layers in [&ordered, &completion] {
                let mut drawing_context = layers.pipelined.create_drawing_context();
                scene(&mut *drawing_context);
                drawing_context.dispose();
                assert!(layers.pipelined.has_pending_frame(), "the frame was pipelined");
                layers.pipelined.complete_pending_frame();
            }
            let (one, other) = (bytes(&ordered.pipelined, ordered.size), bytes(&completion.pipelined, completion.size));
            let found = difference(&one, &other, WIDTH);
            assert_eq!(found.pixels, 0, "{bands} bands: pixels that differ between the orders: {:?}", found.first);
        }
        ordered.dispose();
        completion.dispose();
        ordered_context.dispose();
        completion_context.dispose();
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

/// A blurred shadow that crosses a band edge is drawn as the true frame shows it, at 8 steps, in the default order
/// and in completion order, whether its blur is small or reaches far across the edges.
#[test]
fn blurred_shadows_across_the_band_edges_are_drawn_as_on_the_ordinary_layer() {
    use crate::graphite::BandInsert;
    for insert in [BandInsert::Ordered, BandInsert::Deferred] {
        for (bands, blur) in [(2, 6.0), (4, 6.0), (2, 40.0), (4, 40.0)] {
            shadows_in_a_mode(insert, bands, blur);
        }
    }
}

fn shadows_in_a_mode(insert: crate::graphite::BandInsert, bands: usize, blur: f64) {
    let Some((context, gpu)) = graphite_gpu() else { return };
    let layers = Layers::new(&gpu, bands, WIDTH, HEIGHT);
    layers.gr_context.set_band_insert_for_tests(insert);
    layers.draw(draw_shadows_across_the_band_edges(blur));
    let what = format!("{insert:?}: shadows blurred by {blur} across the edges of {bands} bands");
    layers.assert_pixels_within(&what, WIDTH as usize * (bands - 1), STEP);
    layers.draw(draw_update);
    layers.assert_pixels_within(&format!("{what}, then an update"), WIDTH as usize * (bands - 1), STEP);
    layers.dispose();
    context.dispose();
}
