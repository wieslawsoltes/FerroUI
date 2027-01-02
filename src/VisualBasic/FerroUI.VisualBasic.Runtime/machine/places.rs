//! Variables with indexes and members behind them.

use super::Machine;
use crate::program::{Base, PlaceInfo, Resize, Step};
use crate::{Array, Fault, Object, Outcome, RecordType, Type, Value};
use smallvec::SmallVec;
use std::rc::Rc;

/// Where a value is that an argument refers to.
#[derive(Clone)]
pub struct Place {
    root: Root,
    steps: Vec<Fixed>,
}

#[derive(Clone)]
enum Root {
    Stack(u32),
    Module(u32),
    Field(Object, u16),
}

/// A step whose indexes are known.
#[derive(Clone, Copy)]
enum Fixed {
    Item(u32),
    Member(u16),
}

type Indexes = SmallVec<[i32; 3]>;

/// A step whose indexes are not yet looked up in the array.
enum Wanted {
    Item(Indexes),
    Member(u16),
}

/// What is at the end of a way.
enum Reached<T> {
    Value(T),
    /// An object is in the way, and these steps are left.
    Object(Object, usize),
}

fn member_of(value: &mut Value, member: u16) -> Outcome<&mut Value> {
    match value {
        Value::Record(record) => Rc::make_mut(record).members.get_mut(usize::from(member)).ok_or_else(Fault::mismatch),
        _ => Err(Fault::mismatch()),
    }
}

/// The element of an array, where a variant without an array has none.
fn array_of(value: &Value) -> Outcome<&Array> {
    match value {
        Value::Array(array) => Ok(array),
        _ => Err(Fault::mismatch()),
    }
}

/// What a value is stored in.
enum End<'v> {
    Value(&'v mut Value),
    Element(&'v mut Array, usize),
}

impl<'v> End<'v> {
    /// The value itself, which the elements of an array of numbers are not.
    fn value(self) -> Outcome<&'v mut Value> {
        match self {
            Self::Value(value) => Ok(value),
            Self::Element(array, place) => array.value_mut(place).ok_or_else(Fault::mismatch),
        }
    }

    fn store(self, value: Value) -> Outcome<()> {
        match self {
            Self::Value(target) => {
                *target = value;
                Ok(())
            }
            Self::Element(array, place) => array.set_at(place, value),
        }
    }
}

fn walk_fixed<'v>(value: &'v mut Value, steps: &[Fixed]) -> Outcome<End<'v>> {
    let mut end = End::Value(value);
    for step in steps {
        let value = end.value()?;
        end = match step {
            Fixed::Item(item) => match value {
                Value::Array(array) if (*item as usize) < array.len() => End::Element(Rc::make_mut(array), *item as usize),
                _ => return Err(Fault::error(9)),
            },
            Fixed::Member(member) => End::Value(member_of(value, *member)?),
        };
    }
    Ok(end)
}

/// Goes a way to its end.
fn walk<'v>(mut end: End<'v>, steps: &[Wanted], fixed: &mut Vec<Fixed>) -> Outcome<Reached<End<'v>>> {
    for (at, step) in steps.iter().enumerate() {
        let value = end.value()?;
        end = match step {
            Wanted::Item(indexes) => match value {
                Value::Object(Some(object)) => return Ok(Reached::Object(object.clone(), at)),
                Value::Object(None) => return Err(Fault::error(91)),
                Value::Array(array) => {
                    let place = array.place(indexes).ok_or_else(|| Fault::error(9))?;
                    fixed.push(Fixed::Item(place as u32));
                    End::Element(Rc::make_mut(array), place)
                }
                _ => return Err(Fault::mismatch()),
            },
            Wanted::Member(member) => {
                fixed.push(Fixed::Member(*member));
                End::Value(member_of(value, *member)?)
            }
        };
    }
    Ok(Reached::Value(end))
}

fn read(mut value: &Value, steps: &[Wanted]) -> Outcome<Reached<Value>> {
    for (at, step) in steps.iter().enumerate() {
        value = match step {
            Wanted::Item(indexes) => match value {
                Value::Object(Some(object)) => return Ok(Reached::Object(object.clone(), at)),
                Value::Object(None) => return Err(Fault::error(91)),
                other => {
                    let array = array_of(other)?;
                    let place = array.place(indexes).ok_or_else(|| Fault::error(9))?;
                    match array.value(place) {
                        Some(value) => value,
                        // A number has nothing behind it.
                        None if at + 1 == steps.len() => return Ok(Reached::Value(array.at(place).unwrap_or_default())),
                        None => return Err(Fault::mismatch()),
                    }
                }
            },
            Wanted::Member(member) => match value {
                Value::Record(record) => record.members.get(usize::from(*member)).ok_or_else(Fault::mismatch)?,
                _ => return Err(Fault::mismatch()),
            },
        };
    }
    Ok(Reached::Value(value.clone()))
}

impl Machine {
    /// Uses the value at a root.
    fn with_root<R>(&mut self, root: &Root, change: impl FnOnce(&mut Value) -> Outcome<R>) -> Outcome<R> {
        match root {
            Root::Stack(at) => change(self.stack.get_mut(*at as usize).ok_or_else(|| Fault::error(51))?),
            Root::Module(at) => change(self.globals.get_mut(*at as usize).ok_or_else(|| Fault::error(51))?),
            Root::Field(object, field) => {
                let instance = object.instance().ok_or_else(|| Fault::error(51))?;
                let mut fields = instance.fields.borrow_mut();
                change(fields.get_mut(usize::from(*field)).ok_or_else(|| Fault::error(51))?)
            }
        }
    }

    /// The value that a reference leads to. Other values are themselves.
    pub(crate) fn follow(&self, reference: &Value) -> Outcome {
        match reference {
            Value::OnStack(at) => self.stack.get(*at as usize).cloned().ok_or_else(|| Fault::error(51)),
            Value::InModule(at) => self.globals.get(*at as usize).cloned().ok_or_else(|| Fault::error(51)),
            Value::Inside(place) => {
                let steps: Vec<_> = place.steps.clone();
                let read = |mut value: &Value| {
                    for (at, step) in steps.iter().enumerate() {
                        value = match (step, value) {
                            (Fixed::Item(item), Value::Array(array)) => match array.value(*item as usize) {
                                None if at + 1 == steps.len() => {
                                    return array.at(*item as usize).ok_or_else(|| Fault::error(9));
                                }
                                other => other,
                            },
                            (Fixed::Member(member), Value::Record(record)) => record.members.get(usize::from(*member)),
                            _ => None,
                        }
                        .ok_or_else(|| Fault::error(9))?;
                    }
                    Ok(value.clone())
                };
                match &place.root {
                    Root::Stack(at) => read(self.stack.get(*at as usize).ok_or_else(|| Fault::error(51))?),
                    Root::Module(at) => read(self.globals.get(*at as usize).ok_or_else(|| Fault::error(51))?),
                    Root::Field(object, field) => {
                        let instance = object.instance().ok_or_else(|| Fault::error(51))?;
                        let fields = instance.fields.borrow();
                        read(fields.get(usize::from(*field)).ok_or_else(|| Fault::error(51))?)
                    }
                }
            }
            other => Ok(other.clone()),
        }
    }

    /// Changes the value that a reference leads to.
    pub(crate) fn store_at(&mut self, reference: &Value, value: Value) -> Outcome<()> {
        match reference {
            Value::OnStack(at) => {
                *self.stack.get_mut(*at as usize).ok_or_else(|| Fault::error(51))? = value;
                Ok(())
            }
            Value::InModule(at) => {
                *self.globals.get_mut(*at as usize).ok_or_else(|| Fault::error(51))? = value;
                Ok(())
            }
            Value::Inside(place) => self.with_root(&place.root, |root| walk_fixed(root, &place.steps)?.store(value)),
            _ => Err(Fault::error(51)),
        }
    }

    /// The root of a place and the steps from there.
    fn root_of(&self, info: &PlaceInfo, base: usize) -> Outcome<(Root, SmallVec<[Fixed; 2]>)> {
        let none = SmallVec::new();
        Ok(match info.base {
            Base::Register(register) => (Root::Stack((base + usize::from(register)) as u32), none),
            Base::Global(at) => (Root::Module(u32::from(at)), none),
            Base::Field(field) => match &self.stack[base + 1] {
                Value::Object(Some(me)) => (Root::Field(me.clone(), field), none),
                _ => return Err(Fault::error(91)),
            },
            Base::Followed(register) => match &self.stack[base + usize::from(register)] {
                Value::OnStack(at) => (Root::Stack(*at), none),
                Value::InModule(at) => (Root::Module(*at), none),
                Value::Inside(place) => (place.root.clone(), place.steps.iter().copied().collect()),
                // A value that came without a place is in the register itself.
                _ => (Root::Stack((base + usize::from(register)) as u32), none),
            },
        })
    }

    fn wanted(&mut self, info: &PlaceInfo, base: usize) -> Outcome<SmallVec<[Wanted; 2]>> {
        let mut steps = SmallVec::with_capacity(info.steps.len());
        for step in &info.steps {
            steps.push(match step {
                Step::Member(member) => Wanted::Member(*member),
                Step::Item { first, count } => {
                    let mut indexes = Indexes::new();
                    for at in 0..usize::from(*count) {
                        let at = base + usize::from(*first) + at;
                        indexes.push(match &self.stack[at] {
                            Value::Long(index) => *index,
                            Value::Integer(index) => i32::from(*index),
                            other => {
                                let other = other.clone();
                                // The key of a collection is no number. It is read again as it is.
                                match self.plain(&other)? {
                                    Value::String(text) => {
                                        crate::convert::parse_number(&text.to_str()).map_or(0, |key| key as i32)
                                    }
                                    plain => plain.to_i32()?,
                                }
                            }
                        });
                    }
                    Wanted::Item(indexes)
                }
            });
        }
        Ok(steps)
    }

    /// The element of an object with the indexes of a step.
    fn item_of_object(&mut self, object: &Object, info: &PlaceInfo, step: usize, base: usize) -> Outcome {
        let Some(Step::Item { first, count }) = info.steps.get(step) else { return Err(Fault::mismatch()) };
        let from = base + usize::from(*first);
        let arguments: Vec<Value> = self.stack[from..from + usize::from(*count)].to_vec();
        self.index(&Value::Object(Some(object.clone())), &arguments)
    }

    /// The value at a place.
    pub(super) fn get_place(&mut self, info: &PlaceInfo, base: usize) -> Outcome {
        // An element of an array in a register or in a module, by one index.
        if let [Step::Item { first, count: 1 }] = info.steps.as_slice() {
            let array = match info.base {
                Base::Register(register) => Some(&self.stack[base + usize::from(register)]),
                Base::Global(at) => self.globals.get(usize::from(at)),
                _ => None,
            };
            if let (Some(Value::Array(array)), Value::Long(index)) = (array, &self.stack[base + usize::from(*first)]) {
                return array.get(&[*index]).ok_or_else(|| Fault::error(9));
            }
        }
        let steps = self.wanted(info, base)?;
        let (root, before) = self.root_of(info, base)?;
        let reached = if before.is_empty() {
            let look = |value: &Value| read(value, &steps);
            match &root {
                Root::Stack(at) => look(&self.stack[*at as usize])?,
                Root::Module(at) => look(&self.globals[*at as usize])?,
                Root::Field(object, field) => {
                    let instance = object.instance().ok_or_else(|| Fault::error(51))?;
                    let fields = instance.fields.borrow();
                    look(fields.get(usize::from(*field)).ok_or_else(|| Fault::error(51))?)?
                }
            }
        } else {
            self.with_root(&root, |value| match walk_fixed(value, &before)? {
                End::Element(array, place) if steps.is_empty() => {
                    array.at(place).map(Reached::Value).ok_or_else(|| Fault::error(9))
                }
                end => read(end.value()?, &steps),
            })?
        };
        let (mut object, mut at) = match reached {
            Reached::Value(value) => return Ok(value),
            Reached::Object(object, at) => (object, at),
        };
        loop {
            let value = self.item_of_object(&object, info, at, base)?;
            match read(&value, &steps[at + 1..])? {
                Reached::Value(value) => return Ok(value),
                Reached::Object(next, further) => {
                    at += 1 + further;
                    object = next;
                }
            }
        }
    }

    /// Stores a value at a place.
    pub(super) fn put_place(&mut self, info: &PlaceInfo, base: usize, value: Value) -> Outcome<()> {
        if let [Step::Item { first, count: 1 }] = info.steps.as_slice() {
            let index = match &self.stack[base + usize::from(*first)] {
                Value::Long(index) => Some(*index),
                _ => None,
            };
            let array = match info.base {
                Base::Register(register) => Some(&mut self.stack[base + usize::from(register)]),
                Base::Global(at) => self.globals.get_mut(usize::from(at)),
                _ => None,
            };
            if let (Some(Value::Array(array)), Some(index)) = (array, index) {
                let place = array.place(&[index]).ok_or_else(|| Fault::error(9))?;
                return Rc::make_mut(array).set_at(place, value);
            }
        }
        let steps = self.wanted(info, base)?;
        let (root, before) = self.root_of(info, base)?;
        let mut value = Some(value);
        let reached = self.with_root(&root, |root| {
            let start = walk_fixed(root, &before)?;
            Ok(match walk(start, &steps, &mut Vec::new())? {
                Reached::Value(end) => {
                    end.store(value.take().unwrap_or_default())?;
                    None
                }
                Reached::Object(object, at) => Some((object, at)),
            })
        })?;
        let Some((mut object, mut at)) = reached else { return Ok(()) };
        let value = value.unwrap_or_default();
        while at + 1 < steps.len() {
            let inner = self.item_of_object(&object, info, at, base)?;
            match read(&inner, &steps[at + 1..])? {
                // It belongs to a copy, which is gone again.
                Reached::Value(_) => return Ok(()),
                Reached::Object(next, further) => {
                    at += 1 + further;
                    object = next;
                }
            }
        }
        let Some(Step::Item { first, count }) = info.steps.get(at) else { return Err(Fault::mismatch()) };
        let from = base + usize::from(*first);
        let mut arguments: Vec<Value> = self.stack[from..from + usize::from(*count)].to_vec();
        arguments.push(value);
        self.invoke(&object, "", crate::CallKind::Let, &arguments).map(|_| ())
    }

    /// A reference to a place. The element of an object is a value that the reference has itself.
    pub(super) fn refer(&mut self, info: &PlaceInfo, base: usize) -> Outcome {
        let steps = self.wanted(info, base)?;
        let (root, before) = self.root_of(info, base)?;
        if steps.is_empty() && before.is_empty() {
            match root {
                Root::Stack(at) => return Ok(Value::OnStack(at)),
                Root::Module(at) => return Ok(Value::InModule(at)),
                Root::Field(..) => {}
            }
        }
        let mut fixed = before.to_vec();
        let object = self.with_root(&root, |root| {
            let start = walk_fixed(root, &before)?;
            Ok(match walk(start, &steps, &mut fixed)? {
                Reached::Value(_) => None,
                Reached::Object(object, _) => Some(object),
            })
        })?;
        if object.is_some() {
            return self.get_place(info, base);
        }
        Ok(Value::Inside(Rc::new(Place { root, steps: fixed })))
    }

    fn change_place(
        &mut self,
        info: &PlaceInfo,
        base: usize,
        change: impl FnOnce(&mut Value, &[RecordType]) -> Outcome<()>,
    ) -> Outcome<()> {
        let steps = self.wanted(info, base)?;
        let (root, before) = self.root_of(info, base)?;
        let program = self.program.clone();
        self.with_root(&root, |root| {
            let start = walk_fixed(root, &before)?;
            match walk(start, &steps, &mut Vec::new())? {
                Reached::Value(end) => change(end.value()?, &program.records),
                Reached::Object(..) => Err(Fault::mismatch()),
            }
        })
    }

    pub(super) fn resize(&mut self, size: &Resize, info: &PlaceInfo, base: usize) -> Outcome<()> {
        let mut bounds = Vec::with_capacity(usize::from(size.dimensions));
        for at in 0..usize::from(size.dimensions) {
            let at = base + usize::from(size.first) + at * 2;
            let (lowest, highest) = (self.stack[at].clone(), self.stack[at + 1].clone());
            bounds.push((self.plain(&lowest)?.to_i32()?, self.plain(&highest)?.to_i32()?));
        }
        self.change_place(info, base, |target, records| {
            let old = &mut match target {
                Value::Array(array) if array.is_fixed => return Err(Fault::error(10)),
                Value::Array(array) => Some(array),
                Value::Object(Some(_)) => return Err(Fault::mismatch()),
                _ => None,
            };
            if let (Some(array), true) = (&mut *old, size.preserves) {
                if !array.bounds.is_empty() {
                    return Rc::make_mut(array).resize(&bounds, records);
                }
            }
            // A variant keeps the type of the elements that it has.
            let element = match old {
                Some(array) if size.element == Type::Variant => array.element().clone(),
                _ => size.element.clone(),
            };
            let array = Array::sized(element, &bounds, records)?;
            *target = Value::Array(Rc::new(array));
            Ok(())
        })
    }

    pub(super) fn erase(&mut self, info: &PlaceInfo, base: usize) -> Outcome<()> {
        self.change_place(info, base, |target, records| {
            let Value::Array(array) = target else { return Err(Fault::mismatch()) };
            if array.is_fixed {
                Rc::make_mut(array).clear(records);
            } else {
                *target = Value::Array(Rc::new(Array::unsized_of(array.element().clone())));
            }
            Ok(())
        })
    }
}
