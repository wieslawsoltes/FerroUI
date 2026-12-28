//! What objects below a holder are told of the values they inherit, from the record they share.

use super::*;
use crate::language_binding::{set_hooks, Hears, Hooks};
use crate::{StyledProperty, StyledPropertyOptions, Visual};

const OBJECTS: usize = 16;
const PROPERTIES: usize = 5;

type Values = [[i32; PROPERTIES]; OBJECTS];
/// An object, a property, and its values before and after.
type Told = (usize, usize, i32, i32);

crate::ferro_thread_local! {
    /// Which of the first 64 properties the binding hears, for each class of its own, and how often it learned of one.
    static HEARD: Cell<([u64; 4], u64)> = const { Cell::new(([0; 4], 1)) };
}

fn is_heard(class: u32, property: &FerroProperty) -> bool {
    HEARD.get().0[class as usize % 4] >> (property.id() % 64) & 1 != 0
}

fn hears_inherited(object: &FerroObject, property: &'static FerroProperty) -> bool {
    is_heard(object.record_number(), property)
}

/// What a history leaves: the parent of each object, and its own values.
#[derive(Default)]
struct Model {
    parents: [Option<usize>; OBJECTS],
    own: [[Option<i32>; PROPERTIES]; OBJECTS],
}

impl Model {
    fn values(&self) -> Values {
        let mut values = [[0; PROPERTIES]; OBJECTS];
        for at in 0..OBJECTS {
            for property in 0..PROPERTIES {
                // Parents have lower numbers.
                values[at][property] = self.own[at][property].or(self.parents[at].map(|parent| values[parent][property])).unwrap_or(0);
            }
        }
        values
    }
}

/// Values set and cleared, objects moved with what is below them, listeners that come and go, and a binding that learns what it hears, at random: each
/// object has the value of the nearest one above it, and each listener is told each value that is another one, once.
#[test]
fn what_is_told_from_a_record_is_what_changed() {
    let properties: Vec<&'static StyledProperty<i32>> = (0..PROPERTIES)
        .map(|at| FerroProperty::register_with::<Visual, i32>(&format!("InheritedRecord{at}"), StyledPropertyOptions::new(0).inherits(true)))
        .collect();
    // The class says of three that the binding hears its objects. Those of FerroUI's own classes say nothing of it.
    for property in &properties[..3] {
        property.changed().add_class_handler_where::<Visual>(hears_inherited, |_, _| {}).detach();
    }
    set_hooks(&Hooks {
        watch: |_, _| {},
        look: || {},
        is_own: |_| false,
        hears: |_, _| true,
        hearer: |object| Some((HEARD.get().1 << 32 | u64::from(object.record_number() % 4), Marks::default())),
        hears_on: |_, _| Hears::Yes,
        hears_inherited,
        asks_inherited: |hearer, property| is_heard(hearer as u32, property),
        assets: |_, _| None,
        keys: |_, _| {},
    });
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let (mut records, mut heard) = (0, 0);
    for _ in 0..80 {
        let objects: Vec<Ref<Visual>> = (0..OBJECTS).map(|_| Visual::new()).collect();
        objects.iter().enumerate().for_each(|(at, object)| object.set_record_number(at as u32 % 3 + 1));
        let mut model = Model::default();
        let told: Rc<RefCell<Vec<Told>>> = Rc::default();
        let mut listeners: Vec<(usize, usize, crate::reactive::Subscription)> = Vec::new();
        for _ in 0..400 {
            let (at, property) = (next(OBJECTS), next(PROPERTIES));
            let before = model.values();
            match next(10) {
                0 | 1 => {
                    let value = 1 + next(4) as i32;
                    model.own[at][property] = Some(value);
                    objects[at].set_value(properties[property], value);
                }
                2 => {
                    model.own[at][property] = None;
                    objects[at].clear_value(properties[property]);
                }
                3..7 if at > 0 => {
                    // From one to the other at once, or to nobody first.
                    let parent = (next(3) > 0).then(|| next(at));
                    model.parents[at] = parent;
                    objects[at].set_inheritance_parent(parent.map(|parent| objects[parent].clone().upcast::<FerroObject>()));
                }
                7 if listeners.len() < 12 => {
                    let log = told.clone();
                    let listener = objects[at].property_changed_for(properties[property].id(), move |change| {
                        let (old, new) = change.get_old_and_new_value::<i32>();
                        log.borrow_mut().push((at, property, old, new));
                    });
                    listeners.push((at, property, listener));
                }
                8 if !listeners.is_empty() => drop(listeners.swap_remove(next(listeners.len()))),
                _ => {
                    let (mut all, times) = HEARD.get();
                    all[next(4)] ^= 1 << (properties[property].id() % 64);
                    HEARD.set((all, times + 1));
                }
            }
            let after = model.values();
            for (at, object) in objects.iter().enumerate() {
                let has: Vec<i32> = properties.iter().map(|property| object.get_value(*property)).collect();
                assert_eq!(has, after[at], "of object {at}");
                for (place, property) in properties.iter().enumerate() {
                    let is_listened_to = listeners.iter().any(|(of, property, _)| (*of, *property) == (at, place));
                    assert_eq!(object.hears_inherited(property.as_property()), is_listened_to || is_heard(object.record_number(), property.as_property()), "object {at}, property {place}");
                }
                records += usize::from(object.values().rare.get().is_some_and(|rare| rare.below.is_some()));
            }
            let mut now: Vec<Told> = told.take().into_iter().filter(|(_, _, old, new)| old != new).collect();
            let mut expected: Vec<Told> = listeners
                .iter()
                .map(|(at, property, _)| (*at, *property, before[*at][*property], after[*at][*property]))
                .filter(|(_, _, old, new)| old != new)
                .collect();
            now.sort_unstable();
            expected.sort_unstable();
            assert_eq!(now, expected);
            heard += now.len();
        }
    }
    assert!(records > 1000 && heard > 1000, "holders with a record: {records}, changes that were heard: {heard}");
}
