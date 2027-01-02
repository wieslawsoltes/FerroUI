//! How the text of an equation looks: what the host says for all of it, and what single runs say.

use crate::model::{MathDefaults, Side};
use ferroui_drawingml::color::Rgba;
use ferroui_openxml::units::{half_points, hex_color, on_off};
use ferroui_openxml::{Element, Ns};
use std::sync::{Arc, LazyLock};

/// The look of a run.
#[derive(Clone, Debug, PartialEq)]
pub struct RunFormat {
    /// The em size in pixels. Scripts are smaller by what the font says.
    pub size: f64,
    pub color: Rgba,
    /// The font of text that is no mathematics.
    pub family: Arc<str>,
    /// These count for text that is no mathematics. Letters of an equation have the style of
    /// their run.
    pub is_bold: bool,
    pub is_italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// The colour behind the text.
    pub highlight: Option<Rgba>,
    /// The run is not shown and takes no room.
    pub is_hidden: bool,
}

impl RunFormat {
    pub fn new(size: f64, color: Rgba, family: &str) -> Self {
        Self {
            size,
            color,
            family: family.into(),
            is_bold: false,
            is_italic: false,
            underline: false,
            strike: false,
            highlight: None,
            is_hidden: false,
        }
    }
}

/// Resolves the properties that a run of an equation has in its document. Word and PowerPoint
/// have styles and themes for them, which this crate does not know.
pub trait Formats {
    /// The look of a run with the properties `w:rPr` or `a:rPr` over the look of its equation.
    fn resolve(&self, properties: &Element, base: &RunFormat) -> RunFormat;
}

/// The properties as they are, without styles and themes.
#[derive(Clone, Copy, Debug, Default)]
pub struct DirectFormats;

impl Formats for DirectFormats {
    fn resolve(&self, properties: &Element, base: &RunFormat) -> RunFormat {
        let mut format = base.clone();
        let color = |text: &str| {
            hex_color(text)
                .map(|[red, green, blue]| Rgba::from_rgb(u32::from_be_bytes([0, red, green, blue])))
        };
        if properties.ns == Ns::A {
            if let Some(size) = properties
                .attr("sz")
                .and_then(|size| size.parse::<f64>().ok())
            {
                format.size = pixels(size / 100.0);
            }
            let flag = |name: &str, own: bool| {
                properties
                    .attr(name)
                    .map_or(own, |value| on_off(Some(value)))
            };
            format.is_bold = flag("b", format.is_bold);
            format.is_italic = flag("i", format.is_italic);
            format.underline = properties
                .attr("u")
                .map_or(format.underline, |kind| kind != "none");
            format.strike = properties
                .attr("strike")
                .map_or(format.strike, |kind| kind != "noStrike");
            if let Some(own) = properties
                .path(Ns::A, &["solidFill", "srgbClr"])
                .and_then(|own| own.attr("val"))
            {
                format.color = color(own).unwrap_or(format.color);
            }
            if let Some(own) = properties
                .path(Ns::A, &["highlight", "srgbClr"])
                .and_then(|own| own.attr("val"))
            {
                format.highlight = color(own);
            }
            return format;
        }
        for child in properties.elements().filter(|child| child.ns == Ns::W) {
            let value = child.attr("val");
            match child.local.as_str() {
                "sz" => {
                    if let Some(size) = value.and_then(half_points) {
                        format.size = pixels(f64::from(size) / 2.0);
                    }
                }
                "color" => {
                    if let Some(own) = value.and_then(color) {
                        format.color = own;
                    }
                }
                "b" => format.is_bold = on_off(value),
                "i" => format.is_italic = on_off(value),
                "u" => format.underline = value != Some("none"),
                "strike" | "dstrike" => format.strike = on_off(value),
                "vanish" => format.is_hidden = on_off(value),
                "highlight" => format.highlight = value.and_then(highlight),
                "rFonts" => {
                    if let Some(family) = child.attr("ascii").or_else(|| child.attr("hAnsi")) {
                        format.family = family.into();
                    }
                }
                _ => {}
            }
        }
        format
    }
}

/// The pixels of a size in points, as far as it is one.
fn pixels(points: f64) -> f64 {
    points.clamp(1.0, 1638.0) * 96.0 / 72.0
}

fn highlight(name: &str) -> Option<Rgba> {
    let value = match name {
        "black" => 0x000000,
        "blue" => 0x0000FF,
        "cyan" => 0x00FFFF,
        "darkBlue" => 0x000080,
        "darkCyan" => 0x008080,
        "darkGray" => 0x808080,
        "darkGreen" => 0x008000,
        "darkMagenta" => 0x800080,
        "darkRed" => 0x800000,
        "darkYellow" => 0x808000,
        "green" => 0x00FF00,
        "lightGray" => 0xC0C0C0,
        "magenta" => 0xFF00FF,
        "red" => 0xFF0000,
        "white" => 0xFFFFFF,
        "yellow" => 0xFFFF00,
        _ => return None,
    };
    Some(Rgba::from_rgb(value))
}

/// What a layout needs beside the equations.
pub struct LayoutOptions<'a> {
    /// The look of text that says nothing itself.
    pub format: RunFormat,
    /// The font for mathematics. [`MathDefaults::font`] is taken when this is absent, and
    /// Cambria Math when both are.
    pub font: Option<Arc<str>>,
    pub defaults: &'a MathDefaults,
    pub formats: &'a dyn Formats,
    /// The room for equations on lines of their own, which are aligned in it and broken at its
    /// end. Equations in the text are broken only when this is finite.
    pub width: f64,
    /// Shows a dotted box for each empty argument, as an editor does.
    pub placeholders: bool,
    /// Shows what a tracked change deleted.
    pub deletions: bool,
}

/// The settings of a document that says nothing.
static DEFAULTS: LazyLock<MathDefaults> = LazyLock::new(MathDefaults::default);

impl LayoutOptions<'static> {
    /// Options with nothing but the look of the text.
    pub fn new(format: RunFormat) -> Self {
        Self {
            format,
            font: None,
            defaults: &DEFAULTS,
            formats: &DirectFormats,
            width: f64::INFINITY,
            placeholders: true,
            deletions: false,
        }
    }
}

/// The side a part of a stack is on, over or under the other one.
pub(crate) fn is_top(side: Option<Side>, usual: Side) -> bool {
    side.unwrap_or(usual) == Side::Top
}
