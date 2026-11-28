//! Semantic colors for graph-specific drawing. Ordinary controls keep their native theme.

use ferroui_base::controls::ResourceKey;
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::media::IBrush;
use ferroui_controls::Application;
use std::rc::Rc;

/// Resolves a stock resource without installing or overriding any application resource.
pub(crate) fn theme_brush(key: &str) -> Option<Rc<dyn IBrush>> {
    let app = Application::current()?;
    let value =
        app.try_get_resource(&ResourceKey::from(key), app.actual_theme_variant().as_ref())??;
    let converted = ValueTypes::try_cast(&value, ValueType::of::<Option<Rc<dyn IBrush>>>())?;
    converted
        .downcast_ref::<Option<Rc<dyn IBrush>>>()
        .cloned()
        .flatten()
}

/// Drawing primitives consume colors; retain the resolved brush's alpha and opacity.
pub(crate) fn theme_argb(key: &str, fallback: u32) -> u32 {
    let Some(brush) = theme_brush(key) else {
        return fallback;
    };
    let Some(solid) = brush.as_solid_color_brush() else {
        return fallback;
    };
    let color = solid.color().to_uint32();
    let alpha = (((color >> 24) as f64) * brush.opacity().clamp(0.0, 1.0)).round() as u32;
    (color & 0x00ff_ffff) | (alpha.min(255) << 24)
}

/// A small value palette makes custom graph drawing cheap to cache and compare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NodePalette {
    pub surface: u32,
    pub panel: u32,
    pub stroke: u32,
    pub grid: u32,
    pub text: u32,
    pub secondary: u32,
    pub accent: u32,
    pub accent_text: u32,
    pub critical: u32,
    pub caution: u32,
}

impl NodePalette {
    pub fn from_theme() -> Self {
        Self {
            surface: theme_argb("SolidBackgroundFillColorBaseBrush", 0xfff3_f3f3),
            panel: theme_argb("SolidBackgroundFillColorSecondaryBrush", 0xffee_eeee),
            stroke: theme_argb("ControlStrongStrokeColorDefaultBrush", 0x6600_0000),
            grid: theme_argb("CardStrokeColorDefaultBrush", 0x1900_0000),
            text: theme_argb("TextFillColorPrimaryBrush", 0xff20_2020),
            secondary: theme_argb("TextFillColorSecondaryBrush", 0xff60_6060),
            accent: theme_argb("AccentFillColorDefaultBrush", 0xff20_2020),
            accent_text: theme_argb("TextOnAccentFillColorPrimaryBrush", 0xffff_ffff),
            critical: theme_argb("SystemFillColorCriticalBrush", 0xff20_2020),
            caution: theme_argb("SystemFillColorCautionBrush", 0xff60_6060),
        }
    }
}
