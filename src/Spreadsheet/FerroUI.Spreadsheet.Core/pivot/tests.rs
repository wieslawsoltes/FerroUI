use super::*;
use crate::calc::CalculationEnvironment;
use crate::edit::{Document, EditError, Entry};
use crate::store::{Cell, StyleId};
use crate::style::StyleChange;
use crate::worksheet::SheetId;
use crate::Workbook;

const NAME: &str = "PivotTable1";

fn cell(text: &str) -> CellRef {
    text.parse().unwrap_or_default()
}

fn range(text: &str) -> RangeRef {
    text.parse().unwrap_or(RangeRef::ALL)
}

fn environment() -> CalculationEnvironment {
    CalculationEnvironment::default()
}

type Sale = (&'static str, &'static str, (i32, i32, i32), f64, f64);

/// Sales by region, product and day.
const SALES: [Sale; 8] = [
    ("West", "Pears", (2025, 11, 3), 10.0, 20.0),
    ("East", "Apples", (2025, 11, 20), 5.0, 15.0),
    ("West", "Apples", (2025, 12, 1), 7.0, 21.0),
    ("East", "Pears", (2026, 1, 5), 3.0, 6.0),
    ("North", "Plums", (2026, 1, 9), 8.0, 40.0),
    ("West", "Plums", (2026, 2, 2), 1.0, 5.0),
    ("East", "Apples", (2026, 2, 14), 4.0, 12.0),
    ("West", "Pears", (2026, 2, 28), 6.0, 12.0),
];

struct Report {
    workbook: Workbook,
    data: SheetId,
    sheet: SheetId,
}

impl Report {
    fn new() -> Self {
        let mut workbook = Workbook::default();
        let data = workbook.active_sheet;
        let sheet = workbook.push_sheet("Report").unwrap_or(data);
        let dates = workbook.dates;
        let date = std::sync::Arc::make_mut(&mut workbook.styles)
            .changed(StyleId::default(), &StyleChange { number_format: Some("m/d/yyyy".into()), ..Default::default() });
        if let Some(sheet) = workbook.sheet_mut(data) {
            sheet.name = "Data".into();
            for (column, name) in (0..).zip(["Region", "Product", "Day", "Units", "Price"]) {
                sheet.cells.set_value(CellRef::new(0, column), &CellValue::text(name));
            }
            for (row, (region, product, (year, month, day), units, price)) in (1..).zip(SALES) {
                let day = dates.day(year, month, day).unwrap_or(0) as f64;
                sheet.cells.set_value(CellRef::new(row, 0), &CellValue::text(region));
                sheet.cells.set_value(CellRef::new(row, 1), &CellValue::text(product));
                sheet.cells.set_cell(CellRef::new(row, 2), Cell { value: day.into(), style: date, ..Default::default() });
                sheet.cells.set_value(CellRef::new(row, 3), &units.into());
                sheet.cells.set_value(CellRef::new(row, 4), &price.into());
            }
        }
        let mut report = Self { workbook, data, sheet };
        report.create("A3");
        report
    }

    fn create(&mut self, at: &str) {
        let source = PivotSource::Range { sheet: "Data".into(), range: range("A1:E9") };
        assert_eq!(self.workbook.create_pivot(source, self.sheet, cell(at)).as_deref(), Ok(NAME));
    }

    fn change(&mut self, change: impl FnOnce(&mut PivotTable, &PivotCache)) -> &mut Self {
        let result = self.workbook.change_pivot(self.sheet, NAME, false, &environment(), |table, cache| {
            change(table, cache);
            Ok(())
        });
        assert_eq!(result, Ok(()));
        self
    }

    fn table(&self) -> PivotTable {
        self.workbook.pivot(self.sheet, NAME).map(|(table, _)| table.clone()).unwrap_or_else(|| {
            PivotTable::new(
                "",
                &PivotCache {
                    id: 0,
                    source: PivotSource::External,
                    fields: Vec::new(),
                    count: 0,
                    refresh_on_open: false,
                    saves_records: true,
                },
                cell("A1"),
            )
        })
    }

    fn cache(&self) -> PivotCache {
        self.workbook.pivot(self.sheet, NAME).map(|(_, cache)| PivotCache::clone(cache)).expect("the cache")
    }

    /// The cells as they show, with a dot for each step of the indent.
    fn text(&self) -> String {
        let sheet = self.workbook.sheet(self.sheet).expect("the sheet");
        let Some(used) = sheet.cells.used_range() else { return String::new() };
        let mut text = String::new();
        for row in used.start.row..=used.end.row {
            let cells = (used.start.column..=used.end.column).map(|column| {
                let cell = CellRef::new(row, column);
                let indent = self.workbook.styles.get(sheet.cells.style(cell)).alignment.indent;
                ".".repeat(indent.into()) + &self.workbook.shown_text(self.sheet, cell)
            });
            text += cells.collect::<Vec<_>>().join("|").trim_end_matches('|');
            text.push('\n');
        }
        text
    }

    fn value(&self, at: &str) -> String {
        self.workbook.shown_text(self.sheet, cell(at))
    }
}

/// The fields of the source.
const REGION: u32 = 0;
const PRODUCT: u32 = 1;
const DAY: u32 = 2;
const UNITS: u32 = 3;
const PRICE: u32 = 4;

fn on_rows(table: &mut PivotTable, cache: &PivotCache, fields: &[u32]) {
    for field in fields {
        table.add_to_axis(cache, AxisField::Field(*field), true, usize::MAX);
    }
}

fn on_columns(table: &mut PivotTable, cache: &PivotCache, fields: &[u32]) {
    for field in fields {
        table.add_to_axis(cache, AxisField::Field(*field), false, usize::MAX);
    }
}

/// Leaves the margin of a text in the code out.
fn lines(text: &str) -> String {
    let lines: Vec<&str> = text.trim().lines().map(str::trim_start).collect();
    lines.join("\n") + "\n"
}

fn units_by_region() -> Report {
    let mut report = Report::new();
    report.change(|table, cache| {
        on_rows(table, cache, &[REGION, PRODUCT]);
        table.add_value(cache, UNITS, 0);
    });
    report
}

#[test]
fn a_report_has_three_forms() {
    let mut report = units_by_region();
    let compact = "Row Labels|Sum of Units
        East|12
        .Apples|9
        .Pears|3
        North|8
        .Plums|8
        West|24
        .Apples|7
        .Pears|16
        .Plums|1
        Grand Total|44";
    assert_eq!(report.text(), lines(compact));
    report.change(|table, _| table.set_form(false, true));
    let outline = "Region|Product|Sum of Units
        East||12
        |Apples|9
        |Pears|3
        North||8
        |Plums|8
        West||24
        |Apples|7
        |Pears|16
        |Plums|1
        Grand Total||44";
    assert_eq!(report.text(), lines(outline));
    report.change(|table, _| {
        table.set_form(false, false);
        table.fields[REGION as usize].repeats_labels = true;
    });
    let tabular = "Region|Product|Sum of Units
        East|Apples|9
        East|Pears|3
        East Total||12
        North|Plums|8
        North Total||8
        West|Apples|7
        West|Pears|16
        West|Plums|1
        West Total||24
        Grand Total||44";
    assert_eq!(report.text(), lines(tabular));
    report.change(|table, _| {
        let region = &mut table.fields[REGION as usize];
        region.subtotals = Subtotals::Functions(vec![PivotFunction::Average, PivotFunction::Maximum]);
        region.has_blank_rows = true;
        table.set_collapsed(REGION, true);
        region_item(table, "West").is_collapsed = false;
        table.options.has_total_row = false;
    });
    let custom = "Region|Product|Sum of Units
        East||12

        North||8

        West|Apples|7
        West|Pears|16
        West|Plums|1
        West Average||6
        West Max||10";
    assert_eq!(report.text().trim_end(), lines(custom).trim_end());
}

/// Regions are sorted: East, North, West.
fn region_item<'a>(table: &'a mut PivotTable, name: &str) -> &'a mut PivotItem {
    let place = ["East", "North", "West"].iter().position(|known| *known == name).unwrap_or(0);
    &mut table.fields[REGION as usize].items[place]
}

#[test]
fn several_values_are_beside_or_below_each_other() {
    let mut report = Report::new();
    report.change(|table, cache| {
        on_rows(table, cache, &[REGION]);
        on_columns(table, cache, &[PRODUCT]);
        table.add_value(cache, UNITS, 0);
        table.add_value(cache, PRICE, 1);
        table.set_function(cache, 1, PivotFunction::Count);
    });
    let beside = "|Column Labels
        |Apples||Pears||Plums||Total Sum of Units|Total Count of Price
        Row Labels|Sum of Units|Count of Price|Sum of Units|Count of Price|Sum of Units|Count of Price
        East|9|2|3|1|||12|3
        North|||||8|1|8|1
        West|7|1|16|2|1|1|24|4
        Grand Total|16|3|19|3|9|2|44|8";
    assert_eq!(report.text(), lines(beside));
    report.change(|table, cache| table.add_to_axis(cache, AxisField::Values, true, 1));
    let below = "|Column Labels
        Row Labels|Apples|Pears|Plums|Grand Total
        East
        .Sum of Units|9|3||12
        .Count of Price|2|1||3
        North
        .Sum of Units|||8|8
        .Count of Price|||1|1
        West
        .Sum of Units|7|16|1|24
        .Count of Price|1|2|1|4
        Total Sum of Units|16|19|9|44
        Total Count of Price|3|3|2|8";
    assert_eq!(report.text(), lines(below));
    // With one value left it needs no place of its own.
    report.change(|table, _| table.remove_value(1));
    assert!(!report.table().rows.contains(&AxisField::Values));
    assert_eq!(report.value("A3"), "Sum of Units");
}

#[test]
fn filters_take_records_away() {
    let mut report = units_by_region();
    report.change(|table, cache| table.add_to_pages(cache, REGION, 0));
    let all = "Region|(All)

        Row Labels|Sum of Units
        Apples|16
        Pears|19
        Plums|9
        Grand Total|44";
    assert_eq!(report.text(), lines(all));
    assert_eq!(report.table().whole_range(), range("A1:B7"));
    report.change(|table, _| table.pages[0].item = Some(0));
    assert_eq!((report.value("B1"), report.value("B6")), ("East".into(), "12".into()));
    report.change(|table, _| {
        table.pages[0].item = None;
        table.fields[REGION as usize].has_several_items = true;
        region_item(table, "West").is_hidden = true;
    });
    assert_eq!((report.value("B1"), report.value("B7")), ("(Multiple Items)".into(), "20".into()));
    // An item that is chosen stays when the field goes to an axis.
    report.change(|table, cache| {
        table.pages[0].item = Some(1);
        table.add_to_axis(cache, AxisField::Field(REGION), true, 0);
    });
    assert_eq!(report.text().trim_start(), lines("Row Labels|Sum of Units\nNorth|8\n.Plums|8\nGrand Total|8"));

    let filtered = |condition: PivotCondition| {
        let mut report = units_by_region();
        report.change(|table, _| {
            table.remove_from_axis(REGION);
            table.set_filter(PRODUCT, Some(condition));
        });
        report.text().lines().skip(1).map(str::to_owned).collect::<Vec<_>>().join(" ")
    };
    let label = |operator, text: &str| PivotCondition::Label { operator, text: text.into(), other: "".into() };
    assert_eq!(filtered(label(ComparisonOperator::Equal, "p*")), "Pears|19 Plums|9 Grand Total|28");
    assert_eq!(filtered(label(ComparisonOperator::NotEqual, "*l*")), "Pears|19 Grand Total|19");
    assert_eq!(filtered(label(ComparisonOperator::GreaterThan, "pears")), "Plums|9 Grand Total|9");
    let top = |count, unit, is_bottom| PivotCondition::Top { value: 0, count, unit, is_bottom };
    assert_eq!(filtered(top(2.0, TopUnit::Items, false)), "Apples|16 Pears|19 Grand Total|35");
    assert_eq!(filtered(top(1.0, TopUnit::Items, true)), "Plums|9 Grand Total|9");
    assert_eq!(filtered(top(20.0, TopUnit::Sum, false)), "Apples|16 Pears|19 Grand Total|35");
    assert_eq!(filtered(top(40.0, TopUnit::Percent, false)), "Pears|19 Grand Total|19");
    let value = |operator, number, other| PivotCondition::Value { value: 0, operator, number, other };
    assert_eq!(filtered(value(ComparisonOperator::Between, 9.0, 16.0)), "Apples|16 Plums|9 Grand Total|25");

    let mut report = Report::new();
    report.change(|table, cache| {
        on_rows(table, cache, &[DAY]);
        table.add_value(cache, UNITS, 0);
        table.set_filter(DAY, Some(PivotCondition::Period("Q4".into())));
    });
    assert_eq!(report.text(), lines("Row Labels|Sum of Units\n11/3/2025|10\n11/20/2025|5\n12/1/2025|7\nGrand Total|22"));
}

#[test]
fn values_show_beside_others() {
    let shown = |show_as: ShowAs, base: (u32, BaseItem)| {
        let mut report = Report::new();
        report.change(|table, cache| {
            on_rows(table, cache, &[REGION]);
            on_columns(table, cache, &[PRODUCT]);
            table.add_value(cache, UNITS, 0);
            table.set_show_as(0, show_as, base);
        });
        report.text().lines().skip(2).map(|line| line.split_once('|').map_or("", |(_, rest)| rest)).collect::<Vec<_>>().join(" ")
    };
    let first = (REGION, BaseItem::Item(0));
    for (show_as, base, expected) in [
        (
            ShowAs::PercentOfTotal,
            first,
            "20.45%|6.82%|0.00%|27.27% 0.00%|0.00%|18.18%|18.18% 15.91%|36.36%|2.27%|54.55% 36.36%|43.18%|20.45%|100.00%",
        ),
        (
            ShowAs::PercentOfRow,
            first,
            "75.00%|25.00%|0.00%|100.00% 0.00%|0.00%|100.00%|100.00% 29.17%|66.67%|4.17%|100.00% 36.36%|43.18%|20.45%|100.00%",
        ),
        (ShowAs::Difference, first, " -9|-3|8|-4 -2|13|1|12 "),
        (ShowAs::Difference, (PRODUCT, BaseItem::Previous), "|-6|-3 ||8 |9|-15 |3|-10"),
        (ShowAs::PercentDifference, first, " -100.00%|-100.00%|#NULL!|-33.33% -22.22%|433.33%|#NULL!|100.00% "),
        (ShowAs::RunningTotal, first, "9|3|0|12 9|3|8|20 16|19|9|44 "),
        (ShowAs::RankDescending, first, "1|2||2 ||1|3 2|1|2|1 "),
    ] {
        assert_eq!(shown(show_as, base), expected, "{show_as:?}");
    }
}

#[test]
fn dates_and_numbers_are_grouped() {
    let mut report = Report::new();
    report.change(|table, cache| {
        on_rows(table, cache, &[DAY]);
        table.add_value(cache, UNITS, 0);
    });
    let (sheet, environment) = (report.sheet, environment());
    let units = [DateUnit::Months, DateUnit::Years];
    assert_eq!(report.workbook.group_pivot_dates(sheet, NAME, DAY, (&units, 1.0), (None, None), &environment), Ok(()));
    let months = "Row Labels|Sum of Units
        2025
        .Nov|15
        .Dec|7
        2026
        .Jan|11
        .Feb|11
        Grand Total|44";
    assert_eq!(report.text(), lines(months));
    assert_eq!(report.table().rows, [AxisField::Field(5), AxisField::Field(DAY)]);
    // The groups follow records that are new.
    let (data, day) = (report.data, report.workbook.dates.day(2027, 3, 1).unwrap_or(0) as f64);
    if let Some(data) = report.workbook.sheet_mut(data) {
        data.cells.set_value(cell("C2"), &day.into());
    }
    assert_eq!(report.workbook.refresh_pivot(sheet, NAME, false, &environment), Ok(()));
    assert_eq!((report.value("A10"), report.value("A11"), report.value("B11")), ("2027".into(), "Mar".into(), "10".into()));
    assert_eq!(report.workbook.ungroup_pivot_field(sheet, NAME, 5, &environment), Ok(()));
    assert_eq!((report.cache().fields.len(), report.value("A4")), (5, "11/20/2025".into()));

    report.change(|table, cache| {
        table.remove_from_axis(DAY);
        on_rows(table, cache, &[PRICE]);
    });
    let limits = (Some(0.0), Some(40.0));
    assert_eq!(report.workbook.group_pivot_numbers(sheet, NAME, PRICE, limits, 10.0, &environment), Ok(()));
    assert_eq!(report.text(), lines("Row Labels|Sum of Units\n0-9|4\n10-19|15\n20-29|17\n30-40|8\nGrand Total|44"));
    let error = report.workbook.group_pivot_numbers(sheet, NAME, PRODUCT, limits, 10.0, &environment);
    assert_eq!(error, Err(EditError::Invalid("Cannot group that selection.")));
}

#[test]
fn items_are_grouped() {
    let mut report = units_by_region();
    let (sheet, environment) = (report.sheet, environment());
    report.change(|table, _| table.remove_from_axis(REGION));
    assert_eq!(report.workbook.group_pivot_items(sheet, NAME, PRODUCT, &[0, 1], &environment), Ok(()));
    let grouped = "Row Labels|Sum of Units
        Group1
        .Apples|16
        .Pears|19
        Plums
        .Plums|9
        Grand Total|44";
    assert_eq!(report.text(), lines(grouped));
    assert_eq!(&*report.cache().fields[5].name, "Product2");
    // The group has a name of its own, and is one again after the items are read anew.
    assert_eq!(report.workbook.enter(sheet, &[range("A4")], cell("A4"), Entry { text: "Apples and pears", now: 0.0 }), Ok(()));
    assert_eq!(report.workbook.refresh_pivot(sheet, NAME, false, &environment), Ok(()));
    assert_eq!(report.value("A4"), "Apples and pears");
    assert_eq!(report.workbook.ungroup_pivot_field(sheet, NAME, 5, &environment), Ok(()));
    assert_eq!(report.text(), lines("Row Labels|Sum of Units\nApples|16\nPears|19\nPlums|9\nGrand Total|44"));
}

#[test]
fn a_calculated_field_works_with_sums() {
    let mut report = units_by_region();
    let (sheet, environment) = (report.sheet, environment());
    report.change(|table, _| table.remove_from_axis(REGION));
    let workbook = &mut report.workbook;
    assert_eq!(workbook.add_calculated_field(sheet, NAME, ("Ratio", "=Price/Units"), false, &environment), Ok(()));
    let ratio = "Row Labels|Sum of Units|Sum of Ratio
        Apples|16|3
        Pears|19|2
        Plums|9|5
        Grand Total|44|2.977272727";
    assert_eq!(report.text(), lines(ratio));
    let workbook = &mut report.workbook;
    assert!(workbook.add_calculated_field(sheet, NAME, ("Other", "=Price/Nothing"), false, &environment).is_err());
    assert!(workbook.add_calculated_field(sheet, NAME, ("Units", "=Price"), false, &environment).is_err());
    assert_eq!(workbook.remove_calculated_field(sheet, NAME, 5, &environment), Ok(()));
    assert_eq!(report.value("C3"), "");
}

#[test]
fn a_refresh_keeps_what_was_chosen() {
    let mut report = units_by_region();
    let (sheet, data, environment) = (report.sheet, report.data, environment());
    report.change(|table, _| {
        region_item(table, "East").is_hidden = true;
        region_item(table, "West").caption = Some("Far west".into());
    });
    let bold = StyleChange { bold: Some(true), ..Default::default() };
    // The pears of the west, which move to another row.
    assert_eq!(report.value("B8"), "16");
    assert_eq!(report.workbook.format_cells(sheet, &[range("B8")], &bold), Ok(()));
    if let Some(data) = report.workbook.sheet_mut(data) {
        data.cells.set_value(cell("A6"), &CellValue::text("South"));
        data.cells.set_value(cell("D9"), &100.0.into());
        data.cells.set_value(cell("B7"), &CellValue::text("Apples"));
    }
    assert_eq!(report.workbook.refresh_pivot(sheet, NAME, false, &environment), Ok(()));
    let after = "Row Labels|Sum of Units
        Far west|118
        .Apples|8
        .Pears|110
        Grand Total|118";
    assert_eq!(report.text(), lines(after));
    let is_bold = |at: &str| {
        let sheet = report.workbook.sheet(sheet).expect("the sheet");
        report.workbook.styles.get(sheet.cells.style(cell(at))).font.bold
    };
    assert_eq!([is_bold("B5"), is_bold("B6"), is_bold("B7"), is_bold("B8")], [false, true, false, false]);
    // The new region is hidden, as items that are not chosen are.
    let (table, cache) = (report.table(), report.cache());
    let south = table.fields[REGION as usize]
        .items
        .iter()
        .find(|item| cache.fields[REGION as usize].values[item.value as usize] == PivotValue::Text("South".into()));
    assert_eq!(south.map(|item| item.is_hidden), Some(true));
}

#[test]
fn cells_of_a_report_change_with_it_alone() {
    let mut report = units_by_region();
    let sheet = report.sheet;
    let workbook = &mut report.workbook;
    let type_into =
        |workbook: &mut Workbook, at: &str, text: &str| workbook.enter(sheet, &[range(at)], cell(at), Entry { text, now: 0.0 });
    assert_eq!(type_into(workbook, "B5", "1"), Err(EditError::PivotTable));
    assert_eq!(type_into(workbook, "A4", "=1"), Err(EditError::PivotTable));
    assert_eq!(type_into(workbook, "B3", "Pieces"), Ok(()));
    assert!(type_into(workbook, "B3", "Units").is_err());
    assert_eq!(type_into(workbook, "A4", "The east"), Ok(()));
    assert_eq!(type_into(workbook, "A13", "All"), Ok(()));
    assert_eq!(type_into(workbook, "A3", "Region and product"), Ok(()));
    assert_eq!(workbook.clear(sheet, &[range("B5")], crate::edit::Clear::ALL), Err(EditError::PivotTable));
    let rows = |workbook: &mut Workbook, at: &str| workbook.insert_cells(sheet, range(at), crate::edit::Shift::Rows);
    assert!(rows(workbook, "6:6").is_err());
    assert_eq!(rows(workbook, "1:2"), Ok(()));
    let after = "Region and product|Pieces
        The east|12
        .Apples|9
        .Pears|3";
    assert!(report.text().starts_with(lines(after).trim_end()), "{}", report.text());
    assert_eq!(report.table().range, range("A5:B15"));

    // Other cells are in the way only once the table needs them.
    let workbook = &mut report.workbook;
    assert_eq!(type_into(workbook, "C7", "a note"), Ok(()));
    let columns = |table: &mut PivotTable, cache: &PivotCache| {
        on_columns(table, cache, &[PRODUCT]);
        Ok(())
    };
    assert_eq!(workbook.change_pivot(sheet, NAME, false, &environment(), columns), Err(EditError::Occupied));
    assert_eq!(workbook.change_pivot(sheet, NAME, true, &environment(), columns), Ok(()));
    assert_eq!(workbook.move_pivot(sheet, NAME, (sheet, cell("D2")), false, &environment()), Ok(()));
    assert_eq!(
        (report.table().range.start, report.value("A5"), report.value("D2")),
        (cell("D2"), String::new(), "Pieces".into())
    );
    let (data, workbook) = (report.data, &mut report.workbook);
    assert_eq!(workbook.move_pivot(sheet, NAME, (data, cell("B3")), false, &environment()), Err(EditError::Occupied));
    assert_eq!(workbook.move_pivot(sheet, NAME, (data, cell("H1")), false, &environment()), Ok(()));
    assert_eq!(workbook.remove_pivot(data, NAME), Ok(()));
    assert_eq!(workbook.shown_text(data, cell("H1")), "");
}

#[test]
fn a_value_shows_its_records() {
    let mut report = units_by_region();
    // The pears of the west.
    let result = report.workbook.show_pivot_records(report.sheet, cell("B11"), &environment());
    let sheet = result.expect("a worksheet");
    let shown: Vec<String> = (0..4).map(|row| report.workbook.shown_text(sheet, CellRef::new(row, 3))).collect();
    assert_eq!(shown, ["Units", "10", "6", ""]);
    assert_eq!(report.workbook.sheet(sheet).map(|sheet| sheet.tables.len()), Some(1));
    assert!(report.workbook.show_pivot_records(report.sheet, cell("A4"), &environment()).is_err());
}

#[test]
fn parts_and_buttons_of_cells() {
    let mut report = units_by_region();
    report.change(|table, cache| table.add_to_pages(cache, DAY, 0));
    let table = report.table();
    assert_eq!(table.part_at(cell("B1")), Some(PivotPart::PageItem(0)));
    assert_eq!(table.part_at(cell("A2")), None);
    assert_eq!(table.button_at(cell("A3")), Some(PivotButton::Filter { is_rows: true, depth: 0 }));
    assert_eq!(table.button_at(cell("B3")), None);
    assert_eq!(table.button_at(cell("A4")), Some(PivotButton::Expand { is_rows: true, line: 0, depth: 0, is_collapsed: false }));
    assert_eq!(table.part_at(cell("A5")), Some(PivotPart::RowLabel { line: 1, depth: 1 }));
    assert_eq!(table.button_at(cell("A5")), None);
    assert_eq!(table.part_at(cell("B13")), Some(PivotPart::Value { row: 9, column: 0 }));
}

#[test]
fn every_style_formats_the_parts_of_a_report() {
    for family in ["Light", "Medium", "Dark"] {
        for number in 1..=28 {
            let style = built_in_pivot_style(&format!("PivotStyle{family}{number}"));
            assert!(style.is_some_and(|style| style.elements.len() > 6), "{family} {number}");
        }
        assert!(built_in_pivot_style(&format!("PivotStyle{family}29")).is_none());
    }
    let mut report = units_by_region();
    report.change(|table, cache| table.add_to_pages(cache, DAY, 0));
    let look = |report: &Report, at: &str| {
        let sheet = report.workbook.sheet(report.sheet).expect("the sheet");
        report.workbook.table_looks(sheet, range("A1:C20")).at(cell(at))
    };
    let has = |look: StyleChange| (look.bold.is_some(), look.fill.is_some(), look.top.is_some(), look.bottom.is_some());
    // The filter, the header, a region, a product and the grand total.
    assert_eq!(has(look(&report, "B1")), (false, false, false, false));
    assert_eq!(has(look(&report, "B3")), (true, true, false, true));
    assert_eq!(has(look(&report, "A4")), (true, false, false, false));
    assert_eq!(has(look(&report, "A5")), (false, false, false, false));
    assert_eq!(has(look(&report, "B13")), (true, true, true, false));
    report.change(|table, _| {
        table.set_form(false, false);
        table.style.row_stripes = true;
    });
    assert_eq!(has(look(&report, "A4")), (true, true, false, false));
    assert_eq!(has(look(&report, "B4")), (false, true, false, false));
    assert_eq!(has(look(&report, "B5")), (false, false, false, false));
}

#[test]
fn a_formula_reads_what_a_report_shows() {
    let mut report = Report::new();
    report.change(|table, cache| {
        table.add_to_axis(cache, AxisField::Field(REGION), true, 0);
        table.add_to_axis(cache, AxisField::Field(PRODUCT), true, 1);
        table.add_to_axis(cache, AxisField::Field(DAY), false, 0);
        table.add_value(cache, UNITS, 0);
        table.add_value(cache, PRICE, 1);
    });
    let (sheet, environment) = (report.sheet, environment());
    let units = [DateUnit::Months, DateUnit::Years];
    assert_eq!(report.workbook.group_pivot_dates(sheet, NAME, DAY, (&units, 1.0), (None, None), &environment), Ok(()));
    let mut document = Document::new(report.workbook.clone(), environment.clone());
    let ask = |document: &mut Document, arguments: &str| {
        let formula = format!("=GETPIVOTDATA({arguments})");
        document
            .edit("Type", |workbook| workbook.enter(sheet, &[range("Z1")], cell("Z1"), Entry { text: &formula, now: 0.0 }))
            .unwrap();
        document.workbook().shown_text(sheet, cell("Z1"))
    };
    assert_eq!(ask(&mut document, r#""Sum of Units",$A$3"#), "44");
    assert_eq!(ask(&mut document, r#""Price",$A$3,"Region","West""#), "58");
    assert_eq!(ask(&mut document, r#""Units",A3,"product","PEARS","Region","west","Years",2025,"Day",11"#), "10");
    assert_eq!(ask(&mut document, r#""Units",A3,"Region","East","Day",1,"Years",2026"#), "3");
    assert_eq!(ask(&mut document, r#""Units",A3,"Region","East","Day","Jan","Years",2026"#), "3");
    // The table shows no sums of products alone, and nothing of what it has not.
    for arguments in [
        r#""Units",A3,"Product","Pears""#,
        r#""Units",A3,"Years",2025"#,
        r#""Units",A3,"Region","South""#,
        r#""Tax",A3"#,
        r#""Units",Y1"#,
    ] {
        assert_eq!(ask(&mut document, arguments), "#REF!", "{arguments}");
    }

    // Each cell with a result has a query that finds it again.
    let (table, cache) = document.workbook().pivot(sheet, NAME).unwrap();
    let dates = document.workbook().dates;
    let mut count = 0;
    for cell in table.range.cells() {
        if let Some((value, items)) = table.query_of(cache, cell, dates) {
            assert_eq!(table.query(cache, &value, &items, dates), Some(cell), "{value} {items:?}");
            let formula = table.formula_of(cache, cell, dates, None).unwrap().to_string();
            assert!(crate::formula::parse_formula(&format!("={formula}")).is_ok(), "{formula}");
            count += 1;
        }
    }
    assert!(count > 40, "{count}");

    // What is typed again after a change is up to date, without a change of its own.
    ask(&mut document, r#""Units",A3,"Region","North""#);
    document
        .edit("Hide", |workbook| {
            workbook.change_pivot(sheet, NAME, false, &environment, |table, cache| {
                table.remove_from_axis(PRODUCT);
                table.add_to_axis(cache, AxisField::Field(PRODUCT), false, 0);
                Ok(())
            })
        })
        .unwrap();
    assert_eq!(document.workbook().shown_text(sheet, cell("Z1")), "8");
}

#[test]
fn cells_know_what_they_are_about() {
    let mut report = Report::new();
    report.change(|table, cache| {
        table.add_to_axis(cache, AxisField::Field(REGION), true, 0);
        table.add_to_axis(cache, AxisField::Field(PRODUCT), true, 1);
        table.add_to_pages(cache, DAY, 0);
        table.add_value(cache, UNITS, 0);
        table.add_value(cache, PRICE, 1);
    });
    let (table, _) = report.workbook.pivot(report.sheet, NAME).unwrap();
    let at = |text: &str| table.target_at(cell(text));
    let field = |field, item| Some(PivotTarget::Field { field, item });
    assert_eq!(at("A1"), field(DAY, None));
    assert_eq!(at("A3"), field(REGION, None));
    assert_eq!(at("A4"), field(REGION, Some(0)));
    assert_eq!(at("A5"), field(PRODUCT, Some(0)));
    assert_eq!((at("B3"), at("C3"), at("B7"), at("C8")), {
        let value = |value| Some(PivotTarget::Value(value));
        (value(0), value(1), value(0), value(1))
    });
    assert_eq!(at("D3"), None);
}

#[test]
fn another_order_is_an_order_of_the_items() {
    let mut report = Report::new();
    report.change(|table, cache| {
        table.add_to_axis(cache, AxisField::Field(REGION), true, 0);
        table.add_value(cache, UNITS, 0);
        table.add_value(cache, PRICE, 1);
    });
    let regions = |report: &Report| -> Vec<String> {
        let table = report.table();
        let labels = (table.range.start.row + table.header_rows..table.range.end.row).map(|row| CellRef::new(row, 0));
        labels.map(|cell| report.workbook.shown_text(report.sheet, cell)).collect()
    };
    let before = regions(&report);
    report.change(|table, _| table.fields[REGION as usize].sort = PivotSort::Descending);
    assert_eq!(regions(&report), before.iter().rev().cloned().collect::<Vec<_>>());
    report.change(|table, _| table.fields[REGION as usize].sort = PivotSort::Ascending);
    assert_eq!(regions(&report), before);

    // What a field is sorted by goes with its value.
    report.change(|table, _| {
        let field = &mut table.fields[REGION as usize];
        (field.sort, field.sort_by) = (PivotSort::Descending, Some(1));
    });
    let by_price = regions(&report);
    report.change(|table, _| table.move_value(1, 0));
    assert_eq!(report.table().fields[REGION as usize].sort_by, Some(0));
    assert_eq!(regions(&report), by_price);
}

#[test]
fn slicers_filter_the_tables_they_are_connected_to() {
    use crate::drawing::{Anchor, DrawingContent};
    use crate::edit::SlicerTarget;
    use crate::slicer::CrossFilter;
    let mut report = units_by_region();
    let (sheet, environment) = (report.sheet, environment());
    let anchor = Anchor::Absolute { x: 0, y: 0, width: 1_828_800, height: 2_524_125 };
    let slicer = |workbook: &mut Workbook, field: u32| {
        workbook.insert_slicer(sheet, &SlicerTarget::Pivot { sheet, name: NAME.into(), field }, anchor).unwrap()
    };
    let items = |workbook: &Workbook, cache: &str| {
        let cache = workbook.slicer_cache(cache).unwrap();
        let text = |item: &crate::slicer::SlicerItem| {
            format!("{}{}{}", if item.is_selected { "*" } else { "" }, item.text, if item.has_data { "" } else { "-" })
        };
        workbook.slicer_items(cache, &environment).iter().map(text).collect::<Vec<_>>().join(" ")
    };
    let workbook = &mut report.workbook;
    slicer(workbook, REGION);
    slicer(workbook, PRODUCT);
    assert_eq!(items(workbook, "Slicer_Region"), "*East *North *West");
    assert_eq!(workbook.slice("Slicer_Region", &[1], false, &environment), Ok(()));
    // Items that the other slicer leaves nothing of are behind.
    assert_eq!(items(workbook, "Slicer_Product"), "*Plums *Apples- *Pears-");
    let change =
        |workbook: &mut Workbook, cross| workbook.change_slicer_cache("slicer_product", |cache| cache.cross_filter = cross);
    assert_eq!(change(workbook, CrossFilter::InPlace), Ok(()));
    assert_eq!(items(workbook, "Slicer_Product"), "*Apples- *Pears- *Plums");
    assert_eq!(workbook.slice("Slicer_Region", &[1, 2], false, &environment), Ok(()));
    assert_eq!(workbook.slice("Slicer_Product", &[0], false, &environment), Ok(()));
    assert_eq!(report.text(), lines("Row Labels|Sum of Units\nWest|7\n.Apples|7\nGrand Total|7"));

    // A field that is on no axis is filtered as well, as long as it has a slicer.
    report.change(|table, _| {
        table.remove_from_axis(PRODUCT);
        table.remove_from_axis(REGION);
    });
    assert_eq!(report.value("A4"), "7");
    let workbook = &mut report.workbook;
    // Another table of the same records is connected, and gets the filter.
    let other = workbook.pivot(sheet, NAME).unwrap().1.source.clone();
    let second = workbook.create_pivot(other, sheet, cell("K3")).unwrap();
    let cache = workbook.pivot(sheet, NAME).unwrap().0.cache;
    let sum = |table: &mut PivotTable, records: &PivotCache| {
        table.add_value(records, UNITS, 0);
        Ok(())
    };
    assert_eq!(workbook.change_pivot(sheet, &second, false, &environment, sum), Ok(()));
    assert_eq!((workbook.pivot(sheet, &second).unwrap().0.cache, workbook.sliceable_pivots("Slicer_Region").len()), (cache, 2));
    let both = [(sheet, NAME.into()), (sheet, second.clone())];
    assert_eq!(workbook.connect_slicer("Slicer_Region", &both, false, &environment), Ok(()));
    assert_eq!(workbook.shown_text(sheet, cell("K4")), "32");
    assert_eq!(workbook.connect_slicer("Slicer_Region", &both[..1], false, &environment), Ok(()));
    assert_eq!(workbook.shown_text(sheet, cell("K4")), "44");

    // Without its slicer a filter is gone with the next change, and a new one has a free name.
    let drawings = workbook.sheet(sheet).unwrap().drawings.clone();
    let names: Vec<&str> = drawings.iter().map(|drawing| &*drawing.name).collect();
    assert_eq!(names, ["Region", "Product"]);
    assert!(matches!(&drawings[0].content, DrawingContent::Slicer(slicer) if &*slicer.caption == "Region"));
    let again = slicer(workbook, REGION);
    assert_eq!(&*workbook.sheet(sheet).unwrap().drawings[2].name, "Region 1");
    assert_eq!((workbook.slicer_caches.len(), workbook.remove_drawings(sheet, &[drawings[0].id, again])), (2, Ok(())));
    workbook.tidy_slicers();
    assert!(workbook.slicer_cache("Slicer_Region").is_none());
    assert_eq!(workbook.pivot(sheet, NAME).unwrap().0.slicers.len(), 1);
    assert_eq!(workbook.remove_pivot(sheet, NAME), Ok(()));
    assert_eq!(workbook.remove_pivot(sheet, &second), Ok(()));
    workbook.tidy_slicers();
    assert!(workbook.slicer_caches.is_empty() && workbook.sheet(sheet).unwrap().drawings.is_empty());
}
