//! The lists of a presentation beside its slides: sections, custom shows and guides.

use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::xml::ElementExt;
use ferroui_openxml::{Element, Ns, SmallStr};
use std::sync::Arc;

/// A chapter of the presentation. Every slide is in one when there are any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    /// A GUID in braces.
    pub id: SmallStr,
    /// The identifiers of its slides.
    pub slides: Vec<u32>,
}

impl Section {
    pub(super) fn read(element: &Element) -> Self {
        let slides = element.child_local("sldIdLst").into_iter().flat_map(Element::elements);
        Self {
            name: element.attr("name").unwrap_or_default().to_owned(),
            id: SmallStr::new(element.attr("id").unwrap_or_default()),
            slides: slides.filter_map(|slide| slide.attr("id")?.trim().parse().ok()).collect(),
        }
    }

    pub(super) fn write(&self) -> Element {
        let slide = |id: &u32| Element::new(Ns::P14, "sldId").with_attr("id", id.to_string());
        Element::new(Ns::P14, "section")
            .with_attr("name", self.name.as_str())
            .with_attr("id", self.id.clone())
            .with_child(Element::new(Ns::P14, "sldIdLst").with_children(self.slides.iter().map(slide)))
    }
}

/// A show with a choice of the slides, in an order of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomShow {
    pub name: String,
    pub id: u32,
    /// The parts of the slides.
    pub slides: Vec<Arc<str>>,
}

impl CustomShow {
    pub(super) fn read(element: &Element, resolve: &dyn Fn(&str) -> Option<String>) -> Self {
        let slides = element.child_local("sldLst").into_iter().flat_map(Element::elements);
        Self {
            name: element.attr("name").unwrap_or_default().to_owned(),
            id: element.attr("id").and_then(|id| id.trim().parse().ok()).unwrap_or(0),
            slides: slides.filter_map(|slide| resolve(slide.attr_ns(Ns::R, "id")?)).map(Arc::from).collect(),
        }
    }

    pub(super) fn write(&self, relate: &mut dyn FnMut(&str) -> SmallStr) -> Element {
        let slides = self.slides.iter().map(|uri| Element::new(Ns::P, "sld").with_attr_ns(Ns::R, "id", relate(uri)));
        Element::new(Ns::P, "custShow")
            .with_attr("name", self.name.as_str())
            .with_attr("id", self.id.to_string())
            .with_child(Element::new(Ns::P, "sldLst").with_children(slides))
    }
}

/// A line across all slides that shapes are lined up with.
#[derive(Clone, Debug, PartialEq)]
pub struct Guide {
    /// A horizontal guide has a place from the top, a vertical one from the left.
    pub is_horizontal: bool,
    /// In EMU.
    pub position: i64,
    pub color: Option<DrawingColor>,
}

/// The unit of guides in files: 1/576 of an inch.
const GUIDE_UNIT: f64 = 1_587.5;

impl Guide {
    pub(super) fn read(element: &Element) -> Option<Self> {
        let position = element.attr("pos").map_or(Some(0.0), |position| position.trim().parse::<f64>().ok())?;
        Some(Self {
            is_horizontal: element.attr("orient") == Some("horz"),
            position: (position * GUIDE_UNIT).round() as i64,
            color: element.child_local("clr").and_then(DrawingColor::find),
        })
    }

    pub(super) fn write(&self, id: usize) -> Element {
        let mut element = Element::new(Ns::P15, "guide").with_attr("id", id.to_string());
        element.put("orient", self.is_horizontal.then_some("horz"));
        element.put("pos", Some((self.position as f64 / GUIDE_UNIT).round() as i64));
        element.put_flag("userDrawn", Some(true));
        let color = self.color.clone().unwrap_or_else(|| DrawingColor::rgb(0xA4_A3A4));
        element.push(Element::new(Ns::P15, "clr").with_child(color.write()));
        element
    }
}
