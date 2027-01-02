//! Questions about pivot tables.

use super::super::pivots::{show_when, ActivePivot, FUNCTIONS, WAYS};
use super::super::SpreadsheetEditor;
use super::format::{number, parent_row};
use super::Question;
use crate::forms::{index_of, is_on, text_of, value_of, Form, Number, Radio};
use crate::session::SpreadsheetSession;
use ferroui_base::Ref;
use ferroui_controls::TextBox;
use ferroui_openxml_charts::{ChartKind, Stacking};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::edit::{rename_field, rename_value, Result};
use ferroui_spreadsheet_core::pivot::{
    BaseItem, DateUnit, GroupKind, PivotSort, PivotSource, PivotTable, PivotValue, ShowAs, Subtotals,
};
use ferroui_spreadsheet_core::{CellValue, EditError, SheetId};
use std::sync::Arc;

const UNITS: [(&str, DateUnit); 7] = [
    ("Seconds", DateUnit::Seconds),
    ("Minutes", DateUnit::Minutes),
    ("Hours", DateUnit::Hours),
    ("Days", DateUnit::Days),
    ("Months", DateUnit::Months),
    ("Quarters", DateUnit::Quarters),
    ("Years", DateUnit::Years),
];

const NO_SOURCE: &str = "The reference is not valid. Choose cells with the names of the fields in the first row, or a table.";

/// The source that a text names: a table, a defined name or cells.
fn source_named(session: &SpreadsheetSession, text: &str) -> Option<PivotSource> {
    let text = text.trim().trim_start_matches('=').trim();
    session.read_workbook(|workbook| {
        if let Some((_, table)) = workbook.table_named(text) {
            return Some(PivotSource::Name(table.name.clone()));
        }
        if workbook.name_at(text, None).is_some() {
            return Some(PivotSource::Name(text.into()));
        }
        let (sheet, range) = session.range_named(text)?;
        Some(PivotSource::Range { sheet: workbook.sheet(sheet)?.name.clone(), range })
    })
}

fn source_text(session: &SpreadsheetSession, source: &PivotSource) -> String {
    match source {
        PivotSource::Name(name) => name.to_string(),
        PivotSource::Range { sheet, range } => {
            let id = session.read_workbook(|workbook| workbook.sheet_named(sheet).map(|sheet| sheet.id));
            id.map(|id| session.text_of_range(id, *range)).unwrap_or_default()
        }
        PivotSource::External => String::new(),
    }
}

/// Where a new or a moved table goes: a new worksheet or a cell.
struct Place {
    choice: Radio,
    cell: Ref<TextBox>,
}

impl Place {
    fn new(form: &Form, text: &str, at: &str) -> Self {
        form.note(text);
        let choice = form.radio(&["New worksheet", "Existing worksheet"], usize::from(!at.is_empty()));
        let cell = form.full_range("Location", at);
        let row = parent_row(&cell);
        row.set_is_enabled(!at.is_empty());
        let weak = row.downgrade();
        choice.changed(move |index| {
            if let Some(row) = weak.upgrade() {
                row.set_is_enabled(index == 1);
            }
        });
        Self { choice, cell }
    }

    /// `None` for a new worksheet, and an error where no cell is named.
    fn read(&self, session: &SpreadsheetSession) -> Result<Option<(SheetId, CellRef)>> {
        if self.choice.index() == 0 {
            return Ok(None);
        }
        let place = session.range_named(&text_of(&self.cell));
        let (sheet, range) = place.ok_or(EditError::Invalid("The location is not valid."))?;
        Ok(Some((sheet, range.start)))
    }
}

impl SpreadsheetEditor {
    /// Asks for the source and the place of a new pivot table, and makes a chart of it, too.
    pub fn show_insert_pivot(&self, with_chart: bool) -> bool {
        let Some(session) = self.session().filter(|_| !self.is_read_only()) else {
            return false;
        };
        let sheet = session.active_sheet();
        let active = session.active_cell();
        let table = session.read_sheet(|_, sheet| sheet.table_at(active).map(|table| table.name.to_string())).flatten();
        let range = || self.list_range().filter(|range| range.row_count() > 1).map(|range| session.text_of_range(sheet, range));
        let text = table.or_else(range).unwrap_or_default();
        let form = self.picking_form();
        form.note("Choose the data that you want to analyze");
        let input = form.full_range("Table/Range", &text);
        let what = if with_chart { "PivotChart" } else { "PivotTable" };
        let place = Place::new(&form, &format!("Choose where you want the {what} to be placed"), "");
        let first = input.clone();
        let title = if with_chart { "Create PivotChart" } else { "PivotTable from Table or Range" };
        self.ask(Question::new(title, form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let Some(source) = source_named(&session, &text_of(&input)) else {
                this.tell("PivotTable from Table or Range", NO_SOURCE);
                return false;
            };
            let at = match place.read(&session) {
                Ok(at) => at,
                Err(error) => {
                    session.report(&error);
                    return false;
                }
            };
            let mut made = None;
            let done = session.try_edit("Insert PivotTable", None, |workbook| {
                workbook.check_pivot_source(&source)?;
                let (sheet, cell) = match at {
                    Some(at) => at,
                    None => {
                        workbook.check_sheets_change()?;
                        let position = workbook.active().and_then(|sheet| workbook.sheet_position(sheet.id)).unwrap_or(0);
                        let name = workbook.free_sheet_name("Sheet");
                        // The filters have room above.
                        (workbook.insert_sheet(position, name)?, CellRef::new(2, 0))
                    }
                };
                workbook.create_pivot(source.clone(), sheet, cell)?;
                workbook.active_sheet = sheet;
                made = Some((sheet, cell));
                Ok(())
            });
            match (done, made) {
                (Ok(()), Some((sheet, cell))) => {
                    this.keep_selection();
                    session.activate(sheet);
                    session.select(&[RangeRef::cell(cell)], cell);
                    if with_chart {
                        this.insert_pivot_chart(ChartKind::Column(Stacking::None));
                    }
                    true
                }
                (Err(error), _) => {
                    session.report(&error);
                    false
                }
                _ => false,
            }
        }))
    }

    /// Asks for other records for the pivot table.
    pub(in crate::editor) fn show_pivot_source(&self) -> bool {
        let Some((session, pivot)) = self.session().zip(self.active_pivot()) else { return false };
        let form = self.picking_form();
        form.note("Choose the data that you want to analyze");
        let input = form.full_range("Table/Range", &source_text(&session, &pivot.cache.source));
        let first = input.clone();
        let (sheet, name) = (pivot.sheet, pivot.table().name.clone());
        self.ask(Question::new("Change PivotTable Data Source", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let Some(source) = source_named(&session, &text_of(&input)) else {
                this.tell("Change PivotTable Data Source", NO_SOURCE);
                return false;
            };
            if let Err(error) = session.read_workbook(|workbook| workbook.check_pivot_source(&source)) {
                session.report(&error);
                return false;
            }
            let (name, environment) = (name.clone(), session.environment());
            this.edit_covering("Change Data Source", move |workbook, covers| {
                workbook.set_pivot_source(sheet, &name, source.clone(), covers, &environment)
            });
            true
        }))
    }

    /// Asks where the pivot table goes.
    pub(in crate::editor) fn show_move_pivot(&self) -> bool {
        let Some((session, pivot)) = self.session().zip(self.active_pivot()) else { return false };
        let form = self.picking_form();
        let at = session.text_of_range(pivot.sheet, RangeRef::cell(pivot.table().range.start));
        let place = Place::new(&form, "Choose where you want the PivotTable to be placed", &at);
        let first = place.cell.clone();
        let (sheet, name) = (pivot.sheet, pivot.table().name.clone());
        self.ask(Question::new("Move PivotTable", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let at = match place.read(&session) {
                Ok(at) => at,
                Err(error) => {
                    session.report(&error);
                    return false;
                }
            };
            this.keep_selection();
            let (name, environment) = (name.clone(), session.environment());
            this.edit_covering("Move PivotTable", move |workbook, covers| {
                let (target, cell) = match at {
                    Some(at) => at,
                    None => {
                        workbook.check_sheets_change()?;
                        let position = workbook.sheet_position(sheet).unwrap_or(0);
                        let name = workbook.free_sheet_name("Sheet");
                        (workbook.insert_sheet(position, name)?, CellRef::new(2, 0))
                    }
                };
                workbook.move_pivot(sheet, &name, (target, cell), covers, &environment)?;
                workbook.active_sheet = target;
                if let Some(table) = workbook.pivot(target, &name).map(|(table, _)| table.range.start) {
                    if let Some(sheet) = workbook.sheet_mut(target) {
                        sheet.view.active_cell = table;
                        sheet.view.selection = vec![RangeRef::cell(table)];
                    }
                }
                Ok(())
            });
            true
        }))
    }

    /// The settings of a field on an axis or above the table.
    pub(in crate::editor) fn show_field_settings(&self, field: u32) -> bool {
        let Some(pivot) = self.active_pivot() else { return false };
        let table = pivot.table();
        let known = table.fields[field as usize].clone();
        let form = Form::new();
        form.note(&format!("Source Name: {}", pivot.cache.fields[field as usize].name));
        let name = form.text("Custom Name", table.field_name(&pivot.cache, field));
        let (filters, layout) = (form.part(), form.part());
        filters.heading("Subtotals");
        let index = match &known.subtotals {
            Subtotals::Automatic => 0,
            Subtotals::None => 1,
            Subtotals::Functions(_) => 2,
        };
        let kind = filters.radio(&["Automatic", "None", "Custom"], index);
        let chosen = match &known.subtotals {
            Subtotals::Functions(functions) => functions.clone(),
            _ => Vec::new(),
        };
        filters.note("Select one or more functions:");
        let names: Vec<&str> = FUNCTIONS.iter().map(|(name, _)| *name).collect();
        let functions = filters.checks(&names, |index| chosen.contains(&FUNCTIONS[index].1), 130.0);
        filters.heading("Filter");
        let shows_new = filters.check("Include new items in manual filter", known.shows_new_items);
        layout.heading("Layout");
        let is_outline = layout
            .radio(&["Show item labels in outline form", "Show item labels in tabular form"], usize::from(!known.is_outline));
        let is_compact = layout.check("Display labels from the next field in the same column (compact form)", known.is_compact);
        let on_top = layout.check("Display subtotals at the top of each group", known.subtotals_on_top);
        for check in [&is_compact, &on_top] {
            check.set_is_enabled(known.is_outline);
            let weak = check.downgrade();
            is_outline.changed(move |index| {
                if let Some(check) = weak.upgrade() {
                    check.set_is_enabled(index == 0);
                }
            });
        }
        let repeats = layout.check("Repeat item labels", known.repeats_labels);
        let blank_rows = layout.check("Insert blank line after each item label", known.has_blank_rows);
        let empty = layout.check("Show items with no data", known.shows_empty_items);
        layout.heading("Print");
        let breaks = layout.check("Insert page break after each item", known.has_page_breaks);
        form.tabs(&[("Subtotals & Filters", &filters), ("Layout & Print", &layout)]);
        let first = name.clone();
        self.ask(Question::new("Field Settings", form).first(&first).answer("OK", move |this| {
            let mut new = known.clone();
            new.subtotals = match kind.index() {
                0 => Subtotals::Automatic,
                1 => Subtotals::None,
                _ => {
                    let functions: Vec<_> = functions.chosen().into_iter().map(|index| FUNCTIONS[index as usize].1).collect();
                    if functions.is_empty() {
                        Subtotals::None
                    } else {
                        Subtotals::Functions(functions)
                    }
                }
            };
            new.shows_new_items = is_on(&shows_new);
            new.is_outline = is_outline.index() == 0;
            new.is_compact = is_on(&is_compact) && new.is_outline;
            new.subtotals_on_top = is_on(&on_top);
            new.repeats_labels = is_on(&repeats);
            new.has_blank_rows = is_on(&blank_rows);
            new.shows_empty_items = is_on(&empty);
            new.has_page_breaks = is_on(&breaks);
            let text = text_of(&name).trim().to_owned();
            this.change_pivot("Field Settings", move |table, cache| {
                table.fields[field as usize] = new.clone();
                if *text != **table.field_name(cache, field) {
                    rename_field(table, cache, field, &text)?;
                }
                Ok(())
            })
        }))
    }

    /// The settings of a value: its name, its function and what it is shown beside.
    pub(in crate::editor) fn show_value_settings(&self, place: u32, tab: usize) -> bool {
        let Some(pivot) = self.active_pivot() else { return false };
        let Some(value) = pivot.table().values.get(place as usize).cloned() else { return false };
        let form = Form::new();
        form.note(&format!("Source Name: {}", pivot.cache.fields[value.field as usize].name));
        let name = form.text("Custom Name", &value.name);
        let (sums, shown) = (form.part(), form.part());
        sums.heading("Summarize value field by");
        sums.note("Choose the type of calculation that you want to use to summarize data from the selected field");
        let names: Vec<&str> = FUNCTIONS.iter().map(|(name, _)| *name).collect();
        let now = FUNCTIONS.iter().position(|(_, function)| *function == value.function).unwrap_or(0);
        let functions = sums.list(&names, Some(now), 190.0);
        shown.heading("Show values as");
        let base = BaseForm::new(&shown, &pivot, Some(value.show_as), (value.base_field, value.base_item));
        let tabs = form.tabs(&[("Summarize Values By", &sums), ("Show Values As", &shown)]);
        tabs.set_selected_index(i32::try_from(tab).unwrap_or(0));
        // The usual name follows the function.
        let (table, cache) = (pivot.table().clone(), Arc::clone(&pivot.cache));
        let (weak, list, before) = (name.downgrade(), functions.downgrade(), value.clone());
        functions.selection_changed(move |_, _| {
            let (Some(name), Some(list)) = (weak.upgrade(), list.upgrade()) else { return };
            let Some((_, function)) = crate::forms::chosen(&list).and_then(|index| FUNCTIONS.get(index)) else { return };
            let text = text_of(&name);
            let is_usual =
                |(_, known): &(&str, _)| *table.free_value_name(&cache, before.field, *known, Some(place as usize)) == *text;
            if text == *before.name && FUNCTIONS.iter().any(is_usual) || FUNCTIONS.iter().any(is_usual) {
                name.set_text(Some(&table.free_value_name(&cache, before.field, *function, Some(place as usize))));
            }
        });
        let first = name.clone();
        let format = move |this: &Self| {
            this.show_value_format(place);
            false
        };
        let question = Question::new("Value Field Settings", form).first(&first).answer("OK", move |this| {
            let Some((_, function)) = crate::forms::chosen(&functions).and_then(|index| FUNCTIONS.get(index)) else {
                return false;
            };
            let (text, (way, base)) = (text_of(&name).trim().to_owned(), base.read());
            this.change_pivot("Value Field Settings", move |table, cache| {
                table.set_function(cache, place as usize, *function);
                table.set_show_as(place as usize, way, base);
                if text != *table.values[place as usize].name {
                    rename_value(table, cache, place as usize, &text)?;
                }
                Ok(())
            })
        });
        self.ask(question.answer("Number Format…", format))
    }

    /// Asks for the number format of a value.
    pub(in crate::editor) fn show_value_format(&self, place: u32) -> bool {
        let Some((session, pivot)) = self.session().zip(self.active_pivot()) else { return false };
        let table = pivot.table();
        let Some(value) = table.values.get(place as usize) else { return false };
        let code = value.format.clone().unwrap_or_else(|| "General".into());
        // A number of the table is the sample.
        let sample = session.read_sheet(|_, sheet| {
            let numbers =
                table.range.cells().take(2_000).filter(|cell| table.result_at(*cell).is_some_and(|(own, _)| own == place));
            numbers.map(|cell| sheet.cells.value(cell)).find(|value| matches!(value, CellValue::Number(_)))
        });
        let sample = sample.flatten().unwrap_or(CellValue::Number(1234.5));
        let (form, read) = number(&session, &code, &sample);
        self.ask_above(Question::new("Number Format", form).answer("OK", move |this| {
            let Some(code) = read().number_format else { return false };
            this.change_pivot("Number Format", move |table, _| {
                table.values[place as usize].format = (*code != *"General").then(|| code.clone());
                Ok(())
            })
        }))
    }

    /// Asks for the field and the item that a value is compared with.
    pub(in crate::editor) fn show_base_question(&self, place: u32, way: ShowAs) -> bool {
        let Some(pivot) = self.active_pivot() else { return false };
        let Some(value) = pivot.table().values.get(place as usize) else { return false };
        let name = WAYS.iter().find(|(_, known)| *known == way).map_or("", |(name, _)| name.trim_end_matches('…'));
        let form = Form::new();
        form.note(&format!("Calculation: {name}"));
        let base = BaseForm::new(&form, &pivot, None, (value.base_field, value.base_item));
        base.show(way);
        let title = format!("Show Values As ({})", value.name);
        self.ask(Question::new(&title, form).answer("OK", move |this| {
            let (_, base) = base.read();
            this.change_pivot("Show Values As", move |table, _| {
                table.set_show_as(place as usize, way, base);
                Ok(())
            })
        }))
    }

    /// Asks how the items of a field are sorted.
    pub(in crate::editor) fn show_pivot_sort(&self, field: u32) -> bool {
        let Some(pivot) = self.active_pivot() else { return false };
        let table = pivot.table();
        let known = &table.fields[field as usize];
        let mut by = vec![table.field_name(&pivot.cache, field).to_string()];
        by.extend(table.values.iter().map(|value| value.name.to_string()));
        let form = Form::new();
        form.heading("Sort options");
        let index = match known.sort {
            PivotSort::Manual => 0,
            PivotSort::Ascending => 1,
            PivotSort::Descending => 2,
        };
        let order = form.radio(
            &["Manual (you can move items to rearrange them)", "Ascending (A to Z) by:", "Descending (Z to A) by:"],
            index,
        );
        let choice = form.choice("", &by, known.sort_by.map_or(0, |value| value as usize + 1));
        choice.set_is_enabled(index > 0);
        let weak = choice.downgrade();
        order.changed(move |index| {
            if let Some(choice) = weak.upgrade() {
                choice.set_is_enabled(index > 0);
            }
        });
        let title = format!("Sort ({})", by[0]);
        self.ask(Question::new(&title, form).answer("OK", move |this| {
            let sort = [PivotSort::Manual, PivotSort::Ascending, PivotSort::Descending][order.index().min(2)];
            let by = index_of(&choice).checked_sub(1).map(|value| value as u32).filter(|_| sort != PivotSort::Manual);
            this.change_pivot("Sort", move |table, _| {
                let field = &mut table.fields[field as usize];
                (field.sort, field.sort_by) = (sort, by);
                Ok(())
            })
        }))
    }

    /// Asks for the units of the dates, or the steps of the numbers, that a field is grouped by.
    pub(in crate::editor) fn show_pivot_group(&self, pivot: &ActivePivot, field: u32) -> bool {
        let Some(session) = self.session() else { return false };
        let dates = session.read_workbook(|workbook| workbook.dates);
        let source = &pivot.cache.fields[field as usize];
        let base = source.group.as_ref().map_or(field, |group| group.base);
        let base = &pivot.cache.fields[base as usize];
        let numbers = || base.values.iter().filter_map(PivotValue::number);
        let (least, most) = (numbers().fold(f64::INFINITY, f64::min), numbers().fold(f64::NEG_INFINITY, f64::max));
        if least > most {
            session.report(&EditError::Invalid("Cannot group that selection."));
            return false;
        }
        let are_dates = base.values.iter().any(|value| matches!(value, PivotValue::Date(_)));
        // All groups of the same records tell how they are grouped now.
        let mut units: Vec<DateUnit> = Vec::new();
        let (mut start, mut end, mut step, mut is_auto) = (least, most, None, (true, true));
        for group in pivot.cache.fields.iter().filter_map(|known| known.group.as_ref()) {
            if !std::ptr::eq(&pivot.cache.fields[group.base as usize], base) {
                continue;
            }
            match &group.kind {
                GroupKind::Dates { unit, start: first, end: last, interval } => {
                    units.push(*unit);
                    (start, end, is_auto) = (*first, *last, group.is_auto);
                    if *unit == DateUnit::Days {
                        step = Some(*interval);
                    }
                }
                GroupKind::Numbers { start: first, end: last, interval } => {
                    (start, end, step, is_auto) = (*first, *last, Some(*interval), group.is_auto);
                }
                GroupKind::Items(_) => {}
            }
        }
        let form = Form::new();
        let (sheet, name) = (pivot.sheet, pivot.table().name.clone());
        let title = "Grouping";
        let line = |label: &str, is_auto: bool, text: String| {
            let check = form.check(label, is_auto);
            let input = form.text("", &text);
            input.set_is_enabled(!is_auto);
            let (weak, own) = (input.downgrade(), check.downgrade());
            check.is_checked_changed(move |_, _| {
                if let (Some(input), Some(check)) = (weak.upgrade(), own.upgrade()) {
                    input.set_is_enabled(!is_on(&check));
                }
            });
            (check, input)
        };
        let shown = |value: f64| match are_dates {
            true => {
                ferroui_spreadsheet_core::number_format::NumberFormat::parse("m/d/yyyy")
                    .format(&CellValue::Number(value), dates)
                    .text
            }
            false => value.to_string(),
        };
        let starts = line("Starting at:", is_auto.0, shown(start));
        let ends = line("Ending at:", is_auto.1, shown(end));
        let limit = move |(check, input): &(Ref<ferroui_controls::CheckBox>, Ref<TextBox>)| {
            if is_on(check) {
                return Ok(None);
            }
            let text = text_of(input);
            let read = ferroui_spreadsheet_core::input::parse_number(text.trim(), dates, crate::session::this_year());
            read.map(|(number, _)| Some(number)).ok_or(EditError::Invalid("The start or the end of the groups is not valid."))
        };
        if are_dates {
            form.note("By");
            if units.is_empty() {
                units.push(DateUnit::Months);
            }
            let names: Vec<&str> = UNITS.iter().map(|(name, _)| *name).collect();
            let checks = form.checks(&names, |index| units.contains(&UNITS[index].1), 200.0);
            let days = form.number("Number of days", Number::COUNT.from(1.0, 32_767.0), step.unwrap_or(1.0));
            return self.ask(Question::new(title, form).answer("OK", move |this| {
                let Some(session) = this.session() else { return true };
                let units: Vec<DateUnit> = checks.chosen().into_iter().map(|index| UNITS[index as usize].1).collect();
                if units.is_empty() {
                    session.report(&EditError::Invalid("Choose at least one unit."));
                    return false;
                }
                let limits = match limit(&starts).and_then(|first| Ok((first, limit(&ends)?))) {
                    Ok(limits) => limits,
                    Err(error) => {
                        session.report(&error);
                        return false;
                    }
                };
                let (environment, days) = (session.environment(), value_of(&days, 1.0));
                let done = session.edit("Group", None, |workbook| {
                    workbook.group_pivot_dates(sheet, &name, field, (&units, days), limits, &environment)
                });
                this.stay_in_pivot();
                done.is_some()
            }));
        }
        let steps = step.unwrap_or_else(|| usual_step(least, most));
        let by = form.number("By", Number::ANY.from(0.0, 1e15), steps);
        let first = by.clone();
        self.ask(Question::new(title, form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let limits = match limit(&starts).and_then(|first| Ok((first, limit(&ends)?))) {
                Ok(limits) => limits,
                Err(error) => {
                    session.report(&error);
                    return false;
                }
            };
            let (environment, step) = (session.environment(), value_of(&by, 1.0));
            let done = session
                .edit("Group", None, |workbook| workbook.group_pivot_numbers(sheet, &name, field, limits, step, &environment));
            this.stay_in_pivot();
            done.is_some()
        }))
    }

    /// Makes, changes and deletes the calculated fields of a pivot table.
    pub(in crate::editor) fn show_calculated_field(&self) -> bool {
        let Some(pivot) = self.active_pivot() else { return false };
        let form = Form::new();
        let own: Vec<(u32, String, String)> = pivot
            .cache
            .fields
            .iter()
            .zip(0..)
            .filter_map(|(field, at)| Some((at, field.name.to_string(), field.formula.as_ref()?.to_string())))
            .collect();
        let mut names: Vec<String> = vec!["(New field)".to_owned()];
        names.extend(own.iter().map(|(_, name, _)| name.clone()));
        let choice = form.choice("Field", &names, 0);
        let usual = (1..).map(|number| format!("Field{number}"));
        let usual = usual.into_iter().find(|name| pivot.cache.field_named(name).is_none()).unwrap_or_default();
        let name = form.text("Name", &usual);
        let formula = form.text("Formula", "= 0");
        form.note("Fields:");
        let fields: Vec<String> = pivot
            .cache
            .fields
            .iter()
            .filter(|field| field.group.is_none() || !field.records.is_empty())
            .map(|field| field.name.to_string())
            .collect();
        let list = form.list(&fields, Some(0), 150.0);
        let (weak, from, known) = (formula.downgrade(), list.downgrade(), fields.clone());
        let insert = crate::forms::button("Insert Field", move || {
            let (Some(formula), Some(list)) = (weak.upgrade(), from.upgrade()) else { return };
            let Some(field) = crate::forms::chosen(&list).and_then(|index| known.get(index)) else { return };
            let is_plain = field.chars().all(|letter| letter.is_alphanumeric() || letter == '_')
                && !field.starts_with(|letter: char| letter.is_ascii_digit());
            let field = if is_plain { field.clone() } else { format!("'{}'", field.replace('\'', "''")) };
            let text = text_of(&formula);
            let text = if text.trim_start_matches('=').trim() == "0" { "= ".to_owned() } else { text };
            formula.set_text(Some(&format!("{text}{field}")));
            formula.set_caret_index(formula.text().map_or(0, |text| text.chars().count() as i32));
            formula.focus();
        });
        form.add(insert);
        let (weak_name, weak_formula, weak_choice, known) =
            (name.downgrade(), formula.downgrade(), choice.downgrade(), own.clone());
        choice.selection_changed(move |_, _| {
            let (Some(name), Some(formula), Some(choice)) = (weak_name.upgrade(), weak_formula.upgrade(), weak_choice.upgrade())
            else {
                return;
            };
            let field = index_of(&choice).checked_sub(1).and_then(|index| known.get(index));
            name.set_text(Some(field.map_or(&usual, |(_, name, _)| name)));
            formula.set_text(Some(&field.map_or_else(|| "= 0".to_owned(), |(_, _, formula)| format!("= {formula}"))));
            name.set_is_read_only(field.is_some());
        });
        let (sheet, table) = (pivot.sheet, pivot.table().name.clone());
        let first = name.clone();
        let mut question = Question::new("Insert Calculated Field", form).first(&first);
        let (has_own, known, place, own_table) = (!own.is_empty(), own, choice, table.clone());
        question = question.answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let (field, formula) = (text_of(&name).trim().to_owned(), text_of(&formula));
            let environment = session.environment();
            // The names and the formula are checked before the question goes.
            let check = session.read_workbook(|workbook| {
                workbook.clone().add_calculated_field(sheet, &table, (&field, &formula), true, &environment)
            });
            if let Err(error) = check {
                session.report(&error);
                return false;
            }
            let table = table.clone();
            this.edit_covering("Calculated Field", move |workbook, covers| {
                workbook.add_calculated_field(sheet, &table, (&field, &formula), covers, &environment)
            });
            true
        });
        if has_own {
            question = question.answer("Delete", move |this| {
                let Some(session) = this.session() else { return true };
                let Some((field, ..)) = index_of(&place).checked_sub(1).and_then(|index| known.get(index)) else { return false };
                let environment = session.environment();
                session
                    .edit("Delete Calculated Field", None, |workbook| {
                        workbook.remove_calculated_field(sheet, &own_table, *field, &environment)
                    })
                    .is_some()
            });
        }
        self.ask(question)
    }

    /// The options of a pivot table.
    pub(in crate::editor) fn show_pivot_options(&self) -> bool {
        let Some(pivot) = self.active_pivot() else { return false };
        let table = pivot.table();
        let options = table.options.clone();
        let form = Form::new();
        let name = form.text("PivotTable Name", &table.name);
        let [layout, totals, display, data] = std::array::from_fn(|_| form.part().with_labels(250.0));
        layout.heading("Layout");
        let merges = layout.check("Merge and center cells with labels", options.merges_labels);
        let indent =
            layout.number("When in compact form indent row labels", Number::COUNT.from(0.0, 127.0), f64::from(options.indent));
        let across = layout.choice(
            "Display fields in report filter area",
            &["Down, Then Over", "Over, Then Down"],
            usize::from(options.pages_across),
        );
        let wrap =
            layout.number("Report filter fields per column or row", Number::COUNT.from(0.0, 255.0), f64::from(options.page_wrap));
        layout.heading("Format");
        let errors = layout.check("For error values show:", options.error_text.is_some());
        let error_text = layout.text("", options.error_text.as_deref().unwrap_or_default());
        let empties = layout.check("For empty cells show:", options.empty_text.as_deref() != Some("0"));
        let empty_text = layout.text("", options.empty_text.as_deref().filter(|text| *text != "0").unwrap_or_default());
        for (check, input) in [(&errors, &error_text), (&empties, &empty_text)] {
            let row = parent_row(input);
            row.set_is_enabled(is_on(check));
            let (own, row) = (check.downgrade(), row.downgrade());
            check.is_checked_changed(move |_, _| {
                if let (Some(check), Some(row)) = (own.upgrade(), row.upgrade()) {
                    row.set_is_enabled(is_on(&check));
                }
            });
        }
        let fits = layout.check("Autofit column widths on update", options.fits_columns);
        let keeps = layout.check("Preserve cell formatting on update", options.keeps_formats);
        totals.heading("Grand Totals");
        let rows = totals.check("Show grand totals for rows", options.has_total_column);
        let columns = totals.check("Show grand totals for columns", options.has_total_row);
        display.heading("Display");
        let buttons = display.check("Show expand/collapse buttons", options.has_expand_buttons);
        let headers = display.check("Display field captions and filter drop downs", options.has_headers);
        let shares = display.check("Show one caption for all row or column fields", options.shares_captions);
        let values_row = display.check("Show the Values row", options.has_values_row);
        data.heading("PivotTable Data");
        let saves = data.check("Save source data with file", pivot.cache.saves_records);
        let refreshes = data.check("Refresh data when opening the file", pivot.cache.refresh_on_open);
        form.tabs(&[("Layout & Format", &layout), ("Totals & Filters", &totals), ("Display", &display), ("Data", &data)]);
        let first = name.clone();
        let sheet = pivot.sheet;
        self.ask(Question::new("PivotTable Options", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else { return true };
            let text = |check: &Ref<ferroui_controls::CheckBox>, input: &Ref<TextBox>| {
                is_on(check).then(|| Arc::from(text_of(input).as_str()))
            };
            let mut new = options.clone();
            new.merges_labels = is_on(&merges);
            new.indent = value_of(&indent, 1.0) as u32;
            new.pages_across = index_of(&across) == 1;
            new.page_wrap = value_of(&wrap, 0.0) as u32;
            new.error_text = text(&errors, &error_text);
            // Without the check, empty cells have a zero.
            new.empty_text = match text(&empties, &empty_text) {
                Some(text) => Some(text).filter(|text: &Arc<str>| !text.is_empty()),
                None => Some("0".into()),
            };
            new.fits_columns = is_on(&fits);
            new.keeps_formats = is_on(&keeps);
            (new.has_total_column, new.has_total_row) = (is_on(&rows), is_on(&columns));
            new.has_expand_buttons = is_on(&buttons);
            new.has_headers = is_on(&headers);
            new.shares_captions = is_on(&shares);
            new.has_values_row = is_on(&values_row);
            let (own, name) = (pivot.table().name.clone(), Arc::<str>::from(text_of(&name).trim()));
            if name.is_empty() {
                session.report(&EditError::Invalid("The pivot table needs a name."));
                return false;
            }
            let cache = (pivot.cache.id, is_on(&saves), is_on(&refreshes));
            let environment = session.environment();
            this.edit_covering("PivotTable Options", move |workbook, covers| {
                workbook.set_pivot_cache_options(cache.0, cache.1, cache.2);
                workbook.change_pivot(sheet, &own, covers, &environment, |table: &mut PivotTable, _| {
                    (table.options, table.name) = (new.clone(), name.clone());
                    Ok(())
                })
            })
        }))
    }
}

/// A step that makes about ten groups: 1, 10, 100…
fn usual_step(least: f64, most: f64) -> f64 {
    let room = most - least;
    if room > 0.0 {
        10f64.powf((room / 10.0).log10().ceil()).max(1e-9)
    } else {
        1.0
    }
}

/// How a value is shown, with the field and the item it is compared with.
struct BaseForm {
    way: Option<Ref<ferroui_controls::ComboBox>>,
    field: Ref<ferroui_controls::ComboBox>,
    item: Ref<ferroui_controls::ComboBox>,
    /// The fields of the list, each with the places of its items.
    fields: std::rc::Rc<Vec<(u32, Vec<u32>)>>,
}

fn has_base_field(way: ShowAs) -> bool {
    use ShowAs as S;
    has_base_item(way)
        || matches!(way, S::PercentOfParent | S::RunningTotal | S::PercentRunningTotal | S::RankAscending | S::RankDescending)
}

fn has_base_item(way: ShowAs) -> bool {
    matches!(way, ShowAs::PercentOf | ShowAs::Difference | ShowAs::PercentDifference)
}

impl BaseForm {
    /// With `way` there is a list of the ways to show a value too.
    fn new(form: &Form, pivot: &ActivePivot, way: Option<ShowAs>, base: (u32, BaseItem)) -> Self {
        let table = pivot.table();
        let own = |field: &ferroui_spreadsheet_core::pivot::AxisField| match field {
            ferroui_spreadsheet_core::pivot::AxisField::Field(field) => Some(*field),
            ferroui_spreadsheet_core::pivot::AxisField::Values => None,
        };
        let fields: Vec<u32> = table.rows.iter().chain(&table.columns).filter_map(own).collect();
        let dates = ferroui_spreadsheet_core::DateSystem::Date1900;
        let items: Vec<(u32, Vec<u32>, Vec<String>)> = fields
            .iter()
            .map(|field| {
                let items = &table.fields[*field as usize].items;
                let names = items.iter().map(|item| table.item_text(&pivot.cache, *field, item, dates));
                (*field, (0..items.len() as u32).collect(), names.collect())
            })
            .collect();
        let way_list = way.map(|way| {
            let names: Vec<&str> = WAYS.iter().map(|(name, _)| name.trim_end_matches('…')).collect();
            form.choice("", &names, WAYS.iter().position(|(_, known)| *known == way).unwrap_or(0))
        });
        let names: Vec<&Arc<str>> = fields.iter().map(|field| table.field_name(&pivot.cache, *field)).collect();
        let now = fields.iter().position(|field| *field == base.0).unwrap_or(0);
        let field = form.choice("Base field", &names, now);
        let item = form.choice::<&str>("Base item", &[], 0);
        let names: std::rc::Rc<Vec<Vec<String>>> = std::rc::Rc::new(items.iter().map(|(_, _, names)| names.clone()).collect());
        let fill = {
            let (names, item) = (names, item.downgrade());
            move |field: usize, chosen: usize| {
                let Some(item) = item.upgrade() else { return };
                let mut all = vec!["(previous)", "(next)"];
                all.extend(names.get(field).into_iter().flatten().map(String::as_str));
                crate::forms::set_choices(&item, &all, chosen);
            }
        };
        let chosen = match base.1 {
            BaseItem::Previous => 0,
            BaseItem::Next => 1,
            BaseItem::Item(item) => item as usize + 2,
        };
        fill(now, chosen);
        let weak = field.downgrade();
        field.selection_changed(move |_, _| {
            if let Some(field) = weak.upgrade() {
                fill(index_of(&field), 0);
            }
        });
        let this = Self {
            way: way_list,
            field,
            item,
            fields: std::rc::Rc::new(items.into_iter().map(|(field, items, _)| (field, items)).collect()),
        };
        if let (Some(choice), Some(way)) = (&this.way, way) {
            this.show(way);
            for (control, needs) in [(&this.field, has_base_field as fn(ShowAs) -> bool), (&this.item, has_base_item)] {
                show_when(choice, &parent_row(control), move |index| WAYS.get(index).is_some_and(|(_, way)| needs(*way)));
            }
        }
        this
    }

    /// Shows only what a way needs.
    fn show(&self, way: ShowAs) {
        parent_row(&self.field).set_is_visible(has_base_field(way));
        parent_row(&self.item).set_is_visible(has_base_item(way));
    }

    fn read(&self) -> (ShowAs, (u32, BaseItem)) {
        let way = self.way.as_ref().and_then(|way| WAYS.get(index_of(way))).map_or(ShowAs::Normal, |(_, way)| *way);
        let known = self.fields.get(index_of(&self.field));
        let item = match index_of(&self.item) {
            0 => BaseItem::Previous,
            1 => BaseItem::Next,
            index => known.and_then(|(_, items)| items.get(index - 2)).map_or(BaseItem::Previous, |item| BaseItem::Item(*item)),
        };
        (way, (known.map_or(0, |(field, _)| *field), item))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_grouped_by_a_round_step() {
        assert_eq!(usual_step(0.0, 95.0), 10.0);
        assert_eq!(usual_step(1.0, 7.0), 1.0);
        assert_eq!(usual_step(3.0, 3.0), 1.0);
    }
}
