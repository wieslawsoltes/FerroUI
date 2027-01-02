//! How the shapes look: the style and the colors of their labels, resolved with the styles of the
//! theme, as Office writes them into the drawing of a diagram.

use crate::model::{ColorList, ColorMethod, ColorsDefinition, HueDirection, StyleDefinition};
use ferroui_drawingml::color::{ColorBase, DrawingColor, Rgba, SchemeColor, TransformKind};
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{
    Geometry, ShapeProperties, ShapeStyle, StyleReference, ThemeContext,
};
use std::sync::Arc;

/// Where a shape is among those with its label.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LabelPlace {
    pub index: usize,
    pub count: usize,
}

/// The color of a list for a shape.
pub(crate) fn color_at(
    list: &ColorList,
    place: LabelPlace,
    theme: &ThemeContext<'_>,
) -> Option<DrawingColor> {
    let count = list.colors.len();
    let first = list.colors.first()?;
    if count == 1 {
        return Some(first.clone());
    }
    match list.method {
        ColorMethod::Repeat => Some(list.colors[place.index % count].clone()),
        // To the last color and back to the first one.
        ColorMethod::Cycle => {
            // The last shape is next to the first one again, so that the way back ends one further.
            let part = place.index as f64 / place.count.max(1) as f64;
            Some(between(list, 1.0 - (2.0 * part - 1.0).abs(), theme))
        }
        ColorMethod::Span => {
            let part = place.index as f64 / place.count.saturating_sub(1).max(1) as f64;
            Some(between(list, part, theme))
        }
    }
}

/// The color at a part of the way from the first to the last one of a list with several colors.
fn between(list: &ColorList, part: f64, theme: &ThemeContext<'_>) -> DrawingColor {
    let count = list.colors.len();
    let part = part.clamp(0.0, 1.0) * (count - 1) as f64;
    let from = (part.floor() as usize).min(count - 2);
    let part = part - from as f64;
    let mut color = list.colors[from].clone();
    if part == 0.0 {
        return color;
    }
    if part == 1.0 {
        return list.colors[from + 1].clone();
    }
    let (one, two) = (
        theme.resolve(&list.colors[from]),
        theme.resolve(&list.colors[from + 1]),
    );
    let (one_hsl, two_hsl) = (to_hsl(one), to_hsl(two));
    // Office goes straight from one number to the other, and not the shorter way around.
    let mut hue = two_hsl.0 - one_hsl.0;
    if list.direction == HueDirection::Counterclockwise && hue > 0.0 {
        hue -= 360.0;
    }
    let mut add = |kind, value: f64, unit: f64| {
        let value = (value * part * unit).round() as i32;
        if value != 0 {
            color = color.clone().with(kind, value);
        }
    };
    // The saturation is first: a gray has no hue that could be changed.
    add(
        TransformKind::SaturationOffset,
        two_hsl.1 - one_hsl.1,
        100_000.0,
    );
    add(TransformKind::HueOffset, hue, 60_000.0);
    add(
        TransformKind::LuminanceOffset,
        two_hsl.2 - one_hsl.2,
        100_000.0,
    );
    add(TransformKind::AlphaOffset, two.alpha - one.alpha, 100_000.0);
    color
}

/// The hue in degrees, the saturation and the luminance of a color.
fn to_hsl(color: Rgba) -> (f64, f64, f64) {
    let Rgba {
        red, green, blue, ..
    } = color;
    let (high, low) = (red.max(green).max(blue), red.min(green).min(blue));
    let chroma = high - low;
    let luminance = (high + low) / 2.0;
    if chroma <= 0.0 {
        return (0.0, 0.0, luminance);
    }
    let sector = if high == red {
        ((green - blue) / chroma).rem_euclid(6.0)
    } else if high == green {
        (blue - red) / chroma + 2.0
    } else {
        (red - green) / chroma + 4.0
    };
    (
        sector * 60.0,
        chroma / (1.0 - (2.0 * luminance - 1.0).abs()).max(1e-9),
        luminance,
    )
}

/// Puts the color of a shape in the place of the placeholder of a style of the theme.
fn replace(color: &mut DrawingColor, by: &DrawingColor) {
    if matches!(color.base, ColorBase::Scheme(SchemeColor::Placeholder)) {
        let own = std::mem::take(&mut color.transforms);
        *color = by.clone();
        color.transforms.extend(own);
    }
}

fn colored_fill(mut fill: Fill, by: &DrawingColor) -> Fill {
    match &mut fill {
        Fill::Solid(color) => replace(color, by),
        Fill::Gradient(gradient) => {
            gradient
                .stops
                .iter_mut()
                .for_each(|stop| replace(&mut stop.color, by));
        }
        Fill::Pattern(pattern) => {
            replace(&mut pattern.foreground, by);
            replace(&mut pattern.background, by);
        }
        _ => {}
    }
    fill
}

fn colored_line(line: &Line, by: &DrawingColor) -> Line {
    let mut line = line.clone();
    line.fill = line.fill.map(|fill| colored_fill(fill, by));
    line
}

fn colored_effects(effects: &Effects, by: &DrawingColor) -> Effects {
    let mut effects = effects.clone();
    if let Some(shadow) = &mut effects.outer_shadow {
        replace(&mut shadow.color, by);
    }
    if let Some(shadow) = &mut effects.inner_shadow {
        replace(&mut shadow.color, by);
    }
    if let Some(glow) = &mut effects.glow {
        replace(&mut glow.0, by);
    }
    effects
}

/// What the shapes of a diagram take their look from.
#[derive(Clone, Copy)]
pub(crate) struct Looks<'a> {
    pub style: &'a StyleDefinition,
    pub colors: &'a ColorsDefinition,
    pub theme: ThemeContext<'a>,
}

impl Looks<'_> {
    /// The properties and the style of a shape with a label. What the user said about the shape
    /// (`own`) counts first.
    pub fn of(
        &self,
        label: &str,
        place: LabelPlace,
        geometry: Option<Geometry>,
        hides_geometry: bool,
        is_line: bool,
        own: Option<&ShapeProperties>,
    ) -> (ShapeProperties, ShapeStyle) {
        let found = self.style.label(label);
        let base = found.map_or_else(crate::model::plain_style, |label| label.style.clone());
        let colors = self.colors.label(label);
        // Black is what the style parts of Office have where the colors come from the other part.
        let color = |list: fn(&crate::model::LabelColors) -> &ColorList,
                     reference: &StyleReference| {
            colors
                .and_then(|colors| color_at(list(colors), place, &self.theme))
                .or_else(|| reference.color.clone())
                .unwrap_or_else(|| DrawingColor::rgb(0))
        };
        let formats = &self.theme.theme.formats;
        let mut properties = ShapeProperties {
            geometry,
            ..ShapeProperties::default()
        };
        if hides_geometry {
            properties.fill = Some(Fill::None);
            properties.line = Some(Arc::new(Line::none()));
        } else {
            let fill = color(|colors| &colors.fill, &base.fill);
            properties.fill = Some(match formats.fill(base.fill.index) {
                Some(known) if !is_line => colored_fill(known.clone(), &fill),
                _ => Fill::None,
            });
            let line = color(|colors| &colors.line, &base.line);
            properties.line = Some(Arc::new(match formats.line(base.line.index) {
                Some(known) => colored_line(known, &line),
                None => Line::none(),
            }));
            let effect = color(|colors| &colors.effect, &base.effect);
            let themed = formats.effect(base.effect.index);
            properties.effects = Some(Arc::new(
                themed
                    .map(|style| colored_effects(&style.effects, &effect))
                    .unwrap_or_default(),
            ));
            let label = found.filter(|_| !is_line);
            properties.scene = label
                .and_then(|label| label.scene.clone())
                .or_else(|| themed.and_then(|style| style.scene.clone()));
            properties.shape = label
                .and_then(|label| label.shape.clone())
                .filter(|shape| !shape.is_flat() || shape.material.is_some())
                .or_else(|| themed.and_then(|style| style.shape.clone()));
            if properties.shape.is_none() {
                properties.scene = None;
            }
        }
        if let Some(own) = own {
            if own.fill.is_some() {
                properties.fill.clone_from(&own.fill);
            }
            if let Some(line) = &own.line {
                let mut line = Line::clone(line);
                line.inherit(properties.line.as_deref().unwrap_or(&Line::default()));
                properties.line = Some(Arc::new(line));
            }
            if own.effects.is_some() {
                properties.effects.clone_from(&own.effects);
            }
            if own.geometry.is_some() && properties.geometry.is_some() && !is_line {
                properties.geometry.clone_from(&own.geometry);
            }
            if own.scene.is_some() {
                properties.scene.clone_from(&own.scene);
            }
            if own.shape.is_some() {
                properties.shape.clone_from(&own.shape);
            }
        }
        // Everything but the text is said by the properties. The references only tell where it
        // came from, as in the files of Office.
        let black = || {
            DrawingColor::from(ColorBase::LinearRgb {
                red: 0,
                green: 0,
                blue: 0,
            })
        };
        let reference = |from: &StyleReference| StyleReference::new(from.index, black());
        let text = colors.and_then(|colors| color_at(&colors.text_fill, place, &self.theme));
        let style = ShapeStyle {
            line: reference(&base.line),
            fill: reference(&base.fill),
            effect: reference(&base.effect),
            font: base.font,
            font_color: text.or(base.font_color),
        };
        (properties, style)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_drawingml::color::ColorMap;
    use ferroui_drawingml::theme::Theme;

    #[test]
    fn colors_go_to_the_last_one_and_back() {
        let gray = |part: u8| DrawingColor::rgb(u32::from(part) * 0x1_0101);
        let list = ColorList {
            method: ColorMethod::Cycle,
            colors: vec![gray(0), gray(255)],
            direction: HueDirection::Clockwise,
        };
        let (theme, map) = (Theme::office(), ColorMap::default());
        let context = ThemeContext {
            theme: &theme,
            map: &map,
        };
        let of = |index, count| color_at(&list, LabelPlace { index, count }, &context).unwrap();
        assert_eq!([of(0, 4), of(2, 4)], [gray(0), gray(255)]);
        assert_eq!(of(1, 4), of(3, 4));
        // The way back ends at the first shape, and not at the last one.
        assert_eq!(of(1, 2), gray(255));
        assert_eq!(of(1, 3), of(2, 3));
        assert_eq!(of(0, 1), gray(0));
    }
}
