//! Borders and lengths in the units of the model.

use super::look::camel;
use crate::html::css::color::parse as color;
use crate::html::css::value::{length, words, Units};
use crate::props::{Border, BorderKind, Color};

pub(super) fn twips(points: f64) -> i32 {
    (points * 20.0).round().clamp(-31_680.0, 31_680.0) as i32
}

pub(super) fn half_points(points: f64) -> i32 {
    (points * 2.0).round().clamp(-3276.0, 3276.0) as i32
}

/// The border of one side as style sheets state it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Side {
    kind: Option<BorderKind>,
    /// Points.
    width: Option<f64>,
    /// Nothing stands for the colour of the text.
    color: Option<Option<[u8; 3]>>,
}

impl Side {
    /// A border as in `border: 1px solid red`. What is left out is as it was at the start.
    pub(super) fn parse(value: &str, units: Units) -> Self {
        let mut side = Self {
            kind: Some(BorderKind::Nil),
            ..Self::default()
        };
        for word in words(value) {
            if let Some(width) = width(word, units) {
                side.width = Some(width);
            } else if let Some(kind) = border_kind(word) {
                side.kind = Some(kind);
            } else {
                side.set("color", word, units);
            }
        }
        side
    }

    pub(super) fn set(&mut self, part: &str, value: &str, units: Units) {
        match part {
            "width" => self.width = width(value, units).or(self.width),
            "style" => self.kind = border_kind(value).or(self.kind),
            _ => match color(value) {
                Some((_, opacity)) if opacity <= 0.0 => self.kind = Some(BorderKind::Nil),
                Some(_) if matches!(value, "windowtext" | "black") => self.color = Some(None),
                Some((rgb, opacity)) => {
                    self.color = Some(Some(super::look::over(rgb, opacity, [255; 3])));
                }
                None => {}
            },
        }
    }

    pub(super) fn is_none(&self) -> bool {
        self.kind.is_none()
    }

    /// The border in the model; nothing where the style is not stated.
    pub(super) fn border(&self) -> Option<Border> {
        let kind = self.kind?;
        let width = self.width.unwrap_or(2.25);
        if kind == BorderKind::Nil || width <= 0.0 {
            return Some(Border::NONE);
        }
        // The width of a double line is that of both and the space between them.
        let width = match kind {
            BorderKind::Double => width / 3.0,
            _ => width,
        };
        let color = match self.color {
            Some(Some(rgb)) if rgb != [0; 3] => Color::Rgb(rgb),
            _ => Color::Auto,
        };
        Some(Border {
            kind,
            size: (width * 8.0).round().clamp(2.0, 96.0) as u16,
            color,
            ..Border::NONE
        })
    }
}

fn width(word: &str, units: Units) -> Option<f64> {
    match word {
        "thin" => Some(0.75),
        "medium" => Some(2.25),
        "thick" => Some(3.75),
        _ => length(word, units).filter(|width| *width >= 0.0),
    }
}

/// The kind of a border by its name in style sheets, those of Word among them.
pub(super) fn border_kind(name: &str) -> Option<BorderKind> {
    let name = name.to_ascii_lowercase();
    Some(match &*name {
        "none" | "hidden" => BorderKind::Nil,
        "solid" => BorderKind::Single,
        "groove" => BorderKind::ThreeDEngrave,
        "ridge" => BorderKind::ThreeDEmboss,
        "nil" | "single" => return None,
        name => return BorderKind::parse(&camel(name)),
    })
}
