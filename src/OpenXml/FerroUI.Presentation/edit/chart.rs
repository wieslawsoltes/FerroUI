//! Charts: new ones, changes of their look, and the workbook with their data.

use super::{Editor, Merge, Selection};
use crate::model::{PlaceholderKind, Shape, ShapeContent, SheetRef};
use ferroui_openxml::compatibility::chart_requirement;
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_openxml::{ct, rel, relative_target, resolve_target, schema, xml::Node, Element, Ns, Relationships};
use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::{with_all_series, ChartKind, ChartWorkbook, Defaults, Place};
use std::sync::Arc;

/// The content type of a workbook that is a part of another file.
const WORKBOOK: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// How the names of chart parts begin, their type and their relationship. The kinds that came with Office
/// 2016 have others.
const fn chart_part(is_extended: bool) -> (&'static str, &'static str, &'static str) {
    if is_extended {
        ("/ppt/charts/chartEx", ct::EXTENDED_CHART, rel::EXTENDED_CHART)
    } else {
        ("/ppt/charts/chart", ct::CHART, rel::CHART)
    }
}

/// Tells a chart which relationship its workbook has.
fn set_external_data(markup: &mut Element, id: &str) {
    let is_extended = markup.is(Ns::CX, "chartSpace");
    let ns = if is_extended { Ns::CX } else { Ns::C };
    let data = Element::new(ns, "externalData").with_attr_ns(Ns::R, "id", id);
    let is_old = |node: &Node| matches!(node, Node::Element(child) if child.is(ns, "externalData"));
    if !is_extended {
        markup.children.retain(|node| !is_old(node));
        markup.push(data.with_child(Element::new(ns, "autoUpdate").with_attr("val", "0")));
        schema::sort_children(markup);
    } else if let Some(chart_data) = markup.child_mut(ns, "chartData") {
        chart_data.children.retain(|node| !is_old(node));
        chart_data.children.insert(0, Node::Element(data.with_attr_ns(ns, "autoUpdate", "0")));
    }
}

impl Editor {
    /// The selected chart.
    pub fn selected_chart(&self) -> Option<u32> {
        let id = self.selection().single()?;
        matches!(&self.sheet().shape(id)?.content, ShapeContent::Chart { .. }).then_some(id)
    }

    /// The part of a chart.
    fn chart_uri(&self, id: u32) -> Option<String> {
        self.chart_uri_in(self.view(), id)
    }

    fn chart_uri_in(&self, view: SheetRef, id: u32) -> Option<String> {
        let sheet = self.document().sheet(view)?;
        match &sheet.shape(id)?.content {
            ShapeContent::Chart { relationship, .. } => sheet.resolve(relationship),
            _ => None,
        }
    }

    /// The chart and its workbook as they are in the file, to see whether they are others.
    #[allow(clippy::type_complexity)]
    pub fn chart_files(&self, view: SheetRef, id: u32) -> Option<(Arc<[u8]>, Option<Arc<[u8]>>)> {
        let (package, uri) = (self.document().package(), self.chart_uri_in(view, id)?);
        let data = |uri: &str| package.part(uri)?.data().ok();
        Some((data(&uri)?, package.related(&uri, rel::EMBEDDED_PACKAGE).and_then(|uri| data(&uri))))
    }

    /// The markup of a chart, `c:chartSpace`.
    pub fn chart_markup(&self, id: u32) -> Option<Element> {
        self.document().package().part(&self.chart_uri(id)?)?.element().ok()
    }

    /// The kind of a chart; `None` for one that has several.
    pub fn chart_kind(&self, id: u32) -> Option<ChartKind> {
        ChartEditor::new(&mut self.chart_markup(id)?, Place::Slide).ok()?.kind()
    }

    /// The workbook of a chart. Where it has none, or a link to one somewhere else, the values that
    /// are kept in the chart are in a new one.
    pub fn chart_workbook(&self, id: u32) -> Option<ChartWorkbook> {
        let (uri, package) = (self.chart_uri(id)?, self.document().package());
        let file = package.related(&uri, rel::EMBEDDED_PACKAGE).and_then(|uri| package.part(&uri)?.data().ok());
        ChartWorkbook::read(&self.chart_markup(id)?, Defaults::Later, file)
    }

    /// Puts a chart on the slide: into the selected or the first empty placeholder for one, and else
    /// into the middle. It begins with data that suits its kind.
    pub fn insert_chart(&mut self, kind: ChartKind) -> Option<u32> {
        self.insert_chart_of(kind, &ChartWorkbook::sample(kind))
    }

    /// Puts a chart of some data on the slide.
    pub fn insert_chart_of(&mut self, kind: ChartKind, data: &ChartWorkbook) -> Option<u32> {
        let markup = data.chart(kind, Place::Slide)?;
        let mut id = None;
        self.run("Insert Chart", None, |editor| {
            let requirement = chart_requirement(&markup);
            let (name, _, rel_type) = chart_part(requirement.is_some());
            let uri = editor.document().package().free_uri(name, "xml");
            editor.write_chart(&uri, markup, Relationships::default(), data.to_file());
            let Some(relationship) = editor.change_sheet(|sheet| sheet.relate(rel_type, &uri)) else { return false };
            let chart = |bounds| Shape::chart(&relationship, requirement, bounds);
            let place = editor.free_placeholder(&[PlaceholderKind::Object, PlaceholderKind::Chart]);
            let bounds = place.and_then(|id| Some(editor.laid().shape(id)?.transform.bounds));
            id = match place.zip(bounds) {
                Some((place, bounds)) => {
                    editor.change_sheet(|sheet| {
                        sheet.change_shape(place, |shape| shape.become_content(chart(bounds)));
                    });
                    Some(place)
                }
                None => {
                    let (width, height) = editor.document().sheet_size(editor.view());
                    // As large as PowerPoint makes it, in slides that are large enough.
                    let size = ((width * 2 / 3).min(9 * EMU_PER_INCH), (height * 3 / 4).min(6 * EMU_PER_INCH));
                    let shape = chart(editor.middle(size));
                    editor.change_sheet(|sheet| sheet.add_shape(shape, "Chart"))
                }
            };
            editor.state.selection = id.map(Selection::shape).unwrap_or_default();
            id.is_some()
        });
        id
    }

    /// Writes the part of a chart, and that of its workbook when there is a new one.
    fn write_chart(
        &mut self,
        uri: &str,
        mut markup: Element,
        mut relationships: Relationships,
        workbook: Option<Vec<u8>>,
    ) {
        if let Some(data) = workbook {
            let known = relationships.of_type(rel::EMBEDDED_PACKAGE).map(|known| resolve_target(uri, &known.target));
            let document = self.document();
            let own = known.filter(|file| document.uses_of_part(file) <= 1 && file.ends_with(".xlsx"));
            let file =
                own.unwrap_or_else(|| document.package().free_uri("/ppt/embeddings/Microsoft_Excel_Worksheet", "xlsx"));
            relationships.retain(|known| &*known.rel_type != rel::EMBEDDED_PACKAGE);
            let id = relationships.add(rel::EMBEDDED_PACKAGE, &relative_target(uri, &file), false);
            set_external_data(&mut markup, &id);
            self.state.document.add_part(&file, WORKBOOK, data, None);
        }
        let (_, content_type, _) = chart_part(markup.is(Ns::CX, "chartSpace"));
        self.state.document.add_part(uri, content_type, markup.to_part(), Some(relationships));
    }

    /// Replaces the markup of a chart, and its workbook. The other slides and shapes that show the
    /// same part keep what they have.
    pub(super) fn put_chart(&mut self, id: u32, markup: Element, workbook: Option<Vec<u8>>) -> bool {
        fn count(shapes: &[Arc<Shape>], wanted: &str) -> usize {
            let of_shape = |shape: &Arc<Shape>| match &shape.content {
                ShapeContent::Chart { relationship, .. } => usize::from(&**relationship == wanted),
                _ => count(shape.children(), wanted),
            };
            shapes.iter().map(of_shape).sum()
        }
        let Some(old) = self.chart_uri(id) else { return false };
        let sheet = self.sheet();
        let Some(ShapeContent::Chart { relationship, is_extended, .. }) = sheet.shape(id).map(|shape| &shape.content)
        else {
            return false;
        };
        let requirement = chart_requirement(&markup);
        let (name, _, rel_type) = chart_part(requirement.is_some());
        let document = self.document();
        let is_shared = count(&sheet.shapes, relationship) > 1 || document.uses_of_part(&old) > 1;
        // A part cannot become one of another type.
        let is_new = is_shared || *is_extended != requirement.is_some();
        let uri = if is_new { document.package().free_uri(name, "xml") } else { old.clone() };
        let mut relationships = Relationships::default();
        for known in document.package().rels(&old) {
            let mut known = known.clone();
            if !known.external {
                known.target = relative_target(&uri, &resolve_target(&old, &known.target)).into();
            }
            relationships.insert(known);
        }
        self.write_chart(&uri, markup, relationships, workbook);
        let changed = self.change_sheet(|sheet| {
            let relationship = sheet.relate(rel_type, &uri);
            sheet.change_shape(id, |shape| shape.set_chart(&relationship, requirement))
        });
        changed.flatten().is_some()
    }

    /// Changes a chart: its kind, its elements and their look.
    pub fn change_chart(
        &mut self,
        id: u32,
        name: &'static str,
        change: impl FnOnce(&mut ChartEditor<'_>) -> bool,
    ) -> bool {
        let Some(mut markup) = self.chart_markup(id) else { return false };
        let before = markup.clone();
        let is_changed = with_all_series(&mut markup, |markup| {
            ChartEditor::new(markup, Place::Slide).is_ok_and(|mut chart| change(&mut chart))
        });
        if !is_changed || markup == before {
            return false;
        }
        self.run(name, None, |editor| editor.put_chart(id, markup, None))
    }

    /// Changes the data of a chart. The series follow the table of the workbook; without one they
    /// stay where they are, and get the new values.
    pub fn set_chart_data(&mut self, id: u32, data: &ChartWorkbook) -> bool {
        let Some(mut markup) = self.chart_markup(id) else { return false };
        if !data.write_to(&mut markup, Place::Slide) {
            return false;
        }
        let Some(file) = data.to_file() else { return false };
        self.run("Edit Data", Some(Merge::ChartData(id)), |editor| editor.put_chart(id, markup, Some(file)))
    }

    /// The same for a chart on any sheet. The one that is shown stays.
    pub fn set_chart_data_in(&mut self, view: SheetRef, id: u32, data: &ChartWorkbook) -> bool {
        self.run("Edit Data", Some(Merge::ChartData(id)), |editor| {
            let shown = std::mem::replace(&mut editor.state.view, view);
            let is_changed = editor.set_chart_data(id, data);
            editor.state.view = shown;
            is_changed
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::tests::{check, editor};
    use crate::model::Presentation;
    use ferroui_openxml_charts::edit::{AxisScale, GroupSetting, SeriesIn};
    use ferroui_openxml_charts::{ChartSpace, Part, Stacking};
    use ferroui_spreadsheet_core::{CellRef, CellValue};

    const COLUMNS: ChartKind = ChartKind::Column(Stacking::None);

    fn values(editor: &Editor, id: u32) -> Vec<Vec<Option<f64>>> {
        let space = ChartSpace::read(&editor.chart_markup(id).unwrap(), Defaults::Later).unwrap();
        space.series().map(|(_, series)| series.values.values.clone()).collect()
    }

    #[test]
    fn a_new_chart_has_a_workbook_and_is_drawn() {
        let mut editor = editor();
        editor.new_slide(Some((0, 1)));
        for kind in ChartKind::ALL.iter().chain(ChartKind::EXTENDED) {
            let id = editor.insert_chart(*kind).unwrap();
            assert_eq!(editor.selected_chart(), Some(id));
            assert_eq!(editor.chart_kind(id), Some(*kind), "{}", kind.name());
            let laid = editor.laid();
            let chart = editor.renderer().chart(laid.shape(id).unwrap()).unwrap();
            assert!(chart.counts().0 > 0 && !chart.drawing.parts.is_empty(), "{}", kind.name());
            let data = editor.chart_workbook(id).unwrap();
            assert!(data.table.is_some(), "{}", kind.name());
        }
        check(&editor);
        let sheet = editor.sheet();
        let places = sheet.shapes.iter().filter(|shape| shape.placeholder.is_some());
        let in_places = places.filter(|shape| matches!(shape.content, ShapeContent::Chart { .. })).count();
        assert_eq!(in_places, 1, "the first chart is in the empty placeholder");
    }

    #[test]
    fn the_data_of_a_chart_is_changed_in_its_workbook() {
        let mut editor = editor();
        let id = editor.insert_chart(COLUMNS).unwrap();
        let first = values(&editor, id);
        let mut data = editor.chart_workbook(id).unwrap();
        let table = data.table.as_mut().unwrap();
        let sheet = data.workbook.sheet_mut(table.sheet).unwrap();
        sheet.cells.set_value(CellRef::new(1, 1), &CellValue::Number(99.0));
        sheet.cells.set_value(CellRef::new(5, 0), &CellValue::text("More"));
        sheet.cells.set_value(CellRef::new(5, 2), &CellValue::Number(7.0));
        table.range.end.row = 5;
        assert!(editor.set_chart_data(id, &data));
        let after = values(&editor, id);
        assert_eq!((after.len(), after[0][0], after[0][4], after[1][4]), (3, Some(99.0), None, Some(7.0)));
        let again = editor.chart_workbook(id).unwrap();
        assert_eq!(again.table, data.table);
        let sheet = again.workbook.sheet_at(0).unwrap();
        assert_eq!(sheet.cells.value(CellRef::new(5, 0)), CellValue::text("More"));
        check(&editor);
        // All changes of the cells are one step.
        assert!(editor.set_chart_data(id, &ChartWorkbook::sample(COLUMNS)));
        assert!(editor.undo());
        assert_eq!(values(&editor, id), first);
        assert_eq!(editor.undo_name(), Some("Insert Chart"));
    }

    #[test]
    fn rows_can_be_the_series() {
        let mut editor = editor();
        let id = editor.insert_chart(COLUMNS).unwrap();
        let mut data = editor.chart_workbook(id).unwrap();
        data.table.as_mut().unwrap().series_in = SeriesIn::Rows;
        assert!(editor.set_chart_data(id, &data));
        assert_eq!(values(&editor, id).len(), 4);
        assert_eq!(editor.chart_workbook(id).unwrap().table.unwrap().series_in, SeriesIn::Rows);
    }

    #[test]
    fn a_copy_of_a_chart_is_a_chart_of_its_own() {
        let mut editor = editor();
        let one = editor.insert_chart(COLUMNS).unwrap();
        assert!(editor.duplicate());
        let two = editor.selected_chart().unwrap();
        assert_ne!(one, two);
        let before = editor.chart_markup(one);
        assert!(editor.change_chart(two, "Chart Title", |chart| chart.set_title(Part::Title, Some("Two"))));
        assert_eq!(editor.chart_markup(one), before);
        assert_ne!(editor.chart_markup(two), before);
        let mut data = editor.chart_workbook(two).unwrap();
        data.table.as_mut().unwrap().range.end.column = 1;
        assert!(editor.set_chart_data(two, &data));
        assert_eq!((values(&editor, one).len(), values(&editor, two).len()), (3, 1));
        assert!(editor.chart_workbook(one).unwrap().table.is_some());
        check(&editor);
    }

    #[test]
    fn a_chart_without_a_workbook_gets_one() {
        let mut editor = editor();
        for kind in [COLUMNS, ChartKind::ALL.iter().copied().find(|kind| kind.has_sizes()).unwrap()] {
            let id = editor.insert_chart(kind).unwrap();
            let uri = editor.chart_uri(id).unwrap();
            let before = values(&editor, id);
            let markup = editor.chart_markup(id).unwrap();
            editor.state.document.add_part(&uri, ct::CHART, markup.to_part(), Some(Relationships::default()));
            let data = editor.chart_workbook(id).unwrap();
            assert!(editor.set_chart_data(id, &data), "{}", kind.name());
            assert_eq!(values(&editor, id), before, "{}", kind.name());
            assert!(editor.chart_workbook(id).unwrap().table.is_some());
        }
        check(&editor);
    }

    #[test]
    fn what_is_deleted_does_not_stay_in_the_file() {
        let mut editor = editor();
        let count = |editor: &Editor| editor.document().to_package().parts().len();
        let before = count(&editor);
        editor.insert_chart(COLUMNS).unwrap();
        assert_eq!(count(&editor), before + 2);
        assert!(editor.delete());
        assert_eq!(count(&editor), before);
        // The same for a chart that was in the file.
        editor.insert_chart(COLUMNS).unwrap();
        let file = editor.document().save().unwrap();
        let mut editor = Editor::new(std::rc::Rc::clone(editor.renderer()), Presentation::open(file).unwrap());
        let id = editor.sheet().shapes.last().unwrap().id;
        editor.select(Selection::shape(id));
        assert!(editor.selected_chart().is_some() && editor.delete());
        assert_eq!(count(&editor), before);
    }

    #[test]
    fn parts_of_a_chart_are_changed() {
        let mut editor = editor();
        let id = editor.insert_chart(COLUMNS).unwrap();
        assert!(editor.change_chart(id, "Gap Width", |chart| chart.set_group_value(0, GroupSetting::GapWidth, 50.0)));
        assert!(!editor.change_chart(id, "Gap Width", |chart| chart.set_group_value(0, GroupSetting::GapWidth, 50.0)));
        let kind = ChartKind::ALL.iter().copied().find(|kind| kind.name() == "Line").unwrap();
        assert!(editor.change_chart(id, "Change Chart Type", |chart| chart.set_kind(kind)));
        assert_eq!(editor.chart_kind(id), Some(kind));
        let axis = ChartSpace::read(&editor.chart_markup(id).unwrap(), Defaults::Later).unwrap().chart.plot.axes[1].id;
        let scale = AxisScale { minimum: Some(1.0), ..AxisScale::default() };
        assert!(editor.change_chart(id, "Axis", |chart| chart.set_scale(axis, &scale)));
        check(&editor);
    }

    /// The element of the last shape as it is in the file.
    fn written(editor: &Editor) -> Element {
        editor.sheet().shapes.last().unwrap().write()
    }

    fn requires(element: &Element) -> Option<&str> {
        element.elements().next()?.attr("Requires")
    }

    #[test]
    fn a_chart_of_office_2016_is_in_a_choice() {
        let mut editor = editor();
        for (kind, required) in [(ChartKind::Waterfall, "cx1"), (ChartKind::Funnel, "cx2")] {
            let id = editor.insert_chart(kind).unwrap();
            let uri = editor.chart_uri(id).unwrap();
            assert!(uri.starts_with("/ppt/charts/chartEx"), "{uri}");
            assert_eq!(editor.document().package().part(&uri).unwrap().content_type(), ct::EXTENDED_CHART);
            let element = written(&editor);
            assert_eq!(requires(&element), Some(required));
            let note = ferroui_openxml::compatibility::fallback(&element).unwrap().elements().next().unwrap();
            let again = Shape::read(note).unwrap();
            let sheet = editor.sheet();
            let shape = sheet.shape(id).unwrap();
            assert_eq!((again.id, &again.name), (id, &shape.name));
            assert_eq!(again.properties.transform, shape.properties.transform);
            assert!(again.text.is_some());
        }
        check(&editor);
        // It is the same chart when the file is opened again.
        let file = editor.document().save().unwrap();
        let mut editor = Editor::new(std::rc::Rc::clone(editor.renderer()), Presentation::open(file).unwrap());
        let id = editor.sheet().shapes.last().unwrap().id;
        editor.select(Selection::shape(id));
        assert_eq!(editor.selected_chart().and_then(|id| editor.chart_kind(id)), Some(ChartKind::Funnel));
        let mut data = editor.chart_workbook(id).unwrap();
        let table = data.table.unwrap();
        data.workbook.sheet_mut(table.sheet).unwrap().cells.set_value(CellRef::new(1, 1), &CellValue::Number(99.0));
        assert!(editor.set_chart_data(id, &data));
        assert_eq!(values(&editor, id)[0][0], Some(99.0));
        assert!(editor.chart_workbook(id).unwrap().table.is_some());
        // A copy has a part of its own.
        assert!(editor.duplicate());
        let copy = editor.selected_chart().unwrap();
        assert!(editor.change_chart(copy, "Chart Title", |chart| chart.set_title(Part::Title, Some("Two"))));
        assert_ne!(editor.chart_uri(copy), editor.chart_uri(id));
        check(&editor);
    }

    #[test]
    fn a_chart_becomes_one_of_the_other_markup() {
        let mut editor = editor();
        let id = editor.insert_chart(COLUMNS).unwrap();
        let count = |editor: &Editor| editor.document().to_package().parts().len();
        let before = count(&editor);
        for kind in [ChartKind::Treemap, ChartKind::Waterfall, COLUMNS, ChartKind::Histogram] {
            assert!(editor.change_chart(id, "Chart Type", |chart| chart.set_kind(kind)), "{}", kind.name());
            assert_eq!(editor.chart_kind(id), Some(kind));
            assert_eq!(written(&editor).is(Ns::MC, "AlternateContent"), kind.is_extended());
            assert_eq!(editor.chart_uri(id).unwrap().contains("chartEx"), kind.is_extended());
            assert!(editor.chart_workbook(id).unwrap().table.is_some(), "{}", kind.name());
            assert_eq!(values(&editor, id).len(), if kind.is_extended() { 1 } else { 3 }, "{}", kind.name());
            assert_eq!(count(&editor), before, "the part of the other kind is not in the file");
            check(&editor);
        }
        assert!(editor.undo());
        assert_eq!(editor.chart_kind(id), Some(COLUMNS));
        assert!(!written(&editor).is(Ns::MC, "AlternateContent"));
    }
}
