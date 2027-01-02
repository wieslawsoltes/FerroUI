//! Writes what a user does as a macro.
//!
//! A step of the user is known by the workbook before and after it. The recorder proposes statements
//! for it, runs them on a copy of the workbook before, and takes those that come nearest to the
//! workbook after it. So what it writes does what the user did.

mod cells;
mod drawings;
mod formats;
mod objects;
mod pivots;
mod probe;
mod sheets;
mod steps;
#[cfg(test)]
mod tests;
mod text;

use crate::{Book, Excel, MemoryBook, MemoryHost};
use ferroui_spreadsheet_core::edit::{FindOptions, PasteOptions};
use ferroui_spreadsheet_core::filter::SortState;
use ferroui_spreadsheet_core::worksheet::DigitWidth;
use ferroui_spreadsheet_core::{CellRef, RangeRef, SheetId, Workbook, Worksheet};
use ferroui_visualbasic_host::{Macros, Scope};
use ferroui_visualbasic_project::{ProjectModule, VisualBasicProject};
use ferroui_visualbasic_runtime::{Progress, Value};
use std::rc::Rc;
use std::sync::Arc;
use text::Places;

/// What a macro gets that is recorded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MacroDescription {
    pub name: String,
    pub description: String,
    /// The key that runs it: `m` for Ctrl+m and `M` for Ctrl+Shift+M.
    pub key: Option<char>,
}

/// A change of a workbook by the user.
#[derive(Clone, Copy, Debug)]
pub struct RecordedStep<'a> {
    /// The name that the step has for undo, such as `Paste`.
    pub name: &'a str,
    /// The state of the document after it; see
    /// [`Document::revision`](ferroui_spreadsheet_core::Document::revision).
    pub revision: u64,
    /// What cannot be seen from the cells.
    pub details: Option<&'a StepDetails>,
}

/// What a user gave for a step.
#[derive(Clone, Debug)]
pub enum StepDetails {
    Sort(SortState),
    Paste(PasteOptions),
    /// Texts were replaced in all cells, or in a range.
    Replace {
        range: Option<RangeRef>,
        options: FindOptions,
        new: Arc<str>,
    },
    GoalSeek {
        formula: CellRef,
        goal: f64,
        changing: CellRef,
    },
}

/// Records what a user does in the open workbooks.
pub struct Recorder {
    description: MacroDescription,
    is_relative: bool,
    book: u64,
    known: Known,
    revision: u64,
    steps: Vec<Recorded>,
    shadow: Shadow,
}

/// A workbook as it is, and the cells that are selected when the macro has come there.
#[derive(Clone)]
struct Known {
    workbook: Workbook,
    selected: Option<(CellRef, Vec<RangeRef>)>,
}

impl Known {
    fn of(workbook: &Workbook) -> Self {
        Self { workbook: workbook.clone(), selected: None }
    }

    /// The workbook as the macro has it.
    fn replayed(&self) -> Workbook {
        let mut workbook = self.workbook.clone();
        if let Some((cell, ranges)) = &self.selected {
            if let Some(sheet) = workbook.sheet_mut(workbook.active_sheet) {
                (sheet.view.active_cell, sheet.view.selection) = (*cell, ranges.clone());
            }
        }
        workbook
    }
}

/// The active worksheet with its selection.
fn selection_of(workbook: &Workbook) -> Option<(SheetId, CellRef, &[RangeRef])> {
    let sheet = workbook.active()?;
    Some((sheet.id, sheet.view.active_cell, &*sheet.view.selection))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Other cells were selected. The next selection takes its place.
    Selection,
    /// The cells were scrolled.
    Scroll,
    Edit,
}

struct Recorded {
    kind: Kind,
    lines: Vec<String>,
    book: u64,
    before: (u64, Known),
}

impl Recorder {
    /// Starts with a workbook that has a number of its own among the open ones.
    pub fn new(description: MacroDescription, book: u64, workbook: &Workbook, revision: u64) -> Self {
        Self {
            description,
            is_relative: false,
            book,
            known: Known::of(workbook),
            revision,
            steps: Vec::new(),
            shadow: Shadow::new(),
        }
    }

    pub fn description(&self) -> &MacroDescription {
        &self.description
    }

    /// Sets the width of a digit in the font of the workbook, which columns are measured by.
    pub fn set_digit_width(&mut self, digit: DigitWidth) {
        self.shadow.book.set_digit_width(digit);
    }

    /// Whether cells are written by their distance from the active cell.
    pub fn is_relative(&self) -> bool {
        self.is_relative
    }

    pub fn set_relative(&mut self, is_relative: bool) {
        self.is_relative = is_relative;
    }

    /// Records a change of the workbook: an edit, another selection or another view.
    pub fn record(&mut self, workbook: &Workbook, step: RecordedStep<'_>) {
        if self.take_back(step.revision) {
            self.keep(workbook, step.revision);
            return;
        }
        let is_edit = step.revision != self.revision;
        let mut before = (self.revision, self.known.clone());
        let kind = if is_edit { Kind::Edit } else { view_change(&before.1.workbook, workbook) };
        if kind != Kind::Edit && self.steps.last().is_some_and(|last| last.kind == kind && last.book == self.book) {
            before = self.steps.pop().map_or(before, |last| last.before);
        }
        let begin = before.1.replayed();
        // What a statement selects by itself is as good as long as the user selects nothing else.
        let selects = selection_of(&before.1.workbook) != selection_of(workbook);
        let (mut lines, state) = self.shadow.write(&begin, workbook, &step, self.is_relative, selects);
        // A shape or a chart is selected in the macro, but the user went on with the cells.
        let selected = self.steps.iter().rev().flat_map(|step| step.lines.iter().rev()).find_map(|line| selected_by(line));
        let uses = lines.iter().take_while(|line| selected_by(line).is_none()).any(|line| uses_selection(line));
        if uses && selected.is_some_and(|what| matches!(what, Selected::Object(_))) {
            if let Some(line) = sheets::selecting(&begin) {
                lines.insert(0, line);
            }
        }
        if !lines.is_empty() {
            self.steps.push(Recorded { kind, lines, book: self.book, before });
        }
        self.keep(workbook, step.revision);
        if let (Some((sheet, cell, ranges)), Some((active, ..))) = (selection_of(&state), selection_of(workbook)) {
            self.known.selected = (sheet == active).then(|| (cell, ranges.to_vec()));
        }
    }

    /// The step was undone: what was recorded for it goes.
    fn take_back(&mut self, revision: u64) -> bool {
        if revision == self.revision {
            return false;
        }
        let mut after = self.revision;
        for at in (0..self.steps.len()).rev() {
            let step = &self.steps[at];
            if step.book != self.book {
                return false;
            }
            if step.kind != Kind::Edit {
                continue;
            }
            // A note, such as that the workbook was saved, stays with what was done before it.
            if step.before.0 == after {
                return false;
            }
            // One undo can take several steps back, such as the letters of a text.
            if step.before.0 == revision {
                self.steps.truncate(at);
                return true;
            }
            after = step.before.0;
        }
        false
    }

    fn keep(&mut self, workbook: &Workbook, revision: u64) {
        self.known = Known::of(workbook);
        self.revision = revision;
    }

    /// Goes on with the workbook as it is now, such as after a macro that ran.
    pub fn skip(&mut self, book: u64, workbook: &Workbook, revision: u64) {
        self.book = book;
        self.keep(workbook, revision);
    }

    /// The selected cells were copied or cut, or, with `None`, they are no longer marked.
    pub fn record_copy(&mut self, is_cut: Option<bool>) {
        let line = match is_cut {
            Some(false) => "Selection.Copy",
            Some(true) => "Selection.Cut",
            None => "Application.CutCopyMode = False",
        };
        self.shadow.run(&self.known.replayed(), &[line.to_owned()]);
        // Cells that were not pasted need no copy.
        let is_copy = |step: &Recorded| matches!(&*step.lines, [line] if line == "Selection.Copy" || line == "Selection.Cut");
        if self.steps.last().is_some_and(is_copy) {
            self.steps.pop();
            if is_cut.is_none() {
                return;
            }
        }
        self.note(line);
    }

    /// Adds a statement for something that changes no cells, such as `ActiveWorkbook.Save`.
    pub fn note(&mut self, line: &str) {
        let lines = line.lines().map(str::to_owned).collect();
        let before = (self.revision, self.known.clone());
        self.steps.push(Recorded { kind: Kind::Edit, lines, book: self.book, before });
    }

    /// Whether nothing was recorded so far.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The macro with all that was recorded so far.
    pub fn code(&self) -> String {
        let MacroDescription { name, description, key } = &self.description;
        let mut code = format!("Sub {name}()\n'\n' {name} Macro\n");
        for line in description.lines() {
            code += &format!("' {line}\n");
        }
        code += "'\n";
        if let Some(key) = key {
            let shift = if key.is_uppercase() { "Shift+" } else { "" };
            code += &format!("' Keyboard Shortcut: Ctrl+{shift}{key}\n'\n");
        }
        let mut selected = None;
        for line in self.steps.iter().flat_map(|step| &step.lines) {
            // A chart stays the active one.
            let now = selected_by(line);
            if matches!(now, Some(Selected::Object(_))) && line.ends_with(".Activate") && now == selected {
                continue;
            }
            selected = now.or(selected);
            for part in folded(line) {
                code += "    ";
                code += &part;
                code.push('\n');
            }
        }
        code + "End Sub\n"
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Selected<'a> {
    Cells,
    /// A shape or a chart, by the statement for it.
    Object(&'a str),
}

/// What is selected after a line that selects something.
fn selected_by(line: &str) -> Option<Selected<'_>> {
    if !line.ends_with(".Select") && !line.ends_with(".Activate") || line.starts_with(' ') {
        return None;
    }
    let is_object = ["Shapes", "ChartObjects"].iter().any(|list| line.contains(list));
    Some(if is_object { Selected::Object(line) } else { Selected::Cells })
}

fn uses_selection(line: &str) -> bool {
    line.contains("Selection") || line.contains("ActiveCell") || line.starts_with("ActiveSheet.Paste")
}

/// Lines of more characters go on in the next one.
const LONGEST_LINE: usize = 110;

/// Breaks a long statement between its arguments.
fn folded(line: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut rest = line;
    while rest.len() > LONGEST_LINE && !rest.starts_with('\'') {
        let mut is_text = false;
        let mut at = None;
        for (place, character) in rest.char_indices() {
            match character {
                '"' => is_text = !is_text,
                // Before an operand of `&`, or behind a comma.
                ' ' if !is_text
                    && place > 0
                    && (at.is_none() || place <= LONGEST_LINE)
                    && (rest[..place].ends_with(',') || rest[place + 1..].starts_with("& ")) =>
                {
                    at = Some(place);
                }
                _ => {}
            }
            if place > LONGEST_LINE && at.is_some() {
                break;
            }
        }
        // A statement goes on in up to 24 lines.
        let Some(at) = at.filter(|_| parts.len() < 20) else { break };
        let indent = if parts.is_empty() { "" } else { "    " };
        parts.push(format!("{indent}{} _", &rest[..at]));
        rest = &rest[at + 1..];
    }
    let indent = if parts.is_empty() { "" } else { "    " };
    parts.push(format!("{indent}{rest}"));
    parts
}

/// What a change of the view alone is.
fn view_change(before: &Workbook, after: &Workbook) -> Kind {
    if before.active_sheet != after.active_sheet {
        return Kind::Edit;
    }
    let view = |workbook: &Workbook| workbook.sheet(workbook.active_sheet).map(|sheet| sheet.view.clone());
    let (Some(mut old), Some(new)) = (view(before), view(after)) else { return Kind::Edit };
    let has_scrolled = old.top_left != new.top_left;
    let has_selected = (old.active_cell, &old.selection) != (new.active_cell, &new.selection);
    (old.top_left, old.active_cell) = (new.top_left, new.active_cell);
    old.selection.clone_from(&new.selection);
    match (has_scrolled, has_selected) {
        _ if old != new => Kind::Edit,
        // The cells scroll to the one that is selected.
        (_, true) => Kind::Selection,
        (true, false) => Kind::Scroll,
        (false, false) => Kind::Edit,
    }
}

/// How far one workbook is from another: the number of things that differ.
fn distance(from: &Workbook, to: &Workbook) -> u64 {
    let mut sum = 0;
    let count = |is_same: bool| u64::from(!is_same);
    sum += count(from.sheets().map(|sheet| sheet.id).eq(to.sheets().map(|sheet| sheet.id))) * 1000;
    sum += count(Arc::ptr_eq(&from.names, &to.names) || from.names == to.names);
    for sheet in to.sheets() {
        let Some(old) = from.sheet(sheet.id) else {
            sum += 1000;
            continue;
        };
        if std::ptr::eq(old, sheet) {
            continue;
        }
        sheet.cells.for_each_difference(&old.cells, |block| {
            sum += block.cells().filter(|cell| !cells::is_same((from, old), (to, sheet), *cell)).count() as u64;
        });
        sum += sheets::sizes_between(old, sheet).iter().map(|(_, spans)| spans.len() as u64).sum::<u64>();
        sum += parts_between(old, sheet);
        sum += formats::lanes_between((from, old), (to, sheet)).len() as u64;
    }
    sum
}

/// The parts of a worksheet beside its cells that differ.
fn parts_between(old: &Worksheet, new: &Worksheet) -> u64 {
    let is_same = [
        old.name == new.name,
        old.visibility == new.visibility && old.tab_color == new.tab_color,
        old.merges == new.merges,
        old.hyperlinks == new.hyperlinks,
        old.comments == new.comments,
        old.validations == new.validations,
        old.conditional_formats == new.conditional_formats,
        old.auto_filter == new.auto_filter && old.filtered_list == new.filtered_list,
        old.tables == new.tables,
        old.pivots == new.pivots,
        old.sparklines == new.sparklines,
        drawings::are_same(old, new),
        old.scenarios == new.scenarios,
        old.page == new.page,
        old.protection == new.protection,
    ];
    is_same.into_iter().filter(|is_same| !is_same).count() as u64
}

/// What a stage of the recorder looks at: the workbook that the statements so far lead to, and the
/// one that they have to reach.
struct Scene<'a> {
    state: &'a Workbook,
    goal: &'a Workbook,
    step: &'a RecordedStep<'a>,
    places: Places<'a>,
    digit: DigitWidth,
    shadow: &'a Shadow,
}

impl<'a> Scene<'a> {
    fn new(shadow: &'a Shadow, state: &'a Workbook, goal: &'a Workbook, step: &'a RecordedStep<'a>, is_relative: bool) -> Self {
        Self { state, goal, step, places: Places { state, is_relative }, digit: shadow.book.digit_width(), shadow }
    }

    /// A worksheet by its name, which both states have.
    fn named_sheet(&self, sheet: SheetId) -> String {
        let name = self.goal.sheet(sheet).map(|sheet| &*sheet.name).unwrap_or_default();
        format!("Sheets({})", text::quoted(name))
    }

    /// Cells of such a worksheet.
    fn named(&self, sheet: SheetId, range: RangeRef) -> String {
        let address = crate::reference::address_of(&[range], Default::default());
        format!("{}.Range(\"{address}\")", self.named_sheet(sheet))
    }

    /// Reads a member of an object as it is before the next statements.
    fn value(&self, object: &str, member: &str) -> Value {
        self.shadow.read(self.state, object, &[format!(".{member}")]).into_iter().next().unwrap_or_default()
    }

    /// The cells that all the data of a chart stand in, where the chart is made of them as a whole.
    fn chart_source(&self, chart: &str) -> Option<String> {
        const MOST: usize = 64;
        let read = |workbook: &Workbook| {
            let count = self.shadow.read(workbook, chart, &[".SeriesCollection.Count".to_owned()]);
            let count = (count[0].to_i32().unwrap_or_default().max(0) as usize).min(MOST);
            let members: Vec<String> = (1..=count).map(|at| format!(".SeriesCollection({at}).Formula")).collect();
            let values = self.shadow.read(workbook, chart, &members);
            values.iter().map(|value| value.to_str().unwrap_or_default().to_string()).collect::<Vec<String>>()
        };
        let wanted = read(self.goal);
        let mut area: Option<(String, RangeRef)> = None;
        for part in wanted.iter().flat_map(|formula| drawings::arguments_of(formula).into_iter().take(3)) {
            let Some((sheet, cells)) = part.rsplit_once('!') else { continue };
            let range: RangeRef = cells.replace('$', "").parse().ok()?;
            area = Some(match area {
                None => (sheet.to_owned(), range),
                Some((own, known)) if own == sheet => {
                    let (from, to) = (known.start, known.end);
                    let start = CellRef::new(from.row.min(range.start.row), from.column.min(range.start.column));
                    let end = CellRef::new(to.row.max(range.end.row), to.column.max(range.end.column));
                    (own, RangeRef { start, end })
                }
                Some(_) => return None,
            });
        }
        let (sheet, range) = area?;
        let source = format!("{sheet}!{}", crate::reference::address_of(&[range], Default::default()));
        let line = format!("{chart}.SetSourceData Source:=Range({})", text::quoted(&source));
        let made = self.shadow.run(self.goal, &[line])?;
        (read(&made) == wanted).then_some(source)
    }
}

/// Statements that belong together.
type Statement = Vec<String>;
/// Writes the statements for a kind of difference.
/// A part of a stage, which looks at the workbook after those before it.
type Part = Box<dyn Fn(&Scene<'_>) -> Vec<Statement>>;

/// Something that is compared, and written where it differs.
#[derive(Clone, Copy)]
enum Stage {
    Whole(fn(&Scene<'_>) -> Vec<Statement>),
    Parts(fn(&Scene<'_>) -> Vec<Part>),
}

/// In the order in which they are written: what moves cells first, and the selection last.
const STAGES: [Stage; 26] = [
    Stage::Whole(sheets::collection),
    Stage::Whole(sheets::arrangement),
    Stage::Whole(sheets::activation),
    Stage::Whole(sheets::protection_off),
    Stage::Whole(pivots::tables),
    Stage::Parts(pivots::parts),
    Stage::Whole(cells::merges_off),
    Stage::Whole(objects::links),
    // What is new has its usual properties first.
    Stage::Whole(objects::tables),
    Stage::Whole(objects::tables),
    Stage::Whole(cells::contents),
    Stage::Whole(objects::filters),
    Stage::Whole(formats::whole),
    Stage::Whole(formats::parts),
    Stage::Whole(sheets::sizes),
    Stage::Whole(cells::merges),
    Stage::Whole(objects::comments),
    Stage::Whole(objects::validations),
    Stage::Whole(objects::conditions),
    Stage::Whole(objects::sparklines),
    Stage::Whole(objects::sparklines),
    Stage::Whole(drawings::list),
    Stage::Parts(drawings::parts),
    Stage::Whole(sheets::settings),
    Stage::Whole(sheets::names_and_view),
    Stage::Whole(sheets::protection_on),
];

/// An application without a window that runs the statements.
struct Shadow {
    excel: Excel,
    book: Rc<MemoryBook>,
}

impl Shadow {
    fn new() -> Self {
        let host = Rc::new(MemoryHost::default());
        let excel = Excel::new(host.clone());
        let book = host.add_book(&excel, "Book1", Workbook::default());
        let mut project = VisualBasicProject::new("VBAProject");
        project.modules.push(ProjectModule::standard("Module1", probe::MODULE));
        book.macros().set_project(Some(project));
        book.macros().set_enabled(true);
        Self { excel, book }
    }

    fn macros(&self) -> &Macros {
        self.book.macros()
    }

    /// The workbook after these statements, unless one of them fails.
    fn run(&self, from: &Workbook, lines: &[String]) -> Option<Workbook> {
        self.book.set_workbook(from.clone());
        // Nobody has to agree when something is deleted.
        self.excel.0.shows_alerts.set(false);
        let macros = self.book.macros();
        macros.start_statements(Scope::Module(0), 0, &lines.join("\n")).ok()?;
        let result = loop {
            match macros.step(1_000_000) {
                Progress::Yielded | Progress::Paused => {}
                Progress::Finished(_) | Progress::Ended | Progress::Idle => break true,
                // Nobody can answer a question here.
                Progress::Waiting(_) | Progress::Failed(_) => break false,
            }
        };
        if !result {
            macros.stop();
        }
        self.excel.finish();
        result.then(|| self.book.document().workbook().clone())
    }

    /// The statements that lead from one workbook to the other.
    fn write(
        &self,
        before: &Workbook,
        goal: &Workbook,
        step: &RecordedStep<'_>,
        is_relative: bool,
        selects: bool,
    ) -> (Vec<String>, Workbook) {
        let mut state = before.clone();
        let mut lines = Vec::new();
        // What the name of the step says, if that is it.
        loop {
            let scene = Scene::new(self, &state, goal, step, is_relative);
            let far = distance(&state, goal);
            let proposals = if far == 0 { Vec::new() } else { steps::proposals(&scene) };
            let mut best: Option<(u64, Statement, Workbook, _)> = None;
            let clip = self.excel.marked();
            for proposal in proposals {
                self.excel.mark(clip.clone());
                let Some(result) = self.run(&state, &proposal) else { continue };
                let rest = distance(&result, goal);
                if rest < best.as_ref().map_or(far, |(rest, ..)| *rest) {
                    best = Some((rest, proposal, result, self.excel.marked()));
                }
                if rest == 0 {
                    break;
                }
            }
            let Some((_, statement, result, marked)) = best else {
                self.excel.mark(clip);
                break;
            };
            self.excel.mark(marked);
            lines.extend(statement);
            state = result;
        }
        for stage in STAGES {
            let scene = Scene::new(self, &state, goal, step, is_relative);
            match stage {
                Stage::Whole(stage) => {
                    let statements = stage(&scene);
                    self.take(&mut state, &mut lines, statements);
                }
                Stage::Parts(parts) => {
                    for part in parts(&scene) {
                        let statements = part(&Scene::new(self, &state, goal, step, is_relative));
                        self.take(&mut state, &mut lines, statements);
                    }
                }
            }
        }
        // The cells that are selected at the end.
        if selects {
            let statements = sheets::selection(&Scene::new(self, &state, goal, step, is_relative));
            self.take(&mut state, &mut lines, statements);
        }
        (lines, state)
    }

    /// Runs statements and keeps those that work.
    fn take(&self, state: &mut Workbook, lines: &mut Vec<String>, statements: Vec<Statement>) {
        if statements.is_empty() {
            return;
        }
        let all = statements.concat();
        if let Some(result) = self.run(state, &all) {
            *state = result;
            lines.extend(all);
            return;
        }
        for statement in statements {
            if let Some(result) = self.run(state, &statement) {
                *state = result;
                lines.extend(statement);
            }
        }
    }
}
