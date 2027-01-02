//! What the model reads from the element of a drawing: its size, and where it floats.

use super::W;
use crate::content::*;
use crate::props::AnchorAlign;
use crate::{Document, Str};
use ferroui_openxml::units::{on_off, EMU_PER_POINT, EMU_PER_TWIP};
use ferroui_openxml::{compatibility, Element, Ns};
use std::sync::Arc;

/// In the identifiers of a diagram, the resource with its shapes. A file has only its relationship,
/// which is not where the others are, so the model keeps it with them.
pub(crate) const DIAGRAM_DRAWING: &str = "drawing";

pub(crate) fn drawing_attribute(attribute: &ferroui_openxml::xml::Attribute) -> bool {
    attribute.ns == Ns::R && &*attribute.local == DIAGRAM_DRAWING
}

impl Document {
    /// The shapes that a diagram was saved with, from its identifiers (`dgm:relIds`): the name of
    /// their part, and what is in it.
    pub fn diagram_shapes(&self, ids: &Element) -> Option<(&str, Element)> {
        let index = ids.attr_ns(Ns::R, DIAGRAM_DRAWING)?;
        let resource = self.resources.of_attribute(index)?;
        let part = self.package.part(&resource.target)?;
        Some((&resource.target, part.element().ok()?))
    }
}

impl Drawing {
    /// Reads a drawing. Its relationships have to be resources of the document, and its text
    /// boxes stories.
    pub fn from_element(element: Element, stories: Vec<StoryId>) -> Self {
        let mut drawing = Self {
            element: Arc::default(),
            width: 0,
            height: 0,
            effects: [0; 4],
            anchor: None,
            name: Str::default(),
            description: Str::default(),
            hidden: false,
            stories,
        };
        match drawing_content(&element) {
            Some(content) if &*content.local == "drawing" => drawing.read_drawing(content),
            Some(content) => drawing.read_vml(content),
            None => {}
        }
        drawing.element = Arc::new(element);
        drawing
    }

    fn read_drawing(&mut self, element: &Element) {
        let Some(place) = element.elements().next() else {
            return;
        };
        let size = |name: &str| {
            place
                .child(Ns::WP, "extent")
                .and_then(|extent| int(extent, name))
                .unwrap_or(0)
                .max(0)
        };
        self.width = size("cx");
        self.height = size("cy");
        if let Some(effects) = place.child(Ns::WP, "effectExtent") {
            self.effects = ["l", "t", "r", "b"].map(|side| int(effects, side).unwrap_or(0));
        }
        if let Some(props) = place.child(Ns::WP, "docPr") {
            self.hidden = on_off(Some(props.attr("hidden").unwrap_or("0")));
            self.name = props.attr("name").unwrap_or_default().into();
            self.description = props
                .attr("descr")
                .or_else(|| props.attr("title"))
                .unwrap_or_default()
                .into();
        }
        if &*place.local == "anchor" {
            self.anchor = Some(Arc::new(read_anchor(place)));
        }
    }

    /// The form of older programs: a shape with its place in a style attribute.
    fn read_vml(&mut self, element: &Element) {
        let twips = |name: &str| int(element, name).map(|twips| twips * EMU_PER_TWIP);
        self.width = twips("dxaOrig").unwrap_or(0);
        self.height = twips("dyaOrig").unwrap_or(0);
        let Some(shape) = element
            .elements()
            .find(|child| child.ns == Ns::V && &*child.local != "shapetype")
        else {
            return;
        };
        self.description = shape.attr("alt").unwrap_or_default().into();
        self.name = shape.attr("id").unwrap_or_default().into();
        let style = VmlStyle::new(shape.attr("style").unwrap_or_default());
        self.hidden = style.get("visibility") == Some("hidden");
        self.width = style.length("width").unwrap_or(self.width);
        self.height = style.length("height").unwrap_or(self.height);
        if let (None, "line", Some(from), Some(to)) = (
            style.get("width"),
            &*shape.local,
            shape.attr("from"),
            shape.attr("to"),
        ) {
            // A line says its ends, and its box follows from them.
            let end = |list: &str| {
                let mut parts = list.split(',').map(|part| vml_length(part).unwrap_or(0));
                (parts.next().unwrap_or(0), parts.next().unwrap_or(0))
            };
            let (from, to) = (end(from), end(to));
            self.width = (to.0 - from.0).abs();
            self.height = (to.1 - from.1).abs();
            let mut anchor = vml_anchor(shape, &style);
            let offset = |place: &mut Place, at: i64| {
                if let Place::Offset(offset) = place {
                    *offset += at;
                }
            };
            offset(&mut anchor.horizontal.1, from.0.min(to.0));
            offset(&mut anchor.vertical.1, from.1.min(to.1));
            self.anchor = Some(Arc::new(anchor));
            return;
        }
        if style.get("position") == Some("absolute") {
            self.anchor = Some(Arc::new(vml_anchor(shape, &style)));
        }
    }
}

/// The `w:drawing`, `w:pict` or `w:object` that is shown.
pub fn drawing_content(element: &Element) -> Option<&Element> {
    if element.is(Ns::MC, "AlternateContent") {
        return compatibility::select(element, super::read::understands)?
            .elements()
            .find_map(drawing_content);
    }
    (element.ns == W).then_some(element)
}

fn int(element: &Element, name: &str) -> Option<i64> {
    let text = element.attr(name)?;
    text.parse()
        .ok()
        .or_else(|| text.parse::<f64>().ok().map(|value| value as i64))
}

fn read_anchor(element: &Element) -> Anchor {
    let on = |name: &str, usual: bool| {
        element
            .attr(name)
            .map_or(usual, |value| on_off(Some(value)))
    };
    let place = |local: &str| {
        // Word writes a share of the page with another place for programs that do not know it.
        let position = element.child(Ns::WP, local).or_else(|| {
            let choices = element
                .elements()
                .filter(|child| child.is(Ns::MC, "AlternateContent"));
            let mut chosen = choices.filter_map(|child| {
                compatibility::select(child, super::read::understands)?.child(Ns::WP, local)
            });
            chosen.next()
        });
        let base = position
            .and_then(|position| position.attr("relativeFrom"))
            .unwrap_or_default();
        let content = position.and_then(|position| position.elements().next());
        let text = content.map(Element::text).unwrap_or_default();
        let place = match content.map(|content| &*content.local) {
            Some("align") => AnchorAlign::parse(text.trim()).map_or(Place::Offset(0), Place::Align),
            Some("pctPosHOffset" | "pctPosVOffset") => {
                // In thousandths of a percent, or with its sign.
                let text = text.trim();
                let share = text.strip_suffix('%').map(str::parse::<f64>);
                Place::Percent(match share {
                    Some(share) => (share.unwrap_or(0.0) * 1_000.0) as i32,
                    None => text.parse().unwrap_or(0),
                })
            }
            _ => Place::Offset(text.trim().parse::<f64>().unwrap_or(0.0) as i64),
        };
        (base, place)
    };
    let (horizontal, x) = place("positionH");
    let (vertical, y) = place("positionV");
    // A simple position is one from the edges of the page.
    let simple = on("simplePos", false)
        .then(|| element.child(Ns::WP, "simplePos"))
        .flatten();
    let simple = simple.and_then(|position| Some((int(position, "x")?, int(position, "y")?)));
    let relative = |local: &str, value: &str| {
        let size = element.child(Ns::WP14, local)?;
        let base = size.attr("relativeFrom")?.into();
        let share = size.child(Ns::WP14, value)?.text().trim().parse().ok()?;
        (share > 0).then_some((base, share))
    };
    Anchor {
        behind_text: on("behindDoc", false),
        order: int(element, "relativeHeight")
            .unwrap_or(0)
            .clamp(0, i64::from(u32::MAX)) as u32,
        locked: on("locked", false),
        in_cell: on("layoutInCell", true),
        allow_overlap: on("allowOverlap", true),
        horizontal: match simple {
            Some((x, _)) => (HorizontalBase::Page, Place::Offset(x)),
            None => (
                HorizontalBase::parse(horizontal).unwrap_or(HorizontalBase::Column),
                x,
            ),
        },
        vertical: match simple {
            Some((_, y)) => (VerticalBase::Page, Place::Offset(y)),
            None => (
                VerticalBase::parse(vertical).unwrap_or(VerticalBase::Paragraph),
                y,
            ),
        },
        wrap: read_wrap(element),
        distance: ["distL", "distT", "distR", "distB"].map(|name| int(element, name).unwrap_or(0)),
        relative_width: relative("sizeRelH", "pctWidth"),
        relative_height: relative("sizeRelV", "pctHeight"),
    }
}

fn read_wrap(element: &Element) -> TextWrap {
    let wrap = element
        .elements()
        .find(|child| child.ns == Ns::WP && child.local.starts_with("wrap"));
    let Some(wrap) = wrap else {
        return TextWrap::None;
    };
    let side = wrap
        .attr("wrapText")
        .and_then(WrapSide::parse)
        .unwrap_or(WrapSide::Both);
    match &*wrap.local {
        "wrapSquare" => TextWrap::Square(side),
        "wrapTight" | "wrapThrough" => {
            let points = wrap
                .child(Ns::WP, "wrapPolygon")
                .into_iter()
                .flat_map(Element::elements);
            let contour = points
                .filter_map(|point| Some((int(point, "x")? as i32, int(point, "y")? as i32)))
                .collect();
            TextWrap::Tight {
                side,
                through: &*wrap.local == "wrapThrough",
                contour,
            }
        }
        "wrapTopAndBottom" => TextWrap::TopBottom,
        _ => TextWrap::None,
    }
}

/// The declarations of a style attribute of VML.
pub struct VmlStyle<'s>(Vec<(&'s str, &'s str)>);

impl<'s> VmlStyle<'s> {
    pub fn new(style: &'s str) -> Self {
        Self(
            style
                .split(';')
                .filter_map(|part| part.split_once(':'))
                .map(|(name, value)| (name.trim(), value.trim()))
                .collect(),
        )
    }

    pub fn get(&self, name: &str) -> Option<&'s str> {
        self.0
            .iter()
            .rev()
            .find(|(known, _)| known.eq_ignore_ascii_case(name))
            .map(|(_, value)| *value)
    }

    /// A length in EMU. One without a unit is in EMU in the margins and in pixels elsewhere; the
    /// word processor always writes units.
    pub fn length(&self, name: &str) -> Option<i64> {
        vml_length(self.get(name)?)
    }
}

fn vml_length(value: &str) -> Option<i64> {
    let value = value.trim();
    let digits = value
        .find(|char: char| char.is_ascii_alphabetic() || char == '%')
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(digits);
    let number: f64 = number.trim().parse().ok()?;
    let points = match unit {
        "pt" => number,
        "in" => number * 72.0,
        "cm" => number * 72.0 / 2.54,
        "mm" => number * 7.2 / 2.54,
        "pc" | "pi" => number * 12.0,
        "px" | "" => number * 0.75,
        _ => return None,
    };
    Some((points * EMU_PER_POINT as f64).round() as i64)
}

/// The height of an object behind the text in newer drawings less its `z-index`.
const BEHIND: i64 = 0x1E00_0000;

fn vml_anchor(shape: &Element, style: &VmlStyle<'_>) -> Anchor {
    // Shares are in tenths of a percent here, and in thousandths in newer drawings.
    let share = |name: &str| style.get(name)?.parse::<i32>().ok()?.checked_mul(100);
    let axis = |name: &str, side: &str, share_name: &str| {
        let align = style.get(&format!("mso-position-{name}"));
        if let Some(align) = align.and_then(AnchorAlign::parse) {
            return Place::Align(align);
        }
        if let Some(share) = share(share_name) {
            return Place::Percent(share);
        }
        let length = |name: &str| style.length(name).unwrap_or(0);
        Place::Offset(length(&format!("margin-{side}")) + length(side))
    };
    let relative = |size: &str| {
        let share = share(&format!("mso-{size}-percent")).filter(|share| *share > 0)?;
        let base = match style.get(&format!("mso-{size}-relative")).unwrap_or("page") {
            "left-margin-area" => "leftMargin",
            "right-margin-area" => "rightMargin",
            "top-margin-area" => "topMargin",
            "bottom-margin-area" => "bottomMargin",
            "inner-margin-area" => "insideMargin",
            "outer-margin-area" => "outsideMargin",
            base => base,
        };
        Some((base.into(), share))
    };
    let horizontal = match style.get("mso-position-horizontal-relative") {
        Some("margin") => HorizontalBase::Margin,
        Some("page") => HorizontalBase::Page,
        Some("char") => HorizontalBase::Character,
        Some("left-margin-area") => HorizontalBase::LeftMargin,
        Some("right-margin-area") => HorizontalBase::RightMargin,
        _ => HorizontalBase::Column,
    };
    let vertical = match style.get("mso-position-vertical-relative") {
        Some("margin") => VerticalBase::Margin,
        Some("page") => VerticalBase::Page,
        Some("line") => VerticalBase::Line,
        Some("top-margin-area") => VerticalBase::TopMargin,
        Some("bottom-margin-area") => VerticalBase::BottomMargin,
        _ => VerticalBase::Paragraph,
    };
    let order = style
        .get("z-index")
        .and_then(|order| order.parse::<i64>().ok())
        .unwrap_or(0);
    let wrap = shape.child(Ns::W10, "wrap");
    let side = match wrap.and_then(|wrap| wrap.attr("side")) {
        Some("left") => WrapSide::Left,
        Some("right") => WrapSide::Right,
        Some("largest") => WrapSide::Largest,
        _ => WrapSide::Both,
    };
    let distance = |name: &str, usual: i64| style.length(name).unwrap_or(usual);
    Anchor {
        behind_text: order < 0,
        // What lies behind the text counts from the other end here.
        order: if order < 0 { order + BEHIND } else { order }.clamp(0, i64::from(u32::MAX)) as u32,
        locked: false,
        in_cell: shape
            .attr("allowincell")
            .is_none_or(|value| on_off(Some(value))),
        allow_overlap: shape
            .attr("allowoverlap")
            .is_none_or(|value| on_off(Some(value))),
        horizontal: (horizontal, axis("horizontal", "left", "mso-left-percent")),
        vertical: (vertical, axis("vertical", "top", "mso-top-percent")),
        wrap: match wrap.and_then(|wrap| wrap.attr("type")) {
            Some("square") => TextWrap::Square(side),
            Some("tight") => TextWrap::Tight {
                side,
                through: false,
                contour: Arc::from([]),
            },
            Some("through") => TextWrap::Tight {
                side,
                through: true,
                contour: Arc::from([]),
            },
            Some("topAndBottom") => TextWrap::TopBottom,
            _ => TextWrap::None,
        },
        distance: [
            distance("mso-wrap-distance-left", 9 * EMU_PER_POINT),
            distance("mso-wrap-distance-top", 0),
            distance("mso-wrap-distance-right", 9 * EMU_PER_POINT),
            distance("mso-wrap-distance-bottom", 0),
        ],
        relative_width: relative("width"),
        relative_height: relative("height"),
    }
}
