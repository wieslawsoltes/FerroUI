//! Charts of pivot tables. Their series are the results of the table without its totals, and the
//! chart follows the table when that changes.

use crate::data::{formula_of, DataCell, DataRange, DataValue, WorkbookData};
use crate::edit::{ChartEditor, DataReference, SeriesData};
use crate::kind::ChartKind;
use crate::looks::Place;
use crate::model::{ButtonPlace, FieldButton};
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::{units, Ns};
use ferroui_spreadsheet_core::pivot::{AxisField, PivotCache, PivotTable};
use ferroui_spreadsheet_core::{CellRef, RangeRef, SheetId, Workbook};

/// The most series that a chart has.
const MOST_SERIES: usize = 255;

/// What a chart calls the results of a table that has no fields on an axis.
const TOTAL: &str = "Total";

/// The names of the worksheet and of the pivot table that a chart shows.
pub fn names_of(space: &Element) -> Option<(String, String)> {
    let name = space.child(Ns::C, "pivotSource")?.child(Ns::C, "name")?.text();
    // `[Book1.xlsx]Sheet1!PivotTable1`
    let (sheet, table) = name.rsplit_once('!')?;
    let sheet = sheet.trim_matches('\'');
    let sheet = sheet.strip_prefix('[').and_then(|rest| rest.split_once(']')).map_or(sheet, |(_, sheet)| sheet);
    Some((sheet.replace("''", "'"), table.to_owned()))
}

/// The pivot table that a chart shows.
pub fn table_of<'w>(space: &Element, workbook: &'w Workbook) -> Option<(SheetId, &'w PivotTable)> {
    let (sheet, table) = names_of(space)?;
    let sheet = workbook.sheets().find(|known| known.name.to_lowercase() == sheet.to_lowercase())?;
    Some((sheet.id, sheet.pivots.iter().find(|known| *known.name == *table)?))
}

/// Makes a chart one of a pivot table. `book` is the name of the file, for a chart that had none.
pub fn set_table(space: &mut Element, book: &str, sheet: &str, table: &str) {
    let known = space.child(Ns::C, "pivotSource").and_then(|source| source.child(Ns::C, "name")).map(Element::text);
    let known = known.as_deref().and_then(|name| name.trim_start_matches('\'').strip_prefix('[')?.split_once(']'));
    let name = format!("[{}]{sheet}!{table}", known.map_or(book, |(known, _)| known));
    let set = |source: &mut Element| {
        source.children.retain(|node| !matches!(node, Node::Element(child) if child.local == "name"));
        source.children.insert(0, Node::Element(Element::new(Ns::C, "name").with_text(name)));
    };
    if let Some(source) = space.child_mut(Ns::C, "pivotSource") {
        return set(source);
    }
    let mut source = Element::new(Ns::C, "pivotSource").with_child(Element::new(Ns::C, "fmtId").with_attr("val", "0"));
    set(&mut source);
    // It is one of the first children of the chart.
    let before = ["date1904", "lang", "roundedCorners", "AlternateContent", "style", "clrMapOvr"];
    let is_before = |node: &Node| matches!(node, Node::Element(child) if before.contains(&&*child.local));
    let at = space.children.iter().rposition(is_before).map_or(0, |at| at + 1);
    space.children.insert(at, Node::Element(source));
}

/// The extension that says which buttons of fields a chart has.
const PIVOT_OPTIONS: &str = "{781A3756-C4B2-4CAC-9D66-4F8BD8637D16}";

fn options_of(space: &Element) -> Option<&Element> {
    let is_ours = |extension: &&Element| extension.attr("uri").is_some_and(|uri| uri.eq_ignore_ascii_case(PIVOT_OPTIONS));
    space.child(Ns::C, "extLst")?.elements().find(is_ours)?.child(Ns::C14, "pivotOptions")
}

/// Whether the chart shows the buttons of its fields.
pub fn shows_buttons(space: &Element) -> bool {
    let is_on = |name: &str| {
        let option = options_of(space)?.child(Ns::C14, name)?;
        Some(units::on_off(option.attr("val")))
    };
    is_on("dropZonesVisible").unwrap_or(false)
}

/// Shows or hides the buttons of the fields.
pub fn set_shows_buttons(space: &mut Element, is_shown: bool) {
    let is_ours = |node: &Node| matches!(node, Node::Element(child) if child.attr("uri").is_some_and(|uri| uri.eq_ignore_ascii_case(PIVOT_OPTIONS)));
    let mut list = match space.children.iter().position(|node| matches!(node, Node::Element(child) if child.local == "extLst")) {
        Some(at) => match space.children.remove(at) {
            Node::Element(list) => list,
            _ => return,
        },
        None => Element::new(Ns::C, "extLst"),
    };
    list.children.retain(|node| !is_ours(node));
    if is_shown {
        let zones = ["dropZoneFilter", "dropZoneCategories", "dropZoneData", "dropZoneSeries", "dropZonesVisible"];
        let zones = zones.map(|name| Element::new(Ns::C14, name).with_attr("val", "1"));
        let options = Element::new(Ns::C14, "pivotOptions").with_children(zones);
        list.push(Element::new(Ns::C, "ext").with_attr("uri", PIVOT_OPTIONS).with_child(options));
    }
    if !list.children.is_empty() {
        // Nothing comes after it.
        space.push(list);
    }
}

/// The buttons that the chart of a pivot table shows, for [`ChartSpace::field_buttons`].
///
/// [`ChartSpace::field_buttons`]: crate::ChartSpace::field_buttons
pub fn field_buttons(space: &Element, table: &PivotTable, cache: &PivotCache) -> Vec<FieldButton> {
    let Some(options) = options_of(space).filter(|_| shows_buttons(space)) else { return Vec::new() };
    let is_on = |name: &str| options.child(Ns::C14, name).is_some_and(|option| units::on_off(option.attr("val")));
    let button = |place: ButtonPlace, field: u32| FieldButton {
        place,
        text: table.field_name(cache, field).clone(),
        field: Some(field),
        is_filtered: table.is_field_filtered(field),
    };
    let mut buttons = Vec::new();
    if is_on("dropZoneFilter") {
        buttons.extend(table.pages.iter().map(|page| button(ButtonPlace::Filter, page.field)));
    }
    if is_on("dropZoneData") {
        let of_value = |name: &std::sync::Arc<str>| FieldButton {
            place: ButtonPlace::Value,
            text: name.clone(),
            field: None,
            is_filtered: false,
        };
        buttons.extend(table.values.iter().map(|value| of_value(&value.name)));
    }
    let axes =
        [("dropZoneCategories", ButtonPlace::Category, &table.rows), ("dropZoneSeries", ButtonPlace::Series, &table.columns)];
    for (name, place, axis) in axes {
        if is_on(name) {
            buttons.extend(axis.iter().map(|field| match field {
                AxisField::Field(field) => button(place, *field),
                AxisField::Values => FieldButton { place, text: "Values".into(), field: None, is_filtered: false },
            }));
        }
    }
    buttons
}

/// Whether a kind of chart can show a pivot table: those of points and the newer ones cannot.
pub fn can_show_table(kind: ChartKind) -> bool {
    use ChartKind as K;
    !kind.is_extended() && !matches!(kind, K::Scatter { .. } | K::Bubble | K::Bubble3D | K::Stock { .. })
}

/// The series of a pivot table: its columns, with its rows as the categories.
pub fn series_of_table(data: WorkbookData<'_>, sheet: SheetId, table: &PivotTable) -> Vec<SeriesData> {
    let Some((worksheet, cache)) = data.workbook.sheet(sheet).zip(data.workbook.pivot_cache(table.cache)) else {
        return Vec::new();
    };
    let (rows, mut columns) =
        (table.result_lines(true, cache, data.workbook.dates), table.result_lines(false, cache, data.workbook.dates));
    columns.truncate(MOST_SERIES);
    let (start, end) = (table.range.start, table.range.end);
    let first = CellRef::new(start.row + table.header_rows, start.column + table.label_columns);
    if rows.is_empty() || first.row > end.row {
        return Vec::new();
    }
    let text = |text: &str| DataCell::from(text);
    let reference = |range: RangeRef, columns: usize, cells: Vec<DataCell>| DataReference {
        formula: formula_of(&worksheet.name, range),
        cells: DataRange { columns, cells },
    };
    let levels = rows.first().map_or(0, |(_, labels)| labels.len());
    let categories = (table.label_columns > 0).then(|| {
        let mut cells = Vec::with_capacity(rows.len() * levels.max(1));
        let mut before: &[Option<String>] = &[];
        for (_, labels) in &rows {
            // An item further out is named once for all that is in it.
            let common = labels.iter().zip(before).take_while(|(new, old)| new == old).count();
            let label = |(depth, label): (usize, &Option<String>)| match label {
                Some(label) if depth >= common || depth + 1 == levels => text(label),
                _ => DataCell::default(),
            };
            cells.extend(labels.iter().enumerate().map(label));
            before = labels;
        }
        if levels == 0 {
            cells.extend(rows.iter().map(|_| text(TOTAL)));
        }
        let last = CellRef::new(end.row, start.column + table.label_columns - 1);
        reference(RangeRef::new(CellRef::new(first.row, start.column), last), levels.max(1), cells)
    });
    let series = columns.iter().map(|(line, labels)| {
        let column = first.column + line;
        let name = labels.iter().flatten().map(String::as_str).collect::<Vec<_>>().join(" - ");
        let header = RangeRef::new(CellRef::new(start.row, column), CellRef::new(first.row.max(start.row + 1) - 1, column));
        let whole = RangeRef::new(CellRef::new(first.row, column), CellRef::new(end.row, column));
        let cells = data.cells(sheet, whole, false).map(|range| range.cells).unwrap_or_default();
        let values = rows.iter().map(|(row, _)| cells.get(*row as usize).cloned().unwrap_or_default());
        // What a table shows for no records, such as a dash, is not a zero.
        let values = values.map(|cell| match cell.value {
            DataValue::Text(_) => DataCell::default(),
            _ => cell,
        });
        SeriesData {
            name: Some(reference(header, 1, vec![text(if name.is_empty() { TOTAL } else { &name })])),
            categories: categories.clone(),
            values: reference(whole, 1, values.collect()),
            sizes: None,
        }
    });
    series.collect()
}

/// Gives the chart of a pivot table what the table shows now. Returns whether the chart is another
/// one then. One whose table is not there, or comes from a cube, keeps what it has.
pub fn follow_table(space: &mut Element, data: WorkbookData<'_>) -> bool {
    let Some((sheet, table)) = table_of(space, data.workbook).filter(|(_, table)| !table.is_fixed) else { return false };
    let series = series_of_table(data, sheet, table);
    let before = space.clone();
    let Ok(mut editor) = ChartEditor::new(space, Place::Worksheet) else { return false };
    editor.set_data(&series);
    *space != before
}

/// Makes the chart of a pivot table one with the values that the table had, as it is not there any
/// more.
pub fn leave_table(space: &mut Element, data: WorkbookData<'_>) {
    let table = table_of(space, data.workbook).filter(|(_, table)| !table.is_fixed);
    if let Some((sheet, table)) = table {
        let mut series = series_of_table(data, sheet, table);
        for series in &mut series {
            let parts = series.name.iter_mut().chain(&mut series.categories).chain([&mut series.values]);
            parts.for_each(|part| part.formula.clear());
        }
        if let Ok(mut editor) = ChartEditor::new(space, Place::Worksheet) {
            editor.set_data(&series);
        }
    }
    space.children.retain(|node| !matches!(node, Node::Element(child) if child.local == "pivotSource"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{edit, ChartSpace, Defaults, Stacking};
    use ferroui_spreadsheet_core::calc::CalculationEnvironment;
    use ferroui_spreadsheet_core::pivot::{AxisField, PivotSource};
    use std::sync::Arc;

    const KIND: ChartKind = ChartKind::Column(Stacking::None);

    fn cell(text: &str) -> CellRef {
        text.parse().unwrap()
    }

    /// Sales with a pivot table at F1 of a second worksheet: regions and products as rows, years as
    /// columns.
    fn sales() -> (Workbook, SheetId, Arc<str>) {
        let mut workbook = Workbook::default();
        let data = workbook.active_sheet;
        let rows = ["Region,Product,Year,Units", "East,Tea,2025,1", "East,Ale,2025,2", "West,Tea,2026,4", "West,Tea,2025,8"];
        for (row, line) in rows.iter().enumerate() {
            for (column, text) in line.split(',').enumerate() {
                let value = text.parse::<f64>().map_or_else(|_| text.into(), |number| number.into());
                workbook.sheet_mut(data).unwrap().cells.set_value(CellRef::new(row as u32, column as u32), &value);
            }
        }
        let environment = CalculationEnvironment::default();
        let name = workbook.sheet(data).unwrap().name.clone();
        let sheet = workbook.insert_sheet(1, "It's").unwrap();
        let source = PivotSource::Range { sheet: name, range: "A1:D5".parse().unwrap() };
        let table = workbook.create_pivot(source, sheet, cell("F1")).unwrap();
        workbook
            .change_pivot(sheet, &table, true, &environment, |table, cache| {
                table.add_to_axis(cache, AxisField::Field(0), true, 0);
                table.add_to_axis(cache, AxisField::Field(1), true, 1);
                table.add_to_axis(cache, AxisField::Field(2), false, 0);
                table.add_value(cache, 3, 0);
                Ok(())
            })
            .unwrap();
        (workbook, sheet, table)
    }

    fn names(space: &Element) -> Vec<String> {
        let space = ChartSpace::read(space, Defaults::Later).unwrap();
        space.series().map(|(_, series)| series.name().unwrap_or_default()).collect()
    }

    fn values(space: &Element) -> Vec<Vec<Option<f64>>> {
        let space = ChartSpace::read(space, Defaults::Later).unwrap();
        space.series().map(|(_, series)| series.values.values.clone()).collect()
    }

    #[test]
    fn a_chart_follows_its_pivot_table() {
        let (mut workbook, sheet, table) = sales();
        let environment = CalculationEnvironment::default();
        let mut space = edit::create(KIND, &[], Place::Worksheet, workbook.dates);
        set_table(&mut space, "Book1.xlsx", "It's", &table);
        assert_eq!(names_of(&space), Some(("It's".to_owned(), table.to_string())));
        let follow = |space: &mut Element, workbook: &Workbook| {
            follow_table(space, WorkbookData { workbook, environment: &environment, sheet })
        };
        assert!(follow(&mut space, &workbook) && !follow(&mut space, &workbook));
        // Totals and the rows that only name a region are left out.
        assert_eq!(names(&space), ["2025", "2026"]);
        assert_eq!(values(&space), [[Some(2.0), Some(1.0), Some(8.0)], [None, None, Some(4.0)]]);
        let text = space.to_xml();
        assert!(text.contains("<c:f>'It''s'!$F$3:$F$8</c:f>") && text.contains("multiLvlStrCache"), "{text}");
        // A region without its products is one category, and a second value makes more series.
        workbook
            .change_pivot(sheet, &table, true, &environment, |table, cache| {
                table.fields[0].items[0].is_collapsed = true;
                table.add_value(cache, 3, 1);
                Ok(())
            })
            .unwrap();
        assert!(follow(&mut space, &workbook));
        let name = |year: u32, value: &str| format!("{year} - {value}");
        let (one, two) = ("Sum of Units", "Sum of Units2");
        assert_eq!(names(&space), [name(2025, one), name(2025, two), name(2026, one), name(2026, two)]);
        assert_eq!(values(&space)[0], [Some(3.0), Some(8.0)]);
        // The cells also have the totals, so they are not read for it.
        assert!(!crate::data::refresh(&mut space, &WorkbookData { workbook: &workbook, environment: &environment, sheet }));
        // Without the table the values stay.
        leave_table(&mut space, WorkbookData { workbook: &workbook, environment: &environment, sheet });
        assert!(names_of(&space).is_none() && crate::data::formulas(&space).is_empty());
        assert_eq!((names(&space).len(), values(&space)[0].clone()), (4, vec![Some(3.0), Some(8.0)]));
    }

    #[test]
    fn a_table_without_fields_on_an_axis_is_called_total() {
        let (mut workbook, sheet, table) = sales();
        let environment = CalculationEnvironment::default();
        workbook
            .change_pivot(sheet, &table, true, &environment, |table, _| {
                table.remove_from_axis(1);
                table.remove_from_axis(2);
                Ok(())
            })
            .unwrap();
        let (_, table) = workbook.sheet(sheet).map(|sheet| (sheet.id, sheet.pivots[0].clone())).unwrap();
        let data = WorkbookData { workbook: &workbook, environment: &environment, sheet };
        let series = series_of_table(data, sheet, &table);
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].name.as_ref().unwrap().cells.cells, [DataCell::from("Total")]);
        assert_eq!(series[0].name.as_ref().unwrap().formula, "'It''s'!$G$1");
        assert_eq!(series[0].values.cells.cells.len(), 2);
    }
}
