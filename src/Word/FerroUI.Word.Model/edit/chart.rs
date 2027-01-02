//! Charts as objects of the text. What is in them is changed by the program that draws them.

use super::{Action, Editor};
use crate::content::Drawing;
use crate::docx::drawing_content;
use crate::resources::Resource;
use crate::{Document, Position};
use ferroui_openxml::units::EMU_PER_TWIP;
use ferroui_openxml::xml::Node;
use ferroui_openxml::{compatibility, ct, rel, relative_target, schema, Element, Ns};
use std::sync::Arc;

/// The type of a workbook in a document.
const WORKBOOK: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// Whether an element is what a drawing shows a chart by. Those of the kinds that came with Office
/// 2016 (`cx:chart`) are in parts with another markup.
pub(super) fn is_reference(element: &Element) -> bool {
    &*element.local == "chart" && matches!(element.ns, Ns::C | Ns::CX)
}

/// What is in the `a:graphicData` of a chart, for the part with the number `resource`.
fn reference(resource: u32, space: &Element) -> Element {
    Element::new(space.ns, "chart").with_attr_ns(Ns::R, "id", resource.to_string().as_str())
}

/// The workbook with the data of a chart (`externalData`).
fn external_data(space: &Element) -> Option<&Element> {
    let owner = match space.ns {
        Ns::CX => space.child(Ns::CX, "chartData")?,
        _ => space,
    };
    owner.child(space.ns, "externalData")
}

/// Lets a chart have its data in the part that its relationship `id` leads to.
fn set_external_data(space: &mut Element, id: &str) {
    let ns = space.ns;
    let data = Element::new(ns, "externalData").with_attr_ns(Ns::R, "id", id);
    let (owner, data) = if ns == Ns::CX {
        let Some(owner) = space.child_mut(ns, "chartData") else {
            return;
        };
        (owner, data.with_attr_ns(ns, "autoUpdate", "0"))
    } else {
        let update = Element::new(ns, "autoUpdate").with_attr("val", "0");
        (&mut *space, data.with_child(update))
    };
    owner
        .children
        .retain(|node| !matches!(node, Node::Element(child) if child.is(ns, "externalData")));
    owner.push(data);
    schema::sort_children(owner);
}

/// How the markup of a chart names a picture of the document for which it has no relationship yet.
const PICTURE: &str = "resource:";

impl Drawing {
    /// A chart in the line, from the index of its part and what is in it (`c:chartSpace` or
    /// `cx:chartSpace`).
    pub fn chart(resource: u32, space: &Element, size: (i64, i64), name: &str) -> Self {
        let chart = reference(resource, space);
        let mut drawing = Self::graphic(name, "", size, &space.ns.uri(), chart, Vec::new());
        drawing.require(compatibility::chart_requirement(space));
        drawing
    }

    /// The index of the part with the chart that is shown.
    pub fn chart_resource(&self) -> Option<u32> {
        let content = self.graphic_content()?;
        let chart = Some(content)
            .filter(|content| is_reference(content))
            .or_else(|| content.descendant(Ns::C, "chart"))
            .or_else(|| content.descendant(Ns::CX, "chart"))?;
        chart.attr_ns(Ns::R, "id")?.parse().ok()
    }

    /// Lets the drawing show the chart of another part, in which is `space`.
    fn set_chart_resource(&mut self, resource: u32, space: &Element) {
        let is_alone = self.graphic_content().is_some_and(is_reference);
        self.edit(|place| {
            place.visit_mut(&mut |element| {
                if element.is(Ns::A, "graphicData") && element.elements().any(is_reference) {
                    element.set_attr(Ns::NONE, "uri", space.ns.uri());
                    element.children = vec![Node::Element(reference(resource, space))];
                }
            });
        });
        if is_alone {
            self.require(compatibility::chart_requirement(space));
        }
    }

    /// Puts the drawing into a choice for the programs that know a namespace, or into none.
    fn require(&mut self, ns: Option<Ns>) {
        let Some(drawing) = drawing_content(&self.element).cloned() else {
            return;
        };
        self.element = Arc::new(match ns {
            Some(ns) => compatibility::alternate(ns, drawing, None),
            None => drawing,
        });
    }
}

impl Document {
    /// The markup of the chart in the drawing at a position: `c:chartSpace`, or `cx:chartSpace`
    /// for the kinds that came with Office 2016.
    pub fn chart_at(&self, at: &Position) -> Option<Element> {
        let resource = self.drawing_at(at)?.chart_resource()?;
        let (data, _) = self.resource_data(resource)?;
        Element::parse_bytes(&data).ok()
    }

    /// The workbook with the data of the chart at a position, as the file it is.
    pub fn chart_workbook(&self, at: &Position) -> Option<Arc<[u8]>> {
        let resource = self.drawing_at(at)?.chart_resource()?;
        let uri = &self.resources.get(resource)?.target;
        let chart = self.package.part(uri)?.element().ok()?;
        let id = external_data(&chart)?.attr_ns(Ns::R, "id")?;
        let workbook = self.package.resolve(uri, id)?;
        self.package.part(&workbook)?.data().ok()
    }

    /// The part with the looks of a chart (`cs:chartStyle`). The charts that came with Office 2016
    /// have there what they do not say themselves.
    pub fn chart_style(&self, resource: u32) -> Option<Element> {
        let chart = &self.resources.get(resource)?.target;
        let style = self.package.related(chart, rel::CHART_STYLE)?;
        self.package.part(&style)?.element().ok()
    }

    /// Adds the part of a chart. It takes over what the part `like` refers to: its style, its
    /// colors and, without another `workbook`, its data.
    fn add_chart(&mut self, chart: &Element, workbook: Option<&[u8]>, like: Option<u32>) -> u32 {
        let (name, content_type, relationship) = match chart.ns {
            Ns::CX => ("chartEx", ct::EXTENDED_CHART, rel::EXTENDED_CHART),
            _ => ("chart", ct::CHART, rel::CHART),
        };
        let like = like.and_then(|like| self.resources.get(like));
        // The looks of the one markup say nothing for the other.
        let is_same_markup = like.is_some_and(|like| *like.relationship == *relationship);
        let like = like.map(|like| like.target.clone());
        let resources = Arc::clone(&self.resources);
        let package = self.package_mut();
        let uri = package.free_uri(&format!("/word/charts/{name}"), "xml");
        package.add_part(&uri, content_type, Vec::new());
        if let Some(like) = like {
            // The parts are in the same folder, so the targets stay as they are.
            let same_folder =
                like.rsplit_once('/').map(|(folder, _)| folder) == Some("/word/charts");
            let known: Vec<_> = package.rels(&like).iter().cloned().collect();
            for mut relationship in known {
                let is_style = matches!(
                    &*relationship.rel_type,
                    rel::CHART_STYLE | rel::CHART_COLOR_STYLE
                );
                if is_style && !is_same_markup {
                    continue;
                }
                if !same_folder && !relationship.external {
                    let target = ferroui_openxml::resolve_target(&like, &relationship.target);
                    relationship.target = relative_target(&uri, &target).into();
                }
                package.rels_mut(&uri).insert(relationship);
            }
        }
        let mut chart = chart.clone();
        if let Some(workbook) = workbook {
            let data = package.free_uri("/word/embeddings/Microsoft_Excel_Worksheet", "xlsx");
            package.add_part(&data, WORKBOOK, workbook);
            let old = external_data(&chart)
                .and_then(|data| data.attr_ns(Ns::R, "id"))
                .map(str::to_owned);
            let relationships = package.rels_mut(&uri);
            if let Some(old) = old {
                relationships.remove(&old);
            }
            let target = relative_target(&uri, &data);
            let id = relationships.add(rel::EMBEDDED_PACKAGE, &target, false);
            set_external_data(&mut chart, &id);
        }
        chart.visit_mut(&mut |element| {
            let picture = element
                .attr_ns(Ns::R, "embed")
                .and_then(|name| name.strip_prefix(PICTURE)?.parse().ok())
                .and_then(|picture| resources.get(picture));
            if let Some(picture) = picture {
                let target = relative_target(&uri, &picture.target);
                let id = package.rels_mut(&uri).add(rel::IMAGE, &target, false);
                element.set_attr(Ns::R, "embed", &*id);
            }
        });
        if let Some(part) = package.part_mut(&uri) {
            part.set_data(chart.to_part());
        }
        self.add_resource(Resource {
            relationship: relationship.into(),
            target: uri.into(),
            external: false,
        })
    }
}

impl Editor {
    /// The name for a picture of [`Editor::add_picture`] in the markup of a chart. The chart gets
    /// its own one for it when it is set.
    pub fn chart_picture(resource: u32) -> String {
        format!("{PICTURE}{resource}")
    }

    /// Puts a chart at the caret, with the workbook of its data. It is as wide as the text, but
    /// at most six inches, and gets selected.
    pub fn insert_chart(&mut self, chart: &Element, workbook: &[u8], name: &str) -> bool {
        if !self.can_edit_selection() {
            return false;
        }
        let room = i64::from(self.text_width(&self.selection.range().start)) * EMU_PER_TWIP;
        let width = room.clamp(914_400, 5_486_400);
        let resource = self.document.add_chart(chart, Some(workbook), None);
        let drawing = Drawing::chart(resource, chart, (width, width * 7 / 12), name);
        self.insert_drawing(drawing, Action::InsertObject)
    }

    /// Changes the chart at a position, and its data when there is another `workbook`. The
    /// document gets a part of its own for it, so that the change can be undone.
    pub fn set_chart(&mut self, at: &Position, chart: &Element, workbook: Option<&[u8]>) -> bool {
        let Some(known) = self
            .document
            .drawing_at(at)
            .and_then(|drawing| drawing.chart_resource())
        else {
            return false;
        };
        if !self.can_edit(&crate::TextRange::at(at.clone())) {
            return false;
        }
        let resource = self.document.add_chart(chart, workbook, Some(known));
        self.change_drawing(at, |drawing| drawing.set_chart_resource(resource, chart))
    }
}
