//! The data of a diagram (`dgm:dataModel`, ECMA-376 Part 1, 21.4.3): its points, which are the
//! nodes with their texts and the transitions between them, and the connections of the points.

use super::values::{ConnectionKind, PointKind};
use super::{expect, wrong};
use ferroui_drawingml::text::TextBody;
use ferroui_drawingml::xml::{ElementExt, Named};
use ferroui_openxml::{units, Element, Ns, Result, SmallStr};
use std::collections::HashMap;

/// A point of the data (`dgm:pt`).
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub id: SmallStr,
    pub kind: PointKind,
    /// The connection that a transition belongs to.
    pub connection: Option<SmallStr>,
    /// The properties that the layout and the user give to the point (`dgm:prSet`).
    pub properties: Option<Element>,
    /// How the shape looks (`dgm:spPr`).
    pub shape: Option<Element>,
    pub text: Option<TextBody>,
    pub extensions: Option<Element>,
}

impl Point {
    pub fn new(id: impl Into<SmallStr>, kind: PointKind) -> Self {
        Self {
            id: id.into(),
            kind,
            connection: None,
            properties: None,
            shape: None,
            text: None,
            extensions: None,
        }
    }

    /// A node or an assistant: a point with a line in the outline.
    pub fn is_node(&self) -> bool {
        matches!(self.kind, PointKind::Node | PointKind::Assistant)
    }

    /// An attribute of the properties, such as `presName`.
    pub fn property(&self, name: &str) -> Option<&str> {
        self.properties.as_ref()?.attr(name)
    }

    /// Whether a user gave the characters their sizes, so that they are not fitted to the shape.
    pub fn keeps_text_size(&self) -> bool {
        self.property("custT")
            .is_some_and(|value| units::on_off(Some(value)))
    }

    /// Sets an attribute of the properties, or removes it.
    pub fn set_property(&mut self, name: &str, value: Option<&str>) {
        match value {
            Some(value) => self
                .properties
                .get_or_insert_with(|| Element::new(Ns::DGM, "prSet"))
                .set_attr(Ns::NONE, name, value),
            None => {
                if let Some(properties) = &mut self.properties {
                    properties.remove_attr(Ns::NONE, name);
                }
            }
        }
    }

    fn read(element: &Element) -> Option<Self> {
        Some(Self {
            id: element.attr("modelId")?.into(),
            kind: element.named("type").unwrap_or(PointKind::Node),
            connection: element
                .attr("cxnId")
                .filter(|id| *id != "0")
                .map(SmallStr::from),
            properties: element.child(Ns::DGM, "prSet").cloned(),
            shape: filled(element, "spPr"),
            text: element.child(Ns::DGM, "t").map(TextBody::read),
            extensions: element.child(Ns::DGM, "extLst").cloned(),
        })
    }

    fn write(&self) -> Element {
        let mut element = Element::new(Ns::DGM, "pt").with_attr("modelId", self.id.clone());
        if self.kind != PointKind::Node {
            element.put_named("type", Some(self.kind));
        }
        element.put("cxnId", self.connection.as_ref());
        element.push_some(self.properties.clone());
        // The element is optional, but Office always writes it.
        element.push(
            self.shape
                .clone()
                .unwrap_or_else(|| Element::new(Ns::DGM, "spPr")),
        );
        element.push_some(self.text.as_ref().map(|text| text.write(Ns::DGM, "t")));
        element.push_some(self.extensions.clone());
        element
    }
}

/// A child of an element. Office writes some of them always, and an empty one says nothing.
fn filled(element: &Element, name: &str) -> Option<Element> {
    let child = element.child(Ns::DGM, name)?;
    (!child.children.is_empty() || !child.attributes.is_empty()).then(|| child.clone())
}

/// A connection between two points (`dgm:cxn`).
#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    pub id: SmallStr,
    pub kind: ConnectionKind,
    pub source: SmallStr,
    pub destination: SmallStr,
    /// The place of the destination among those of the source.
    pub source_order: u32,
    /// The place of the source among those of the destination.
    pub destination_order: u32,
    pub parent_transition: Option<SmallStr>,
    pub sibling_transition: Option<SmallStr>,
    /// The layout that a presentation connection was made by.
    pub layout: Option<SmallStr>,
    pub extensions: Option<Element>,
}

impl Connection {
    pub fn new(
        id: impl Into<SmallStr>,
        kind: ConnectionKind,
        source: &SmallStr,
        destination: &SmallStr,
    ) -> Self {
        Self {
            id: id.into(),
            kind,
            source: source.clone(),
            destination: destination.clone(),
            source_order: 0,
            destination_order: 0,
            parent_transition: None,
            sibling_transition: None,
            layout: None,
            extensions: None,
        }
    }

    fn read(element: &Element) -> Option<Self> {
        let order = |name| element.attr(name).and_then(|text| text.trim().parse().ok());
        let point = |name| {
            element
                .attr(name)
                .filter(|id| !matches!(*id, "" | "0"))
                .map(SmallStr::from)
        };
        Some(Self {
            id: element.attr("modelId")?.into(),
            kind: element.named("type").unwrap_or(ConnectionKind::ParentOf),
            source: element.attr("srcId")?.into(),
            destination: element.attr("destId")?.into(),
            source_order: order("srcOrd").unwrap_or(0),
            destination_order: order("destOrd").unwrap_or(0),
            parent_transition: point("parTransId"),
            sibling_transition: point("sibTransId"),
            layout: element
                .attr("presId")
                .filter(|id| !id.is_empty())
                .map(SmallStr::from),
            extensions: element.child(Ns::DGM, "extLst").cloned(),
        })
    }

    fn write(&self) -> Element {
        let mut element = Element::new(Ns::DGM, "cxn").with_attr("modelId", self.id.clone());
        if self.kind != ConnectionKind::ParentOf {
            element.set_attr(Ns::NONE, "type", self.kind.name());
        }
        element.set_attr(Ns::NONE, "srcId", self.source.clone());
        element.set_attr(Ns::NONE, "destId", self.destination.clone());
        element.put("srcOrd", Some(self.source_order));
        element.put("destOrd", Some(self.destination_order));
        element.put("parTransId", self.parent_transition.as_ref());
        element.put("sibTransId", self.sibling_transition.as_ref());
        element.put("presId", self.layout.as_ref());
        element.push_some(self.extensions.clone());
        element
    }
}

/// The data part of a diagram.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DataModel {
    pub points: Vec<Point>,
    pub connections: Vec<Connection>,
    /// The fill behind the diagram (`dgm:bg`).
    pub background: Option<Element>,
    /// The outline around the diagram (`dgm:whole`).
    pub whole: Option<Element>,
    pub extensions: Option<Element>,
}

/// The extension that names the part with the saved drawing.
const DRAWING_EXTENSION: &str = "http://schemas.microsoft.com/office/drawing/2008/diagram";

impl DataModel {
    pub fn parse(bytes: &[u8]) -> Result<Self> {
        Self::read(&Element::parse_bytes(bytes)?)
    }

    /// Reads `dgm:dataModel`.
    pub fn read(element: &Element) -> Result<Self> {
        expect(element, "dataModel")?;
        fn list<T>(element: &Element, name: &str, read: fn(&Element) -> Option<T>) -> Vec<T> {
            let list = element.child(Ns::DGM, name);
            list.into_iter()
                .flat_map(Element::elements)
                .filter_map(read)
                .collect()
        }
        let data = Self {
            points: list(element, "ptLst", Point::read),
            connections: list(element, "cxnLst", Connection::read),
            background: filled(element, "bg"),
            whole: filled(element, "whole"),
            extensions: element.child(Ns::DGM, "extLst").cloned(),
        };
        if data.document().is_none() {
            return Err(wrong("a diagram without the point of its document"));
        }
        Ok(data)
    }

    /// Writes `dgm:dataModel`.
    pub fn write(&self) -> Element {
        let list = |name| Element::new(Ns::DGM, name);
        let mut element = list("dataModel")
            .with_declaration(Ns::DGM)
            .with_declaration(Ns::A);
        element.push(list("ptLst").with_children(self.points.iter().map(Point::write)));
        element.push(list("cxnLst").with_children(self.connections.iter().map(Connection::write)));
        element.push(self.background.clone().unwrap_or_else(|| list("bg")));
        element.push(self.whole.clone().unwrap_or_else(|| list("whole")));
        element.push_some(self.extensions.clone());
        element
    }

    /// The point of the document: the parent of the nodes of the first level.
    pub fn document(&self) -> Option<&Point> {
        self.points
            .iter()
            .find(|point| point.kind == PointKind::Document)
    }

    pub fn document_mut(&mut self) -> Option<&mut Point> {
        self.points
            .iter_mut()
            .find(|point| point.kind == PointKind::Document)
    }

    pub fn point(&self, id: &str) -> Option<&Point> {
        self.points.iter().find(|point| *point.id == *id)
    }

    pub fn point_mut(&mut self, id: &str) -> Option<&mut Point> {
        self.points.iter_mut().find(|point| *point.id == *id)
    }

    /// The places of the points in the list, by their identifiers.
    pub fn index(&self) -> HashMap<&str, usize> {
        // The first one of two points with one identifier counts, as in `point`.
        self.points
            .iter()
            .enumerate()
            .rev()
            .map(|(index, point)| (&*point.id, index))
            .collect()
    }

    /// The relationship of the part with the saved drawing, in the part the diagram is in.
    pub fn drawing_relationship(&self) -> Option<&str> {
        self.extensions
            .as_ref()?
            .elements()
            .flat_map(Element::elements)
            .find_map(|extension| {
                (extension.local == "dataModelExt")
                    .then(|| extension.attr("relId"))
                    .flatten()
            })
    }

    /// Names the relationship of the part with the saved drawing.
    pub fn set_drawing_relationship(&mut self, id: Option<&str>) {
        use ferroui_openxml::xml::Node;
        let list = self
            .extensions
            .get_or_insert_with(|| Element::new(Ns::DGM, "extLst"));
        list.children.retain(|node| match node {
            Node::Element(extension) => !extension
                .elements()
                .any(|child| child.local == "dataModelExt"),
            Node::Text(_) => true,
        });
        if let Some(id) = id {
            list.push(
                Element::new(Ns::A, "ext")
                    .with_attr("uri", DRAWING_EXTENSION)
                    .with_child(
                        Element::new(Ns::DSP, "dataModelExt")
                            .with_declaration(Ns::DSP)
                            .with_attr("relId", id)
                            .with_attr(
                                "minVer",
                                "http://schemas.openxmlformats.org/drawingml/2006/diagram",
                            ),
                    ),
            );
        }
        if list.elements().next().is_none() {
            self.extensions = None;
        }
    }
}
