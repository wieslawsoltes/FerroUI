//! A worksheet: its cells, its rows and columns, and everything that is attached to them.

use crate::address::{CellRef, RangeRef, MAX_COLUMNS, MAX_ROWS};
use crate::conditional::ConditionalFormat;
use crate::drawing::{Drawing, Sparkline};
use crate::filter::{AutoFilter, Table};
use crate::formula::StructureChange;
use crate::page::PageSetup;
use crate::problems::IgnoredProblems;
use crate::store::{CellStore, StyleId};
use crate::style::{Color, Font};
use crate::validation::DataValidation;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Names a worksheet for as long as the workbook is open, wherever it moves and whatever it is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SheetId(pub u32);

/// A part of a text with one font. The runs of a text follow each other and cover all of it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TextRun {
    /// In bytes of the text.
    pub length: u32,
    /// `None` for the font of the cell.
    pub font: Option<Arc<Font>>,
}

/// A text with the fonts of its parts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RichText {
    pub text: Arc<str>,
    pub runs: Option<Arc<[TextRun]>>,
}

impl RichText {
    /// Puts a text in the place of a part, which is in bytes. It takes the font of the first
    /// character that was there.
    pub fn replace(&mut self, range: std::ops::Range<usize>, new: &str) {
        let (Some(before), Some(after)) = (self.text.get(..range.start), self.text.get(range.end.max(range.start)..)) else {
            return;
        };
        let text = format!("{before}{new}{after}");
        if let Some(runs) = &self.runs {
            let (mut at, mut is_written) = (0, false);
            let mut changed = Vec::new();
            for run in runs.iter() {
                let end = at + run.length as usize;
                let inside = end.min(range.end).saturating_sub(at.max(range.start));
                let mut length = end - at - inside;
                if !is_written && (at..end).contains(&range.start) {
                    length += new.len();
                    is_written = true;
                }
                if length > 0 {
                    changed.push(TextRun { length: length as u32, font: run.font.clone() });
                }
                at = end;
            }
            if let Some(last) = changed.last_mut().filter(|_| !is_written) {
                last.length += new.len() as u32;
            }
            self.runs = Some(changed.into());
        }
        self.text = text.into();
    }
}

impl From<&str> for RichText {
    fn from(text: &str) -> Self {
        Self { text: text.into(), runs: None }
    }
}

/// What a row or a column has beside its cells.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AxisEntry {
    /// The width of a column in characters, or the height of a row in points; `None` for the default.
    pub size: Option<f64>,
    /// The size was set by hand and does not follow the content.
    pub is_custom_size: bool,
    pub is_hidden: bool,
    /// The groups it is in, up to 7.
    pub outline_level: u8,
    /// The group that ends at this row or column is collapsed.
    pub is_collapsed: bool,
    /// The format of its cells that have none of their own.
    pub style: Option<StyleId>,
}

/// The width of the widest digit of the normal font in pixels, which the widths of columns count in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DigitWidth(pub f64);

impl Default for DigitWidth {
    /// That of Calibri and Aptos with 11 points.
    fn default() -> Self {
        Self(7.0)
    }
}

impl DigitWidth {
    fn digit(self) -> f64 {
        self.0.max(1.0)
    }

    /// The pixels of a column, from its width in characters with the padding, as a file has it.
    pub fn column_pixels(self, width: f64) -> f64 {
        let digit = self.digit();
        ((256.0 * width.clamp(0.0, 255.0) + (128.0 / digit).trunc()) / 256.0 * digit).trunc()
    }

    /// The width in characters of a column that is so many pixels wide.
    pub fn column_width(self, pixels: f64) -> f64 {
        (pixels.max(0.0) / self.digit() * 256.0).round() / 256.0
    }

    /// The width as the dialog of Excel shows it: without the padding of five pixels.
    pub fn shown_width(self, width: f64) -> f64 {
        let (digit, pixels) = (self.digit(), self.column_pixels(width));
        let characters = if pixels < digit + 5.0 { pixels / (digit + 5.0) } else { (pixels - 5.0) / digit };
        (characters * 100.0 + 0.5).trunc() / 100.0
    }

    /// The width with its padding, from the one a person types into the dialog.
    pub fn width_of_shown(self, shown: f64) -> f64 {
        let digit = self.digit();
        let pixels = if shown < 1.0 { shown * (digit + 5.0) } else { shown * digit + 5.0 };
        self.column_width(pixels.round())
    }
}

/// The rows or the columns of a worksheet that are not as all others. Neighbours that are equal
/// share an entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    /// The size of a row or a column without one.
    pub default_size: f64,
    /// Rows and columns are hidden unless an entry shows them.
    pub is_hidden_by_default: bool,
    /// By the first index: the last index and what they have.
    spans: BTreeMap<u32, (u32, AxisEntry)>,
}

impl Axis {
    pub const fn new(default_size: f64) -> Self {
        Self { default_size, is_hidden_by_default: false, spans: BTreeMap::new() }
    }

    pub fn get(&self, index: u32) -> AxisEntry {
        self.spans
            .range(..=index)
            .next_back()
            .filter(|(_, (last, _))| index <= *last)
            .map_or_else(|| AxisEntry { is_hidden: self.is_hidden_by_default, ..Default::default() }, |(_, (_, entry))| *entry)
    }

    /// The size, which is 0 when it is hidden.
    pub fn size(&self, index: u32) -> f64 {
        let entry = self.get(index);
        if entry.is_hidden {
            0.0
        } else {
            entry.size.unwrap_or(self.default_size)
        }
    }

    /// Changes a span of rows or columns.
    pub fn change(&mut self, first: u32, last: u32, mut change: impl FnMut(&mut AxisEntry)) {
        let mut next = first;
        let mut changed = Vec::new();
        for (from, to, entry) in self.cut(first, last) {
            if next < from {
                changed.push((next, from - 1, AxisEntry { is_hidden: self.is_hidden_by_default, ..Default::default() }));
            }
            changed.push((from, to, entry));
            next = to + 1;
        }
        if next <= last {
            changed.push((next, last, AxisEntry { is_hidden: self.is_hidden_by_default, ..Default::default() }));
        }
        for (from, to, mut entry) in changed {
            change(&mut entry);
            self.put(from, to, entry);
        }
    }

    /// Replaces the entries of a span.
    pub fn set(&mut self, first: u32, last: u32, entry: AxisEntry) {
        self.cut(first, last);
        self.put(first, last, entry);
    }

    /// Takes the entries of a span out.
    fn cut(&mut self, first: u32, last: u32) -> Vec<(u32, u32, AxisEntry)> {
        let begin =
            self.spans.range(..first).next_back().filter(|(_, (end, _))| *end >= first).map_or(first, |(&begin, _)| begin);
        let found: Vec<_> = self.spans.range(begin..=last).map(|(&from, &(to, entry))| (from, to, entry)).collect();
        for &(from, to, entry) in &found {
            self.spans.remove(&from);
            if from < first {
                self.spans.insert(from, (first - 1, entry));
            }
            if to > last {
                self.spans.insert(last + 1, (to, entry));
            }
        }
        found.into_iter().map(|(from, to, entry)| (from.max(first), to.min(last), entry)).collect()
    }

    /// Adds an entry where there is none, joined with equal neighbours.
    fn put(&mut self, mut first: u32, mut last: u32, entry: AxisEntry) {
        if entry == (AxisEntry { is_hidden: self.is_hidden_by_default, ..Default::default() }) {
            return;
        }
        if let Some((&from, _)) =
            self.spans.range(..first).next_back().filter(|(_, (to, before))| to + 1 == first && *before == entry)
        {
            self.spans.remove(&from);
            first = from;
        }
        if let Some((to, _)) = self.spans.get(&(last + 1)).filter(|(_, after)| *after == entry).copied() {
            self.spans.remove(&(last + 1));
            last = to;
        }
        self.spans.insert(first, (last, entry));
    }

    /// The spans with entries, from the first on.
    pub fn spans(&self) -> impl DoubleEndedIterator<Item = (u32, u32, &AxisEntry)> {
        self.spans.iter().map(|(&first, (last, entry))| (first, *last, entry))
    }

    /// The spans with entries that touch `first` to `last`.
    pub fn spans_in(&self, first: u32, last: u32) -> impl Iterator<Item = (u32, u32, &AxisEntry)> {
        let begin = self.spans.range(..=first).next_back().map_or(first, |(&begin, _)| begin);
        self.spans.range(begin..=last).filter(move |(_, (to, _))| *to >= first).map(|(&from, (to, entry))| (from, *to, entry))
    }

    /// The nearest index from `index` on, in the direction of `step`, that is not hidden.
    pub fn next_visible(&self, index: u32, step: i32, count: u32) -> Option<u32> {
        let mut index = i64::from(index);
        while (0..i64::from(count)).contains(&index) {
            if !self.get(index as u32).is_hidden {
                return Some(index as u32);
            }
            index += i64::from(step);
        }
        None
    }

    fn insert(&mut self, at: u32, count: u32, limit: u32) {
        // Inserted rows and columns look like the one before them.
        let before = at.checked_sub(1).map(|before| self.get(before)).unwrap_or_default();
        let moved = self.cut(at, limit - 1);
        for (first, last, entry) in moved {
            if let Some(first) = first.checked_add(count).filter(|&first| first < limit) {
                self.put(first, last.saturating_add(count).min(limit - 1), entry);
            }
        }
        let entry = AxisEntry { is_hidden: self.is_hidden_by_default, is_collapsed: false, ..before };
        self.put(at, at.saturating_add(count).min(limit) - 1, entry);
    }

    fn delete(&mut self, at: u32, count: u32, limit: u32) {
        let end = at.saturating_add(count).min(limit);
        self.cut(at, end - 1);
        if end < limit {
            for (first, last, entry) in self.cut(end, limit - 1) {
                self.put(first - count, last - count, entry);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Visibility {
    #[default]
    Visible,
    Hidden,
    /// Hidden, and the list of hidden worksheets does not show it.
    VeryHidden,
}

/// What a tab of the workbook holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SheetKind {
    #[default]
    Worksheet,
    /// A chart that fills the window: the only one of the drawings. There are no cells.
    Chart,
    /// A sheet of Excel 4 macros or a dialog of Excel 5, which files keep and nothing shows.
    Other,
}

/// A hyperlink on a range of cells.
#[derive(Clone, Debug, PartialEq)]
pub struct Hyperlink {
    pub range: RangeRef,
    /// An address outside of the workbook.
    pub target: Option<Arc<str>>,
    /// A place in the workbook (`Sheet1!A1` or a name), or the part after `#` of the target.
    pub location: Option<Arc<str>>,
    pub tooltip: Option<Arc<str>>,
    pub display: Option<Arc<str>>,
}

/// An entry of a conversation at a cell.
#[derive(Clone, Debug, PartialEq)]
pub struct ThreadEntry {
    /// The identifiers of the file, `{...}`.
    pub id: Arc<str>,
    pub author: Arc<str>,
    /// As `2026-03-01T12:30:00.00`.
    pub time: Arc<str>,
    pub text: Arc<str>,
}

/// A note, or a conversation of comments, at a cell.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Comment {
    pub author: Arc<str>,
    pub text: RichText,
    /// The note stays on the worksheet and does not wait for the pointer.
    pub is_visible: bool,
    /// The offset from the cell and the size of the note in points, where it was moved.
    pub bounds: Option<[f64; 4]>,
    /// The comments of a conversation; empty for a note.
    pub thread: Vec<ThreadEntry>,
    pub is_resolved: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    #[default]
    Normal,
    PageBreakPreview,
    PageLayout,
}

/// How the worksheet is shown, and what is selected.
/// Where a window is split in parts that scroll by themselves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Split {
    /// In points from the edge of the window, with the headings: the line between the columns, and the
    /// one between the rows. Zero for one that is not there.
    pub at: (f64, f64),
    /// The first cell of the part above and in front of the lines.
    pub top_left: CellRef,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SheetView {
    pub show_grid_lines: bool,
    pub show_headings: bool,
    pub show_zeros: bool,
    pub show_formulas: bool,
    pub show_outline: bool,
    pub right_to_left: bool,
    pub grid_color: Option<Color>,
    /// In percent, from 10 to 400.
    pub zoom: u32,
    pub mode: ViewMode,
    /// The zoom that each [`ViewMode`] had when it was left, in their order.
    pub zooms: [u32; 3],
    /// The rows at the top and the columns at the left that do not scroll.
    pub frozen: (u32, u32),
    /// The lines that split the window, where nothing is frozen.
    pub split: Option<Split>,
    /// The first cell of the part that scrolls: below and behind such lines.
    pub top_left: CellRef,
    pub active_cell: CellRef,
    /// The selected ranges; the active cell is in the last one that was made.
    pub selection: Vec<RangeRef>,
    /// The chart of a chart sheet is as large as the window, and not as its page.
    pub fits_window: bool,
    /// The tab is selected together with that of the active worksheet; see
    /// [`Workbook::grouped_sheets`](crate::Workbook::grouped_sheets).
    pub is_grouped: bool,
}

impl Default for SheetView {
    fn default() -> Self {
        Self {
            show_grid_lines: true,
            show_headings: true,
            show_zeros: true,
            show_formulas: false,
            show_outline: true,
            right_to_left: false,
            grid_color: None,
            zoom: 100,
            mode: ViewMode::Normal,
            zooms: [100, 60, 100],
            frozen: (0, 0),
            split: None,
            top_left: CellRef::new(0, 0),
            active_cell: CellRef::new(0, 0),
            selection: vec![RangeRef::cell(CellRef::new(0, 0))],
            fits_window: false,
            is_grouped: false,
        }
    }
}

impl SheetView {
    /// Shows the worksheet in another way, with the zoom that it had there.
    pub fn set_mode(&mut self, mode: ViewMode) {
        if self.mode != mode {
            self.zooms[self.mode as usize] = self.zoom;
            self.zoom = self.zooms[mode as usize];
            self.mode = mode;
        }
    }
}

/// What a protected worksheet still allows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SheetProtection {
    pub is_enabled: bool,
    pub select_locked_cells: bool,
    pub select_unlocked_cells: bool,
    pub format_cells: bool,
    pub format_columns: bool,
    pub format_rows: bool,
    pub insert_columns: bool,
    pub insert_rows: bool,
    pub insert_hyperlinks: bool,
    pub delete_columns: bool,
    pub delete_rows: bool,
    pub sort: bool,
    pub auto_filter: bool,
    pub pivot_tables: bool,
    pub edit_objects: bool,
    pub edit_scenarios: bool,
    pub password: Option<PasswordHash>,
}

impl Default for SheetProtection {
    fn default() -> Self {
        Self {
            is_enabled: false,
            select_locked_cells: true,
            select_unlocked_cells: true,
            format_cells: false,
            format_columns: false,
            format_rows: false,
            insert_columns: false,
            insert_rows: false,
            insert_hyperlinks: false,
            delete_columns: false,
            delete_rows: false,
            sort: false,
            auto_filter: false,
            pivot_tables: false,
            edit_objects: false,
            edit_scenarios: false,
            password: None,
        }
    }
}

/// What a file keeps of the password of a protection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasswordHash {
    /// The 16 bits of Excel 2010 and before.
    Legacy(u16),
    /// A hash such as SHA-512 that was repeated `spin_count` times, in Base64.
    Salted { algorithm: Arc<str>, hash: Arc<str>, salt: Arc<str>, spin_count: u32 },
}

/// Ranges that several users may edit although the worksheet is protected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AllowedRange {
    pub name: Arc<str>,
    pub ranges: Vec<RangeRef>,
    pub password: Option<PasswordHash>,
}

/// Inputs of a what-if scenario.
#[derive(Clone, Debug, PartialEq)]
pub struct Scenario {
    pub name: Arc<str>,
    pub comment: Arc<str>,
    pub user: Arc<str>,
    pub cells: Vec<(CellRef, Arc<str>)>,
    pub is_locked: bool,
    pub is_hidden: bool,
}

/// A worksheet. A clone shares the cells with the original until one of them changes.
#[derive(Clone, Debug)]
pub struct Worksheet {
    pub id: SheetId,
    pub kind: SheetKind,
    pub name: Arc<str>,
    /// A name that stays when the worksheet is renamed; macros use it.
    pub code_name: Option<Arc<str>>,
    pub visibility: Visibility,
    pub tab_color: Option<Color>,
    pub cells: CellStore,
    pub rows: Arc<Axis>,
    pub columns: Arc<Axis>,
    /// The row that sums up a group is below it, and the column is to its right.
    pub summary_below: bool,
    pub summary_right: bool,
    pub merges: Arc<Vec<RangeRef>>,
    pub hyperlinks: Arc<Vec<Hyperlink>>,
    pub comments: Arc<BTreeMap<CellRef, Comment>>,
    pub validations: Arc<Vec<DataValidation>>,
    /// The first has the highest priority.
    pub conditional_formats: Arc<Vec<ConditionalFormat>>,
    pub auto_filter: Option<Arc<AutoFilter>>,
    /// The list, with its headers, whose rows an advanced filter hides in place.
    pub filtered_list: Option<RangeRef>,
    pub tables: Arc<Vec<Table>>,
    pub pivots: Arc<Vec<crate::pivot::PivotTable>>,
    pub sparklines: Arc<Vec<Sparkline>>,
    /// From the back to the front.
    pub drawings: Arc<Vec<Drawing>>,
    pub scenarios: Arc<Vec<Scenario>>,
    pub page: Arc<PageSetup>,
    pub view: SheetView,
    pub protection: Arc<SheetProtection>,
    pub allowed_ranges: Arc<Vec<AllowedRange>>,
    /// The mistakes that are none.
    pub ignored_problems: Arc<Vec<IgnoredProblems>>,
    /// The cells that the dynamic array of a cell fills.
    pub spills: Arc<BTreeMap<CellRef, RangeRef>>,
}

/// The height of a row in the default font, in points.
pub const DEFAULT_ROW_HEIGHT: f64 = 15.0;
/// The width of a column in characters of the default font, with its padding.
pub const DEFAULT_COLUMN_WIDTH: f64 = 9.140_625;

impl Worksheet {
    pub fn new(id: SheetId, name: impl Into<Arc<str>>) -> Self {
        Self {
            id,
            kind: SheetKind::Worksheet,
            name: name.into(),
            code_name: None,
            visibility: Visibility::Visible,
            tab_color: None,
            cells: CellStore::new(),
            rows: Arc::new(Axis::new(DEFAULT_ROW_HEIGHT)),
            columns: Arc::new(Axis::new(DEFAULT_COLUMN_WIDTH)),
            summary_below: true,
            summary_right: true,
            merges: Arc::default(),
            hyperlinks: Arc::default(),
            comments: Arc::default(),
            validations: Arc::default(),
            conditional_formats: Arc::default(),
            auto_filter: None,
            filtered_list: None,
            tables: Arc::default(),
            pivots: Arc::default(),
            sparklines: Arc::default(),
            drawings: Arc::default(),
            scenarios: Arc::default(),
            page: Arc::default(),
            view: SheetView::default(),
            protection: Arc::default(),
            allowed_ranges: Arc::default(),
            ignored_problems: Arc::default(),
            spills: Arc::default(),
        }
    }

    /// Whether a formula has no result yet: programs other than Excel leave them to the reader.
    pub fn has_open_formulas(&self) -> bool {
        let mut is_open = false;
        self.cells.for_each_formula(RangeRef::ALL, |cell, _| is_open |= self.cells.view(cell).value.is_empty());
        is_open
    }

    /// The format of a cell: its own, or that of its row, or that of its column.
    pub fn style(&self, cell: CellRef) -> StyleId {
        match self.cells.style(cell) {
            StyleId(0) => self.rows.get(cell.row).style.or_else(|| self.columns.get(cell.column).style).unwrap_or_default(),
            style => style,
        }
    }

    /// The merged range a cell is in.
    pub fn merge_at(&self, cell: CellRef) -> Option<RangeRef> {
        self.merges.iter().find(|range| range.contains(cell)).copied()
    }

    /// The range, grown until no merged range crosses its edge.
    pub fn expanded_to_merges(&self, mut range: RangeRef) -> RangeRef {
        loop {
            let grown = self
                .merges
                .iter()
                .filter(|merge| merge.intersection(&range).is_some())
                .fold(range, |range, merge| range.union(merge));
            if grown == range {
                return range;
            }
            range = grown;
        }
    }

    pub fn hyperlink_at(&self, cell: CellRef) -> Option<&Hyperlink> {
        self.hyperlinks.iter().rev().find(|link| link.range.contains(cell))
    }

    pub fn validation_at(&self, cell: CellRef) -> Option<&DataValidation> {
        self.validations.iter().find(|validation| validation.ranges.iter().any(|range| range.contains(cell)))
    }

    pub fn table_at(&self, cell: CellRef) -> Option<&Table> {
        self.tables.iter().find(|table| table.range.contains(cell))
    }

    /// The filters of the worksheet and of its tables.
    pub fn filters(&self) -> impl Iterator<Item = &AutoFilter> {
        self.auto_filter.as_deref().into_iter().chain(self.tables.iter().filter_map(|table| table.filter.as_ref()))
    }

    /// Whether a filter hides a row, which commands on a range then leave alone.
    pub fn is_filtered_out(&self, row: u32) -> bool {
        self.rows.get(row).is_hidden
            && self.filters().any(|filter| {
                row > filter.range.start.row
                    && row <= filter.range.end.row
                    && filter.columns.iter().any(|column| column.criteria.is_some())
            })
    }

    /// The cell whose dynamic array fills `cell`, and the cells of the array.
    pub fn spill_at(&self, cell: CellRef) -> Option<(CellRef, RangeRef)> {
        self.spills.iter().find(|(_, range)| range.contains(cell)).map(|(&anchor, &range)| (anchor, range))
    }

    /// The range of cells with content around a cell, up to empty rows and columns.
    pub fn region_at(&self, cell: CellRef) -> RangeRef {
        let has_content = |range: RangeRef| self.cells.used_range_in(range).is_some();
        let mut region = RangeRef::cell(cell);
        loop {
            let before = region;
            let RangeRef { start, end } = region;
            let around = RangeRef::new(
                CellRef::new(start.row.saturating_sub(1), start.column.saturating_sub(1)),
                CellRef::new((end.row + 1).min(MAX_ROWS - 1), (end.column + 1).min(MAX_COLUMNS - 1)),
            );
            let row = |row: u32| RangeRef::new(CellRef::new(row, around.start.column), CellRef::new(row, around.end.column));
            let column =
                |column: u32| RangeRef::new(CellRef::new(around.start.row, column), CellRef::new(around.end.row, column));
            if around.start.row < start.row && has_content(row(around.start.row)) {
                region.start.row = around.start.row;
            }
            if around.end.row > end.row && has_content(row(around.end.row)) {
                region.end.row = around.end.row;
            }
            if around.start.column < start.column && has_content(column(around.start.column)) {
                region.start.column = around.start.column;
            }
            if around.end.column > end.column && has_content(column(around.end.column)) {
                region.end.column = around.end.column;
            }
            if region == before {
                return region;
            }
        }
    }

    /// Moves cells, rows, columns and everything on them for inserted or deleted rows or columns.
    /// Formulas keep their references; [`crate::Workbook::change_structure`] adjusts those of the
    /// whole workbook.
    pub(crate) fn change_structure(&mut self, change: StructureChange) {
        let sheet_rows = |first: u32, last: u32| RangeRef::rows(first, last);
        match change {
            StructureChange::InsertRows { at, count } => {
                self.cells.move_range(sheet_rows(at, MAX_ROWS - 1), i64::from(count), 0);
                Arc::make_mut(&mut self.rows).insert(at, count, MAX_ROWS);
                self.copy_styles(at, count, true);
            }
            StructureChange::DeleteRows { at, count } => {
                let end = at.saturating_add(count).min(MAX_ROWS);
                self.cells.clear(sheet_rows(at, end - 1));
                if end < MAX_ROWS {
                    self.cells.move_range(sheet_rows(end, MAX_ROWS - 1), -i64::from(count), 0);
                }
                Arc::make_mut(&mut self.rows).delete(at, count, MAX_ROWS);
            }
            StructureChange::InsertColumns { at, count } => {
                self.cells.move_range(RangeRef::columns(at, MAX_COLUMNS - 1), 0, i64::from(count));
                Arc::make_mut(&mut self.columns).insert(at, count, MAX_COLUMNS);
                self.copy_styles(at, count, false);
            }
            StructureChange::DeleteColumns { at, count } => {
                let end = at.saturating_add(count).min(MAX_COLUMNS);
                self.cells.clear(RangeRef::columns(at, end - 1));
                if end < MAX_COLUMNS {
                    self.cells.move_range(RangeRef::columns(end, MAX_COLUMNS - 1), 0, -i64::from(count));
                }
                Arc::make_mut(&mut self.columns).delete(at, count, MAX_COLUMNS);
            }
        }
        let moved = |range: RangeRef| change.apply_to_range(range);
        retain(&mut self.merges, |range| moved(*range).filter(|range| !range.is_single_cell()));
        retain_with(&mut self.hyperlinks, |link| moved(link.range).map(|range| link.range = range).is_some());
        retain_with(&mut self.validations, |item| change.apply_to_ranges(&mut item.ranges));
        retain_with(&mut self.conditional_formats, |item| change.apply_to_ranges(&mut item.ranges));
        retain_with(&mut self.allowed_ranges, |item| change.apply_to_ranges(&mut item.ranges));
        retain_with(&mut self.ignored_problems, |item| change.apply_to_ranges(&mut item.ranges));
        retain_with(&mut self.scenarios, |scenario| {
            scenario.cells.retain_mut(|(cell, _)| moved(RangeRef::cell(*cell)).map(|range| *cell = range.start).is_some());
            !scenario.cells.is_empty()
        });
        retain_with(&mut self.sparklines, |item| moved(RangeRef::cell(item.cell)).map(|range| item.cell = range.start).is_some());
        retain_with(&mut self.tables, |table| table.change_structure(change));
        retain_with(&mut self.pivots, |table| table.change_structure(change));
        retain_with(&mut self.drawings, |drawing| drawing.change_structure(change));
        if let Some(filter) = &mut self.auto_filter {
            match moved(filter.range) {
                Some(range) => Arc::make_mut(filter).change_range(range, change),
                None => self.auto_filter = None,
            }
        }
        self.filtered_list = self.filtered_list.and_then(moved);
        if !self.comments.is_empty() {
            let comments = std::mem::take(&mut self.comments);
            self.comments = Arc::new(
                comments
                    .iter()
                    .filter_map(|(&cell, comment)| Some((moved(RangeRef::cell(cell))?.start, comment.clone())))
                    .collect(),
            );
        }
        if !self.spills.is_empty() {
            let spills = std::mem::take(&mut self.spills);
            self.spills = Arc::new(
                spills.iter().filter_map(|(&cell, &range)| Some((moved(RangeRef::cell(cell))?.start, moved(range)?))).collect(),
            );
        }
        let page = Arc::make_mut(&mut self.page);
        page.row_breaks.retain_mut(|at| moved(RangeRef::rows(*at, *at)).map(|range| *at = range.start.row).is_some());
        page.column_breaks.retain_mut(|at| moved(RangeRef::columns(*at, *at)).map(|range| *at = range.start.column).is_some());
    }

    /// Gives inserted cells the formats of the row above or the column to the left.
    fn copy_styles(&mut self, at: u32, count: u32, is_rows: bool) {
        let Some(before) = at.checked_sub(1) else {
            return;
        };
        let source = if is_rows { RangeRef::rows(before, before) } else { RangeRef::columns(before, before) };
        let mut styles = Vec::new();
        self.cells.for_each_cell(source, |cell, content| {
            if content.style != StyleId::default() {
                styles.push((cell, content.style));
            }
        });
        for (cell, style) in styles {
            for step in 1..=count {
                let target = if is_rows { cell.offset(i64::from(step), 0) } else { cell.offset(0, i64::from(step)) };
                if let Some(target) = target {
                    self.cells.set_style(target, style);
                }
            }
        }
    }
}

fn retain<T: Copy>(list: &mut Arc<Vec<T>>, map: impl FnMut(&T) -> Option<T>) {
    if !list.is_empty() {
        *list = Arc::new(list.iter().filter_map(map).collect());
    }
}

fn retain_with<T: Clone>(list: &mut Arc<Vec<T>>, keep: impl FnMut(&mut T) -> bool) {
    if !list.is_empty() {
        Arc::make_mut(list).retain_mut(keep);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::CellValue;

    fn range(text: &str) -> RangeRef {
        text.parse().unwrap()
    }

    #[test]
    fn a_part_of_a_rich_text_is_replaced() {
        let font = Some(Arc::new(Font::default()));
        let run = |length, font: &Option<Arc<Font>>| TextRun { length, font: font.clone() };
        let text = || RichText { text: "one two".into(), runs: Some([run(4, &None), run(3, &font)].into()) };
        let replaced = |range: std::ops::Range<usize>, new: &str| {
            let mut text = text();
            text.replace(range, new);
            let lengths: Vec<(u32, bool)> =
                text.runs.iter().flat_map(|runs| runs.iter()).map(|run| (run.length, run.font.is_some())).collect();
            (text.text.to_string(), lengths)
        };
        assert_eq!(replaced(4..7, "three"), ("one three".into(), vec![(4, false), (5, true)]));
        assert_eq!(replaced(2..5, "X"), ("onXwo".into(), vec![(3, false), (2, true)]));
        assert_eq!(replaced(7..7, "!"), ("one two!".into(), vec![(4, false), (4, true)]));
        assert_eq!(replaced(3..7, ""), ("one".into(), vec![(3, false)]));
    }

    fn sized(size: f64) -> AxisEntry {
        AxisEntry { size: Some(size), ..Default::default() }
    }

    #[test]
    fn equal_neighbours_share_an_entry() {
        let mut axis = Axis::new(15.0);
        for index in [3, 5, 4] {
            axis.set(index, index, sized(20.0));
        }
        assert_eq!(axis.spans().map(|(first, last, _)| (first, last)).collect::<Vec<_>>(), [(3, 5)]);
        axis.change(4, 10, |entry| entry.is_hidden = true);
        assert_eq!(axis.spans().map(|(first, last, _)| (first, last)).collect::<Vec<_>>(), [(3, 3), (4, 5), (6, 10)]);
        assert_eq!((axis.size(3), axis.size(4), axis.size(11)), (20.0, 0.0, 15.0));
        assert_eq!((axis.get(5).size, axis.get(6).size), (Some(20.0), None));
        assert_eq!(
            (axis.next_visible(4, 1, 100), axis.next_visible(9, -1, 100), axis.next_visible(10, 1, 11)),
            (Some(11), Some(3), None)
        );
        axis.change(0, 100, |entry| *entry = AxisEntry::default());
        assert_eq!(axis.spans().count(), 0);
    }

    #[test]
    fn an_axis_follows_inserted_and_deleted_rows() {
        let mut axis = Axis::new(15.0);
        axis.set(2, 4, sized(20.0));
        axis.insert(3, 2, 100);
        assert_eq!(axis.spans().map(|(first, last, _)| (first, last)).collect::<Vec<_>>(), [(2, 6)]);
        axis.insert(0, 1, 100);
        assert_eq!(axis.spans().map(|(first, last, _)| (first, last)).collect::<Vec<_>>(), [(3, 7)]);
        axis.delete(0, 5, 100);
        assert_eq!(axis.spans().map(|(first, last, _)| (first, last)).collect::<Vec<_>>(), [(0, 2)]);
    }

    #[test]
    fn what_is_on_the_cells_follows_them() {
        let mut sheet = Worksheet::new(SheetId(1), "Sheet1");
        sheet.cells.set_value("B5".parse().unwrap(), &CellValue::Number(5.0));
        sheet.cells.set_style("B2".parse().unwrap(), StyleId(4));
        sheet.merges = Arc::new(vec![range("A5:B6"), range("D3:E3"), range("D8:D9")]);
        sheet.comments = Arc::new(BTreeMap::from([("B5".parse().unwrap(), Comment::default())]));
        sheet.change_structure(StructureChange::InsertRows { at: 2, count: 2 });
        assert_eq!(sheet.cells.value("B7".parse().unwrap()), CellValue::Number(5.0));
        assert_eq!(sheet.cells.style("B4".parse().unwrap()), StyleId(4));
        assert_eq!(*sheet.merges, [range("A7:B8"), range("D5:E5"), range("D10:D11")]);
        sheet.change_structure(StructureChange::DeleteRows { at: 4, count: 3 });
        assert_eq!(*sheet.merges, [range("A5:B5"), range("D7:D8")]);
        assert!(sheet.comments.is_empty());
    }

    #[test]
    fn the_region_ends_at_empty_rows_and_columns() {
        let mut sheet = Worksheet::new(SheetId(1), "Sheet1");
        for cell in ["B2", "C2", "C3", "D4", "F4", "B6"] {
            sheet.cells.set_value(cell.parse().unwrap(), &CellValue::Number(1.0));
        }
        assert_eq!(sheet.region_at("C3".parse().unwrap()), range("B2:D4"));
        assert_eq!(sheet.region_at("H9".parse().unwrap()), range("H9"));
    }

    #[test]
    fn a_range_grows_to_whole_merges() {
        let mut sheet = Worksheet::new(SheetId(1), "Sheet1");
        sheet.merges = Arc::new(vec![range("B2:C3"), range("C4:D5"), range("D3:E3")]);
        assert_eq!(sheet.expanded_to_merges(range("A1:B2")), range("A1:C3"));
        assert_eq!(sheet.expanded_to_merges(range("C3:D3")), range("B2:E3"));
    }
}
