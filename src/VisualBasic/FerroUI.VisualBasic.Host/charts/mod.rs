//! The charts of Office for macros: `Chart`, `Series`, `Axis` and what belongs to them. Excel, Word
//! and PowerPoint have the same members there.
//!
//! An application implements [`ChartOwner`] for its charts, gives its class `Chart` the members of
//! [`add_chart_members`], and its library the other classes with [`add_chart_classes`].

mod axis;
mod chart;
mod kinds;
mod labels;
mod part;
mod series;

pub use chart::{add_chart_members, set_chart_kind, HasChart};
pub use kinds::{kind_number, kind_of_number, NumberedKind};
pub use part::{ChartFormat, ChartPart, PartOf};

use ferroui_drawingml::color::ColorMap;
use ferroui_drawingml::theme::Theme;
use ferroui_geometry::Rect;
use ferroui_openxml_charts::data::{DataCell, DataRange, DataSource, DataValue};
use ferroui_openxml_charts::edit::{ChartEditor, DataReference, SeriesData};
use ferroui_openxml_charts::{ChartDrawing, ChartSpace, Part};
use ferroui_visualbasic_runtime::{Array, Call, Fault, HostObject, Items, Library, Machine, Object, Outcome, Value};
use std::rc::Rc;

use crate::drawing::DrawnObject;

/// A chart of a document.
pub trait ChartOwner {
    /// The library of the application, such as `Excel`.
    fn library(&self) -> &'static str;

    fn application(&self) -> Object;

    /// The object `Chart`.
    fn object(&self) -> Object;

    /// Tells one chart from another.
    fn key(&self) -> (u64, u64);

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)>;

    /// What the chart is now.
    fn space(&self) -> Outcome<Rc<ChartSpace>>;

    /// Changes the chart. Nothing is changed where `work` returns `false`.
    fn edit(&self, work: &mut dyn FnMut(&mut ChartEditor<'_>, &ChartSpace) -> bool) -> Outcome<bool>;

    /// Calls `work` with the cells that the chart can show.
    fn with_data(&self, work: &mut dyn FnMut(&dyn DataSource)) -> Outcome<()>;

    /// Calculates what the charts show, before a macro reads it.
    fn settle(&self, _machine: &mut Machine) -> Outcome<()> {
        Ok(())
    }

    /// The formula of cells that a macro gives, without an equal sign: an object of the
    /// application, or a text as it is typed in, which can have another notation. `None` for
    /// something else.
    fn formula_of(&self, _machine: &mut Machine, _value: &Value) -> Outcome<Option<String>> {
        Ok(None)
    }

    /// The series that the cells of `source` are, with their names and categories. None where the
    /// application cannot tell.
    fn series_of(&self, _machine: &mut Machine, _source: &Value, _by_rows: Option<bool>) -> Outcome<Vec<SeriesData>> {
        Ok(Vec::new())
    }

    /// Takes the cells of `source` as the data. `by_rows` says where the series are.
    fn set_source(&self, machine: &mut Machine, source: &Value, by_rows: Option<bool>) -> Outcome<()>;

    /// The size in points.
    fn size(&self) -> Outcome<(f64, f64)>;

    /// The chart as it is drawn, for the places of its parts.
    fn drawing(&self) -> Option<Rc<ChartDrawing>> {
        None
    }

    fn select(&self, _part: Part) -> Outcome<()> {
        Ok(())
    }

    /// Copies the chart.
    fn copy(&self) -> Outcome<()> {
        Err(no("Copy", "ChartArea"))
    }

    /// `Font`, `Interior` and `Border` are classes of the application.
    fn font(&self, of: Rc<dyn DrawnObject>) -> Outcome;

    fn interior(&self, of: Rc<dyn DrawnObject>) -> Outcome;

    fn border(&self, of: Rc<dyn DrawnObject>) -> Outcome;

    /// `Characters([Start], [Length])`
    fn characters(&self, call: &mut Call<'_>, of: Rc<dyn DrawnObject>) -> Outcome;

    /// A color of the palette that files had before themes.
    fn indexed_color(&self, _index: i32) -> Option<u32> {
        None
    }
}

pub(crate) fn failed(text: impl AsRef<str>) -> Fault {
    Fault::application(text.as_ref())
}

/// What a method of a class says when it does nothing.
pub(crate) fn no(what: &str, class: &str) -> Fault {
    failed(format!("{what} method of {class} class failed"))
}

pub(crate) fn unable(what: &str, class: &str) -> Fault {
    failed(format!("Unable to set the {what} property of the {class} class"))
}

/// The places of several things, from 0, that an argument names: a number from 1 or a name.
pub(crate) fn place_of(call: &mut Call<'_>, at: usize, names: &[String]) -> Outcome<usize> {
    let wanted = call.plain(at)?;
    let found = match &wanted {
        Value::String(text) => {
            let text = text.to_str();
            names.iter().position(|name| name.to_lowercase() == text.to_lowercase())
        }
        number => usize::try_from(number.to_i32()? - 1).ok().filter(|at| *at < names.len()),
    };
    found.ok_or_else(|| failed("Invalid Parameter"))
}

pub(crate) fn listed(values: Vec<Value>) -> Items {
    let mut values = values.into_iter();
    Box::new(move |_| Ok(values.next()))
}

/// Data that a macro gives: cells of the application, a formula as a text, a text or a list.
pub(crate) fn data_of_value(
    chart: &dyn ChartOwner,
    machine: &mut Machine,
    value: &Value,
    is_name: bool,
) -> Outcome<DataReference> {
    if let Value::String(text) = value {
        let text = text.to_str();
        let given = match text.trim().strip_prefix('=') {
            None if is_name => return Ok(DataReference::of_text(&text)),
            given => given.unwrap_or(&text),
        };
        let formula = chart.formula_of(machine, &Value::text(given))?;
        return series::argument(chart, formula.as_deref().unwrap_or(given))?.ok_or_else(Fault::argument);
    }
    if let Some(formula) = chart.formula_of(machine, value)? {
        return reference_of(chart, &formula);
    }
    let cell = |value: &Value| -> Outcome<DataCell> {
        let value = match value {
            Value::Empty | Value::Null | Value::Missing => DataValue::Empty,
            Value::String(text) => DataValue::Text(text.to_str().into()),
            Value::Error(_) => DataValue::Error("#N/A".into()),
            number => DataValue::Number(number.to_f64()?),
        };
        Ok(DataCell { value, format: None })
    };
    let cells = match machine.plain(value)? {
        Value::Array(list) => list.iter().map(|value| cell(&value)).collect::<Outcome<Vec<_>>>()?,
        one => vec![cell(&one)?],
    };
    Ok(DataReference { formula: String::new(), cells: DataRange { columns: 1, cells } })
}

/// The cells of a formula; an error where there are none.
pub(crate) fn reference_of(chart: &dyn ChartOwner, formula: &str) -> Outcome<DataReference> {
    let mut found = None;
    chart.with_data(&mut |source| found = Some(DataReference::new(formula, source)))?;
    found.filter(|found| !found.cells.cells.is_empty()).ok_or_else(|| failed("The formula of the series is not valid."))
}

/// The cells as macros get them.
pub(crate) fn values_of(cells: &[DataCell]) -> Value {
    let value = |cell: &DataCell| match &cell.value {
        DataValue::Empty => Value::Empty,
        DataValue::Number(number) => Value::Double(*number),
        DataValue::Text(text) => Value::text(&**text),
        DataValue::Error(_) => Value::Error(2042),
    };
    let mut list = Array::list(ferroui_visualbasic_runtime::Type::Variant, cells.iter().map(value).collect());
    for dimension in &mut list.bounds {
        dimension.lowest = 1;
    }
    Value::Array(Rc::new(list))
}

/// Where a part is in points.
pub(crate) fn area_of(chart: &dyn ChartOwner, part: Part, is_inner: bool) -> Outcome<Rect> {
    let (width, height) = chart.size()?;
    if let Some(drawing) = chart.drawing() {
        let scale = (width / drawing.size.width.max(1.0), height / drawing.size.height.max(1.0));
        let area = match part {
            Part::PlotArea if is_inner => Some(drawing.plot),
            Part::PlotArea => Some(drawing.outer_plot),
            part => drawing.places(part).iter().filter_map(|region| region.bounds()).reduce(|all, area| all.union(area)),
        };
        if let Some(area) = area {
            return Ok(Rect::new(area.x * scale.0, area.y * scale.1, area.width * scale.0, area.height * scale.1));
        }
    }
    // Without the text of the chart laid out there are only the places that the chart says itself.
    let space = chart.space()?;
    let own = &space.chart;
    let (layout, usual) = match part {
        Part::PlotArea => (own.plot.layout, Rect::new(0.05, 0.15, 0.9, 0.7)),
        Part::Title => (own.title.as_ref().and_then(|title| title.layout), Rect::new(0.35, 0.02, 0.3, 0.1)),
        Part::Legend => (own.legend.as_ref().and_then(|legend| legend.layout), Rect::new(0.25, 0.9, 0.5, 0.08)),
        _ => (None, Rect::new(0.0, 0.0, 1.0, 1.0)),
    };
    let usual = Rect::new(usual.x * width, usual.y * height, usual.width * width, usual.height * height);
    Ok(layout.map_or(usual, |layout| layout.apply(usual, ferroui_geometry::Size::new(width, height))))
}

/// Adds the classes of charts, except `Chart` itself.
pub fn add_chart_classes(library: &mut Library) {
    part::add(library);
    chart::add(library);
    series::add(library);
    axis::add(library);
    labels::add(library);
}

/// Whether two objects are the same part of the same chart.
pub(crate) fn is_same<T: HostObject + PartialEq>(this: &T, other: &dyn HostObject) -> bool {
    (other as &dyn std::any::Any).downcast_ref::<T>().is_some_and(|other| this == other)
}
