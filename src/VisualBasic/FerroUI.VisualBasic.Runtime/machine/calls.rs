//! Calls: of procedures, of functions of libraries, and of members that are found by name.

use super::debug::Stand;
use super::{Code, Linked, Machine, MOST_FRAMES, MOST_VALUES};
use crate::library::{Signature, TypeInfo};
use crate::program::{LateCall, Target};
use crate::{CallKind, Fault, Object, Outcome, Procedure, Text, Type, Value};
use smallvec::SmallVec;
use std::rc::Rc;

pub(super) type Arguments = SmallVec<[Value; 6]>;

/// How many calls of procedures by functions of the host can be inside of each other.
const MOST_NESTED: usize = 48;

/// The call of a function of a library.
pub struct Call<'a> {
    pub machine: &'a mut Machine,
    /// The object, where the function is a member of a class.
    pub this: Option<Object>,
    first: usize,
    count: usize,
}

impl Call<'_> {
    /// How many arguments there are. Those that are left out count as well.
    pub fn count(&self) -> usize {
        self.count
    }

    /// An argument; it is missing where there is none.
    pub fn argument(&self, at: usize) -> &Value {
        if at < self.count {
            &self.machine.stack[self.first + at]
        } else {
            &Value::Missing
        }
    }

    /// Whether an argument is there.
    pub fn has(&self, at: usize) -> bool {
        !self.argument(at).is_missing()
    }

    /// An argument, where an object stands for its usual member.
    pub fn plain(&mut self, at: usize) -> Outcome {
        match self.argument(at) {
            Value::Object(_) => {
                let value = self.argument(at).clone();
                self.machine.plain(&value)
            }
            value => Ok(value.clone()),
        }
    }

    pub fn text(&mut self, at: usize) -> Outcome<Text> {
        self.plain(at)?.to_text()
    }

    pub fn string(&mut self, at: usize) -> Outcome<String> {
        self.plain(at)?.to_str()
    }

    pub fn long(&mut self, at: usize) -> Outcome<i32> {
        self.plain(at)?.to_i32()
    }

    pub fn number(&mut self, at: usize) -> Outcome<f64> {
        self.plain(at)?.to_f64()
    }

    pub fn flag(&mut self, at: usize) -> Outcome<bool> {
        self.plain(at)?.to_bool()
    }

    pub fn date(&mut self, at: usize) -> Outcome<f64> {
        let year = self.machine.year();
        self.plain(at)?.to_date(year)
    }

    /// An argument, or a usual value where it is left out.
    pub fn long_or(&mut self, at: usize, usual: i32) -> Outcome<i32> {
        if self.has(at) {
            self.long(at)
        } else {
            Ok(usual)
        }
    }

    pub fn number_or(&mut self, at: usize, usual: f64) -> Outcome<f64> {
        if self.has(at) {
            self.number(at)
        } else {
            Ok(usual)
        }
    }

    pub fn flag_or(&mut self, at: usize, usual: bool) -> Outcome<bool> {
        if self.has(at) {
            self.flag(at)
        } else {
            Ok(usual)
        }
    }

    pub fn optional_text(&mut self, at: usize) -> Outcome<Option<Text>> {
        if self.has(at) {
            self.text(at).map(Some)
        } else {
            Ok(None)
        }
    }

    pub fn object(&self, at: usize) -> Outcome<Object> {
        self.argument(at).to_object()
    }

    /// The arguments that a parameter with `ParamArray` took.
    pub fn list(&self, at: usize) -> Vec<Value> {
        match self.argument(at) {
            Value::Array(array) => array.to_vec(),
            Value::Missing => Vec::new(),
            other => vec![other.clone()],
        }
    }

    /// Changes an argument for the caller, where the parameter is `ByRef`.
    pub fn set(&mut self, at: usize, value: Value) {
        if at < self.count {
            self.machine.stack[self.first + at] = value;
        }
    }
}

/// A call of a procedure of the program.
#[derive(Clone, Debug)]
pub struct Planned {
    pub(super) procedure: Called,
    /// The object, where the procedure is a member of a class.
    pub this: Option<Object>,
    pub arguments: Vec<Value>,
    /// Whether each parameter has its argument already.
    pub(super) is_bound: bool,
}

#[derive(Clone)]
pub(super) enum Called {
    /// One of the program.
    Index(u16),
    /// One that was compiled later, such as a line of the window for immediate results.
    Code(Rc<Code>),
}

impl std::fmt::Debug for Called {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Index(at) => write!(f, "procedure {at}"),
            Self::Code(code) => f.write_str(&code.procedure.name),
        }
    }
}

impl Planned {
    /// A call of a procedure by its place in the program.
    pub fn new(procedure: u16, this: Option<Object>, arguments: Vec<Value>) -> Self {
        Self { procedure: Called::Index(procedure), this, arguments, is_bound: false }
    }
}

/// What a procedure gave.
#[derive(Clone, Debug, Default)]
pub struct Finished {
    pub result: Value,
    /// The arguments as the procedure left them.
    pub arguments: Vec<Value>,
}

/// What a function of the host does after the procedures that it called.
pub type Then = Box<dyn FnOnce(&mut Machine, Vec<Finished>) -> Outcome>;

/// Procedures that run one after another, and what comes then.
pub struct Continuation {
    pub calls: Vec<Planned>,
    /// Gives the result; without it, it is that of the last procedure.
    pub then: Option<Then>,
}

impl Fault {
    /// Runs procedures of the program before a function of the host goes on. A function returns it
    /// as its error.
    pub fn after(calls: Vec<Planned>, then: impl FnOnce(&mut Machine, Vec<Finished>) -> Outcome + 'static) -> Self {
        Self::run(Continuation { calls, then: Some(Box::new(then)) })
    }
}

/// What is left of a continuation while one of its procedures runs.
pub(super) struct Pending {
    calls: std::vec::IntoIter<Planned>,
    finished: Vec<Finished>,
    then: Option<Then>,
    to: To,
}

/// Where a result goes.
#[derive(Clone, Copy)]
pub(super) enum To {
    Register(usize),
    Activation,
    Nowhere,
}

/// What happens when a procedure is done.
pub(super) enum After {
    /// The result is in its first register.
    Result,
    /// The result is another value, such as the object that `New` made.
    Give(Value),
    Continue(Box<Pending>),
}

/// A procedure that runs.
pub(super) struct Frame {
    pub code: Rc<Code>,
    pub base: usize,
    /// The next step.
    pub step: u16,
    pub handler: Handler,
    /// The step that failed, while the lines of a handler run.
    pub failed: Option<u16>,
    pub subs: Vec<u16>,
    /// Values for parameters with `ByRef` that came without a place, behind the registers.
    pub spills: Vec<u16>,
    pub after: After,
    /// The free part of the stack before the call.
    pub top: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Handler {
    Off,
    Next,
    GoTo(u16),
}

/// Something that the host started.
pub(super) struct Activation {
    /// The place of its first procedure in the frames.
    pub frames: usize,
    /// What it waits for, and where the answer goes.
    pub waiting: Option<(super::Request, To)>,
    pub answer: Option<Outcome>,
    pub result: Value,
    /// Whether a function of the host waits for it, so that it cannot stop in between.
    pub is_nested: bool,
    /// Where the program below stood when this began.
    pub stood: Stand,
}

impl Machine {
    /// Begins the registers of a procedure behind its arguments.
    pub(super) fn enter(&mut self, code: Rc<Code>, base: usize, after: After) -> Outcome<()> {
        let procedure = &code.procedure;
        let end = base + usize::from(procedure.registers);
        if self.frames.len() >= MOST_FRAMES || end > MOST_VALUES {
            return Err(Fault::error(28));
        }
        if self.stack.len() < end {
            self.stack.resize(end.max(256).next_power_of_two().min(MOST_VALUES), Value::Empty);
        }
        let arguments = base + 1 + usize::from(procedure.has_object) + procedure.parameters.len();
        let mut first = procedure.first.iter();
        self.stack[base] = first.next().cloned().unwrap_or_default();
        for slot in &mut self.stack[arguments..end] {
            *slot = first.next().cloned().unwrap_or_default();
        }
        let top = self.top;
        self.top = end;
        self.frames.push(Frame {
            code,
            base,
            step: 0,
            handler: Handler::Off,
            failed: None,
            subs: Vec::new(),
            spills: Vec::new(),
            after,
            top,
        });
        Ok(())
    }

    /// Ends the procedure that runs. Its result goes where it belongs.
    pub(super) fn leave(&mut self) -> Outcome<()> {
        let Some(frame) = self.frames.pop() else { return Ok(()) };
        let procedure = &frame.code.procedure;
        let end = frame.base + usize::from(procedure.registers);
        let first_argument = frame.base + 1 + usize::from(procedure.has_object);
        if frame.spills.is_empty() && matches!(frame.after, After::Result) {
            let (arguments, others) = self.stack[first_argument..end].split_at_mut(procedure.parameters.len());
            arguments.fill_with(|| Value::Missing);
            others.fill_with(|| Value::Empty);
            if procedure.has_object {
                self.stack[frame.base + 1] = Value::Empty;
            }
            self.top = frame.top;
            return Ok(());
        }
        // What a parameter with `ByRef` was given goes back to its place.
        let spilled: SmallVec<[(usize, Value); 2]> = frame
            .spills
            .iter()
            .enumerate()
            .map(|(at, parameter)| (first_argument + usize::from(*parameter), std::mem::take(&mut self.stack[end + at])))
            .collect();
        let arguments = if matches!(frame.after, After::Continue(_)) {
            let range = first_argument..first_argument + procedure.parameters.len();
            let mut arguments: Vec<Value> = self.stack[range].to_vec();
            for (at, value) in &spilled {
                arguments[at - first_argument] = value.clone();
            }
            arguments
        } else {
            Vec::new()
        };
        for slot in &mut self.stack[frame.base + 1..end] {
            *slot = Value::Empty;
        }
        // An argument that is not missing now is one that the procedure changed.
        for slot in &mut self.stack[first_argument..first_argument + procedure.parameters.len()] {
            *slot = Value::Missing;
        }
        for (at, value) in spilled {
            self.stack[at] = value;
        }
        self.top = frame.top;
        match frame.after {
            After::Result => Ok(()),
            After::Give(value) => {
                self.stack[frame.base] = value;
                Ok(())
            }
            After::Continue(mut pending) => {
                let result = std::mem::take(&mut self.stack[frame.base]);
                pending.finished.push(Finished { result, arguments });
                self.go_on(pending)
            }
        }
    }

    /// Runs the next procedure of a continuation, or what comes after the last one.
    fn go_on(&mut self, mut pending: Box<Pending>) -> Outcome<()> {
        if let Some(call) = pending.calls.next() {
            return self.enter_planned(call, After::Continue(pending));
        }
        let to = pending.to;
        let result = match pending.then.take() {
            Some(then) => then(self, std::mem::take(&mut pending.finished)),
            None => Ok(pending.finished.pop().map(|last| last.result).unwrap_or_default()),
        };
        match result {
            Ok(value) => {
                self.give(to, value);
                Ok(())
            }
            Err(fault) => self.postpone(fault, to),
        }
    }

    /// Handles what is no error: a question for the host, or procedures that run first.
    pub(super) fn postpone(&mut self, fault: Fault, to: To) -> Outcome<()> {
        match fault.into_kind() {
            crate::fault::FaultKind::Run(continuation) => self.begin(continuation, to),
            crate::fault::FaultKind::Ask(request) => {
                if let Some(activation) = self.activations.last_mut() {
                    if activation.is_nested {
                        // A function of the host waits, so nobody could answer.
                        return Err(Fault::error(5));
                    }
                    activation.waiting = Some((request, to));
                }
                Ok(())
            }
            crate::fault::FaultKind::Error(info) => Err(Fault::info(info)),
            crate::fault::FaultKind::End => Err(Fault::end()),
        }
    }

    pub(super) fn begin(&mut self, continuation: Continuation, to: To) -> Outcome<()> {
        let calls = continuation.calls.into_iter();
        self.go_on(Box::new(Pending { calls, finished: Vec::new(), then: continuation.then, to }))
    }

    pub(super) fn give(&mut self, to: To, value: Value) {
        match to {
            To::Register(at) => self.stack[at] = value,
            To::Activation => {
                if let Some(activation) = self.activations.last_mut() {
                    activation.result = value;
                }
            }
            To::Nowhere => {}
        }
    }

    /// Enters a procedure with arguments that are values.
    fn enter_planned(&mut self, call: Planned, after: After) -> Outcome<()> {
        let code = match call.procedure {
            Called::Index(at) => self.code(at),
            Called::Code(code) => code,
        };
        let arguments = if call.is_bound {
            call.arguments.into()
        } else {
            self.bind(&code.procedure, call.arguments.into(), &[], CallKind::Method)?
        };
        self.enter_with(code, self.top, call.this, arguments, after)
    }

    /// Enters a procedure with one value for each parameter.
    fn enter_with(
        &mut self,
        code: Rc<Code>,
        base: usize,
        this: Option<Object>,
        arguments: Arguments,
        after: After,
    ) -> Outcome<()> {
        let procedure = code.procedure.clone();
        let first = base + 1 + usize::from(procedure.has_object);
        let end = base + usize::from(procedure.registers) + procedure.parameters.len();
        if end > MOST_VALUES {
            return Err(Fault::error(28));
        }
        if self.stack.len() < end {
            self.stack.resize(end.max(256).next_power_of_two().min(MOST_VALUES), Value::Empty);
        }
        if procedure.has_object {
            self.stack[base + 1] = this.into();
        }
        for (at, value) in arguments.into_iter().enumerate() {
            self.stack[first + at] = value;
        }
        self.enter(code, base, after)?;
        // A parameter with `ByRef` needs a place.
        let spill = base + usize::from(procedure.registers);
        for (at, parameter) in procedure.parameters.iter().enumerate() {
            if parameter.is_by_ref && !self.stack[first + at].is_place() {
                let Some(frame) = self.frames.last_mut() else { break };
                let place = spill + frame.spills.len();
                frame.spills.push(at as u16);
                self.stack[place] = std::mem::replace(&mut self.stack[first + at], Value::OnStack(place as u32));
                self.top = place + 1;
            }
        }
        Ok(())
    }

    /// Gives each parameter of a procedure its argument.
    fn bind(&mut self, procedure: &Procedure, mut arguments: Arguments, names: &[Rc<str>], kind: CallKind) -> Outcome<Arguments> {
        let parameters = &procedure.parameters;
        // The new value of a property is its last parameter, also where others before it are left out.
        let changed =
            matches!(kind, CallKind::Let | CallKind::Set).then(|| arguments.split_off_last(1).into_iter().next()).flatten();
        let mut bound: Arguments = SmallVec::from_elem(Value::Missing, parameters.len());
        let named = arguments.split_off_last(names.len());
        for (name, value) in names.iter().zip(named) {
            let fits = |parameter: &crate::program::Parameter| ferroui_visualbasic_syntax::is_same_name(&parameter.name, name);
            let at = parameters.iter().position(fits).ok_or_else(|| Fault::error(448))?;
            bound[at] = value;
        }
        let list = parameters.iter().position(|parameter| parameter.is_list);
        if list.is_none() && arguments.len() + usize::from(changed.is_some()) > parameters.len() {
            return Err(Fault::error(450));
        }
        let mut rest = Vec::new();
        for (at, value) in arguments.into_iter().enumerate() {
            match list {
                Some(list) if at >= list => rest.push(value),
                _ => bound[at] = value,
            }
        }
        if let Some(list) = list {
            bound[list] = Value::list(Type::Variant, rest);
        }
        if let (Some(value), Some(last)) = (changed, bound.last_mut()) {
            *last = value;
        }
        for (parameter, value) in parameters.iter().zip(&mut bound) {
            if value.is_missing() && !parameter.is_list {
                *value = match &parameter.usual {
                    Some(usual) => usual.clone(),
                    None if parameter.kind == Type::Variant => Value::Missing,
                    None => return Err(Fault::error(449)),
                };
                if value.is_missing() && parameter.usual.is_none() {
                    return Err(Fault::error(449));
                }
            } else if !value.is_place() && !matches!(parameter.kind, Type::Variant) {
                *value = self.convert(value, &parameter.kind)?;
            }
        }
        Ok(bound)
    }

    /// Calls a linked function, whose arguments are in the registers from `first` on: the result,
    /// the object, and the others.
    pub(super) fn call_linked(&mut self, linked: &Linked, has_object: bool, first: usize, count: usize) -> Outcome {
        let Linked::Function { function, this } = linked else { return Err(Fault::error(438)) };
        let (this, arguments) = if has_object {
            match &self.stack[first + 1] {
                Value::Object(Some(object)) => (Some(object.clone()), first + 2),
                Value::Object(None) => return Err(Fault::error(91)),
                _ => return Err(Fault::error(424)),
            }
        } else {
            (this.clone(), first + 1)
        };
        function(&mut Call { machine: self, this, first: arguments, count })
    }

    /// Calls a function of a library with arguments that are values.
    fn call_function(
        &mut self,
        function: &Rc<dyn Fn(&mut Call<'_>) -> Outcome>,
        this: Option<Object>,
        arguments: &[Value],
    ) -> Outcome {
        let first = self.top;
        let end = first + arguments.len();
        if end > MOST_VALUES {
            return Err(Fault::error(28));
        }
        if self.stack.len() < end {
            self.stack.resize(end.max(256).next_power_of_two().min(MOST_VALUES), Value::Empty);
        }
        self.stack[first..end].clone_from_slice(arguments);
        self.top = end;
        let result = function(&mut Call { machine: self, this, first, count: arguments.len() });
        self.top = first;
        for slot in &mut self.stack[first..end] {
            *slot = Value::Empty;
        }
        result
    }

    /// Gives each parameter of a function of a library its argument.
    fn bind_function(
        &mut self,
        signature: &Signature,
        mut arguments: Arguments,
        names: &[Rc<str>],
        kind: CallKind,
    ) -> Outcome<Arguments> {
        let parameters = &signature.parameters;
        let changed =
            matches!(kind, CallKind::Let | CallKind::Set).then(|| arguments.split_off_last(1).into_iter().next()).flatten();
        let mut bound: Arguments = SmallVec::from_elem(Value::Missing, parameters.len());
        let named = arguments.split_off_last(names.len());
        for (name, value) in names.iter().zip(named) {
            let fits = |parameter: &crate::ParameterInfo| ferroui_visualbasic_syntax::is_same_name(&parameter.name, name);
            bound[parameters.iter().position(fits).ok_or_else(|| Fault::error(448))?] = value;
        }
        let list = parameters.iter().position(|parameter| parameter.is_list);
        if list.is_none() && arguments.len() + usize::from(changed.is_some()) > parameters.len() {
            return Err(Fault::error(450));
        }
        let mut rest = Vec::new();
        for (at, value) in arguments.into_iter().enumerate() {
            match list {
                Some(list) if at >= list => rest.push(value),
                _ => bound[at] = value,
            }
        }
        if let Some(list) = list {
            bound[list] = Value::list(Type::Variant, rest);
        }
        if let (Some(value), Some(last)) = (changed, bound.last_mut()) {
            *last = value;
        }
        for (parameter, value) in parameters.iter().zip(&mut bound) {
            if value.is_missing() {
                if !parameter.is_optional {
                    return Err(Fault::error(449));
                }
            } else if let (TypeInfo::Basic(of), false) = (&parameter.of, parameter.is_list) {
                *value = self.convert(value, of)?;
            }
        }
        Ok(bound)
    }

    /// The value that an object stands for; other values are themselves.
    pub fn plain(&mut self, value: &Value) -> Outcome {
        let mut value = value.clone();
        for _ in 0..8 {
            match &value {
                Value::Object(Some(object)) => value = self.invoke(&object.clone(), "", CallKind::Get, &[])?,
                Value::Object(None) => return Err(Fault::error(91)),
                _ => return Ok(value),
            }
        }
        Err(Fault::error(438))
    }

    /// The new value of a property: what an object stands for, or itself where that is no value.
    pub(super) fn offered(&mut self, value: Value) -> Outcome {
        if !value.is_object() {
            return Ok(value);
        }
        match self.plain(&value) {
            Err(fault) if matches!(fault.number(), 438 | 449 | 450) => Ok(value),
            other => other,
        }
    }

    /// Uses a member of an object by its name, which is in lower case. Without a name it is the
    /// member that stands for the object. The procedures of the program that this calls cannot
    /// wait for the host.
    pub fn invoke(&mut self, object: &Object, name: &str, kind: CallKind, arguments: &[Value]) -> Outcome {
        match self.find(object, name, kind, arguments.into(), &[])? {
            Found::Value(value) => Ok(value),
            Found::Call(planned) => self.call(planned).map(|finished| finished.result),
        }
    }

    /// Like [`Self::invoke`], for a function of the host that is done with it: the procedures of the
    /// program can wait for the host, as the function returns what comes here.
    pub fn call_by_name(&mut self, object: &Object, name: &str, kind: CallKind, arguments: &[Value]) -> Outcome {
        match self.find(object, name, kind, arguments.into(), &[])? {
            Found::Value(value) => Ok(value),
            Found::Call(planned) => Err(Fault::run(Continuation { calls: vec![planned], then: None })),
        }
    }

    /// What `TypeName` gives.
    pub fn type_name(&self, value: &Value) -> String {
        match value {
            Value::Record(record) => {
                let of = self.program.records.get(usize::from(record.kind));
                of.map_or_else(|| value.type_name(), |of| of.name.to_string())
            }
            other => other.type_name(),
        }
    }

    /// An element of an array, or what an object gives for indexes.
    pub(super) fn index(&mut self, value: &Value, arguments: &[Value]) -> Outcome {
        match value {
            Value::Array(array) => {
                let mut indexes = SmallVec::<[i32; 3]>::new();
                for argument in arguments {
                    indexes.push(self.plain(argument)?.to_i32()?);
                }
                array.get(&indexes).ok_or_else(|| Fault::error(9))
            }
            Value::Object(Some(object)) => self.invoke(object, "", CallKind::Get, arguments),
            Value::Object(None) => Err(Fault::error(91)),
            _ => Err(Fault::mismatch()),
        }
    }

    /// Changes an element of what a property gave.
    fn change_element(&mut self, value: &Value, kind: CallKind, arguments: &[Value]) -> Outcome {
        const NO_OBJECT: i32 = 451;
        match value {
            Value::Object(Some(object)) => self.invoke(object, "", kind, arguments),
            Value::Object(None) => Err(Fault::error(91)),
            _ => Err(Fault::error(NO_OBJECT)),
        }
    }

    /// `object.Item(1) = value` where `Item` can only be read and gives an object changes the member
    /// that stands for that object.
    fn change_result(&mut self, object: &Object, name: &str, arguments: &[Value]) -> Outcome {
        let Some((value, arguments)) = arguments.split_last() else { return Err(Fault::error(450)) };
        let Value::Object(Some(result)) = self.invoke(object, name, CallKind::Get, arguments)? else {
            return Err(Fault::error(438));
        };
        // It ends here where nothing can be changed, as an object may give itself.
        let can_change = match result.instance() {
            Some(instance) => {
                let module = &self.program.modules[usize::from(instance.module)];
                let is_let =
                    |own: &crate::ClassMember| own.kind == CallKind::Let && Some(&*own.name) == module.default.as_deref();
                module.members.iter().any(is_let)
            }
            None => self.class_of(&result).is_some_and(|(library, class)| {
                let class = &self.libraries[library].classes[class];
                class.default_name().is_some_and(|name| class.member(&name.to_lowercase(), CallKind::Let).is_some())
            }),
        };
        if !can_change {
            return Err(Fault::error(438));
        }
        self.invoke(&result, "", CallKind::Let, std::slice::from_ref(value))
    }

    /// Finds a member and calls it where it is a function of the host.
    fn find(
        &mut self,
        object: &Object,
        name: &str,
        kind: CallKind,
        mut arguments: Arguments,
        names: &[Rc<str>],
    ) -> Outcome<Found> {
        if let Some(instance) = object.instance() {
            let program = self.program.clone();
            let module = &program.modules[usize::from(instance.module)];
            let wanted = if name.is_empty() { module.default.as_deref().unwrap_or_default() } else { name };
            let is_read = matches!(kind, CallKind::Get | CallKind::Method);
            let of = |kind: CallKind| {
                module.members.iter().find(|member| member.is_public && member.kind == kind && &*member.name == wanted)
            };
            let member = match kind {
                _ if wanted.is_empty() => None,
                CallKind::Get | CallKind::Method => of(CallKind::Get).or_else(|| of(CallKind::Method)),
                CallKind::Let => of(CallKind::Let),
                CallKind::Set => of(CallKind::Set).or_else(|| of(CallKind::Let)),
            };
            // `object.Items(1) = value` where `Items` gives an object changes an element of that.
            if !is_read && arguments.len() > 1 {
                let value = match of(CallKind::Get).map(|member| member.target) {
                    Some(Target::Field(field)) => Some(instance.fields.borrow()[usize::from(field)].clone()),
                    Some(Target::Procedure(at)) if program.procedures[usize::from(at)].parameters.is_empty() => {
                        Some(self.call(Planned::new(at, Some(object.clone()), Vec::new()))?.result)
                    }
                    _ => None,
                };
                if let Some(value) = value {
                    return self.change_element(&value, kind, &arguments).map(Found::Value);
                }
            }
            if let (Some(_), CallKind::Let, Some(last)) = (member, kind, arguments.last_mut()) {
                *last = self.offered(std::mem::take(last))?;
            }
            match member.map(|member| member.target) {
                Some(Target::Procedure(at)) => {
                    let procedure = &program.procedures[usize::from(at)];
                    // `list(1)` of a property without parameters is an element of what it gives.
                    if is_read && procedure.parameters.is_empty() && !arguments.is_empty() {
                        let value = self.call(Planned::new(at, Some(object.clone()), Vec::new()))?.result;
                        return self.index(&value, &arguments).map(Found::Value);
                    }
                    let arguments = self.bind(procedure, arguments, names, kind)?;
                    return Ok(Found::Call(Planned {
                        is_bound: true,
                        ..Planned::new(at, Some(object.clone()), arguments.into_vec())
                    }));
                }
                Some(Target::Field(field)) => {
                    let field = usize::from(field);
                    if is_read {
                        let value = instance.fields.borrow()[field].clone();
                        return if arguments.is_empty() {
                            Ok(Found::Value(value))
                        } else {
                            self.index(&value, &arguments).map(Found::Value)
                        };
                    }
                    let value = arguments.last().cloned().ok_or_else(|| Fault::error(450))?;
                    let value = self.convert(&value, &module.fields[field].kind)?;
                    self.set_field(object, field, value)?;
                    return Ok(Found::Value(Value::Empty));
                }
                None if kind == CallKind::Let && of(CallKind::Get).is_some() => {
                    return self.change_result(object, wanted, &arguments).map(Found::Value);
                }
                None if instance.inner.is_none() => return Err(Fault::error(438)),
                None => {}
            }
        }
        let (library, class) = self.class_of(object).ok_or_else(|| Fault::error(438))?;
        let library = self.libraries[library].clone();
        let class = &library.classes[class];
        let folded;
        let name = if name.is_empty() {
            folded = class.default_name().ok_or_else(|| Fault::error(438))?.to_lowercase();
            folded.as_str()
        } else {
            name
        };
        if matches!(kind, CallKind::Let | CallKind::Set) && arguments.len() > 1 {
            let own = class.member(name, kind).map_or(0, |own| class.members[own].signature().parameters.len());
            let read = class.member(name, CallKind::Get).map(|read| &class.members[read]);
            if let Some(read) = read.filter(|read| own < 2 && read.signature().parameters.is_empty()) {
                let value = self.call_function(&read.function, Some(object.clone()), &[])?;
                return self.change_element(&value, kind, &arguments).map(Found::Value);
            }
        }
        // `shape.TextRange = "text"`, where the property only gives an object, is for the usual property of
        // that, as it is when the class is known.
        if kind == CallKind::Let && arguments.len() == 1 && class.member(name, kind).is_none() {
            let read = class.member(name, CallKind::Get).map(|read| &class.members[read]);
            if let Some(read) = read.filter(|read| read.signature().parameters.is_empty()) {
                let value = self.call_function(&read.function, Some(object.clone()), &[])?;
                if matches!(value, Value::Object(_)) {
                    return self.change_element(&value, kind, &arguments).map(Found::Value);
                }
            }
        }
        let Some(member) = class.member(name, kind) else {
            if kind == CallKind::Let && class.member(name, CallKind::Get).is_some() {
                return self.change_result(object, name, &arguments).map(Found::Value);
            }
            // A control of a form is a member by its name.
            let part = object.host().and_then(|host| host.part(name)).ok_or_else(|| Fault::error(438))?;
            return match kind {
                CallKind::Get | CallKind::Method if arguments.is_empty() => Ok(Found::Value(part.into())),
                CallKind::Get | CallKind::Method => self.index(&part.into(), &arguments).map(Found::Value),
                _ => self.invoke(&part, "", kind, &arguments).map(Found::Value),
            };
        };
        let member = &class.members[member];
        let signature = member.signature();
        if matches!(kind, CallKind::Get | CallKind::Method) && signature.parameters.is_empty() && !arguments.is_empty() {
            let value = self.call_function(&member.function, Some(object.clone()), &[])?;
            return self.index(&value, &arguments).map(Found::Value);
        }
        if let (CallKind::Let, Some(last)) = (kind, arguments.last_mut()) {
            if !signature.parameters.last().is_some_and(|parameter| parameter.takes_objects) {
                *last = self.offered(std::mem::take(last))?;
            }
        }
        let arguments = self.bind_function(signature, arguments, names, kind)?;
        self.call_function(&member.function, Some(object.clone()), &arguments).map(Found::Value)
    }

    /// Calls a member by its name for a step of the program. The object is behind the result, and
    /// the arguments are behind the object.
    pub(super) fn call_late(&mut self, call: &LateCall, first: usize) -> Outcome<()> {
        let count = usize::from(call.count);
        let receiver = self.follow(&self.stack[first + 1])?;
        let arguments: Arguments = self.stack[first + 2..first + 2 + count].iter().cloned().collect();
        let object = match &receiver {
            // What `For Each` goes through is known from the object.
            Value::Object(Some(_)) if &*call.name == "_newenum" => {
                self.stack[first] = receiver;
                return Ok(());
            }
            Value::Object(Some(object)) => object.clone(),
            Value::Object(None) => return Err(Fault::error(91)),
            Value::Array(_) if call.name.is_empty() && call.kind != CallKind::Let => {
                self.stack[first] = self.index(&receiver, &arguments)?;
                return Ok(());
            }
            _ if call.name.is_empty() && count == 0 => {
                self.stack[first] = receiver;
                return Ok(());
            }
            _ => return Err(Fault::error(424)),
        };
        match self.find(&object, &call.name, call.kind, arguments, &call.names)? {
            Found::Value(value) => {
                self.stack[first] = value;
                self.stack[first + 1] = Value::Empty;
                for slot in &mut self.stack[first + 2..first + 2 + count] {
                    *slot = Value::Missing;
                }
                Ok(())
            }
            Found::Call(planned) => {
                let Called::Index(at) = planned.procedure else { return Err(Fault::error(51)) };
                let code = self.code(at);
                self.enter_with(code, first, planned.this, planned.arguments.into(), After::Result)
            }
        }
    }

    /// Calls a member of a class of the program, on an object of it or of one that implements it.
    pub(super) fn call_member(&mut self, first: usize, class: u16, member: u16) -> Outcome<()> {
        let object = match &self.stack[first + 1] {
            Value::Object(Some(object)) => object.clone(),
            Value::Object(None) => return Err(Fault::error(91)),
            _ => return Err(Fault::error(424)),
        };
        let instance = object.instance().ok_or_else(|| Fault::error(438))?;
        let program = self.program.clone();
        let module = &program.modules[usize::from(instance.module)];
        let target = if instance.module == class {
            Some(module.members[usize::from(member)].target)
        } else {
            let interface = module.interfaces.iter().find(|(own, _)| *own == class);
            interface.and_then(|(_, targets)| targets.get(usize::from(member)).copied().flatten())
        };
        match target.ok_or_else(|| Fault::error(438))? {
            Target::Procedure(at) => {
                let code = self.code(at);
                self.enter(code, first, After::Result)
            }
            Target::Field(field) => {
                let field = usize::from(field);
                let kind = program.modules[usize::from(class)].members[usize::from(member)].kind;
                if matches!(kind, CallKind::Get | CallKind::Method) {
                    let value = instance.fields.borrow()[field].clone();
                    self.stack[first] = value;
                } else {
                    let value = std::mem::take(&mut self.stack[first + 2]);
                    self.set_field(&object, field, value)?;
                }
                self.stack[first + 1] = Value::Empty;
                Ok(())
            }
        }
    }

    /// Makes an object of a class. `Class_Initialize` runs before the program goes on.
    pub(super) fn make(&mut self, first: usize, class: u16) -> Outcome<()> {
        let program = self.program.clone();
        match program.classes.get(usize::from(class)) {
            Some(crate::ClassInfo::Module(module)) => self.make_instance(first, *module),
            Some(crate::ClassInfo::Library { library, class }) => {
                let found = self.libraries.iter().find(|own| own.name.eq_ignore_ascii_case(library)).cloned();
                let create = found.and_then(|library| library.class_named(class).and_then(|at| library.classes[at].create));
                let object = create.ok_or_else(|| Fault::error(429))?(self)?;
                self.stack[first] = object.into();
                Ok(())
            }
            None => Err(Fault::error(51)),
        }
    }

    pub(super) fn make_instance(&mut self, first: usize, module: u16) -> Outcome<()> {
        let object = self.instance(module);
        match self.program.modules[usize::from(module)].initialize {
            Some(initialize) => {
                let code = self.code(initialize);
                self.stack[first + 1] = object.clone().into();
                self.enter(code, first, After::Give(object.into()))
            }
            None => {
                self.stack[first] = object.into();
                Ok(())
            }
        }
    }

    /// Makes an object of a class of the program for the host, such as a form.
    pub fn create(&mut self, module: &str) -> Outcome<Object> {
        let at = self.program.module_named(module).ok_or_else(|| Fault::error(429))?;
        let object = self.instance(at);
        if let Some(initialize) = self.program.modules[usize::from(at)].initialize {
            self.call(Planned::new(initialize, Some(object.clone()), Vec::new()))?;
        }
        Ok(object)
    }

    /// The object that a module of a class has of itself. It is made when it is used first.
    pub(super) fn predeclared(&mut self, first: usize, module: u16) -> Outcome<()> {
        let global = self.program.modules[usize::from(module)].predeclared.ok_or_else(|| Fault::error(51))?;
        if let Value::Object(Some(object)) = &self.globals[usize::from(global)] {
            self.stack[first] = object.clone().into();
            return Ok(());
        }
        let object = self.instance(module);
        self.globals[usize::from(global)] = object.clone().into();
        match self.program.modules[usize::from(module)].initialize {
            Some(initialize) => {
                let code = self.code(initialize);
                self.stack[first + 1] = object.clone().into();
                self.enter(code, first, After::Give(object.into()))
            }
            None => {
                self.stack[first] = object.into();
                Ok(())
            }
        }
    }

    /// Gives a variable of an object a value from outside.
    fn set_field(&mut self, object: &Object, field: usize, value: Value) -> Outcome<()> {
        let instance = object.instance().ok_or_else(|| Fault::error(51))?;
        let module = &self.program.modules[usize::from(instance.module)];
        if module.handlers.iter().any(|handlers| usize::from(handlers.field) == field) {
            return Self::connect(object, field as u16, value);
        }
        let old = std::mem::replace(&mut instance.fields.borrow_mut()[field], value);
        drop(old);
        Ok(())
    }

    /// Gives a variable declared `WithEvents` an object, whose events come to the object that has
    /// the variable from now on.
    pub(super) fn connect(receiver: &Object, field: u16, value: Value) -> Outcome<()> {
        let instance = receiver.instance().ok_or_else(|| Fault::error(51))?;
        let old = std::mem::replace(&mut instance.fields.borrow_mut()[usize::from(field)], value.clone());
        if let Value::Object(Some(old)) = &old {
            if let Some(connections) = old.connections().or_else(|| old.host()?.connections()) {
                connections.disconnect(receiver, field);
            }
        }
        if let Value::Object(Some(source)) = &value {
            let connections = source.connections().or_else(|| source.host()?.connections());
            connections.ok_or_else(|| Fault::error(459))?.connect(receiver, field);
        }
        Ok(())
    }

    /// The procedures for an event of an object.
    pub fn handlers(&self, connections: &crate::Connections, event: &str, arguments: &[Value]) -> Vec<Planned> {
        let mut planned = Vec::new();
        for (receiver, field) in connections.receivers() {
            // An object of the host can have listeners of several programs.
            let Some(instance) = receiver.instance().filter(|own| Rc::ptr_eq(&own.graveyard, &self.graveyard)) else {
                continue;
            };
            let Some(module) = self.program.modules.get(usize::from(instance.module)) else { continue };
            let handlers = module.handlers.iter().filter(|handlers| handlers.field == field);
            for (name, procedure) in handlers.flat_map(|handlers| &handlers.events) {
                if name.eq_ignore_ascii_case(event) {
                    // A handler can have fewer parameters than the event, but not more.
                    let count = self.program.procedures[usize::from(*procedure)].parameters.len();
                    let arguments = arguments.iter().take(count).cloned().collect();
                    planned.push(Planned::new(*procedure, Some(receiver.clone()), arguments));
                }
            }
        }
        planned
    }

    /// Raises an event of an object of the host. The procedures for it run when the function of
    /// the host that raises it is done, or with the next [`Self::run`].
    pub fn raise(&mut self, connections: &crate::Connections, event: &str, arguments: &[Value]) {
        let planned = self.handlers(connections, event, arguments);
        self.queue.extend(planned);
    }

    /// Plans the call of a method of an object, or of a procedure of a module, by its name.
    pub fn plan(&self, object: &Object, name: &str, arguments: Vec<Value>) -> Option<Planned> {
        let module = &self.program.modules[usize::from(object.instance()?.module)];
        let mut procedures = module.procedures.iter().copied();
        let at = procedures.find(|at| self.program.procedures[usize::from(*at)].name.eq_ignore_ascii_case(name))?;
        Some(Planned::new(at, Some(object.clone()), arguments))
    }

    /// Plans the call of a procedure by its name, such as `Module1.Main`. A procedure of a class
    /// that has an object of itself, such as that of a sheet, is called on it.
    pub fn plan_named(&self, name: &str, arguments: Vec<Value>) -> Option<Planned> {
        let at = self.program.procedure_named(name)?;
        let module = &self.program.modules[usize::from(self.program.procedures[usize::from(at)].module)];
        let this = module.predeclared.and_then(|global| match &self.globals[usize::from(global)] {
            Value::Object(object) => object.clone(),
            _ => None,
        });
        Some(Planned::new(at, this, arguments))
    }

    /// Runs a procedure to its end for a function of the host. It cannot wait for the user.
    pub fn call(&mut self, planned: Planned) -> Outcome<Finished> {
        if self.activations.iter().filter(|activation| activation.is_nested).count() >= MOST_NESTED {
            return Err(Fault::error(28));
        }
        let frames = self.frames.len();
        let stood = std::mem::take(&mut self.stand);
        self.activations.push(Activation { frames, waiting: None, answer: None, result: Value::Empty, is_nested: true, stood });
        let finished: Rc<std::cell::RefCell<Finished>> = Rc::default();
        let given = finished.clone();
        let then: Then = Box::new(move |_, mut results| {
            *given.borrow_mut() = results.pop().unwrap_or_default();
            Ok(Value::Empty)
        });
        let begun = self.begin(Continuation { calls: vec![planned], then: Some(then) }, To::Activation);
        let result = begun.and_then(|()| self.run_nested());
        self.unwind_to(frames);
        self.end_activation();
        result?;
        let finished = finished.take();
        Ok(finished)
    }

    /// Takes frames away, with what is in their registers.
    pub(super) fn unwind_to(&mut self, frames: usize) {
        while self.frames.len() > frames {
            let Some(frame) = self.frames.pop() else { break };
            let end = frame.base + usize::from(frame.code.procedure.registers) + frame.spills.len();
            for slot in &mut self.stack[frame.base..end] {
                *slot = Value::Empty;
            }
            self.top = frame.top;
        }
    }
}

enum Found {
    Value(Value),
    Call(Planned),
}

trait SplitLast {
    fn split_off_last(&mut self, count: usize) -> Arguments;
}

impl SplitLast for Arguments {
    /// Takes the last arguments, which have names.
    fn split_off_last(&mut self, count: usize) -> Arguments {
        let at = self.len().saturating_sub(count);
        self.drain(at..).collect()
    }
}
