//! Charts: `Chart`, and what `ChartObject` has of its own. The parts of a chart are the classes that
//! all applications share.

use crate::excel::failed;
use crate::range::{self, CharacterSource, Range};
use crate::reference;
use crate::shapes::{self, old_object, put_new, Area, Drawn, OldObject, Shape, Shapes};
use crate::sheets::{add_sheet_members, sheet_object, SheetLike, SheetObject, SheetPlace};
use crate::{application, Book, Excel};
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::properties::{ShapeProperties, ShapeStyle};
use ferroui_drawingml::theme::Theme;
use ferroui_openxml::Element;
use ferroui_openxml_charts::data::{self, DataSource, WorkbookData};
use ferroui_openxml_charts::edit::{self, create, data_of, series_of_areas, ChartEditor, SeriesData, SeriesIn};
use ferroui_openxml_charts::model::LegendPosition;
use ferroui_openxml_charts::{pivot, ChartDrawing, ChartKind, ChartSpace, Defaults, Part, Place, Stacking};
use ferroui_spreadsheet_core::drawing::{Anchor, Drawing, DrawingContent};
use ferroui_spreadsheet_core::formula::{parse_formula, r1c1_to_a1};
use ferroui_spreadsheet_core::pivot::PivotTable;
use ferroui_spreadsheet_core::{CellRef, RangeRef, SheetId, SheetKind};
use ferroui_spreadsheet_xlsx::{shapes as markup, DrawingObject};
use ferroui_visualbasic_host::charts::{
    add_chart_classes, add_chart_members, kind_of_number, set_chart_kind, ChartOwner, ChartPart, HasChart, PartOf,
};
use ferroui_visualbasic_host::drawing::DrawnObject;
use ferroui_visualbasic_runtime::{
    Call, CallKind, ClassBuilder, Connections, Fault, HostObject, Library, Machine, Object, Outcome, Value,
};
use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;

/// `xlColumnClustered`
pub(crate) const USUAL_KIND: i32 = 51;

/// How many charts are kept as they were read.
const MOST_SPACES: usize = 16;

/// The size of the chart of a chart sheet in points.
const SHEET_SIZE: (f64, f64) = (691.2, 504.0);

/// A chart of a workbook.
#[derive(Clone)]
struct ExcelChart {
    place: SheetPlace,
    /// The drawing of a worksheet; `None` for a chart sheet.
    drawing: Option<u32>,
}

/// `Chart`: one on a worksheet or a chart sheet.
pub(crate) struct Chart {
    chart: ExcelChart,
    connections: Rc<Connections>,
}

impl HostObject for Chart {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Chart")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        (other as &dyn Any).downcast_ref::<Self>().is_some_and(|other| other.chart.key() == self.chart.key())
    }

    fn connections(&self) -> Option<&Connections> {
        Some(&self.connections)
    }
}

impl Chart {
    pub fn of_sheet(place: SheetPlace) -> Self {
        let connections = place.excel.connections_of(place.book.id(), place.id);
        Self { chart: ExcelChart { place, drawing: None }, connections }
    }

    pub fn of_drawing(place: SheetPlace, id: u32) -> Self {
        // The chart of a chart sheet is the sheet.
        if place.read(|_, sheet| sheet.kind == SheetKind::Chart).unwrap_or(false) {
            return Self::of_sheet(place);
        }
        let connections = place.excel.connections_of_chart(place.book.id(), place.id, id);
        Self { chart: ExcelChart { place, drawing: Some(id) }, connections }
    }

    fn shape(&self) -> Outcome<Shape> {
        Ok(shapes::shape(&self.chart.place, self.chart.id()?))
    }
}

impl SheetLike for Chart {
    /// The chart sheet.
    fn place(&self) -> Outcome<SheetPlace> {
        match self.chart.drawing {
            None => Ok(self.chart.place.clone()),
            Some(_) => Err(failed("This member can only be used for a chart sheet.")),
        }
    }
}

impl HasChart for Chart {
    fn chart(&self) -> Outcome<Rc<dyn ChartOwner>> {
        Ok(Rc::new(self.chart.clone()))
    }
}

impl ExcelChart {
    fn excel(&self) -> &Excel {
        &self.place.excel
    }

    /// The number of the drawing that the chart is.
    fn id(&self) -> Outcome<u32> {
        if let Some(id) = self.drawing {
            return Ok(id);
        }
        let first = self.place.read(|_, sheet| {
            sheet
                .drawings
                .iter()
                .find(|own| markup::object_of(own).is_some_and(|object| object.chart().is_some()))
                .map(|own| own.id)
        })?;
        first.ok_or_else(|| failed("The sheet has no chart."))
    }

    fn object_of(&self) -> Outcome<DrawingObject> {
        let id = self.id()?;
        let object = self.place.read(|_, sheet| {
            let drawing = sheet.drawings.iter().find(|own| own.id == id)?;
            markup::object_of(drawing).filter(|object| object.chart().is_some()).cloned()
        })?;
        object.ok_or_else(|| Fault::error(424))
    }

    fn markup(&self) -> Outcome<Arc<Element>> {
        let object = self.object_of()?;
        object.chart().and_then(|part| part.markup()).cloned().ok_or_else(|| failed("The chart cannot be read."))
    }

    /// Changes the markup; nothing is changed where `work` returns `false`.
    fn change(&self, work: impl FnOnce(&mut Element) -> Outcome<bool>) -> Outcome<bool> {
        let (object, old) = (self.object_of()?, self.markup()?);
        let mut space = Element::clone(&old);
        if !work(&mut space)? {
            return Ok(false);
        }
        if space != *old {
            let (id, sheet) = (self.id()?, self.place.id);
            let content = DrawingContent::Other(Arc::new(object.with_chart(space)));
            self.excel().write(&self.place.book, |workbook| {
                workbook.change_drawings(sheet, &[id], |drawing| drawing.content = content.clone())
            })?;
        }
        Ok(true)
    }

    /// Calls `work` with the cells of the workbook.
    fn with_workbook<T>(&self, work: impl FnOnce(WorkbookData<'_>) -> T) -> Outcome<T> {
        with_workbook(&self.place, work)
    }

    /// What the cells of a range are for this chart.
    fn data_of(&self, machine: &mut Machine, source: &Value, by_rows: Option<bool>) -> Outcome<Data> {
        ChartOwner::settle(self, machine)?;
        let range = match source {
            Value::Object(Some(object)) => object.downcast::<Range>().cloned().ok_or_else(Fault::mismatch)?,
            _ => return Err(Fault::mismatch()),
        };
        if range.book.id() != self.place.book.id() {
            return Err(failed("The data of a chart has to be in the same workbook."));
        }
        let mut kind = None;
        self.edit(&mut |editor, _| {
            kind = editor.kind();
            false
        })?;
        let place = SheetPlace { id: range.sheet, ..self.place.clone() };
        data_at(&place, kind.unwrap_or(ChartKind::Column(Stacking::None)), &range.areas()?, by_rows)
    }

    fn append(&self, new: &[SeriesData]) -> Outcome<()> {
        let space = self.space()?;
        let mut all = self.with_workbook(|data| data_of(&space, &data))?;
        all.extend_from_slice(new);
        self.edit(&mut |editor, _| {
            editor.set_data(&all);
            true
        })
        .map(drop)
    }
}

fn with_workbook<T>(place: &SheetPlace, work: impl FnOnce(WorkbookData<'_>) -> T) -> Outcome<T> {
    place.excel.settle();
    let environment = reference::environment_of(&place.excel, &place.book)?;
    place.excel.read(&place.book, |workbook| work(WorkbookData { workbook, environment: &environment, sheet: place.id }))
}

/// What a chart shows.
struct Data {
    series: Vec<SeriesData>,
    /// The worksheet and the name of a pivot table.
    table: Option<(Arc<str>, Arc<str>)>,
}

impl Data {
    /// Writes down which pivot table it is.
    fn mark(&self, space: &mut Element, book: &str) {
        if let Some((sheet, table)) = &self.table {
            pivot::set_table(space, book, sheet, table);
            pivot::set_shows_buttons(space, true);
        }
    }
}

/// The data of cells for a kind of chart.
fn data_at(place: &SheetPlace, kind: ChartKind, areas: &[RangeRef], by_rows: Option<bool>) -> Outcome<Data> {
    with_workbook(place, |data| {
        let sheet = data.workbook.sheet(place.id);
        let found: Option<(Arc<str>, &PivotTable)> = sheet.zip(areas.first()).and_then(|(sheet, area)| {
            Some((sheet.name.clone(), sheet.pivots.iter().find(|table| table.range.contains(area.start))?))
        });
        if let Some((name, table)) = found.filter(|_| pivot::can_show_table(kind)) {
            let series = pivot::series_of_table(data, place.id, table);
            return Data { series, table: Some((name, table.name.clone())) };
        }
        let series_in = by_rows.map(|by_rows| if by_rows { SeriesIn::Rows } else { SeriesIn::Columns });
        let series = series_of_areas(data, areas, kind, series_in.unwrap_or_else(|| SeriesIn::of_areas(areas)));
        Data { series, table: None }
    })
}

impl ChartOwner for ExcelChart {
    fn library(&self) -> &'static str {
        "Excel"
    }

    fn application(&self) -> Object {
        application::object(self.excel())
    }

    fn object(&self) -> Object {
        Object::new(match self.drawing {
            Some(id) => Chart::of_drawing(self.place.clone(), id),
            None => Chart::of_sheet(self.place.clone()),
        })
    }

    fn key(&self) -> (u64, u64) {
        (self.place.book.id(), u64::from(self.place.id.0) << 32 | u64::from(self.id().unwrap_or(0)))
    }

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)> {
        Ok((self.place.theme()?, ColorMap::default()))
    }

    fn space(&self) -> Outcome<Rc<ChartSpace>> {
        let markup = self.markup()?;
        let known = &self.excel().0.spaces;
        if let Some((_, space)) = known.borrow().iter().find(|own| Arc::ptr_eq(&own.0, &markup)) {
            return Ok(space.clone());
        }
        let space = Rc::new(ChartSpace::read(&markup, Defaults::Later).map_err(failed)?);
        let mut known = known.borrow_mut();
        if known.len() >= MOST_SPACES {
            known.remove(0);
        }
        known.push((markup, space.clone()));
        Ok(space)
    }

    fn edit(&self, work: &mut dyn FnMut(&mut ChartEditor<'_>, &ChartSpace) -> bool) -> Outcome<bool> {
        let old = self.space()?;
        self.change(|space| Ok(work(&mut ChartEditor::new(space, Place::Worksheet).map_err(failed)?, &old)))
    }

    fn with_data(&self, work: &mut dyn FnMut(&dyn DataSource)) -> Outcome<()> {
        self.with_workbook(|data| work(&data))
    }

    fn settle(&self, machine: &mut Machine) -> Outcome<()> {
        self.excel().settled(machine, &self.place.book, |_| ())
    }

    fn formula_of(&self, _machine: &mut Machine, value: &Value) -> Outcome<Option<String>> {
        if let Value::Object(Some(object)) = value {
            let range = object.downcast::<Range>().ok_or_else(Fault::mismatch)?;
            let areas = range.areas()?;
            if range.book.id() != self.place.book.id() {
                return Err(failed("The data of a chart has to be in the same workbook."));
            }
            let name = range.read_sheet(|_, sheet| sheet.name.clone())?;
            return Ok(Some(formula_of(&name, &areas)));
        }
        let Value::String(text) = value else { return Ok(None) };
        // Recorded macros have `Sheet1!R1C1:R5C1`.
        let (text, first) = (text.to_str(), CellRef::new(0, 0));
        let text = if has_r1c1(&text) { r1c1_to_a1(&format!("={text}"), first) } else { format!("={text}") };
        let Ok(expression) = parse_formula(&text) else { return Ok(None) };
        if expression.as_reference().is_none() {
            return Ok(Some(text.trim_start_matches('=').to_owned()));
        }
        // Cells are always absolute, with their worksheet.
        let found = reference::cells_named(self.excel(), &self.place.book, self.place.id, &text)?;
        let Some((sheet, areas)) = found else { return Ok(None) };
        let name = self.place.read(|workbook, _| workbook.sheet(sheet).map(|sheet| sheet.name.clone()))?;
        Ok(name.map(|name| formula_of(&name, &areas)))
    }

    fn series_of(&self, machine: &mut Machine, source: &Value, by_rows: Option<bool>) -> Outcome<Vec<SeriesData>> {
        if !matches!(source, Value::Object(Some(_))) {
            return Ok(Vec::new());
        }
        Ok(self.data_of(machine, source, by_rows)?.series)
    }

    fn set_source(&self, machine: &mut Machine, source: &Value, by_rows: Option<bool>) -> Outcome<()> {
        let data = self.data_of(machine, source, by_rows)?;
        let book = self.place.book.name();
        self.change(|space| {
            ChartEditor::new(space, Place::Worksheet).map_err(failed)?.set_data(&data.series);
            data.mark(space, &book);
            Ok(true)
        })
        .map(drop)
    }

    fn size(&self) -> Outcome<(f64, f64)> {
        if self.drawing.is_none() {
            return Ok(SHEET_SIZE);
        }
        let area = shapes::shape(&self.place, self.id()?).area()?;
        Ok((area.width, area.height))
    }

    fn drawing(&self) -> Option<Rc<ChartDrawing>> {
        self.place.book.chart_drawing(self.place.id, self.id().ok()?)
    }

    fn select(&self, part: Part) -> Outcome<()> {
        let id = self.id()?;
        self.place.book.select_drawings(&[id]);
        self.place.book.select_part(part);
        Ok(())
    }

    fn copy(&self) -> Outcome<()> {
        self.excel().copy_drawings(vec![shapes::shape(&self.place, self.id()?).copied()?]);
        Ok(())
    }

    fn font(&self, of: Rc<dyn DrawnObject>) -> Outcome {
        Ok(Drawn { place: self.place.clone(), of }.font().into())
    }

    fn interior(&self, of: Rc<dyn DrawnObject>) -> Outcome {
        Ok(Drawn { place: self.place.clone(), of }.interior().into())
    }

    fn border(&self, of: Rc<dyn DrawnObject>) -> Outcome {
        Ok(Drawn { place: self.place.clone(), of }.border().into())
    }

    fn characters(&self, call: &mut Call<'_>, of: Rc<dyn DrawnObject>) -> Outcome {
        let source: Rc<dyn CharacterSource> = Rc::new(Drawn { place: self.place.clone(), of });
        range::characters_of(call, source)
    }

    fn indexed_color(&self, index: i32) -> Option<u32> {
        let index = usize::try_from(index + 7).ok()?;
        self.place.read(|workbook, _| workbook.palette.indexed.get(index).copied()).ok()?
    }
}

/// Whether a part of a formula is like `R1C1`.
pub(crate) fn has_r1c1(text: &str) -> bool {
    let is_cell = |word: &str| {
        let rest = word.strip_prefix(['R', 'r'])?;
        let (row, column) = rest.split_once(['C', 'c'])?;
        let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
        Some(is_number(row) && is_number(column))
    };
    let cells = text.rsplit('!').next().unwrap_or(text);
    cells.split(|character: char| !character.is_alphanumeric()).any(|word| is_cell(word).unwrap_or(false))
}

/// The cells as a chart writes them.
fn formula_of(sheet: &str, areas: &[RangeRef]) -> String {
    let formulas: Vec<String> = areas.iter().map(|area| data::formula_of(sheet, *area)).collect();
    if let [one] = &formulas[..] {
        one.clone()
    } else {
        format!("({})", formulas.join(","))
    }
}

/// The cells that a new chart shows: the selected ones, or those around the active cell.
fn source_of(excel: &Excel, book: &Rc<dyn Book>) -> Outcome<(SheetPlace, Vec<RangeRef>)> {
    let sheet = excel.read(book, |workbook| workbook.active_sheet)?;
    let place = SheetPlace { excel: excel.clone(), book: book.clone(), id: sheet };
    let is_cells = place.read(|_, sheet| sheet.kind != SheetKind::Chart)? && book.selected_drawings().is_empty();
    if !is_cells {
        return Ok((place, Vec::new()));
    }
    let mut areas = range::selection_of(excel, book, sheet)?.areas()?.to_vec();
    place.read(|_, sheet| {
        if let [area] = &mut areas[..] {
            if area.start == area.end {
                *area = sheet.region_at(area.start);
            }
        }
        areas.retain(|area| sheet.cells.used_range_in(*area).is_some());
    })?;
    Ok((place, areas))
}

/// A new chart part with the data of the selected cells.
fn new_space(excel: &Excel, book: &Rc<dyn Book>, kind: ChartKind) -> Outcome<Element> {
    let (place, areas) = source_of(excel, book)?;
    let data = data_at(&place, kind, &areas, None)?;
    let dates = place.read(|workbook, _| workbook.dates)?;
    let mut space = create(kind, &data.series, Place::Worksheet, dates);
    data.mark(&mut space, &book.name());
    Ok(space)
}

/// `Shapes.AddChart2` and `AddChart`, which has no style: a chart of the selected cells.
pub(crate) fn insert(machine: &mut Machine, place: &SheetPlace, number: i32, style: Option<i32>, area: Area) -> Outcome<Shape> {
    let wanted = kind_of_number(number).ok_or_else(Fault::argument)?;
    place.excel.settled(machine, &place.book, |_| ())?;
    let mut space = new_space(&place.excel, &place.book, wanted.kind)?;
    if style.is_none() && !wanted.kind.is_extended() {
        make_plain(&mut space)?;
    }
    let shape = put_chart(place, space, area)?;
    let chart = ExcelChart { place: place.clone(), drawing: Some(shape.id()?) };
    if wanted.shape.is_some() || wanted.is_exploded {
        set_chart_kind(&chart, number)?;
    }
    if let Some(style @ 1..=48) = style {
        chart.edit(&mut |editor, _| {
            editor.set_style(style as u32);
            true
        })?;
    }
    Ok(shape)
}

fn put_chart(place: &SheetPlace, space: Element, area: Area) -> Outcome<Shape> {
    put_new(place, "Chart", DrawingContent::Other(Arc::new(DrawingObject::of_chart(space))), area)
}

/// Gives a new chart the look that those of `AddChart`, `ChartObjects.Add` and `Charts.Add` have:
/// the legend is at the right, and the only series gives the title.
fn make_plain(space: &mut Element) -> Outcome<()> {
    let mut editor = ChartEditor::new(space, Place::Worksheet).map_err(failed)?;
    editor.delete(Part::Title);
    editor.change_chart(|chart| edit::set_value(chart, "autoTitleDeleted", Some("0")));
    editor.set_legend(Some(LegendPosition::Right));
    Ok(())
}

/// `ChartObjects.Add`: a chart without data.
pub(crate) fn insert_empty(place: &SheetPlace, area: Area) -> Outcome<Shape> {
    let dates = place.read(|workbook, _| workbook.dates)?;
    let mut space = create(ChartKind::Column(Stacking::None), &[], Place::Worksheet, dates);
    make_plain(&mut space)?;
    put_chart(place, space, area)
}

/// `Charts.Add`: a chart sheet of the selected cells before a sheet, or after all.
pub(crate) fn new_chart_sheet(excel: &Excel, book: &Rc<dyn Book>, before: Option<SheetId>) -> Outcome<SheetId> {
    let mut space = new_space(excel, book, ChartKind::Column(Stacking::None))?;
    make_plain(&mut space)?;
    let content = DrawingContent::Other(Arc::new(DrawingObject::of_chart(space)));
    let chart = Drawing::new("Chart", Anchor::between_cells(Default::default()), content);
    let new = excel.change(book, |workbook| {
        let name = workbook.free_sheet_name("Chart");
        let next = before.unwrap_or(workbook.active_sheet);
        let new = workbook.insert_chart_sheet(next, &name, chart)?;
        if before.is_none() {
            workbook.move_sheets(&[new], None)?;
        }
        Ok(new)
    })?;
    book.select_drawings(&[]);
    Ok(new)
}

/// `ActiveChart`: the chart sheet that is shown, or the chart that is selected.
pub(crate) fn active_chart(excel: &Excel, book: &Rc<dyn Book>) -> Outcome {
    let (sheet, kind) =
        excel.read(book, |workbook| (workbook.active_sheet, workbook.sheet(workbook.active_sheet).map(|sheet| sheet.kind)))?;
    if kind == Some(SheetKind::Chart) {
        return Ok(sheet_object(excel, book, sheet).into());
    }
    let place = SheetPlace { excel: excel.clone(), book: book.clone(), id: sheet };
    match book.selected_drawings()[..] {
        [id] if shapes::shape(&place, id).has_chart()? => Ok(Object::new(Chart::of_drawing(place, id)).into()),
        _ => Ok(Value::NOTHING),
    }
}

/// What is selected in a chart; `None` where the chart is selected as a shape.
pub(crate) fn selected_part(place: &SheetPlace, id: u32) -> Option<Object> {
    let chart: Rc<dyn ChartOwner> = Rc::new(ExcelChart { place: place.clone(), drawing: Some(id) });
    let part = place.book.selected_part()?;
    Some(ChartPart::of_part(&chart, part).map_or_else(|_| chart.object(), Object::new))
}

/// What is selected in a chart sheet.
pub(crate) fn sheet_selection(place: &SheetPlace) -> Object {
    let chart: Rc<dyn ChartOwner> = Rc::new(ExcelChart { place: place.clone(), drawing: None });
    let part = place.book.selected_part().unwrap_or(Part::ChartArea);
    ChartPart::of_part(&chart, part).map_or_else(|_| chart.object(), Object::new)
}

/// The area of the chart that a shape has.
fn area_part(shape: &Shape) -> Outcome<ChartPart> {
    let chart: Rc<dyn ChartOwner> = Rc::new(ExcelChart { place: shape.place.clone(), drawing: Some(shape.id()?) });
    Ok(ChartPart::new(&chart, PartOf::Plain(Part::ChartArea)))
}

pub(crate) fn area_properties(shape: &Shape) -> Outcome<(ShapeProperties, Option<ShapeStyle>)> {
    DrawnObject::properties(&area_part(shape)?)
}

pub(crate) fn change_area(shape: &Shape, change: &mut dyn FnMut(&mut ShapeProperties)) -> Outcome<()> {
    DrawnObject::change(&area_part(shape)?, change)
}

/// Selects a chart on a worksheet, with the events for it.
fn activate(machine: &mut Machine, place: &SheetPlace, id: u32) -> Outcome<()> {
    let old = match place.book.selected_drawings()[..] {
        [old] if place.book.selected_part().is_some() => Some(old),
        _ => None,
    };
    if place.read(|workbook, sheet| workbook.active_sheet != sheet.id)? {
        place.activate(machine, false)?;
    }
    place.book.select_drawings(&[id]);
    place.book.select_part(Part::ChartArea);
    if old != Some(id) {
        for (id, event) in old.map(|old| (old, "Deactivate")).into_iter().chain([(id, "Activate")]) {
            let connections = place.excel.connections_of_chart(place.book.id(), place.id, id);
            place.excel.raise_for_chart(machine, &connections, event, &[]);
        }
    }
    Ok(())
}

/// `Location(Where, [Name])`: moves the chart and gives it as it is then.
fn move_chart(call: &mut Call<'_>, this: &Chart) -> Outcome {
    const AS_SHEET: i32 = 1;
    let (place, id) = (&this.chart.place, this.chart.id()?);
    let (wanted, name) = (call.long(0)?, call.optional_text(1)?.map(|name| name.to_str()));
    let (excel, book, is_sheet) = (&place.excel, &place.book, this.chart.drawing.is_none());
    if wanted == AS_SHEET {
        let free = excel.read(book, |workbook| workbook.free_sheet_name("Chart"))?;
        let name = name.unwrap_or(free);
        let sheet = if is_sheet {
            excel.change(book, |workbook| Ok(workbook.rename_sheet(place.id, name.as_str())?))?;
            place.id
        } else {
            let sheet = excel.change(book, |workbook| workbook.move_to_chart_sheet(place.id, id, &name))?;
            book.select_drawings(&[]);
            sheet
        };
        return Ok(sheet_object(excel, book, sheet).into());
    }
    let name = name.ok_or_else(Fault::argument)?;
    let target = excel
        .read(book, |workbook| workbook.sheet_named(&name).filter(|own| own.kind == SheetKind::Worksheet).map(|own| own.id))?;
    let target = SheetPlace { id: target.ok_or_else(Fault::argument)?, ..place.clone() };
    if target.id == place.id {
        return Ok(ChartOwner::object(&this.chart).into());
    }
    let (size, digit) = (if is_sheet { (360.0, 216.0) } else { this.chart.size()? }, book.digit_width());
    let (left, top) = shapes::middle_of(&target, size)?;
    let anchor = target.read(|_, sheet| shapes::new_anchor(sheet, digit, Area::new(left, top, size.0, size.1)))?;
    let new = excel.change(book, |workbook| workbook.move_drawing(place.id, id, target.id, anchor))?;
    book.select_drawings(&[new]);
    book.select_part(Part::ChartArea);
    Ok(Object::new(Chart::of_drawing(target, new)).into())
}

/// `Paste`: the copied cells become new series.
fn paste(this: &Chart) -> Outcome<()> {
    let excel = this.chart.excel();
    let (sheet, ranges) = {
        let clip = excel.0.clip.borrow();
        let copied = clip.as_ref().filter(|copied| copied.book.id() == this.chart.place.book.id());
        let copied = copied.ok_or_else(|| failed("Paste method of Chart class failed"))?;
        (copied.clip.sheet, copied.clip.ranges.clone())
    };
    let place = SheetPlace { id: sheet, ..this.chart.place.clone() };
    let new = data_at(&place, ChartKind::Column(Stacking::None), &ranges, None)?;
    this.chart.append(&new.series)
}

/// `ChartWizard`, which macros were recorded with before there was `SetSourceData`.
fn wizard(call: &mut Call<'_>, this: &Chart) -> Outcome<()> {
    /// The old numbers that are not in `XlChartType`, with those of today.
    const OLD: [(i32, i32); 4] = [(2, 57), (3, 51), (-4099, 60), (-4111, 51)];
    let chart: Rc<dyn ChartOwner> = Rc::new(this.chart.clone());
    if call.has(1) {
        let number = call.long(1)?;
        set_chart_kind(&*chart, OLD.iter().find(|own| own.0 == number).map_or(number, |own| own.1))?;
    }
    if call.has(0) {
        let by_rows = if call.has(3) { Some(call.long(3)? == 1) } else { None };
        let source = call.argument(0).clone();
        chart.set_source(call.machine, &source, by_rows)?;
    }
    let object = chart.object();
    if call.has(6) {
        let has_legend = Value::Boolean(call.flag(6)?);
        call.machine.invoke(&object, "haslegend", CallKind::Let, &[has_legend])?;
    }
    if let Some(title) = call.optional_text(7)? {
        call.machine.invoke(&object, "hastitle", CallKind::Let, &[Value::TRUE])?;
        let own = call.machine.invoke(&object, "charttitle", CallKind::Get, &[])?.to_object()?;
        call.machine.invoke(&own, "text", CallKind::Let, &[Value::String(title)])?;
    }
    for (at, axis) in [(8, 1), (9, 2)] {
        if let Some(title) = call.optional_text(at)? {
            let axis = call.machine.invoke(&object, "axes", CallKind::Method, &[Value::Long(axis)])?.to_object()?;
            call.machine.invoke(&axis, "hastitle", CallKind::Let, &[Value::TRUE])?;
            let own = call.machine.invoke(&axis, "axistitle", CallKind::Get, &[])?.to_object()?;
            call.machine.invoke(&own, "text", CallKind::Let, &[Value::String(title)])?;
        }
    }
    Ok(())
}

/// What `Chart` has here and not in the other applications. The members of sheets come after them:
/// of two with the same name the first one counts.
fn add_own(class: &mut ClassBuilder<'_, Chart>) {
    class
        .get("Parent As Object", |_, this| match this.chart.drawing {
            Some(_) => Ok(old_object(this.shape()?)?.into()),
            None => Ok(this.chart.place.excel.book_object(&this.chart.place.book).into()),
        })
        .get("Name As String", |_, this| {
            let sheet = this.chart.place.read(|_, sheet| sheet.name.to_string())?;
            Ok(Value::text(match this.chart.drawing {
                Some(_) => format!("{sheet} {}", this.shape()?.drawing()?.name),
                None => sheet,
            }))
        })
        .set("Name(Value As String)", |call, this| {
            let name = call.string(0)?;
            match this.chart.drawing {
                Some(_) => this.shape()?.rename(&name),
                None => this.chart.place.rename(&name),
            }
        })
        .get("Index As Long", |_, this| {
            let place = &this.chart.place;
            let id = this.chart.drawing;
            let at = place.read(|workbook, sheet| match id {
                Some(id) => {
                    let has_chart = |own: &&Drawing| markup::object_of(own).is_some_and(|object| object.chart().is_some());
                    sheet.drawings.iter().filter(has_chart).position(|own| own.id == id)
                }
                None => workbook.sheet_position(sheet.id),
            })?;
            Ok(Value::Long(at.map_or(0, |at| at as i32 + 1)))
        })
        .method("Activate", |call, this| match this.chart.drawing {
            Some(id) => activate(call.machine, &this.chart.place, id),
            None => this.chart.place.activate(call.machine, true),
        })
        .method("Select([Replace])", |call, this| match this.chart.drawing {
            Some(id) => activate(call.machine, &this.chart.place, id),
            None => {
                let replaces = call.flag_or(0, true)?;
                this.chart.place.select(call.machine, replaces)
            }
        })
        .function("Delete As Boolean", |call, this| match this.chart.drawing {
            Some(_) => this.shape()?.delete().map(|()| Value::TRUE),
            None => crate::sheets::delete(call, &this.chart.place.excel, &this.chart.place.book, vec![this.chart.place.id]),
        })
        .function("Location(Where As XlChartLocation, [Name]) As Chart", move_chart)
        .function("Export(Filename As String, [FilterName], [Interactive]) As Boolean", |call, this| {
            let (path, place) = (call.string(0)?, &this.chart.place);
            place.excel.settle();
            place.book.export_chart(&path, place.id, this.chart.id()?).map_err(failed)?;
            Ok(Value::TRUE)
        })
        .method("Paste([Type])", |_, this| paste(this))
        .method("CopyPicture([Appearance As Long = 1], [Format As Long = -4147], [Size As Long = 2])", |_, this| {
            this.chart.copy()
        })
        .method(
            "ChartWizard([Source], [Gallery], [Format], [PlotBy], [CategoryLabels], [SeriesLabels], [HasLegend], [Title], \
             [CategoryTitle], [ValueTitle], [ExtraTitle])",
            wizard,
        )
        .function("ChartObjects([Index]) As Object", |call, this| {
            let all = shapes::chart_objects(&this.chart.place);
            if call.has(0) {
                call.machine.invoke(&all, "item", CallKind::Get, &[call.argument(0).clone()])
            } else {
                Ok(all.into())
            }
        })
        .function("Evaluate(Name) As Variant", |call, this| {
            let (text, place) = (call.string(0)?, &this.chart.place);
            crate::sheets::evaluate(call.machine, &place.excel, &place.book, place.id, &text)
        })
        .get("PageSetup As PageSetup", |_, this| Ok(Object::new(crate::page::PageSetup(this.chart.place.clone())).into()))
        .get("Shapes As Shapes", |_, this| Ok(Object::new(Shapes(this.chart.place.clone())).into()))
        .get("PivotLayout As PivotLayout", |_, this| {
            let names = pivot::names_of(&*this.chart.markup()?);
            match names {
                Some((sheet, table)) => crate::pivots::layout_of(&this.chart.place, &sheet, &table),
                None => Ok(Value::NOTHING),
            }
        });
    crate::keep(
        class,
        &[
            ("ProtectData", "Boolean", 0),
            ("ProtectFormatting", "Boolean", 0),
            ("ProtectSelection", "Boolean", 0),
            ("ShowDataLabelsOverMaximum", "Boolean", 1),
            ("ShowExpandCollapseEntireFieldButtons", "Boolean", 0),
            ("CategoryLabelLevel", "Long", -1),
            ("SeriesNameLevel", "Long", -1),
        ],
        |call| {
            let own = call.this.as_ref().and_then(|this| this.downcast::<Chart>());
            Ok(own.ok_or_else(|| Fault::error(91))?.chart.place.excel.clone())
        },
    );
}

const EVENTS: [&str; 13] = [
    "Activate",
    "BeforeDoubleClick(ElementID As Long, Arg1 As Long, Arg2 As Long, Cancel As Boolean)",
    "BeforeRightClick(Cancel As Boolean)",
    "Calculate",
    "Deactivate",
    "DragOver",
    "DragPlot",
    "MouseDown(Button As Long, Shift As Long, x As Long, y As Long)",
    "MouseMove(Button As Long, Shift As Long, x As Long, y As Long)",
    "MouseUp(Button As Long, Shift As Long, x As Long, y As Long)",
    "Resize",
    "Select(ElementID As Long, Arg1 As Long, Arg2 As Long)",
    "SeriesChange(SeriesIndex As Long, PointIndex As Long)",
];

pub(crate) fn add(library: &mut Library) {
    add_chart_classes(library);
    library.class::<Chart>("Chart", |class| {
        add_own(class);
        add_chart_members(class);
        crate::common(class, |this| &this.chart.place.excel, |this| ChartOwner::object(&this.chart));
        add_sheet_members(class);
        for event in EVENTS {
            class.event(event);
        }
    });
}

/// What `ChartObject` has beside the members of all objects on a worksheet.
pub(crate) fn add_to_object(class: &mut ClassBuilder<'_, OldObject>) {
    fn chart_of(this: &OldObject) -> Outcome<ExcelChart> {
        Ok(ExcelChart { place: this.shape.place.clone(), drawing: Some(this.shape.id()?) })
    }
    class
        .get("Chart As Chart", |_, this| Ok(ChartOwner::object(&chart_of(this)?).into()))
        .function("Activate As Variant", |call, this| {
            activate(call.machine, &this.shape.place, this.shape.id()?)?;
            Ok(Value::TRUE)
        })
        .get("RoundedCorners As Boolean", |_, this| Ok(Value::Boolean(chart_of(this)?.space()?.has_rounded_corners)))
        .set("RoundedCorners(Value As Boolean)", |call, this| {
            let is_round = call.flag(0)?;
            chart_of(this)?
                .edit(&mut |editor, _| {
                    editor.set_rounded_corners(is_round);
                    true
                })
                .map(drop)
        })
        .function("CopyPicture([Appearance As Long = 1], [Format As Long = -4147]) As Variant", |_, this| {
            chart_of(this)?.copy().map(|()| Value::TRUE)
        });
    crate::keep(class, &[("ProtectChartObject", "Boolean", 0)], |call| {
        let own = call.this.as_ref().and_then(|this| this.downcast::<OldObject>());
        Ok(own.ok_or_else(|| Fault::error(91))?.shape.place.excel.clone())
    });
}

/// Nothing of its own: `ChartObjects` is one of the collections of `shapes`.
pub(crate) fn add_to_sheet(_class: &mut ClassBuilder<'_, SheetObject>) {}
