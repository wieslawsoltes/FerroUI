//! The debugger: how programs are started and stopped, and where they stand.

use super::code::{statement_on, CodeWindow};
use super::files::{CodeFile, Mark, OpenProject};
use super::watches::WatchKind;
use super::{EditorPane, VisualBasicCommand, VisualBasicEditor};
use crate::boxes::MessageOptions;
use crate::list::{MacroAction, MacroList, MacroListOptions};
use crate::runner::{MacroDebugger, MacroRunner};
use ferroui_visualbasic_host::{MacroError, Macros, Scope};
use ferroui_visualbasic_project::ModuleKind;
use ferroui_visualbasic_runtime::{DebugStep, ErrorInfo, FrameInfo, Machine, Value};
use ferroui_visualbasic_syntax::{ProcedureKind, Span};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The place of code that is no part of the program, such as a line of the immediate window.
pub(super) const SNIPPET: u16 = u16::MAX;

/// What the program does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    /// None runs.
    Design,
    Running,
    /// It stands at a statement.
    Standing,
}

/// What the debugger knows about the program that runs.
#[derive(Default)]
pub(super) struct Debugging {
    /// The call whose variables are shown; the last one is 0.
    level: Cell<usize>,
    /// How the program goes on, as the user wants it.
    step: Cell<DebugStep>,
    /// The next program stops before its first statement.
    begins_with_step: Cell<bool>,
    /// A place where the program stops once.
    cursor: Cell<Option<(u16, u32)>>,
    is_standing: Cell<bool>,
    /// A line of the window for immediate results is done, and the program below it stands again.
    is_line_over: Cell<bool>,
    /// What the watches gave when the program was looked at last.
    before: RefCell<Vec<(usize, String)>>,
}

impl Debugging {
    pub fn state(&self, runner: &MacroRunner) -> State {
        match (runner.is_running(), self.is_standing.get()) {
            (false, _) => State::Design,
            (true, false) => State::Running,
            (true, true) => State::Standing,
        }
    }

    pub fn is_standing(&self) -> bool {
        self.is_standing.get()
    }

    pub fn line_is_over(&self) {
        self.is_line_over.set(true);
    }

    pub fn level(&self) -> usize {
        self.level.get()
    }
}

/// Lets the runner find the editor.
struct Debugger(Weak<VisualBasicEditor>);

impl MacroDebugger for Debugger {
    fn can_show(&self, macros: &Rc<Macros>) -> bool {
        self.0
            .upgrade()
            .and_then(|editor| {
                editor.refresh();
                editor.project_of(macros)
            })
            .is_some_and(|project| !project.is_locked())
    }

    fn started(&self, macros: &Rc<Macros>) {
        if let Some(editor) = self.0.upgrade() {
            editor.program_starts(macros);
        }
    }

    fn passes(&self, macros: &Rc<Macros>) -> bool {
        self.0.upgrade().is_none_or(|editor| editor.goes_past(macros))
    }

    fn breaks(&self, macros: &Rc<Macros>) {
        if let Some(editor) = self.0.upgrade() {
            editor.debugging.step.set(DebugStep::Into);
            editor.give_step(macros);
        }
    }

    fn paused(&self, macros: &Rc<Macros>) {
        if let Some(editor) = self.0.upgrade() {
            editor.stand(macros, None);
        }
    }

    fn failed(&self, macros: &Rc<Macros>, error: &ErrorInfo) {
        if let Some(editor) = self.0.upgrade() {
            editor.stand(macros, Some(error));
        }
    }

    fn has_problem(&self, macros: &Rc<Macros>, error: &MacroError) {
        if let Some(editor) = self.0.upgrade() {
            editor.show_problem(macros, error);
        }
    }

    fn resumed(&self, macros: &Rc<Macros>) {
        if let Some(editor) = self.0.upgrade() {
            editor.goes_on(macros);
        }
    }

    fn finished(&self) {
        if let Some(editor) = self.0.upgrade() {
            editor.program_ends();
        }
    }

    fn print(&self, _: &Rc<Macros>, text: &str) {
        if let Some(editor) = self.0.upgrade() {
            editor.print(text);
        }
    }
}

impl VisualBasicEditor {
    pub(super) fn begin_debugging(&self) {
        self.runner.set_debugger(Some(self.debugger()));
    }

    pub(super) fn debugger(&self) -> Rc<dyn MacroDebugger> {
        Rc::new(Debugger(self.own.clone()))
    }

    /// Writes a line into the immediate window.
    pub(super) fn print(&self, text: &str) {
        if let Some(tools) = &*self.tools.borrow() {
            tools.print(text);
        }
    }

    /// The program that runs or stands.
    pub(super) fn running(&self) -> Option<Rc<Macros>> {
        self.runner.current()
    }

    /// The program that stands at a statement.
    pub(super) fn standing(&self) -> Option<Rc<Macros>> {
        self.runner.current().filter(|_| self.debugging.is_standing())
    }

    // ----- What the runner tells -----

    /// The breakpoints of a project as its program has them.
    fn breakpoints_of(&self, project: &OpenProject) -> Vec<(u16, u32)> {
        let program = project.macros.compilation().program.clone();
        let of_file = |file: &Rc<CodeFile>| {
            let (index, text) = (file.index(), file.text());
            let place = |line: usize| statement_on(&program, index?, &text.line_span(line));
            file.lines_with(Mark::Breakpoint).into_iter().filter_map(place).collect::<Vec<_>>()
        };
        project.files().iter().flat_map(of_file).collect()
    }

    fn give_breakpoints(&self, macros: &Rc<Macros>) {
        let Some(project) = self.project_of(macros) else { return };
        let mut places = self.breakpoints_of(&project);
        places.extend(self.debugging.cursor.get());
        macros.with_machine(|machine| machine.set_breakpoints(places));
    }

    /// The user set breakpoints or took them away.
    pub(super) fn breakpoints_changed(&self, macros: &Rc<Macros>) {
        if macros.is_running() {
            self.give_breakpoints(macros);
        }
    }

    fn has_breaking_watches(&self) -> bool {
        self.tools.borrow().as_ref().is_some_and(|tools| tools.watches().iter().any(|own| own.kind != WatchKind::Value))
    }

    /// Lets the program go on as the user wants it. With watches that stop it, each statement is
    /// looked at.
    fn give_step(&self, macros: &Rc<Macros>) {
        let step = if self.has_breaking_watches() { DebugStep::Into } else { self.debugging.step.get() };
        macros.with_machine(|machine| machine.set_step(step));
    }

    fn program_starts(self: &Rc<Self>, macros: &Rc<Macros>) {
        // Events of documents start many programs: there is little to do for most of them.
        if self.project_of(macros).is_some_and(|own| own.is_behind()) {
            self.refresh();
        }
        self.debugging.is_line_over.set(false);
        let is_step = self.debugging.begins_with_step.take();
        self.debugging.step.set(if is_step { DebugStep::Into } else { DebugStep::Run });
        self.debugging.before.take();
        self.give_breakpoints(macros);
        self.give_step(macros);
        self.update_running();
    }

    /// No program runs any more.
    fn program_ends(self: &Rc<Self>) {
        self.debugging.begins_with_step.set(false);
        self.debugging.cursor.set(None);
        self.debugging.is_standing.set(false);
        if self.comes_back.take() {
            self.show();
        }
        self.update_running();
    }

    /// Whether the program goes on at a statement where it stopped.
    fn goes_past(self: &Rc<Self>, macros: &Rc<Macros>) -> bool {
        if self.project_of(macros).is_none() {
            self.refresh();
        }
        let Some(project) = self.project_of(macros).filter(|own| !own.is_locked()) else {
            // Nobody sees the code of a locked project.
            self.debugging.step.set(DebugStep::Run);
            return true;
        };
        let (is_stop, depth, place) = macros
            .with_machine(|machine| {
                let calls = machine.calls();
                let place = calls.first().and_then(|own| Some((own.procedure, own.statement?.start)));
                (machine.is_at_stop(), machine.depth(), place)
            })
            .unwrap_or_default();
        let wants = match self.debugging.step.get() {
            DebugStep::Run => false,
            DebugStep::Into => true,
            DebugStep::Over(own) => depth <= own,
            DebugStep::Out(own) => depth < own,
        };
        let watched = self.look_at_watches(&project);
        if watched.is_none() && !is_stop && !wants {
            self.give_step(macros);
            return true;
        }
        if self.debugging.cursor.get().is_some() && self.debugging.cursor.get() == place {
            self.debugging.cursor.set(None);
            self.give_breakpoints(macros);
        }
        false
    }

    /// Looks whether a watch stops the program.
    fn look_at_watches(&self, project: &Rc<OpenProject>) -> Option<usize> {
        if !self.has_breaking_watches() {
            return None;
        }
        let watches = self.tools.borrow().as_ref().map(|tools| tools.watches()).unwrap_or_default();
        let mut found = None;
        let mut before = self.debugging.before.borrow_mut();
        for (at, watch) in watches.iter().enumerate().filter(|(_, own)| own.kind != WatchKind::Value) {
            let Some(value) = self.value_of_watch(project, watch).and_then(Result::ok) else { continue };
            let text = project.macros.with_machine(|machine| machine.text_of(&value)).unwrap_or_default();
            let last = before.iter().position(|(own, _)| *own == at);
            let stops = match watch.kind {
                WatchKind::WhenTrue => value.to_bool().unwrap_or(false) && last.is_none_or(|last| before[last].1 != text),
                _ => last.is_some_and(|last| before[last].1 != text),
            };
            match last {
                Some(last) => before[last].1 = text,
                None => before.push((at, text)),
            }
            if stops && found.is_none() {
                found = Some(at);
            }
        }
        found
    }

    /// The program stands at a statement, or at an error.
    fn stand(self: &Rc<Self>, macros: &Rc<Macros>, error: Option<&ErrorInfo>) {
        self.debugging.is_standing.set(true);
        self.debugging.step.set(DebugStep::Run);
        self.comes_back.set(false);
        // The user writes the next line there.
        let keeps_focus = self.debugging.is_line_over.take();
        if !self.is_shown() {
            self.show();
        } else if let Some(window) = self.window.borrow().as_ref().filter(|_| !keeps_focus) {
            window.activate();
        }
        self.refresh();
        self.update_running();
        if self.project_of(macros).is_some_and(|own| own.is_locked()) {
            return;
        }
        self.show_call(0);
        if let Some(window) = self.code().filter(|_| !keeps_focus) {
            window.focus();
        }
        if let Some(error) = error {
            self.show_note(&format!("Run-time error '{}': {}", error.number, error.description));
        }
    }

    /// The program goes on, or is over.
    fn goes_on(self: &Rc<Self>, _: &Rc<Macros>) {
        self.debugging.is_standing.set(false);
        self.debugging.level.set(0);
        self.show_note("");
        self.clear_places();
        self.update_running();
    }

    /// The code can be written or not, and the commands are other ones.
    pub(super) fn update_running(self: &Rc<Self>) {
        if !self.is_shown() {
            return;
        }
        if let Some(window) = self.code() {
            window.editor.set_is_read_only(!self.host.can_change(&window.file.macros));
        }
        self.show_title();
        self.commands_changed();
        if !self.debugging.is_standing() {
            self.show_values();
        }
    }

    /// A project has a mistake, for which its program cannot start.
    pub(super) fn show_problem(self: &Rc<Self>, macros: &Rc<Macros>, error: &MacroError) {
        let MacroError::Problem(problem) = error else { return self.runner.tell(&error.to_string()) };
        self.debugging.begins_with_step.set(false);
        self.debugging.cursor.set(None);
        self.refresh();
        let project = self.project_of(macros).filter(|own| !own.is_locked());
        let Some(project) = project else {
            return self.runner.tell(&format!("Compile error in hidden module:\n\n{}", problem.message));
        };
        self.show();
        let module = macros.project().as_ref().and_then(|own| own.modules.get(problem.module)).map(|own| own.name.clone());
        if let Some(window) = module.and_then(|name| self.open_code(&project, &name)) {
            window.show_span(problem.span);
            window.focus();
        }
        self.desk.message(&self.host.title(), &format!("Compile error:\n\n{}", problem.message), &MessageOptions::of(48), |_| {});
    }

    // ----- Where the program stands -----

    /// The procedures that run, the last one first, without what runs for the immediate window.
    pub(super) fn calls(&self) -> Vec<(usize, FrameInfo)> {
        let Some(macros) = self.standing() else { return Vec::new() };
        let calls = macros.with_machine(|machine| machine.calls()).unwrap_or_default();
        calls.into_iter().enumerate().filter(|(_, own)| own.procedure != SNIPPET).collect()
    }

    /// The scope of the call whose variables are shown.
    pub(super) fn scope(&self) -> Option<(Rc<Macros>, Scope, usize)> {
        let macros = self.standing()?;
        let level = self.debugging.level();
        let call = macros.with_machine(|machine| machine.calls().into_iter().nth(level))??;
        let scope = if call.procedure == SNIPPET { Scope::Project } else { Scope::Procedure(call.procedure) };
        Some((macros, scope, level))
    }

    fn clear_places(&self) {
        for project in self.projects() {
            for file in project.files() {
                if let Some(window) = self.window_of(&file) {
                    let had = window.paint.execution.take().is_some() | window.paint.call.take().is_some();
                    if had {
                        window.redraw_marks();
                    }
                }
            }
        }
    }

    /// Opens the code of a call.
    fn window_of_call(self: &Rc<Self>, macros: &Rc<Macros>, call: &FrameInfo) -> Option<Rc<CodeWindow>> {
        let project = self.project_of(macros)?;
        let name = macros.project().as_ref()?.modules.get(usize::from(call.module))?.name.clone();
        self.open_code(&project, &name)
    }

    /// Shows the statement of a call, and the variables there.
    pub(super) fn show_call(self: &Rc<Self>, level: usize) {
        let Some(macros) = self.standing() else { return };
        let calls = self.calls();
        let Some((level, call)) = calls.iter().find(|(own, _)| *own >= level).cloned() else { return };
        self.debugging.level.set(level);
        self.clear_places();
        let first = calls.first().cloned().filter(|(own, _)| *own != level);
        for (call, is_first) in [(first.map(|(_, call)| call), true), (Some(call), first_of(&calls, level))] {
            let Some(call) = call else { continue };
            let Some(statement) = call.statement else { continue };
            let Some(window) = self.window_of_call(&macros, &call) else { continue };
            let place = window.file.text().range_of(Span::new(statement.start, statement.end));
            let marks = if is_first { &window.paint.execution } else { &window.paint.call };
            *marks.borrow_mut() = Some(place.clone());
            window.redraw_marks();
            window.go_to(place.start);
        }
        self.show_values();
        self.commands_changed();
    }

    /// Fills the windows with the values.
    pub(super) fn show_values(self: &Rc<Self>) {
        if let Some(tools) = &*self.tools.borrow() {
            tools.show_values(self);
        }
    }

    /// The value of an expression where the program stands, as text. A look calls no procedure.
    pub(super) fn value_of(&self, macros: &Rc<Macros>, expression: &str) -> Option<String> {
        let (own, scope, level) = self.scope()?;
        if !Rc::ptr_eq(&own, macros) || ferroui_visualbasic_syntax::parse_expression(expression).is_err() {
            return None;
        }
        let last = expression.rsplit('.').next().unwrap_or(expression);
        let compilation = macros.compilation();
        let is_method = |(name, kind, _): &(Rc<str>, ProcedureKind, Span)| {
            matches!(kind, ProcedureKind::Sub | ProcedureKind::Function) && name.eq_ignore_ascii_case(last)
        };
        if (0..compilation.program.modules.len()).any(|at| compilation.procedures_of(at).iter().any(is_method)) {
            let is_own =
                |machine: &mut Machine| machine.variables(level).iter().any(|own| own.name.eq_ignore_ascii_case(expression));
            if macros.with_machine(is_own) != Some(true) {
                return None;
            }
        }
        let value = macros.evaluate(scope, level, expression).ok()?;
        macros.with_machine(|machine| match &value {
            Value::Object(Some(_)) | Value::Array(_) | Value::Record(_) => format!("<{}>", machine.type_name(&value)),
            value => machine.text_of(value),
        })
    }

    // ----- Commands -----

    /// Starts the macro with the caret, or lets the program go on.
    pub(super) fn run(self: &Rc<Self>) {
        if self.standing().is_some() {
            return self.go_on(DebugStep::Run);
        }
        if let Some(window) = self.form_window() {
            return self.run_form(&window.file.macros, &window.file.name());
        }
        self.start_here(false);
    }

    pub(super) fn step(self: &Rc<Self>, command: VisualBasicCommand) {
        let Some(macros) = self.standing() else {
            return self.start_here(true);
        };
        let depth = macros.with_machine(|machine| machine.depth()).unwrap_or_default();
        self.go_on(match command {
            VisualBasicCommand::StepOver => DebugStep::Over(depth),
            VisualBasicCommand::StepOut => DebugStep::Out(depth),
            _ => DebugStep::Into,
        });
    }

    fn go_on(self: &Rc<Self>, step: DebugStep) {
        let Some(macros) = self.standing() else { return };
        self.debugging.step.set(step);
        self.give_breakpoints(&macros);
        self.give_step(&macros);
        if step == DebugStep::Run {
            self.make_room();
        }
        self.runner.resume();
    }

    /// Starts the macro that the caret is in, or asks which one.
    fn start_here(self: &Rc<Self>, is_step: bool) {
        self.apply();
        let code = self.code();
        if let Some(window) = &code {
            // The procedures are those of the text as it is now.
            window.refresh();
        }
        let macros =
            code.as_ref().map(|window| window.file.macros.clone()).or_else(|| Some(self.current_project()?.macros.clone()));
        let Some(macros) = macros else { return };
        let name = code.and_then(|window| {
            let procedure = window.procedure()?;
            let is_macro = macros.list().iter().any(|own| *own.name == *procedure && *own.module == *window.file.name());
            is_macro.then(|| format!("{}.{procedure}", window.file.name()))
        });
        match name {
            Some(name) => self.start(&macros, &name, is_step),
            None => self.show_macros(),
        }
    }

    /// The user sees what the program does to the document.
    fn make_room(&self) {
        let was_shown = self.is_shown();
        self.uncover();
        self.runner.application_comes_forward();
        self.host.show_application();
        self.comes_back.set(was_shown);
    }

    /// Runs a macro, from its first statement with the debugger.
    pub fn start(self: &Rc<Self>, macros: &Rc<Macros>, name: &str, is_step: bool) {
        self.apply();
        if !macros.is_enabled() {
            return self.tell(&MacroError::Disabled.to_string());
        }
        self.debugging.begins_with_step.set(is_step);
        if !is_step && self.debugging.cursor.get().is_none() {
            self.make_room();
        }
        if !self.runner.run(macros, name, Vec::new()) && !self.runner.is_running() {
            self.program_ends();
        }
    }

    pub(super) fn run_to_cursor(self: &Rc<Self>) {
        self.apply();
        let Some(window) = self.code() else { return };
        let Some(place) = window.statement_on(window.line()) else {
            return self.tell("This line has no statement that runs.");
        };
        self.debugging.cursor.set(Some(place));
        if self.standing().is_some() {
            self.go_on(DebugStep::Run);
        } else {
            self.start_here(false);
        }
    }

    /// Ends the program.
    pub(super) fn reset(self: &Rc<Self>) {
        let running = self.running();
        self.debugging.cursor.set(None);
        self.runner.stop();
        if let Some(macros) = running.or_else(|| Some(self.current_project()?.macros.clone())) {
            macros.reset();
        }
        self.update_running();
    }

    /// Asks before the program that stands is ended, and does something then.
    pub(super) fn ask_to_reset(self: &Rc<Self>, then: impl Fn(&Rc<Self>) + 'static) {
        if self.running().is_none() || !self.options().asks_before_reset {
            self.reset();
            return then(self);
        }
        let own = self.own.clone();
        let text = "This action will reset your project, proceed anyway?";
        self.desk.message(&self.host.title(), text, &MessageOptions::of(1 + 48), move |button| {
            if let Some(this) = own.upgrade().filter(|_| button.number() == 1) {
                this.reset();
                then(&this);
            }
        });
    }

    pub(super) fn set_next_statement(self: &Rc<Self>) {
        let (Some(macros), Some(window)) = (self.standing(), self.code()) else { return };
        let place = window.statement_on(window.line()).filter(|_| Rc::ptr_eq(&macros, &window.file.macros));
        let call = self.calls().first().map(|(_, call)| call.procedure);
        let moved = place.filter(|(procedure, _)| Some(*procedure) == call);
        let is_done = moved.and_then(|(_, start)| macros.with_machine(|machine| machine.set_next_statement(start).is_ok()));
        if is_done == Some(true) {
            self.show_call(0);
            window.focus();
        } else {
            self.tell("The next statement can only be another one of the procedure that runs.");
        }
    }

    /// Compiles the project and shows its first mistake.
    pub(super) fn compile(self: &Rc<Self>) {
        let Some(project) = self.current_project() else { return };
        self.apply();
        let compilation = project.macros.compilation();
        match compilation.first_error() {
            Some(problem) => self.show_problem(&project.macros, &MacroError::Problem(problem.clone())),
            None => {
                self.show_tool(EditorPane::Errors);
                self.fill_errors();
            }
        }
    }

    /// Opens the list of macros.
    pub(super) fn show_macros(self: &Rc<Self>) {
        self.apply();
        let own = self.own.clone();
        let act = move |action: MacroAction, macros: &Rc<Macros>, name: &str| {
            let Some(this) = own.upgrade() else { return };
            this.act(action, macros, name);
        };
        let documents = self
            .host
            .documents()
            .into_iter()
            .filter(|own| self.project_of(&own.macros).is_some_and(|project| !project.is_locked()));
        let options = MacroListOptions {
            documents: documents.map(|own| (own.title, own.macros)).collect(),
            current: self.host.current(),
            act: Some(Rc::new(act)),
            ..MacroListOptions::default()
        };
        MacroList::show(&self.runner, options);
    }

    /// Does what a button of the list of macros says.
    pub fn act(self: &Rc<Self>, action: MacroAction, macros: &Rc<Macros>, name: &str) {
        self.refresh();
        match action {
            MacroAction::StepInto => self.start(macros, name, true),
            MacroAction::Edit => self.show_macro(macros, name),
            MacroAction::Create => {
                let module = self.standard_module(macros);
                let Some(project) = self.project_of(macros) else { return };
                self.refresh();
                self.show();
                if let Some(window) = self.open_code(&project, &module) {
                    let text = window.file.text();
                    let room = if text.text.trim().is_empty() { "" } else { "\n" };
                    let at = window.file.document.text_length();
                    let ends = text.text.is_empty() || text.text.ends_with('\n');
                    let code = format!("{}{room}Sub {name}()\n\nEnd Sub\n", if ends { "" } else { "\n" });
                    let body = at + code.encode_utf16().count() - "\nEnd Sub\n".len();
                    if window.file.document.insert(at, &code).is_ok() {
                        window.refresh();
                        window.go_to(body);
                        window.focus();
                    }
                }
            }
            MacroAction::Record => {}
        }
    }

    /// The name of a standard module, which is made where there is none.
    fn standard_module(&self, macros: &Rc<Macros>) -> String {
        let known = macros.project().as_ref().and_then(|project| {
            project.modules.iter().rev().find(|own| own.kind == ModuleKind::Standard).map(|own| own.name.clone())
        });
        known.unwrap_or_else(|| self.add_module(macros, false))
    }
}

/// Whether a call is the last one.
fn first_of(calls: &[(usize, FrameInfo)], level: usize) -> bool {
    calls.first().is_some_and(|(own, _)| *own == level)
}
