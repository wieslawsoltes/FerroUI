//! The drawing context on the device: what is drawn is checked in the read-back pixels.

use crate::geometry::{PathData, ProGpuGeometry};
use crate::{ProGpuDevice, ProGpuDrawingContext, ProGpuEngine, SceneBuilder, TargetFormat};
use ferroui_base::media::immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{BoxShadow, BoxShadows, Color, GradientSpreadMethod, IBrush, PenLineCap, PenLineJoin};
use ferroui_base::platform::IDrawingContextImpl;
use ferroui_base::{Matrix, Point, Rect, RelativePoint, RelativeUnit, RoundedRect, Vector};
use std::rc::Rc;

const SIZE: u32 = 96;

fn device() -> Option<ProGpuEngine> {
    match ProGpuDevice::new().and_then(|device| ProGpuEngine::new(&Rc::new(device), TargetFormat::Rgba8)) {
        Ok(engine) => Some(engine),
        Err(error) => {
            crate::skip_or_fail_gpu_test(&error);
            None
        }
    }
}

/// Draws with `draw` on a white target and returns the read-back RGBA8 pixels.
fn render(engine: &ProGpuEngine, draw: impl FnOnce(&mut ProGpuDrawingContext)) -> Vec<u8> {
    let mut context = ProGpuDrawingContext::new(SceneBuilder::new(), None);
    context.clear(Color::from_rgb(255, 255, 255));
    draw(&mut context);
    let (mut scene, error) = context.finish();
    assert!(error.is_none(), "recording: {error:?}");
    let stream = scene.build().expect("the stream of the scene").to_vec();
    engine.update_scene(&stream).expect("the scene");
    let device = engine.device();
    let (texture, view) = device.create_target(SIZE, SIZE);
    engine.render_scene(scene.scene_id(), scene.generation(), view, SIZE, SIZE, false).expect("the frame");
    let pixels = device.read_rgba8(texture, SIZE, SIZE);
    // SAFETY: the target made above on this device, not used after.
    unsafe { device.release_texture(texture, view) };
    pixels
}

fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
    let index = ((y * SIZE + x) * 4) as usize;
    [pixels[index], pixels[index + 1], pixels[index + 2], pixels[index + 3]]
}

fn solid(r: u8, g: u8, b: u8) -> Rc<ImmutableSolidColorBrush> {
    Rc::new(ImmutableSolidColorBrush::new(Color::from_rgb(r, g, b)))
}

#[test]
fn rectangles_ellipses_and_transforms() {
    let Some(device) = device() else { return };
    let red = solid(255, 0, 0);
    let blue = solid(0, 0, 255);
    let pixels = render(&device, |context| {
        context.draw_rectangle(Some(red.as_ref() as &dyn IBrush), None, RoundedRect::from(Rect::new(8.0, 8.0, 32.0, 16.0)), &BoxShadows::default());
        context.set_transform(Matrix::create_translation(48.0, 48.0));
        context.draw_ellipse(Some(blue.as_ref() as &dyn IBrush), None, Rect::new(0.0, 0.0, 40.0, 40.0));
    });
    assert_eq!([255, 0, 0, 255], pixel(&pixels, 20, 16), "the rectangle");
    assert_eq!([255, 255, 255, 255], pixel(&pixels, 4, 4), "the cleared target");
    assert_eq!([0, 0, 255, 255], pixel(&pixels, 68, 68), "the translated ellipse");
    assert_eq!([255, 255, 255, 255], pixel(&pixels, 49, 49), "outside the ellipse, in its box");
}

#[test]
fn clips_restrict_drawing() {
    let Some(device) = device() else { return };
    let green = solid(0, 160, 0);
    let pixels = render(&device, |context| {
        context.push_clip(Rect::new(0.0, 0.0, 48.0, 96.0));
        context.push_clip_rounded(RoundedRect::from_uniform_radii(Rect::new(8.0, 8.0, 80.0, 80.0), Vector::new(20.0, 20.0)));
        context.draw_rectangle(Some(green.as_ref() as &dyn IBrush), None, RoundedRect::from(Rect::new(0.0, 0.0, 96.0, 96.0)), &BoxShadows::default());
        context.pop_clip();
        context.pop_clip();
    });
    assert_eq!([0, 160, 0, 255], pixel(&pixels, 30, 48), "inside both clips");
    assert_eq!([255, 255, 255, 255], pixel(&pixels, 60, 48), "outside the rectangle clip");
    assert_eq!([255, 255, 255, 255], pixel(&pixels, 10, 10), "outside the rounded corner");
}

#[test]
fn box_shadows_stay_outside_a_translucent_element() {
    let Some(device) = device() else { return };
    let translucent = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(0, 255, 255, 255)));
    let shadows = BoxShadows::new(BoxShadow {
        offset_x: 0.0,
        offset_y: 0.0,
        blur: 16.0,
        spread: 0.0,
        color: Color::from_rgb(0, 0, 0),
        is_inset: false,
    });
    let pixels = render(&device, |context| {
        context.draw_rectangle(Some(translucent.as_ref() as &dyn IBrush), None, RoundedRect::from(Rect::new(24.0, 24.0, 48.0, 48.0)), &shadows);
    });
    let outside = pixel(&pixels, 20, 48);
    assert!(outside[0] < 200, "the shadow outside the element: {outside:?}");
    assert_eq!([255, 255, 255, 255], pixel(&pixels, 48, 48), "no shadow under the element");
}

#[test]
fn geometries_fill_and_stroke() {
    let Some(device) = device() else { return };
    let black = solid(0, 0, 0);
    let pen = ImmutablePen::new(Some(solid(0, 0, 255)), 6.0, None, PenLineCap::Flat, PenLineJoin::Miter, 10.0);
    let triangle = {
        use crate::geometry::PathBuilder;
        use ferroui_base::platform::IGeometryContext;
        let mut builder = PathBuilder::default();
        builder.begin_figure(Point::new(10.0, 80.0), true);
        builder.line_to(Point::new(50.0, 10.0), true);
        builder.line_to(Point::new(90.0, 80.0), true);
        builder.end_figure(true);
        ProGpuGeometry::new(builder.finish())
    };
    let pixels = render(&device, |context| {
        context.draw_geometry(Some(black.as_ref() as &dyn IBrush), Some(&pen), triangle.as_ref());
    });
    assert_eq!([0, 0, 0, 255], pixel(&pixels, 50, 60), "the fill");
    assert_eq!([0, 0, 255, 255], pixel(&pixels, 50, 80), "the stroke on the base");
    assert_eq!([255, 255, 255, 255], pixel(&pixels, 5, 5), "outside");
    let _ = Vector::new(0.0, 0.0);
    let _ = PathData::default();
}

/// A gradient from red on the left of the box it fills to blue on its right.
fn left_to_right() -> Rc<ImmutableLinearGradientBrush> {
    Rc::new(ImmutableLinearGradientBrush::new(
        &[
            ImmutableGradientStop::new(0.0, Color::from_rgb(255, 0, 0)),
            ImmutableGradientStop::new(1.0, Color::from_rgb(0, 0, 255)),
        ],
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0.0, 0.5, RelativeUnit::Relative)),
        Some(RelativePoint::new(1.0, 0.5, RelativeUnit::Relative)),
        None,
    ))
}

fn is_reddish(pixel: [u8; 4]) -> bool {
    pixel[0] > 190 && pixel[2] < 65 && pixel[1] < 10
}

fn is_bluish(pixel: [u8; 4]) -> bool {
    pixel[2] > 190 && pixel[0] < 65 && pixel[1] < 10
}

fn is_purple(pixel: [u8; 4]) -> bool {
    (100..156).contains(&pixel[0]) && (100..156).contains(&pixel[2]) && pixel[1] < 10
}

/// A gradient is laid out on the box of what it fills, wherever the transform puts that box:
/// under a translation and a scale, for the analytic shapes and for a path.
#[test]
fn gradients_follow_the_box_they_fill() {
    let Some(device) = device() else { return };
    let brush = left_to_right();
    let brush: &dyn IBrush = brush.as_ref();
    let transform = Matrix::create_scale(2.0, 2.0) * Matrix::create_translation(8.0, 8.0);

    type DrawShapeFn<'a> = Box<dyn Fn(&mut ProGpuDrawingContext) + 'a>;
    // Local box (4, 4) to (36, 20): device (16, 16) to (80, 48).
    let shapes: [(&str, DrawShapeFn<'_>); 4] = [
        ("rectangle", Box::new(|context| {
            context.draw_rectangle(Some(brush), None, RoundedRect::from(Rect::new(4.0, 4.0, 32.0, 16.0)), &BoxShadows::default());
        })),
        ("rounded rectangle", Box::new(|context| {
            let rect = RoundedRect::from_uniform_radii(Rect::new(4.0, 4.0, 32.0, 16.0), Vector::new(2.0, 2.0));
            context.draw_rectangle(Some(brush), None, rect, &BoxShadows::default());
        })),
        ("ellipse", Box::new(|context| {
            context.draw_ellipse(Some(brush), None, Rect::new(4.0, 4.0, 32.0, 16.0));
        })),
        ("path", Box::new(|context| {
            let geometry = ProGpuGeometry::new(PathData::ellipse(Rect::new(4.0, 4.0, 32.0, 16.0)));
            context.draw_geometry(Some(brush), None, geometry.as_ref());
        })),
    ];
    for (name, draw) in &shapes {
        let pixels = render(&device, |context| {
            context.set_transform(transform);
            draw(context);
        });
        let (left, middle, right) = (pixel(&pixels, 20, 32), pixel(&pixels, 48, 32), pixel(&pixels, 76, 32));
        assert!(is_reddish(left), "{name}: the left of the gradient: {left:?}");
        assert!(is_purple(middle), "{name}: the middle of the gradient: {middle:?}");
        assert!(is_bluish(right), "{name}: the right of the gradient: {right:?}");
    }

    // Turned a quarter: the box is device (48, 16) to (80, 80) and the gradient runs down.
    let turned = Matrix::create_scale(2.0, 2.0) * Matrix::create_rotation(std::f64::consts::FRAC_PI_2) * Matrix::create_translation(88.0, 8.0);
    for (name, draw) in &shapes {
        let pixels = render(&device, |context| {
            context.set_transform(turned);
            draw(context);
        });
        let (top, middle, bottom) = (pixel(&pixels, 64, 20), pixel(&pixels, 64, 48), pixel(&pixels, 64, 76));
        assert!(is_reddish(top), "{name}, turned: the start of the gradient: {top:?}");
        assert!(is_purple(middle), "{name}, turned: the middle of the gradient: {middle:?}");
        assert!(is_bluish(bottom), "{name}, turned: the end of the gradient: {bottom:?}");
    }
}

/// The relative transform of a brush acts on the box as a unit square: mirrored there, the
/// gradient runs the other way.
#[test]
fn the_relative_transform_of_a_brush_acts_on_the_unit_square() {
    use ferroui_base::media::immutable::ImmutableTransform;
    let Some(device) = device() else { return };
    let mirrored = Matrix::create_scale(-1.0, 1.0) * Matrix::create_translation(1.0, 0.0);
    let brush = ImmutableLinearGradientBrush::new(
        &[
            ImmutableGradientStop::new(0.0, Color::from_rgb(255, 0, 0)),
            ImmutableGradientStop::new(1.0, Color::from_rgb(0, 0, 255)),
        ],
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0.0, 0.5, RelativeUnit::Relative)),
        Some(RelativePoint::new(1.0, 0.5, RelativeUnit::Relative)),
        Some(Rc::new(ImmutableTransform::new(mirrored))),
    );
    let pixels = render(&device, |context| {
        context.draw_rectangle(Some(&brush as &dyn IBrush), None, RoundedRect::from(Rect::new(16.0, 16.0, 64.0, 32.0)), &BoxShadows::default());
    });
    let (left, right) = (pixel(&pixels, 20, 32), pixel(&pixels, 76, 32));
    assert!(is_bluish(left), "the left of the mirrored gradient: {left:?}");
    assert!(is_reddish(right), "the right of the mirrored gradient: {right:?}");
}

#[test]
fn an_opaque_rectangle_on_whole_pixels_keeps_the_order_of_drawing() {
    // The engine draws an opaque rectangle on whole pixels as its exact quad without blending:
    // what is drawn before it is covered, what is drawn after it is over it, the clip of its
    // scope holds, and a rectangle off the pixels or a translucent one is drawn with coverage.
    let Some(device) = device() else { return };
    let red = solid(255, 0, 0);
    let blue = solid(0, 0, 255);
    let green = solid(0, 255, 0);
    let half_red = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(128, 255, 0, 0)));
    let pixels = render(&device, |context| {
        let fill = |context: &mut ProGpuDrawingContext, brush: &Rc<ImmutableSolidColorBrush>, rect: Rect| {
            context.draw_rectangle(Some(brush.as_ref() as &dyn IBrush), None, RoundedRect::from(rect), &BoxShadows::default());
        };
        fill(context, &red, Rect::new(0.0, 0.0, 48.0, 48.0));
        fill(context, &blue, Rect::new(8.0, 8.0, 32.0, 32.0));
        fill(context, &green, Rect::new(16.0, 16.0, 8.0, 8.0));
        context.push_clip(Rect::new(48.0, 0.0, 24.0, 24.0));
        fill(context, &blue, Rect::new(40.0, 0.0, 48.0, 48.0));
        context.pop_clip();
        context.set_transform(Matrix::create_scale(2.0, 2.0));
        fill(context, &blue, Rect::new(4.0, 30.0, 4.0, 4.0));
        context.set_transform(Matrix::IDENTITY);
        fill(context, &half_red, Rect::new(56.0, 56.0, 16.0, 16.0));
        fill(context, &blue, Rect::new(80.5, 80.0, 8.0, 8.0));
        context.push_opacity(0.5, Some(Rect::new(0.0, 80.0, 16.0, 16.0)));
        fill(context, &blue, Rect::new(0.0, 80.0, 16.0, 16.0));
        context.pop_opacity();
    });
    assert_eq!([255, 0, 0, 255], pixel(&pixels, 4, 4), "drawn before, outside");
    assert_eq!([0, 0, 255, 255], pixel(&pixels, 10, 10), "the opaque rectangle over what was drawn before");
    assert_eq!([0, 255, 0, 255], pixel(&pixels, 20, 20), "drawn after, over it");
    assert_eq!([0, 0, 255, 255], pixel(&pixels, 60, 10), "inside the clip");
    assert_eq!([255, 255, 255, 255], pixel(&pixels, 60, 30), "outside the clip");
    assert_eq!([255, 0, 0, 255], pixel(&pixels, 44, 30), "outside the clip, drawn before");
    assert_eq!([0, 0, 255, 255], pixel(&pixels, 12, 64), "under a scale, on whole pixels");
    let blended = pixel(&pixels, 64, 64);
    assert!(blended[1] > 100 && blended[1] < 160 && blended[0] == 255, "a translucent rectangle blends: {blended:?}");
    let faded = pixel(&pixels, 8, 88);
    assert!(faded[0] > 100 && faded[0] < 160 && faded[2] == 255, "under an opacity, it is drawn into the layer: {faded:?}");
    let edge = pixel(&pixels, 80, 84);
    assert!(edge[0] > 100 && edge[0] < 160 && edge[2] == 255, "a rectangle off the pixels is antialiased: {edge:?}");
}

#[test]
fn many_clipped_clears_in_one_frame_keep_their_order() {
    // Each clear replaces the pixels of its clip in the order of drawing; thousands of them in
    // one frame are drawn inside the pass of the target.
    let Some(device) = device() else { return };
    let blue = solid(0, 0, 255);
    let pixels = render(&device, |context| {
        for index in 0..2000 {
            let x = f64::from(index % 12) * 8.0;
            let y = f64::from((index / 12) % 12) * 8.0;
            context.push_clip(Rect::new(x, y, 8.0, 8.0));
            context.clear(if index % 2 == 0 { Color::from_rgb(255, 0, 0) } else { Color::from_rgb(0, 255, 0) });
            context.pop_clip();
        }
        context.draw_rectangle(Some(blue.as_ref() as &dyn IBrush), None, RoundedRect::from(Rect::new(0.0, 0.0, 8.0, 8.0)), &BoxShadows::default());
    });
    // 2000 clears over 144 cells: cell i was last cleared by clear 1872 + i (i < 128) or 1728 + i.
    for cell in 1..144u32 {
        let last = if cell < 128 { 1872 + cell } else { 1728 + cell };
        let expected = if last % 2 == 0 { [255, 0, 0, 255] } else { [0, 255, 0, 255] };
        assert_eq!(expected, pixel(&pixels, (cell % 12) * 8 + 4, (cell / 12) * 8 + 4), "cell {cell}");
    }
    assert_eq!([0, 0, 255, 255], pixel(&pixels, 4, 4), "drawn after the clears");
}

#[test]
fn analytic_shape_recognition_and_geometry_fast_paths() {
    use crate::geometry::{AnalyticShape, PathBuilder};
    use ferroui_base::platform::IGeometryContext;

    // 1. Standard rectangle and ellipse.
    assert!(matches!(PathData::rectangle(Rect::new(4.0, 6.0, 40.0, 20.0)).analytic_shape(), Some(AnalyticShape::RoundedRect(r)) if !r.is_rounded()));
    assert!(matches!(PathData::ellipse(Rect::new(4.0, 6.0, 40.0, 20.0)).analytic_shape(), Some(AnalyticShape::Ellipse(_))));

    // 2. Cubic-bezier rounded rectangle (including zero-radius degenerate cubics as emitted by design canvases).
    let make_cubic_rrect = |rect: Rect, r: f64| -> PathData {
        const K: f64 = 0.5522847498307936;
        let (x, y, right, bottom) = (rect.x, rect.y, rect.x + rect.width, rect.y + rect.height);
        let mut b = PathBuilder::default();
        b.begin_figure(Point::new(x + r, y), true);
        b.line_to(Point::new(right - r, y), true);
        b.cubic_bezier_to(Point::new(right - r * (1.0 - K), y), Point::new(right, y + r * (1.0 - K)), Point::new(right, y + r), true);
        b.line_to(Point::new(right, bottom - r), true);
        b.cubic_bezier_to(Point::new(right, bottom - r * (1.0 - K)), Point::new(right - r * (1.0 - K), bottom), Point::new(right - r, bottom), true);
        b.line_to(Point::new(x + r, bottom), true);
        b.cubic_bezier_to(Point::new(x + r * (1.0 - K), bottom), Point::new(x, bottom - r * (1.0 - K)), Point::new(x, bottom - r), true);
        b.line_to(Point::new(x, y + r), true);
        b.cubic_bezier_to(Point::new(x, y + r * (1.0 - K)), Point::new(x + r * (1.0 - K), y), Point::new(x + r, y), true);
        b.end_figure(true);
        b.finish()
    };

    let sharp = make_cubic_rrect(Rect::new(10.0, 12.0, 60.0, 40.0), 0.0);
    assert!(matches!(sharp.analytic_shape(), Some(AnalyticShape::RoundedRect(rr)) if !rr.is_rounded() && (rr.rect.width - 60.0).abs() < 1e-3));

    let rounded = make_cubic_rrect(Rect::new(10.0, 12.0, 60.0, 40.0), 12.0);
    assert!(matches!(rounded.analytic_shape(), Some(AnalyticShape::RoundedRect(rr)) if (rr.radii_top_left.x - 12.0).abs() < 1e-2 && rr.is_uniform()));

    // 3. Non-rounded polygon (triangle) must NOT be misclassified.
    let mut tri = PathBuilder::default();
    tri.begin_figure(Point::new(0.0, 0.0), true);
    tri.line_to(Point::new(40.0, 0.0), true);
    tri.line_to(Point::new(20.0, 40.0), true);
    tri.end_figure(true);
    assert!(tri.finish().analytic_shape().is_none());

    // 4. GPU parity: drawing a cubic rounded rectangle via draw_geometry matches draw_rectangle,
    //    and push_geometry_clip clips analytically at the rounded corners.
    let Some(device) = device() else { return };
    let red = solid(220, 40, 40);
    let geom = ProGpuGeometry::new(rounded);
    let via_geom = render(&device, |ctx| {
        ctx.draw_geometry(Some(red.as_ref() as &dyn IBrush), None, geom.as_ref());
    });
    let via_rect = render(&device, |ctx| {
        let rr = RoundedRect::from_uniform_radii(Rect::new(10.0, 12.0, 60.0, 40.0), Vector::new(12.0, 12.0));
        ctx.draw_rectangle(Some(red.as_ref() as &dyn IBrush), None, rr, &BoxShadows::default());
    });
    assert_eq!(via_geom, via_rect, "cubic rounded-rect geometry must render identically to analytic draw_rectangle");

    let clipped = render(&device, |ctx| {
        ctx.push_geometry_clip(geom.as_ref());
        ctx.draw_rectangle(Some(red.as_ref() as &dyn IBrush), None, RoundedRect::from(Rect::new(0.0, 0.0, 96.0, 96.0)), &BoxShadows::default());
        ctx.pop_geometry_clip();
    });
    assert_eq!([220, 40, 40, 255], pixel(&clipped, 40, 32), "inside rounded geometry clip");
    assert_eq!([255, 255, 255, 255], pixel(&clipped, 11, 13), "outside rounded corner of geometry clip");
}

fn render_on_gpu(gpu: &Rc<crate::gpu::Gpu>, draw: impl FnOnce(&mut ProGpuDrawingContext)) -> Vec<u8> {
    let target = crate::gpu::GpuTexture::new(gpu.device(), SIZE, SIZE);
    let target_for_cb = target.clone();
    let gpu_for_cb = gpu.clone();
    let mut ctx = ProGpuDrawingContext::with_gpu(
        gpu.take_scene(),
        Some(gpu.clone()),
        Some(Box::new(move |mut recording| {
            let engine = gpu_for_cb.offscreen().expect("offscreen engine");
            recording
                .render(engine, target_for_cb.view(), SIZE, SIZE, false)
                .expect("render frame");
            gpu_for_cb.return_scene(recording.scene);
        })),
    )
    .with_viewport(ferroui_base::PixelSize::new(SIZE as i32, SIZE as i32));
    ctx.clear(Color::from_rgb(255, 255, 255));
    draw(&mut ctx);
    ctx.dispose();
    target.read()
}

fn solid_bitmap(w: i32, h: i32, rgba: [u8; 4]) -> crate::ProGpuBitmap {
    let mut bytes = Vec::with_capacity((w * h * 4) as usize);
    for _ in 0..(w * h) {
        bytes.extend_from_slice(&rgba);
    }
    crate::ProGpuBitmap::from_pixels(
        ferroui_base::platform::PixelFormat::RGBA8888,
        ferroui_base::platform::AlphaFormat::Premul,
        &bytes,
        ferroui_base::PixelSize::new(w, h),
        Vector::new(96.0, 96.0),
        w * 4,
    )
    .expect("bitmap")
}

#[test]
fn atlas_packed_bitmaps_share_one_page_and_have_zero_bilinear_edge_bleed() {
    use ferroui_base::media::imaging::BitmapInterpolationMode;
    use ferroui_base::media::RenderOptions;
    let Ok(dev) = ProGpuDevice::new() else {
        crate::skip_or_fail_gpu_test("no WebGPU device");
        return;
    };
    let gpu = crate::gpu::Gpu::new(dev);
    let red = solid_bitmap(32, 32, [255, 0, 0, 255]);
    let blue = solid_bitmap(32, 32, [0, 0, 255, 255]);
    let pixels = render_on_gpu(&gpu, |ctx| {
        ctx.push_render_options(RenderOptions {
            bitmap_interpolation_mode: BitmapInterpolationMode::HighQuality,
            ..RenderOptions::default()
        });
        ctx.draw_bitmap(&red, 1.0, Rect::new(0.0, 0.0, 32.0, 32.0), Rect::new(0.0, 0.0, 48.0, 48.0));
        ctx.draw_bitmap(&blue, 1.0, Rect::new(0.0, 0.0, 32.0, 32.0), Rect::new(48.0, 0.0, 48.0, 48.0));
        ctx.pop_render_options();
    });
    assert_eq!(gpu.bitmap_cache_entry_count(), 2, "both bitmaps cached");
    assert_eq!(
        gpu.bitmap_cache_gpu_bytes(),
        u64::from(crate::image_memory::ATLAS_SMALL_PAGE_DIM) * u64::from(crate::image_memory::ATLAS_SMALL_PAGE_DIM) * 4,
        "both thumbnails must share one single 576x576 shelf atlas page"
    );
    // Check interior AND extreme edges of both upscaled tiles for zero bleed from neighbor tile.
    for &(x, y) in &[(0, 0), (24, 24), (47, 0), (47, 47), (0, 47)] {
        assert_eq!([255, 0, 0, 255], pixel(&pixels, x, y), "red tile edge ({x},{y}) must not bleed blue");
    }
    for &(x, y) in &[(48, 0), (72, 24), (95, 0), (95, 47), (48, 47)] {
        assert_eq!([0, 0, 255, 255], pixel(&pixels, x, y), "blue tile edge ({x},{y}) must not bleed red");
    }
}

#[test]
fn clip_culled_bitmaps_allocate_zero_gpu_textures() {
    let Ok(dev) = ProGpuDevice::new() else {
        crate::skip_or_fail_gpu_test("no WebGPU device");
        return;
    };
    let gpu = crate::gpu::Gpu::new(dev);
    let offscreen = solid_bitmap(128, 128, [10, 200, 30, 255]);
    let _ = render_on_gpu(&gpu, |ctx| {
        ctx.push_clip(Rect::new(0.0, 0.0, 48.0, 48.0));
        ctx.draw_bitmap(&offscreen, 1.0, Rect::new(0.0, 0.0, 128.0, 128.0), Rect::new(64.0, 64.0, 32.0, 32.0));
        ctx.pop_clip();
    });
    assert_eq!(gpu.bitmap_cache_entry_count(), 0, "clipped-out bitmap must not upload");
    assert_eq!(gpu.bitmap_cache_gpu_bytes(), 0, "clipped-out bitmap must allocate zero GPU bytes");
}

#[test]
fn vt_s3_fifo_forward_scroll_bounds_gpu_memory_and_reclaims_retired() {
    let Ok(dev) = ProGpuDevice::new() else {
        crate::skip_or_fail_gpu_test("no WebGPU device");
        return;
    };
    let gpu = crate::gpu::Gpu::new(dev);
    // 16 distinct dedicated 600x600 bitmaps (~1.44 MiB each = ~23 MiB total) scrolled 1 per frame.
    let mut bitmaps = Vec::new();
    let max_expected = crate::image_memory::INACTIVE_SMALL_MAX_BYTES + 600 * 600 * 4 * 2;
    for i in 0..16u8 {
        let bmp = solid_bitmap(600, 600, [i.wrapping_mul(17), 80, 160, 255]);
        let _ = render_on_gpu(&gpu, |ctx| {
            ctx.draw_bitmap(&bmp, 1.0, Rect::new(0.0, 0.0, 600.0, 600.0), Rect::new(0.0, 0.0, 96.0, 96.0));
        });
        assert!(
            gpu.bitmap_cache_gpu_bytes() <= max_expected,
            "forward scroll GPU cache {} exceeded scan-resistant bound {max_expected}",
            gpu.bitmap_cache_gpu_bytes()
        );
        bitmaps.push(bmp);
    }
    drop(bitmaps);
    let _ = render_on_gpu(&gpu, |_ctx| {});
    assert_eq!(gpu.bitmap_cache_entry_count(), 0, "dropped bitmaps reclaimed on next frame");
    assert_eq!(gpu.bitmap_cache_gpu_bytes(), 0, "GPU bytes drop to zero after all bitmaps dropped");
}

#[test]
fn cold_encoded_bitmap_preserves_lock_and_save_after_gpu_upload() {
    use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
    use ferroui_base::platform::{IBitmapImpl, IReadableBitmapImpl};
    let Ok(dev) = ProGpuDevice::new() else {
        crate::skip_or_fail_gpu_test("no WebGPU device");
        return;
    };
    let gpu = crate::gpu::Gpu::new(dev);
    let src = solid_bitmap(128, 128, [42, 128, 210, 255]);
    let mut png = Vec::new();
    src.save(&mut png, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default()))
        .expect("encode png");
    let decoded = crate::ProGpuBitmap::decode(&png).expect("decode png");
    let _ = render_on_gpu(&gpu, |ctx| {
        ctx.draw_bitmap(&decoded, 1.0, Rect::new(0.0, 0.0, 128.0, 128.0), Rect::new(0.0, 0.0, 96.0, 96.0));
    });
    // Lock must re-materialize bit-exact pixels and stay pinned across dispose().
    let lock = decoded.lock();
    let ptr = lock.address();
    assert!(!ptr.is_null());
    decoded.dispose();
    let mut first = [0u8; 4];
    lock.with_data(&mut |bytes| first.copy_from_slice(&bytes[0..4]));
    assert_eq!(first, [42, 128, 210, 255], "locked pixels stay valid and exact across dispose");
    lock.dispose();
}

#[test]
fn oversized_zoomed_filled_path_and_vector_clip_mask_render_without_error() {
    use crate::geometry::PathBuilder;
    use ferroui_base::platform::IGeometryContext;

    let Some(engine) = device() else { return };
    let render_sized = |draw: &dyn Fn(&mut ProGpuDrawingContext)| -> Vec<u8> {
        let mut context = ProGpuDrawingContext::new(SceneBuilder::new(), None)
            .with_target_size(SIZE, SIZE)
            .with_band_clear();
        context.clear(Color::from_rgb(255, 255, 255));
        draw(&mut context);
        let (mut scene, error) = context.finish();
        assert!(error.is_none(), "recording: {error:?}");
        let stream = scene.build().expect("the stream of the scene").to_vec();
        engine.update_scene(&stream).expect("the scene");
        let dev = engine.device();
        let (texture, view) = dev.create_target(SIZE, SIZE);
        engine.render_scene(scene.scene_id(), scene.generation(), view, SIZE, SIZE, false).expect("oversized path/clip must not fail with status 3");
        let pixels = dev.read_rgba8(texture, SIZE, SIZE);
        // SAFETY: target texture/view created above on this device and unused after release.
        unsafe { dev.release_texture(texture, view) };
        pixels
    };

    // Non-analytic 5-vertex polygon whose 10x zoomed device bounds are 10,000x10,000 px (> 4092 px atlas cap).
    // Its corner sits at device (48, 48): top half (y < 48) and upper-right triangle (x > y) are inside;
    // bottom-left (x < 48, y > 48) and lower triangle (y > x) are outside.
    let mut b = PathBuilder::default();
    b.begin_figure(Point::new(-500.0, -500.0), true);
    b.line_to(Point::new(500.0, -500.0), true);
    b.line_to(Point::new(500.0, 500.0), true);
    b.line_to(Point::new(4.8, 4.8), true);
    b.line_to(Point::new(-500.0, 4.8), true);
    b.end_figure(true);
    let oversized_path = b.finish();
    assert!(oversized_path.analytic_shape().is_none(), "must exercise the non-analytic path pipeline");
    let oversized_geom = ProGpuGeometry::new(oversized_path);
    let zoom10 = Matrix::create_scale(10.0, 10.0);

    // 1. Oversized filled path (solid brush): clips to viewport instead of being skipped.
    let red = solid(220, 40, 40);
    let filled = render_sized(&|ctx| {
        ctx.set_transform(zoom10);
        ctx.draw_geometry(Some(red.as_ref() as &dyn IBrush), None, oversized_geom.as_ref());
    });
    assert_eq!([220, 40, 40, 255], pixel(&filled, 24, 24), "oversized filled path top-left interior");
    assert_eq!([220, 40, 40, 255], pixel(&filled, 80, 60), "oversized filled path right-of-diagonal interior");
    assert_eq!([255, 255, 255, 255], pixel(&filled, 24, 72), "oversized filled path bottom-left exterior");
    assert_eq!([255, 255, 255, 255], pixel(&filled, 60, 80), "oversized filled path below-diagonal exterior");

    // 2. Oversized filled path with a gradient brush preserves brush coordinates across clipping.
    let gradient = ImmutableLinearGradientBrush::new(
        &[
            ImmutableGradientStop::new(0.0, Color::from_rgb(0, 0, 255)),
            ImmutableGradientStop::new(1.0, Color::from_rgb(0, 255, 0)),
        ],
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0.0, 0.0, RelativeUnit::Relative)),
        Some(RelativePoint::new(1.0, 0.0, RelativeUnit::Relative)),
        None,
    );
    let grad_filled = render_sized(&|ctx| {
        ctx.set_transform(zoom10);
        ctx.draw_geometry(Some(&gradient as &dyn IBrush), None, oversized_geom.as_ref());
    });
    assert_ne!([255, 255, 255, 255], pixel(&grad_filled, 24, 24), "oversized gradient path interior renders");
    assert_eq!([255, 255, 255, 255], pixel(&grad_filled, 24, 72), "oversized gradient path exterior stays white");

    // 3. Oversized non-analytic vector clip mask: clips into viewport instead of failing with status 3.
    let blue = solid(30, 90, 220);
    let clipped = render_sized(&|ctx| {
        ctx.set_transform(zoom10);
        ctx.push_geometry_clip(oversized_geom.as_ref());
        ctx.set_transform(Matrix::IDENTITY);
        ctx.draw_rectangle(Some(blue.as_ref() as &dyn IBrush), None, RoundedRect::from(Rect::new(0.0, 0.0, 96.0, 96.0)), &BoxShadows::default());
        ctx.pop_geometry_clip();
    });
    assert_eq!([30, 90, 220, 255], pixel(&clipped, 24, 24), "inside oversized vector clip");
    assert_eq!([30, 90, 220, 255], pixel(&clipped, 80, 60), "inside oversized vector clip right of diagonal");
    assert_eq!([255, 255, 255, 255], pixel(&clipped, 24, 72), "outside oversized vector clip");
    assert_eq!([255, 255, 255, 255], pixel(&clipped, 60, 80), "outside oversized vector clip below diagonal");

    // 4. Oversized translucent rounded rect with drop shadow (difference vector mask > 4092 px) renders without status 3.
    let translucent = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(128, 30, 90, 220)));
    let shadows = BoxShadows::new(BoxShadow {
        offset_x: 0.0,
        offset_y: 4.0,
        blur: 8.0,
        spread: 0.0,
        color: Color::from_argb(140, 0, 0, 0),
        is_inset: false,
    });
    let shadowed = render_sized(&|ctx| {
        ctx.set_transform(zoom10);
        let rr = RoundedRect::from_uniform_radii(Rect::new(-500.0, -500.0, 1000.0, 504.0), Vector::new(4.0, 4.0));
        ctx.draw_rectangle(Some(translucent.as_ref() as &dyn IBrush), None, rr, &shadows);
    });
    assert_ne!([255, 255, 255, 255], pixel(&shadowed, 48, 20), "oversized translucent box shadow card renders interior");

    // 5. Completely off-screen non-analytic vector clip culls child draws to empty without status 3.
    let mut off = PathBuilder::default();
    off.begin_figure(Point::new(2000.0, 2000.0), true);
    off.line_to(Point::new(2100.0, 2000.0), true);
    off.line_to(Point::new(2050.0, 2100.0), true);
    off.end_figure(true);
    let off_geom = ProGpuGeometry::new(off.finish());
    let culled = render_sized(&|ctx| {
        ctx.push_geometry_clip(off_geom.as_ref());
        ctx.draw_rectangle(Some(red.as_ref() as &dyn IBrush), None, RoundedRect::from(Rect::new(0.0, 0.0, 96.0, 96.0)), &BoxShadows::default());
        ctx.pop_geometry_clip();
    });
    assert_eq!([255, 255, 255, 255], pixel(&culled, 48, 48), "off-screen geometry clip culls child draws");
}

fn count_scene_records(stream: &[u8]) -> (usize, usize) {
    use progpu_native_sys::progpu::{
        progpu_native_scene_command, progpu_native_scene_header, progpu_native_scene_resource,
        PROGPU_NATIVE_SCENE_COMMAND_DRAW_PATH, PROGPU_NATIVE_SCENE_RESOURCE_PATH_BATCH,
    };
    let header: progpu_native_scene_header =
        unsafe { std::ptr::read_unaligned(stream.as_ptr().cast()) };
    let mut draw_paths = 0usize;
    for i in 0..header.command_count as usize {
        let off = header.command_offset as usize + i * header.command_stride as usize;
        let cmd: progpu_native_scene_command =
            unsafe { std::ptr::read_unaligned(stream[off..].as_ptr().cast()) };
        if cmd.kind == PROGPU_NATIVE_SCENE_COMMAND_DRAW_PATH {
            draw_paths += 1;
        }
    }
    let mut path_batches = 0usize;
    for i in 0..header.resource_count as usize {
        let off = header.resource_offset as usize + i * header.resource_stride as usize;
        let res: progpu_native_scene_resource =
            unsafe { std::ptr::read_unaligned(stream[off..].as_ptr().cast()) };
        if res.kind == PROGPU_NATIVE_SCENE_RESOURCE_PATH_BATCH {
            path_batches += 1;
        }
    }
    (draw_paths, path_batches)
}

#[test]
fn non_uniform_rounded_rect_and_partial_border_route_analytically_with_exact_pixels() {
    use crate::geometry::AnalyticShape;
    use ferroui_rendering_contracts::media::{BackgroundSizing, GeometryBuilder, GeometryCombineMode, SweepDirection};
    use ferroui_rendering_contracts::platform::{IGeometryContext, IPlatformRenderInterfaceRegion, LtrbPixelRect, PlatformPixelRegion};
    use ferroui_rendering_contracts::{CornerRadius, Size, Thickness};

    let Some(engine) = device() else { return };
    let bound = Rect::new(8.0, 8.0, 80.0, 80.0);
    let thickness = Thickness::new(2.0, 2.0, 0.0, 0.0);
    let corners = CornerRadius::new(12.0, 0.0, 0.0, 0.0);

    let build_winui_rrect = |sizing: BackgroundSizing| -> PathData {
        let kp = GeometryBuilder::calculate_rounded_corners_rectangle_win_ui(bound, thickness, corners, sizing);
        let mut builder = crate::geometry::PathBuilder::default();
        builder.begin_figure(kp.top_left, true);
        builder.line_to(kp.top_right, true);
        let rx = (kp.right_top.x - kp.top_right.x).abs();
        let ry = (kp.top_right.y - kp.right_top.y).abs();
        builder.arc_to(kp.right_top, Size::new(rx, ry), 0.0, false, SweepDirection::Clockwise, true);
        builder.line_to(kp.right_bottom, true);
        let rx = (kp.right_bottom.x - kp.bottom_right.x).abs();
        let ry = (kp.bottom_right.y - kp.right_bottom.y).abs();
        if rx != 0.0 || ry != 0.0 {
            builder.arc_to(kp.bottom_right, Size::new(rx, ry), 0.0, false, SweepDirection::Clockwise, true);
        }
        builder.line_to(kp.bottom_left, true);
        let rx = (kp.bottom_left.x - kp.left_bottom.x).abs();
        let ry = (kp.bottom_left.y - kp.left_bottom.y).abs();
        if rx != 0.0 || ry != 0.0 {
            builder.arc_to(kp.left_bottom, Size::new(rx, ry), 0.0, false, SweepDirection::Clockwise, true);
        }
        builder.line_to(kp.left_top, true);
        let rx = (kp.top_left.x - kp.left_top.x).abs();
        let ry = (kp.top_left.y - kp.left_top.y).abs();
        if rx != 0.0 || ry != 0.0 {
            builder.arc_to(kp.top_left, Size::new(rx, ry), 0.0, false, SweepDirection::Clockwise, true);
        }
        builder.end_figure(true);
        builder.finish()
    };

    let bg_data = build_winui_rrect(BackgroundSizing::InnerBorderEdge);
    assert!(
        matches!(bg_data.analytic_shape(), Some(AnalyticShape::RoundedRect(_))),
        "WinUI inner background geometry must recognize as AnalyticShape::RoundedRect"
    );
    let outer_data = build_winui_rrect(BackgroundSizing::OuterBorderEdge);
    let inner_data = build_winui_rrect(BackgroundSizing::InnerBorderEdge);
    let border_data = outer_data
        .combine(&inner_data, GeometryCombineMode::Exclude)
        .expect("combined partial rounded border");
    assert!(
        matches!(border_data.analytic_shape(), Some(AnalyticShape::RoundedBorder(b)) if b.uniform_radius && b.needs_clip),
        "NavigationView-style partial rounded border must recognize as uniform AnalyticShape::RoundedBorder"
    );

    let bg_geom = ProGpuGeometry::new(bg_data);
    let border_geom = ProGpuGeometry::new(border_data);
    let fill = solid(220, 235, 250);
    let stroke = solid(20, 40, 220);

    // Record scene with 16 disjoint clip region slices and verify ZERO DRAW_PATH / PATH_BATCH records.
    let mut context = ProGpuDrawingContext::new(SceneBuilder::new(), None)
        .with_viewport(ferroui_rendering_contracts::PixelSize::new(SIZE as i32, SIZE as i32));
    let white = solid(255, 255, 255);
    context.draw_rectangle(Some(white.as_ref() as &dyn IBrush), None, RoundedRect::from(Rect::new(0.0, 0.0, SIZE as f64, SIZE as f64)), &BoxShadows::default());
    let region = PlatformPixelRegion::new();
    for i in 0..16i32 {
        region.add_rect(LtrbPixelRect::new(0, i * 6, SIZE as i32, (i + 1) * 6));
    }
    context.push_clip_region(&region);
    context.draw_geometry(Some(fill.as_ref() as &dyn IBrush), None, bg_geom.as_ref());
    context.draw_geometry(Some(stroke.as_ref() as &dyn IBrush), None, border_geom.as_ref());
    context.pop_clip();
    let (mut scene, error) = context.finish();
    assert!(error.is_none(), "recording: {error:?}");
    let stream = scene.build().expect("scene stream").to_vec();
    let (draw_paths, path_batches) = count_scene_records(&stream);
    assert_eq!(draw_paths, 0, "analytic non-uniform rrect + partial border must emit 0 DRAW_PATH commands");
    assert_eq!(path_batches, 0, "analytic non-uniform rrect + partial border must upload 0 PATH_BATCH resources");

    engine.update_scene(&stream).expect("update scene");
    let dev = engine.device();
    let (tex, view) = dev.create_target(SIZE, SIZE);
    engine.render_scene(scene.scene_id(), scene.generation(), view, SIZE, SIZE, false).expect("render");
    let pixels = dev.read_rgba8(tex, SIZE, SIZE);
    unsafe { dev.release_texture(tex, view) };

    assert_eq!([255, 255, 255, 255], pixel(&pixels, 9, 9), "outside top-left rounded corner stays white");
    assert_eq!([20, 40, 220, 255], pixel(&pixels, 48, 9), "top straight border edge");
    assert_eq!([20, 40, 220, 255], pixel(&pixels, 9, 48), "left straight border edge");
    assert_eq!([20, 40, 220, 255], pixel(&pixels, 86, 9), "top-right sharp corner top border");
    assert_eq!([220, 235, 250, 255], pixel(&pixels, 86, 12), "top-right below top border is sharp background");
    assert_eq!([220, 235, 250, 255], pixel(&pixels, 86, 48), "inactive right side has no border");
    assert_eq!([220, 235, 250, 255], pixel(&pixels, 48, 86), "inactive bottom side has no border");
    assert_eq!([220, 235, 250, 255], pixel(&pixels, 48, 48), "interior background fill");
    let arc_px = pixel(&pixels, 12, 12);
    assert!(arc_px[2] > 180 && arc_px[0] < 100, "top-left rounded border arc must be blue, got {arc_px:?}");

    // Inside an isolated opacity layer, non-uniform RoundedRect(12,0,0,0) must still keep sharp TR/BR/BL corners.
    let layered = render(&engine, |ctx| {
        ctx.push_opacity(0.5, Some(Rect::new(0.0, 0.0, SIZE as f64, SIZE as f64)));
        ctx.draw_geometry(Some(stroke.as_ref() as &dyn IBrush), None, bg_geom.as_ref());
        ctx.pop_opacity();
    });
    assert_eq!([255, 255, 255, 255], pixel(&layered, 9, 9), "layered TL exterior stays white");
    let tr = pixel(&layered, 86, 11);
    assert!(tr[2] > 200 && tr[0] < 180, "layered TR sharp corner must be filled (not rounded!), got {tr:?}");
    let br = pixel(&layered, 86, 86);
    assert!(br[2] > 200 && br[0] < 180, "layered BR sharp corner must be filled, got {br:?}");
}

#[test]
fn multi_rect_clip_region_over_complex_path_shares_one_path_batch_resource() {
    use crate::geometry::PathBuilder;
    use ferroui_base::platform::IGeometryContext;
    use ferroui_rendering_contracts::platform::{IPlatformRenderInterfaceRegion, LtrbPixelRect, PlatformPixelRegion};

    let Some(engine) = device() else { return };
    // Non-analytic concave pentagon covering most of the 96x96 target.
    let mut b = PathBuilder::default();
    b.begin_figure(Point::new(4.0, 4.0), true);
    b.line_to(Point::new(92.0, 4.0), true);
    b.line_to(Point::new(92.0, 92.0), true);
    b.line_to(Point::new(48.0, 60.0), true);
    b.line_to(Point::new(4.0, 92.0), true);
    b.end_figure(true);
    let data = b.finish();
    assert!(data.analytic_shape().is_none(), "concave pentagon must use the path pipeline");
    let geom = ProGpuGeometry::new(data);
    let red = solid(220, 30, 30);

    // 12 disjoint horizontal bands across the target.
    let region = PlatformPixelRegion::new();
    for i in 0..12i32 {
        region.add_rect(LtrbPixelRect::new(0, i * 8, SIZE as i32, i * 8 + 4));
    }
    let mut context = ProGpuDrawingContext::new(SceneBuilder::new(), None)
        .with_viewport(ferroui_rendering_contracts::PixelSize::new(SIZE as i32, SIZE as i32));
    let white = solid(255, 255, 255);
    context.draw_rectangle(Some(white.as_ref() as &dyn IBrush), None, RoundedRect::from(Rect::new(0.0, 0.0, SIZE as f64, SIZE as f64)), &BoxShadows::default());
    context.push_clip_region(&region);
    context.draw_geometry(Some(red.as_ref() as &dyn IBrush), None, geom.as_ref());
    context.pop_clip();
    let (mut scene, error) = context.finish();
    assert!(error.is_none(), "recording: {error:?}");
    let stream = scene.build().expect("scene stream").to_vec();
    let (draw_paths, path_batches) = count_scene_records(&stream);
    assert_eq!(path_batches, 1, "multi-rect clip region must upload exactly ONE shared PATH_BATCH resource");
    assert_eq!(draw_paths, 11, "expected 11 intersecting slices out of 12 (first slice y=[0,4) stops at y=4)");

    engine.update_scene(&stream).expect("update scene");
    let dev = engine.device();
    let (tex, view) = dev.create_target(SIZE, SIZE);
    engine.render_scene(scene.scene_id(), scene.generation(), view, SIZE, SIZE, false).expect("render");
    let pixels = dev.read_rgba8(tex, SIZE, SIZE);
    unsafe { dev.release_texture(tex, view) };

    assert_eq!([220, 30, 30, 255], pixel(&pixels, 48, 10), "inside slice y=[8,12)");
    assert_eq!([255, 255, 255, 255], pixel(&pixels, 48, 14), "gap between slices y=[12,16) stays white");
    assert_eq!([220, 30, 30, 255], pixel(&pixels, 10, 82), "inside lower-left leg of concave pentagon");
    assert_eq!([255, 255, 255, 255], pixel(&pixels, 48, 82), "inside concave notch stays white");
}

#[test]
fn large_container_rounded_rect_and_border_strips_are_seam_free_and_zero_path_batch() {
    use crate::geometry::PathBuilder;
    use ferroui_base::platform::IGeometryContext;
    use ferroui_rendering_contracts::media::{BackgroundSizing, GeometryBuilder, GeometryCombineMode, SweepDirection};
    use ferroui_rendering_contracts::{CornerRadius, Size, Thickness};

    let Some(engine) = device() else { return };
    let bound = Rect::new(16.0, 16.0, 320.0, 280.0);
    let thickness = Thickness::new(2.0, 2.0, 0.0, 0.0);
    let radius = CornerRadius::new(10.0, 0.0, 0.0, 0.0);
    let build_winui_rrect = |sizing: BackgroundSizing| -> crate::geometry::PathData {
        let kp = GeometryBuilder::calculate_rounded_corners_rectangle_win_ui(bound, thickness, radius, sizing);
        let mut builder = PathBuilder::default();
        builder.begin_figure(kp.top_left, true);
        builder.line_to(kp.top_right, true);
        let rx = (kp.right_top.x - kp.top_right.x).abs();
        let ry = (kp.top_right.y - kp.right_top.y).abs();
        builder.arc_to(kp.right_top, Size::new(rx, ry), 0.0, false, SweepDirection::Clockwise, true);
        builder.line_to(kp.right_bottom, true);
        let rx = (kp.right_bottom.x - kp.bottom_right.x).abs();
        let ry = (kp.bottom_right.y - kp.right_bottom.y).abs();
        if rx != 0.0 || ry != 0.0 {
            builder.arc_to(kp.bottom_right, Size::new(rx, ry), 0.0, false, SweepDirection::Clockwise, true);
        }
        builder.line_to(kp.bottom_left, true);
        let rx = (kp.bottom_left.x - kp.left_bottom.x).abs();
        let ry = (kp.bottom_left.y - kp.left_bottom.y).abs();
        if rx != 0.0 || ry != 0.0 {
            builder.arc_to(kp.left_bottom, Size::new(rx, ry), 0.0, false, SweepDirection::Clockwise, true);
        }
        builder.line_to(kp.left_top, true);
        let rx = (kp.top_left.x - kp.left_top.x).abs();
        let ry = (kp.top_left.y - kp.left_top.y).abs();
        if rx != 0.0 || ry != 0.0 {
            builder.arc_to(kp.top_left, Size::new(rx, ry), 0.0, false, SweepDirection::Clockwise, true);
        }
        builder.end_figure(true);
        builder.finish()
    };

    let bg_geom = ProGpuGeometry::new(build_winui_rrect(BackgroundSizing::InnerBorderEdge));
    let outer = build_winui_rrect(BackgroundSizing::OuterBorderEdge);
    let inner = build_winui_rrect(BackgroundSizing::InnerBorderEdge);
    let border_geom = ProGpuGeometry::new(outer.combine(&inner, GeometryCombineMode::Exclude).expect("border"));

    // Semi-transparent fill and border catch any 1px overlap or gap across snapped strip seams.
    let fill = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(128, 40, 120, 220)));
    let border_brush = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(128, 220, 40, 40)));
    let white = solid(255, 255, 255);

    for scale in [1.0f64, 1.25f64] {
        let w = (400.0 * scale).ceil() as u32;
        let h = (340.0 * scale).ceil() as u32;
        let mut context = ProGpuDrawingContext::new(SceneBuilder::new(), None)
            .with_viewport(ferroui_rendering_contracts::PixelSize::new(w as i32, h as i32));
        context.draw_rectangle(
            Some(white.as_ref() as &dyn IBrush),
            None,
            RoundedRect::from(Rect::new(0.0, 0.0, w as f64, h as f64)),
            &BoxShadows::default(),
        );
        context.set_transform(Matrix::create_scale(scale, scale));
        context.draw_geometry(Some(fill.as_ref() as &dyn IBrush), None, bg_geom.as_ref());
        context.draw_geometry(Some(border_brush.as_ref() as &dyn IBrush), None, border_geom.as_ref());
        let (mut scene, error) = context.finish();
        assert!(error.is_none(), "recording scale={scale}: {error:?}");
        let stream = scene.build().expect("scene stream").to_vec();
        let (draw_paths, path_batches) = count_scene_records(&stream);
        assert_eq!(draw_paths, 0, "large container scale={scale} must emit 0 DRAW_PATH");
        assert_eq!(path_batches, 0, "large container scale={scale} must upload 0 PATH_BATCH");

        engine.update_scene(&stream).expect("update scene");
        let dev = engine.device();
        let (tex, view) = dev.create_target(w, h);
        engine.render_scene(scene.scene_id(), scene.generation(), view, w, h, false).expect("render");
        let pixels = dev.read_rgba8(tex, w, h);
        unsafe { dev.release_texture(tex, view) };
        let px = |x: u32, y: u32| -> [u8; 4] {
            let i = ((y * w + x) * 4) as usize;
            [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
        };

        // Outside rounded top-left corner remains white.
        let ox = (16.5 * scale) as u32;
        let oy = (16.5 * scale) as u32;
        assert_eq!([255, 255, 255, 255], px(ox, oy), "scale={scale} outside TL corner");

        // Interior pixels across the snapped horizontal seam y = 16 + 10..12 must be identical (no seam!).
        let ref_bg = px((180.0 * scale) as u32, (160.0 * scale) as u32);
        let seam_x = (180.0 * scale) as u32;
        let seam_y0 = (22.0 * scale) as u32;
        let seam_y1 = (32.0 * scale) as u32;
        for y in seam_y0..=seam_y1 {
            let got = px(seam_x, y);
            assert!(
                (0..4).all(|c| got[c].abs_diff(ref_bg[c]) <= 1),
                "scale={scale} horizontal strip seam at ({seam_x},{y}): got {got:?}, expected {ref_bg:?}"
            );
        }

        // Top border edge across the snapped vertical seam x = 16 + 10..14 must be uniform (no seam!).
        let top_y = (16.8 * scale) as u32;
        let ref_top = px((180.0 * scale) as u32, top_y);
        assert!(ref_top[0] > 200 && ref_top[2] < 160, "scale={scale} top border must be reddish, got {ref_top:?}");
        for x in ((28.0 * scale) as u32)..=((34.0 * scale) as u32) {
            let got = px(x, top_y);
            assert!(
                (0..4).all(|c| got[c].abs_diff(ref_top[c]) <= 2),
                "scale={scale} top border seam at ({x},{top_y}): got {got:?}, expected {ref_top:?}"
            );
        }
    }
}

#[test]
fn progress_ring_shape_transform_and_trimmed_ellipse_render_centered_clockwise_from_top() {
    use ferroui_base::rendering::composition::server::{render_shapes, ServerCompositionVisual, ServerShapeVisual};
    use ferroui_base::rendering::composition::CompositionStrokeCap;
    use ferroui_controls::testing::{CompositorTestServices, TestServices};

    let Some(engine) = device() else { return };
    let render_interface: Rc<dyn ferroui_base::platform::IPlatformRenderInterface> =
        Rc::new(crate::ProGpuPlatformRenderInterface::new());
    let services = CompositorTestServices::start(TestServices {
        render_interface: Some(render_interface),
        ..TestServices::default()
    });
    let compositor = services.compositor();

    let render_ring = |rotation_deg: f32, trim_end: f32, scale: Vector| -> Vec<u8> {
        let visual = compositor.create_shape_visual();
        visual.set_size(Vector::new(80.0, 80.0));
        let container = compositor.create_container_shape();
        container.set_transform_matrix(Matrix::new(5.0, 0.0, 0.0, 5.0, 40.0, 40.0));
        container.set_rotation_angle_in_degrees(rotation_deg);
        container.set_scale(scale);
        let ellipse = compositor.create_ellipse_geometry();
        ellipse.set_radius(Vector::new(7.0, 7.0));
        ellipse.set_trim_start(0.0);
        ellipse.set_trim_end(trim_end);
        let sprite = compositor.create_sprite_shape_with_geometry(Some((*ellipse).clone()));
        sprite.set_stroke_brush(Some((*compositor.create_color_brush_with_color(Color::from_rgb(0, 0, 255))).clone()));
        sprite.set_stroke_thickness(1.5);
        sprite.set_stroke_start_cap(CompositionStrokeCap::Round);
        sprite.set_stroke_end_cap(CompositionStrokeCap::Round);
        container.shapes().append((*sprite).clone());
        visual.shapes().append((*container).clone());
        services.run_jobs();

        let server = compositor.server().get::<ServerCompositionVisual>(visual.server()).expect("server visual");
        let shapes = server.content_as::<ServerShapeVisual>().expect("ServerShapeVisual").shapes();
        render(&engine, |context| {
            context.push_clip(Rect::new(0.0, 0.0, 80.0, 80.0));
            render_shapes(context, &shapes, Matrix::IDENTITY, Matrix::IDENTITY);
            context.pop_clip();
        })
    };

    let is_blue = |p: [u8; 4]| p[2] > 180 && p[0] < 80 && p[1] < 80;
    let is_white = |p: [u8; 4]| p == [255, 255, 255, 255];

    // 25% trimmed ellipse at 0°/90°/180°/270° must sweep TR -> BR -> BL -> TL while staying strictly inside [0..80].
    let quadrants = [(65u32, 15u32), (65, 65), (15, 65), (15, 15)];
    for (idx, deg) in [0.0f32, 90.0, 180.0, 270.0].into_iter().enumerate() {
        let pixels = render_ring(deg, 0.25, Vector::new(1.0, 1.0));
        for (q, &(qx, qy)) in quadrants.iter().enumerate() {
            let p = pixel(&pixels, qx, qy);
            if q == idx {
                assert!(is_blue(p), "deg={deg}: expected blue arc at quadrant {q} ({qx},{qy}), got {p:?}");
            } else {
                assert!(is_white(p), "deg={deg}: expected white at quadrant {q} ({qx},{qy}), got {p:?}");
            }
        }
        assert!(is_white(pixel(&pixels, 40, 40)), "deg={deg}: center must stay white");
        assert!(is_white(pixel(&pixels, 88, 40)), "deg={deg}: outside right must stay white");
        assert!(is_white(pixel(&pixels, 40, 88)), "deg={deg}: outside bottom must stay white");
    }

    // Tiny start dot (TrimEnd=0.0001) renders a round cap at 12 o'clock without flashing a full circle.
    let dot_pixels = render_ring(0.0, 0.0001, Vector::new(1.0, 1.0));
    assert!(is_blue(pixel(&dot_pixels, 40, 5)), "start dot at 12 o'clock missing: {:?}", pixel(&dot_pixels, 40, 5));
    assert!(is_white(pixel(&dot_pixels, 40, 75)), "start dot flashed bottom of ring: {:?}", pixel(&dot_pixels, 40, 75));

    // Collapsed Scale=(0,0) (ProgressRingDeterminate at Value=0) draws zero pixels.
    let hidden = render_ring(0.0, 0.25, Vector::new(0.0, 0.0));
    for &(x, y) in &[(0, 0), (40, 5), (65, 15), (65, 65), (15, 65), (15, 15), (40, 40)] {
        assert!(is_white(pixel(&hidden, x, y)), "zero-scale shape drew at ({x},{y}): {:?}", pixel(&hidden, x, y));
    }
}

#[test]
fn browser_quantized_path_scale_triggers_atlas_guard_before_progpu_limit() {
    // Non-1/16 scales quantize up by up to 2^(1/8) (~1.0905x) under browser memory profile.
    // A 3850-unit path at scale 1.05 looks < 4092 unquantized (4046.5), yet quantizes to
    // 1.0905077 -> 4203 px (> 4092), which previously failed ProGPU with status 2.
    let rs = ProGpuDrawingContext::effective_path_raster_scale(1.05);
    assert!(rs > 1.08, "expected quantized browser scale > 1.08, got {rs}");
    assert!(
        ProGpuDrawingContext::path_raster_exceeds_atlas(0.0, 0.0, 3850.0, 64.0, 1.05),
        "path that exceeds 4092 px after browser scale quantization must trigger tiling"
    );
    assert!(
        !ProGpuDrawingContext::path_raster_exceeds_atlas(0.0, 0.0, 3680.0, 64.0, 1.05),
        "3680-unit tile must stay safely within 4092 px after browser scale quantization"
    );
    // Exact 1/16 scales (e.g. 2.0, 1.25) do not quantize upward.
    assert_eq!(ProGpuDrawingContext::effective_path_raster_scale(2.0), 2.0);
    assert_eq!(ProGpuDrawingContext::effective_path_raster_scale(1.25), 1.25);
}

#[test]
fn push_effect_layer_preserves_multi_rect_clip_region_alongside_rounded_clip() {
    use ferroui_rendering_contracts::media::{ColorMatrix, ColorMatrixAlphaMode};
    use ferroui_rendering_contracts::platform::{IDrawingContextLayerImpl, IPlatformRenderInterfaceRegion, LtrbPixelRect, PlatformPixelRegion};
    use ferroui_rendering_contracts::PixelSize;

    let dev = match ProGpuDevice::new() {
        Ok(d) => d,
        Err(e) => {
            crate::skip_or_fail_gpu_test(&e);
            return;
        }
    };
    let gpu = crate::gpu::Gpu::new(dev);
    let layer = crate::layer::ProGpuLayer::new(Some(gpu), PixelSize::new(SIZE as i32, SIZE as i32), Vector::new(96.0, 96.0));

    let white = solid(255, 255, 255);
    let red = solid(220, 40, 40);
    let blue = solid(40, 80, 220);

    // Simulate a partial dirty-region update with two disjoint horizontal bands:
    // [0..24] and [64..88], leaving the middle band [24..64] untouched (white).
    let region = PlatformPixelRegion::new();
    region.add_rect(LtrbPixelRect::new(0, 0, SIZE as i32, 24));
    region.add_rect(LtrbPixelRect::new(0, 64, SIZE as i32, 88));

    {
        let mut context = layer.create_drawing_context();
        context.draw_rectangle(
            Some(white.as_ref() as &dyn IBrush),
            None,
            RoundedRect::from(Rect::new(0.0, 0.0, SIZE as f64, SIZE as f64)),
            &BoxShadows::default(),
        );
        context.push_clip_region(&region);
        // Push a rounded clip (like VerticalTrackRect's CornerRadius) AND a real GPU layer effect.
        context.push_clip_rounded(RoundedRect {
            rect: Rect::new(8.0, 4.0, 80.0, 84.0),
            radii_top_left: Vector::new(10.0, 10.0),
            radii_top_right: Vector::new(10.0, 10.0),
            radii_bottom_right: Vector::new(10.0, 10.0),
            radii_bottom_left: Vector::new(10.0, 10.0),
        });
        if let Some(with_effects) = context.as_drawing_context_impl_with_layer_effects() {
            with_effects.push_color_matrix_layer(Rect::new(8.0, 4.0, 80.0, 84.0), &ColorMatrix::IDENTITY, ColorMatrixAlphaMode::Premultiplied);
        }
        context.draw_rectangle(
            Some(red.as_ref() as &dyn IBrush),
            None,
            RoundedRect::from(Rect::new(8.0, 4.0, 80.0, 84.0)),
            &BoxShadows::default(),
        );
        if let Some(with_effects) = context.as_drawing_context_impl_with_layer_effects() {
            with_effects.pop_color_matrix_layer();
        }
        context.pop_clip();
        context.pop_clip();
        // Confirm layer stack is completely balanced by drawing a blue marker outside the bands.
        context.draw_rectangle(
            Some(blue.as_ref() as &dyn IBrush),
            None,
            RoundedRect::from(Rect::new(68.0, 34.0, 20.0, 20.0)),
            &BoxShadows::default(),
        );
        context.dispose();
    }

    assert!(!layer.is_corrupted(), "layer with rounded clip + multi-rect region effect must succeed");
    let pixels = layer.texture().expect("layer texture").read();

    // Both dirty bands [0..24] and [64..88] inside the rounded rect must be red.
    let top = pixel(&pixels, 40, 14);
    assert!(top[0] > 180 && top[1] < 80, "top band inside region must be red, got {top:?}");
    let bottom = pixel(&pixels, 40, 76);
    assert!(bottom[0] > 180 && bottom[1] < 80, "bottom band inside region must be red, got {bottom:?}");
    // Rounded corner outside the 10px radius at (9, 5) must remain white.
    let corner = pixel(&pixels, 9, 5);
    assert_eq!(corner, [255, 255, 255, 255], "outside rounded corner must remain white, got {corner:?}");
    // Middle band [24..64] outside both dirty rects must remain untouched white!
    let middle = pixel(&pixels, 40, 44);
    assert_eq!(middle, [255, 255, 255, 255], "middle band outside multi-rect region must stay white, got {middle:?}");
    // Post-pop blue marker must draw normally (balanced layer stack).
    let marker = pixel(&pixels, 76, 44);
    assert!(marker[2] > 180 && marker[0] < 80, "post-pop draw must be blue, got {marker:?}");
}
