//! Pictures.

use super::look::{Own, Size};
use super::{Level, Reader};
use crate::content::*;
use crate::edit::{Picture, ShapeLook};
use crate::exchange::picture_info;
use crate::html::data::{from_address, join};
use crate::html::tree::Element;
use crate::props::*;
use ferroui_openxml::units::{EMU_PER_INCH, EMU_PER_PIXEL, EMU_PER_TWIP};
use ferroui_openxml::{Element as Xml, Ns};

/// A picture that is in the document already.
#[derive(Clone, Copy, Debug)]
pub(super) struct Known {
    resource: u32,
    is_svg: bool,
    /// EMU; nothing where the data does not say it.
    width: i64,
    height: i64,
}

const EMU_PER_POINT: f64 = EMU_PER_INCH as f64 / 72.0;
/// Pictures are not wider than the text of a page.
const MAX_WIDTH: f64 = 468.0 * EMU_PER_POINT;
const MAX_HEIGHT: f64 = 648.0 * EMU_PER_POINT;

impl Reader<'_> {
    fn picture(&mut self, address: &str) -> Option<Known> {
        if let Some(known) = self.known_pictures.get(address) {
            return *known;
        }
        let found = from_address(address)
            .or_else(|| self.pictures.and_then(|get| get(&join(self.base, address))));
        let known = found
            .filter(|(data, _)| !data.is_empty())
            .and_then(|(data, kind)| {
                let info = picture_info(&data);
                let stated = kind
                    .split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                // What the data itself says is right.
                let kind = match &info {
                    Some(info) => info.content_type,
                    None if stated.starts_with("image/") => &stated,
                    None => return None,
                };
                Some(Known {
                    resource: self.document.add_picture(kind, data),
                    is_svg: kind == "image/svg+xml",
                    width: info.map_or(0, |info| info.width),
                    height: info.map_or(0, |info| info.height),
                })
            });
        // Addresses with data are long, and mostly named once.
        if address.len() < 2000 {
            self.known_pictures.insert(address.to_owned(), known);
        }
        known
    }

    pub(super) fn add_picture(&mut self, element: &Element<'_>, own: &Own, level: &Level) {
        let description = element.attr("alt").unwrap_or("").trim();
        let address = ["src", "data-src", "srcset"]
            .into_iter()
            .filter_map(|name| element.attr(name))
            .map(str::trim)
            .find(|address| !address.is_empty())
            .unwrap_or("");
        let address = if element.attr("src").is_none() && !address.starts_with("data:") {
            // The first of a list of the same picture in several sizes.
            address.split([',', ' ']).next().unwrap_or(address)
        } else {
            address
        };
        let is_dot =
            |size: Option<Size>| matches!(size, Some(Size::Points(points)) if points < 1.0);
        if is_dot(own.width) && is_dot(own.height) {
            // A point that only counts the readers.
            return;
        }
        let Some(known) = self.picture(address) else {
            if !description.is_empty() {
                self.add_text(description, level);
            }
            return;
        };
        let natural = (known.width as f64, known.height as f64);
        let usual = (96 * EMU_PER_PIXEL) as f64;
        let natural = if natural.0 > 0.0 && natural.1 > 0.0 {
            natural
        } else {
            (usual, usual)
        };
        let side = |size: Option<Size>, whole: f64| match size {
            Some(Size::Points(points)) if points > 0.0 => Some(points * EMU_PER_POINT),
            Some(Size::Percent(share)) if share > 0.0 && whole > 0.0 => {
                Some(share.min(100.0) / 100.0 * whole)
            }
            _ => None,
        };
        let ratio = natural.1 / natural.0;
        let (mut width, mut height) = match (side(own.width, MAX_WIDTH), side(own.height, 0.0)) {
            (Some(width), Some(height)) => (width, height),
            (Some(width), None) => (width, width * ratio),
            (None, Some(height)) => (height / ratio, height),
            (None, None) => natural,
        };
        if !self.kind.adds_spaces || own.width.is_none() {
            let scale = (MAX_WIDTH / width).min(MAX_HEIGHT / height).min(1.0);
            width *= scale;
            height *= scale;
        }
        let count = self.picture_count;
        self.picture_count += 1;
        let cut = self.cut(own, level, (width, height));
        if let Some((_, size)) = cut {
            (width, height) = size;
        }
        let limit = |size: f64| (size.round() as i64).clamp(1, 360_000 * 500);
        let mut drawing = Drawing::picture(&Picture {
            resource: known.resource,
            svg: known.is_svg.then_some(known.resource),
            width: limit(width),
            height: limit(height),
            name: format!("Picture {}", count + 1),
            description: description.to_owned(),
        });
        if let Some((crop, _)) = cut {
            drawing.set_crop(crop);
        }
        if own.rotation != 0 {
            drawing.set_rotation(own.rotation);
        }
        for (is_turned, across) in [(own.flip.0, true), (own.flip.1, false)] {
            if is_turned {
                drawing.flip(across);
            }
        }
        let float = own.float.or(level
            .look
            .cut
            .filter(|_| cut.is_some())
            .and_then(|cut| cut.float));
        let stated = own.frame.as_ref();
        if let Some(anchor) = stated.and_then(|frame| anchor_of(frame, own.is_behind, count)) {
            drawing.set_anchor(Some(&anchor));
        } else if let Some(is_right) = float {
            let space = |side: usize, usual: f64| {
                let points = own.margin[side].unwrap_or(usual).clamp(0.0, 100.0);
                (points * EMU_PER_POINT).round() as i64
            };
            drawing.set_anchor(Some(&Anchor {
                behind_text: false,
                order: count,
                locked: false,
                in_cell: true,
                allow_overlap: true,
                horizontal: (
                    HorizontalBase::Column,
                    Place::Align(if is_right {
                        AnchorAlign::Right
                    } else {
                        AnchorAlign::Left
                    }),
                ),
                vertical: (VerticalBase::Paragraph, Place::Offset(0)),
                wrap: TextWrap::Square(WrapSide::Both),
                distance: [space(3, 9.0), space(0, 0.0), space(1, 9.0), space(2, 0.0)],
                relative_width: None,
                relative_height: None,
            }));
        }
        let mut props = (*level.look.run).clone();
        props.shading = None;
        props.highlight = None;
        self.add_object(Object::Drawing(drawing), &props.into(), level);
    }

    /// The part of a picture that an element around it shows, in thousandths of a percent from
    /// each side, and its size.
    fn cut(
        &self,
        own: &Own,
        level: &Level,
        (width, height): (f64, f64),
    ) -> Option<([i32; 4], (f64, f64))> {
        let cut = level.look.cut?;
        let (left, top) = (own.margin[3]?, own.margin[0].unwrap_or(0.0));
        let [shown_width, shown_height] = [cut.width, cut.height].map(|side| side * EMU_PER_POINT);
        let (left, top) = (-left * EMU_PER_POINT, -top * EMU_PER_POINT);
        let share = |part: f64, whole: f64| (part / whole * 100_000.0).round() as i32;
        let crop = [
            share(left, width),
            share(top, height),
            share(width - left - shown_width, width),
            share(height - top - shown_height, height),
        ];
        crop.iter()
            .all(|side| (-90_000..=90_000).contains(side))
            .then_some((crop, (shown_width, shown_height)))
    }
}

/// An element that shows only a part of the picture in it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Cut {
    pub width: f64,
    pub height: f64,
    pub float: Option<bool>,
}

/// A box with text at the place that its element states.
pub(super) fn text_box(own: &Own, story: StoryId, number: u32) -> Drawing {
    let a = |local: &str| Xml::new(Ns::A, local);
    let solid = |[red, green, blue]: [u8; 3]| {
        let color = a("srgbClr").with_attr("val", format!("{red:02X}{green:02X}{blue:02X}"));
        a("solidFill").with_child(color)
    };
    let frame = own.frame.clone().unwrap_or_default();
    let fill = own.back.map_or_else(|| a("noFill"), solid);
    let line = match own.border(0).filter(Border::is_visible) {
        Some(border) => {
            let rgb = match border.color {
                Color::Rgb(rgb) => rgb,
                _ => [0; 3],
            };
            let width = i64::from(border.size) * EMU_PER_INCH / 72 / 8;
            a("ln")
                .with_attr("w", width.to_string())
                .with_child(solid(rgb))
        }
        None => a("ln").with_child(a("noFill")),
    };
    let look = ShapeLook {
        props: vec![fill, line],
        style: None,
        story: Some(story),
        fits_text: false,
        wraps: true,
        centered: false,
    };
    let emu = |twips: i32| i64::from(twips) * EMU_PER_TWIP;
    let size = (
        emu(frame.width.unwrap_or(2880).max(20)),
        emu(frame.height.unwrap_or(1440).max(20)),
    );
    let name = format!("Text Box {}", number + 1);
    let mut drawing = Drawing::shape("rect", size, &name, &look);
    if let Some(direction) = own.direction {
        crate::figures::set_direction(&mut drawing, direction);
    }
    if let Some(anchor) = anchor_of(&frame, own.is_behind, number) {
        drawing.set_anchor(Some(&anchor));
    }
    drawing
}

/// The place of a drawing that is stated as that of a frame.
fn anchor_of(frame: &Frame, behind_text: bool, order: u32) -> Option<Anchor> {
    let emu = |twips: i32| i64::from(twips) * EMU_PER_TWIP;
    let wrap = match frame.wrap? {
        FrameWrap::None => TextWrap::None,
        FrameWrap::NotBeside => TextWrap::TopBottom,
        _ => TextWrap::Square(WrapSide::Both),
    };
    let place = |at: Option<i32>, align: Option<AnchorAlign>| match align {
        Some(align) => Place::Align(align),
        None => Place::Offset(emu(at.unwrap_or(0))),
    };
    let beside = emu(frame.horizontal_space.unwrap_or(0));
    let above = emu(frame.vertical_space.unwrap_or(0));
    Some(Anchor {
        behind_text,
        order,
        locked: false,
        in_cell: true,
        allow_overlap: true,
        horizontal: (
            match frame.horizontal_anchor {
                Some(HorizontalAnchor::Page) => HorizontalBase::Page,
                Some(HorizontalAnchor::Margin) => HorizontalBase::Margin,
                _ => HorizontalBase::Column,
            },
            place(frame.x, frame.x_align),
        ),
        vertical: (
            match frame.vertical_anchor {
                Some(VerticalAnchor::Page) => VerticalBase::Page,
                Some(VerticalAnchor::Margin) => VerticalBase::Margin,
                _ => VerticalBase::Paragraph,
            },
            place(frame.y, frame.y_align),
        ),
        wrap,
        distance: [beside, above, beside, above],
        relative_width: None,
        relative_height: None,
    })
}
