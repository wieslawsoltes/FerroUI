//! The class `Collection`.

use crate::{Call, Fault, HostObject, Library, Object, Outcome, Value};
use ferroui_visualbasic_syntax::fold;
use rustc_hash::FxHashMap;
use std::cell::RefCell;

/// A list of values, some of which have a key.
#[derive(Default)]
pub struct Collection(RefCell<Entries>);

#[derive(Default)]
struct Entries {
    list: Vec<(Option<String>, Value)>,
    /// The places of the keys; `None` after a change in the middle of the list.
    places: Option<FxHashMap<String, usize>>,
}

impl Entries {
    fn place_of_key(&mut self, key: &str) -> Option<usize> {
        let list = &self.list;
        let places = self
            .places
            .get_or_insert_with(|| list.iter().enumerate().filter_map(|(at, (key, _))| Some((key.clone()?, at))).collect());
        places.get(key).copied()
    }

    fn place(&mut self, index: &Value) -> Outcome<usize> {
        if let Value::String(key) = index {
            return self.place_of_key(&fold(&key.to_str())).ok_or_else(Fault::argument);
        }
        let index = index.to_i32()?;
        usize::try_from(index - 1).ok().filter(|at| *at < self.list.len()).ok_or_else(|| Fault::error(9))
    }
}

impl Collection {
    /// A collection of these values, without keys.
    pub fn of_values(values: impl IntoIterator<Item = Value>) -> Self {
        let list = values.into_iter().map(|value| (None, value)).collect();
        Self(RefCell::new(Entries { list, places: None }))
    }

    /// The values.
    pub fn values(&self) -> Vec<Value> {
        self.0.borrow().list.iter().map(|(_, value)| value.clone()).collect()
    }
}

impl HostObject for Collection {
    fn class(&self) -> (&'static str, &'static str) {
        ("VBA", "Collection")
    }
}

fn add_item(call: &mut Call<'_>, this: &Collection) -> Outcome<()> {
    let value = call.argument(0).clone();
    let key = call.optional_text(1)?.map(|key| fold(&key.to_str()));
    let (before, after) = (call.plain(2)?, call.plain(3)?);
    let mut entries = this.0.borrow_mut();
    if let Some(key) = &key {
        if entries.place_of_key(key).is_some() {
            return Err(Fault::error(457));
        }
    }
    let place = match (before.is_missing(), after.is_missing()) {
        (true, true) => entries.list.len(),
        (false, true) => entries.place(&before)?,
        (true, false) => entries.place(&after)? + 1,
        (false, false) => return Err(Fault::argument()),
    };
    if place == entries.list.len() {
        if let (Some(places), Some(key)) = (&mut entries.places, &key) {
            places.insert(key.clone(), place);
        }
        entries.list.push((key, value));
    } else {
        entries.places = None;
        entries.list.insert(place, (key, value));
    }
    Ok(())
}

pub(super) fn add(library: &mut Library) {
    library.class::<Collection>("Collection", |class| {
        class
            .create(|_| Ok(Object::new(Collection::default())))
            .function("Item(Index)", |call, this| {
                let index = call.plain(0)?;
                let mut entries = this.0.borrow_mut();
                let place = entries.place(&index)?;
                Ok(entries.list[place].1.clone())
            })
            .is_default()
            .method("Add(Item, [Key], [Before], [After])", add_item)
            .function("Count As Long", |_, this| Ok(Value::Long(this.0.borrow().list.len() as i32)))
            .method("Remove(Index)", |call, this| {
                let index = call.plain(0)?;
                let removed = {
                    let mut entries = this.0.borrow_mut();
                    let place = entries.place(&index)?;
                    let removed = entries.list.remove(place);
                    if place < entries.list.len() {
                        entries.places = None;
                    } else if let (Some(places), Some(key)) = (&mut entries.places, &removed.0) {
                        places.remove(key);
                    }
                    removed
                };
                // An object that goes with it can use the collection.
                drop(removed);
                Ok(())
            })
            .items(|_, this| {
                // A value that is added while the loop runs is a part of it.
                let values = this.values();
                let mut values = values.into_iter();
                Ok(Box::new(move |_| Ok(values.next())))
            });
    });
}
