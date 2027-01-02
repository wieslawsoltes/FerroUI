//! What a debugger sees and does.

use super::calls::{Called, Continuation, Planned, To};
use super::{Code, Machine};
use crate::program::{Base, Statement};
use crate::{ErrorInfo, Fault, Object, Outcome, Procedure, Type, Value};
use rustc_hash::FxHashSet;
use std::rc::Rc;

/// How a paused program goes on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    /// To the next breakpoint.
    #[default]
    Run,
    /// To the next statement, also in a procedure that is called.
    Into,
    /// To the next statement of this procedure, or of the one that called it.
    Over(usize),
    /// Until this procedure is done.
    Out(usize),
}

/// Where a program stands that does not run on.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Stand {
    /// The step that the program goes on with, which does not stop it again: how many procedures
    /// run there, and the step of the last one.
    pub passes: Option<(usize, u16)>,
    /// It stands at `Stop`, and goes on behind it.
    pub is_at_stop: bool,
}

/// What [`Machine::look`] keeps of a program that stands.
pub(super) struct Aside {
    breakpoints: FxHashSet<(u16, u32)>,
    step: Step,
    error: ErrorInfo,
    error_line: i32,
}

/// A procedure that runs, for the list of calls.
#[derive(Clone, Debug)]
pub struct FrameInfo {
    /// The place of the module in the program.
    pub module: u16,
    /// The place of the procedure in the program.
    pub procedure: u16,
    pub name: Rc<str>,
    /// The statement that runs.
    pub statement: Option<Statement>,
}

/// A variable of a procedure that runs.
#[derive(Clone, Debug)]
pub struct Variable {
    pub name: Rc<str>,
    pub kind: Type,
    pub value: Value,
}

impl Machine {
    /// Sets the breakpoints: each is a procedure and the start of a statement in the source.
    pub fn set_breakpoints(&mut self, breakpoints: impl IntoIterator<Item = (u16, u32)>) {
        self.breakpoints = breakpoints.into_iter().collect();
    }

    /// Chooses how the program goes on with the next [`Self::run`]. The depth of [`Step::Over`] and
    /// [`Step::Out`] is that of [`Self::depth`].
    pub fn set_step(&mut self, step: Step) {
        self.step = step;
    }

    /// How many procedures are running.
    pub fn depth(&self) -> usize {
        self.frames.len()
    }

    /// Whether the steps have to be looked at one by one.
    pub(super) fn is_watched(&self) -> bool {
        !self.breakpoints.is_empty() || self.step != Step::Run
    }

    /// Whether the program stops before a step.
    pub(super) fn pauses_at(&mut self, code: &Code, step: u16) -> bool {
        let statements = &code.procedure.statements;
        let Ok(at) = statements.binary_search_by_key(&step, |statement| statement.step) else { return false };
        let statement = statements[at];
        if statement.start == statement.end {
            return false;
        }
        let depth = self.frames.len();
        if self.stand.passes == Some((depth, step)) {
            self.stand.passes = None;
            return false;
        }
        let is_step = match self.step {
            Step::Run => false,
            Step::Into => true,
            Step::Over(own) => depth <= own,
            Step::Out(own) => depth < own,
        };
        is_step || code.index != u16::MAX && self.breakpoints.contains(&(code.index, statement.start))
    }

    /// The program stops before a step, and goes on from it.
    pub(super) fn pause(&mut self, step: u16) {
        self.step = Step::Run;
        self.stand.passes = Some((self.frames.len(), step));
    }

    /// Whether the program stands at `Stop` or at a breakpoint, and not only behind a step.
    pub fn is_at_stop(&self) -> bool {
        let Some(frame) = self.frames.last().filter(|_| self.stand.passes.is_some()) else { return false };
        let procedure = &frame.code.procedure;
        let statement = procedure.statement_at(frame.step).map(|at| procedure.statements[at]);
        let is_marked = statement.is_some_and(|own| self.breakpoints.contains(&(frame.code.index, own.start)));
        self.stand.is_at_stop || frame.code.index != u16::MAX && is_marked
    }

    /// Lets a program with an error that nobody handles stand at the statement with the error, so
    /// that it runs again when the program goes on.
    pub fn stand_at_error(&mut self) {
        let depth = self.frames.len();
        let Some(frame) = self.frames.last_mut() else { return };
        let procedure = &frame.code.procedure;
        if let Some(at) = procedure.statement_at(frame.step.saturating_sub(1)) {
            frame.step = procedure.statements[at].step;
            self.stand = Stand { passes: Some((depth, frame.step)), is_at_stop: false };
        }
    }

    /// Runs code to its end that looks at a program which stands: an expression that the user
    /// watches. No breakpoint stops it, and the program does not see its errors.
    pub fn look(&mut self, planned: Planned) -> Outcome {
        let aside = self.put_aside();
        let result = self.call(planned).map(|finished| finished.result);
        self.take_back(aside);
        result
    }

    pub(super) fn put_aside(&mut self) -> Aside {
        Aside {
            breakpoints: std::mem::take(&mut self.breakpoints),
            step: std::mem::take(&mut self.step),
            error: self.error.clone(),
            error_line: self.error_line,
        }
    }

    pub(super) fn take_back(&mut self, aside: Aside) {
        self.breakpoints = aside.breakpoints;
        self.step = aside.step;
        self.error = aside.error;
        self.error_line = aside.error_line;
    }

    /// The last thing that the host started is over: what it ran on top of stands where it did.
    pub(super) fn end_activation(&mut self) -> Option<super::Activation> {
        let over = self.activations.pop()?;
        self.stand = over.stood;
        Some(over)
    }

    /// The procedures that run, the last one first.
    pub fn calls(&self) -> Vec<FrameInfo> {
        let info = |(level, frame): (usize, &super::Frame)| {
            let procedure = &frame.code.procedure;
            // The others stand behind the step of their call.
            let is_before = level + 1 == self.frames.len() && self.stand.passes.is_some()
                || self.activations.iter().any(|own| own.frames == level + 1 && own.stood.passes.is_some());
            let step = if is_before { frame.step } else { frame.step.saturating_sub(1) };
            FrameInfo {
                module: procedure.module,
                procedure: frame.code.index,
                name: procedure.name.clone(),
                statement: procedure.statement_at(step).map(|at| procedure.statements[at]),
            }
        };
        self.frames.iter().enumerate().rev().map(info).collect()
    }

    fn frame(&self, level: usize) -> Option<&super::Frame> {
        self.frames.len().checked_sub(level + 1).map(|at| &self.frames[at])
    }

    /// The variables of a procedure that runs, the result of a function first. The last call is 0.
    pub fn variables(&self, level: usize) -> Vec<Variable> {
        let Some(frame) = self.frame(level) else { return Vec::new() };
        let procedure = &frame.code.procedure;
        let result = procedure.result.as_ref().map(|kind| Variable {
            name: procedure.name.clone(),
            kind: kind.clone(),
            value: self.stack[frame.base].clone(),
        });
        let value = |place: &Base| match place {
            Base::Register(at) => self.stack[frame.base + usize::from(*at)].clone(),
            Base::Followed(at) => self.follow(&self.stack[frame.base + usize::from(*at)]).unwrap_or_default(),
            Base::Global(at) => self.globals[usize::from(*at)].clone(),
            Base::Field(_) => Value::Empty,
        };
        let of =
            |local: &crate::Local| Variable { name: local.name.clone(), kind: local.kind.clone(), value: value(&local.place) };
        result.into_iter().chain(procedure.locals.iter().map(of)).collect()
    }

    /// The object of a procedure that runs, as `Me` gives it.
    pub fn object_of_call(&self, level: usize) -> Option<Object> {
        let frame = self.frame(level)?;
        match &self.stack[frame.base + 1] {
            Value::Object(object) if frame.code.procedure.has_object => object.clone(),
            _ => None,
        }
    }

    /// References to the variables of a procedure that runs: the result of a function, and then its
    /// `locals`. They are the arguments of a procedure that was compiled to look at them.
    pub fn places(&self, level: usize) -> Vec<Value> {
        let Some(frame) = self.frame(level) else { return Vec::new() };
        let place = |place: &Base| match place {
            Base::Register(at) => Value::OnStack((frame.base + usize::from(*at)) as u32),
            Base::Followed(at) => self.stack[frame.base + usize::from(*at)].clone(),
            Base::Global(at) => Value::InModule(u32::from(*at)),
            Base::Field(_) => Value::Empty,
        };
        let result = frame.code.procedure.result.as_ref().map(|_| Value::OnStack(frame.base as u32));
        result.into_iter().chain(frame.code.procedure.locals.iter().map(|local| place(&local.place))).collect()
    }

    /// The variables of an object of the program, or the members of a module.
    pub fn members(&self, object: &Object) -> Vec<Variable> {
        let Some(instance) = object.instance() else { return Vec::new() };
        let module = &self.program.modules[usize::from(instance.module)];
        let fields = instance.fields.borrow();
        let of = |(member, value): (&crate::Member, &Value)| Variable {
            name: member.name.clone(),
            kind: member.kind.clone(),
            value: value.clone(),
        };
        module.fields.iter().zip(fields.iter()).map(of).collect()
    }

    /// The variables of a standard module.
    pub fn globals_of(&self, module: u16) -> Vec<Variable> {
        let Some(module) = self.program.modules.get(usize::from(module)) else { return Vec::new() };
        let value = |place: &Base| match place {
            Base::Global(at) => self.globals[usize::from(*at)].clone(),
            _ => Value::Empty,
        };
        let of =
            |local: &crate::Local| Variable { name: local.name.clone(), kind: local.kind.clone(), value: value(&local.place) };
        module.globals.iter().map(of).collect()
    }

    /// Plans the call of a procedure that is not in the program, such as a line of the window for
    /// immediate results. It was compiled for this program.
    pub fn plan_code(&mut self, procedure: Rc<Procedure>, this: Option<Object>, arguments: Vec<Value>) -> Planned {
        let code = Rc::new(self.link(u16::MAX, procedure));
        Planned { procedure: Called::Code(code), this, arguments, is_bound: true }
    }

    /// Lets the procedure that runs go on at another statement.
    pub fn set_next_statement(&mut self, start: u32) -> Outcome<()> {
        let frame = self.frames.last_mut().ok_or_else(|| Fault::error(5))?;
        let statements = &frame.code.procedure.statements;
        let found = statements.iter().find(|statement| statement.start == start && statement.end > start);
        frame.step = found.ok_or_else(|| Fault::error(5))?.step;
        let depth = self.frames.len();
        self.stand = Stand { passes: self.frames.last().map(|frame| (depth, frame.step)), is_at_stop: false };
        Ok(())
    }

    /// Ends the program. The variables of its modules stay.
    pub fn stop(&mut self) {
        self.unwind_to(0);
        self.activations.clear();
        self.queue.clear();
        self.stand = Stand::default();
        self.step = Step::Run;
        self.top = 0;
    }

    /// Ends what the host started last, as after an error that nobody handles.
    pub fn abandon(&mut self) {
        if let Some(activation) = self.end_activation() {
            self.unwind_to(activation.frames);
        }
    }

    /// Starts procedures. They run with [`Self::run`]. What runs already waits until they are done.
    pub fn start(&mut self, continuation: Continuation) -> Outcome<()> {
        let frames = self.frames.len();
        let stood = std::mem::take(&mut self.stand);
        self.activations.push(super::Activation {
            frames,
            waiting: None,
            answer: None,
            result: Value::Empty,
            is_nested: false,
            stood,
        });
        let begun = self.begin(continuation, To::Activation);
        if begun.is_err() {
            self.abandon();
        }
        begun
    }

    /// Starts one procedure.
    pub fn start_call(&mut self, planned: Planned) -> Outcome<()> {
        self.start(Continuation { calls: vec![planned], then: None })
    }
}
