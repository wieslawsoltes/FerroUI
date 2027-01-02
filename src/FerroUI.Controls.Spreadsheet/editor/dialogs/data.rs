//! The tools for lists of data.

use super::super::SpreadsheetEditor;
use super::Question;
use crate::forms::{button, check_box, index_of, is_on, set_choices, text_of, Form};
use crate::grid::rows_of;
use crate::session::now;
use ferroui_base::{IntoRef, Ref};
use ferroui_controls::{CheckBox, ComboBox, Control, StackPanel, TextBlock, TextBox};
use ferroui_spreadsheet_core::address::{column_name, CellRef, RangeRef};
use ferroui_spreadsheet_core::calc::AreaRef;
use ferroui_spreadsheet_core::edit::{AdvancedFilter, ColumnFormat, TextColumns};
use ferroui_spreadsheet_core::filter::{SortBy, SortKey, SortState};
use ferroui_spreadsheet_core::workbook::{FILTER_CRITERIA, FILTER_TARGET};
use ferroui_spreadsheet_core::{Color, EditError};
use std::cell::RefCell;
use std::rc::Rc;

/// The functions of subtotals and of consolidation: a name, what formulas call it, and its number
/// in `SUBTOTAL`.
const FUNCTIONS: [(&str, &str, u32); 11] = [
    ("Sum", "SUM", 9),
    ("Count", "COUNTA", 3),
    ("Average", "AVERAGE", 1),
    ("Max", "MAX", 4),
    ("Min", "MIN", 5),
    ("Product", "PRODUCT", 6),
    ("Count Numbers", "COUNT", 2),
    ("StdDev", "STDEV", 7),
    ("StdDevp", "STDEVP", 8),
    ("Var", "VAR", 10),
    ("Varp", "VARP", 11),
];

/// The lists that a sort can follow.
const LISTS: [(&str, &str); 4] = [
    ("Sun, Mon, Tue…", "Sun,Mon,Tue,Wed,Thu,Fri,Sat"),
    ("Sunday, Monday…", "Sunday,Monday,Tuesday,Wednesday,Thursday,Friday,Saturday"),
    ("Jan, Feb, Mar…", "Jan,Feb,Mar,Apr,May,Jun,Jul,Aug,Sep,Oct,Nov,Dec"),
    ("January, February…", "January,February,March,April,May,June,July,August,September,October,November,December"),
];

/// The levels that a sort has at most.
const MOST_LEVELS: usize = 64;

/// A level of a sort in the dialog.
struct Level {
    row: Ref<StackPanel>,
    line: Ref<ComboBox>,
    by: Ref<ComboBox>,
    order: Ref<ComboBox>,
}

/// What the dialog for sorting works on.
struct SortForm {
    editor: ferroui_base::WeakRef<SpreadsheetEditor>,
    /// The list with its headers.
    range: RangeRef,
    levels: RefCell<Vec<Level>>,
    rows: Ref<StackPanel>,
    has_headers: Ref<CheckBox>,
    by_columns: Ref<CheckBox>,
}

impl SortForm {
    /// The rows or the columns that can be sorted by.
    fn names(&self) -> Vec<String> {
        let Some(session) = self.editor.upgrade().and_then(|editor| editor.session()) else {
            return Vec::new();
        };
        let sheet = session.active_sheet();
        if is_on(&self.by_columns) {
            return (self.range.start.row..=self.range.end.row).map(|row| format!("Row {}", row + 1)).collect();
        }
        let columns = self.range.start.column..=self.range.end.column;
        session.read_workbook(|workbook| {
            columns
                .map(|column| {
                    let title = workbook.shown_text(sheet, CellRef::new(self.range.start.row, column));
                    if is_on(&self.has_headers) && !title.is_empty() {
                        title
                    } else {
                        format!("Column {}", column_name(column))
                    }
                })
                .collect()
        })
    }

    /// The cells of a level.
    fn cells(&self, line: usize) -> RangeRef {
        let data = self.data();
        if is_on(&self.by_columns) {
            let row = self.range.start.row + line as u32;
            return RangeRef::new(CellRef::new(row, data.start.column), CellRef::new(row, data.end.column));
        }
        let column = data.start.column + line as u32;
        RangeRef::new(CellRef::new(data.start.row, column), CellRef::new(data.end.row, column))
    }

    /// What is sorted: everything but the headers.
    fn data(&self) -> RangeRef {
        let mut data = self.range;
        if is_on(&self.has_headers) && !is_on(&self.by_columns) && data.start.row < data.end.row {
            data.start.row += 1;
        }
        data
    }

    fn update_names(&self) {
        let names = self.names();
        for level in &*self.levels.borrow() {
            set_choices(&level.line, &names, index_of(&level.line).min(names.len().saturating_sub(1)));
        }
    }

    /// The colors of a level: those of the cells or of the texts.
    fn colors(&self, line: usize, by: usize) -> Vec<Color> {
        let Some(session) = self.editor.upgrade().and_then(|editor| editor.session()) else {
            return Vec::new();
        };
        let sheet = session.active_sheet();
        let (fills, fonts) = session.read_workbook(|workbook| workbook.colors_in(sheet, self.cells(line)));
        if by == 1 {
            fills
        } else {
            fonts
        }
    }

    /// Lists the orders that go with what a level sorts by.
    fn update_orders(&self, level: &Level) {
        let by = index_of(&level.by);
        if by == 0 {
            let names = ["Smallest to Largest (A to Z)", "Largest to Smallest (Z to A)"].into_iter();
            let names: Vec<&str> = names.chain(LISTS.iter().map(|(name, _)| *name)).collect();
            return set_choices(&level.order, &names, 0);
        }
        let Some(session) = self.editor.upgrade().and_then(|editor| editor.session()) else {
            return;
        };
        let colors = self.colors(index_of(&level.line), by);
        let names: Vec<String> = colors
            .iter()
            .flat_map(|color| {
                let name = session.read_workbook(|workbook| workbook.palette.resolve(*color));
                let name = name.map_or_else(|| "No color".to_owned(), |color| format!("#{:06X}", color & 0xFF_FFFF));
                [format!("{name} on top"), format!("{name} on bottom")]
            })
            .collect();
        set_choices(&level.order, &names, 0);
    }

    fn add(self: &Rc<Self>, line: usize) {
        if self.levels.borrow().len() >= MOST_LEVELS {
            return;
        }
        let row = StackPanel::new();
        row.set_orientation(ferroui_base::layout::Orientation::Horizontal);
        row.set_spacing(6.0);
        let (column, by, order) = (ComboBox::new(), ComboBox::new(), ComboBox::new());
        set_choices(&column, &self.names(), line);
        set_choices(&by, &["Cell Values", "Cell Color", "Font Color"], 0);
        column.set_width(150.0);
        by.set_width(120.0);
        order.set_width(220.0);
        for control in [&column, &by, &order] {
            row.children().add(control.clone());
        }
        let (weak, key) = (Rc::downgrade(self), row.downgrade());
        row.children().add(button("✕", move || {
            let (Some(this), Some(row)) = (weak.upgrade(), key.upgrade()) else {
                return;
            };
            this.levels.borrow_mut().retain(|level| !level.row.ptr_eq(&row));
            let row: Ref<Control> = row.into_ref();
            this.rows.children().remove(&row);
        }));
        self.rows.children().add(row.clone());
        let level = Level { row, line: column, by, order };
        self.update_orders(&level);
        for choice in [&level.by, &level.line] {
            let (weak, key) = (Rc::downgrade(self), level.row.downgrade());
            let is_kind = choice.ptr_eq(&level.by);
            choice.selection_changed(move |_, _| {
                let (Some(this), Some(row)) = (weak.upgrade(), key.upgrade()) else {
                    return;
                };
                let levels = this.levels.borrow();
                let level = levels.iter().find(|level| level.row.ptr_eq(&row));
                // Another column has other colors, but the same orders of values.
                if let Some(level) = level.filter(|level| is_kind || index_of(&level.by) != 0) {
                    this.update_orders(level);
                }
            });
        }
        self.levels.borrow_mut().push(level);
    }

    fn state(&self, case_sensitive: bool) -> SortState {
        let keys = self.levels.borrow();
        let keys = keys.iter().filter_map(|level| {
            let (line, by, order) = (index_of(&level.line), index_of(&level.by), index_of(&level.order));
            let range = self.cells(line);
            if by == 0 {
                let list = order.checked_sub(2).and_then(|index| LISTS.get(index)).map(|(_, list)| (*list).into());
                return Some(SortKey { range, by: SortBy::Value, is_descending: order == 1, custom_list: list });
            }
            let color = *self.colors(line, by).get(order / 2)?;
            let by = if by == 1 { SortBy::CellColor(color) } else { SortBy::FontColor(color) };
            Some(SortKey { range, by, is_descending: order % 2 == 1, custom_list: None })
        });
        SortState { range: self.data(), keys: keys.collect(), case_sensitive, by_columns: is_on(&self.by_columns) }
    }
}

/// The names of the columns of a list, and where its first one is.
fn column_names(editor: &SpreadsheetEditor, range: RangeRef, has_headers: bool) -> Vec<String> {
    let Some(session) = editor.session() else {
        return Vec::new();
    };
    let sheet = session.active_sheet();
    session.read_workbook(|workbook| {
        let columns = range.start.column..=range.end.column;
        columns
            .map(|column| {
                let title = workbook.shown_text(sheet, CellRef::new(range.start.row, column));
                if has_headers && !title.is_empty() {
                    title
                } else {
                    format!("Column {}", column_name(column))
                }
            })
            .collect()
    })
}

impl SpreadsheetEditor {
    /// Asks by which columns the list is sorted, and in which order.
    pub fn show_custom_sort(&self) -> bool {
        let (Some(session), Some(list)) = (self.session(), self.whole_list()) else {
            return false;
        };
        if list.cell_count() < 2 {
            self.tell("Sort", "There is no data to sort here.");
            return false;
        }
        let sheet = session.active_sheet();
        let active = session.active_cell();
        let table = session.read_sheet(|_, sheet| sheet.table_at(active).cloned()).flatten();
        let has_headers = match &table {
            Some(table) => table.has_header,
            None => session.read_workbook(|workbook| workbook.has_headers(sheet, list)),
        };
        let range = match &table {
            // The totals of a table stay where they are.
            Some(table) if table.has_totals => RangeRef { end: CellRef::new(list.end.row - 1, list.end.column), ..list },
            _ => list,
        };
        let known = session.read_workbook(|workbook| {
            workbook.filter(sheet, table.as_ref().map(|table| table.id)).and_then(|filter| filter.sort.clone())
        });
        let form = Form::new();
        let rows = StackPanel::new();
        rows.set_spacing(6.0);
        let adder = form.line(Vec::new());
        form.add(rows.clone());
        let headers = form.check("My data has headers", has_headers);
        headers.set_is_enabled(table.is_none());
        let case = form.check("Case sensitive", known.as_ref().is_some_and(|state| state.case_sensitive));
        let by_columns = form.check("Sort left to right", false);
        by_columns.set_is_enabled(table.is_none());
        let sort = Rc::new(SortForm {
            editor: self.to_ref().downgrade(),
            range,
            levels: RefCell::default(),
            rows,
            has_headers: headers.clone(),
            by_columns: by_columns.clone(),
        });
        match known {
            Some(state) if !state.keys.is_empty() && !state.by_columns => {
                for key in &state.keys {
                    sort.add(key.range.start.column.saturating_sub(range.start.column) as usize);
                    if key.is_descending && key.by == SortBy::Value {
                        if let Some(level) = sort.levels.borrow().last() {
                            level.order.set_selected_index(1);
                        }
                    }
                }
            }
            _ => sort.add(active.column.saturating_sub(range.start.column) as usize),
        }
        let more = Rc::clone(&sort);
        adder.children().add(button("Add Level", move || more.add(0)));
        for check in [&headers, &by_columns] {
            let weak = Rc::downgrade(&sort);
            check.is_checked_changed(move |_, _| {
                if let Some(sort) = weak.upgrade() {
                    sort.update_names();
                }
            });
        }
        self.ask(Question::new("Sort", form).answer("OK", move |this| {
            let state = sort.state(is_on(&case));
            if state.keys.is_empty() {
                return true;
            }
            #[cfg(feature = "macros")]
            if let Some(session) = this.session() {
                let details = ferroui_spreadsheet_automation::StepDetails::Sort(state.clone());
                session.note(crate::session::Noted::Step(details));
            }
            this.edit_rows("Sort", state.range, |workbook, sheet| workbook.sort(sheet, &state))
        }))
    }

    /// Does something with a list whose rows get other heights by it.
    pub(super) fn edit_rows(
        &self,
        name: &'static str,
        range: RangeRef,
        edit: impl FnOnce(&mut ferroui_spreadsheet_core::Workbook, ferroui_spreadsheet_core::SheetId) -> Result<(), EditError>,
    ) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let sheet = session.active_sheet();
        session.edit(name, Some(rows_of(&[range])), |workbook| edit(workbook, sheet)).is_some()
    }

    /// Asks in which columns a row has to be as another to be taken away.
    pub fn show_remove_duplicates(&self) -> bool {
        let (Some(session), Some(range)) = (self.session(), self.whole_list()) else {
            return false;
        };
        let sheet = session.active_sheet();
        let active = session.active_cell();
        let table = session.read_sheet(|_, sheet| sheet.table_at(active).map(|table| table.has_header)).flatten();
        let has_headers = table.unwrap_or_else(|| session.read_workbook(|workbook| workbook.has_headers(sheet, range)));
        let form = Form::new();
        form.note("To delete duplicate values, select one or more columns that contain duplicates.");
        let headers = form.check("My data has headers", has_headers);
        headers.set_is_enabled(table.is_none());
        let columns = form.checks(&column_names(self, range, has_headers), |_| true, 180.0);
        let (all, none) = (columns.clone(), columns.clone());
        form.line(vec![
            button("Select All", move || all.set_all(true)).into_ref(),
            button("Unselect All", move || none.set_all(false)).into_ref(),
        ]);
        let (weak, named) = (self.to_ref().downgrade(), columns.clone());
        headers.is_checked_changed(move |sender, _| {
            let has_headers = sender.to_ref().cast::<CheckBox>().is_some_and(|check| is_on(&check));
            if let Some(this) = weak.upgrade() {
                let names = column_names(&this, range, has_headers);
                named.rename(|index| names.get(index).cloned().unwrap_or_default());
            }
        });
        self.ask(Question::new("Remove Duplicates", form).answer("OK", move |this| {
            let chosen = columns.chosen();
            if chosen.is_empty() {
                return false;
            }
            let has_headers = is_on(&headers);
            let Some(session) = this.session() else { return true };
            let done = session
                .edit("Remove Duplicates", None, |workbook| workbook.remove_duplicates(sheet, range, &chosen, has_headers));
            if let Some(done) = done {
                this.tell(
                    "Remove Duplicates",
                    &match done.removed {
                        0 => "No duplicate values found.".to_owned(),
                        count => format!("{count} duplicate values found and removed; {} unique values remain.", done.kept),
                    },
                );
                return true;
            }
            false
        }))
    }

    /// Asks how the texts of a column are split into several.
    pub fn show_text_to_columns(&self) -> bool {
        let Some((session, sheet, ranges)) = self.target() else {
            return false;
        };
        let [range] = ranges[..] else {
            session.report(&EditError::SeveralRanges);
            return false;
        };
        let used = session.read_sheet(|_, sheet| sheet.cells.used_range_in(range)).flatten();
        let Some(range) = used.map(|used| RangeRef { start: range.start, end: used.end }) else {
            session.report(&EditError::NoData);
            return false;
        };
        if range.column_count() != 1 {
            self.tell("Text to Columns", "Only one column can be converted at a time.");
            return false;
        }
        let lines: Vec<String> =
            session.read_workbook(|workbook| range.cells().take(6).map(|cell| workbook.shown_text(sheet, cell)).collect());
        // A tab or a comma that is in the first text is probably the delimiter.
        let has = |mark: char| lines.iter().any(|line| line.contains(mark));
        let usual = ['\t', ';', ',', ' '].into_iter().find(|mark| has(*mark));
        let form = Form::with_picker(crate::forms::Picker::new(&session, self.grid()));
        let kind = form.radio(&["Delimited", "Fixed width"], 0);
        let delimited = form.part();
        delimited.note("Delimiters");
        let marks = ['\t', ';', ',', ' '];
        let names = ["Tab", "Semicolon", "Comma", "Space"];
        let checks: Vec<Ref<CheckBox>> =
            names.iter().zip(marks).map(|(name, mark)| check_box(name, usual == Some(mark))).collect();
        delimited.line(checks.iter().map(|check| check.clone().into_ref()).collect());
        let other = delimited.text("Other", "");
        other.set_max_length(1);
        let merge = delimited.check("Treat consecutive delimiters as one", usual == Some(' '));
        let quote = delimited.choice("Text qualifier", &["\"", "'", "{none}"], 0);
        form.add(delimited.panel().clone());
        let fixed = form.part();
        fixed.note("The columns begin after this many characters, with commas between the numbers.");
        let breaks = fixed.text("Breaks", &guess_breaks(&lines));
        fixed.panel().set_is_visible(false);
        form.add(fixed.panel().clone());
        let (one, two) = (delimited.panel().clone(), fixed.panel().clone());
        kind.changed(move |index| {
            one.set_is_visible(index == 0);
            two.set_is_visible(index == 1);
        });
        form.note("Column data formats, one for each column with commas between them: general, text, dmy, ymd or skip. Columns without one are general.");
        let formats = form.text("Formats", "");
        let target = form.range("Destination", &session.reference_text(Some(sheet), RangeRef::cell(range.start)));
        form.note("Preview");
        let preview = TextBlock::new();
        preview.set_font_family(ferroui_base::media::FontFamily::new("Consolas, Menlo, monospace"));
        form.add(preview.clone());

        let read = {
            let (checks, other, merge, quote, breaks, kind) =
                (checks.clone(), other.clone(), merge.clone(), quote.clone(), breaks.clone(), kind.clone());
            move || TextColumns {
                delimiters: if kind.index() == 0 {
                    let chosen = checks.iter().zip(marks).filter(|(check, _)| is_on(check)).map(|(_, mark)| mark);
                    chosen.chain(text_of(&other).chars().next()).collect()
                } else {
                    Vec::new()
                },
                merge_delimiters: is_on(&merge),
                quote: [Some('"'), Some('\''), None][index_of(&quote).min(2)],
                breaks: if kind.index() == 1 { breaks_of(&text_of(&breaks)) } else { Vec::new() },
                formats: text_of(&formats).split(',').map(format_named).collect(),
            }
        };
        let read = Rc::new(read);
        let show = {
            let (read, preview) = (Rc::clone(&read), preview.downgrade());
            move || {
                if let Some(preview) = preview.upgrade() {
                    preview.set_text(Some(&table_text(&read(), &lines)));
                }
            }
        };
        let show = Rc::new(show);
        show();
        for check in checks.iter().chain([&merge]) {
            let show = Rc::clone(&show);
            check.is_checked_changed(move |_, _| show());
        }
        for input in [&other, &breaks] {
            let show = Rc::clone(&show);
            input.text_changed(move |_, _| show());
        }
        let shown = Rc::clone(&show);
        quote.selection_changed(move |_, _| shown());
        kind.changed(move |_| show());
        self.ask(Question::new("Convert Text to Columns", form).answer("Finish", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let Some((_, at)) = session.range_named(&text_of(&target)).filter(|(place, _)| *place == sheet) else {
                this.tell("Text to Columns", "The destination reference is not valid.");
                return false;
            };
            let options = read();
            session
                .edit("Text to Columns", None, |workbook| workbook.text_to_columns(sheet, range, at.start, &options, now()))
                .is_some()
        }))
    }

    /// Asks for a list and for the conditions that its rows are chosen by.
    pub fn show_advanced_filter(&self) -> bool {
        const TITLE: &str = "Advanced Filter";
        let Some(session) = self.session() else {
            return false;
        };
        let (sheet, environment) = (session.active_sheet(), session.environment());
        let known = |name: &str| {
            let ranges = session.read_workbook(|workbook| workbook.ranges_of_name(&environment, sheet, name));
            ranges.first().map(|range| session.reference_text(Some(sheet), *range)).unwrap_or_default()
        };
        let now = session.read_sheet(|_, sheet| sheet.filtered_list).flatten().or_else(|| self.list_range());
        let form = self.picking_form();
        let place = form.radio(&["Filter the list, in place", "Copy to another location"], 0);
        let list = form.range("List range", &now.map(|now| session.reference_text(Some(sheet), now)).unwrap_or_default());
        let criteria = form.range("Criteria range", &known(FILTER_CRITERIA));
        let target = form.range("Copy to", &known(FILTER_TARGET));
        let unique = form.check("Unique records only", false);
        target.set_is_enabled(false);
        let shown = target.clone();
        place.changed(move |at| shown.set_is_enabled(at == 1));
        let first = list.clone();
        self.ask(Question::new(TITLE, form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let area = |input: &TextBox| session.range_named(&text_of(input)).map(|(sheet, range)| AreaRef { sheet, range });
            let is_empty = |input: &TextBox| text_of(input).trim().is_empty();
            let (Some(list), conditions) = (area(&list), area(&criteria)) else {
                this.tell(TITLE, "The list range is not valid.");
                return false;
            };
            if conditions.is_none() && !is_empty(&criteria) {
                this.tell(TITLE, "The criteria range is not valid.");
                return false;
            }
            let goal = area(&target).filter(|area| area.sheet == sheet).map(|area| area.range);
            if place.index() == 1 && goal.is_none() {
                this.tell(TITLE, "Filtered data can only be copied to the active sheet.");
                return false;
            }
            let goal = goal.filter(|_| place.index() == 1);
            let filter = AdvancedFilter { list, criteria: conditions, target: goal, only_unique: is_on(&unique) };
            let environment = session.environment();
            session.edit(TITLE, None, |workbook| workbook.advanced_filter(sheet, &filter, &environment)).is_some()
        }))
    }

    /// Asks for ranges of the same form whose values are put together at the active cell.
    pub fn show_consolidate(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let form = self.picking_form();
        let function = form.choice("Function", &FUNCTIONS.map(|(name, ..)| name), 0);
        form.note("References, one in each line:");
        let inputs: Vec<Ref<TextBox>> = (1..=5).map(|number| form.range(&format!("Reference {number}"), "")).collect();
        let (sheet, target) = (session.active_sheet(), session.active_cell());
        let first = inputs[0].clone();
        self.ask(Question::new("Consolidate", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let texts = inputs.iter().map(|input| text_of(input)).filter(|text| !text.trim().is_empty());
            let sources: Option<Vec<_>> =
                texts.flat_map(|text| split_references(&text)).map(|text| session.range_named(&text)).collect();
            let Some(sources) = sources.filter(|sources| !sources.is_empty()) else {
                this.tell("Consolidate", "A reference is not valid.");
                return false;
            };
            let function = FUNCTIONS[index_of(&function)].1;
            session.edit("Consolidate", None, |workbook| workbook.consolidate(sheet, target, &sources, function)).is_some()
        }))
    }

    /// Asks for the value that a formula should have, and for the cell that is changed for it.
    pub fn show_goal_seek(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let form = self.picking_form();
        let sheet = session.active_sheet();
        let set = form.range("Set cell", &session.reference_text(Some(sheet), RangeRef::cell(session.active_cell())));
        let value = form.text("To value", "");
        let changing = form.range("By changing cell", "");
        let first = value.clone();
        self.ask(Question::new("Goal Seek", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let cell = |input: &TextBox| {
                let found = session.range_named(&text_of(input)).filter(|(place, _)| *place == sheet);
                found.filter(|(_, range)| range.is_single_cell()).map(|(_, range)| range.start)
            };
            let (Some(set), Some(changing)) = (cell(&set), cell(&changing)) else {
                this.tell("Goal Seek", "The reference has to be a single cell of this sheet.");
                return false;
            };
            let Ok(target) = text_of(&value).trim().parse::<f64>() else {
                this.tell("Goal Seek", "The goal has to be a number.");
                return false;
            };
            let goal = match session.read(|document| document.seek_goal(sheet, set, target, changing)) {
                Ok(goal) => goal,
                Err(error) => {
                    this.tell("Goal Seek", &error.to_string());
                    return false;
                }
            };
            this.close_dialog();
            // The result shows in the cells before the user keeps it.
            session.preview(Some(&|workbook| {
                let sheet = workbook.sheet_mut(sheet).ok_or(EditError::NoData)?;
                sheet.cells.set_value(changing, &goal.value.into());
                Ok(())
            }));
            let form = Form::new();
            let found = if goal.is_reached { "found a solution" } else { "may not have found a solution" };
            form.note(&format!("Goal seeking with cell {set} {found}."));
            form.note(&format!("Target value: {target}\nCurrent value: {}", goal.result));
            let back: super::Accept = Rc::new(|this: &Self| {
                if let Some(session) = this.session() {
                    session.preview(None);
                }
                true
            });
            let question = Question::new("Goal Seek Status", form).answer("OK", move |this| {
                let Some(session) = this.session() else {
                    return true;
                };
                session.preview(None);
                let text = goal.value.to_string();
                #[cfg(feature = "macros")]
                session.note(crate::session::Noted::Step(ferroui_spreadsheet_automation::StepDetails::GoalSeek {
                    formula: set,
                    goal: target,
                    changing,
                }));
                session
                    .edit("Goal Seek", None, |workbook| {
                        let entry = ferroui_spreadsheet_core::edit::Entry { text: &text, now: now() };
                        workbook.enter(sheet, &[RangeRef::cell(changing)], changing, entry)
                    })
                    .is_some()
            });
            this.ask(Question { cancelled: Some(back), ..question });
            false
        }))
    }

    /// Asks for the cells that get the values beside a table of results.
    pub fn show_data_table(&self) -> bool {
        let Some((session, sheet, ranges)) = self.target() else {
            return false;
        };
        let Some(range) = ranges.last().copied() else {
            return false;
        };
        drop(session);
        let form = self.picking_form();
        let row = form.range("Row input cell", "");
        let column = form.range("Column input cell", "");
        let first = row.clone();
        self.ask(Question::new("Data Table", form).first(&first).answer("OK", move |this| {
            let Some(session) = this.session() else {
                return true;
            };
            let mut cells = [None, None];
            for (cell, input) in cells.iter_mut().zip([&row, &column]) {
                let text = text_of(input);
                if text.trim().is_empty() {
                    continue;
                }
                match session.range_named(&text) {
                    Some((place, range)) if place == sheet && range.is_single_cell() => *cell = Some(range.start),
                    _ => {
                        this.tell("Data Table", "The input cell reference is not valid.");
                        return false;
                    }
                }
            }
            session.edit("Data Table", None, |workbook| workbook.create_data_table(sheet, range, cells[0], cells[1])).is_some()
        }))
    }

    /// Asks for the column whose changes get subtotals.
    pub fn show_subtotal(&self) -> bool {
        let Some(range) = self.list_range().filter(|range| range.row_count() > 1) else {
            self.tell("Subtotal", "There is no list here.");
            return false;
        };
        let names = column_names(self, range, true);
        let form = Form::new();
        let by = form.choice("At each change in", &names, 0);
        let function = form.choice("Use function", &FUNCTIONS.map(|(name, ..)| name), 0);
        form.note("Add subtotal to:");
        let last = names.len() - 1;
        let columns = form.checks(&names, |index| index == last, 140.0);
        self.ask(Question::new("Subtotal", form).answer("OK", move |this| {
            let (by, function, columns) = (index_of(&by) as u32, FUNCTIONS[index_of(&function)].2, columns.chosen());
            let Some(session) = this.session() else {
                return true;
            };
            let sheet = session.active_sheet();
            session.edit("Subtotal", None, |workbook| workbook.insert_subtotals(sheet, range, by, function, &columns)).is_some()
        }))
    }
}

/// The references of a text with commas between them. Those in quotes belong to names of sheets.
fn split_references(text: &str) -> Vec<String> {
    let mut is_quoted = false;
    let parts = text.split(move |letter: char| {
        is_quoted ^= letter == '\'';
        letter == ',' && !is_quoted
    });
    parts.map(|part| part.trim().to_owned()).filter(|part| !part.is_empty()).collect()
}

fn breaks_of(text: &str) -> Vec<usize> {
    let mut breaks: Vec<usize> = text.split(',').filter_map(|part| part.trim().parse().ok()).filter(|at| *at > 0).collect();
    breaks.sort_unstable();
    breaks.dedup();
    breaks
}

/// Where the columns of texts of a fixed width probably begin: after spaces that all of them have.
fn guess_breaks(lines: &[String]) -> String {
    let lines: Vec<Vec<char>> = lines.iter().filter(|line| !line.is_empty()).map(|line| line.chars().collect()).collect();
    let length = lines.iter().map(Vec::len).max().unwrap_or(0);
    let is_gap = |at: usize| lines.iter().all(|line| line.get(at).is_none_or(|letter| *letter == ' '));
    let breaks = (1..length).filter(|at| is_gap(at - 1) && !is_gap(*at)).map(|at| at.to_string());
    breaks.collect::<Vec<_>>().join(", ")
}

fn format_named(name: &str) -> ColumnFormat {
    match name.trim().to_lowercase().as_str() {
        "text" => ColumnFormat::Text,
        "dmy" => ColumnFormat::DayMonthYear,
        "ymd" => ColumnFormat::YearMonthDay,
        "skip" => ColumnFormat::Skip,
        _ => ColumnFormat::General,
    }
}

/// The first texts as they are split, with the columns below each other.
fn table_text(options: &TextColumns, lines: &[String]) -> String {
    let rows: Vec<Vec<String>> = lines.iter().map(|line| options.split(line)).collect();
    let count = rows.iter().map(Vec::len).max().unwrap_or(0);
    let width =
        |column: usize| rows.iter().filter_map(|row| row.get(column)).map(|text| text.chars().count()).max().unwrap_or(0).min(24);
    let widths: Vec<usize> = (0..count).map(width).collect();
    let line = |row: &Vec<String>| {
        let cells = widths.iter().enumerate().map(|(column, width)| {
            let text: String = row.get(column).map(|text| text.chars().take(24).collect()).unwrap_or_default();
            format!("{text:<width$}")
        });
        cells.collect::<Vec<_>>().join(" │ ").trim_end().to_owned()
    };
    rows.iter().map(line).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_split_as_they_are_shown() {
        let lines = ["Ann  12 x".to_owned(), "Bobby 7 yz".to_owned()];
        assert_eq!(guess_breaks(&lines), "8");
        assert_eq!(breaks_of("8, 3,x,3"), [3, 8]);
        let options = TextColumns { breaks: vec![8], ..TextColumns::default() };
        assert_eq!(table_text(&options, &lines), "Ann  12 │ x\nBobby 7 │ yz");
        assert_eq!(split_references("'a,b'!A1:B2, Sheet2!C3 ,"), ["'a,b'!A1:B2", "Sheet2!C3"]);
    }
}
