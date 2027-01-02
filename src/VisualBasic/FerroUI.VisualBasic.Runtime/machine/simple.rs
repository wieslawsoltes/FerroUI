//! The steps that most of the time goes into: numbers in registers.

use crate::program::{Base, Step};
use crate::{Op, Procedure, Value};
use std::cmp::Ordering;
use std::rc::Rc;

/// The order of two numbers. Other values are compared elsewhere.
#[inline]
fn order(one: &Value, two: &Value) -> Option<Ordering> {
    match (one, two) {
        (Value::Long(one), Value::Long(two)) => Some(one.cmp(two)),
        (Value::Double(one), Value::Double(two)) => one.partial_cmp(two),
        (Value::Integer(one), Value::Integer(two)) => Some(one.cmp(two)),
        (Value::Long(one), Value::Integer(two)) => Some(one.cmp(&i32::from(*two))),
        (Value::Integer(one), Value::Long(two)) => Some(i32::from(*one).cmp(two)),
        (Value::Double(one), Value::Long(two)) => one.partial_cmp(&f64::from(*two)),
        (Value::Double(one), Value::Integer(two)) => one.partial_cmp(&f64::from(*two)),
        (Value::Long(one), Value::Double(two)) => f64::from(*one).partial_cmp(two),
        _ => None,
    }
}

/// A number, or a value that has nothing to let go of.
#[inline]
fn simple(value: &Value) -> Option<Value> {
    Some(match value {
        Value::Empty => Value::Empty,
        Value::Boolean(value) => Value::Boolean(*value),
        Value::Byte(value) => Value::Byte(*value),
        Value::Integer(value) => Value::Integer(*value),
        Value::Long(value) => Value::Long(*value),
        Value::LongLong(value) => Value::LongLong(*value),
        Value::Single(value) => Value::Single(*value),
        Value::Double(value) => Value::Double(*value),
        Value::Currency(value) => Value::Currency(*value),
        Value::Date(value) => Value::Date(*value),
        _ => return None,
    })
}

#[inline]
fn set_long(slot: &mut Value, value: i32) {
    match slot {
        Value::Long(own) => *own = value,
        other => *other = Value::Long(value),
    }
}

#[inline]
fn set_double(slot: &mut Value, value: f64) {
    match slot {
        Value::Double(own) => *own = value,
        other => *other = Value::Double(value),
    }
}

#[inline]
fn set_boolean(slot: &mut Value, value: bool) {
    match slot {
        Value::Boolean(own) => *own = value,
        other => *other = Value::Boolean(value),
    }
}

/// Runs steps from `step` on, until one comes that needs more than numbers in registers, or until
/// the budget is used up. That one is not begun, so that the machine can run it as any other.
/// `stack` is the stack up to the registers of the procedure.
#[expect(clippy::too_many_lines, reason = "one arm for each step")]
pub(super) fn run(
    procedure: &Procedure,
    stack: &mut [Value],
    registers: &mut [Value],
    globals: &mut [Value],
    step: &mut u16,
    fuel: &mut u32,
) {
    let code = procedure.code.as_slice();
    let mut at = usize::from(*step);
    let mut left = *fuel;
    macro_rules! get {
        ($register:expr) => {
            registers[usize::from($register)]
        };
    }
    macro_rules! long {
        ($register:expr) => {
            match &get!($register) {
                Value::Long(value) => *value,
                Value::Integer(value) => i32::from(*value),
                _ => break,
            }
        };
    }
    macro_rules! double {
        ($register:expr) => {
            match &get!($register) {
                Value::Double(value) => *value,
                Value::Long(value) => f64::from(*value),
                Value::Integer(value) => f64::from(*value),
                _ => break,
            }
        };
    }
    macro_rules! longs {
        ($to:expr, $one:expr, $two:expr, $checked:ident) => {{
            let Some(value) = long!($one).$checked(long!($two)) else { break };
            set_long(&mut get!($to), value);
        }};
    }
    macro_rules! doubles {
        ($to:expr, $one:expr, $two:expr, $operator:tt) => {{
            let value = double!($one) $operator double!($two);
            if !value.is_finite() {
                break;
            }
            set_double(&mut get!($to), value);
        }};
    }
    macro_rules! integers {
        ($to:expr, $one:expr, $two:expr, $checked:ident) => {{
            let (Value::Integer(one), Value::Integer(two)) = (&get!($one), &get!($two)) else { break };
            let Some(value) = one.$checked(*two) else { break };
            get!($to) = Value::Integer(value);
        }};
    }
    // Numbers of variants, whose types are known only now.
    macro_rules! numbers {
        ($to:expr, $one:expr, $two:expr, $checked:ident, $operator:tt) => {{
            match (&get!($one), &get!($two)) {
                (Value::Long(one), Value::Long(two)) => {
                    let Some(value) = one.$checked(*two) else { break };
                    set_long(&mut get!($to), value);
                }
                (Value::Integer(one), Value::Integer(two)) => {
                    let Some(value) = one.$checked(*two) else { break };
                    get!($to) = Value::Integer(value);
                }
                (Value::Long(one), Value::Integer(two)) => {
                    let Some(value) = one.$checked(i32::from(*two)) else { break };
                    set_long(&mut get!($to), value);
                }
                (Value::Double(_), Value::Double(_) | Value::Long(_) | Value::Integer(_))
                | (Value::Long(_) | Value::Integer(_), Value::Double(_)) => {
                    doubles!($to, $one, $two, $operator)
                }
                _ => break,
            }
        }};
    }
    macro_rules! wholes {
        ($to:expr, $one:expr, $two:expr, $checked:ident) => {{
            let value = match (&get!($one), &get!($two)) {
                (Value::Long(one), Value::Long(two)) => one.$checked(*two),
                (Value::Long(one), Value::Integer(two)) => one.$checked(i32::from(*two)),
                _ => break,
            };
            let Some(value) = value else { break };
            set_long(&mut get!($to), value);
        }};
    }
    macro_rules! compare {
        ($to:expr, $one:expr, $two:expr, $fits:expr) => {{
            let Some(order) = order(&get!($one), &get!($two)) else { break };
            set_boolean(&mut get!($to), $fits(order));
        }};
    }
    macro_rules! jump {
        ($target:expr) => {{
            let target = usize::from($target);
            if target <= at {
                // The machine gives control to its host.
                if left <= 1 {
                    break;
                }
                left -= 1;
            }
            at = target;
            continue;
        }};
    }
    macro_rules! copy {
        ($to:expr, $from:expr) => {{
            let Some(value) = simple($from) else { break };
            get!($to) = value;
        }};
    }
    while let Some(op) = code.get(at) {
        match *op {
            Op::AddLong { to, one, two } => longs!(to, one, two, checked_add),
            Op::SubtractLong { to, one, two } => longs!(to, one, two, checked_sub),
            Op::MultiplyLong { to, one, two } => longs!(to, one, two, checked_mul),
            Op::DivideLong { to, one, two } => longs!(to, one, two, checked_div),
            Op::ModuloLong { to, one, two } => longs!(to, one, two, checked_rem),
            Op::AddSmall { to, one, value } => {
                let Some(value) = long!(one).checked_add(i32::from(value as i16)) else { break };
                set_long(&mut get!(to), value);
            }
            Op::AddDouble { to, one, two } => doubles!(to, one, two, +),
            Op::SubtractDouble { to, one, two } => doubles!(to, one, two, -),
            Op::MultiplyDouble { to, one, two } => doubles!(to, one, two, *),
            Op::DivideDouble { to, one, two } => doubles!(to, one, two, /),
            Op::AddInteger { to, one, two } => integers!(to, one, two, checked_add),
            Op::SubtractInteger { to, one, two } => integers!(to, one, two, checked_sub),
            Op::MultiplyInteger { to, one, two } => integers!(to, one, two, checked_mul),
            Op::Add { to, one, two } => numbers!(to, one, two, checked_add, +),
            Op::Subtract { to, one, two } => numbers!(to, one, two, checked_sub, -),
            Op::Multiply { to, one, two } => numbers!(to, one, two, checked_mul, *),

            Op::DivideWhole { to, one, two } => wholes!(to, one, two, checked_div),
            Op::Modulo { to, one, two } => wholes!(to, one, two, checked_rem),

            Op::Copy { to, from } => copy!(to, &get!(from)),
            Op::Move { to, from } => {
                let value = std::mem::take(&mut get!(from));
                get!(to) = value;
            }
            Op::Long { to, low, high } => set_long(&mut get!(to), (u32::from(high) << 16 | u32::from(low)) as i32),
            Op::Integer { to, value } => get!(to) = Value::Integer(value as i16),
            Op::Boolean { to, value } => set_boolean(&mut get!(to), value != 0),
            Op::IntegerToLong { to, from } => {
                let Value::Integer(value) = &get!(from) else { break };
                let value = i32::from(*value);
                set_long(&mut get!(to), value);
            }
            Op::LongToDouble { to, from } => {
                let value = double!(from);
                set_double(&mut get!(to), value);
            }

            Op::Equal { to, one, two } => compare!(to, one, two, Ordering::is_eq),
            Op::Unequal { to, one, two } => compare!(to, one, two, Ordering::is_ne),
            Op::Less { to, one, two } => compare!(to, one, two, Ordering::is_lt),
            Op::LessEqual { to, one, two } => compare!(to, one, two, Ordering::is_le),
            Op::Greater { to, one, two } => compare!(to, one, two, Ordering::is_gt),
            Op::GreaterEqual { to, one, two } => compare!(to, one, two, Ordering::is_ge),

            Op::Jump { target } => jump!(target),
            Op::JumpIf { condition, target } => {
                let Value::Boolean(holds) = &get!(condition) else { break };
                if *holds {
                    jump!(target);
                }
            }
            Op::JumpUnless { condition, target } => {
                let Value::Boolean(holds) = &get!(condition) else { break };
                if !*holds {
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
            Op::Next { variable, state, body } => {
                let (Value::Long(last), Value::Long(by)) = (&get!(state), &get!(state + 1)) else { break };
                let (last, by) = (*last, *by);
                let Value::Long(value) = &mut get!(variable) else { break };
                let Some(next) = value.checked_add(by) else { break };
                let goes = if by >= 0 { next <= last } else { next >= last };
                if goes && left <= 1 {
                    break;
                }
                *value = next;
                if goes {
                    jump!(body);
                }
            }

            Op::Item { to, array, index } => {
                let index = long!(index);
                let Value::Array(array) = &get!(array) else { break };
                let Some(value) = array.place(&[index]).and_then(|place| array.at(place)) else { break };
                let Some(value) = simple(&value) else { break };
                get!(to) = value;
            }
            Op::PutItem { array, index, from } => {
                let index = long!(index);
                let Some(value) = simple(&get!(from)) else { break };
                let Value::Array(array) = &mut get!(array) else { break };
                let (Some(place), Some(array)) = (array.place(&[index]), Rc::get_mut(array)) else { break };
                if !array.set_simple(place, &value) {
                    break;
                }
            }
            Op::Get { to, place } => {
                let info = &procedure.places[usize::from(place)];
                let (array, first, count) = match (info.base, info.steps.as_slice()) {
                    (Base::Register(array), [Step::Item { first, count }]) => (&get!(array), *first, *count),
                    (Base::Global(array), [Step::Item { first, count }]) => (&globals[usize::from(array)], *first, *count),
                    _ => break,
                };
                let Value::Array(array) = array else { break };
                let value = match count {
                    1 => array.get(&[long!(first)]),
                    2 => array.get(&[long!(first), long!(first + 1)]),
                    _ => break,
                };
                let Some(value) = value.as_ref().and_then(simple) else { break };
                get!(to) = value;
            }
            Op::Put { place, from } => {
                let info = &procedure.places[usize::from(place)];
                let [Step::Item { first, count }] = info.steps.as_slice() else { break };
                let Some(value) = simple(&get!(from)) else { break };
                let indexes = match count {
                    1 => [long!(*first), 0],
                    2 => [long!(*first), long!(*first + 1)],
                    _ => break,
                };
                let array = match info.base {
                    Base::Register(array) => &mut get!(array),
                    Base::Global(array) => &mut globals[usize::from(array)],
                    _ => break,
                };
                let Value::Array(array) = array else { break };
                let place = array.place(&indexes[..usize::from(*count)]);
                let (Some(place), Some(array)) = (place, Rc::get_mut(array)) else { break };
                if !array.set_simple(place, &value) {
                    break;
                }
            }

            Op::Global { to, index } => copy!(to, &globals[usize::from(index)]),
            Op::SetGlobal { index, from } => {
                let Some(value) = simple(&get!(from)) else { break };
                let slot = &mut globals[usize::from(index)];
                if matches!(slot, Value::Object(Some(_))) {
                    break;
                }
                *slot = value;
            }
            Op::Follow { to, reference } => {
                let Value::OnStack(place) = &get!(reference) else { break };
                let Some(value) = stack.get(*place as usize).and_then(simple) else { break };
                get!(to) = value;
            }
            Op::SetFollowed { reference, from } => {
                let Value::OnStack(place) = &get!(reference) else { break };
                let place = *place as usize;
                let Some(value) = simple(&get!(from)) else { break };
                let Some(slot) = stack.get_mut(place).filter(|slot| simple(slot).is_some()) else { break };
                *slot = value;
            }
            Op::Field { to, index } => {
                let value = match &get!(1_u16) {
                    Value::Object(Some(me)) => match me.instance() {
                        Some(instance) => simple(&instance.fields.borrow()[usize::from(index)]),
                        None => break,
                    },
                    _ => break,
                };
                let Some(value) = value else { break };
                get!(to) = value;
            }
            Op::SetField { index, from } => {
                let Some(value) = simple(&get!(from)) else { break };
                let Value::Object(Some(me)) = &get!(1_u16) else { break };
                let Some(instance) = me.instance() else { break };
                let slot = &mut instance.fields.borrow_mut()[usize::from(index)];
                if simple(slot).is_none() {
                    break;
                }
                *slot = value;
            }
            _ => break,
        }
        at += 1;
    }
    *step = at as u16;
    *fuel = left;
}
