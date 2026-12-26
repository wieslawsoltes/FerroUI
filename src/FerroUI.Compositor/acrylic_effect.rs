//! WinUI acrylic effect graph constructors (`acrylic_effect`,
//! `acrylic_effect_with_source`) plus re-exports of acrylic colour math and
//! constants from `ferroui-rendering-contracts`.

use crate::effects::{
    BlendEffect, BlendEffectMode, BorderEffect, CanvasComposite, CanvasEdgeBehavior, ColorSourceEffect,
    CompositeEffect, CompositionEffectSourceParameter, CrossFadeEffect, EffectBorderMode, GaussianBlurEffect,
    GraphicsEffect, GraphicsEffectSource, OpacityEffect,
};
use ferroui_rendering_contracts::media::Color;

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
