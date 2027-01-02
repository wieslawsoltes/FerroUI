//! The opacity masks of brushes (#442) and the effects on the pixels of layers (#458): frames
//! drawn through the contracts of the base library and checked in the pixels that come back.
//!
//! Skipped with a message on a machine without a WebGPU adapter.

use crate::platform_tests::{context, MemorySurface};
use ferroui_base::media::effects::{ImmutableBlurEffect, ImmutableDropShadowEffect};
use ferroui_base::media::immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush, ImmutableSolidColorBrush};
use ferroui_base::media::{BoxShadow, BoxShadows, Color, ColorMatrix, ColorMatrixAlphaMode, ConvolveMatrix, GradientSpreadMethod, IBrush};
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

/// Nested rounded clips are a chain of masks for a draw, but a layer takes one mask.
#[test]
fn an_effect_under_nested_rounded_clips_is_cut_by_all_of_them() {
    let shadow = ImmutableDropShadowEffect::new(0.0, 0.0, 6.0, Color::from_rgb(0, 0, 0), 1.0);
    let Some(surface) = frame(|frame| {
        frame.push_clip_rounded(RoundedRect::from_radius(Rect::new(0.0, 0.0, 96.0, 96.0), 40.0));
        frame.push_clip_rounded(RoundedRect::from_radius(Rect::new(8.0, 0.0, 88.0, 96.0), 12.0));
        frame.push_clip_rounded(RoundedRect::from_radius(Rect::new(0.0, 8.0, 96.0, 88.0), 12.0));
        let effects = frame.as_drawing_context_impl_with_effects().expect("effects");
        effects.push_effect(Some(Rect::new(-10.0, -10.0, 116.0, 116.0)), &shadow);
        fill(frame, &solid(255, 0, 0), Rect::new(0.0, 0.0, 96.0, 96.0));
        frame.as_drawing_context_impl_with_effects().expect("effects").pop_effect();
        // The clips hold for the next draw too.
        fill(frame, &solid(0, 0, 255), Rect::new(0.0, 0.0, 96.0, 20.0));
        for _ in 0..3 {
            frame.pop_clip();
        }
    }) else {
        return;
    };
    assert_eq!([255, 0, 0, 255], surface.rgba(48, 48), "the content shows inside the clips");
    assert_eq!([0, 0, 255, 255], surface.rgba(48, 12), "a later draw shows inside the clips");
    for (x, y, clip) in [(90, 90, "the outer"), (4, 48, "the second"), (48, 4, "the third")] {
        assert_eq!([255, 255, 255, 255], surface.rgba(x, y), "{clip} clip cuts the layer at {x}, {y}");
    }
}

#[test]
fn an_inset_shadow_is_blurred_and_clipped_to_its_rounded_box() {
    let Some(surface) = frame(|frame| {
        let color = solid(200, 200, 200);
        let rect = RoundedRect::from_radii(Rect::new(18.0, 18.0, 60.0, 58.0), 12.0, 8.0, 4.0, 10.0);
        let inset = BoxShadow {
            offset_x: 7.0,
            offset_y: 4.0,
            blur: 6.0,
            spread: 3.0,
            color: Color::from_argb(192, 0, 0, 0),
            is_inset: true,
        };
        let parent = RoundedRect::from_radii(Rect::new(10.0, 10.0, 76.0, 76.0), 8.0, 8.0, 8.0, 8.0);
        frame.push_clip_rounded(parent);
        frame.push_clip_rounded(parent);
        frame.draw_rectangle(Some(&color), None, rect, &BoxShadows::new(inset));
        frame.pop_clip();
        frame.pop_clip();
    }) else {
        return;
    };
    assert_eq!([255, 255, 255, 255], surface.rgba(18, 18), "the rounded corner clips the shadow");
    assert_eq!([255, 255, 255, 255], surface.rgba(16, 47), "the shadow stays inside its box");
    assert_eq!([200, 200, 200, 255], surface.rgba(51, 47), "the center keeps the background color");
    assert!(surface.rgba(21, 47)[0] < 100, "the shadow falls onto the background at the left edge");
    let feathered = surface.rgba(28, 47)[0];
    assert!(feathered > 85 && feathered < 185, "the shadow decays smoothly into its center: {feathered}");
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

fn frame_on(
    context: &std::rc::Rc<dyn ferroui_base::platform::IPlatformRenderInterfaceContext>,
    width: i32,
    height: i32,
    draw: impl FnOnce(&mut dyn IDrawingContextImpl),
) -> Arc<MemorySurface> {
    let surface = MemorySurface::new(width, height);
    let target = context.create_render_target(&[surface.clone() as Arc<dyn IPlatformRenderSurface>]);
    let info = RenderTargetSceneInfo::new(PixelSize::new(width, height), 1.0, CompositionTransparencyLevel::None);
    let (mut frame, _) = target.create_drawing_context(&info);
    frame.clear(Color::from_rgb(255, 255, 255));
    draw(&mut *frame);
    frame.dispose();
    target.dispose();
    surface
}

#[test]
fn perspective_transforms_project_clip_and_restore_correctly() {
    // Regression suite for #1729 sharing one ProGpuContext to avoid redundant concurrent
    // software-Vulkan device teardowns on Linux CI while verifying all 5 perspective scenarios.
    use crate::region::ProGpuRegion;
    use ferroui_base::media::Rotate3DTransform;
    use ferroui_base::platform::{IPlatformRenderInterfaceRegion, LtrbPixelRect};
    use ferroui_base::{Point, Vector};

    let Some(context) = context() else { return };

    // 1. Rotate3DTransform composed with parent translation projects without shear, mirroring, or clip escape.
    {
        let (w, h) = (320i32, 240i32);
        let (card_w, card_h) = (120.0f64, 80.0f64);
        let parent_origin = (140.0f64, 90.0f64);
        let parent_clip = Rect::new(parent_origin.0, parent_origin.1, card_w, card_h);

        let rot = Rotate3DTransform::with_values(0.0, -50.0, 0.0, 0.0, 0.0, -card_w * 0.5, card_w);
        let pivot = Matrix::create_translation(-card_w * 0.5, -card_h * 0.5)
            * rot.value()
            * Matrix::create_translation(card_w * 0.5, card_h * 0.5);
        let parent = Matrix::create_translation(parent_origin.0, parent_origin.1);
        let combined = pivot * parent;
        assert!(combined.contains_perspective());

        let surface = frame_on(&context, w, h, |ctx| {
            ctx.push_clip(parent_clip);
            ctx.set_transform(combined);
            assert_eq!(ctx.transform(), combined, "transform() must round-trip exact projective matrix");

            let r = Vector::new(10.0, 10.0);
            ctx.push_clip_rounded(RoundedRect {
                rect: Rect::new(0.0, 0.0, card_w, card_h),
                radii_top_left: r,
                radii_top_right: r,
                radii_bottom_right: r,
                radii_bottom_left: r,
            });
            fill(ctx, &solid(220, 30, 30), Rect::new(0.0, 0.0, card_w * 0.5, card_h));
            fill(ctx, &solid(30, 60, 220), Rect::new(card_w * 0.5, 0.0, card_w * 0.5, card_h));

            let child = Matrix::create_translation(0.0, card_h - 24.0) * combined;
            ctx.set_transform(child);
            fill(ctx, &solid(20, 180, 40), Rect::new(0.0, 0.0, card_w, 24.0));
            ctx.set_transform(combined);

            ctx.pop_clip();
            ctx.set_transform(parent);
            ctx.pop_clip();
        });

        for y in (0..h).step_by(4) {
            for x in (0..w).step_by(4) {
                let inside_clip = f64::from(x) >= parent_clip.x - 1.0
                    && f64::from(x) <= parent_clip.x + parent_clip.width + 1.0
                    && f64::from(y) >= parent_clip.y - 1.0
                    && f64::from(y) <= parent_clip.y + parent_clip.height + 1.0;
                if !inside_clip {
                    let px = surface.rgba(x, y);
                    assert_eq!(px, [255, 255, 255, 255], "pixel ({x}, {y}) outside parent clip was overwritten: {px:?}");
                }
            }
        }

        let p_red = combined.transform(Point::new(card_w * 0.25, card_h * 0.35));
        let p_blue = combined.transform(Point::new(card_w * 0.75, card_h * 0.35));
        let p_green = combined.transform(Point::new(card_w * 0.50, card_h - 12.0));
        assert!(p_red.x < p_blue.x, "left half must project left of right half (not mirrored)");

        let px_red = surface.rgba(p_red.x.round() as i32, p_red.y.round() as i32);
        let px_blue = surface.rgba(p_blue.x.round() as i32, p_blue.y.round() as i32);
        let px_green = surface.rgba(p_green.x.round() as i32, p_green.y.round() as i32);
        assert!(px_red[0] > 200 && px_red[2] < 50, "projected red point {p_red:?} should be red: {px_red:?}");
        assert!(px_blue[2] > 200 && px_blue[0] < 50, "projected blue point {p_blue:?} should be blue: {px_blue:?}");
        assert!(px_green[1] > 160 && px_green[0] < 40, "projected green child bar {p_green:?} should be green: {px_green:?}");
    }

    // 2. Edge-on 90-degree rotation draws nothing and cleanly restores subsequent affine draws.
    {
        let rot = Rotate3DTransform::with_values(0.0, 90.0, 0.0, 0.0, 0.0, -40.0, 80.0);
        let pivot = Matrix::create_translation(-40.0, -40.0) * rot.value() * Matrix::create_translation(40.0, 40.0);
        let surface = frame_on(&context, SIZE, SIZE, |ctx| {
            ctx.set_transform(pivot);
            fill(ctx, &solid(255, 0, 0), Rect::new(0.0, 0.0, 80.0, 80.0));
            ctx.set_transform(Matrix::IDENTITY);
            fill(ctx, &solid(0, 0, 255), Rect::new(4.0, 4.0, 12.0, 12.0));
        });

        assert_eq!(surface.rgba(48, 48), [255, 255, 255, 255], "edge-on 90 deg rotation should draw nothing");
        assert_eq!(surface.rgba(10, 10), [0, 0, 255, 255], "subsequent affine draw after restoring transform");
    }

    // 3. Scalar-homogeneous m33 != 1 normalizes directly to exact affine.
    {
        let scaled = Matrix::new_3x3(2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 40.0, 60.0, 2.0);
        assert!(scaled.contains_perspective());
        let surface = frame_on(&context, SIZE, SIZE, |ctx| {
            ctx.set_transform(scaled);
            fill(ctx, &solid(0, 160, 0), Rect::new(0.0, 0.0, 20.0, 20.0));
            ctx.set_transform(Matrix::IDENTITY);
        });

        assert_eq!(surface.rgba(30, 40), [0, 160, 0, 255], "normalized translation (20, 30) fills (20..40, 30..50)");
        assert_eq!(surface.rgba(10, 10), [255, 255, 255, 255], "outside normalized rect stays white");
    }

    // 4. Multi-rect dirty clip_region is strictly respected by perspective layers.
    {
        let persp = Matrix::new_3x3(1.0, 0.0, 0.002, 0.0, 1.0, 0.0, 10.0, 10.0, 1.0);
        let region = ProGpuRegion::default();
        region.add_rect(LtrbPixelRect::new(10, 10, 35, 86));
        region.add_rect(LtrbPixelRect::new(55, 10, 85, 86));
        let surface = frame_on(&context, SIZE, SIZE, |ctx| {
            ctx.push_clip_region(&region);
            ctx.set_transform(persp);
            fill(ctx, &solid(200, 40, 40), Rect::new(0.0, 0.0, 80.0, 80.0));
            ctx.set_transform(Matrix::IDENTITY);
            ctx.pop_clip();
        });

        assert!(surface.rgba(22, 48)[0] > 180 && surface.rgba(22, 48)[2] < 60, "left region rect painted");
        assert!(surface.rgba(68, 48)[0] > 180 && surface.rgba(68, 48)[2] < 60, "right region rect painted");
        assert_eq!(surface.rgba(45, 48), [255, 255, 255, 255], "gap between clip_region rects stays white");
    }

    // 5. Behind-camera geometry (w <= 0) is clipped and never wraps onto the surface.
    {
        let behind = Matrix::new_3x3(1.0, 0.0, -0.02, 0.0, 1.0, 0.0, 20.0, 20.0, 1.0);
        let surface = frame_on(&context, SIZE, SIZE, |ctx| {
            ctx.set_transform(behind);
            fill(ctx, &solid(20, 180, 40), Rect::new(0.0, 0.0, 30.0, 40.0));
            fill(ctx, &solid(220, 20, 20), Rect::new(60.0, 0.0, 20.0, 40.0));
            ctx.set_transform(Matrix::IDENTITY);
        });

        let front = surface.rgba(38, 50);
        assert!(front[1] > 160 && front[0] < 40, "front-of-camera pixel should be green: {front:?}");
        for y in (0..SIZE).step_by(4) {
            for x in (0..SIZE).step_by(4) {
                let px = surface.rgba(x, y);
                assert!(px[0] < 200 || px[1] > 100, "behind-camera red leaked at ({x}, {y}): {px:?}");
            }
        }
    }
}

#[test]
fn conic_gradient_matches_css_angle_convention() {
    use ferroui_base::media::immutable::{ImmutableConicGradientBrush, ImmutableGradientStop};
    use ferroui_base::media::GradientSpreadMethod;
    use ferroui_base::{RelativePoint, RelativeUnit, RoundedRect};

    let stops = [
        ImmutableGradientStop::new(0.0, Color::from_rgb(255, 0, 0)),
        ImmutableGradientStop::new(1.0, Color::from_rgb(0, 0, 255)),
    ];
    let brush = ImmutableConicGradientBrush::new(
        &stops,
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0.5, 0.5, RelativeUnit::Relative)),
        90.0,
        None,
    );
    let Some(surface) = frame(|ctx| {
        ctx.draw_rectangle(Some(&brush), None, RoundedRect::from_rect(Rect::new(0.0, 0.0, 96.0, 96.0)), &BoxShadows::default());
    }) else {
        return;
    };
    let right = surface.rgba(80, 48);
    let bottom = surface.rgba(48, 80);
    let left = surface.rgba(16, 48);
    assert!(right[0] > 250 && right[2] < 5 && right[3] == 255, "90 deg start faces right: {right:?}");
    assert!((i32::from(bottom[0]) - 191).abs() < 4 && (i32::from(bottom[2]) - 64).abs() < 4 && bottom[3] == 255, "quarter-turn below center: {bottom:?}");
    assert!((i32::from(left[0]) - i32::from(left[2])).abs() < 4 && left[3] == 255, "half-turn left of center: {left:?}");
}

#[test]
fn masked_source_bitmap_blend_preserves_unclipped_corners() {
    use crate::bitmap::ProGpuBitmap;
    use crate::geometry::{PathData, ProGpuGeometry};
    use ferroui_base::media::imaging::BitmapBlendingMode;
    use ferroui_base::media::RenderOptions;
    use ferroui_base::platform::{AlphaFormat, PixelFormat};
    use ferroui_base::{PixelSize, Vector};

    let black_pixels = [0u8, 0, 0, 255].repeat(96 * 96);
    let black = ProGpuBitmap::from_pixels(
        PixelFormat::RGBA8888,
        AlphaFormat::Premul,
        &black_pixels,
        PixelSize::new(96, 96),
        Vector::new(96.0, 96.0),
        96 * 4,
    )
    .expect("black bitmap");
    let clip_geom = ProGpuGeometry::new(PathData::ellipse(Rect::new(16.0, 16.0, 64.0, 64.0)));

    let Some(surface) = frame(|ctx| {
        fill(ctx, &solid(255, 255, 255), Rect::new(0.0, 0.0, 96.0, 96.0));
        ctx.push_geometry_clip(clip_geom.as_ref());
        ctx.push_render_options(RenderOptions {
            bitmap_blending_mode: BitmapBlendingMode::Source,
            ..RenderOptions::default()
        });
        ctx.draw_bitmap(&black, 1.0, Rect::new(0.0, 0.0, 96.0, 96.0), Rect::new(0.0, 0.0, 96.0, 96.0));
        ctx.pop_render_options();
        ctx.pop_clip();
    }) else {
        return;
    };

    assert_eq!(surface.rgba(48, 48), [0, 0, 0, 255], "interior is replaced with black");
    assert_eq!(surface.rgba(17, 17), [255, 255, 255, 255], "corner outside geometry clip preserves white backdrop");
}

#[test]
fn render_interface_advertises_compositing_layers() {
    use ferroui_base::platform::IPlatformRenderInterface;
    let interface = crate::ProGpuPlatformRenderInterface::new();
    assert!(interface.supports_compositing_layers());
}

#[test]
fn colr_v1_color_glyph_renders_colored_pixels() {
    use crate::font::FontFace;
    use crate::typeface::ProGpuTypeface;
    use ferroui_base::media::text_formatting::GlyphInfo;
    use ferroui_base::media::{FontSimulations, GlyphTypeface};
    use ferroui_base::platform::IPlatformRenderInterface;
    use ferroui_base::Point;

    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../samples/ControlCatalog/Assets/FallbackFonts/NotoColorEmoji-Catalog.ttf");
    let Ok(bytes) = std::fs::read(&path) else {
        return;
    };
    let face = FontFace::from_bytes(&bytes, 0).expect("load NotoColorEmoji-Catalog.ttf");
    assert!(face.has_colr(), "catalog emoji font should expose COLR table");
    let typeface = ProGpuTypeface::new(face.clone(), None, None, FontSimulations::None);
    let glyph_typeface = GlyphTypeface::new(typeface, FontSimulations::None).expect("emoji glyph typeface");
    let gid = glyph_typeface.character_to_glyph_map().get_glyph('😀' as i32);
    assert_ne!(gid, 0, "smile glyph should exist in catalog emoji font");
    let draws = face.colr_v1_draws(gid).expect("COLR v1 draws for smile glyph");
    assert!(!draws.is_empty(), "COLR v1 glyph should decode paint draws");

    let interface = crate::ProGpuPlatformRenderInterface::new();
    let run = interface.create_glyph_run(&glyph_typeface, 64.0, &[GlyphInfo::new(gid, 0, 64.0)], Point::new(16.0, 74.0));
    let Some(surface) = frame(|ctx| {
        fill(ctx, &solid(255, 255, 255), Rect::new(0.0, 0.0, 96.0, 96.0));
        ctx.draw_glyph_run(Some(&solid(0, 0, 0)), run.as_ref());
    }) else {
        return;
    };

    let mut chromatic = 0usize;
    for y in 0..96 {
        for x in 0..96 {
            let px = surface.rgba(x, y);
            let max_c = px[0].max(px[1]).max(px[2]);
            let min_c = px[0].min(px[1]).min(px[2]);
            if px[3] > 200 && max_c.saturating_sub(min_c) > 40 {
                chromatic += 1;
            }
        }
    }
    assert!(chromatic > 200, "COLR v1 glyph should render chromatic color pixels even with a black foreground brush (found {chromatic})");
}

#[test]
fn conic_gradient_stroke_geometry_covers_exterior_pixels() {
    use crate::geometry::{PathData, ProGpuGeometry};
    use ferroui_base::media::immutable::{ImmutableConicGradientBrush, ImmutableGradientStop, ImmutablePen};
    use ferroui_base::media::{GradientSpreadMethod, PenLineCap, PenLineJoin};
    use ferroui_base::{Point, RelativePoint, RelativeUnit};

    let stops = [
        ImmutableGradientStop::new(0.0, Color::from_rgb(255, 0, 0)),
        ImmutableGradientStop::new(1.0, Color::from_rgb(0, 0, 255)),
    ];
    let brush = std::rc::Rc::new(ImmutableConicGradientBrush::new(
        &stops,
        1.0,
        None,
        None,
        GradientSpreadMethod::Pad,
        Some(RelativePoint::new(0.25, 0.75, RelativeUnit::Relative)),
        0.0,
        None,
    ));
    let pen = ImmutablePen::new(Some(brush), 20.0, None, PenLineCap::Flat, PenLineJoin::Miter, 10.0);
    let geom = ProGpuGeometry::new(PathData::rectangle(Rect::new(20.0, 20.0, 56.0, 56.0)));
    let line = ProGpuGeometry::new(PathData::line(Point::new(20.0, 48.0), Point::new(76.0, 48.0)));

    let Some(surface) = frame(|ctx| {
        ctx.draw_geometry(None, Some(&pen), geom.as_ref());
        ctx.draw_geometry(None, Some(&pen), line.as_ref());
    }) else {
        return;
    };

    // Inflated bounds for both are x = 10..86 (width 76), so 25% center is at x = 29.
    let right_of_seam = surface.rgba(33, 42);
    let left_of_seam = surface.rgba(25, 42);
    assert_eq!(surface.rgba(48, 14)[3], 255, "exterior half of rectangle conic stroke must be covered");
    assert!(right_of_seam[0] > 235 && right_of_seam[2] < 20 && right_of_seam[3] == 255, "right of inflated 0-deg seam is red: {right_of_seam:?}");
    assert!(left_of_seam[2] > 235 && left_of_seam[0] < 20 && left_of_seam[3] == 255, "left of inflated 0-deg seam is blue: {left_of_seam:?}");
}

#[test]
fn source_over_compositing_layer_isolates_source_blend_from_backdrop_and_siblings() {
    use crate::bitmap::ProGpuBitmap;
    use ferroui_base::media::imaging::BitmapBlendingMode;
    use ferroui_base::media::RenderOptions;
    use ferroui_base::platform::{AlphaFormat, PixelFormat};
    use ferroui_base::{PixelSize, Vector};

    let mut left_pixels = vec![0u8; 96 * 96 * 4];
    let mut mid_pixels = vec![0u8; 96 * 96 * 4];
    for y in 0..96 {
        for x in 0..32 {
            let i = (y * 96 + x) * 4;
            left_pixels[i..i + 4].copy_from_slice(&[128, 0, 0, 128]);
        }
        for x in 32..64 {
            let i = (y * 96 + x) * 4;
            mid_pixels[i..i + 4].copy_from_slice(&[0, 0, 128, 128]);
        }
    }
    let left_bmp = ProGpuBitmap::from_pixels(
        PixelFormat::RGBA8888,
        AlphaFormat::Premul,
        &left_pixels,
        PixelSize::new(96, 96),
        Vector::new(96.0, 96.0),
        96 * 4,
    )
    .expect("left bitmap");
    let mid_bmp = ProGpuBitmap::from_pixels(
        PixelFormat::RGBA8888,
        AlphaFormat::Premul,
        &mid_pixels,
        PixelSize::new(96, 96),
        Vector::new(96.0, 96.0),
        96 * 4,
    )
    .expect("mid bitmap");
    let full = Rect::new(0.0, 0.0, 96.0, 96.0);
    let source_opts = RenderOptions {
        bitmap_blending_mode: BitmapBlendingMode::Source,
        ..RenderOptions::default()
    };

    let Some(surface) = frame(|ctx| {
        // White page background must survive child Source-blended groups inside an isolated document layer.
        fill(ctx, &solid(255, 255, 255), full);
        assert!(ctx.try_push_compositing_layer(BitmapBlendingMode::SourceOver, 1.0, full));
        {
            assert!(ctx.try_push_compositing_layer(BitmapBlendingMode::SourceOver, 1.0, full));
            ctx.push_render_options(source_opts);
            ctx.draw_bitmap(&left_bmp, 1.0, full, full);
            ctx.pop_render_options();
            ctx.pop_compositing_layer();

            assert!(ctx.try_push_compositing_layer(BitmapBlendingMode::SourceOver, 1.0, full));
            ctx.push_render_options(source_opts);
            ctx.draw_bitmap(&mid_bmp, 1.0, full, full);
            ctx.pop_render_options();
            ctx.pop_compositing_layer();
        }
        ctx.pop_compositing_layer();
    }) else {
        return;
    };

    let left = surface.rgba(16, 48);
    let mid = surface.rgba(48, 48);
    let right = surface.rgba(80, 48);
    assert!(left[0] > 250 && (left[1] as i32 - 127).abs() <= 4 && left[3] == 255, "left sibling must survive and blend over white: {left:?}");
    assert!(mid[2] > 250 && (mid[0] as i32 - 127).abs() <= 4 && mid[3] == 255, "middle sibling must blend over white: {mid:?}");
    assert_eq!(right, [255, 255, 255, 255], "uncovered white backdrop must remain opaque white: {right:?}");
}

#[test]
fn immutable_bitmap_lock_does_not_bump_version() {
    use crate::ProGpuBitmap;
    use ferroui_base::platform::{AlphaFormat, IBitmapImpl, IReadableBitmapImpl, PixelFormat};
    use ferroui_base::Vector;

    let pixels = [255u8, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255];
    let immutable = ProGpuBitmap::from_pixels(
        PixelFormat::RGBA8888,
        AlphaFormat::Premul,
        &pixels,
        PixelSize::new(2, 2),
        Vector::new(96.0, 96.0),
        8,
    )
    .expect("immutable bitmap");
    let v0 = immutable.version();
    let fb = immutable.lock();
    fb.dispose();
    assert_eq!(immutable.version(), v0, "read-only lock on immutable bitmap must not advance version");

    let writeable = ProGpuBitmap::new(PixelSize::new(2, 2), Vector::new(96.0, 96.0), PixelFormat::RGBA8888, AlphaFormat::Premul);
    let w0 = writeable.version();
    let wfb = writeable.lock();
    wfb.dispose();
    assert_eq!(writeable.version(), w0 + 1, "writeable bitmap lock dispose must still advance version");
}

#[test]
fn downsampled_large_blur_preserves_hard_border_without_edge_bleed() {
    use ferroui_base::media::effects::ImmutableBlurEffect;

    let Some(surface) = frame(|ctx| {
        // Simulate WinUI Acrylic Hard-border blur: radius=30 -> sigma=9.16px (enters DownsampledBlur
        // with downsample=2), 3*sigma=27.5px. Panel [32..64] has 32px (> 3*sigma) solid teal halo
        // on all four sides inside wide=[0..96], so kDecal Gaussian blur must stay opaque teal.
        let panel = Rect::new(32.0, 32.0, 32.0, 32.0);
        let wide = Rect::new(0.0, 0.0, 96.0, 96.0);
        fill(ctx, &solid(255, 255, 255), wide);
        ctx.push_clip(panel);
        ctx.as_drawing_context_impl_with_effects()
            .expect("effects")
            .push_effect(Some(wide), &ImmutableBlurEffect::new(30.0));
        fill(ctx, &solid(40, 160, 220), wide);
        ctx.as_drawing_context_impl_with_effects().expect("effects").pop_effect();
        ctx.pop_clip();
    }) else {
        return;
    };

    // Every pixel inside the clipped panel (including its corners) must stay uniform teal without
    // transparent/dark pool-padding bleed, while pixels outside stay crisp white.
    for (x, y) in [(34, 34), (48, 48), (61, 61), (34, 61), (61, 34)] {
        let px = surface.rgba(x, y);
        assert!(
            (px[0] as i32 - 40).abs() <= 4
                && (px[1] as i32 - 160).abs() <= 4
                && (px[2] as i32 - 220).abs() <= 4
                && px[3] == 255,
            "uniform Hard-border downsampled blur pixel ({x},{y}) bled: {px:?}"
        );
    }
    assert_eq!(surface.rgba(4, 4), [255, 255, 255, 255], "outside clip must remain white");
    assert_eq!(surface.rgba(90, 90), [255, 255, 255, 255], "outside clip must remain white");
}

#[test]
fn quantized_isolated_layer_clips_composite_to_exact_bounds() {
    let Some(surface) = frame(|ctx| {
        let full = Rect::new(0.0, 0.0, 96.0, 96.0);
        fill(ctx, &solid(255, 255, 255), full);
        // Bounds width=30 quantizes up to 64px allocation bucket; COMPOSITE_STATE must clip strictly to width=30.
        let exact = Rect::new(10.0, 10.0, 30.0, 30.0);
        ctx.push_opacity(0.5, Some(exact));
        fill(ctx, &solid(200, 20, 20), full);
        ctx.pop_opacity();
    }) else {
        return;
    };

    let inside = surface.rgba(25, 25);
    assert!(inside[0] > 200 && inside[1] < 160 && inside[3] == 255, "inside exact bounds must be blended: {inside:?}");
    assert_eq!(surface.rgba(45, 25), [255, 255, 255, 255], "outside exact bounds inside 64px bucket must remain untouched white");
    assert_eq!(surface.rgba(25, 45), [255, 255, 255, 255], "below exact bounds inside 64px bucket must remain untouched white");
}

#[test]
fn advanced_and_porter_duff_blends_match_under_multi_rect_clip_region_at_nonzero_origin() {
    use crate::region::ProGpuRegion;
    use ferroui_base::media::imaging::BitmapBlendingMode;
    use ferroui_base::platform::{IPlatformRenderInterfaceRegion, LtrbPixelRect};

    let Some(ctx_iface) = context() else {
        return;
    };

    for &(label, mode) in &[
        ("Luminosity", BitmapBlendingMode::Luminosity),
        ("Color", BitmapBlendingMode::Color),
        ("Multiply", BitmapBlendingMode::Multiply),
        ("Screen", BitmapBlendingMode::Screen),
        ("Overlay", BitmapBlendingMode::Overlay),
        ("Darken", BitmapBlendingMode::Darken),
        ("Lighten", BitmapBlendingMode::Lighten),
        ("Hue", BitmapBlendingMode::Hue),
        ("Saturation", BitmapBlendingMode::Saturation),
        ("DestinationIn", BitmapBlendingMode::DestinationIn),
        ("Source", BitmapBlendingMode::Source),
        ("DestinationOut", BitmapBlendingMode::DestinationOut),
        ("Plus", BitmapBlendingMode::Plus),
    ] {
        let render = |multi: bool| {
            let surface = MemorySurface::new(400, 400);
            let target = ctx_iface.create_render_target(&[surface.clone() as Arc<dyn IPlatformRenderSurface>]);
            let info = RenderTargetSceneInfo::new(PixelSize::new(400, 400), 1.0, CompositionTransparencyLevel::None);
            let (mut ctx, _) = target.create_drawing_context(&info);
            ctx.clear(Color::from_rgb(240, 240, 240));
            if multi {
                let region = ProGpuRegion::default();
                region.add_rect(LtrbPixelRect::new(140, 140, 200, 180));
                region.add_rect(LtrbPixelRect::new(260, 250, 320, 290));
                ctx.push_clip_region(&region);
            }
            let rect = Rect::new(120.0, 110.0, 240.0, 220.0);
            ctx.push_layer(rect);
            fill(&mut *ctx, &solid(200, 100, 50), rect);
            ctx.as_drawing_context_impl_with_layer_effects().unwrap().push_blend_layer(rect, mode);
            let brush = ImmutableSolidColorBrush::new(Color::from_argb(180, 50, 150, 250));
            fill(&mut *ctx, &brush, rect);
            ctx.as_drawing_context_impl_with_layer_effects().unwrap().pop_blend_layer();
            ctx.pop_layer();
            if multi {
                ctx.pop_clip();
            }
            ctx.dispose();
            target.dispose();
            (surface.rgba(170, 160), surface.rgba(290, 270), surface.rgba(230, 220))
        };

        let (full_a, full_b, _) = render(false);
        let (multi_a, multi_b, outside) = render(true);
        assert!(
            near(full_a, multi_a, 1),
            "{label}: first clip rect mismatch: full={full_a:?} multi={multi_a:?}"
        );
        assert!(
            near(full_b, multi_b, 1),
            "{label}: second clip rect mismatch: full={full_b:?} multi={multi_b:?}"
        );
        assert_eq!(
            outside,
            [240, 240, 240, 255],
            "{label}: outside multi-rect clip region must stay untouched"
        );
    }
}

#[test]
fn acrylic_recipe_matches_under_multi_rect_clip_region_light_and_dark() {
    use crate::region::ProGpuRegion;
    use ferroui_base::media::imaging::BitmapBlendingMode;
    use ferroui_base::platform::{IPlatformRenderInterfaceRegion, LtrbPixelRect};

    let Some(ctx_iface) = context() else {
        return;
    };

    let recipes = [
        ("Light", Color::from_argb(217, 252, 252, 252), Color::from_argb(0, 252, 252, 252), Color::from_rgb(180, 180, 180)),
        ("Dark", Color::from_argb(245, 44, 44, 44), Color::from_argb(38, 44, 44, 44), Color::from_rgb(90, 90, 90)),
    ];

    for (theme, luminosity, tint, page_bg) in recipes {
        for scale in [1.0f64, 2.0f64] {
            let w = (420.0 * scale) as i32;
            let h = (420.0 * scale) as i32;
            let render = |multi: bool| {
                let surface = MemorySurface::new(w, h);
                let target = ctx_iface.create_render_target(&[surface.clone() as Arc<dyn IPlatformRenderSurface>]);
                let info = RenderTargetSceneInfo::new(PixelSize::new(w, h), scale, CompositionTransparencyLevel::None);
                let (mut ctx, _) = target.create_drawing_context(&info);
                ctx.clear(page_bg);
                if multi {
                    let region = ProGpuRegion::default();
                    let s = scale as i32;
                    region.add_rect(LtrbPixelRect::new(140 * s, 140 * s, 210 * s, 180 * s));
                    region.add_rect(LtrbPixelRect::new(260 * s, 250 * s, 340 * s, 290 * s));
                    ctx.push_clip_region(&region);
                }
                ctx.set_transform(Matrix::create_scale(scale, scale));
                let popup = Rect::new(120.0, 110.0, 250.0, 220.0);
                ctx.push_layer(popup);
                ctx.as_drawing_context_impl_with_effects()
                    .unwrap()
                    .push_effect(Some(popup), &ImmutableBlurEffect::new(30.0));
                fill(&mut *ctx, &ImmutableSolidColorBrush::new(page_bg), popup);
                ctx.as_drawing_context_impl_with_effects().unwrap().pop_effect();

                ctx.as_drawing_context_impl_with_layer_effects()
                    .unwrap()
                    .push_blend_layer(popup, BitmapBlendingMode::Luminosity);
                fill(&mut *ctx, &ImmutableSolidColorBrush::new(luminosity), popup);
                ctx.as_drawing_context_impl_with_layer_effects().unwrap().pop_blend_layer();

                if tint.a > 0 {
                    ctx.as_drawing_context_impl_with_layer_effects()
                        .unwrap()
                        .push_blend_layer(popup, BitmapBlendingMode::Color);
                    fill(&mut *ctx, &ImmutableSolidColorBrush::new(tint), popup);
                    ctx.as_drawing_context_impl_with_layer_effects().unwrap().pop_blend_layer();
                }
                ctx.pop_layer();
                if multi {
                    ctx.pop_clip();
                }
                ctx.dispose();
                target.dispose();
                let s = scale as i32;
                (surface.rgba(175 * s, 160 * s), surface.rgba(300 * s, 270 * s), surface.rgba(235 * s, 220 * s))
            };

            let (full_a, full_b, _) = render(false);
            let (multi_a, multi_b, outside) = render(true);
            assert!(
                near(full_a, multi_a, 2),
                "{theme} @{scale}x first rect mismatch: full={full_a:?} multi={multi_a:?}"
            );
            assert!(
                near(full_b, multi_b, 2),
                "{theme} @{scale}x second rect mismatch: full={full_b:?} multi={multi_b:?}"
            );
            assert_eq!(
                outside,
                [page_bg.r, page_bg.g, page_bg.b, 255],
                "{theme} @{scale}x outside clip region must remain untouched"
            );
        }
    }
}

#[test]
fn draw_color_respects_multi_rect_clip_region_and_masked_advanced_blend() {
    use crate::region::ProGpuRegion;
    use ferroui_base::media::imaging::BitmapBlendingMode;
    use ferroui_base::platform::{IPlatformRenderInterfaceRegion, LtrbPixelRect};

    let Some(ctx_iface) = context() else {
        return;
    };

    // 1. Multi-rect clip_region with both fixed-function and advanced blends.
    for &(label, mode) in &[("Source", BitmapBlendingMode::Source), ("Luminosity", BitmapBlendingMode::Luminosity)] {
        let surface = MemorySurface::new(320, 320);
        let target = ctx_iface.create_render_target(&[surface.clone() as Arc<dyn IPlatformRenderSurface>]);
        let info = RenderTargetSceneInfo::new(PixelSize::new(320, 320), 1.0, CompositionTransparencyLevel::None);
        let (mut ctx, _) = target.create_drawing_context(&info);
        ctx.clear(Color::from_rgb(100, 100, 100));
        let region = ProGpuRegion::default();
        region.add_rect(LtrbPixelRect::new(40, 40, 100, 100));
        region.add_rect(LtrbPixelRect::new(180, 180, 240, 240));
        ctx.push_clip_region(&region);
        ctx.draw_color(Color::from_rgb(240, 240, 240), mode);
        ctx.pop_clip();
        ctx.dispose();
        target.dispose();

        assert!(surface.rgba(70, 70)[0] > 230, "{label}: first rect must be blended: {:?}", surface.rgba(70, 70));
        assert!(surface.rgba(210, 210)[0] > 230, "{label}: second rect must be blended: {:?}", surface.rgba(210, 210));
        assert_eq!(surface.rgba(140, 140), [100, 100, 100, 255], "{label}: outside clip region must stay untouched");
    }

    // 2. Rounded clip at non-zero origin + advanced blend draw_color.
    let surface = MemorySurface::new(320, 320);
    let target = ctx_iface.create_render_target(&[surface.clone() as Arc<dyn IPlatformRenderSurface>]);
    let info = RenderTargetSceneInfo::new(PixelSize::new(320, 320), 1.0, CompositionTransparencyLevel::None);
    let (mut ctx, _) = target.create_drawing_context(&info);
    ctx.clear(Color::from_rgb(100, 100, 100));
    ctx.push_clip_rounded(RoundedRect::from_radii(Rect::new(120.0, 120.0, 100.0, 100.0), 20.0, 20.0, 20.0, 20.0));
    ctx.draw_color(Color::from_rgb(240, 240, 240), BitmapBlendingMode::Luminosity);
    ctx.pop_clip();
    ctx.dispose();
    target.dispose();

    assert!(
        surface.rgba(170, 170)[0] > 230,
        "inside non-zero-origin rounded clip must apply Luminosity: {:?}",
        surface.rgba(170, 170)
    );
    assert_eq!(
        surface.rgba(121, 121),
        [100, 100, 100, 255],
        "rounded corner outside clip must stay untouched"
    );
    assert_eq!(
        surface.rgba(50, 50),
        [100, 100, 100, 255],
        "outside rounded clip bounds must stay untouched"
    );
}
