//! Commands for pivot tables, and what they work with: the pivot table of the active cell.

mod fields;
mod menus;

pub use fields::PivotFieldList;
pub(super) use menus::show_when;

use super::menus::{commands, Entry};
use super::SpreadsheetEditor;
use crate::charts::object_of;
use crate::commands::EditorCommand;
use crate::editor::dialogs::Question;
use crate::forms::Form;
use ferroui_openxml::Element;
use ferroui_openxml_charts::data::WorkbookData;
use ferroui_openxml_charts::edit::create;
use ferroui_openxml_charts::pivot::{
    can_show_table, names_of, series_of_table, set_shows_buttons, set_table, shows_buttons, table_of,
};
use ferroui_openxml_charts::{ChartKind, Place, Stacking};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef};
use ferroui_spreadsheet_core::drawing::Drawing;
use ferroui_spreadsheet_core::edit::Result;
use ferroui_spreadsheet_core::pivot::{
    AxisField, BaseItem, PivotCache, PivotCondition, PivotFunction, PivotPart, PivotSort, PivotStyleInfo, PivotTable,
    PivotTarget, PivotValue, ShowAs, Subtotals, TopUnit,
};
use ferroui_spreadsheet_core::{EditError, SheetId, Workbook};
use ferroui_spreadsheet_xlsx::DrawingObject;
use std::rc::Rc;
use std::sync::Arc;

/// The pivot table of the active cell, with its records.
#[derive(Clone, Debug)]
pub struct ActivePivot {
    pub sheet: SheetId,
    tables: Arc<Vec<PivotTable>>,
    place: usize,
    pub cache: Arc<PivotCache>,
    /// The field, the item or the value of the active cell.
    pub target: Option<PivotTarget>,
    /// It is the one of the selected chart, and not of the active cell.
    pub is_of_chart: bool,
}

impl ActivePivot {
    fn new(workbook: &Workbook, cell: CellRef) -> Option<Self> {
        let sheet = workbook.active()?;
        let place = sheet.pivots.iter().position(|table| table.contains(cell))?;
        let table = &sheet.pivots[place];
        Some(Self {
            sheet: sheet.id,
            tables: Arc::clone(&sheet.pivots),
            place,
            cache: Arc::clone(workbook.pivot_cache(table.cache)?),
            target: table.target_at(cell),
            is_of_chart: false,
        })
    }

    /// The pivot table that a chart shows, which can be on another worksheet.
    fn of_chart(workbook: &Workbook, drawing: &Drawing) -> Option<Self> {
        let (sheet, table) = table_of(object_of(drawing)?.chart()?.markup()?, workbook)?;
        let tables = Arc::clone(&workbook.sheet(sheet)?.pivots);
        let place = tables.iter().position(|known| known.name == table.name)?;
        let cache = Arc::clone(workbook.pivot_cache(table.cache)?);
        Some(Self { sheet, tables, place, cache, target: None, is_of_chart: true })
    }

    /// The pivot table that commands are for: the one of the selected chart, or of the active cell.
    pub(super) fn current(workbook: &Workbook, drawings: &[u32]) -> Option<Self> {
        let sheet = workbook.active()?;
        let chart = match drawings {
            [id] => sheet.drawings.iter().find(|drawing| drawing.id == *id).and_then(|chart| Self::of_chart(workbook, chart)),
            _ => None,
        };
        chart.or_else(|| Self::new(workbook, sheet.view.active_cell))
    }

    pub fn table(&self) -> &PivotTable {
        &self.tables[self.place]
    }

    /// The field that commands are for, and its item.
    pub fn field(&self) -> Option<(u32, Option<u32>)> {
        match self.target? {
            PivotTarget::Field { field, item } => Some((field, item)),
            PivotTarget::Value(_) => None,
        }
    }

    /// The value field that commands are for.
    pub fn value(&self) -> Option<u32> {
        match self.target? {
            PivotTarget::Value(value) => Some(value),
            PivotTarget::Field { .. } => None,
        }
    }

    /// What the field or the value of the active cell is called.
    pub fn target_name(&self) -> Option<Arc<str>> {
        let table = self.table();
        match self.target? {
            PivotTarget::Field { field, .. } => Some(table.field_name(&self.cache, field).clone()),
            PivotTarget::Value(value) => table.values.get(value as usize).map(|value| value.name.clone()),
        }
    }

    /// Whether a field with items has other fields inside of it.
    pub(super) fn has_inner_field(&self) -> bool {
        let Some((field, _)) = self.field() else { return false };
        let table = self.table();
        [&table.rows, &table.columns].into_iter().any(|axis| {
            let inner = axis.iter().skip_while(|known| **known != AxisField::Field(field)).skip(1);
            inner.into_iter().any(|known| matches!(known, AxisField::Field(_)))
        })
    }
}

/// What is told about a kind of chart for pivot tables that cannot show one.
pub(super) const CANNOT_SHOW: &str =
    "You can't create this chart type with the data inside a PivotTable. Choose a different chart type, or copy the data outside the PivotTable.";

/// A change of a workbook that can take the place of other cells when the user agrees.
type Covering = Rc<dyn Fn(&mut Workbook, bool) -> Result>;

/// The ways to show a value, in the order of the list.
pub(super) const WAYS: [(&str, ShowAs); 15] = [
    ("No Calculation", ShowAs::Normal),
    ("% of Grand Total", ShowAs::PercentOfTotal),
    ("% of Column Total", ShowAs::PercentOfColumn),
    ("% of Row Total", ShowAs::PercentOfRow),
    ("% Of…", ShowAs::PercentOf),
    ("% of Parent Row Total", ShowAs::PercentOfParentRow),
    ("% of Parent Column Total", ShowAs::PercentOfParentColumn),
    ("% of Parent Total…", ShowAs::PercentOfParent),
    ("Difference From…", ShowAs::Difference),
    ("% Difference From…", ShowAs::PercentDifference),
    ("Running Total In…", ShowAs::RunningTotal),
    ("% Running Total In…", ShowAs::PercentRunningTotal),
    ("Rank Smallest to Largest…", ShowAs::RankAscending),
    ("Rank Largest to Smallest…", ShowAs::RankDescending),
    ("Index", ShowAs::Index),
];

/// The functions as their list has them.
pub(super) const FUNCTIONS: [(&str, PivotFunction); 11] = [
    ("Sum", PivotFunction::Sum),
    ("Count", PivotFunction::Count),
    ("Average", PivotFunction::Average),
    ("Max", PivotFunction::Maximum),
    ("Min", PivotFunction::Minimum),
    ("Product", PivotFunction::Product),
    ("Count Numbers", PivotFunction::CountNumbers),
    ("StdDev", PivotFunction::StandardDeviation),
    ("StdDevp", PivotFunction::StandardDeviationOfAll),
    ("Var", PivotFunction::Variance),
    ("Varp", PivotFunction::VarianceOfAll),
];

impl SpreadsheetEditor {
    /// The pivot table of the active cell, if it can be changed.
    pub(super) fn active_pivot(&self) -> Option<ActivePivot> {
        let session = self.session().filter(|_| !self.is_read_only())?;
        let drawings = self.grid().selected_drawings();
        session.read_workbook(|workbook| ActivePivot::current(workbook, &drawings))
    }

    /// Runs an edit that can need more room, and asks before it takes the place of other cells.
    pub(super) fn edit_covering(&self, step: &'static str, edit: impl Fn(&mut Workbook, bool) -> Result + 'static) -> bool {
        self.cover(step, Rc::new(edit))
    }

    fn cover(&self, step: &'static str, edit: Covering) -> bool {
        let Some(session) = self.session().filter(|_| !self.is_read_only()) else {
            return false;
        };
        match session.try_edit(step, None, |workbook| edit(workbook, false)) {
            Ok(()) => {
                self.stay_in_pivot();
                true
            }
            Err(error @ EditError::Occupied) => {
                let form = Form::new();
                form.note(&error.to_string());
                self.ask_above(Question::new("Replace Cells", form).answer("OK", move |this| {
                    let Some(session) = this.session() else { return true };
                    session.edit(step, None, |workbook| edit(workbook, true));
                    this.stay_in_pivot();
                    true
                }));
                false
            }
            Err(error) => {
                session.report(&error);
                false
            }
        }
    }

    /// Goes back to the pivot table that the last change was for when it is not at the active cell
    /// any more, so that its tools stay.
    pub(super) fn stay_in_pivot(&self) {
        let (Some(session), Some((sheet, name))) = (self.session(), self.last_pivot.borrow().clone()) else { return };
        if session.active_sheet() != sheet || self.active_pivot().is_some_and(|pivot| pivot.is_of_chart) {
            return;
        }
        let start = session.read_workbook(|workbook| {
            let (table, _) = workbook.pivot(sheet, &name)?;
            let active = workbook.active()?.view.active_cell;
            (!table.contains(active)).then(|| table.whole_range().start)
        });
        if let Some(start) = start {
            session.select(&[RangeRef::cell(start)], start);
        }
    }

    /// Changes the pivot table of the active cell.
    pub(super) fn change_pivot(
        &self,
        step: &'static str,
        change: impl Fn(&mut PivotTable, &PivotCache) -> Result + 'static,
    ) -> bool {
        let Some((session, pivot)) = self.session().zip(self.active_pivot()) else {
            return false;
        };
        let (sheet, name, environment) = (pivot.sheet, pivot.table().name.clone(), session.environment());
        *self.last_pivot.borrow_mut() = Some((sheet, name.clone()));
        self.edit_covering(step, move |workbook, covers| {
            workbook.change_pivot(sheet, &name, covers, &environment, |table, cache| change(table, cache))
        })
    }

    /// Changes each field of the pivot table.
    fn change_fields(
        &self,
        step: &'static str,
        change: impl Fn(&mut ferroui_spreadsheet_core::pivot::PivotField) + 'static,
    ) -> bool {
        self.change_pivot(step, move |table, _| {
            table.fields.iter_mut().for_each(&change);
            Ok(())
        })
    }

    /// Changes how the pivot table of the active cell looks.
    pub(crate) fn change_pivot_style(&self, change: impl FnOnce(&mut PivotStyleInfo)) -> bool {
        let Some((session, pivot)) = self.session().zip(self.active_pivot()) else {
            return false;
        };
        let mut style = pivot.table().style.clone();
        change(&mut style);
        session
            .edit("PivotTable Style", None, |workbook| workbook.set_pivot_style(pivot.sheet, &pivot.table().name, style.clone()))
            .is_some()
    }

    /// Opens or closes the item of a cell.
    pub(super) fn toggle_pivot_item(&self, cell: CellRef) -> bool {
        let Some(session) = self.session() else { return false };
        session.select(&[RangeRef::cell(cell)], cell);
        let is_collapsed = self.active_pivot().and_then(|pivot| {
            let (field, item) = pivot.field()?;
            Some(pivot.table().fields.get(field as usize)?.items.get(item? as usize)?.is_collapsed)
        });
        is_collapsed.is_some_and(|is_collapsed| self.collapse_item(!is_collapsed))
    }

    fn collapse_item(&self, is_collapsed: bool) -> bool {
        let Some((field, Some(item))) = self.active_pivot().and_then(|pivot| pivot.field()) else {
            return false;
        };
        self.change_pivot(if is_collapsed { "Collapse" } else { "Expand" }, move |table, _| {
            if let Some(item) = table.fields[field as usize].items.get_mut(item as usize) {
                item.is_collapsed = is_collapsed;
            }
            Ok(())
        })
    }

    fn collapse_field(&self, is_collapsed: bool) -> bool {
        let Some((field, _)) = self.active_pivot().and_then(|pivot| pivot.field()) else {
            return false;
        };
        self.change_pivot(if is_collapsed { "Collapse Field" } else { "Expand Field" }, move |table, _| {
            table.set_collapsed(field, is_collapsed);
            Ok(())
        })
    }

    /// Sorts the field of the active cell, or by the totals of its value.
    pub(super) fn sort_pivot(&self, is_descending: bool) -> bool {
        let Some(pivot) = self.active_pivot() else { return false };
        let sort = if is_descending { PivotSort::Descending } else { PivotSort::Ascending };
        let (field, by) = match pivot.target {
            Some(PivotTarget::Field { field, .. }) => (field, None),
            Some(PivotTarget::Value(value)) => {
                match self.session().and_then(|session| sorted_field(&pivot, session.active_cell())) {
                    Some(field) => (field, Some(value)),
                    None => return false,
                }
            }
            None => return false,
        };
        self.change_pivot("Sort", move |table, _| {
            let field = &mut table.fields[field as usize];
            (field.sort, field.sort_by) = (sort, by);
            Ok(())
        })
    }

    /// Groups what is selected: several items go into a new group, and the dates or the numbers of a
    /// field are asked about.
    pub(super) fn group_pivot(&self, is_grouped: bool) -> bool {
        let Some((session, pivot)) = self.session().zip(self.active_pivot()) else {
            return false;
        };
        let Some((field, _)) = pivot.field() else {
            session.report(&EditError::Invalid("Cannot group that selection."));
            return false;
        };
        let (sheet, name, environment) = (pivot.sheet, pivot.table().name.clone(), session.environment());
        *self.last_pivot.borrow_mut() = Some((sheet, name.clone()));
        if !is_grouped {
            let done = session.edit("Ungroup", None, |workbook| workbook.ungroup_pivot_field(sheet, &name, field, &environment));
            self.stay_in_pivot();
            return done.is_some();
        }
        let mut items: Vec<u32> = Vec::new();
        for cell in session
            .selection()
            .iter()
            .filter_map(|range| range.intersection(&pivot.table().range))
            .flat_map(|range| range.cells().collect::<Vec<_>>())
        {
            match pivot.table().target_at(cell) {
                Some(PivotTarget::Field { field: own, item: Some(item) }) if own == field && !items.contains(&item) => {
                    items.push(item)
                }
                _ => {}
            }
        }
        let source = &pivot.cache.fields[field as usize];
        let base = source.group.as_ref().map_or(source, |group| &pivot.cache.fields[group.base as usize]);
        let is_ordered = base.values.iter().all(|value| value.number().is_some() || *value == PivotValue::Blank)
            && !matches!(&source.group, Some(group) if matches!(group.kind, ferroui_spreadsheet_core::pivot::GroupKind::Items(_)));
        if items.len() > 1 || !is_ordered {
            let done =
                session.edit("Group", None, |workbook| workbook.group_pivot_items(sheet, &name, field, &items, &environment));
            self.stay_in_pivot();
            return done.is_some();
        }
        self.show_pivot_group(&pivot, field)
    }

    /// Puts the records of a value on a new worksheet.
    pub(super) fn show_pivot_details(&self) -> bool {
        let Some((session, pivot)) = self.session().zip(self.active_pivot()) else {
            return false;
        };
        let (cell, environment) = (session.active_cell(), session.environment());
        let done = session.edit("Show Details", None, |workbook| {
            let sheet = workbook.show_pivot_records(pivot.sheet, cell, &environment)?;
            if let Some(used) = workbook.sheet(sheet).and_then(|sheet| sheet.cells.used_range()) {
                let (columns, rows) = (used.start.column..=used.end.column, used.start.row..=used.end.row);
                session.fitter().auto_fit_columns(workbook, &environment, sheet, columns, rows);
            }
            Ok(())
        });
        done.is_some()
    }

    /// Whether the selected chart has the buttons of its fields; `None` for one of no pivot table.
    pub(super) fn shows_chart_buttons(&self) -> Option<bool> {
        let [id] = self.grid().selected_drawings()[..] else { return None };
        let shows = |drawing: &Drawing| {
            let markup = object_of(drawing)?.chart()?.markup()?;
            names_of(markup).map(|_| shows_buttons(markup))
        };
        let drawing =
            |sheet: &ferroui_spreadsheet_core::Worksheet| sheet.drawings.iter().find(|known| known.id == id).and_then(shows);
        self.session()?.read_sheet(|_, sheet| drawing(sheet)).flatten()
    }

    /// A chart that shows the pivot table of the active cell, or of the selected chart, and follows it.
    pub(super) fn pivot_chart(&self, kind: ChartKind) -> Option<Element> {
        let (session, pivot) = self.session().zip(self.active_pivot())?;
        let environment = session.environment();
        let book = session.path().and_then(|path| Some(path.file_name()?.to_string_lossy().into_owned()));
        Some(session.read_workbook(|workbook| {
            let data = WorkbookData { workbook, environment: &environment, sheet: pivot.sheet };
            let mut space = create(kind, &series_of_table(data, pivot.sheet, pivot.table()), Place::Worksheet, workbook.dates);
            let sheet = workbook.sheet(pivot.sheet).map(|sheet| sheet.name.clone()).unwrap_or_default();
            set_table(&mut space, book.as_deref().unwrap_or("Book1.xlsx"), &sheet, &pivot.table().name);
            set_shows_buttons(&mut space, true);
            space
        }))
    }

    /// Inserts a chart that shows the pivot table of the active cell.
    pub fn insert_pivot_chart(&self, kind: ChartKind) -> bool {
        if !can_show_table(kind) {
            self.tell("Insert Chart", CANNOT_SHOW);
            return false;
        }
        let Some(space) = self.pivot_chart(kind) else { return false };
        self.insert_object("Insert PivotChart", "Chart", DrawingObject::of_chart(space), (4_572_000, 2_743_200))
    }

    fn refresh_pivots(&self, all: bool) -> bool {
        let Some(session) = self.session() else { return false };
        let environment = session.environment();
        let Some(pivot) = self.active_pivot().filter(|_| !all) else {
            return self.edit_covering("Refresh All", move |workbook, covers| workbook.refresh_pivots(covers, &environment));
        };
        let (sheet, name) = (pivot.sheet, pivot.table().name.clone());
        *self.last_pivot.borrow_mut() = Some((sheet, name.clone()));
        self.edit_covering("Refresh", move |workbook, covers| workbook.refresh_pivot(sheet, &name, covers, &environment))
    }

    /// Does what a command for pivot tables says; `None` for another command, and for one that is for
    /// the cells of a worksheet when the active cell is in no pivot table.
    pub(super) fn run_for_pivot(&self, command: EditorCommand) -> Option<bool> {
        use EditorCommand as C;
        if command == C::InsertPivotTable {
            return Some(self.show_insert_pivot(false));
        }
        if command == C::RefreshAll {
            return Some(self.refresh_pivots(true));
        }
        let pivot = self.active_pivot();
        if command == C::InsertPivotChart {
            let kind = ChartKind::Column(Stacking::None);
            return Some(if pivot.is_some() { self.insert_pivot_chart(kind) } else { self.show_insert_pivot(true) });
        }
        let pivot = pivot?;
        let form = |is_compact: bool, is_outline: bool| {
            self.change_pivot("Report Layout", move |table, _| {
                table.set_form(is_compact, is_outline);
                Ok(())
            })
        };
        let subtotals = |subtotals: Subtotals, is_on_top: bool| {
            self.change_fields("Subtotals", move |field| {
                (field.subtotals, field.subtotals_on_top) = (subtotals.clone(), is_on_top);
            })
        };
        let totals = |rows: bool, columns: bool| {
            self.change_pivot("Grand Totals", move |table, _| {
                // The totals of the rows are in a column.
                (table.options.has_total_column, table.options.has_total_row) = (rows, columns);
                Ok(())
            })
        };
        Some(match command {
            C::SortAscending | C::SortDescending => self.sort_pivot(command == C::SortDescending),
            C::CustomSort => {
                let cell = self.session()?.active_cell();
                let field = pivot.field().map(|(field, _)| field).or_else(|| sorted_field(&pivot, cell));
                field.is_some_and(|field| self.show_pivot_sort(field))
            }
            C::GroupCells | C::UngroupCells => self.group_pivot(command == C::GroupCells),
            C::ExpandItem | C::ShowDetail => self.collapse_item(false),
            C::CollapseItem | C::HideDetail => self.collapse_item(true),
            C::ExpandField | C::CollapseField => self.collapse_field(command == C::CollapseField),
            C::PivotFields => {
                self.set_shows_pivot_fields(!self.shows_pivot_fields());
                true
            }
            C::PivotQueries => {
                let grid = self.grid();
                grid.set_writes_pivot_queries(!grid.writes_pivot_queries());
                true
            }
            C::PivotFieldButtons => {
                let is_shown = self.shows_chart_buttons() == Some(true);
                self.change_chart("Field Buttons", |editor| editor.show_field_buttons(!is_shown))
            }
            C::SwitchRowsAndColumns if pivot.is_of_chart => self.change_pivot("Switch Row/Column", |table, _| {
                std::mem::swap(&mut table.rows, &mut table.columns);
                Ok(())
            }),
            C::PivotButtons => self.change_pivot("Buttons", |table, _| {
                table.options.has_expand_buttons = !table.options.has_expand_buttons;
                Ok(())
            }),
            C::PivotHeaders => self.change_pivot("Field Headers", |table, _| {
                table.options.has_headers = !table.options.has_headers;
                Ok(())
            }),
            C::PivotFieldSettings => match pivot.target? {
                PivotTarget::Field { field, .. } => self.show_field_settings(field),
                PivotTarget::Value(value) => self.show_value_settings(value, 0),
            },
            C::RefreshPivot => self.refresh_pivots(false),
            C::ChangePivotSource => self.show_pivot_source(),
            C::ClearPivot => self.change_pivot("Clear PivotTable", |table, _| {
                table.clear_fields();
                Ok(())
            }),
            C::ClearPivotFilters | C::ClearFilter => self.change_pivot("Clear Filters", |table, _| {
                table.clear_filters();
                Ok(())
            }),
            C::SelectPivot => {
                let range = pivot.table().whole_range();
                self.session()?.select(&[range], range.start);
                true
            }
            C::MovePivot => self.show_move_pivot(),
            C::DeletePivot => {
                let name = pivot.table().name.clone();
                self.session()?.edit("Delete PivotTable", None, |workbook| workbook.remove_pivot(pivot.sheet, &name)).is_some()
            }
            C::CalculatedField => self.show_calculated_field(),
            C::PivotOptions => self.show_pivot_options(),
            C::PivotDetails => self.show_pivot_details(),
            C::NoSubtotals => subtotals(Subtotals::None, true),
            C::SubtotalsAtBottom => subtotals(Subtotals::Automatic, false),
            C::SubtotalsAtTop => subtotals(Subtotals::Automatic, true),
            C::NoGrandTotals => totals(false, false),
            C::GrandTotals => totals(true, true),
            C::GrandTotalsOfRows => totals(true, false),
            C::GrandTotalsOfColumns => totals(false, true),
            C::CompactForm => form(true, true),
            C::OutlineForm => form(false, true),
            C::TabularForm => form(false, false),
            C::RepeatItemLabels => self.change_fields("Repeat Labels", |field| field.repeats_labels = true),
            C::DoNotRepeatItemLabels => self.change_fields("Repeat Labels", |field| field.repeats_labels = false),
            C::InsertBlankRows => self.change_fields("Blank Rows", |field| field.has_blank_rows = true),
            C::RemoveBlankRows => self.change_fields("Blank Rows", |field| field.has_blank_rows = false),
            C::PivotRowHeaders => self.change_pivot_style(|style| style.row_headers = !style.row_headers),
            C::PivotColumnHeaders => self.change_pivot_style(|style| style.column_headers = !style.column_headers),
            C::PivotBandedRows => self.change_pivot_style(|style| style.row_stripes = !style.row_stripes),
            C::PivotBandedColumns => self.change_pivot_style(|style| style.column_stripes = !style.column_stripes),
            _ => return None,
        })
    }

    /// The items for the functions of a value.
    pub(crate) fn summarize_menu(&self) -> Vec<Entry> {
        let Some(pivot) = self.active_pivot() else { return Vec::new() };
        let Some((place, value)) = pivot.value().and_then(|at| Some((at, pivot.table().values.get(at as usize)?))) else {
            return Vec::new();
        };
        let first = FUNCTIONS.iter().take(6);
        let mut entries: Vec<Entry> = first
            .map(|(name, function)| {
                let function = *function;
                Entry::other((*name).to_owned(), value.function == function, move |editor: &Self| {
                    editor.change_pivot("Summarize Values", move |table, cache| {
                        table.set_function(cache, place as usize, function);
                        Ok(())
                    })
                })
            })
            .collect();
        entries.push(Entry::Line);
        entries
            .push(Entry::other("More Options…".to_owned(), false, move |editor: &Self| editor.show_value_settings(place, 0)));
        entries
    }

    /// The items for what a value is shown beside.
    pub(crate) fn show_as_menu(&self) -> Vec<Entry> {
        let Some(pivot) = self.active_pivot() else { return Vec::new() };
        let Some((place, value)) = pivot.value().and_then(|at| Some((at, pivot.table().values.get(at as usize)?))) else {
            return Vec::new();
        };
        let entry = |(name, way): &(&str, ShowAs)| {
            let (way, asks) = (*way, name.ends_with('…'));
            Entry::other((*name).to_owned(), value.show_as == way, move |editor: &Self| {
                if asks {
                    return editor.show_base_question(place, way);
                }
                editor.change_pivot("Show Values As", move |table, _| {
                    table.set_show_as(place as usize, way, (0, BaseItem::Previous));
                    Ok(())
                })
            })
        };
        let mut entries: Vec<Entry> = WAYS.iter().map(entry).collect();
        entries.push(Entry::Line);
        entries
            .push(Entry::other("More Options…".to_owned(), false, move |editor: &Self| editor.show_value_settings(place, 1)));
        entries
    }

    /// The items that move one item, a field or a value among the others.
    fn move_menu(pivot: &ActivePivot) -> Vec<Entry> {
        let table = pivot.table();
        let mut entries = Vec::new();
        if let Some((field, Some(item))) = pivot.field().filter(|(field, _)| table.pages.iter().all(|page| page.field != *field))
        {
            let known = &table.fields[field as usize];
            let Some(own) = known.items.get(item as usize) else { return entries };
            let text = table.item_text(&pivot.cache, field, own, ferroui_spreadsheet_core::DateSystem::Date1900);
            // Only what shows counts as a step.
            let is_shown = |at: &usize| !known.items[*at].is_hidden;
            let before = (0..item as usize).rev().find(is_shown);
            let after = (item as usize + 1..known.items.len()).find(is_shown);
            let steps = [
                ("to Beginning", before.map(|_| 0)),
                ("Up", before),
                ("Down", after),
                ("to End", after.map(|_| known.items.len() - 1)),
            ];
            for (name, to) in steps {
                let Some(to) = to else { continue };
                entries.push(Entry::other(format!("Move \"{text}\" {name}"), false, move |editor: &Self| {
                    editor.change_pivot("Move Item", move |table, _| {
                        table.move_item(field, item, to as u32);
                        Ok(())
                    })
                }));
            }
        }
        entries
    }

    /// The menu of a cell of a pivot table.
    pub(super) fn pivot_menu(&self, pivot: &ActivePivot) -> Vec<Entry> {
        use EditorCommand as C;
        let table = pivot.table();
        let name = pivot.target_name();
        let sort = commands(&[C::SortAscending, C::SortDescending]);
        let mut entries = commands(&[C::Copy, C::FormatCells]);
        if let Some(value) = pivot.value() {
            entries
                .push(Entry::other("Number Format…".to_owned(), false, move |editor: &Self| editor.show_value_format(value)));
        }
        entries.push(C::RefreshPivot.into());
        entries.push(Entry::Line);
        let is_page = pivot.field().is_some_and(|(field, _)| table.pages.iter().any(|page| page.field == field));
        match pivot.target {
            Some(PivotTarget::Field { field, item }) if !is_page => {
                let mut sort = sort;
                sort.push(Entry::other("More Sort Options…".to_owned(), false, move |editor: &Self| {
                    editor.show_pivot_sort(field)
                }));
                entries.push(Entry::Menu("Sort", sort));
                entries.push(Entry::Menu("Filter", self.pivot_filter_menu(pivot, field, item)));
                entries.push(Entry::Line);
                if pivot.has_inner_field() {
                    let has_subtotals = table.fields[field as usize].subtotals != Subtotals::None;
                    let text = format!("Subtotal \"{}\"", name.as_deref().unwrap_or_default());
                    entries.push(Entry::other(text, has_subtotals, move |editor: &Self| {
                        editor.change_pivot("Subtotal", move |table, _| {
                            let field = &mut table.fields[field as usize];
                            field.subtotals = if has_subtotals { Subtotals::None } else { Subtotals::Automatic };
                            Ok(())
                        })
                    }));
                    let open = commands(&[C::ExpandItem, C::CollapseItem]).into_iter().chain([Entry::Line]);
                    let all = commands(&[C::ExpandField, C::CollapseField]);
                    entries.push(Entry::Menu("Expand/Collapse", open.chain(all).collect()));
                }
                entries.extend(commands(&[C::GroupCells, C::UngroupCells]));
                let moves = Self::move_menu(pivot);
                if !moves.is_empty() {
                    entries.push(Entry::Menu("Move", moves));
                }
            }
            Some(PivotTarget::Value(_)) => {
                entries.push(Entry::Menu("Sort", sort));
                entries.push(Entry::Line);
                entries.push(Entry::Menu("Summarize Values By", self.summarize_menu()));
                entries.push(Entry::Menu("Show Values As", self.show_as_menu()));
                entries.push(C::PivotDetails.into());
            }
            _ => {}
        }
        entries.push(Entry::Line);
        if let (Some(target), Some(name)) = (pivot.target, name) {
            entries.push(Entry::other(format!("Remove \"{name}\""), false, move |editor: &Self| {
                editor.change_pivot("Remove Field", move |table, _| {
                    match target {
                        PivotTarget::Field { field, .. } => table.remove_from_axis(field),
                        PivotTarget::Value(value) => table.remove_value(value as usize),
                    }
                    Ok(())
                })
            }));
            entries.push(C::PivotFieldSettings.into());
        }
        entries.extend(commands(&[C::PivotOptions, C::PivotFields]));
        entries
    }

    /// The filters of a field, for the menu of one of its items.
    fn pivot_filter_menu(&self, pivot: &ActivePivot, field: u32, item: Option<u32>) -> Vec<Entry> {
        let table = pivot.table();
        let (is_filtered, _) = (table.filters.iter().any(|filter| filter.field == field), ());
        let has_hidden = table.fields[field as usize].has_hidden_items();
        let mut entries = Vec::new();
        if is_filtered || has_hidden {
            entries.push(Entry::other("Clear Filter".to_owned(), false, move |editor: &Self| editor.clear_field_filter(field)));
            entries.push(Entry::Line);
        }
        if let Some(item) = item {
            for (name, keeps) in [("Keep Only Selected Items", true), ("Hide Selected Items", false)] {
                entries.push(Entry::other(name.to_owned(), false, move |editor: &Self| {
                    let chosen = editor.selected_items(field);
                    let is_chosen = move |at: u32| at == item || chosen.contains(&at);
                    editor.change_pivot("Filter", move |table, _| {
                        let items = &mut table.fields[field as usize].items;
                        for (at, item) in items.iter_mut().enumerate() {
                            item.is_hidden |= is_chosen(at as u32) != keeps;
                        }
                        if items.iter().all(|item| item.is_hidden) {
                            return Err(EditError::Invalid("At least one item of a field has to be visible."));
                        }
                        Ok(())
                    })
                }));
            }
        }
        if !table.values.is_empty() {
            entries.push(Entry::other("Top 10…".to_owned(), false, move |editor: &Self| editor.show_pivot_top(field)));
            entries.push(Entry::other("Value Filters…".to_owned(), false, move |editor: &Self| {
                editor.show_value_filter(field, 0)
            }));
        }
        entries.push(Entry::other("Label Filters…".to_owned(), false, move |editor: &Self| editor.show_label_filter(field, 0)));
        entries
    }

    /// The items of a field that are selected.
    fn selected_items(&self, field: u32) -> Vec<u32> {
        let Some((session, pivot)) = self.session().zip(self.active_pivot()) else {
            return Vec::new();
        };
        let ranges = session.selection();
        let ranges = ranges.iter().filter_map(|range| range.intersection(&pivot.table().range));
        let cells = ranges.flat_map(|range| range.cells().collect::<Vec<_>>());
        let item = |cell: CellRef| match pivot.table().target_at(cell)? {
            PivotTarget::Field { field: own, item } if own == field => item,
            _ => None,
        };
        cells.filter_map(item).collect()
    }

    pub(super) fn clear_field_filter(&self, field: u32) -> bool {
        self.change_pivot("Clear Filter", move |table, _| {
            table.set_filter(field, None);
            table.fields[field as usize].items.iter_mut().for_each(|item| item.is_hidden = false);
            table.pages.iter_mut().filter(|page| page.field == field).for_each(|page| page.item = None);
            Ok(())
        })
    }

    pub(super) fn filter_pivot(&self, field: u32, condition: PivotCondition) -> bool {
        self.change_pivot("Filter", move |table, _| {
            // A field has one filter.
            table.fields[field as usize].items.iter_mut().for_each(|item| item.is_hidden = false);
            table.set_filter(field, None);
            table.set_filter(field, Some(condition.clone()));
            Ok(())
        })
    }
}

/// The field whose items a sort by a value is for: the one of the row that the value is in, or of its
/// column for a value in the row of the grand totals.
fn sorted_field(pivot: &ActivePivot, cell: CellRef) -> Option<u32> {
    let table = pivot.table();
    let fields = |is_rows: bool, path: usize| {
        let axis = if is_rows { &table.rows } else { &table.columns };
        let own = axis.iter().take(path).rev().find_map(|field| match field {
            AxisField::Field(field) => Some(*field),
            AxisField::Values => None,
        });
        own
    };
    let PivotPart::Value { row, column } = table.part_at(cell)? else {
        // The name of a value sorts the innermost field of the rows.
        return fields(true, usize::MAX).or_else(|| fields(false, usize::MAX));
    };
    let (row, column) = (table.row_lines.get(row as usize)?, table.column_lines.get(column as usize)?);
    fields(true, row.path.len()).or_else(|| fields(false, column.path.len()))
}

/// What a list of the first items counts.
pub(super) const UNITS: [(&str, TopUnit); 3] = [("Items", TopUnit::Items), ("Percent", TopUnit::Percent), ("Sum", TopUnit::Sum)];
