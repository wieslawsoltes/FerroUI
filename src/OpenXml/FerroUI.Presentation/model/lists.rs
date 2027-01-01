//! Sections and custom shows: the two ways to group slides.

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
