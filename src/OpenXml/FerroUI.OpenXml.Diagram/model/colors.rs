//! The color definition (`dgm:colorsDef`, ECMA-376 Part 1, 21.4.4): the colors that go over the
//! shapes of each label.

use super::values::{ColorMethod, HueDirection};
use super::{expect, Description};
use ferroui_drawingml::color::DrawingColor;
use ferroui_drawingml::xml::ElementExt;
use ferroui_openxml::{Element, Ns, Result, SmallStr};
use std::sync::Arc;

/// The colors of one thing, such as the fill, of the shapes with a label.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorList {
    pub method: ColorMethod,
    pub direction: HueDirection,
    pub colors: Vec<DrawingColor>,
}

/// The colors of the shapes with a label (`dgm:styleLbl`).
#[derive(Clone, Debug, PartialEq)]
pub struct LabelColors {
    pub name: SmallStr,
    pub fill: ColorList,
    pub line: ColorList,
    pub effect: ColorList,
    pub text_line: ColorList,
    pub text_fill: ColorList,
    pub text_effect: ColorList,
}

/// The color part of a diagram.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorsDefinition {
    pub description: Description,
    pub labels: Vec<LabelColors>,
    element: Arc<Element>,
}

impl ColorsDefinition {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::read(Element::parse_bytes(bytes)?)
    }

    /// Reads `dgm:colorsDef`.
    pub fn read(element: Element) -> Result<Self> {
        expect(&element, "colorsDef")?;
        let labels = element
            .children_named(Ns::DGM, "styleLbl")
            .filter_map(|label| {
                let list = |name| {
                    let list = label.child(Ns::DGM, name);
                    let colors = list.into_iter().flat_map(Element::elements);
                    ColorList {
                        method: list
                            .and_then(|list| list.named("meth"))
                            .unwrap_or(ColorMethod::Span),
                        direction: list
                            .and_then(|list| list.named("hueDir"))
                            .unwrap_or(HueDirection::Clockwise),
                        colors: colors.filter_map(DrawingColor::read).collect(),
                    }
                };
                Some(LabelColors {
                    name: label.attr("name")?.into(),
                    fill: list("fillClrLst"),
                    line: list("linClrLst"),
                    effect: list("effectClrLst"),
                    text_line: list("txLinClrLst"),
                    text_fill: list("txFillClrLst"),
                    text_effect: list("txEffectClrLst"),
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

    /// The colors of a label. Shapes with a label that is not known look like nodes.
    pub fn label(&self, name: &str) -> Option<&LabelColors> {
        let find = |name: &str| self.labels.iter().find(|label| *label.name == *name);
        find(name).or_else(|| find("node1"))
    }
}
