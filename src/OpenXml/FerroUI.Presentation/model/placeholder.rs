//! Placeholders: the shapes of a slide that the layout and the master prescribe.

use super::Shape;
use ferroui_drawingml::named_enum;
use ferroui_drawingml::xml::{ElementExt, Named};
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

named_enum! {
    /// What a placeholder is for (`ST_PlaceholderType`).
    pub enum PlaceholderKind {
        Title = "title", Body = "body", CenteredTitle = "ctrTitle", Subtitle = "subTitle", Date = "dt",
        SlideNumber = "sldNum", Footer = "ftr", Header = "hdr", Object = "obj", Chart = "chart", Table = "tbl",
        ClipArt = "clipArt", Diagram = "dgm", Media = "media", SlideImage = "sldImg", Picture = "pic",
    }
}

named_enum! {
    /// How much of the slide a placeholder takes.
    pub enum PlaceholderSize { Full = "full", Half = "half", Quarter = "quarter" }
}

impl PlaceholderKind {
    pub fn is_title(self) -> bool {
        matches!(self, PlaceholderKind::Title | PlaceholderKind::CenteredTitle)
    }

    /// The date, the footer, the number and the header, which a slide has only when they are turned
    /// on for it.
    pub fn is_footer(self) -> bool {
        matches!(
            self,
            PlaceholderKind::Date | PlaceholderKind::SlideNumber | PlaceholderKind::Footer | PlaceholderKind::Header
        )
    }

    /// Whether the text in it is the body of a slide, with the levels of the master.
    pub fn is_body(self) -> bool {
        !self.is_title() && !self.is_footer() && self != PlaceholderKind::SlideImage
    }

    /// Whether two placeholders are for the same thing of a master. All kinds of titles are the title.
    pub fn is_same(self, other: Self) -> bool {
        self == other || self.is_title() && other.is_title()
    }

    /// The placeholder of the master that one of a layout is based on.
    fn of_master(self) -> Self {
        match self {
            PlaceholderKind::CenteredTitle => PlaceholderKind::Title,
            kind if kind.is_body() => PlaceholderKind::Body,
            kind => kind,
        }
    }
}

/// `p:ph`.
#[derive(Clone, Debug, PartialEq)]
pub struct Placeholder {
    pub kind: PlaceholderKind,
    /// Which placeholder of the layout it is.
    pub index: u32,
    pub size: PlaceholderSize,
    pub is_vertical: bool,
    /// Whether the text of the layout is a hint that was written for it.
    pub has_custom_prompt: bool,
    extensions: Option<Arc<Element>>,
}

impl Placeholder {
    pub fn new(kind: PlaceholderKind, index: u32) -> Self {
        Self {
            kind,
            index,
            size: PlaceholderSize::Full,
            is_vertical: false,
            has_custom_prompt: false,
            extensions: None,
        }
    }

    pub fn read(element: &Element) -> Self {
        Self {
            kind: element.named("type").unwrap_or(PlaceholderKind::Object),
            index: element.attr("idx").and_then(|index| index.trim().parse().ok()).unwrap_or(0),
            size: element.named("sz").unwrap_or(PlaceholderSize::Full),
            is_vertical: element.attr("orient") == Some("vert"),
            has_custom_prompt: element.flag("hasCustomPrompt").unwrap_or(false),
            extensions: element.extensions(),
        }
    }

    pub fn write(&self) -> Element {
        let mut element = Element::new(Ns::P, "ph");
        element.put("type", (self.kind != PlaceholderKind::Object).then(|| self.kind.name()));
        element.put("orient", self.is_vertical.then_some("vert"));
        element.put("sz", (self.size != PlaceholderSize::Full).then(|| self.size.name()));
        element.put("idx", (self.index != 0).then_some(self.index));
        element.put_flag("hasCustomPrompt", self.has_custom_prompt.then_some(true));
        element.push_some(self.extensions.as_deref().cloned());
        element
    }

    /// The placeholder of a layout that this one of a slide shows: the one with the same index, or
    /// else the first one for the same thing.
    pub fn in_layout<'s>(&self, shapes: &'s [Arc<Shape>]) -> Option<&'s Arc<Shape>> {
        let of = |shape: &'s Arc<Shape>| shape.placeholder.as_ref().map(|placeholder| (shape, placeholder));
        let candidates = || shapes.iter().filter_map(of);
        let same = |kind: PlaceholderKind| kind.of_master() == self.kind.of_master();
        candidates()
            .find(|(_, other)| other.index == self.index && same(other.kind))
            .or_else(|| {
                // A title and the footers are there once, whatever their index is. So is a body
                // that got to a slide with another layout.
                // One without a kind and an index is the title where nothing else has no index.
                let is_bare = self.kind == PlaceholderKind::Object && self.index == 0;
                let by_index = candidates().find(|(_, other)| {
                    other.index == self.index && (self.index != 0 || is_bare && other.kind.is_title())
                });
                if self.kind.is_body() {
                    by_index
                } else {
                    None
                }
            })
            .or_else(|| candidates().find(|(_, other)| other.kind == self.kind && !self.kind.is_body()))
            .or_else(|| candidates().find(|(_, other)| !self.kind.is_body() && same(other.kind)))
            .map(|(shape, _)| shape)
    }

    /// The placeholder of a master that this one of a layout is based on.
    pub fn in_master<'s>(&self, shapes: &'s [Arc<Shape>]) -> Option<&'s Arc<Shape>> {
        let kind = self.kind.of_master();
        shapes.iter().find(|shape| shape.placeholder.as_ref().is_some_and(|other| other.kind.of_master() == kind))
    }
}

/// Brings the placeholders of a slide in line with another layout. The slide gets the ones it lacks
/// with `adds`.
pub(super) fn change_layout(sheet: &mut super::Sheet, layout: &super::Sheet, adds: bool) {
    let places: Vec<&Placeholder> = layout.shapes.iter().filter_map(|shape| shape.placeholder.as_ref()).collect();
    let mut is_taken = vec![false; places.len()];
    let mut moves: Vec<(u32, Option<usize>)> = Vec::new();
    let own = || sheet.shapes.iter().filter_map(|shape| Some((shape, shape.placeholder.as_ref()?)));
    // The ones that stay what they are choose first, then those that are at least alike.
    let rules: [fn(&Placeholder, &Placeholder) -> bool; 3] = [
        |own, place| own.kind == place.kind && own.index == place.index,
        |own, place| own.kind == place.kind || own.kind.of_master() == place.kind.of_master() && !own.kind.is_body(),
        |own, place| own.kind.is_body() && place.kind.is_body(),
    ];
    for rule in rules {
        for (shape, placeholder) in own() {
            if moves.iter().any(|(id, _)| *id == shape.id) {
                continue;
            }
            let found =
                places.iter().enumerate().position(|(index, place)| !is_taken[index] && rule(placeholder, place));
            if let Some(index) = found {
                is_taken[index] = true;
                moves.push((shape.id, Some(index)));
            }
        }
    }
    let is_empty = |shape: &Shape| {
        matches!(shape.content, super::ShapeContent::Shape) && shape.text.as_ref().is_none_or(|text| text.is_empty())
    };
    let lost: Vec<u32> = own()
        .filter(|(shape, _)| !moves.iter().any(|(id, _)| *id == shape.id) && is_empty(shape))
        .map(|(shape, _)| shape.id)
        .collect();
    sheet.shapes.retain(|shape| !lost.contains(&shape.id));
    for (id, index) in moves {
        let Some(place) = index.map(|index| places[index]) else { continue };
        sheet.change_shape(id, |shape| {
            shape.placeholder = Some(Placeholder { has_custom_prompt: false, ..place.clone() });
        });
    }
    for (index, place) in places.iter().enumerate() {
        if is_taken[index] || place.kind.is_footer() || !adds {
            continue;
        }
        let place = Placeholder { has_custom_prompt: false, ..Placeholder::clone(place) };
        let name = if place.kind.is_title() { "Title" } else { "Content Placeholder" };
        sheet.add_shape(Shape::placeholder(place, ferroui_drawingml::text::TextBody::new("")), name);
    }
}
