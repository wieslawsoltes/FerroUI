//! WinUI acrylic effect graph constructors (`acrylic_effect`,
//! `acrylic_effect_with_source`) plus re-exports of acrylic colour math and
//! constants from `ferroui-rendering-contracts`.

use crate::effects::{
    BlendEffect, BlendEffectMode, BorderEffect, CanvasComposite, CanvasEdgeBehavior, ColorSourceEffect,
    CompositeEffect, CompositionEffectSourceParameter, CrossFadeEffect, EffectBorderMode, GaussianBlurEffect,
    GraphicsEffect, GraphicsEffectSource, OpacityEffect,
};
use ferroui_rendering_contracts::media::liquid_glass_material::LiquidGlassMaterial;
use ferroui_rendering_contracts::media::Color;
use ferroui_rendering_contracts::rendering::composition::effects::wgsl_effect_graph::{
    CompiledWgslEffectGraph, MaterialEffectPreset, WgslEffectValidationError, WgslPixelFormat,
    WinUiAcrylicPreset, WinUiMicaPreset,
};

pub use ferroui_rendering_contracts::media::{
    luminosity_color, tint_opacity_modifier, AcrylicBrushBackgroundSource, ACRYLIC_BLUR_AMOUNT,
    ACRYLIC_FALLBACK_CROSS_FADE, ACRYLIC_NOISE_OPACITY, NOISE_ASSET_PNG,
};

const TINT_COLOR_COLOR: &str = "TintColor.Color";
const LUMINOSITY_COLOR_COLOR: &str = "LuminosityColor.Color";
const FALLBACK_COLOR_COLOR: &str = "FallbackColor.Color";
const OPAQUE_FALLBACK_COLOR_COLOR: &str = "OpaqueFallbackColor.Color";
const FADE_IN_OUT_WEIGHT: &str = "FadeInOut.Weight";

fn parameter(name: &str) -> Option<GraphicsEffectSource> {
    Some(CompositionEffectSourceParameter::new(name).into())
}

/// The effect of WinUI's acrylic ("shadow-friendly luminosity-based
/// recipe"): an opaque tint with noise, or the backdrop over the opaque
/// fallback colour, blurred by 30 (with hard edges), its luminosity taken
/// from the luminosity colour, its colour from the tint, with noise; with
/// `use_cross_fade`, cross-faded with the fallback colour. Returns the
/// effect and its animatable properties.
pub fn acrylic_effect(
    should_brush_be_opaque: bool,
    use_cross_fade: bool,
    tint_color: Color,
    luminosity_color: Color,
    fallback_color: Color,
) -> (GraphicsEffect, Vec<&'static str>) {
    acrylic_effect_with_source(
        should_brush_be_opaque,
        use_cross_fade,
        AcrylicBrushBackgroundSource::Backdrop,
        tint_color,
        luminosity_color,
        fallback_color,
    )
}

/// [`acrylic_effect`] for a background source. The host backdrop (WinUI 2's
/// window acrylic) is blurred by the platform behind the window, so it is
/// not blurred again; the compositor cannot read it, so the luminosity and
/// the tint are composed over it source-over (winui-materials.md,
/// deviations), the host backdrop brush first, so that it shows through the
/// window where the brush paints.
pub fn acrylic_effect_with_source(
    should_brush_be_opaque: bool,
    use_cross_fade: bool,
    source: AcrylicBrushBackgroundSource,
    tint_color: Color,
    luminosity_color: Color,
    fallback_color: Color,
) -> (GraphicsEffect, Vec<&'static str>) {
    let tint: GraphicsEffect = ColorSourceEffect { name: "TintColor".into(), color: tint_color }.into();
    let mut animatable = vec![TINT_COLOR_COLOR];

    let tint_output: GraphicsEffect = if should_brush_be_opaque {
        tint
    } else if source == AcrylicBrushBackgroundSource::HostBackdrop {
        animatable.push(LUMINOSITY_COLOR_COLOR);
        CompositeEffect {
            name: String::new(),
            mode: CanvasComposite::SourceOver,
            sources: vec![
                CompositionEffectSourceParameter::new("Backdrop").into(),
                ColorSourceEffect { name: "LuminosityColor".into(), color: luminosity_color }.into(),
                tint.into(),
            ],
        }
        .into()
    } else {
        // The backdrop over the opaque fallback colour, so that the blur
        // does not blur with transparency.
        let opaque_fallback = Color { a: 255, ..fallback_color };
        animatable.push(OPAQUE_FALLBACK_COLOR_COLOR);
        let blended_backdrop = CompositeEffect {
            name: String::new(),
            mode: CanvasComposite::SourceOver,
            sources: vec![
                ColorSourceEffect { name: "OpaqueFallbackColor".into(), color: opaque_fallback }.into(),
                CompositionEffectSourceParameter::new("Backdrop").into(),
            ],
        };
        let blur = GaussianBlurEffect {
            name: "Blur".into(),
            blur_amount: ACRYLIC_BLUR_AMOUNT,
            border_mode: EffectBorderMode::Hard,
            source: Some(blended_backdrop.into()),
            ..Default::default()
        };
        animatable.push(LUMINOSITY_COLOR_COLOR);
        // The hue and saturation of the blurred backdrop with the
        // luminosity of the luminosity colour.
        //
        // Deviation (winui-materials.md): WinUI writes `BlendEffectMode::Color`
        // here, because the names of `Color` and `Luminosity` are swapped in
        // its blend effect; FerroUI's blend effect has the meaning Win2D
        // documents, so the mode that does what WinUI draws is `Luminosity`.
        let luminosity_blend = BlendEffect {
            name: String::new(),
            mode: BlendEffectMode::Luminosity,
            background: Some(blur.into()),
            foreground: Some(ColorSourceEffect { name: "LuminosityColor".into(), color: luminosity_color }.into()),
        };
        // The hue and saturation of the tint with the luminosity of the
        // above (WinUI writes `Luminosity`, see above).
        BlendEffect {
            name: String::new(),
            mode: BlendEffectMode::Color,
            background: Some(luminosity_blend.into()),
            foreground: Some(tint.into()),
        }
        .into()
    };

    // The noise, tiled, at 2 %, over the tint.
    let noise = OpacityEffect {
        name: "NoiseOpacity".into(),
        opacity: ACRYLIC_NOISE_OPACITY,
        source: Some(
            BorderEffect {
                name: String::new(),
                extend_x: CanvasEdgeBehavior::Wrap,
                extend_y: CanvasEdgeBehavior::Wrap,
                source: parameter("Noise"),
            }
            .into(),
        ),
    };
    let outer: GraphicsEffect = CompositeEffect {
        name: String::new(),
        mode: CanvasComposite::SourceOver,
        sources: vec![tint_output.into(), noise.into()],
    }
    .into();

    if !use_cross_fade {
        return (outer, animatable);
    }
    animatable.push(FALLBACK_COLOR_COLOR);
    animatable.push(FADE_IN_OUT_WEIGHT);
    let fade = CrossFadeEffect {
        name: "FadeInOut".into(),
        weight: 1.0,
        source1: Some(ColorSourceEffect { name: "FallbackColor".into(), color: fallback_color }.into()),
        source2: Some(outer.into()),
    };
    (fade.into(), animatable)
}

#[inline]
fn color_to_rgba_f32(c: Color) -> [f32; 4] {
    [
        f32::from(c.r) / 255.0,
        f32::from(c.g) / 255.0,
        f32::from(c.b) / 255.0,
        f32::from(c.a) / 255.0,
    ]
}

/// Lowers and compiles WinUI Acrylic material parameters into a pass-fused
/// [`CompiledWgslEffectGraph`] (Dual-Kawase backdrop blur pyramid + single fused
/// saturation, Luminosity blend, Color tint, procedural grain noise, fallback crossfade,
/// and rounded-corner mask pass).
///
/// The resulting graph's `structural_hash` is invariant across tint/luminosity/fallback
/// color or opacity changes, allowing zero-rebuild uniform animation.
#[inline(never)]
pub fn compile_acrylic_wgsl_graph(
    should_brush_be_opaque: bool,
    tint_color: Color,
    luminosity_color_value: Color,
    fallback_color: Color,
    corner_radii: [f32; 4],
    output_format: WgslPixelFormat,
) -> Result<CompiledWgslEffectGraph, Vec<WgslEffectValidationError>> {
    let preset = WinUiAcrylicPreset {
        tint_color: color_to_rgba_f32(tint_color),
        luminosity_color: color_to_rgba_f32(luminosity_color_value),
        fallback_color: color_to_rgba_f32(fallback_color),
        noise_color: [1.0, 1.0, 1.0, 1.0],
        tint_opacity: 1.0,
        luminosity_opacity: 1.0,
        material_opacity: 1.0,
        noise_opacity: ACRYLIC_NOISE_OPACITY,
        blur_radius: ACRYLIC_BLUR_AMOUNT,
        blur_iterations: 2,
        use_dual_kawase_blur: true,
        saturation: 1.25,
        corner_radii,
        noise_origin: [0.0, 0.0],
        use_fallback: should_brush_be_opaque,
        output_format,
    };
    MaterialEffectPreset::WinUiAcrylic(preset).compile()
}

/// Lowers and compiles WinUI Mica or MicaAlt material parameters into a portable
/// pass-fused [`CompiledWgslEffectGraph`] usable on every GPU backend (including Linux
/// and Browser WebGPU when native DWM / `NSVisualEffectView` backdrops are unavailable).
#[allow(clippy::too_many_arguments)]
#[inline(never)]
pub fn compile_mica_wgsl_graph(
    dark_theme: bool,
    is_alt: bool,
    use_fallback: bool,
    tint_color: Color,
    tint_opacity: f32,
    luminosity_opacity: f32,
    fallback_color: Color,
    output_format: WgslPixelFormat,
) -> Result<CompiledWgslEffectGraph, Vec<WgslEffectValidationError>> {
    let lum = luminosity_color(
        Color { a: 255, ..tint_color },
        Some(f64::from(luminosity_opacity.clamp(0.0, 1.0))),
    );
    let preset = WinUiMicaPreset {
        dark_theme,
        is_alt,
        tint_color_override: Some(color_to_rgba_f32(tint_color)),
        luminosity_color_override: Some(color_to_rgba_f32(lum)),
        fallback_color_override: Some(color_to_rgba_f32(fallback_color)),
        tint_opacity: tint_opacity.clamp(0.0, 1.0),
        luminosity_opacity: 1.0,
        saturation: if is_alt { 0.90 } else { 0.85 },
        blur_radius: if is_alt { 20.0 } else { 24.0 },
        blur_iterations: 1,
        use_fallback,
        output_format,
    };
    let material = if is_alt {
        MaterialEffectPreset::WinUiMicaAlt(preset)
    } else {
        MaterialEffectPreset::WinUiMica(preset)
    };
    material.compile()
}

/// Lowers and compiles a macOS 26 [`LiquidGlassMaterial`] into a pass-fused
/// [`CompiledWgslEffectGraph`], automatically collapsing to a single-pass high-contrast
/// opaque fallback when `reduce_transparency || increase_contrast || !window_active`.
#[inline(never)]
pub fn compile_liquid_glass_wgsl_graph(
    material: &LiquidGlassMaterial,
    output_format: WgslPixelFormat,
) -> Result<CompiledWgslEffectGraph, Vec<WgslEffectValidationError>> {
    material.compile_wgsl_effect_graph(output_format)
}

/// Creates a [`CompositionEffectBrush`](crate::CompositionEffectBrush) configured for WinUI
/// Acrylic that executes the compiled [`CompiledWgslEffectGraph`] on GPU backends supporting
/// `IDrawingContextImplWithEffectGraph` and falls back cleanly to the legacy [`acrylic_effect`]
/// graph elsewhere.
pub fn create_acrylic_effect_brush(
    compositor: &std::rc::Rc<crate::Compositor>,
    should_brush_be_opaque: bool,
    tint_color: Color,
    luminosity_color_value: Color,
    fallback_color: Color,
    corner_radii: [f32; 4],
) -> crate::CompositionEffectBrush {
    let (effect, animatable) = acrylic_effect(
        should_brush_be_opaque,
        false,
        tint_color,
        luminosity_color_value,
        fallback_color,
    );
    let brush = compositor
        .create_effect_factory_with_properties(effect, &animatable)
        .create_brush();
    brush.set_source_parameter("Noise", Some((*crate::MaterialPolicy::noise_brush(compositor)).clone()));
    if !should_brush_be_opaque {
        brush.set_source_parameter("Backdrop", Some((*compositor.create_backdrop_brush()).clone()));
    }
    if let Ok(compiled) = compile_acrylic_wgsl_graph(
        should_brush_be_opaque,
        tint_color,
        luminosity_color_value,
        fallback_color,
        corner_radii,
        WgslPixelFormat::Rgba8Unorm,
    ) {
        brush.set_portable_wgsl_graph(Some(std::sync::Arc::new(compiled)));
    }
    brush
}

/// Creates a [`CompositionEffectBrush`](crate::CompositionEffectBrush) for a macOS 26
/// [`LiquidGlassMaterial`] backed by its compiled [`CompiledWgslEffectGraph`] on GPU backends
/// supporting `IDrawingContextImplWithEffectGraph`, falling back to a tinted frosted blur
/// [`EffectGraph`](crate::effects::EffectGraph) on non-WGSL backends.
pub fn create_liquid_glass_effect_brush(
    compositor: &std::rc::Rc<crate::Compositor>,
    material: &LiquidGlassMaterial,
) -> crate::CompositionEffectBrush {
    let tint = material.tint_color;
    let fallback_color = Color::from_argb(
        (material.opacity.clamp(0.0, 1.0) * 255.0).round() as u8,
        tint.r,
        tint.g,
        tint.b,
    );
    let fallback_effect: GraphicsEffect = if material.uses_opaque_fallback() {
        ColorSourceEffect {
            name: "TintColor".into(),
            color: Color { a: 255, ..tint },
        }
        .into()
    } else {
        let blur = GaussianBlurEffect {
            name: "Blur".into(),
            blur_amount: material.blur_radius as f32,
            border_mode: EffectBorderMode::Hard,
            source: parameter("Backdrop"),
            ..Default::default()
        };
        CompositeEffect {
            name: String::new(),
            mode: CanvasComposite::SourceOver,
            sources: vec![
                blur.into(),
                ColorSourceEffect { name: "TintColor".into(), color: fallback_color }.into(),
            ],
        }
        .into()
    };
    let brush = compositor
        .create_effect_factory_with_properties(fallback_effect, &[TINT_COLOR_COLOR])
        .create_brush();
    if !material.uses_opaque_fallback() {
        brush.set_source_parameter("Backdrop", Some((*compositor.create_backdrop_brush()).clone()));
    }
    if let Ok(compiled) = compile_liquid_glass_wgsl_graph(material, WgslPixelFormat::Rgba8Unorm) {
        brush.set_portable_wgsl_graph(Some(std::sync::Arc::new(compiled)));
    }
    brush
}

