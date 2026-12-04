//! The opacity masks of brushes (#442) and the effects on the pixels of layers (#458): frames
//! drawn through the contracts of the base library and checked in the pixels that come back.
//!
//! Skipped with a message on a machine without a WebGPU adapter.

use crate::platform_tests::{context, MemorySurface};
use ferroui_base::media::effects::{ImmutableBlurEffect, ImmutableDropShadowEffect};
use ferroui_base::media::immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutableSolidColorBrush};
use ferroui_base::media::{BoxShadows, Color, ColorMatrix, ColorMatrixAlphaMode, ConvolveMatrix, GradientSpreadMethod, IBrush};
use ferroui_base::platform::surfaces::IPlatformRenderSurface;
use ferroui_base::platform::{IDrawingContextImpl, LightingParameters, MultiplyLayerFactors, PixelOperation, RenderTargetSceneInfo};
use ferroui_base::rendering::composition::server::{LightColor, LightingMaterial};
use ferroui_base::rendering::composition::CompositionTransparencyLevel;
use ferroui_base::{Matrix, PixelSize, Rect, RelativePoint, RelativeUnit, RoundedRect};
use std::sync::Arc;

const SIZE: i32 = 96;

fn solid(r: u8, g: u8, b: u8) -> ImmutableSolidColorBrush {
    ImmutableSolidColorBrush::new(Color::from_rgb(r, g, b))
}

fn fill<C: IDrawingContextImpl + ?Sized>(context: &mut C, brush: &ImmutableSolidColorBrush, rect: Rect) {
    context.draw_rectangle(Some(brush as &dyn IBrush), None, RoundedRect::from(rect), &BoxShadows::default());
}

fn near(expected: [u8; 4], actual: [u8; 4], tolerance: u8) -> bool {
    expected.iter().zip(actual.iter()).all(|(a, b)| a.abs_diff(*b) <= tolerance)
}

/// A frame on a white surface of [`SIZE`] pixels, drawn by `draw`; `None` without an adapter.
fn frame(draw: impl FnOnce(&mut dyn IDrawingContextImpl)) -> Option<Arc<MemorySurface>> {
    let context = context()?;
    let surface = MemorySurface::new(SIZE, SIZE);
    let target = context.create_render_target(&[surface.clone() as Arc<dyn IPlatformRenderSurface>]);
    let info = RenderTargetSceneInfo::new(PixelSize::new(SIZE, SIZE), 1.0, CompositionTransparencyLevel::None);
    let (mut frame, _) = target.create_drawing_context(&info);
    frame.clear(Color::from_rgb(255, 255, 255));
    draw(&mut *frame);
    frame.dispose();
    target.dispose();
    Some(surface)
}

#[test]
fn an_opacity_mask_of_a_gradient_fades_its_content() {
    // Opaque on the left, transparent on the right.
    let mask = ImmutableLinearGradientBrush::new(
        &[ImmutableGradientStop::new(0.0, Color::from_argb(255, 0, 0, 0)), ImmutableGradientStop::new(1.0, Color::from_argb(0, 0, 0, 0))],
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0.0, 0.0, RelativeUnit::Relative)),
        Some(RelativePoint::new(1.0, 0.0, RelativeUnit::Relative)),
        None,
    );
    let Some(surface) = frame(|frame| {
        frame.push_opacity_mask(&mask, Rect::new(0.0, 0.0, 96.0, 96.0));
        fill(frame, &solid(255, 0, 0), Rect::new(0.0, 0.0, 96.0, 96.0));
        frame.pop_opacity_mask();
    }) else {
        return;
    };
    assert!(near([255, 0, 0, 255], surface.rgba(1, 48), 8), "opaque at the left: {:?}", surface.rgba(1, 48));
    assert!(near([255, 255, 255, 255], surface.rgba(94, 48), 8), "transparent at the right: {:?}", surface.rgba(94, 48));
    let middle = surface.rgba(48, 48);
    assert!(near([255, 128, 128, 255], middle, 12), "half in the middle: {middle:?}");
}

#[test]
fn a_solid_opacity_mask_keeps_nothing_outside_its_bounds() {
    let mask = ImmutableSolidColorBrush::new(Color::from_argb(255, 0, 0, 0));
    let Some(surface) = frame(|frame| {
        frame.push_opacity_mask(&mask, Rect::new(0.0, 0.0, 48.0, 96.0));
        fill(frame, &solid(0, 0, 255), Rect::new(0.0, 0.0, 96.0, 96.0));
        frame.pop_opacity_mask();
    }) else {
        return;
    };
    assert_eq!([0, 0, 255, 255], surface.rgba(10, 10));
    assert_eq!([255, 255, 255, 255], surface.rgba(80, 10));
}

#[test]
fn a_colour_matrix_layer_maps_the_colours_of_its_content() {
    // Red becomes green, under a translation and nested in a second matrix (the identity), so
    // that the areas of nested frames are placed right.
    let red_to_green = ColorMatrix::new([[0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0], [0.0; 4]]);
    let identity = ColorMatrix::new([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0], [0.0; 4]]);
    let Some(surface) = frame(|frame| {
        frame.set_transform(Matrix::create_translation(20.0, 30.0));
        let layers = frame.as_drawing_context_impl_with_layer_effects().expect("layer effects");
        layers.push_color_matrix_layer(Rect::new(0.0, 0.0, 60.0, 40.0), &identity, ColorMatrixAlphaMode::Premultiplied);
        fill(layers, &solid(255, 0, 0), Rect::new(-20.0, -30.0, 96.0, 96.0));
        layers.push_color_matrix_layer(Rect::new(10.0, 10.0, 40.0, 20.0), &red_to_green, ColorMatrixAlphaMode::Premultiplied);
        fill(layers, &solid(255, 0, 0), Rect::new(-20.0, -30.0, 96.0, 96.0));
        layers.pop_color_matrix_layer();
        layers.pop_color_matrix_layer();
    }) else {
        return;
    };
    assert_eq!([0, 255, 0, 255], surface.rgba(45, 45), "inside the inner bounds");
    assert_eq!([255, 0, 0, 255], surface.rgba(23, 33), "outside the inner bounds, inside the outer");
    assert_eq!([255, 255, 255, 255], surface.rgba(10, 10), "nothing outside the outer bounds");
}

#[test]
fn a_convolution_layer_convolves_its_content() {
    // A kernel of one element doubles nothing but the gain: half the colour.
    let convolution = ConvolveMatrix { divisor: 2.0, ..ConvolveMatrix::new(1, 1, &[1.0]).expect("a kernel") };
    let Some(surface) = frame(|frame| {
        let layers = frame.as_drawing_context_impl_with_layer_effects().expect("layer effects");
        layers.push_convolve_matrix_layer(Rect::new(0.0, 0.0, 96.0, 96.0), &convolution);
        fill(layers, &solid(0, 0, 255), Rect::new(0.0, 0.0, 96.0, 96.0));
        layers.pop_convolve_matrix_layer();
    }) else {
        return;
    };
    // Half the premultiplied blue and half the alpha, over white.
    assert!(near([128, 128, 255, 255], surface.rgba(48, 48), 3), "{:?}", surface.rgba(48, 48));
}

#[test]
fn a_blur_spreads_and_a_drop_shadow_falls_beside_the_content() {
    let Some(surface) = frame(|frame| {
        let effects = frame.as_drawing_context_impl_with_effects().expect("effects");
        effects.push_effect(None, &ImmutableBlurEffect::new(10.0));
        fill(effects, &solid(0, 0, 0), Rect::new(20.0, 20.0, 20.0, 20.0));
        effects.pop_effect();
        effects.push_effect(None, &ImmutableDropShadowEffect::new(10.0, 10.0, 0.0, Color::from_rgb(0, 0, 255), 1.0));
        fill(effects, &solid(255, 0, 0), Rect::new(56.0, 56.0, 20.0, 20.0));
        effects.pop_effect();
    }) else {
        return;
    };
    let edge = surface.rgba(43, 30);
    assert!(edge[0] < 250 && edge[0] > 5, "the blur reaches past the edge: {edge:?}");
    assert_eq!([255, 0, 0, 255], surface.rgba(60, 60), "the content is over its shadow");
    assert!(near([0, 0, 255, 255], surface.rgba(80, 80), 8), "the shadow: {:?}", surface.rgba(80, 80));
}

#[test]
fn pixel_operations_combine_their_sources() {
    let Some(surface) = frame(|frame| {
        let layers = frame.as_drawing_context_impl_with_layer_effects().expect("layer effects");
        assert!(layers.push_pixel_operation(Rect::new(0.0, 0.0, 96.0, 96.0), &PixelOperation::Arithmetic { k: [0.0, 0.5, 0.5, 0.0] }));
        fill(layers, &solid(255, 0, 0), Rect::new(0.0, 0.0, 96.0, 96.0));
        layers.next_pixel_operation_source();
        fill(layers, &solid(0, 0, 255), Rect::new(0.0, 0.0, 96.0, 96.0));
        layers.pop_pixel_operation();
    }) else {
        return;
    };
    assert!(near([128, 0, 128, 255], surface.rgba(48, 48), 3), "{:?}", surface.rgba(48, 48));
}

#[test]
fn lighting_is_drawn_and_multiplies() {
    let lighting = LightingParameters { constant: LightColor::new(0.5, 0.5, 0.5), lights: Vec::new(), material: LightingMaterial::VISUAL };
    let factors = MultiplyLayerFactors { size: PixelSize::new(1, 1), rgba: Arc::new(vec![128, 255, 255, 255]), scale: 1.0 };
    let Some(surface) = frame(|frame| {
        let layers = frame.as_drawing_context_impl_with_layer_effects().expect("layer effects");
        assert!(layers.draw_lighting(Rect::new(0.0, 0.0, 32.0, 96.0), &lighting));
        assert!(layers.push_lighting_multiply_layer(Rect::new(32.0, 0.0, 32.0, 96.0), &lighting));
        fill(layers, &solid(255, 255, 255), Rect::new(32.0, 0.0, 32.0, 96.0));
        layers.pop_multiply_layer();
        layers.push_multiply_layer(Rect::new(64.0, 0.0, 32.0, 96.0), &factors);
        fill(layers, &solid(255, 255, 255), Rect::new(64.0, 0.0, 32.0, 96.0));
        layers.pop_multiply_layer();
    }) else {
        return;
    };
    assert!(near([128, 128, 128, 255], surface.rgba(16, 48), 2), "the light: {:?}", surface.rgba(16, 48));
    assert!(near([128, 128, 128, 255], surface.rgba(48, 48), 2), "white times the light: {:?}", surface.rgba(48, 48));
    assert!(near([128, 255, 255, 255], surface.rgba(80, 48), 2), "white times the factors: {:?}", surface.rgba(80, 48));
}

#[test]
fn a_bitmap_source_beyond_the_bitmap_draws_its_part_inside() {
    use crate::ProGpuBitmap;
    use ferroui_base::platform::{AlphaFormat, PixelFormat};
    let pixels = [255u8, 0, 0, 255].repeat(4);
    let bitmap = ProGpuBitmap::from_pixels(PixelFormat::RGBA8888, AlphaFormat::Premul, &pixels, PixelSize::new(2, 2), ferroui_base::Vector::new(96.0, 96.0), 8)
        .expect("a bitmap");
    // The source is twice the bitmap: its left half (the bitmap) goes to the left half of the
    // destination, and the frame is drawn.
    let Some(surface) = frame(|frame| {
        frame.draw_bitmap(&bitmap, 1.0, Rect::new(0.0, 0.0, 4.0, 2.0), Rect::new(0.0, 0.0, 96.0, 48.0));
    }) else {
        return;
    };
    assert_eq!([255, 0, 0, 255], surface.rgba(20, 20));
    assert_eq!([255, 255, 255, 255], surface.rgba(70, 20));
}

#[test]
fn large_blur_and_drop_shadow_cascade_within_kernel_contract() {
    // Regression for #1673: AcrylicBrush uses blur_amount = 30 DIPs (radius ~102.2 DIPs),
    // which at 2x Retina scale produces sigma = 60 physical px (> 128/3 = 42.67).
    let Some(surface) = frame(|frame| {
        frame.set_transform(ferroui_base::Matrix::create_scale(2.0, 2.0));
        let effects = frame.as_drawing_context_impl_with_effects().expect("effects");
        effects.push_effect(None, &ImmutableBlurEffect::new(102.2));
        fill(effects, &solid(0, 0, 0), Rect::new(10.0, 10.0, 28.0, 28.0));
        effects.pop_effect();
    }) else {
        return;
    };
    let center = surface.rgba(48, 48);
    assert!(center[0] < 250 && center[0] > 5, "cascaded 2x Acrylic blur should soften the black square over white: {center:?}");

    // Extreme blur and drop-shadow radii must also stay inside the physical kernel contract.
    let Some(extreme) = frame(|frame| {
        frame.set_transform(ferroui_base::Matrix::create_scale(2.0, 2.0));
        let effects = frame.as_drawing_context_impl_with_effects().expect("effects");
        effects.push_effect(None, &ImmutableBlurEffect::new(500.0));
        fill(effects, &solid(0, 0, 0), Rect::new(10.0, 10.0, 28.0, 28.0));
        effects.pop_effect();
        effects.push_effect(None, &ImmutableDropShadowEffect::new(4.0, 4.0, 250.0, Color::from_rgb(0, 0, 255), 1.0));
        fill(effects, &solid(255, 0, 0), Rect::new(20.0, 20.0, 16.0, 16.0));
        effects.pop_effect();
    }) else {
        return;
    };
    assert_eq!([255, 0, 0, 255], extreme.rgba(56, 56), "extreme effect frame rendered without failing");
}

#[test]
fn clear_under_rounded_clip_replaces_inside_and_preserves_outside() {
    // Regression for #1676: ExperimentalAcrylicBorder (Digger) clears through a rounded clip.
    use ferroui_base::RoundedRect;
    let radius = ferroui_base::Vector::new(12.0, 12.0);
    let Some(surface) = frame(|frame| {
        fill(frame, &solid(255, 0, 0), Rect::new(0.0, 0.0, 96.0, 96.0));
        frame.push_clip_rounded(RoundedRect::new(Rect::new(16.0, 16.0, 64.0, 64.0), radius, radius, radius, radius));
        frame.clear(Color::from_argb(255, 0, 128, 255));
        frame.pop_clip();
    }) else {
        return;
    };
    assert_eq!([0, 128, 255, 255], surface.rgba(48, 48), "inside rounded clip should be cleared");
    assert_eq!([255, 0, 0, 255], surface.rgba(4, 4), "outside rounded clip should stay red");
    assert_eq!([255, 0, 0, 255], surface.rgba(17, 17), "outside rounded corner should stay red");
    // Verify no hairline bleed along the left/right edges above or below the rounded clip bounds.
    for x in [15, 16, 17, 79, 80, 81] {
        assert_eq!([255, 0, 0, 255], surface.rgba(x, 4), "no bleed above rounded clip at x={x}");
        assert_eq!([255, 0, 0, 255], surface.rgba(x, 90), "no bleed below rounded clip at x={x}");
    }
}

#[test]
fn draw_bitmap_source_in_masks_to_layer_alpha() {
    // Regression for #1679: ServerDropShadow::render_shadow_of draws a color bitmap with SourceIn
    // over a shape alpha mask inside a layer.
    use crate::ProGpuBitmap;
    use ferroui_base::media::imaging::BitmapBlendingMode;
    use ferroui_base::media::RenderOptions;
    use ferroui_base::platform::{AlphaFormat, PixelFormat};
    use ferroui_base::{PixelSize, Vector};

    let black_pixels = [0u8, 0, 0, 255].repeat(16);
    let color_bitmap = ProGpuBitmap::from_pixels(
        PixelFormat::RGBA8888,
        AlphaFormat::Premul,
        &black_pixels,
        PixelSize::new(4, 4),
        Vector::new(96.0, 96.0),
        16,
    )
    .expect("color bitmap");

    let Some(surface) = frame(|frame| {
        fill(frame, &solid(255, 255, 255), Rect::new(0.0, 0.0, 96.0, 96.0));
        let layer_rect = Rect::new(16.0, 16.0, 64.0, 64.0);
        frame.push_layer(layer_rect);
        // Paint a small alpha shape in the center of the layer.
        fill(frame, &solid(0, 128, 255), Rect::new(36.0, 36.0, 24.0, 24.0));
        frame.push_render_options(RenderOptions {
            bitmap_blending_mode: BitmapBlendingMode::SourceIn,
            ..RenderOptions::default()
        });
        frame.draw_bitmap(&color_bitmap, 1.0, Rect::new(1.0, 1.0, 2.0, 2.0), layer_rect);
        frame.pop_render_options();
        frame.pop_layer();
    }) else {
        return;
    };

    // Inside the alpha shape: recolored black by SourceIn.
    assert_eq!([0, 0, 0, 255], surface.rgba(48, 48), "inside alpha mask should be recolored black");
    // Inside layer_rect but outside the alpha shape: must stay white (NOT a solid black box!).
    assert_eq!([255, 255, 255, 255], surface.rgba(22, 22), "outside alpha mask must stay white");
}

#[test]
fn translated_and_scaled_gradient_opacity_mask_stays_visible() {
    // Regression for #1680: gradient opacity masks under translation/DPI scale must map target
    // coordinates back to local brush space.
    use ferroui_base::media::immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush};
    use ferroui_base::media::GradientSpreadMethod;
    use ferroui_base::{Matrix, RelativePoint, RelativeUnit};

    let mask = ImmutableLinearGradientBrush::new(
        &[
            ImmutableGradientStop::new(0.0, Color::from_argb(255, 0, 0, 0)),
            ImmutableGradientStop::new(1.0, Color::from_argb(0, 0, 0, 0)),
        ],
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0.0, 0.0, RelativeUnit::Relative)),
        Some(RelativePoint::new(1.0, 0.0, RelativeUnit::Relative)),
        None,
    );
    let Some(surface) = frame(|frame| {
        fill(frame, &solid(255, 255, 0), Rect::new(0.0, 0.0, 96.0, 96.0));
        // Scale 2x and translate to (24, 24) in device pixels (local 24x24 -> device [24..72]).
        frame.set_transform(Matrix::create_scale(2.0, 2.0) * Matrix::create_translation(24.0, 24.0));
        let local = Rect::new(0.0, 0.0, 24.0, 24.0);
        frame.push_opacity_mask(&mask, local);
        fill(frame, &solid(0, 0, 255), local);
        frame.pop_opacity_mask();
    }) else {
        return;
    };

    let left = surface.rgba(26, 48);
    let mid = surface.rgba(48, 48);
    let right = surface.rgba(70, 48);
    assert!(left[2] > 200, "left edge of translated gradient mask should be strongly blue: {left:?}");
    assert!(mid[2] > 80 && mid[2] < 200, "middle should fade smoothly: {mid:?}");
    assert!(right[2] < 50 && right[0] > 200, "right edge should fade to yellow background: {right:?}");
}

#[test]
fn hard_blur_under_clip_reads_halo_and_clips_output() {
    // Regression for #1681: EffectBorderMode::Hard (AcrylicBrush) pushes an isolated blend layer
    // (`push_layer(card)`), then `push_clip(card)` and `push_effect(wide, blur)` so the blur reads
    // halo pixels outside `card` and clips output to `card`.
    use ferroui_base::media::effects::ImmutableBlurEffect;

    let Some(surface) = frame(|frame| {
        fill(frame, &solid(255, 0, 0), Rect::new(0.0, 0.0, 96.0, 96.0));
        let card = Rect::new(28.0, 28.0, 40.0, 40.0);
        let wide = card.inflate(24.0);
        frame.push_layer(card);
        frame.push_clip(card);
        frame.as_drawing_context_impl_with_effects().unwrap().push_effect(Some(wide), &ImmutableBlurEffect::new(30.0));
        // Fill the entire expanded halo with opaque green; if the outer layer or inner clip stayed
        // tight to `card`, blurring would fade green alpha at the edges and leak red through the card.
        fill(frame, &solid(0, 255, 0), wide);
        frame.as_drawing_context_impl_with_effects().unwrap().pop_effect();
        frame.pop_clip();
        frame.pop_layer();
    }) else {
        return;
    };

    // Inside the card (even near its corner): must be pure opaque green, zero red bleed-through!
    let inside_corner = surface.rgba(30, 30);
    let inside_center = surface.rgba(48, 48);
    assert!(inside_center[1] > 250 && inside_center[0] < 5, "center should be pure green: {inside_center:?}");
    assert!(inside_corner[1] > 250 && inside_corner[0] < 5, "card corner should stay opaque green (halo read): {inside_corner:?}");
    // Outside the card: must be pure red, zero green halo bleeding outside `card`!
    let outside = surface.rgba(20, 48);
    assert_eq!([255, 0, 0, 255], outside, "blur halo must not bleed outside parent clip");
}

#[test]
fn box_shadow_under_clip_mask_excludes_element_interior() {
    // Regression for #1682: Pointer position visual has both a rounded-rect clip and a drop shadow.
    use ferroui_base::media::{BoxShadow, BoxShadows};
    use ferroui_base::{RoundedRect, Vector};

    let Some(surface) = frame(|frame| {
        fill(frame, &solid(0, 0, 64), Rect::new(0.0, 0.0, 96.0, 96.0));
        let r = Vector::new(24.0, 24.0);
        let rect = Rect::new(24.0, 24.0, 48.0, 48.0);
        frame.push_clip_rounded(RoundedRect::new(rect, r, r, r, r));
        let shadows = BoxShadows::new(BoxShadow {
            offset_x: 0.0,
            offset_y: 0.0,
            blur: 16.0,
            spread: 0.0,
            color: Color::from_rgb(255, 220, 0),
            is_inset: false,
        });
        frame.draw_rectangle(None, None, RoundedRect::from_rect(rect), &shadows);
        frame.pop_clip();
    }) else {
        return;
    };

    // Interior of `rect` must NOT be filled by the yellow shadow even when a clip mask is active.
    assert_eq!([0, 0, 64, 255], surface.rgba(48, 48), "shadow must stay outside element interior under clip mask");
}

#[test]
fn singular_and_degenerate_paths_do_not_reject_frame() {
    // Regression for #1683: a zero-scale path transform must be skipped instead of failing the frame.
    use crate::geometry::{PathData, ProGpuGeometry};
    use ferroui_base::Matrix;

    let geometry = ProGpuGeometry::new(PathData::ellipse(Rect::new(0.0, 0.0, 20.0, 20.0)));
    let Some(surface) = frame(|frame| {
        fill(frame, &solid(255, 255, 255), Rect::new(0.0, 0.0, 96.0, 96.0));
        frame.set_transform(Matrix::create_scale(0.0, 1.0) * Matrix::create_translation(20.0, 20.0));
        frame.draw_geometry(Some(&solid(255, 0, 0)), None, geometry.as_ref());
        frame.set_transform(Matrix::IDENTITY);
        fill(frame, &solid(0, 160, 0), Rect::new(32.0, 32.0, 32.0, 32.0));
    }) else {
        return;
    };

    assert_eq!([0, 160, 0, 255], surface.rgba(48, 48), "valid draws must still render when a singular path is skipped");
}

#[test]
fn rgb565_bitmap_draws_accurate_colors() {
    // Regression for #1684: RGB565 writeable bitmap support for Renderer parity.
    use crate::ProGpuBitmap;
    use ferroui_base::platform::{AlphaFormat, PixelFormat};
    use ferroui_base::{PixelSize, Vector};

    // 2x1 RGB565: pixel 0 = pure red (0xF800), pixel 1 = pure blue (0x001F).
    let mut bytes = Vec::with_capacity(4);
    bytes.extend_from_slice(&0xF800u16.to_le_bytes());
    bytes.extend_from_slice(&0x001Fu16.to_le_bytes());
    let bitmap = ProGpuBitmap::from_pixels(
        PixelFormat::RGB565,
        AlphaFormat::Opaque,
        &bytes,
        PixelSize::new(2, 1),
        Vector::new(96.0, 96.0),
        4,
    )
    .expect("RGB565 bitmap");

    let Some(surface) = frame(|frame| {
        fill(frame, &solid(255, 255, 255), Rect::new(0.0, 0.0, 96.0, 96.0));
        frame.draw_bitmap(&bitmap, 1.0, Rect::new(0.0, 0.0, 2.0, 1.0), Rect::new(0.0, 0.0, 96.0, 96.0));
    }) else {
        return;
    };

    let left = surface.rgba(8, 48);
    let right = surface.rgba(88, 48);
    assert!(left[0] > 240 && left[1] < 10 && left[2] < 10, "left pixel should be red: {left:?}");
    assert!(right[2] > 240 && right[0] < 10 && right[1] < 10, "right pixel should be blue: {right:?}");
}
