//! What everything below a holder of inherited values inherits, with who hears of it: a record that the holder keeps, found once for all that come below
//! it or leave it (docs/dotnet-architecture.md, section 3.7; the laws: `formal/FerroLean/Src/FerroUIBase/InheritedRecord.lean`).
//!
//! An object that begins to inherit from a holder, where it inherited from nobody, inherits another value of each property the holder has or inherits
//! itself, and one that leaves it loses them all. Which these are is the same for every such object, and whether one is heard is the same for all objects of
//! a class, but for what an object listens to itself. So an object is compared with a class the record knows, and asked for the few properties that are left.
//! Not upstream: there the values above are collected for each object, and each object is told each of them.

use super::{bloom_bit, EffectiveValueDyn, EffectiveValueRef, ValueStore, INHERITED_VERSION};
use crate::language_binding::{InheritedHearing, Marks};
use crate::{FerroObject, FerroProperty, Ref, WeakRef};
use smallvec::SmallVec;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::Ordering;

/// The properties are numbered by the bits of a word: with more of them each object is told in the general way.
const MOST: usize = u64::BITS as usize;

/// How often the answers for a class are found anew while they name properties to ask for: a binding finds out who hears a property when it is told a
/// change, so the first answers name more than the later ones.
const TRIES: u8 = 8;

/// The classes whose answers a record keeps.
const CLASSES: usize = 64;

pub(super) struct InheritedRecord {
    /// The version of all inherited values (`inherited_version`) at the last comparison with the holders.
    seen: Cell<u64>,
    /// The holders the values are of, the nearest first, and the generations of their values. Only they can say that nothing changed: many holders are
    /// made and moved elsewhere while the items of a list come.
    holders: SmallVec<[(WeakRef<FerroObject>, u16); 4]>,
    /// The nearest value of each property, in the order they are told. A value goes with its holder: the record keeps none.
    values: Vec<(&'static FerroProperty, Weak<dyn EffectiveValueDyn>)>,
    /// The properties in the presence words of the stores.
    presence: u64,
    marks: Marks,
    /// Those that are told in any case (`FerroProperty::notifying`).
    notifying: u64,
    /// For the classes that asked, which of the properties an object is asked for.
    classes: RefCell<SmallVec<[Asked; 4]>>,
}

#[derive(Clone, Copy)]
struct Asked {
    by: InheritedHearing,
    properties: u64,
    /// How often they were found, up to [`TRIES`].
    tries: u8,
}

/// The numbers of the bits that are set, from the lowest.
fn each(mut bits: u64) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        let at = (bits != 0).then(|| bits.trailing_zeros() as usize);
        bits &= bits.wrapping_sub(1);
        at
    })
}

impl InheritedRecord {
    /// The record of what is directly below `holder`; `None` where there are too many properties for one.
    pub fn below(holder: &Ref<FerroObject>) -> Option<Rc<Self>> {
        let rare = holder.values().rare();
        let known = rare.below.get();
        if let Some(known) = known.as_ref().filter(|known| known.holds(holder)) {
            return Some(known.clone());
        }
        let record = Rc::new(Self::find(holder, known.as_deref())?);
        rare.below.set(Some(record.clone()));
        Some(record)
    }

    /// Whether the holders have the same values as when the record was made.
    fn holds(&self, holder: &Ref<FerroObject>) -> bool {
        let now = INHERITED_VERSION.load(Ordering::Relaxed);
        if self.seen.get() == now {
            return true;
        }
        let mut at = Some(holder.clone());
        for (known, generation) in &self.holders {
            let Some(holder) = at else { return false };
            let store = holder.values();
            if !known.points_at(&holder) || store.inherited_generation() != *generation {
                return false;
            }
            at = store.parent_ancestor_of(&holder);
        }
        if at.is_some() {
            return false;
        }
        self.seen.set(now);
        true
    }

    #[inline(never)]
    fn find(holder: &Ref<FerroObject>, before: Option<&Self>) -> Option<Self> {
        let mut holders = SmallVec::new();
        let mut values: Vec<(&'static FerroProperty, Weak<dyn EffectiveValueDyn>)> = Vec::new();
        ValueStore::for_each_holder(Some(holder.clone()), |holder, store| {
            store.for_each_inherited_value(holder, |property, value| {
                if !values.iter().any(|(known, _)| known.id() == property.id()) {
                    values.push((property, Rc::downgrade(value)));
                }
            });
            holders.push((holder.downgrade(), store.inherited_generation()));
        });
        if values.len() > MOST {
            return None;
        }
        let bits = |of: fn(&FerroProperty) -> bool| values.iter().enumerate().fold(0, |bits, (at, (property, _))| bits | u64::from(of(property)) << at);
        // Who hears a property does not go by its value.
        let is_same = before.is_some_and(|before| before.values.iter().map(|(property, _)| property.id()).eq(values.iter().map(|(property, _)| property.id())));
        let classes = before.filter(|_| is_same).map(|before| before.classes.take()).unwrap_or_default();
        Some(Self {
            seen: Cell::new(INHERITED_VERSION.load(Ordering::Relaxed)),
            holders,
            presence: values.iter().fold(0, |bits, (property, _)| bits | bloom_bit(property.id())),
            marks: values.iter().fold(Marks::default(), |marks, (property, _)| marks.and(Marks::of(property.id()))),
            notifying: bits(|property| property.notifying().is_some()),
            classes: RefCell::new(classes),
            values,
        })
    }

    /// All its properties.
    fn all(&self) -> u64 {
        u64::MAX.checked_shr((MOST - self.values.len()) as u32).unwrap_or(0)
    }

    /// Those of its properties an object is asked for: it hears none of the others.
    fn asked_of(&self, object: &FerroObject) -> u64 {
        let Some((by, own)) = InheritedHearing::of(object) else { return self.all() };
        let is_known = |asked: &&Asked| asked.by == by && (asked.properties == 0 || asked.tries >= TRIES);
        let known = self.classes.borrow().iter().find(is_known).map(|asked| asked.properties);
        let mut asked = known.unwrap_or_else(|| self.find_asked(object, by));
        if self.marks.meet(own) {
            asked |= self.values.iter().enumerate().fold(0, |bits, (at, (property, _))| bits | u64::from(own.have(property.id())) << at);
        }
        asked
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn find_asked(&self, object: &FerroObject, by: InheritedHearing) -> u64 {
        let properties = self.values.iter().enumerate().fold(0, |bits, (at, (property, _))| bits | u64::from(by.may_hear(object, property)) << at);
        let mut classes = self.classes.borrow_mut();
        // The answers that went by another number or version make room.
        match classes.iter_mut().find(|asked| asked.by.is_same_class(&by)) {
            Some(asked) => *asked = Asked { by, properties, tries: if asked.by == by { asked.tries + 1 } else { 1 } },
            None => {
                if classes.len() == CLASSES {
                    classes.remove(0);
                }
                classes.push(Asked { by, properties, tries: 1 });
            }
        }
        properties
    }

    /// Adds those of `properties` to `heard` that are heard on `object` or below it, as `ValueStore::inherited_values_heard_mask` does.
    fn add_heard(&self, object: &FerroObject, mut properties: u64, heard: &mut u64) {
        crate::perf_count!(InheritedValueWalkVisits);
        let store = object.values();
        if store.bloom_mask.get() & self.presence != 0 {
            // What has a value of its own there inherits none.
            each(properties).filter(|at| store.is_set(self.values[*at].0)).for_each(|at| properties &= !(1 << at));
        }
        for at in each(self.asked_of(object) & properties & !*heard) {
            *heard |= u64::from(object.hears_inherited(self.values[at].0)) << at;
        }
        properties &= !*heard;
        if properties == 0 {
            return;
        }
        object.for_each_inheritance_child(|child| {
            let left = properties & !*heard;
            if left != 0 {
                self.add_heard(child, left, heard);
            }
        });
    }

    /// Tells an object, and those below it, that it inherits the values now (`begins`), or inherits none of them any more.
    pub fn tell(&self, object: &FerroObject, begins: bool) {
        for _ in &self.values {
            crate::perf_count!(InheritedValuesCompared);
            crate::perf_count!(InheritedValuesDiffering);
        }
        let mut heard = 0;
        self.add_heard(object, self.all() & !self.notifying, &mut heard);
        #[cfg(debug_assertions)]
        assert_eq!(heard, self.heard_by_asking(object, self.all() & !self.notifying), "who hears what {} inherits", object.get_type().name());
        let mut notifying = self.notifying;
        if notifying != 0 {
            let store = object.values();
            if store.bloom_mask.get() & self.presence != 0 {
                each(notifying).filter(|at| store.is_set(self.values[*at].0)).for_each(|at| notifying &= !(1 << at));
            }
        }
        heard |= notifying;
        if heard == 0 {
            return;
        }
        // Held before anybody is told: who hears of one may take the next one from its holder.
        let told: SmallVec<[(&'static FerroProperty, EffectiveValueRef); 8]> =
            each(heard).filter_map(|at| Some((self.values[at].0, self.values[at].1.upgrade()?))).collect();
        debug_assert_eq!(told.len(), heard.count_ones() as usize, "a value left its holder, and the generation stayed");
        for (property, value) in &told {
            let value = Some(&**value);
            let (old, new) = if begins { (None, value) } else { (value, None) };
            object.values().inherited_value_changed(object, property, old, new);
        }
    }

    /// The answer of [`add_heard`](Self::add_heard) with each object asked for each property.
    #[cfg(debug_assertions)]
    fn heard_by_asking(&self, object: &FerroObject, properties: u64) -> u64 {
        let left = each(properties).filter(|at| !object.values().is_set(self.values[*at].0)).fold(0, |left, at| left | 1 << at);
        let own = each(left).filter(|at| object.hears_inherited(self.values[*at].0)).fold(0, |heard, at| heard | 1 << at);
        let mut heard = own;
        object.for_each_inheritance_child(|child| heard |= self.heard_by_asking(child, left & !own));
        heard
    }
}

#[cfg(test)]
#[path = "inherited_record_tests.rs"]
mod tests;
