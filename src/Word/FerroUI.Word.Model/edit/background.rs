//! What the pages have behind their text, for the screen: a color, a gradient, a pattern or a
//! picture.

use super::{Action, Editor};
use crate::Document;
use ferroui_openxml::units::{format_hex_color, hex_color};
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

/// What all pages have behind their text.
#[derive(Clone, Debug, PartialEq)]
pub enum PageFill {
    Color([u8; 3]),
    Gradient(PageGradient),
    Pattern(PagePattern),
    Picture(PagePicture),
}

/// Colors that go over into each other.
#[derive(Clone, Debug, PartialEq)]
pub struct PageGradient {
    /// The places of the colors from 0 to 1. There are at least two.
    pub colors: Vec<(f64, [u8; 3])>,
    pub direction: GradientDirection,
    pub order: GradientOrder,
}

/// The lines along which a gradient has one color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GradientDirection {
    Horizontal,
    Vertical,
    DiagonalUp,
    DiagonalDown,
    Corner,
    Center,
}

/// The way the colors of a gradient are in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GradientOrder {
    /// From the top or the left, or from the corner at the top left, or from the center.
    Forward,
    /// The other way. From a corner it is the one at the top right.
    Backward,
    /// From two sides, with the last color in the middle. From a corner it is the one at the
    /// bottom left, and with a center it is as the other way.
    Inward,
    /// From the middle to two sides. From a corner it is the one at the bottom right.
    Outward,
}

/// Dots in two colors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagePattern {
    pub name: String,
    /// The 8 rows from the top, 8 dots each from the highest bit: a set bit is a dot in the
    /// color in front.
    pub rows: [u8; 8],
    pub front: [u8; 3],
    pub back: [u8; 3],
}

/// A picture behind the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PagePicture {
    /// The index of its data, from [`Document::add_picture`].
    pub resource: u32,
    pub name: String,
    /// The picture in its size again and again, and not as large as the page.
    pub is_tiled: bool,
}

/// The size of the head of a picture with two colors: that of the file, that of the picture and
/// the two colors.
const BITMAP_HEAD: usize = 14 + 40 + 8;

impl PagePattern {
    /// The dots as a bitmap, where those in front are black.
    fn bitmap(&self) -> Vec<u8> {
        let size = BITMAP_HEAD + 8 * 4;
        let mut data = Vec::with_capacity(size);
        data.extend_from_slice(b"BM");
        for number in [size as u32, 0, BITMAP_HEAD as u32, 40, 8, 8] {
            data.extend_from_slice(&number.to_le_bytes());
        }
        // One plane with one bit for a dot.
        data.extend_from_slice(&[1, 0, 1, 0]);
        // It is not packed, and a dot is as large as one on a screen with 96 dots an inch.
        for number in [0, 32, 3780, 3780, 2, 2, 0x00FF_FFFF, 0] {
            data.extend_from_slice(&u32::to_le_bytes(number));
        }
        // The last row is the first one.
        for row in self.rows.iter().rev() {
            data.extend_from_slice(&[*row, 0, 0, 0]);
        }
        data
    }

    /// The dots of a bitmap that [`bitmap`](Self::bitmap) made.
    fn rows_of(data: &[u8]) -> Option<[u8; 8]> {
        let sample = Self {
            name: String::new(),
            rows: [0; 8],
            front: [0; 3],
            back: [0; 3],
        };
        let head = &sample.bitmap()[..BITMAP_HEAD];
        let rows = data.strip_prefix(head).filter(|rows| rows.len() == 32)?;
        let mut all = [0; 8];
        for (row, bytes) in all.iter_mut().rev().zip(rows.chunks(4)) {
            *row = bytes[0];
        }
        Some(all)
    }
}

fn vml_color(color: [u8; 3]) -> String {
    format!("#{}", format_hex_color(color).to_ascii_lowercase())
}

impl PageGradient {
    /// The angle of the language for drawings of older files, and whether the gradient begins at
    /// its second end there.
    fn turn(&self) -> (Option<&'static str>, bool) {
        match self.direction {
            GradientDirection::Horizontal => (None, true),
            GradientDirection::Vertical => (Some("-90"), false),
            GradientDirection::DiagonalUp => (Some("-135"), false),
            GradientDirection::DiagonalDown => (Some("-45"), true),
            GradientDirection::Corner | GradientDirection::Center => (None, false),
        }
    }

    fn element(&self) -> Element {
        use {GradientDirection as Direction, GradientOrder as Order};
        let first = self.colors.first().map_or([0xFF; 3], |(_, color)| *color);
        let last = self.colors.last().map_or(first, |(_, color)| *color);
        let mut fill = Element::new(Ns::V, "fill").with_attr("color2", vml_color(last));
        let (angle, turned) = self.turn();
        if let Some(angle) = angle {
            fill = fill.with_attr("angle", angle);
        }
        if self.colors.len() > 2 {
            let stops = self.colors.iter().map(|(place, color)| {
                let place = match *place {
                    place if place <= 0.0 => "0".to_owned(),
                    place if place >= 1.0 => "1".to_owned(),
                    place => format!("{}f", (place * 65536.0).round() as i32),
                };
                format!("{place} {}", vml_color(*color))
            });
            let stops: Vec<String> = stops.collect();
            fill = fill
                .with_attr("colors", stops.join(";"))
                .with_attr("method", "none");
        }
        let focus = match (self.direction, self.order) {
            (Direction::Corner, _) => Some("100%"),
            (Direction::Center, Order::Forward | Order::Outward) => Some("100%"),
            (Direction::Center, _) => None,
            (_, Order::Forward) => turned.then_some("100%"),
            (_, Order::Backward) => (!turned).then_some("100%"),
            // A gradient that is turned by more than half a turn is inside out.
            (Direction::Horizontal, Order::Inward) => Some("50%"),
            (Direction::Horizontal, Order::Outward) => Some("-50%"),
            (_, Order::Inward) => Some("-50%"),
            (_, Order::Outward) => Some("50%"),
        };
        if let Some(focus) = focus {
            fill = fill.with_attr("focus", focus);
        }
        let place = match (self.direction, self.order) {
            (Direction::Center, _) => ".5,.5",
            (Direction::Corner, Order::Forward) => "",
            (Direction::Corner, Order::Backward) => "1",
            (Direction::Corner, Order::Inward) => ",1",
            (Direction::Corner, Order::Outward) => "1,1",
            _ => return fill.with_attr("type", "gradient"),
        };
        if !place.is_empty() {
            fill = fill.with_attr("focusposition", place);
        }
        fill.with_attr("focussize", "")
            .with_attr("type", "gradientRadial")
    }

    fn read(first: [u8; 3], fill: &Element) -> Option<Self> {
        let color = |text: &str| {
            let known = text.split('[').next()?.trim().strip_prefix('#')?;
            hex_color(known)
        };
        let place = |text: &str| match text.strip_suffix('f') {
            Some(number) => Some(number.parse::<f64>().ok()? / 65536.0),
            None => text.parse().ok(),
        };
        let colors = match fill.attr("colors") {
            Some(stops) => stops
                .split(';')
                .map(|stop| {
                    let (at, value) = stop.trim().split_once(' ')?;
                    Some((place(at)?, color(value)?))
                })
                .collect::<Option<Vec<_>>>()?,
            None => vec![(0.0, first), (1.0, color(fill.attr("color2")?)?)],
        };
        // What it says is known by writing each one that there can be.
        use {GradientDirection as Direction, GradientOrder as Order};
        let directions = [
            Direction::Horizontal,
            Direction::Vertical,
            Direction::DiagonalUp,
            Direction::DiagonalDown,
            Direction::Corner,
            Direction::Center,
        ];
        let orders = [
            Order::Forward,
            Order::Backward,
            Order::Inward,
            Order::Outward,
        ];
        let all = directions
            .into_iter()
            .flat_map(|direction| orders.map(|order| (direction, order)));
        all.map(|(direction, order)| Self {
            colors: colors.clone(),
            direction,
            order,
        })
        .find(|gradient| {
            let element = gradient.element();
            ["type", "angle", "focus", "focusposition"]
                .iter()
                .all(|name| element.attr(name) == fill.attr(name))
        })
    }
}

impl Document {
    /// What the pages have behind their text. `None` is for nothing, and for what other programs
    /// made in a way that [`PageFill`] does not have; [`Document::background`] is then there.
    pub fn page_fill(&self) -> Option<PageFill> {
        let background = self.background.as_ref()?;
        let color = hex_color(background.attr("color")?)?;
        let Some(fill) = background
            .child(Ns::V, "background")
            .and_then(|shape| shape.child(Ns::V, "fill"))
        else {
            return Some(PageFill::Color(color));
        };
        let kind = fill.attr("type").unwrap_or_default();
        if kind.starts_with("gradient") {
            return PageGradient::read(color, fill).map(PageFill::Gradient);
        }
        let resource: u32 = fill.attr_ns(Ns::R, "id")?.parse().ok()?;
        let name = fill.attr_ns(Ns::O, "title").unwrap_or_default().to_owned();
        if kind != "pattern" {
            return Some(PageFill::Picture(PagePicture {
                resource,
                name,
                is_tiled: kind == "tile",
            }));
        }
        let (data, _) = self.resource_data(resource)?;
        let back = fill.attr("color2").and_then(hex_color);
        Some(PageFill::Pattern(PagePattern {
            name,
            rows: PagePattern::rows_of(&data)?,
            front: color,
            back: back.unwrap_or([0xFF; 3]),
        }))
    }
}

impl Editor {
    /// Gives the pages something behind their text on the screen, or takes it away.
    pub fn set_page_fill(&mut self, fill: Option<&PageFill>) -> bool {
        self.change_document(Action::Section, |document| {
            document.background = fill.map(|fill| Arc::new(element_of(document, fill)));
            let settings = Arc::make_mut(&mut document.settings);
            settings.set_flag("displayBackgroundShape", fill.is_some());
        })
    }

    /// Gives the pages a color on the screen, or takes it away.
    pub fn set_background(&mut self, color: Option<[u8; 3]>) -> bool {
        self.set_page_fill(color.map(PageFill::Color).as_ref())
    }
}

fn element_of(document: &mut Document, fill: &PageFill) -> Element {
    let picture = |resource: u32, name: &str| {
        Element::new(Ns::V, "fill")
            .with_attr_ns(Ns::R, "id", resource.to_string())
            .with_attr_ns(Ns::O, "title", name)
    };
    let (color, inner) = match fill {
        PageFill::Color(color) => (*color, None),
        PageFill::Gradient(gradient) => {
            let first = gradient.colors.first();
            (
                first.map_or([0xFF; 3], |(_, color)| *color),
                Some(gradient.element()),
            )
        }
        PageFill::Pattern(pattern) => {
            let resource = document.add_picture("image/bmp", pattern.bitmap());
            let element = picture(resource, &pattern.name)
                .with_attr("color2", vml_color(pattern.back))
                .with_attr("type", "pattern");
            (pattern.front, Some(element))
        }
        PageFill::Picture(own) => {
            let kind = if own.is_tiled { "tile" } else { "frame" };
            let element = picture(own.resource, &own.name)
                .with_attr("recolor", "t")
                .with_attr("type", kind);
            ([0xFF; 3], Some(element))
        }
    };
    let background =
        Element::new(Ns::W, "background").with_attr_ns(Ns::W, "color", format_hex_color(color));
    let Some(inner) = inner else {
        return background;
    };
    let shape = Element::new(Ns::V, "background")
        .with_attr("id", "_x0000_s1025")
        .with_attr_ns(Ns::O, "bwmode", "white")
        .with_attr("fillcolor", vml_color(color))
        .with_child(inner);
    background.with_child(shape)
}
