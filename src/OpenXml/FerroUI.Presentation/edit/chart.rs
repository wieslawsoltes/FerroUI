//! Charts: new ones, changes of their look, and the workbook with their data.

use super::{Editor, Merge, Selection};
use crate::model::{PlaceholderKind, Shape, ShapeContent};
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_openxml::{ct, rel, relative_target, resolve_target, schema, xml::Node, Element, Ns, Relationships};
use ferroui_openxml_charts::data::{self, WorkbookData};
use ferroui_openxml_charts::edit::{create, series_of_table, ChartEditor, SeriesData, SeriesIn};
use ferroui_openxml_charts::model::Categories;
use ferroui_openxml_charts::{sample_workbook, ChartKind, ChartSpace, Defaults, Place};
use ferroui_spreadsheet_core::calc::{areas_of, CalculationEnvironment};
use ferroui_spreadsheet_core::{parse_formula, CellRef, CellValue, DateSystem, RangeRef, SheetId, Workbook};
use ferroui_spreadsheet_xlsx::Source;
use std::sync::Arc;

/// The content type of a workbook that is a part of another file.
const WORKBOOK: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";

/// How the names of chart parts begin.
const CHARTS: &str = "/ppt/charts/chart";

/// The cells that a chart shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChartTable {
    pub sheet: SheetId,
    /// The names, the categories and the values.
    pub range: RangeRef,
    pub series_in: SeriesIn,
}

/// The workbook with the data of a chart.
#[derive(Clone, Debug)]
pub struct ChartWorkbook {
    pub workbook: Workbook,
    /// What is in its file beside the model.
    source: Source,
    /// The cells of the chart; `None` when they are in several places.
    pub table: Option<ChartTable>,
}

impl ChartTable {
    /// Where the series of a chart are, when together they are one table.
    fn of_chart(space: &Element, kind: ChartKind, workbook: &Workbook) -> Option<Self> {
        let environment = CalculationEnvironment::default();
        let first = workbook.sheet_at(0)?.id;
        let formulas = data::formulas(space);
        let mut table: Option<(SheetId, RangeRef)> = None;
        for formula in &formulas {
            for area in areas_of(workbook, &environment, &parse_formula(formula).ok()?, first)? {
                let (sheet, range) = table.get_or_insert((area.sheet, area.range));
                if *sheet != area.sheet {
                    return None;
                }
                let (start, end) = (range.start, range.end);
                *range = RangeRef::new(
                    CellRef::new(start.row.min(area.range.start.row), start.column.min(area.range.start.column)),
                    CellRef::new(end.row.max(area.range.end.row), end.column.max(area.range.end.column)),
                );
            }
        }
        let (sheet, range) = table?;
        // Only a table that gives the same series again.
        [SeriesIn::Columns, SeriesIn::Rows].into_iter().map(|series_in| Self { sheet, range, series_in }).find(
            |table| {
                let series = table.series(workbook, kind);
                let used = series.iter().flat_map(|series| {
                    let others = [&series.name, &series.categories, &series.sizes];
                    others.into_iter().flatten().chain([&series.values])
                });
                let used: Vec<&str> = used.map(|reference| &*reference.formula).collect();
                !used.is_empty()
                    && used.iter().all(|formula| formulas.iter().any(|known| known == formula))
                    && formulas.iter().all(|formula| used.contains(&&**formula))
            },
        )
    }

    /// The series of the cells for a kind of chart.
    pub fn series(&self, workbook: &Workbook, kind: ChartKind) -> Vec<SeriesData> {
        let data = WorkbookData { workbook, environment: &CalculationEnvironment::default(), sheet: self.sheet };
        series_of_table(data, self.range, kind, self.series_in)
    }
}

impl ChartWorkbook {
    /// The data that a new chart of a kind begins with.
    pub fn sample(kind: ChartKind) -> Self {
        let (mut workbook, range) = sample_workbook(kind);
        if let Some(sheet) = workbook.sheet_at(0).map(|sheet| sheet.id).and_then(|id| workbook.sheet_mut(id)) {
            // The names of the categories have room.
            Arc::make_mut(&mut sheet.columns).change(0, 0, |column| column.size = Some(12.0));
        }
        let table =
            workbook.sheet_at(0).map(|sheet| ChartTable { sheet: sheet.id, range, series_in: SeriesIn::Columns });
        Self { workbook, source: Source::default(), table }
    }

    /// A workbook with the values that are kept in the chart, for one whose workbook is missing.
    fn of_chart(space: &ChartSpace, kind: ChartKind) -> Self {
        let mut workbook = Workbook::default();
        let Some(sheet) = workbook.sheet_at(0).map(|sheet| sheet.id) else { return Self::sample(kind) };
        let mut last = CellRef::new(0, 0);
        if let Some(worksheet) = workbook.sheet_mut(sheet) {
            let mut put = |row: usize, column: usize, value: CellValue| {
                let cell = CellRef::new(row as u32, column as u32);
                last = CellRef::new(last.row.max(cell.row), last.column.max(cell.column));
                worksheet.cells.set_value(cell, &value);
            };
            let step = if kind.has_sizes() { 2 } else { 1 };
            for (index, (_, series)) in space.series().enumerate() {
                let column = 1 + index * step;
                if index == 0 {
                    let count = series.values.values.len();
                    for row in 0..count {
                        let value = match &series.categories {
                            Some(Categories::Numbers(numbers)) => {
                                numbers.values.get(row).copied().flatten().map(CellValue::Number)
                            }
                            Some(Categories::Texts(texts)) => {
                                let text = texts.levels.first().and_then(|level| level.get(row)?.as_deref());
                                text.map(CellValue::text)
                            }
                            None => None,
                        };
                        put(row + 1, 0, value.unwrap_or_else(|| CellValue::text((row + 1).to_string())));
                    }
                }
                let name = series.name().unwrap_or_else(|| format!("Series {}", index + 1));
                put(0, column, CellValue::text(name.as_str()));
                let sizes = series.sizes.as_ref().filter(|_| step > 1);
                for (column, values) in [(column, Some(&series.values)), (column + 1, sizes)] {
                    for (row, value) in values.into_iter().flat_map(|values| values.values.iter().enumerate()) {
                        if let Some(value) = value {
                            put(row + 1, column, CellValue::Number(*value));
                        }
                    }
                }
            }
        }
        let range = RangeRef::new(CellRef::new(0, 0), last);
        let table = Some(ChartTable { sheet, range, series_in: SeriesIn::Columns });
        Self { workbook, source: Source::default(), table }
    }

    /// What the file of the workbook has beside the cells, for an editor that saves it again.
    pub fn source(&self) -> &Source {
        &self.source
    }

    /// The same file with other cells.
    pub fn with(&self, workbook: Workbook, table: Option<ChartTable>) -> Self {
        Self { workbook, source: self.source.clone(), table }
    }

    /// Makes an Excel table of the cells of the chart, which grows with what is typed next to it, or
    /// finds the one that is there. Returns its number, or `None` for cells that cannot be one.
    pub fn make_table(&mut self) -> Option<u32> {
        let place = self.table?;
        let sheet = self.workbook.sheet(place.sheet)?;
        if let Some(known) = sheet.tables.iter().find(|table| table.range == place.range) {
            return Some(known.id);
        }
        // The names of the columns would become texts.
        let header = RangeRef::new(place.range.start, CellRef::new(place.range.start.row, place.range.end.column));
        let is_name = |cell: CellRef| matches!(sheet.cells.value(cell), CellValue::Text(_) | CellValue::Empty);
        let first = header.start;
        if place.range.row_count() < 2 || !header.cells().all(|cell| cell == first || is_name(cell)) {
            return None;
        }
        let mut workbook = self.workbook.clone();
        if matches!(workbook.sheet(place.sheet)?.cells.value(first), CellValue::Empty) {
            // As PowerPoint does it: a column has to have a name.
            workbook.sheet_mut(place.sheet)?.cells.set_value(first, &CellValue::text(" "));
        }
        let number = workbook.create_table(place.sheet, place.range, true, None).ok()?;
        let sheet = workbook.sheet_mut(place.sheet)?;
        let table = Arc::make_mut(&mut sheet.tables).iter_mut().find(|table| table.id == number)?;
        table.filter = None;
        self.workbook = workbook;
        Some(number)
    }

    fn to_file(&self) -> Option<Vec<u8>> {
        ferroui_spreadsheet_xlsx::write(&self.workbook, &self.source).ok()
    }
}

impl Editor {
    /// The selected chart. One of the newer kinds, which cannot be changed yet, is none.
    pub fn selected_chart(&self) -> Option<u32> {
        let id = self.selection().single()?;
        matches!(&self.sheet().shape(id)?.content, ShapeContent::Chart { is_extended: false, .. }).then_some(id)
    }

    /// The part of a chart.
    fn chart_uri(&self, id: u32) -> Option<String> {
        let sheet = self.sheet();
        match &sheet.shape(id)?.content {
            ShapeContent::Chart { relationship, is_extended: false, .. } => sheet.resolve(relationship),
            _ => None,
        }
    }

    /// The chart and its workbook as they are in the file, to see whether they are others.
    #[allow(clippy::type_complexity)]
    pub fn chart_files(&self, id: u32) -> Option<(Arc<[u8]>, Option<Arc<[u8]>>)> {
        let (package, uri) = (self.document().package(), self.chart_uri(id)?);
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
        let uri = self.chart_uri(id)?;
        let markup = self.chart_markup(id)?;
        let kind = self.chart_kind(id).or_else(|| {
            let mut copy = markup.clone();
            ChartEditor::new(&mut copy, Place::Slide).ok()?.group_kinds().into_iter().flatten().next()
        });
        let kind = kind.unwrap_or(ChartKind::ALL[0]);
        let package = self.document().package();
        let saved = package.related(&uri, rel::EMBEDDED_PACKAGE).and_then(|uri| package.part(&uri)?.data().ok());
        if let Some((workbook, source)) = saved.and_then(|data| ferroui_spreadsheet_xlsx::read(data).ok()) {
            let table = ChartTable::of_chart(&markup, kind, &workbook);
            return Some(ChartWorkbook { workbook, source, table });
        }
        Some(ChartWorkbook::of_chart(&ChartSpace::read(&markup, Defaults::Later).ok()?, kind))
    }

    /// Puts a chart on the slide: into the selected or the first empty placeholder for one, and else
    /// into the middle. It begins with data that suits its kind.
    pub fn insert_chart(&mut self, kind: ChartKind) -> Option<u32> {
        self.insert_chart_of(kind, &ChartWorkbook::sample(kind))
    }

    /// Puts a chart of some data on the slide.
    pub fn insert_chart_of(&mut self, kind: ChartKind, data: &ChartWorkbook) -> Option<u32> {
        let series = data.table?.series(&data.workbook, kind);
        let markup = create(kind, &series, Place::Slide, DateSystem::Date1900);
        let mut id = None;
        self.run("Insert Chart", None, |editor| {
            let uri = editor.document().package().free_uri(CHARTS, "xml");
            editor.write_chart(&uri, markup, Relationships::default(), data.to_file());
            let Some(relationship) = editor.change_sheet(|sheet| sheet.relate(rel::CHART, &uri)) else { return false };
            let place = editor.free_placeholder(&[PlaceholderKind::Object, PlaceholderKind::Chart]);
            let bounds = place.and_then(|id| Some(editor.laid().shape(id)?.transform.bounds));
            id = match place.zip(bounds) {
                Some((place, bounds)) => {
                    editor.change_sheet(|sheet| {
                        sheet.change_shape(place, |shape| shape.become_content(Shape::chart(&relationship, bounds)));
                    });
                    Some(place)
                }
                None => {
                    let (width, height) = editor.document().sheet_size(editor.view());
                    // As large as PowerPoint makes it, in slides that are large enough.
                    let size = ((width * 2 / 3).min(9 * EMU_PER_INCH), (height * 3 / 4).min(6 * EMU_PER_INCH));
                    let shape = Shape::chart(&relationship, editor.middle(size));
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
            markup.children.retain(|node| !matches!(node, Node::Element(child) if child.is(Ns::C, "externalData")));
            let update = Element::new(Ns::C, "autoUpdate").with_attr("val", "0");
            markup.push(Element::new(Ns::C, "externalData").with_attr_ns(Ns::R, "id", id).with_child(update));
            schema::sort_children(&mut markup);
            self.state.document.add_part(&file, WORKBOOK, data, None);
        }
        self.state.document.add_part(uri, ct::CHART, markup.to_part(), Some(relationships));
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
        let Some(ShapeContent::Chart { relationship, .. }) = sheet.shape(id).map(|shape| &shape.content) else {
            return false;
        };
        let document = self.document();
        let is_shared = count(&sheet.shapes, relationship) > 1 || document.uses_of_part(&old) > 1;
        let uri = if is_shared { document.package().free_uri(CHARTS, "xml") } else { old.clone() };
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
            let relationship = sheet.relate(rel::CHART, &uri);
            sheet.change_shape(id, |shape| shape.set_chart(&relationship))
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
        let Ok(mut chart) = ChartEditor::new(&mut markup, Place::Slide) else { return false };
        if !change(&mut chart) || markup == before {
            return false;
        }
        self.run(name, None, |editor| editor.put_chart(id, markup, None))
    }

    /// Changes the data of a chart. The series follow the table of the workbook; without one they
    /// stay where they are, and get the new values.
    pub fn set_chart_data(&mut self, id: u32, data: &ChartWorkbook) -> bool {
        let Some(mut markup) = self.chart_markup(id) else { return false };
        let Some(first) = data.workbook.sheet_at(0) else { return false };
        let series = {
            let Ok(chart) = ChartEditor::new(&mut markup, Place::Slide) else { return false };
            let kind = chart.kind().or_else(|| chart.group_kinds().into_iter().flatten().next());
            data.table.zip(kind).map(|(table, kind)| table.series(&data.workbook, kind))
        };
        match series.filter(|series| !series.is_empty()) {
            Some(series) => {
                let Ok(mut chart) = ChartEditor::new(&mut markup, Place::Slide) else { return false };
                chart.set_data(&series);
            }
            None => {
                let environment = CalculationEnvironment::default();
                let source = WorkbookData { workbook: &data.workbook, environment: &environment, sheet: first.id };
                data::refresh(&mut markup, &source);
            }
        }
        let Some(file) = data.to_file() else { return false };
        self.run("Edit Data", Some(Merge::ChartData(id)), |editor| editor.put_chart(id, markup, Some(file)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::tests::{check, editor};
    use crate::model::Presentation;
    use ferroui_openxml_charts::edit::{AxisScale, GroupSetting};
    use ferroui_openxml_charts::{Part, Stacking};

    const COLUMNS: ChartKind = ChartKind::Column(Stacking::None);

    fn values(editor: &Editor, id: u32) -> Vec<Vec<Option<f64>>> {
        let space = ChartSpace::read(&editor.chart_markup(id).unwrap(), Defaults::Later).unwrap();
        space.series().map(|(_, series)| series.values.values.clone()).collect()
    }

    #[test]
    fn a_new_chart_has_a_workbook_and_is_drawn() {
        let mut editor = editor();
        editor.new_slide(Some((0, 1)));
        for kind in ChartKind::ALL {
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
}
