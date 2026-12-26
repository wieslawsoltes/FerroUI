//! WinUI `DropShadowRecipe` and `ThemeShadowTheme` definitions.

use crate::media::{BoxShadow, Color};
use crate::Thickness;

/// Trait implemented by theme variant types that map to a [`ThemeShadowTheme`].
pub trait IThemeShadowVariant {
    /// Resolves this theme variant to a [`ThemeShadowTheme`].
    fn to_theme_shadow_theme(&self) -> ThemeShadowTheme;
}

/// Trait implemented by visual/element types that provide a [`ThemeShadowTheme`].
pub trait IThemeShadowElement {
    /// Returns the [`ThemeShadowTheme`] active for this element.
    fn theme_shadow_theme(&self) -> ThemeShadowTheme;
}

impl<T: IThemeShadowElement + ?Sized> IThemeShadowElement for &T {
    fn theme_shadow_theme(&self) -> ThemeShadowTheme {
        (**self).theme_shadow_theme()
    }
}

/// The theme a theme shadow is drawn for (WinUI's `ElementTheme` as
/// `GetDropShadowRecipe` takes it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeShadowTheme {
    Light,
    Dark,
    /// A high contrast theme: no shadow (`NeedsDropShadowVisual`).
    HighContrast,
}

impl ThemeShadowTheme {
    /// The theme of the theme variant in effect for an element: a variant
    /// that is or inherits `HighContrast` (the high contrast variant of the
    /// WinUI theme) is high contrast, one that is or inherits `Dark` is
    /// dark, anything else light.
    pub fn of_variant<T: IThemeShadowVariant>(variant: Option<&T>) -> ThemeShadowTheme {
        variant.map_or(ThemeShadowTheme::Light, IThemeShadowVariant::to_theme_shadow_theme)
    }

    /// The theme of `element`.
    pub fn of<T: IThemeShadowElement + ?Sized>(element: &T) -> ThemeShadowTheme {
        element.theme_shadow_theme()
    }
}

/// The values of the drop shadow of a theme shadow (WinUI's
/// `DropShadowRecipe`, `GetDropShadowRecipe`): an ambient and a directional
/// shadow of the elevation of an element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropShadowRecipe {
    /// The corner radii of the rounded rectangle that casts the shadow.
    pub radius_x: f64,
    pub radius_y: f64,
    /// The elevation: half the Z of the translation, at most 64.
    pub elevation: f32,
    pub ambient_blur_radius: f32,
    pub directional_blur_radius: f32,
    /// How far each shadow is moved down.
    pub ambient_y_offset: f32,
    pub directional_y_offset: f32,
    pub ambient_opacity: f32,
    pub directional_opacity: f32,
    /// Black with the opacity in the alpha (truncated, as WinUI converts it).
    pub ambient_color: Color,
    pub directional_color: Color,
    /// How far the shadow reaches around the element.
    pub insets: Thickness,
}

impl DropShadowRecipe {
    /// `GetDropShadowRecipe(translationZ, theme)`: no shadow below an
    /// elevation of 2; up to 16 a directional shadow only, of the opacity
    /// `min(elevation / 100 + 0.06, 0.14)` in the light theme and 0.26 in the
    /// dark one; above 16 also an ambient shadow, blurred by a third of the
    /// elevation and moved down by 2, of the opacity 0.15 (light) or 0.37
    /// (dark), the directional one 0.19 (light) or 0.37 (dark). The
    /// directional shadow is blurred by the elevation and moved down by half
    /// of it. The corner radii are zero; see
    /// [`with_corner_radius`](Self::with_corner_radius).
    ///
    /// A high contrast theme has no shadow: both opacities are zero.
    pub fn new(translation_z: f32, theme: ThemeShadowTheme) -> DropShadowRecipe {
        let elevation = (translation_z / 2.0).min(64.0);
        let mut ambient_blur_radius = 2.0f32;
        let mut ambient_y_offset = 0.0f32;
        let mut ambient_opacity = 0.0f32;
        let mut directional_opacity = 0.0f32;

        if elevation < 2.0 {
            // No shadow.
        } else if elevation <= 16.0 {
            // The ambient shadow does not show.
            directional_opacity = match theme {
                ThemeShadowTheme::Light => (elevation / 100.0 + 0.06).min(0.14),
                ThemeShadowTheme::Dark => 0.26,
                ThemeShadowTheme::HighContrast => 0.0,
            };
        } else {
            ambient_blur_radius = elevation / 3.0;
            ambient_y_offset = 2.0;
            (ambient_opacity, directional_opacity) = match theme {
                ThemeShadowTheme::Light => (0.15, 0.19),
                ThemeShadowTheme::Dark => (0.37, 0.37),
                ThemeShadowTheme::HighContrast => (0.0, 0.0),
            };
        }

        let black = |opacity: f32| Color::from_argb((opacity * 255.0) as u8, 0, 0, 0);
        let directional_blur_radius = elevation;
        let directional_y_offset = elevation * 0.5;
        let max_blur_radius = ambient_blur_radius.max(directional_blur_radius).ceil() as f64;
        let top = (ambient_blur_radius - ambient_y_offset).max(directional_blur_radius - directional_y_offset).ceil();
        let bottom = (ambient_blur_radius + ambient_y_offset).max(directional_blur_radius + directional_y_offset).ceil();

        DropShadowRecipe {
            radius_x: 0.0,
            radius_y: 0.0,
            elevation,
            ambient_blur_radius,
            directional_blur_radius,
            ambient_y_offset,
            directional_y_offset,
            ambient_opacity,
            directional_opacity,
            ambient_color: black(ambient_opacity),
            directional_color: black(directional_opacity),
            insets: Thickness::new(max_blur_radius, top as f64, max_blur_radius, bottom as f64),
        }
    }

    /// The recipe with the corner radii of the rounded rectangle that casts
    /// the shadow.
    pub fn with_corner_radius(mut self, radius_x: f64, radius_y: f64) -> DropShadowRecipe {
        self.radius_x = radius_x.max(0.0);
        self.radius_y = radius_y.max(0.0);
        self
    }

    /// Whether the recipe draws anything.
    pub fn is_visible(&self) -> bool {
        self.ambient_color.a > 0 || self.directional_color.a > 0
    }

    /// The two shadows as the box shadows of the rounded rectangle the shadow
    /// is drawn around, the ambient first (`CreateDropShadowVisual` puts it
    /// at the bottom). Each is blurred by one more than its radius, because
    /// the rectangle is one pixel smaller on each side than the element
    /// (`CreateDropShadowVisual` shrinks the dummy shape so that the
    /// antialiased edge of the element lies over the shadow).
    pub fn box_shadows(&self) -> Vec<BoxShadow> {
        let mut shadows = Vec::with_capacity(2);
        if self.ambient_color.a > 0 {
            shadows.push(BoxShadow {
                offset_x: 0.0,
                offset_y: self.ambient_y_offset as f64,
                blur: (self.ambient_blur_radius + 1.0) as f64,
                spread: 0.0,
                color: self.ambient_color,
                is_inset: false,
            });
        }
        if self.directional_color.a > 0 {
            shadows.push(BoxShadow {
                offset_x: 0.0,
                offset_y: self.directional_y_offset as f64,
                blur: (self.directional_blur_radius + 1.0) as f64,
                spread: 0.0,
                color: self.directional_color,
                is_inset: false,
            });
        }
        shadows
    }
}
