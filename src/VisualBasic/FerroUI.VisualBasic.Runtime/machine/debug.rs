//! What a debugger sees and does.

use super::calls::{Called, Continuation, Planned, To};
use super::{Code, Machine};
use crate::program::{Base, Statement};
use crate::{Fault, Object, Outcome, Procedure, Type, Value};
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
        if self.passes == Some((depth, step)) {
            self.passes = None;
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
        self.passes = Some((self.frames.len(), step));
    }

    /// The procedures that run, the last one first.
    pub fn calls(&self) -> Vec<FrameInfo> {
        let info = |(level, frame): (usize, &super::Frame)| {
            let procedure = &frame.code.procedure;
            // All but the last one stand behind the step of their call.
            let is_last = level + 1 == self.frames.len() && self.passes.is_some();
            let step = if is_last { frame.step } else { frame.step.saturating_sub(1) };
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

    /// The variables of a procedure that runs; the last one is 0.
    pub fn variables(&self, level: usize) -> Vec<Variable> {
        let Some(frame) = self.frame(level) else { return Vec::new() };
        let value = |place: &Base| match place {
            Base::Register(at) => self.stack[frame.base + usize::from(*at)].clone(),
            Base::Followed(at) => self.follow(&self.stack[frame.base + usize::from(*at)]).unwrap_or_default(),
            Base::Global(at) => self.globals[usize::from(*at)].clone(),
            Base::Field(_) => Value::Empty,
        };
        let locals = frame.code.procedure.locals.iter();
        locals.map(|local| Variable { name: local.name.clone(), kind: local.kind.clone(), value: value(&local.place) }).collect()
    }

    /// The object of a procedure that runs, as `Me` gives it.
    pub fn object_of_call(&self, level: usize) -> Option<Object> {
        let frame = self.frame(level)?;
        match &self.stack[frame.base + 1] {
            Value::Object(object) if frame.code.procedure.has_object => object.clone(),
            _ => None,
        }
    }

    /// References to the variables of a procedure that runs, in the order of its `locals`. They
    /// are the arguments of a procedure that was compiled to look at them.
    pub fn places(&self, level: usize) -> Vec<Value> {
        let Some(frame) = self.frame(level) else { return Vec::new() };
        let place = |place: &Base| match place {
            Base::Register(at) => Value::OnStack((frame.base + usize::from(*at)) as u32),
            Base::Followed(at) => self.stack[frame.base + usize::from(*at)].clone(),
            Base::Global(at) => Value::InModule(u32::from(*at)),
            Base::Field(_) => Value::Empty,
        };
        frame.code.procedure.locals.iter().map(|local| place(&local.place)).collect()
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
        self.passes = self.frames.last().map(|frame| (depth, frame.step));
        self.stands = false;
        Ok(())
    }

    /// Ends the program. The variables of its modules stay.
    pub fn stop(&mut self) {
        self.unwind_to(0);
        self.activations.clear();
        self.queue.clear();
        self.passes = None;
        self.stands = false;
        self.step = Step::Run;
        self.top = 0;
    }

    /// Ends what the host started last, as after an error that nobody handles.
    pub fn abandon(&mut self) {
        if let Some(activation) = self.activations.pop() {
            self.unwind_to(activation.frames);
        }
        self.passes = None;
    }

    /// Starts procedures. They run with [`Self::run`]. What runs already waits until they are done.
    pub fn start(&mut self, continuation: Continuation) -> Outcome<()> {
        let frames = self.frames.len();
        self.activations.push(super::Activation { frames, waiting: None, answer: None, result: Value::Empty, is_nested: false });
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
