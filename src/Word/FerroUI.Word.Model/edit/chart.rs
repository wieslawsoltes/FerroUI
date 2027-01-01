//! Charts as objects of the text. What is in them is changed by the program that draws them.

use super::{Action, Editor};
use crate::content::Drawing;
use crate::resources::Resource;
use crate::{Document, Position};
use ferroui_openxml::units::EMU_PER_TWIP;
use ferroui_openxml::{ct, rel, relative_target, schema, Element, Ns};
use std::sync::Arc;

const CHART: &str = "http://schemas.openxmlformats.org/drawingml/2006/chart";

/// The type of a workbook in a document.
const WORKBOOK: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// How the markup of a chart names a picture of the document for which it has no relationship yet.
const PICTURE: &str = "resource:";

impl Drawing {
    /// A chart in the line, from the index of its part.
    pub fn chart(resource: u32, size: (i64, i64), name: &str) -> Self {
        let chart =
            Element::new(Ns::C, "chart").with_attr_ns(Ns::R, "id", resource.to_string().as_str());
        Self::graphic(name, "", size, CHART, chart, Vec::new())
    }

    /// The index of the part with the chart that is shown. Those of the newer kinds, such as a
    /// waterfall, are not among them.
    pub fn chart_resource(&self) -> Option<u32> {
        let content = self.graphic_content()?;
        let chart = content
            .is(Ns::C, "chart")
            .then_some(content)
            .or_else(|| content.descendant(Ns::C, "chart"))?;
        chart.attr_ns(Ns::R, "id")?.parse().ok()
    }

    /// Lets the drawing show the chart of another part.
    fn set_chart_resource(&mut self, resource: u32) {
        self.edit(|place| {
            place.visit_mut(&mut |element| {
                if element.is(Ns::C, "chart") {
                    element.set_attr(Ns::R, "id", resource.to_string());
                }
            });
        });
    }
}

impl Document {
    /// The markup of the chart in the drawing at a position (`c:chartSpace`).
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
        let id = chart.child(Ns::C, "externalData")?.attr_ns(Ns::R, "id")?;
        let workbook = self.package.resolve(uri, id)?;
        self.package.part(&workbook)?.data().ok()
    }

    /// Adds the part of a chart. It takes over what the part `like` refers to: its style, its
    /// colors and, without another `workbook`, its data.
    fn add_chart(&mut self, chart: &Element, workbook: Option<&[u8]>, like: Option<u32>) -> u32 {
        let like = like
            .and_then(|like| self.resources.get(like))
            .map(|like| like.target.clone());
        let resources = Arc::clone(&self.resources);
        let package = self.package_mut();
        let uri = package.free_uri("/word/charts/chart", "xml");
        package.add_part(&uri, ct::CHART, Vec::new());
        if let Some(like) = like {
            // The parts are in the same folder, so the targets stay as they are.
            let same_folder =
                like.rsplit_once('/').map(|(folder, _)| folder) == Some("/word/charts");
            let known: Vec<_> = package.rels(&like).iter().cloned().collect();
            for mut relationship in known {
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
            let old = chart
                .child(Ns::C, "externalData")
                .and_then(|data| data.attr_ns(Ns::R, "id"))
                .map(str::to_owned);
            let relationships = package.rels_mut(&uri);
            if let Some(old) = old {
                relationships.remove(&old);
            }
            let target = relative_target(&uri, &data);
            let id = relationships.add(rel::EMBEDDED_PACKAGE, &target, false);
            chart
                .children
                .retain(|node| !matches!(node, ferroui_openxml::xml::Node::Element(child) if child.is(Ns::C, "externalData")));
            chart.push(
                Element::new(Ns::C, "externalData")
                    .with_attr_ns(Ns::R, "id", &*id)
                    .with_child(Element::new(Ns::C, "autoUpdate").with_attr("val", "0")),
            );
            schema::sort_children(&mut chart);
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
            relationship: rel::CHART.into(),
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
        let drawing = Drawing::chart(resource, (width, width * 7 / 12), name);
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
        self.change_drawing(at, |drawing| drawing.set_chart_resource(resource))
    }
}
