//! Looking for what is wrong in formulas: the menu of a cell with a mistake, Error Checking and
//! Evaluate Formula.

use super::super::menus::Entry;
use super::super::SpreadsheetEditor;
use super::Question;
use crate::commands::EditorCommand;
use crate::forms::{button, is_on, label, Form};
use crate::grid::CellEditMode;
use crate::session::SpreadsheetSession;
use ferroui_base::media::{FontFamily, TextDecorations, TextWrapping};
use ferroui_base::{IntoRef, Ref, Thickness};
use ferroui_controls::documents::Run;
use ferroui_controls::{Border, Button, CheckBox, ScrollViewer, StackPanel, TextBlock};
use ferroui_spreadsheet_core::edit::Fix;
use ferroui_spreadsheet_core::problems::{Problem, ProblemFinder, ProblemSet};
use ferroui_spreadsheet_core::{CellRef, EvaluationSteps, RangeRef};

use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The cells that an entry of the menu is for.
enum Place {
    /// All that is selected.
    Selection,
    Cell(CellRef),
}

impl SpreadsheetEditor {
    /// The menu of the button beside a cell that looks like a mistake.
    pub(crate) fn show_problem_menu(&self, problem: Problem) {
        let entries = self.problem_entries(problem);
        self.show_menu(entries, &self.grid().clone().into_ref());
    }

    pub(crate) fn problem_entries(&self, problem: Problem) -> Vec<Entry> {
        let Some(session) = self.session() else { return Vec::new() };
        let (sheet, cell) = (session.active_sheet(), session.active_cell());
        let (fixes, has_formula) = session.read_workbook(|workbook| {
            let has_formula = workbook.sheet(sheet).is_some_and(|sheet| sheet.cells.formula(cell).is_some());
            (workbook.fixes(sheet, cell, problem), has_formula)
        });
        let mut entries = vec![Entry::Heading(problem.name().to_owned()), Entry::Line];
        for fix in fixes {
            entries.push(Entry::other(fix.name(), false, move |this| this.fix(&Place::Selection, fix)));
        }
        if matches!(problem, Problem::Error(_)) && has_formula {
            entries.extend([EditorCommand::EvaluateFormula.into(), EditorCommand::TraceError.into()]);
        }
        entries.push(Entry::other("Ignore Error".to_owned(), false, move |this| this.ignore(&Place::Selection, problem)));
        entries.push(Entry::other("Edit in Formula Bar".to_owned(), false, Self::edit_in_bar));
        entries.push(Entry::Line);
        entries.push(EditorCommand::ErrorCheckingOptions.into());
        entries
    }

    fn ranges_of(&self, place: &Place) -> Vec<RangeRef> {
        match place {
            Place::Selection => self.session().map(|session| session.selection()).unwrap_or_default(),
            Place::Cell(cell) => vec![RangeRef::cell(*cell)],
        }
    }

    fn fix(&self, place: &Place, fix: Fix) -> bool {
        let Some(session) = self.session() else { return false };
        let (sheet, ranges) = (session.active_sheet(), self.ranges_of(place));
        session.edit(fix.name(), None, |workbook| workbook.fix_problem(sheet, &ranges, fix)).is_some()
    }

    fn ignore(&self, place: &Place, problem: Problem) -> bool {
        let Some(session) = self.session() else { return false };
        let (sheet, ranges) = (session.active_sheet(), self.ranges_of(place));
        session.edit("Ignore Error", None, |workbook| workbook.ignore_problem(sheet, &ranges, problem)).is_some()
    }

    fn edit_in_bar(&self) -> bool {
        self.close_dialogs();
        if self.chrome().formula_bar {
            self.formula_box().focus()
        } else {
            self.grid().begin_edit(CellEditMode::Edit, None)
        }
    }

    /// Asks which mistakes cells are marked for.
    pub fn show_error_options(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let form = Form::new();
        let rules = session.problem_rules();
        let usual = if rules.is_empty() { ProblemSet::usual() } else { rules };
        let enabled = form.check("Enable background error checking", !rules.is_empty());
        form.heading("Error checking rules");
        let checks: Vec<_> =
            Problem::RULES.iter().map(|rule| (*rule, form.check(rule.rule_name(), usual.contains(*rule)))).collect();
        let weak = self.to_ref().downgrade();
        form.line(vec![button("Reset Ignored Errors", move || {
            let Some(this) = weak.upgrade() else { return };
            let Some(session) = this.session() else { return };
            let done = session.try_edit("Reset Ignored Errors", None, ferroui_spreadsheet_core::Workbook::reset_ignored_problems);
            let text = if done.is_ok() { "All errors are shown again." } else { "No errors are ignored in this workbook." };
            this.tell("Error Checking", text);
        })
        .into_ref()]);
        let first = enabled.clone();
        self.ask_above(Question::new("Error Checking Options", form).first(&first).answer("OK", move |this| {
            let chosen = |rules: ProblemSet, (rule, check): &(Problem, Ref<CheckBox>)| rules.with(*rule, is_on(check));
            let rules = if is_on(&enabled) { checks.iter().fold(ProblemSet::NONE, chosen) } else { ProblemSet::NONE };
            if let Some(session) = this.session() {
                session.set_problem_rules(rules);
            }
            true
        }))
    }

    /// Goes from one mistake of the worksheet to the next, and offers to put them right.
    pub fn show_error_checking(&self) -> bool {
        let Some(session) = self.session() else { return false };
        // All rules are looked at, also when the cells are not marked.
        let rules = Some(session.problem_rules()).filter(|rules| !rules.is_empty()).unwrap_or(ProblemSet::usual());
        let cell = session.active_cell();
        let of_cell = session.read(|document| {
            let (workbook, environment) = (document.workbook(), &document.environment);
            ProblemFinder::new(workbook, workbook.active()?, environment, rules).problem(cell)
        });
        let Some(found) = of_cell.map(|problem| (cell, problem)).or_else(|| next_problem(&session, cell, true, rules)) else {
            self.tell("Error Checking", "The error check is completed for the entire sheet.");
            return true;
        };
        let form = Form::new();
        let content = StackPanel::new();
        content.set_spacing(8.0);
        content.set_width(430.0);
        form.add(content.clone());
        let checker = Rc::new(ErrorChecker { content, rules, sheet: session.active_sheet(), now: Cell::new(found) });
        checker.show(self);
        let (next, previous) = (Rc::clone(&checker), checker);
        self.ask(Question {
            cancel: "Close",
            ..Question::new("Error Checking", form)
                .answer("Next", move |this| next.go(this, true))
                .answer("Previous", move |this| previous.go(this, false))
        })
    }

    /// Shows the formula of the active cell, and calculates it part by part.
    pub fn show_evaluate_formula(&self) -> bool {
        let Some(session) = self.session() else { return false };
        let (sheet, cell) = (session.active_sheet(), session.active_cell());
        let Some(steps) = session.read_workbook(|workbook| EvaluationSteps::new(workbook, sheet, cell)) else {
            self.tell("Evaluate Formula", "The active cell has no formula.");
            return true;
        };
        let form = Form::new();
        let content = StackPanel::new();
        content.set_spacing(8.0);
        content.set_width(460.0);
        form.add(content.clone());
        form.note("The underlined expression is evaluated next. Its result is shown in its place.");
        let evaluation = Rc::new(Evaluation { content, levels: RefCell::new(vec![steps]), buttons: RefCell::default() });
        let step = |name: &str, run: fn(&Evaluation, &SpreadsheetSession)| {
            let (weak, evaluation) = (self.to_ref().downgrade(), Rc::downgrade(&evaluation));
            button(name, move || {
                let Some((session, evaluation)) = weak.upgrade().and_then(|this| this.session()).zip(evaluation.upgrade()) else {
                    return;
                };
                run(&evaluation, &session);
                evaluation.show(&session);
                evaluation.keep_focus();
            })
        };
        let buttons =
            [step("Step In", Evaluation::step_in), step("Step Out", Evaluation::step_out), step("Restart", Evaluation::restart)];
        form.line(buttons.iter().map(|button| button.clone().into_ref()).collect());
        *evaluation.buttons.borrow_mut() = Some(buttons);
        evaluation.show(&session);
        self.ask(Question {
            cancel: "Close",
            ..Question::new("Evaluate Formula", form).answer("Evaluate", move |this| {
                if let Some(session) = this.session() {
                    evaluation.step(&session);
                    evaluation.show(&session);
                }
                false
            })
        })
    }
}

fn next_problem(session: &SpreadsheetSession, cell: CellRef, is_forward: bool, rules: ProblemSet) -> Option<(CellRef, Problem)> {
    session.read(|document| {
        let workbook = document.workbook();
        workbook.next_problem(workbook.active()?, Some(cell), is_forward, &document.environment, rules)
    })
}

/// A text with the font of formulas, in which a part can be underlined.
fn formula_text(text: &str, underlined: Option<std::ops::Range<usize>>) -> Ref<TextBlock> {
    let block = TextBlock::new();
    block.set_text_wrapping(TextWrapping::Wrap);
    block.set_font_family(FontFamily::new("Consolas, Cascadia Mono, DejaVu Sans Mono, monospace"));
    let Some((range, inlines)) = underlined.zip(block.inlines()) else {
        block.set_text(Some(text));
        return block;
    };
    for (part, is_next) in [(&text[..range.start], false), (&text[range.clone()], true), (&text[range.end..], false)] {
        if part.is_empty() {
            continue;
        }
        let run = Run::with_text(Some(part));
        if is_next {
            run.set_text_decorations(Some(TextDecorations::underline()));
            run.set_font_weight(ferroui_base::media::FontWeight::SemiBold);
        }
        inlines.add(run);
    }
    block
}

/// A formula in a frame, which scrolls when it is long.
fn framed(text: Ref<TextBlock>) -> Ref<Border> {
    let (frame, viewer) = (Border::new(), ScrollViewer::new());
    viewer.set_content(crate::forms::boxed(text));
    viewer.set_max_height(150.0);
    frame.set_child(Some(viewer.into_ref()));
    frame.set_padding(Thickness::new(8.0, 6.0, 8.0, 6.0));
    frame.set_border_thickness(Thickness::uniform(1.0));
    frame.set_border_brush(Some(crate::util::brush(0x8080_8080)));
    frame.set_corner_radius(ferroui_base::CornerRadius::uniform(4.0));
    frame
}

/// What Error Checking shows.
struct ErrorChecker {
    content: Ref<StackPanel>,
    rules: ProblemSet,
    sheet: ferroui_spreadsheet_core::SheetId,
    now: Cell<(CellRef, Problem)>,
}

impl ErrorChecker {
    /// Shows the next mistake. Says whether the question is done.
    fn go(self: &Rc<Self>, editor: &SpreadsheetEditor, is_forward: bool) -> bool {
        let Some(session) = editor.session().filter(|session| session.active_sheet() == self.sheet) else { return true };
        let (cell, _) = self.now.get();
        if let Some(found) = next_problem(&session, cell, is_forward, self.rules) {
            self.now.set(found);
            self.show(editor);
            return false;
        }
        // The one that is shown may be there still.
        editor.close_dialogs();
        editor.tell("Error Checking", "The error check is completed for the entire sheet.");
        false
    }

    fn show(self: &Rc<Self>, editor: &SpreadsheetEditor) {
        let Some(session) = editor.session() else { return };
        let (cell, problem) = self.now.get();
        session.select(&[RangeRef::cell(cell)], cell);
        editor.grid().show_range(RangeRef::cell(cell));
        let sheet = session.active_sheet();
        let (text, fixes, has_formula) = session.read_workbook(|workbook| {
            let has_formula = workbook.sheet(sheet).is_some_and(|sheet| sheet.cells.formula(cell).is_some());
            (workbook.input_text(sheet, cell), workbook.fixes(sheet, cell, problem), has_formula)
        });
        let children = self.content.children();
        children.clear();
        children.add(label(&format!("Error in cell {cell}")));
        children.add(framed(formula_text(&text, None)));
        let name = label(problem.name());
        name.set_font_weight(ferroui_base::media::FontWeight::SemiBold);
        children.add(name);
        let about = label(problem.description());
        about.set_text_wrapping(TextWrapping::Wrap);
        children.add(about);
        let mut buttons: Vec<Ref<Button>> = Vec::new();
        let add = |name: &str, run: Box<dyn Fn(&SpreadsheetEditor) -> bool>, buttons: &mut Vec<Ref<Button>>| {
            let (weak, checker) = (editor.to_ref().downgrade(), Rc::downgrade(self));
            buttons.push(button(name, move || {
                let Some((this, checker)) = weak.upgrade().zip(checker.upgrade()) else { return };
                if run(&this) {
                    checker.go(&this, true);
                }
            }));
        };
        for fix in fixes {
            add(&fix.name(), Box::new(move |this| this.fix(&Place::Cell(cell), fix)), &mut buttons);
        }
        if has_formula {
            let evaluate = |this: &SpreadsheetEditor| {
                this.show_evaluate_formula();
                false
            };
            add("Show Calculation Steps…", Box::new(evaluate), &mut buttons);
        }
        add("Ignore Error", Box::new(move |this| this.ignore(&Place::Cell(cell), problem)), &mut buttons);
        let edit = |this: &SpreadsheetEditor| {
            this.edit_in_bar();
            false
        };
        add("Edit in Formula Bar", Box::new(edit), &mut buttons);
        let options = |this: &SpreadsheetEditor| {
            this.show_error_options();
            false
        };
        add("Options…", Box::new(options), &mut buttons);
        let list = ferroui_controls::WrapPanel::new();
        for button in buttons {
            button.set_margin(Thickness::new(0.0, 0.0, 8.0, 8.0));
            list.children().add(button);
        }
        children.add(list);
    }
}

/// What Evaluate Formula shows: a formula, and above it those of the cells that were stepped into.
struct Evaluation {
    content: Ref<StackPanel>,
    levels: RefCell<Vec<EvaluationSteps>>,
    /// Step In, Step Out and Restart.
    buttons: RefCell<Option<[Ref<Button>; 3]>>,
}

impl Evaluation {
    fn step(&self, session: &SpreadsheetSession) {
        let is_done = self.levels.borrow().last().is_some_and(|steps| steps.text().1.is_none());
        if is_done {
            // What a cell gives goes into the formula that reads it.
            if self.levels.borrow().len() > 1 {
                self.step_out(session);
            } else {
                self.restart(session);
            }
            return;
        }
        session.read(|document| {
            if let Some(steps) = self.levels.borrow_mut().last_mut() {
                steps.step(document.workbook(), &document.environment);
            }
        });
    }

    /// The formula of the cell that is read next.
    fn inner(&self, session: &SpreadsheetSession) -> Option<EvaluationSteps> {
        session.read_workbook(|workbook| {
            let (sheet, cell) = self.levels.borrow().last()?.next_cell(workbook)?;
            EvaluationSteps::new(workbook, sheet, cell)
        })
    }

    fn step_in(&self, session: &SpreadsheetSession) {
        if let Some(steps) = self.inner(session) {
            self.levels.borrow_mut().push(steps);
        }
    }

    fn step_out(&self, session: &SpreadsheetSession) {
        if self.levels.borrow().len() > 1 {
            self.levels.borrow_mut().pop();
            self.step(session);
        }
    }

    fn restart(&self, session: &SpreadsheetSession) {
        let first = self.levels.borrow().first().map(EvaluationSteps::cell);
        let steps = first.and_then(|(sheet, cell)| session.read_workbook(|workbook| EvaluationSteps::new(workbook, sheet, cell)));
        *self.levels.borrow_mut() = steps.into_iter().collect();
    }

    fn show(&self, session: &SpreadsheetSession) {
        let children = self.content.children();
        children.clear();
        let levels = self.levels.borrow();
        for (index, steps) in levels.iter().enumerate() {
            let (sheet, cell) = steps.cell();
            let (text, next) = steps.text();
            let place = label(&session.text_of_range(sheet, RangeRef::cell(cell)));
            let level: Ref<StackPanel> = StackPanel::new();
            level.set_spacing(4.0);
            level.set_margin(Thickness::new(16.0 * index as f64, 0.0, 0.0, 0.0));
            level.children().add(place);
            level.children().add(framed(formula_text(&text, next)));
            children.add(level);
        }
        let depth = levels.len();
        drop(levels);
        if let Some([step_in, step_out, _]) = &*self.buttons.borrow() {
            step_in.set_is_enabled(self.inner(session).is_some());
            step_out.set_is_enabled(depth > 1);
        }
    }

    /// A button that cannot be used any more gives the focus to one that can.
    fn keep_focus(&self) {
        if let Some([step_in, step_out, restart]) = &*self.buttons.borrow() {
            if !step_in.is_enabled() || !step_out.is_enabled() {
                restart.focus();
            }
        }
    }
}
