//! The steps of a program.

use super::calls::{Continuation, Handler, To};
use super::{Code, Linked, Machine, Planned, Progress};
use crate::object::Enumerator;
use crate::operators::power;
use crate::program::Op;
use crate::{Array, Fault, Object, Outcome, Text, Type, Value};
use std::cmp::Ordering;
use std::rc::Rc;

/// Why the steps of a procedure stopped.
enum Turn {
    /// Another procedure runs now.
    Frame,
    /// A function of the host asked for something, or started procedures.
    Postponed(Fault, To),
    Yielded,
    Paused,
}

/// The values of `For Each` over an array.
struct Elements {
    array: Rc<Array>,
    at: usize,
}

fn order(one: &Value, two: &Value, ignores_case: bool, fits: fn(Ordering) -> bool) -> Outcome {
    Ok(one.order(two, ignores_case)?.map_or(Value::Null, |order| Value::Boolean(fits(order))))
}

/// Whether a condition holds. `Null` does not.
fn holds(value: &Value) -> Outcome<bool> {
    match value {
        Value::Boolean(value) => Ok(*value),
        Value::Null => Ok(false),
        other => other.to_bool(),
    }
}

impl Machine {
    /// Runs the program until it is done, until it needs its host, or until the budget is used up:
    /// so many calls and loops.
    pub fn run(&mut self, budget: u32) -> Progress {
        self.fuel = budget.max(1);
        if !self.queue.is_empty() && self.activations.last().is_none_or(|last| last.waiting.is_some()) {
            let calls = std::mem::take(&mut self.queue);
            if let Err(fault) = self.start(Continuation { calls, then: None }) {
                return fault.as_error().map_or(Progress::Ended, |info| Progress::Failed(info.clone()));
            }
        }
        loop {
            let Some(activation) = self.activations.last_mut() else { return Progress::Idle };
            if let Some((request, to)) = &activation.waiting {
                let to = *to;
                let Some(answer) = activation.answer.take() else { return Progress::Waiting(request.clone()) };
                activation.waiting = None;
                let taken = match answer {
                    Ok(value) => {
                        self.give(to, value);
                        Ok(())
                    }
                    Err(fault) => self.postpone(fault, to),
                };
                if let Err(fault) = taken {
                    if let Some(progress) = self.handle(fault) {
                        return progress;
                    }
                }
                continue;
            }
            if self.frames.len() <= activation.frames {
                let result = std::mem::take(&mut activation.result);
                self.activations.pop();
                return Progress::Finished(result);
            }
            if let Some(progress) = self.turn() {
                return progress;
            }
        }
    }

    /// Runs the last activation to its end, for a function of the host.
    pub(super) fn run_nested(&mut self) -> Outcome<()> {
        let frames = self.activations.last().map_or(0, |activation| activation.frames);
        while self.frames.len() > frames {
            match self.turn() {
                None | Some(Progress::Yielded) => self.fuel = self.fuel.max(1_000),
                Some(Progress::Failed(info)) => return Err(Fault::info(info)),
                // A breakpoint cannot stop a function of the host.
                Some(Progress::Paused) => {}
                Some(_) => return Err(Fault::end()),
            }
        }
        Ok(())
    }

    /// Answers a [`Progress::Waiting`] with a value, or with an error.
    pub fn answer(&mut self, answer: Outcome) {
        if let Some(activation) = self.activations.iter_mut().rev().find(|own| own.waiting.is_some() && own.answer.is_none()) {
            activation.answer = Some(answer);
        }
    }

    /// Answers the request for a form, which need not be the last one.
    pub fn answer_form(&mut self, form: &Object) {
        let waits = |activation: &&mut super::Activation| {
            matches!(&activation.waiting, Some((super::Request::Form(own), _)) if own.is(form)) && activation.answer.is_none()
        };
        if let Some(activation) = self.activations.iter_mut().rev().find(waits) {
            activation.answer = Some(Ok(Value::Empty));
        }
    }

    /// Whether anything runs or waits.
    pub fn is_running(&self) -> bool {
        !self.activations.is_empty()
    }

    /// Runs the last procedure until another one runs.
    fn turn(&mut self) -> Option<Progress> {
        let frame = self.frames.last()?;
        let (code, base, mut step) = (frame.code.clone(), frame.base, frame.step);
        let turn = if self.is_watched() {
            self.steps::<true>(&code, base, &mut step)
        } else {
            // What was passed is over, unless the program still waits behind other code.
            if !self.stands && self.passes.is_some_and(|(depth, _)| depth == self.frames.len()) {
                self.passes = None;
            }
            self.steps::<false>(&code, base, &mut step)
        };
        match turn {
            Ok(Turn::Frame) => None,
            Ok(Turn::Yielded) => Some(Progress::Yielded),
            Ok(Turn::Paused) => Some(Progress::Paused),
            Ok(Turn::Postponed(fault, to)) => match self.postpone(fault, to) {
                Ok(()) => None,
                Err(fault) => self.handle(fault),
            },
            Err(fault) => {
                // The frame tells where the error is.
                if let Some(frame) = self.frames.last_mut().filter(|frame| frame.base == base && Rc::ptr_eq(&frame.code, &code)) {
                    frame.step = step;
                }
                match fault.as_error() {
                    Some(_) => self.handle(fault),
                    None => match self.postpone(fault, To::Nowhere) {
                        Ok(()) => None,
                        Err(fault) => self.handle(fault),
                    },
                }
            }
        }
    }

    fn mark(&mut self, step: u16) {
        if let Some(frame) = self.frames.last_mut() {
            frame.step = step;
        }
    }

    /// Procedures for events and for objects that are gone.
    fn take_queue(&mut self) -> Option<Turn> {
        let gone = std::mem::take(&mut *self.graveyard.terminations.borrow_mut());
        for object in gone {
            let terminate = object.instance().and_then(|instance| self.program.modules[usize::from(instance.module)].terminate);
            if let Some(terminate) = terminate {
                self.queue.push(Planned::new(terminate, Some(object), Vec::new()));
            }
        }
        if self.queue.is_empty() {
            return None;
        }
        let calls = std::mem::take(&mut self.queue);
        Some(Turn::Postponed(Fault::run(Continuation { calls, then: None }), To::Nowhere))
    }

    fn has_queue(&self) -> bool {
        !self.queue.is_empty() || !self.graveyard.terminations.borrow().is_empty()
    }

    #[expect(clippy::too_many_lines, reason = "one arm for each step of the machine")]
    fn steps<const WATCHED: bool>(&mut self, code: &Rc<Code>, base: usize, step: &mut u16) -> Outcome<Turn> {
        let procedure = &*code.procedure;
        macro_rules! at {
            ($register:expr) => {
                base + usize::from($register)
            };
        }
        macro_rules! get {
            ($register:expr) => {
                self.stack[base + usize::from($register)]
            };
        }
        macro_rules! long {
            ($register:expr) => {
                match &self.stack[base + usize::from($register)] {
                    Value::Long(value) => *value,
                    other => other.to_i32()?,
                }
            };
        }
        macro_rules! integer {
            ($register:expr) => {
                match &self.stack[base + usize::from($register)] {
                    Value::Integer(value) => *value,
                    other => other.to_i16()?,
                }
            };
        }
        macro_rules! double {
            ($register:expr) => {
                match &self.stack[base + usize::from($register)] {
                    Value::Double(value) => *value,
                    Value::Long(value) => f64::from(*value),
                    other => other.to_f64()?,
                }
            };
        }
        // A value for an operator: an object stands for its usual member.
        macro_rules! plain {
            ($register:expr) => {{
                let at = base + usize::from($register);
                if self.stack[at].is_object() {
                    let value = self.stack[at].clone();
                    self.stack[at] = self.plain(&value)?;
                }
            }};
        }
        macro_rules! operate {
            ($to:expr, $one:expr, $two:expr, $operate:expr) => {{
                plain!($one);
                plain!($two);
                let value = $operate(&get!($one), &get!($two))?;
                get!($to) = value;
            }};
        }
        macro_rules! compare {
            ($to:expr, $one:expr, $two:expr, $text:expr, $fits:expr) => {{
                plain!($one);
                plain!($two);
                let value = order(&get!($one), &get!($two), $text, $fits)?;
                get!($to) = value;
            }};
        }
        macro_rules! jump {
            ($target:expr) => {{
                let target: u16 = $target;
                if target < *step {
                    self.fuel = self.fuel.saturating_sub(1);
                    if self.fuel == 0 {
                        self.mark(target);
                        return Ok(Turn::Yielded);
                    }
                }
                *step = target;
            }};
        }
        loop {
            if WATCHED && self.pauses_at(code, *step) {
                self.mark(*step);
                self.pause(*step);
                return Ok(Turn::Paused);
            }
            if !WATCHED {
                let (below, registers) = self.stack.split_at_mut(base);
                super::simple::run(procedure, below, registers, &mut self.globals, step, &mut self.fuel);
            }
            let Some(op) = procedure.code.get(usize::from(*step)) else { return Err(Fault::error(51)) };
            *step += 1;
            match *op {
                Op::Clear { to } => get!(to) = Value::Empty,
                Op::Copy { to, from } => {
                    let value = get!(from).clone();
                    get!(to) = value;
                }
                Op::Move { to, from } => {
                    let value = std::mem::take(&mut get!(from));
                    get!(to) = value;
                }
                Op::Constant { to, index } => get!(to) = procedure.constants[usize::from(index)].clone(),
                Op::Integer { to, value } => get!(to) = Value::Integer(value as i16),
                Op::Long { to, low, high } => get!(to) = Value::Long((u32::from(high) << 16 | u32::from(low)) as i32),
                Op::Boolean { to, value } => get!(to) = Value::Boolean(value != 0),
                Op::Global { to, index } => get!(to) = self.globals[usize::from(index)].clone(),
                Op::SetGlobal { index, from } => {
                    let value = get!(from).clone();
                    self.globals[usize::from(index)] = value;
                }
                Op::Field { to, index } => {
                    let value = match &get!(1_u16) {
                        Value::Object(Some(me)) => match me.instance() {
                            Some(instance) => instance.fields.borrow()[usize::from(index)].clone(),
                            None => return Err(Fault::error(51)),
                        },
                        _ => return Err(Fault::error(91)),
                    };
                    get!(to) = value;
                }
                Op::SetField { index, from } => {
                    let value = get!(from).clone();
                    let old = match &get!(1_u16) {
                        Value::Object(Some(me)) => match me.instance() {
                            Some(instance) => std::mem::replace(&mut instance.fields.borrow_mut()[usize::from(index)], value),
                            None => return Err(Fault::error(51)),
                        },
                        _ => return Err(Fault::error(91)),
                    };
                    drop(old);
                }
                Op::Follow { to, reference } => {
                    let value = match &get!(reference) {
                        Value::OnStack(at) => self.stack[*at as usize].clone(),
                        other => self.follow(other)?,
                    };
                    get!(to) = value;
                }
                Op::SetFollowed { reference, from } => {
                    let value = get!(from).clone();
                    match &get!(reference) {
                        Value::OnStack(at) => {
                            let at = *at as usize;
                            self.stack[at] = value;
                        }
                        other if other.is_place() => {
                            let other = other.clone();
                            self.store_at(&other, value)?;
                        }
                        _ => get!(reference) = value,
                    }
                }
                Op::Get { to, place } => {
                    let value = self.get_place(&procedure.places[usize::from(place)], base)?;
                    get!(to) = value;
                }
                Op::Put { place, from } => {
                    let value = get!(from).clone();
                    self.put_place(&procedure.places[usize::from(place)], base, value)?;
                }
                Op::Refer { to, place } => {
                    let value = self.refer(&procedure.places[usize::from(place)], base)?;
                    get!(to) = value;
                }
                Op::Item { to, array, index } => {
                    let index = long!(index);
                    let value = match &get!(array) {
                        Value::Array(array) => array.get(&[index]).ok_or_else(|| Fault::error(9))?,
                        _ => return Err(Fault::mismatch()),
                    };
                    get!(to) = value;
                }
                Op::PutItem { array, index, from } => {
                    let index = long!(index);
                    let value = get!(from).clone();
                    match &mut get!(array) {
                        Value::Array(array) => {
                            let place = array.place(&[index]).ok_or_else(|| Fault::error(9))?;
                            Rc::make_mut(array).set_at(place, value)?;
                        }
                        _ => return Err(Fault::mismatch()),
                    }
                }
                Op::Let { to, from } => {
                    let value = get!(from).clone();
                    if let Value::Object(Some(object)) = &get!(to) {
                        let object = object.clone();
                        self.invoke(&object, "", crate::CallKind::Let, &[value])?;
                    } else {
                        get!(to) = value;
                    }
                }
                Op::PutLet { place, from } => {
                    let place = &procedure.places[usize::from(place)];
                    let value = get!(from).clone();
                    match self.get_place(place, base)? {
                        Value::Object(Some(object)) => {
                            self.invoke(&object, "", crate::CallKind::Let, &[value])?;
                        }
                        _ => self.put_place(place, base, value)?,
                    }
                }
                Op::Convert { to, from, kind } => {
                    let kind = &procedure.types[usize::from(kind)];
                    let value = match (&get!(from), kind) {
                        (Value::Long(value), Type::Double) => Value::Double(f64::from(*value)),
                        (Value::Integer(value), Type::Long) => Value::Long(i32::from(*value)),
                        (value @ (Value::Object(_) | Value::String(_)), _) => {
                            let value = value.clone();
                            self.convert(&value, kind)?
                        }
                        (value, _) => value.to_kind(kind, 1900)?,
                    };
                    get!(to) = value;
                }
                Op::LongToDouble { to, from } => get!(to) = Value::Double(f64::from(long!(from))),
                Op::IntegerToLong { to, from } => get!(to) = Value::Long(i32::from(integer!(from))),
                Op::Plain { to, from } => {
                    let value = get!(from).clone();
                    let value = if value.is_object() { self.plain(&value)? } else { value };
                    get!(to) = value;
                }
                Op::ToNumber { to, from } => {
                    plain!(from);
                    let value = match &get!(from) {
                        text @ Value::String(_) => Value::Double(text.to_f64()?),
                        other => other.clone(),
                    };
                    get!(to) = value;
                }
                Op::ToText { to, from } => {
                    plain!(from);
                    let value = match &get!(from) {
                        Value::Null => Value::Null,
                        other => Value::String(other.to_text()?),
                    };
                    get!(to) = value;
                }
                Op::CheckObject { register, kind } => {
                    let value = match &get!(register) {
                        value if value.is_place() => self.follow(value)?,
                        value => value.clone(),
                    };
                    match (&value, &procedure.types[usize::from(kind)]) {
                        (Value::Object(Some(object)), Type::Class(class)) if !self.is_of_class(object, *class) => {
                            return Err(Fault::mismatch());
                        }
                        (Value::Object(_), _) => {}
                        _ => return Err(Fault::error(424)),
                    }
                }

                Op::AddInteger { to, one, two } => {
                    let value = integer!(one).checked_add(integer!(two)).ok_or_else(Fault::overflow)?;
                    get!(to) = Value::Integer(value);
                }
                Op::SubtractInteger { to, one, two } => {
                    let value = integer!(one).checked_sub(integer!(two)).ok_or_else(Fault::overflow)?;
                    get!(to) = Value::Integer(value);
                }
                Op::MultiplyInteger { to, one, two } => {
                    let value = integer!(one).checked_mul(integer!(two)).ok_or_else(Fault::overflow)?;
                    get!(to) = Value::Integer(value);
                }
                Op::AddLong { to, one, two } => {
                    let value = long!(one).checked_add(long!(two)).ok_or_else(Fault::overflow)?;
                    get!(to) = Value::Long(value);
                }
                Op::SubtractLong { to, one, two } => {
                    let value = long!(one).checked_sub(long!(two)).ok_or_else(Fault::overflow)?;
                    get!(to) = Value::Long(value);
                }
                Op::MultiplyLong { to, one, two } => {
                    let value = long!(one).checked_mul(long!(two)).ok_or_else(Fault::overflow)?;
                    get!(to) = Value::Long(value);
                }
                Op::DivideLong { to, one, two } => {
                    let (one, two) = (long!(one), long!(two));
                    if two == 0 {
                        return Err(Fault::error(11));
                    }
                    get!(to) = Value::Long(one.checked_div(two).ok_or_else(Fault::overflow)?);
                }
                Op::ModuloLong { to, one, two } => {
                    let (one, two) = (long!(one), long!(two));
                    if two == 0 {
                        return Err(Fault::error(11));
                    }
                    get!(to) = Value::Long(one.wrapping_rem(two));
                }
                Op::AddSmall { to, one, value } => {
                    let value = long!(one).checked_add(i32::from(value as i16)).ok_or_else(Fault::overflow)?;
                    get!(to) = Value::Long(value);
                }
                Op::AddDouble { to, one, two } => get!(to) = Value::Double(finite(double!(one) + double!(two))?),
                Op::SubtractDouble { to, one, two } => get!(to) = Value::Double(finite(double!(one) - double!(two))?),
                Op::MultiplyDouble { to, one, two } => get!(to) = Value::Double(finite(double!(one) * double!(two))?),
                Op::DivideDouble { to, one, two } => {
                    let (one, two) = (double!(one), double!(two));
                    if two == 0.0 {
                        return Err(Fault::error(if one == 0.0 { 6 } else { 11 }));
                    }
                    get!(to) = Value::Double(finite(one / two)?);
                }

                Op::Add { to, one, two } => operate!(to, one, two, Value::add),
                Op::Subtract { to, one, two } => operate!(to, one, two, Value::subtract),
                Op::Multiply { to, one, two } => operate!(to, one, two, Value::multiply),
                Op::Divide { to, one, two } => operate!(to, one, two, Value::divide),
                Op::DivideWhole { to, one, two } => operate!(to, one, two, Value::divide_whole),
                Op::Modulo { to, one, two } => operate!(to, one, two, Value::modulo),
                Op::Power { to, one, two } => match (&get!(one), &get!(two)) {
                    (Value::Double(one), Value::Double(two)) => get!(to) = Value::Double(power(*one, *two)?),
                    _ => operate!(to, one, two, Value::power),
                },
                Op::Join { to, one, two } => operate!(to, one, two, Value::join),
                Op::Append { to, from } => {
                    plain!(from);
                    if matches!(get!(to), Value::String(_)) {
                        let text = match &get!(from) {
                            Value::String(text) => text.clone(),
                            Value::Null => Text::default(),
                            other => other.to_text()?,
                        };
                        if let Value::String(own) = &mut get!(to) {
                            own.push(text.units());
                        }
                    } else {
                        plain!(to);
                        let value = get!(to).join(&get!(from))?;
                        get!(to) = value;
                    }
                }
                Op::And { to, one, two } => operate!(to, one, two, Value::and),
                Op::Or { to, one, two } => operate!(to, one, two, Value::or),
                Op::Xor { to, one, two } => operate!(to, one, two, Value::xor),
                Op::Equivalent { to, one, two } => operate!(to, one, two, Value::equivalent),
                Op::Implies { to, one, two } => operate!(to, one, two, Value::implies),
                Op::Not { to, from } => {
                    plain!(from);
                    let value = get!(from).not()?;
                    get!(to) = value;
                }
                Op::Negate { to, from } => {
                    plain!(from);
                    let value = get!(from).negate()?;
                    get!(to) = value;
                }

                Op::Equal { to, one, two } => compare!(to, one, two, false, Ordering::is_eq),
                Op::Unequal { to, one, two } => compare!(to, one, two, false, Ordering::is_ne),
                Op::Less { to, one, two } => compare!(to, one, two, false, Ordering::is_lt),
                Op::LessEqual { to, one, two } => compare!(to, one, two, false, Ordering::is_le),
                Op::Greater { to, one, two } => compare!(to, one, two, false, Ordering::is_gt),
                Op::GreaterEqual { to, one, two } => compare!(to, one, two, false, Ordering::is_ge),
                Op::EqualText { to, one, two } => compare!(to, one, two, true, Ordering::is_eq),
                Op::UnequalText { to, one, two } => compare!(to, one, two, true, Ordering::is_ne),
                Op::LessText { to, one, two } => compare!(to, one, two, true, Ordering::is_lt),
                Op::LessEqualText { to, one, two } => compare!(to, one, two, true, Ordering::is_le),
                Op::GreaterText { to, one, two } => compare!(to, one, two, true, Ordering::is_gt),
                Op::GreaterEqualText { to, one, two } => compare!(to, one, two, true, Ordering::is_ge),
                Op::Is { to, one, two } => {
                    let value = match (&get!(one), &get!(two)) {
                        (Value::Object(one), Value::Object(two)) => match (one, two) {
                            (None, None) => true,
                            (Some(one), Some(two)) => one.is(two),
                            _ => false,
                        },
                        _ => return Err(Fault::error(424)),
                    };
                    get!(to) = Value::Boolean(value);
                }
                Op::Like { to, one, two } => operate!(to, one, two, |one: &Value, two: &Value| one.like(two, false)),
                Op::LikeText { to, one, two } => operate!(to, one, two, |one: &Value, two: &Value| one.like(two, true)),
                Op::IsType { to, object, kind } => {
                    let value = match (&get!(object), &procedure.types[usize::from(kind)]) {
                        (Value::Object(None), _) => return Err(Fault::error(91)),
                        (Value::Object(Some(object)), Type::Class(class)) => self.is_of_class(object, *class),
                        (Value::Object(Some(_)), _) => true,
                        _ => return Err(Fault::error(424)),
                    };
                    get!(to) = Value::Boolean(value);
                }

                Op::Jump { target } => jump!(target),
                Op::JumpIf { condition, target } => {
                    plain!(condition);
                    if holds(&get!(condition))? {
                        jump!(target);
                    }
                }
                Op::JumpUnless { condition, target } => {
                    plain!(condition);
                    if !holds(&get!(condition))? {
                        jump!(target);
                    }
                }
                Op::UnlessEqual { one, two, target } => {
                    if long!(one) != long!(two) {
                        jump!(target);
                    }
                }
                Op::UnlessUnequal { one, two, target } => {
                    if long!(one) == long!(two) {
                        jump!(target);
                    }
                }
                Op::UnlessLess { one, two, target } => {
                    if long!(one) >= long!(two) {
                        jump!(target);
                    }
                }
                Op::UnlessLessEqual { one, two, target } => {
                    if long!(one) > long!(two) {
                        jump!(target);
                    }
                }
                Op::UnlessGreater { one, two, target } => {
                    if long!(one) <= long!(two) {
                        jump!(target);
                    }
                }
                Op::UnlessGreaterEqual { one, two, target } => {
                    if long!(one) < long!(two) {
                        jump!(target);
                    }
                }
                Op::JumpIfObject { object, target } => {
                    if matches!(get!(object), Value::Object(Some(_))) {
                        jump!(target);
                    }
                }
                Op::JumpIfMissing { register, target } => {
                    if get!(register).is_missing() {
                        jump!(target);
                    }
                }
                Op::First { variable, state, exit } => {
                    let goes = match (&get!(variable), &get!(state), &get!(state + 1)) {
                        (Value::Long(value), Value::Long(last), Value::Long(by)) => {
                            if *by >= 0 {
                                value <= last
                            } else {
                                value >= last
                            }
                        }
                        (value, last, by) => is_inside(value, last, by)?,
                    };
                    if !goes {
                        jump!(exit);
                    }
                }
                Op::Next { variable, state, body } => {
                    let (next, goes) = match (&get!(variable), &get!(state), &get!(state + 1)) {
                        (Value::Long(value), Value::Long(last), Value::Long(by)) => {
                            let next = value.checked_add(*by).ok_or_else(Fault::overflow)?;
                            (Value::Long(next), if *by >= 0 { next <= *last } else { next >= *last })
                        }
                        (Value::Integer(value), last @ Value::Integer(_), by @ Value::Integer(short)) => {
                            let next = Value::Integer(value.checked_add(*short).ok_or_else(Fault::overflow)?);
                            let goes = is_inside(&next, last, by)?;
                            (next, goes)
                        }
                        // A jump led into the loop.
                        (_, Value::Empty, Value::Empty) => return Err(Fault::error(92)),
                        (value, last, by) => {
                            let next = value.add(by)?;
                            let goes = is_inside(&next, last, by)?;
                            (next, goes)
                        }
                    };
                    get!(variable) = next;
                    if goes {
                        jump!(body);
                    }
                }
                Op::Each { state, group } => {
                    let value = get!(group).clone();
                    let value = if value.is_place() { self.follow(&value)? } else { value };
                    get!(state) = self.enumerate(&value)?.into();
                }
                Op::EachNext { state, to, exit } => {
                    let value = match &get!(state) {
                        Value::Object(Some(object)) => {
                            let object = object.clone();
                            match object.downcast::<Enumerator>() {
                                Some(items) => items.next(self)?,
                                None => return Err(Fault::error(92)),
                            }
                        }
                        _ => return Err(Fault::error(92)),
                    };
                    match value {
                        Some(value) => get!(to) = value,
                        None => {
                            get!(state) = Value::Empty;
                            jump!(exit);
                        }
                    }
                }

                Op::Call { procedure, first } => {
                    self.mark(*step);
                    let called = match &self.codes[usize::from(procedure)] {
                        Some(called) => called.clone(),
                        None => self.code(procedure),
                    };
                    self.enter(called, at!(first), super::calls::After::Result)?;
                    self.fuel = self.fuel.saturating_sub(1);
                    return Ok(if self.fuel == 0 { Turn::Yielded } else { Turn::Frame });
                }
                Op::CallMember { first, class, member } => {
                    self.mark(*step);
                    let frames = self.frames.len();
                    self.call_member(at!(first), class, member)?;
                    if self.frames.len() != frames {
                        return Ok(Turn::Frame);
                    }
                }
                Op::CallHost { link, first, count } => {
                    let info = &procedure.links[usize::from(link)];
                    let linked: &Linked = &code.links[usize::from(link)];
                    let called = self.call_linked(linked, info.has_object, at!(first), usize::from(count));
                    if !info.changes {
                        // Nothing keeps an object, and no array is there twice.
                        let arguments = at!(first) + 1;
                        for slot in &mut self.stack[arguments..arguments + usize::from(info.has_object) + usize::from(count)] {
                            *slot = Value::Empty;
                        }
                    }
                    match called {
                        Ok(value) => get!(first) = value,
                        Err(fault) if fault.as_error().is_none() => {
                            self.mark(*step);
                            return Ok(Turn::Postponed(fault, To::Register(at!(first))));
                        }
                        Err(fault) => return Err(fault),
                    }
                    if self.has_queue() {
                        self.mark(*step);
                        if let Some(turn) = self.take_queue() {
                            return Ok(turn);
                        }
                    }
                }
                Op::CallLate { call, first } => {
                    self.mark(*step);
                    let frames = self.frames.len();
                    match self.call_late(&procedure.calls[usize::from(call)], at!(first)) {
                        Ok(()) if self.frames.len() != frames => return Ok(Turn::Frame),
                        Ok(()) => {}
                        Err(fault) if fault.as_error().is_none() => {
                            return Ok(Turn::Postponed(fault, To::Register(at!(first))));
                        }
                        Err(fault) => return Err(fault),
                    }
                    if self.has_queue() {
                        if let Some(turn) = self.take_queue() {
                            return Ok(turn);
                        }
                    }
                }
                Op::CallDeclared { declared, first } => {
                    let program = self.program.clone();
                    let declared = &program.declared[usize::from(declared)];
                    let from = at!(first) + 1;
                    let mut arguments = self.stack[from..from + usize::from(declared.count)].to_vec();
                    for argument in &mut arguments {
                        *argument = self.follow(argument)?;
                    }
                    let environment = self.environment.clone();
                    let result = environment.call_declared(&declared.library, &declared.function, &mut arguments)?;
                    for (at, value) in arguments.into_iter().enumerate() {
                        let place = self.stack[from + at].clone();
                        if place.is_place() {
                            self.store_at(&place, value)?;
                        }
                    }
                    get!(first) = match &declared.result {
                        Some(kind) => self.convert(&result, kind)?,
                        None => result,
                    };
                }
                Op::New { first, class } => {
                    self.mark(*step);
                    let frames = self.frames.len();
                    self.make(at!(first), class)?;
                    if self.frames.len() != frames {
                        return Ok(Turn::Frame);
                    }
                }
                Op::Predeclared { first, module } => {
                    self.mark(*step);
                    let frames = self.frames.len();
                    self.predeclared(at!(first), module)?;
                    if self.frames.len() != frames {
                        return Ok(Turn::Frame);
                    }
                }
                Op::Raise { event, first, count } => {
                    let name = procedure.constants[usize::from(event)].to_str()?;
                    let me = get!(1_u16).to_object()?;
                    let arguments = self.stack[at!(first)..at!(first) + usize::from(count)].to_vec();
                    let calls = me.connections().map(|own| self.handlers(own, &name, &arguments)).unwrap_or_default();
                    if !calls.is_empty() {
                        self.mark(*step);
                        return Ok(Turn::Postponed(Fault::run(Continuation { calls, then: None }), To::Nowhere));
                    }
                }
                Op::Connect { field, from } => {
                    let me = get!(1_u16).to_object()?;
                    let value = get!(from).clone();
                    let Some(instance) = me.instance() else { return Err(Fault::error(51)) };
                    let old = std::mem::replace(&mut instance.fields.borrow_mut()[usize::from(field)], value.clone());
                    if let Value::Object(Some(old)) = &old {
                        if let Some(connections) = old.connections() {
                            connections.disconnect(&me, field);
                        }
                    }
                    if let Value::Object(Some(source)) = &value {
                        let connections = source.connections().or_else(|| source.host()?.connections());
                        connections.ok_or_else(|| Fault::error(459))?.connect(&me, field);
                    }
                }
                Op::Return {} => {
                    self.forget_error();
                    self.leave()?;
                    if self.has_queue() {
                        if let Some(turn) = self.take_queue() {
                            return Ok(turn);
                        }
                    }
                    return Ok(Turn::Frame);
                }
                Op::List { to, first, count } => {
                    let from = at!(first);
                    let mut items = Vec::with_capacity(usize::from(count));
                    for slot in &mut self.stack[from..from + usize::from(count)] {
                        items.push(std::mem::take(slot));
                    }
                    get!(to) = Value::list(Type::Variant, items);
                }
                Op::ReDim { size } => {
                    let size = &procedure.sizes[usize::from(size)];
                    self.resize(size, &procedure.places[usize::from(size.place)], base)?;
                }
                Op::Erase { place } => self.erase(&procedure.places[usize::from(place)], base)?,
                Op::Settle {} => {
                    if self.has_queue() {
                        self.mark(*step);
                        if let Some(turn) = self.take_queue() {
                            return Ok(turn);
                        }
                    }
                }

                Op::OnErrorGoTo { target } => self.set_handler(Handler::GoTo(target)),
                Op::OnErrorNext {} => self.set_handler(Handler::Next),
                Op::OnErrorOff {} => self.set_handler(Handler::Off),
                Op::OnErrorForget {} => {
                    self.forget_error();
                    if let Some(frame) = self.frames.last_mut() {
                        frame.failed = None;
                    }
                }
                Op::Resume {} | Op::ResumeNext {} => {
                    self.resume(matches!(op, Op::ResumeNext {}))?;
                    return Ok(Turn::Frame);
                }
                Op::ResumeAt { target } => {
                    self.resume(true)?;
                    *step = target;
                }
                Op::Fail { number } => {
                    plain!(number);
                    return Err(match &get!(number) {
                        Value::String(text) => Fault::described(51, text.clone()),
                        number => Fault::error(number.to_i32()?),
                    });
                }
                Op::GoSub { target } => {
                    let back = *step;
                    if let Some(frame) = self.frames.last_mut() {
                        if frame.subs.len() >= super::MOST_FRAMES {
                            return Err(Fault::error(28));
                        }
                        frame.subs.push(back);
                    }
                    jump!(target);
                }
                Op::EndSub {} => {
                    let back = self.frames.last_mut().and_then(|frame| frame.subs.pop());
                    jump!(back.ok_or_else(|| Fault::error(3))?);
                }
                Op::OnNumber { number, list } | Op::OnNumberSub { number, list } => {
                    plain!(number);
                    let number = get!(number).to_i32()?;
                    if !(0..=255).contains(&number) {
                        return Err(Fault::argument());
                    }
                    let targets = &procedure.jumps[usize::from(list)];
                    if let Some(target) = (number as usize).checked_sub(1).and_then(|at| targets.get(at)) {
                        let back = *step;
                        if let (Op::OnNumberSub { .. }, Some(frame)) = (op, self.frames.last_mut()) {
                            frame.subs.push(back);
                        }
                        jump!(*target);
                    }
                }
                Op::End {} => return Err(Fault::end()),
                Op::Stop {} => {
                    if std::mem::take(&mut self.stands) {
                        self.passes = None;
                        continue;
                    }
                    let stop = *step - 1;
                    self.mark(stop);
                    self.pause(stop);
                    self.stands = true;
                    return Ok(Turn::Paused);
                }
            }
        }
    }

    fn set_handler(&mut self, handler: Handler) {
        self.forget_error();
        if let Some(frame) = self.frames.last_mut() {
            frame.handler = handler;
        }
    }

    /// What `For Each` goes through.
    fn enumerate(&mut self, group: &Value) -> Outcome<Object> {
        match group {
            Value::Array(array) => {
                let mut elements = Elements { array: array.clone(), at: 0 };
                Ok(Enumerator::object(Box::new(move |_| {
                    elements.at += 1;
                    Ok(elements.array.at(elements.at - 1))
                })))
            }
            Value::Object(None) => Err(Fault::error(91)),
            Value::Object(Some(object)) => {
                if object.downcast::<Enumerator>().is_some() {
                    return Ok(object.clone());
                }
                if let Some(instance) = object.instance() {
                    let program = self.program.clone();
                    if let Some(items) = &program.modules[usize::from(instance.module)].items {
                        let value = self.invoke(object, items, crate::CallKind::Get, &[])?;
                        return self.enumerate(&value);
                    }
                }
                let (library, class) = self.class_of(object).ok_or_else(|| Fault::error(438))?;
                let items = self.libraries[library].classes[class].items.clone().ok_or_else(|| Fault::error(438))?;
                Ok(Enumerator::object(items(self, object)?))
            }
            _ => Err(Fault::mismatch()),
        }
    }
}

fn finite(value: f64) -> Outcome<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Fault::overflow())
    }
}

/// Whether a loop goes on with a value.
fn is_inside(value: &Value, last: &Value, by: &Value) -> Outcome<bool> {
    let is_down = by.order(&Value::Integer(0), false)? == Some(Ordering::Less);
    let order = value.order(last, false)?;
    Ok(order.is_some_and(|order| if is_down { order.is_ge() } else { order.is_le() }))
}
