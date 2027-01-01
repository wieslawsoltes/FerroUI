//! The style definition (`dgm:styleDef`, ECMA-376 Part 1, 21.4.5): how the shapes of each label
//! look, as references to the styles of the theme.

use super::{expect, Description};
use ferroui_drawingml::properties::{FontIndex, ShapeStyle, StyleReference};
use ferroui_drawingml::three_d::{Scene3D, Shape3D};
use ferroui_openxml::{Element, Ns, Result, SmallStr};
use std::sync::Arc;

/// The look of the shapes with a label (`dgm:styleLbl`).
#[derive(Clone, Debug, PartialEq)]
pub struct LabelStyle {
    pub name: SmallStr,
    pub scene: Option<Arc<Scene3D>>,
    pub shape: Option<Arc<Shape3D>>,
    pub style: ShapeStyle,
}

/// The style part of a diagram.
#[derive(Clone, Debug, PartialEq)]
pub struct StyleDefinition {
    pub description: Description,
    pub labels: Vec<LabelStyle>,
    element: Arc<Element>,
}

impl StyleDefinition {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::read(Element::parse_bytes(bytes)?)
    }

    /// Reads `dgm:styleDef`.
    pub fn read(element: Element) -> Result<Self> {
        expect(&element, "styleDef")?;
        let labels = element
            .children_named(Ns::DGM, "styleLbl")
            .filter_map(|label| {
                let child = |name| label.child(Ns::DGM, name);
                // An element without anything in it is the same as none.
                let filled = |name| child(name).filter(|found| found.elements().next().is_some());
                Some(LabelStyle {
                    name: label.attr("name")?.into(),
                    scene: filled("scene3d").map(|scene| Arc::new(Scene3D::read(scene))),
                    shape: child("sp3d").map(|shape| Arc::new(Shape3D::read(shape))),
                    style: child("style").map_or_else(plain, ShapeStyle::read),
                })
            });
        Ok(Self {
            description: Description::read(&element),
            labels: labels.collect(),
            element: Arc::new(element),
        })
    }

    pub fn id(&self) -> &str {
        &self.description.id
    }

    /// The element as it was read.
    pub fn element(&self) -> &Arc<Element> {
        &self.element
    }

    /// The look of a label. Shapes with a label that is not known look like nodes.
    pub fn label(&self, name: &str) -> Option<&LabelStyle> {
        let find = |name: &str| self.labels.iter().find(|label| *label.name == *name);
        find(name).or_else(|| find("node1"))
    }
}

/// The references of a shape that takes nothing from the theme but its font.
pub(crate) fn plain() -> ShapeStyle {
    let none = StyleReference {
        index: 0,
        color: None,
    };
    ShapeStyle {
        line: none.clone(),
        fill: none.clone(),
        effect: none,
        font: FontIndex::Minor,
        font_color: None,
    }
}
