//! Charts of slides: `Chart`, its look, and `ChartData` with the cells of its workbook.
//!
//! The parts of charts are the classes that all applications share. A chart of a presentation has a
//! workbook of its own, which macros change through `ChartData.Workbook`.

use crate::place::{SheetKey, SheetPlace};
use crate::powerpoint::{failed, only_for, out_of_range};
use crate::shapes::{Area, Shape};
use crate::{application, common, count, host_object, keep, listed, place_of, this, Member, PowerPoint, LIBRARY};
use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::properties::{ShapeProperties, ShapeStyle};
use ferroui_drawingml::theme::Theme;
use ferroui_drawingml::transform::Transform2D;
use ferroui_openxml::Element;
use ferroui_openxml_charts::data::{DataSource, WorkbookData};
use ferroui_openxml_charts::edit::{series_of_areas, ChartEditor, SeriesData, SeriesIn};
use ferroui_openxml_charts::{
    ChartDrawing, ChartKind, ChartSpace, ChartTable, ChartWorkbook, Defaults, Part, Stacking,
};
use ferroui_presentation::edit::{Editor, Selection};
use ferroui_presentation::model::ShapeContent;
use ferroui_spreadsheet_core::calc::CalculationEnvironment;
use ferroui_spreadsheet_core::edit::{Document, Entry};
use ferroui_spreadsheet_core::{CellRef, CellValue, ErrorKind, RangeRef, SheetId, Workbook};
use ferroui_visualbasic_host::charts::{
    add_chart_classes, add_chart_members, kind_of_number, set_chart_kind, ChartOwner, ChartPart, HasChart, PartOf,
};
use ferroui_visualbasic_host::drawing::{DrawnObject, FillFormat, Font2, LineFormat, TextRange2};
use ferroui_visualbasic_runtime::{
    Array, Call, CallKind, ClassBuilder, Dimension, Fault, HostObject, Library, Machine, Object, Outcome, Value,
};
use std::hash::{BuildHasher, BuildHasherDefault};
use std::rc::Rc;
use std::sync::Arc;

/// `xlColumnClustered`
pub(crate) const USUAL_KIND: i32 = 51;

/// The charts that were read last, each with the part of the file that it comes from.
#[derive(Default)]
pub(crate) struct ChartCache(Vec<(Arc<[u8]>, Rc<ChartSpace>)>);

/// How many charts are kept as they were read.
const MOST: usize = 16;

/// `Chart`
#[derive(Clone)]
pub(crate) struct Chart(Shape);
host_object!(Chart, "Chart", |this, other| this.0.of == other.0.of && this.0.place.is(&other.0.place));

impl Member for Chart {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        Object::new(self.0.clone())
    }
}

impl HasChart for Chart {
    fn chart(&self) -> Outcome<Rc<dyn ChartOwner>> {
        Ok(Rc::new(self.clone()))
    }
}

pub(crate) fn object(shape: &Shape) -> Outcome<Object> {
    if !matches!(shape.get()?.content, ShapeContent::Chart { .. }) {
        return Err(only_for("a chart"));
    }
    Ok(Object::new(Chart(shape.clone())))
}

impl Chart {
    fn look<T>(&self, work: impl FnOnce(&Editor, u32) -> T) -> Outcome<T> {
        let id = self.0.id()?;
        self.0.place.look(|editor| work(editor, id))
    }

    fn part(&self, part: Part) -> ChartPart {
        let chart: Rc<dyn ChartOwner> = Rc::new(self.clone());
        ChartPart::new(&chart, PartOf::Plain(part))
    }

    fn book(&self) -> Outcome<ChartWorkbook> {
        self.look(|editor, id| editor.chart_workbook(id))?
            .ok_or_else(|| failed("The data of the chart cannot be read."))
    }

    /// Changes the cells, and with them the chart.
    fn change_book(&self, change: impl FnOnce(&mut ChartWorkbook) -> Outcome<()>) -> Outcome<()> {
        let mut data = self.book()?;
        change(&mut data)?;
        let id = self.0.id()?;
        self.0.edit(|editor| editor.set_chart_data(id, &data)).map(drop)
    }

    fn change_markup(&self, work: impl FnOnce(&mut ChartEditor<'_>) -> bool) -> Outcome<bool> {
        let id = self.0.id()?;
        let (mut is_done, mut is_read) = (false, false);
        self.0.edit(|editor| {
            editor.change_chart(id, "Macro", |chart| {
                is_read = true;
                is_done = work(chart);
                is_done
            })
        })?;
        if is_read {
            Ok(is_done)
        } else {
            Err(failed("The chart cannot be changed."))
        }
    }
}

/// The cells of a formula such as `=Sheet1!$A$1:$D$5`.
fn cells_of(workbook: &Workbook, text: &str) -> Option<(SheetId, RangeRef)> {
    let text = text.trim().trim_start_matches('=');
    let (sheet, cells) = match text.rsplit_once('!') {
        Some((sheet, cells)) => (Some(sheet.trim_matches('\'').replace("''", "'")), cells),
        None => (None, text),
    };
    let sheet = match sheet {
        // The name of a workbook can be in front of that of the sheet.
        Some(name) => workbook.sheet_named(name.rsplit(']').next().unwrap_or(&name))?,
        None => workbook.sheet_at(0)?,
    };
    Some((sheet.id, cells.parse().ok()?))
}

impl ChartOwner for Chart {
    fn library(&self) -> &'static str {
        LIBRARY
    }

    fn application(&self) -> Object {
        application::object(self.0.app())
    }

    fn object(&self) -> Object {
        Object::new(self.clone())
    }

    fn key(&self) -> (u64, u64) {
        let key: BuildHasherDefault<rustc_hash::FxHasher> = BuildHasherDefault::default();
        let sheet: &SheetKey = &self.0.place.key;
        (self.0.place.deck.deck.id(), key.hash_one((sheet, self.0.id().unwrap_or(0))))
    }

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)> {
        self.0.theme()
    }

    fn space(&self) -> Outcome<Rc<ChartSpace>> {
        let view = self.0.place.view()?;
        let files = self.look(|editor, id| editor.chart_files(view, id))?;
        let (part, _) = files.ok_or_else(|| failed("The chart cannot be read."))?;
        let cache = &self.0.app().0.charts;
        if let Some((_, space)) = cache.borrow().0.iter().find(|own| Arc::ptr_eq(&own.0, &part)) {
            return Ok(space.clone());
        }
        let markup = Element::parse_bytes(&part).map_err(failed)?;
        let space = Rc::new(ChartSpace::read(&markup, Defaults::Later).map_err(failed)?);
        let known = &mut cache.borrow_mut().0;
        if known.len() >= MOST {
            known.remove(0);
        }
        known.push((part, space.clone()));
        Ok(space)
    }

    fn edit(&self, work: &mut dyn FnMut(&mut ChartEditor<'_>, &ChartSpace) -> bool) -> Outcome<bool> {
        let old = self.space()?;
        self.change_markup(|editor| work(editor, &old))
    }

    fn with_data(&self, work: &mut dyn FnMut(&dyn DataSource)) -> Outcome<()> {
        let data = self.book()?;
        with_cells(&data.workbook, |source| work(&source))
    }

    fn formula_of(&self, _machine: &mut Machine, value: &Value) -> Outcome<Option<String>> {
        Ok(match value {
            Value::Object(Some(object)) => match object.downcast::<Cells>() {
                Some(cells) => Some(cells.formula()?),
                None => return Err(Fault::mismatch()),
            },
            Value::String(text) => {
                let text = text.to_str();
                let workbook = self.book()?.workbook;
                // Cells are always absolute, with their worksheet.
                let found = cells_of(&workbook, &text);
                found.and_then(|(sheet, range)| Some(formula_of(&workbook.sheet(sheet)?.name, range)))
            }
            _ => None,
        })
    }

    fn series_of(&self, machine: &mut Machine, source: &Value, by_rows: Option<bool>) -> Outcome<Vec<SeriesData>> {
        let Some(formula) = self.formula_of(machine, source)? else { return Ok(Vec::new()) };
        let workbook = self.book()?.workbook;
        let Some((_, range)) = cells_of(&workbook, &formula) else { return Ok(Vec::new()) };
        let kind = self.look(|editor, id| editor.chart_kind(id))?.unwrap_or(ChartKind::Column(Stacking::None));
        with_cells(&workbook, |data| series_of_areas(data, &[range], kind, series_in(range, by_rows)))
    }

    fn set_source(&self, machine: &mut Machine, source: &Value, by_rows: Option<bool>) -> Outcome<()> {
        let formula = self.formula_of(machine, source)?.ok_or_else(Fault::argument)?;
        self.change_book(|data| {
            let (sheet, range) = cells_of(&data.workbook, &formula).ok_or_else(Fault::argument)?;
            data.table = Some(ChartTable { sheet, range, series_in: series_in(range, by_rows) });
            Ok(())
        })
    }

    fn size(&self) -> Outcome<(f64, f64)> {
        let area = self.0.area()?;
        Ok((area.width, area.height))
    }

    fn drawing(&self) -> Option<Rc<ChartDrawing>> {
        let id = self.0.id().ok()?;
        let drawing = self.0.place.with_selection(Selection::shape(id), |editor| editor.laid_chart());
        drawing.ok()?.map(|chart| Rc::new(chart.drawing.clone()))
    }

    fn select(&self, part: Part) -> Outcome<()> {
        let (place, id) = (&self.0.place, self.0.id()?);
        place.deck.editor(|editor| {
            let view = place.find(editor.document())?;
            editor.set_view(view);
            editor.select(Selection::shape(id));
            editor.select_chart_part(Some(part));
            Ok(())
        })?
    }

    fn copy(&self) -> Outcome<()> {
        crate::shapes::copy(&self.0)
    }

    fn font(&self, of: Rc<dyn DrawnObject>) -> Outcome {
        Ok(Object::new(ChartFont(of)).into())
    }

    fn interior(&self, of: Rc<dyn DrawnObject>) -> Outcome {
        Ok(Object::new(Interior(of)).into())
    }

    fn border(&self, of: Rc<dyn DrawnObject>) -> Outcome {
        Ok(Object::new(ChartBorder(of)).into())
    }

    fn characters(&self, call: &mut Call<'_>, of: Rc<dyn DrawnObject>) -> Outcome {
        let (start, length) = (call.long_or(0, 1)?, call.long_or(1, i32::MAX)?);
        let number = |value: i32| usize::try_from(value).map_err(|_| Fault::argument());
        Ok(Object::new(ChartCharacters(TextRange2::all(of).part(number(start - 1)?, number(length)?))).into())
    }

    fn indexed_color(&self, index: i32) -> Option<u32> {
        indexed_color(index)
    }
}

/// A color of the palette that files had before themes, from 1.
fn indexed_color(index: i32) -> Option<u32> {
    let index = usize::try_from(index + 7).ok()?;
    Workbook::default().palette.indexed.get(index).copied()
}

/// Whether the series of a table are its rows or its columns: as many of them as possible are short.
fn series_in(range: RangeRef, by_rows: Option<bool>) -> SeriesIn {
    match by_rows {
        Some(true) => SeriesIn::Rows,
        Some(false) => SeriesIn::Columns,
        None => SeriesIn::of_areas(&[range]),
    }
}

fn with_cells<T>(workbook: &Workbook, work: impl FnOnce(WorkbookData<'_>) -> T) -> Outcome<T> {
    let environment = CalculationEnvironment::default();
    let sheet = workbook.sheet_at(0).ok_or_else(|| failed("The workbook has no worksheet."))?.id;
    Ok(work(WorkbookData { workbook, environment: &environment, sheet }))
}

fn formula_of(sheet: &str, range: RangeRef) -> String {
    ferroui_openxml_charts::data::formula_of(sheet, range)
}

/// `Shapes.AddChart2` and `AddChart`: a chart with data that suits its kind. It is where the editor
/// puts it unless `has_place` says that the macro has a place for it.
pub(crate) fn insert(place: &SheetPlace, number: i32, area: Area, has_place: bool) -> Outcome<Option<u32>> {
    let wanted = kind_of_number(number).ok_or_else(Fault::argument)?;
    let id = place.with_selected(&[], |editor| {
        let id = editor.insert_chart(wanted.kind)?;
        if has_place || area.width > 0.0 || area.height > 0.0 {
            let old = editor.laid().shape(id)?.transform.bounds;
            let mut bounds = area.to_emu();
            if area.width <= 0.0 {
                bounds.width = old.width;
            }
            if area.height <= 0.0 {
                bounds.height = old.height;
            }
            if area.left < 0.0 {
                bounds.x = old.x;
            }
            if area.top < 0.0 {
                bounds.y = old.y;
            }
            editor.set_transform("Macro", id, Transform2D::new(bounds));
        }
        Some(id)
    })?;
    if let Some(id) = id.filter(|_| wanted.shape.is_some() || wanted.is_exploded) {
        set_chart_kind(&Chart(Shape::new(place, id)), number)?;
    }
    Ok(id)
}

/// The fill and the line of the area of a chart, which are those of its shape.
pub(crate) fn area_properties(shape: &Shape) -> Outcome<(ShapeProperties, Option<ShapeStyle>)> {
    DrawnObject::properties(&Chart(shape.clone()).part(Part::ChartArea))
}

pub(crate) fn change_area(shape: &Shape, change: &mut dyn FnMut(&mut ShapeProperties)) -> Outcome<()> {
    DrawnObject::change(&Chart(shape.clone()).part(Part::ChartArea), change)
}

/// The look of a part of a chart, in the words that charts have from Excel.
macro_rules! of_part {
    ($($type:ident $name:literal;)*) => {
        $(
            struct $type(Rc<dyn DrawnObject>);

            impl HostObject for $type {
                fn class(&self) -> (&'static str, &'static str) {
                    (LIBRARY, $name)
                }
            }

            impl $type {
                fn add_common(class: &mut ClassBuilder<'_, Self>) {
                    class
                        .get("Application As Object", |_, this| Ok(this.0.application().into()))
                        .get("Parent As Object", |_, this| Ok(this.0.parent().into()))
                        .get("Creator As Long", |_, _| Ok(Value::Long(0x5050_5433)));
                }
            }
        )*
    };
}
of_part! {
    ChartFont "ChartFont";
    Interior "Interior";
    ChartBorder "ChartBorder";
}

/// `ChartCharacters`
struct ChartCharacters(TextRange2);
host_object!(ChartCharacters, "ChartCharacters");

/// What a newer object says about the same thing.
fn read(machine: &mut Machine, from: Object, path: &[&str]) -> Outcome {
    let mut value = Value::Object(Some(from));
    for name in path {
        value = machine.invoke(&value.to_object()?, name, CallKind::Get, &[])?;
    }
    Ok(value)
}

fn write(machine: &mut Machine, to: Object, path: &[&str], value: Value) -> Outcome<()> {
    let (last, path) = path.split_last().ok_or_else(Fault::argument)?;
    let object = read(machine, to, path)?.to_object()?;
    machine.invoke(&object, last, CallKind::Let, &[value]).map(drop)
}

/// The numbers of no color and of the usual one.
const NONE: i32 = -4142;
const AUTOMATIC: i32 = -4105;

const COLOR: [&str; 2] = ["forecolor", "rgb"];

/// Members that are those of a newer object.
fn add_through<T: HostObject>(
    class: &mut ClassBuilder<'_, T>,
    of: fn(&T) -> Object,
    members: &[(&'static str, &'static str, &'static [&'static str])],
) {
    for (name, result, path) in members.iter().copied() {
        class.member(CallKind::Get, format!("{name} As {result}"), move |call| {
            let from = of(this::<T>(call)?);
            read(call.machine, from, path)
        });
        class.member(CallKind::Let, format!("{name}(Value As {result})"), move |call| {
            let (value, to) = (call.plain(0)?, of(this::<T>(call)?));
            write(call.machine, to, path, value).map(|()| Value::Empty)
        });
    }
}

/// `ColorIndex`, a place in the palette, and `ThemeColor` with `TintAndShade`.
fn add_palette<T: HostObject>(class: &mut ClassBuilder<'_, T>, of: fn(&T) -> Object, visible: &'static [&'static str]) {
    class.member(CallKind::Get, "ColorIndex As Variant", move |call| {
        let from = of(this::<T>(call)?);
        if !visible.is_empty() && !read(call.machine, from.clone(), visible)?.to_bool()? {
            return Ok(Value::Long(NONE));
        }
        let color = read(call.machine, from, if visible.is_empty() { &FONT_COLOR } else { &COLOR })?.to_i32()?;
        let known = (1..=56)
            .find(|index| indexed_color(*index).map(ferroui_visualbasic_host::drawing::color_number) == Some(color));
        Ok(Value::Long(known.unwrap_or(AUTOMATIC)))
    });
    class.member(CallKind::Let, "ColorIndex(Value As Variant)", move |call| {
        let (index, to) = (call.long(0)?, of(this::<T>(call)?));
        if index == NONE && !visible.is_empty() {
            return write(call.machine, to, visible, Value::Long(0)).map(|()| Value::Empty);
        }
        if index == AUTOMATIC {
            return Ok(Value::Empty);
        }
        let color = ferroui_visualbasic_host::drawing::color_number(indexed_color(index).ok_or_else(Fault::argument)?);
        write(call.machine, to, if visible.is_empty() { &FONT_COLOR } else { &COLOR }, Value::Long(color))
            .map(|()| Value::Empty)
    });
}

const FONT_COLOR: [&str; 3] = ["fill", "forecolor", "rgb"];

fn font_of(font: &ChartFont) -> Object {
    Object::new(Font2::of(TextRange2::all(font.0.clone())))
}

fn fill_of(interior: &Interior) -> Object {
    Object::new(FillFormat(interior.0.clone()))
}

fn line_of(border: &ChartBorder) -> Object {
    Object::new(LineFormat(border.0.clone()))
}

/// The lines of `XlLineStyle` with those of `MsoLineDashStyle`.
const DASHES: [(i32, i32); 5] = [(1, 1), (-4118, 3), (-4115, 4), (4, 5), (5, 6)];

/// The widths of `XlBorderWeight` in points.
const WEIGHTS: [(i32, f32); 4] = [(1, 0.25), (2, 0.75), (-4138, 1.5), (4, 2.25)];

fn add_looks(library: &mut Library) {
    library.class::<ChartFont>("ChartFont", |class| {
        ChartFont::add_common(class);
        add_through(
            class,
            font_of,
            &[
                ("Bold", "Variant", &["bold"]),
                ("Italic", "Variant", &["italic"]),
                ("Size", "Variant", &["size"]),
                ("Name", "Variant", &["name"]),
                ("StrikeThrough", "Variant", &["strikethrough"]),
                ("Subscript", "Variant", &["subscript"]),
                ("Superscript", "Variant", &["superscript"]),
                ("Color", "Variant", &FONT_COLOR),
            ],
        );
        add_palette(class, font_of, &[]);
        class
            .get("Underline As Variant", |call, this| {
                let font = font_of(this);
                Ok(Value::Long(match read(call.machine, font, &["underlinestyle"])?.to_i32()? {
                    0 => NONE,
                    3 => -4119,
                    _ => 2,
                }))
            })
            .set("Underline(Value As Variant)", |call, this| {
                let style = match call.long(0)? {
                    NONE | 0 => 0,
                    -4119 | 5 => 3,
                    _ => 2,
                };
                write(call.machine, font_of(this), &["underlinestyle"], Value::Long(style))
            })
            .get("FontStyle As Variant", |call, this| {
                let is_bold = read(call.machine, font_of(this), &["bold"])?.to_i32()? == -1;
                let is_italic = read(call.machine, font_of(this), &["italic"])?.to_i32()? == -1;
                Ok(Value::text(match (is_bold, is_italic) {
                    (true, true) => "Bold Italic",
                    (true, false) => "Bold",
                    (false, true) => "Italic",
                    (false, false) => "Regular",
                }))
            })
            .set("FontStyle(Value As Variant)", |call, this| {
                let style = call.string(0)?.to_lowercase();
                for name in ["bold", "italic"] {
                    write(call.machine, font_of(this), &[name], Value::Boolean(style.contains(name)))?;
                }
                Ok(())
            })
            .get("Background As Variant", |_, _| Ok(Value::Long(AUTOMATIC)))
            .set("Background(Value As Variant)", |_, _| Ok(()));
    });
    library.class::<Interior>("Interior", |class| {
        Interior::add_common(class);
        add_through(
            class,
            fill_of,
            &[("Color", "Variant", &COLOR), ("PatternColor", "Variant", &["backcolor", "rgb"])],
        );
        add_palette(class, fill_of, &["visible"]);
        class
            .get("Pattern As Variant", |call, this| {
                let is_visible = read(call.machine, fill_of(this), &["visible"])?.to_bool()?;
                Ok(Value::Long(if is_visible { 1 } else { NONE }))
            })
            .set("Pattern(Value As Variant)", |call, this| {
                let is_visible = call.long(0)? != NONE;
                write(call.machine, fill_of(this), &["visible"], Value::Boolean(is_visible))
            })
            .get("InvertIfNegative As Variant", |_, _| Ok(Value::FALSE))
            .set("InvertIfNegative(Value As Variant)", |_, _| Ok(()));
    });
    library.class::<ChartBorder>("ChartBorder", |class| {
        ChartBorder::add_common(class);
        add_through(class, line_of, &[("Color", "Variant", &COLOR)]);
        add_palette(class, line_of, &["visible"]);
        class
            .get("LineStyle As Variant", |call, this| {
                if !read(call.machine, line_of(this), &["visible"])?.to_bool()? {
                    return Ok(Value::Long(NONE));
                }
                let dash = read(call.machine, line_of(this), &["dashstyle"])?.to_i32()?;
                Ok(Value::Long(DASHES.iter().find(|own| own.1 == dash).map_or(1, |own| own.0)))
            })
            .set("LineStyle(Value As Variant)", |call, this| {
                let style = call.long(0)?;
                write(call.machine, line_of(this), &["visible"], Value::Boolean(style != NONE))?;
                match DASHES.iter().find(|own| own.0 == style) {
                    Some(own) => write(call.machine, line_of(this), &["dashstyle"], Value::Long(own.1)),
                    None => Ok(()),
                }
            })
            .get("Weight As Variant", |call, this| {
                let width = read(call.machine, line_of(this), &["weight"])?.to_f64()? as f32;
                let near = |own: &&(i32, f32)| ((own.1 - width).abs() * 100.0) as i32;
                Ok(Value::Long(WEIGHTS.iter().min_by_key(near).map_or(2, |own| own.0)))
            })
            .set("Weight(Value As Variant)", |call, this| {
                let weight = call.long(0)?;
                let width = WEIGHTS.iter().find(|own| own.0 == weight).ok_or_else(Fault::argument)?.1;
                write(call.machine, line_of(this), &["weight"], Value::Single(width))
            });
    });
    library.class::<ChartCharacters>("ChartCharacters", |class| {
        class
            .get("Application As Object", |_, this| Ok(this.0.object().application().into()))
            .get("Parent As Object", |_, this| Ok(this.0.object().parent().into()))
            .get("Count As Long", |_, this| Ok(count(this.0.text()?.encode_utf16().count())))
            .get("Text As String", |_, this| Ok(Value::text(this.0.text()?)))
            .set("Text(Value As String)", |call, this| {
                let text = call.string(0)?;
                this.0.set_text(&text)
            })
            .get("Caption As String", |_, this| Ok(Value::text(this.0.text()?)))
            .set("Caption(Value As String)", |call, this| {
                let text = call.string(0)?;
                this.0.set_text(&text)
            })
            .function("Delete As Variant", |_, this| this.0.set_text("").map(|()| Value::TRUE))
            .function("Insert(String As String) As Variant", |call, this| {
                let text = call.string(0)?;
                this.0.set_text(&text).map(|()| Value::TRUE)
            })
            // The font of some characters is the newer object, which has the same names for most.
            .get("Font As Object", |_, this| Ok(Object::new(Font2::of(this.0.clone())).into()));
    });
}

/// What belongs to the data of a chart.
macro_rules! of_data {
    ($($type:ident { $($field:ident: $of:ty),* } $name:literal, $parent:expr;)*) => {
        $(
            #[derive(Clone)]
            struct $type {
                chart: Chart,
                $($field: $of,)*
            }

            impl HostObject for $type {
                fn class(&self) -> (&'static str, &'static str) {
                    (LIBRARY, $name)
                }
            }

            impl Member for $type {
                fn app(&self) -> &PowerPoint {
                    self.chart.app()
                }

                fn parent(&self) -> Object {
                    let parent: fn(&Self) -> Object = $parent;
                    parent(self)
                }
            }
        )*
    };
}
of_data! {
    ChartData {} "ChartData", |this| Object::new(this.chart.clone());
    Book {} "Workbook", |this| Object::new(ChartData { chart: this.chart.clone() });
    Sheets {} "Sheets", |this| Object::new(Book { chart: this.chart.clone() });
    DataSheet { sheet: SheetId } "Worksheet", |this| Object::new(Book { chart: this.chart.clone() });
    Cells { sheet: SheetId, range: RangeRef, by: By } "Range",
        |this| Object::new(DataSheet { chart: this.chart.clone(), sheet: this.sheet });
    DataTable {} "ListObject", |this| Object::new(Book { chart: this.chart.clone() });
    DataTables {} "ListObjects", |this| Object::new(Book { chart: this.chart.clone() });
}

/// What the members of a range are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    Cells,
    Rows,
    Columns,
}

/// The value of a cell for a macro.
fn value_of(value: &CellValue) -> Value {
    match value {
        CellValue::Empty => Value::Empty,
        CellValue::Number(number) => Value::Double(*number),
        CellValue::Text(text) => Value::text(&**text),
        CellValue::Boolean(is_on) => Value::Boolean(*is_on),
        CellValue::Error(kind) => Value::Error(match kind {
            ErrorKind::Null => 2000,
            ErrorKind::DivisionByZero => 2007,
            ErrorKind::Value => 2015,
            ErrorKind::Reference => 2023,
            ErrorKind::Name => 2029,
            ErrorKind::Number => 2036,
            _ => 2042,
        }),
    }
}

/// As many values as a macro gets at once: some whole columns.
const MOST_VALUES: usize = 1 << 22;

impl Cells {
    fn with(&self, range: RangeRef) -> Self {
        Self { range, by: By::Cells, ..self.clone() }
    }

    fn size(&self) -> (usize, usize) {
        let (rows, columns) =
            (self.range.end.row - self.range.start.row, self.range.end.column - self.range.start.column);
        (rows as usize + 1, columns as usize + 1)
    }

    fn formula(&self) -> Outcome<String> {
        let workbook = self.chart.book()?.workbook;
        let sheet = workbook.sheet(self.sheet).ok_or_else(|| Fault::error(424))?;
        Ok(formula_of(&sheet.name, self.range))
    }

    /// A cell by its row and its column from 1, which can be outside of the range.
    fn cell(&self, row: i32, column: i32) -> Outcome<CellRef> {
        let cell = self.range.start.offset(i64::from(row) - 1, i64::from(column) - 1);
        cell.ok_or_else(|| Fault::described(1004, "Application-defined or object-defined error"))
    }

    /// The number of rows and of columns, when a list can have a value for each cell.
    fn size_of_list(&self) -> Outcome<(usize, usize)> {
        let (rows, columns) = self.size();
        // The memory is not enough for the cells of a whole worksheet.
        if rows * columns > MOST_VALUES {
            Err(Fault::error(7))
        } else {
            Ok((rows, columns))
        }
    }

    fn read(&self, read: impl Fn(&Workbook, CellRef) -> Value) -> Outcome {
        let workbook = self.chart.book()?.workbook;
        let (rows, columns) = self.size_of_list()?;
        if rows * columns == 1 {
            return Ok(read(&workbook, self.range.start));
        }
        let start = self.range.start;
        let list = Array::table(rows, columns, |row, column| {
            read(&workbook, CellRef::new(start.row + row as u32, start.column + column as u32))
        });
        Ok(Value::Array(Rc::new(list)))
    }

    /// Writes one value into all cells, or a list with each its own.
    fn write(&self, value: &Value) -> Outcome<()> {
        let (rows, columns) = self.size_of_list()?;
        let value_at = |row: usize, column: usize| -> Outcome {
            let Value::Array(list) = value else { return Ok(value.clone()) };
            let at = |dimension: &Dimension, index: usize| dimension.lowest + index as i32;
            let found = match &list.bounds[..] {
                [rows, columns] => list.get(&[at(rows, row), at(columns, column)]),
                // A list is one row, which all rows get.
                [columns] => list.get(&[at(columns, column)]),
                _ => None,
            };
            Ok(found.unwrap_or(Value::Error(2042)))
        };
        let mut entries = Vec::with_capacity(rows * columns);
        for row in 0..rows {
            for column in 0..columns {
                let cell = CellRef::new(self.range.start.row + row as u32, self.range.start.column + column as u32);
                entries.push((cell, value_at(row, column)?));
            }
        }
        let sheet = self.sheet;
        self.chart.change_book(|data| {
            let mut has_formula = false;
            for (cell, value) in &entries {
                let typed = match value {
                    Value::Empty | Value::Null | Value::Missing => CellValue::Empty,
                    Value::Boolean(is_on) => CellValue::Boolean(*is_on),
                    Value::Error(_) => CellValue::Error(ErrorKind::NotAvailable),
                    Value::String(text) => {
                        let text = text.to_str();
                        if text.starts_with('=') && text.len() > 1 {
                            has_formula = true;
                            let only = [RangeRef::new(*cell, *cell)];
                            let entry = Entry { text: &text, now: 0.0 };
                            data.workbook.enter(sheet, &only, *cell, entry).map_err(failed)?;
                            continue;
                        }
                        CellValue::text(text)
                    }
                    number => CellValue::Number(number.to_f64()?),
                };
                let own = data.workbook.sheet_mut(sheet).ok_or_else(|| Fault::error(424))?;
                own.cells.set_value(*cell, &typed);
            }
            for own in data.workbook.sheets() {
                let Some(used) = own.cells.used_range() else { continue };
                own.cells.for_each_formula(used, |_, _| has_formula = true);
            }
            if has_formula {
                let mut document = Document::new(data.workbook.clone(), CalculationEnvironment::default());
                document.calculate_all();
                data.workbook = document.workbook().clone();
            }
            Ok(())
        })
    }

    fn members(&self) -> Vec<Self> {
        let (rows, columns) = self.size();
        let (start, end) = (self.range.start, self.range.end);
        match self.by {
            By::Cells => self.range.cells().take(65_536).map(|cell| self.with(RangeRef::new(cell, cell))).collect(),
            By::Rows => (0..rows as u32)
                .map(|row| {
                    let row = start.row + row;
                    self.with(RangeRef::new(CellRef::new(row, start.column), CellRef::new(row, end.column)))
                })
                .collect(),
            By::Columns => (0..columns as u32)
                .map(|column| {
                    let column = start.column + column;
                    self.with(RangeRef::new(CellRef::new(start.row, column), CellRef::new(end.row, column)))
                })
                .collect(),
        }
    }

    fn count(&self) -> usize {
        let (rows, columns) = self.size();
        match self.by {
            By::Cells => rows * columns,
            By::Rows => rows,
            By::Columns => columns,
        }
    }
}

/// The column of an argument: a number or letters.
fn column(call: &mut Call<'_>, at: usize) -> Outcome<i32> {
    match call.plain(at)? {
        Value::String(text) => {
            let column = ferroui_spreadsheet_core::parse_column_name(&text.to_str()).ok_or_else(Fault::argument)?;
            Ok(column as i32 + 1)
        }
        number => number.to_i32(),
    }
}

/// `Range(Cell1, [Cell2])`: cells by their address, which is relative to those of `of`.
fn range_argument(call: &mut Call<'_>, of: &Cells) -> Outcome {
    fn one(value: &Value, of: &Cells) -> Outcome<Cells> {
        if let Value::Object(Some(object)) = value {
            return object.downcast::<Cells>().cloned().ok_or_else(Fault::mismatch);
        }
        let text = value.to_str()?;
        let workbook = of.chart.book()?.workbook;
        if let Some((sheet, range)) = cells_of(&workbook, &text) {
            let sheet = if text.contains('!') { sheet } else { of.sheet };
            let move_by = |cell: CellRef| cell.offset(i64::from(of.range.start.row), i64::from(of.range.start.column));
            let (start, end) = (move_by(range.start), move_by(range.end));
            let range = start.zip(end).map(|(start, end)| RangeRef::new(start, end)).ok_or_else(Fault::argument)?;
            return Ok(Cells { sheet, ..of.with(range) });
        }
        Err(Fault::described(1004, "Method 'Range' of object '_Worksheet' failed"))
    }
    let (first, second) = (call.argument(0).clone(), call.argument(1).clone());
    let first = one(&first, of)?;
    if second.is_missing() {
        return Ok(Object::new(first).into());
    }
    let second = one(&second, of)?;
    Ok(Object::new(first.with(first.range.union(&second.range))).into())
}

fn cells_argument(call: &mut Call<'_>, of: &Cells) -> Outcome {
    if !call.has(0) {
        return Ok(Object::new(of.with(of.range)).into());
    }
    let (row, columns) = (call.long(0)?, of.size().1 as i32);
    let cell = if call.has(1) {
        let column = column(call, 1)?;
        of.cell(row, column)?
    } else {
        // Cells are counted row by row.
        of.cell((row - 1).div_euclid(columns) + 1, (row - 1).rem_euclid(columns) + 1)?
    };
    Ok(Object::new(of.with(RangeRef::new(cell, cell))).into())
}

/// All cells of a sheet.
fn all_cells(sheet: &DataSheet) -> Cells {
    let last = CellRef::new(ferroui_spreadsheet_core::MAX_ROWS - 1, ferroui_spreadsheet_core::MAX_COLUMNS - 1);
    Cells {
        chart: sheet.chart.clone(),
        sheet: sheet.sheet,
        range: RangeRef::new(CellRef::new(0, 0), last),
        by: By::Cells,
    }
}

fn add_cells(library: &mut Library) {
    library.class::<Cells>("Range", |class| {
        common(class);
        for name in ["Value", "Value2"] {
            class.member(CallKind::Get, format!("{name} As Variant"), |call| {
                let of = this::<Cells>(call)?;
                let sheet = of.sheet;
                let value = move |workbook: &Workbook, cell| {
                    workbook.sheet(sheet).map_or(Value::Empty, |own| value_of(&own.cells.value(cell)))
                };
                of.read(value)
            });
            if name == "Value" {
                class.is_default();
            }
            class.member(CallKind::Let, format!("{name}(Value As Variant)"), |call| {
                let value = call.plain(0)?;
                this::<Cells>(call)?.write(&value).map(|()| Value::Empty)
            });
        }
        class
            .get("Formula As Variant", |_, this| {
                let sheet = this.sheet;
                this.read(move |workbook, cell| Value::text(workbook.input_text(sheet, cell)))
            })
            .set("Formula(Value As Variant)", |call, this| {
                let value = call.plain(0)?;
                this.write(&value)
            })
            .get("Text As Variant", |_, this| {
                let workbook = this.chart.book()?.workbook;
                let value = workbook.sheet(this.sheet).map(|own| value_of(&own.cells.value(this.range.start)));
                Ok(Value::text(value.unwrap_or(Value::Empty).to_str()?))
            })
            .get("Item([RowIndex], [ColumnIndex]) As Object", |call, this| match this.by {
                By::Cells => cells_argument(call, this),
                _ => {
                    let (index, all) = (call.long(0)?, this.members());
                    let own = usize::try_from(index - 1).ok().and_then(|at| all.get(at).cloned());
                    Ok(Object::new(own.ok_or_else(|| out_of_range("Range", index, all.len()))?).into())
                }
            })
            .get("Cells([RowIndex], [ColumnIndex]) As Object", cells_argument)
            .get("Range(Cell1, [Cell2]) As Object", range_argument)
            .get("Count As Long", |_, this| Ok(count(this.count())))
            .get("Row As Long", |_, this| Ok(Value::Long(this.range.start.row as i32 + 1)))
            .get("Column As Long", |_, this| Ok(Value::Long(this.range.start.column as i32 + 1)))
            .get("Rows As Object", |_, this| Ok(Object::new(Cells { by: By::Rows, ..this.clone() }).into()))
            .get("Columns As Object", |_, this| Ok(Object::new(Cells { by: By::Columns, ..this.clone() }).into()))
            .get(
                "Address([RowAbsolute As Boolean = True], [ColumnAbsolute As Boolean = True]) As String",
                |call, this| {
                    let (rows, columns) = (call.flag_or(0, true)?, call.flag_or(1, true)?);
                    let one = |cell: CellRef| {
                        let sign = |is_absolute: bool| if is_absolute { "$" } else { "" };
                        let column = ferroui_spreadsheet_core::column_name(cell.column);
                        format!("{}{column}{}{}", sign(columns), sign(rows), cell.row + 1)
                    };
                    let (start, end) = (one(this.range.start), one(this.range.end));
                    Ok(Value::text(if start == end { start } else { format!("{start}:{end}") }))
                },
            )
            .get("Offset([RowOffset], [ColumnOffset]) As Object", |call, this| {
                let (rows, columns) = (i64::from(call.long_or(0, 0)?), i64::from(call.long_or(1, 0)?));
                let moved = this.range.start.offset(rows, columns).zip(this.range.end.offset(rows, columns));
                let (start, end) = moved.ok_or_else(Fault::argument)?;
                Ok(Object::new(this.with(RangeRef::new(start, end))).into())
            })
            .get("Resize([RowSize], [ColumnSize]) As Object", |call, this| {
                let (rows, columns) = this.size();
                let (rows, columns) = (call.long_or(0, rows as i32)?, call.long_or(1, columns as i32)?);
                if rows < 1 || columns < 1 {
                    return Err(Fault::argument());
                }
                Ok(Object::new(this.with(RangeRef::new(this.range.start, this.cell(rows, columns)?))).into())
            })
            .function("ClearContents As Variant", |_, this| this.write(&Value::Empty).map(|()| Value::TRUE))
            .function("Clear As Variant", |_, this| this.write(&Value::Empty).map(|()| Value::TRUE))
            .function("Select As Variant", |_, _| Ok(Value::TRUE))
            .items(|_, this| Ok(listed(this.members().into_iter().map(|own| Object::new(own).into()).collect())));
    });
}

fn add_sheets(library: &mut Library) {
    fn names(chart: &Chart) -> Outcome<Vec<(SheetId, String)>> {
        Ok(chart.book()?.workbook.sheets().map(|own| (own.id, own.name.to_string())).collect())
    }
    fn sheet_of(call: &mut Call<'_>, chart: &Chart) -> Outcome {
        let all = names(chart)?;
        let at = place_of(call, 0, "Sheets", all.len(), |at| all[at].1.clone())?;
        Ok(Object::new(DataSheet { chart: chart.clone(), sheet: all[at].0 }).into())
    }
    library.class::<Sheets>("Sheets", |class| {
        common(class);
        class
            .function("Item(Index) As Object", |call, this| sheet_of(call, &this.chart))
            .is_default()
            .get("Count As Long", |_, this| Ok(count(names(&this.chart)?.len())))
            .items(|_, this| {
                let one =
                    |own: (SheetId, String)| Object::new(DataSheet { chart: this.chart.clone(), sheet: own.0 }).into();
                Ok(listed(names(&this.chart)?.into_iter().map(one).collect()))
            });
    });
    library.class::<Book>("Workbook", |class| {
        common(class);
        for name in ["Worksheets", "Sheets"] {
            class.member(CallKind::Get, format!("{name}([Index]) As Object"), |call| {
                let chart = this::<Book>(call)?.chart.clone();
                if call.has(0) {
                    return sheet_of(call, &chart);
                }
                Ok(Object::new(Sheets { chart }).into())
            });
        }
        class
            .get("ActiveSheet As Object", |_, this| {
                let sheet = this.chart.book()?.workbook.active_sheet;
                Ok(Object::new(DataSheet { chart: this.chart.clone(), sheet }).into())
            })
            .get("Name As String", |_, _| Ok(Value::text("Chart in Microsoft PowerPoint")))
            .method("Activate", |_, _| Ok(()))
            .method("Save", |_, _| Ok(()))
            .method("Close([SaveChanges], [Filename], [RouteWorkbook])", |_, _| Ok(()));
    });
    library.class::<DataSheet>("Worksheet", |class| {
        common(class);
        class
            .get("Name As String", |_, this| {
                let all = names(&this.chart)?;
                Ok(Value::text(all.into_iter().find(|own| own.0 == this.sheet).map(|own| own.1).unwrap_or_default()))
            })
            .set("Name(Value As String)", |call, this| {
                let name = call.string(0)?;
                this.chart.change_book(|data| data.workbook.rename_sheet(this.sheet, name).map_err(failed))
            })
            .get("Index As Long", |_, this| {
                let all = names(&this.chart)?;
                Ok(count(all.iter().position(|own| own.0 == this.sheet).map_or(0, |at| at + 1)))
            })
            .get("Range(Cell1, [Cell2]) As Object", |call, this| range_argument(call, &all_cells(this)))
            .get("Cells([RowIndex], [ColumnIndex]) As Object", |call, this| cells_argument(call, &all_cells(this)))
            .get("UsedRange As Object", |_, this| {
                let workbook = this.chart.book()?.workbook;
                let used = workbook.sheet(this.sheet).and_then(|own| own.cells.used_range());
                let range = used.unwrap_or_else(|| RangeRef::new(CellRef::new(0, 0), CellRef::new(0, 0)));
                Ok(Object::new(all_cells(this).with(range)).into())
            })
            .get("ListObjects([Index]) As Object", |call, this| {
                let chart = this.chart.clone();
                Ok(if call.has(0) { Object::new(DataTable { chart }) } else { Object::new(DataTables { chart }) }
                    .into())
            })
            .method("Activate", |_, _| Ok(()))
            .method("Select([Replace])", |_, _| Ok(()));
    });
    library.class::<DataTables>("ListObjects", |class| {
        common(class);
        class
            .function(
                "Item(Index) As Object",
                |_, this| Ok(Object::new(DataTable { chart: this.chart.clone() }).into()),
            )
            .is_default()
            .get("Count As Long", |_, _| Ok(Value::Long(1)))
            .items(|_, this| Ok(listed(vec![Object::new(DataTable { chart: this.chart.clone() }).into()])));
    });
    library.class::<DataTable>("ListObject", |class| {
        fn cells(this: &DataTable) -> Outcome<Cells> {
            let table = this.chart.book()?.table.ok_or_else(|| failed("The data of the chart is not one table."))?;
            Ok(Cells { chart: this.chart.clone(), sheet: table.sheet, range: table.range, by: By::Cells })
        }
        common(class);
        class
            .get("Name As String", |_, _| Ok(Value::text("Table1")))
            .get("Range As Object", |_, this| Ok(Object::new(cells(this)?).into()))
            .get("DataBodyRange As Object", |_, this| {
                let own = cells(this)?;
                let mut range = own.range;
                range.start.row = (range.start.row + 1).min(range.end.row);
                Ok(Object::new(own.with(range)).into())
            })
            .method("Resize(Range As Object)", |call, this| {
                // The chart shows the cells of the table, so it has other series and points then.
                let object = call.object(0)?;
                let cells = object.downcast::<Cells>().ok_or_else(Fault::mismatch)?;
                let (sheet, range) = (cells.sheet, cells.range);
                this.chart.change_book(|data| {
                    let old = data.table.map(|table| table.series_in);
                    let series_in = old.unwrap_or_else(|| series_in(range, None));
                    data.table = Some(ChartTable { sheet, range, series_in });
                    Ok(())
                })
            });
    });
}

fn add_own(class: &mut ClassBuilder<'_, Chart>) {
    class
        .get("ChartData As ChartData", |_, this| Ok(Object::new(ChartData { chart: this.clone() }).into()))
        .get("Name As String", |_, this| Ok(Value::text(this.0.get()?.name.to_string())))
        .set("Name(Value As String)", |call, this| {
            let name = call.string(0)?;
            this.0.change_shape(|shape| shape.name = name.as_str().into())
        })
        .method("SetSourceData(Source As String, [PlotBy])", |call, this| {
            let by_rows = if call.has(1) { Some(call.long(1)? == 1) } else { None };
            let source = call.plain(0)?;
            this.set_source(call.machine, &source, by_rows)
        })
        .function("Select([Replace]) As Variant", |_, this| {
            ChartOwner::select(this, Part::ChartArea).map(|()| Value::TRUE)
        })
        .function("Delete As Variant", |_, this| this.0.edit(Editor::delete_shapes).map(|_| Value::TRUE))
        .function("Copy([Before], [After]) As Variant", |_, this| ChartOwner::copy(this).map(|()| Value::TRUE))
        .method("CopyPicture([Appearance As Long = 1], [Format As Long = -4147], [Size As Long = 2])", |_, this| {
            ChartOwner::copy(this)
        });
    keep(
        class,
        &[
            ("ShowDataLabelsOverMaximum", "Boolean", 1),
            ("ShowAllFieldButtons", "Boolean", 0),
            ("CategoryLabelLevel", "Long", -1),
            ("SeriesNameLevel", "Long", -1),
        ],
    );
}

pub(crate) fn add(library: &mut Library) {
    add_chart_classes(library);
    library.class::<Chart>("Chart", |class| {
        // Of two members with the same name the first one counts.
        add_own(class);
        add_chart_members(class);
        common(class);
    });
    library.class::<ChartData>("ChartData", |class| {
        common(class);
        class
            .get("Workbook As Object", |_, this| Ok(Object::new(Book { chart: this.chart.clone() }).into()))
            .get("IsLinked As Boolean", |_, _| Ok(Value::FALSE))
            .method("Activate", |_, _| Ok(()))
            .method("ActivateChartDataWindow", |_, _| Ok(()))
            .method("BreakLink", |_, _| Ok(()));
    });
    add_looks(library);
    add_cells(library);
    add_sheets(library);
}
