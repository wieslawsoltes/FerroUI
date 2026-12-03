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
