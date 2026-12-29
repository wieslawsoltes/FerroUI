//! What the elements with the same hosts above them share is what each of them would find.

use super::super::style_tests::{global_styles, AppRoot};
use super::super::test_support::{boxed, remove_child, set_child, Class1, Class2, TestRoot};
use super::super::{engine, ControlTheme, IStyle, Selectors, Setter, Style, Styles};
use super::*;
use crate::controls::ResourceKey;
use crate::layout::Layoutable;
use crate::{AnyValue, ObjectType, TypeInfo};

type Found = (Option<usize>, Vec<usize>, Vec<u32>);

fn address_of(host: &StyleHostRef) -> usize {
    match host {
        StyleHostRef::Element(element) => std::ptr::from_ref::<StyledElement>(element) as usize,
        StyleHostRef::Other(host) => Rc::as_ptr(host).cast::<()>() as usize,
    }
}

/// The root, the hosts with rules and their lists, and all hosts that may have resources, the nearest first, that a walk up from an element comes by.
fn walk(element: &StyledElement) -> (Found, Vec<usize>) {
    let (mut root, mut hosts, mut lists, mut resources) = (None, Vec::new(), Vec::new(), Vec::new());
    let mut above = element.styling_parent();
    while let Some(host) = above {
        let address = address_of(&host);
        let has_resources = match &host {
            StyleHostRef::Element(element) => {
                root = root.or(element.is_logical_root().then_some(address));
                element.may_have_resources()
            }
            StyleHostRef::Other(_) => true,
        };
        resources.extend(has_resources.then_some(address));
        if host.is_styles_initialized() && host.styles().has_any_rules() {
            hosts.push(address);
            lists.push(engine::list_number(&host.styles()));
        }
        above = host.styling_parent();
    }
    hosts.reverse();
    lists.reverse();
    ((root, hosts, lists), resources)
}

fn shared(element: &StyledElement) -> Found {
    let above = element.surroundings();
    let root = above.root().map(|root| std::ptr::from_ref::<StyledElement>(&root) as usize);
    (root, above.hosts().iter().map(address_of).collect(), above.lists().to_vec())
}

fn theme_of(element: &StyledElement) -> Option<Ref<ControlTheme>> {
    let found = element.try_find_resource(&ResourceKey::Type(element.style_key()), None).flatten()?;
    let found: &dyn AnyValue = &*found;
    found.downcast_ref::<Ref<ControlTheme>>().cloned()
}

fn rule() -> Rc<dyn IStyle> {
    Style::with_setters(Selectors::of_type::<Class1>(), [Setter::new(Layoutable::min_width_property(), 1.0)]).into()
}

/// Changes a list of styles: a rule more or less, a list in it, or a rule in that one.
fn change(styles: &Styles, what: usize) {
    let nested = styles.snapshot().iter().find_map(|style| style.as_object().and_then(|object| object.downcast_ref::<Styles>()).map(|styles| styles.to_ref()));
    match (what, nested) {
        (0 | 1, _) => styles.add(rule()),
        (2, _) if styles.count() > 0 => styles.remove_at(styles.count() - 1),
        (3, None) => styles.add(Styles::new()),
        (4, Some(nested)) => nested.add(rule()),
        (_, Some(nested)) if nested.count() > 0 => nested.remove_at(0),
        _ => {}
    }
}

/// Elements that come and go with what is below them, and hosts that get styles, rules and themes or lose them, at random: whoever is asked has what a
/// walk finds.
#[test]
fn what_is_shared_is_what_a_walk_finds() {
    compare_with_walks(60, || {});
}

/// As above where the numbers of the records reach the last one an element can keep, and pass it.
#[test]
fn what_is_shared_is_found_past_the_last_number() {
    let past = Cell::new(0);
    let nobody = Rc::new(Surroundings::below(&StyleHostRef::Element(Class1::new().upcast()), Kind { is_root: false, has_styles: false, has_resources: false }, &get(of_nobody())));
    compare_with_walks(20, || {
        TABLE.with(|table| {
            let mut records = table.records.borrow_mut();
            past.set(past.get() + records.len().saturating_sub(NUMBER as usize + 1));
            let room = (NUMBER as usize - 3).saturating_sub(records.len());
            records.extend(std::iter::repeat_n(nobody.clone(), room));
            table.limit.set(usize::MAX);
        });
    });
    assert!(past.get() > 1000, "records no element can keep the number of: {}", past.get());
}

/// As above where the count of the moves reaches the last one the word of an element has room for, and passes it. A place that moves or goes counts one for
/// everybody only where somebody has a number through it. Past the last one nobody has a number, and only the hosts that change count on, which are few:
/// hence so many rounds.
#[test]
fn what_is_shared_is_found_past_the_last_move() {
    let last = (1_u64 << (u64::BITS - COUNT_AT)) - 1;
    MOVES.set(last - 100);
    let element = Class1::new();
    compare_with_walks(120, || {
        element.surroundings();
        assert_eq!(element.place_number().is_some(), MOVES.get() <= last);
    });
    assert!(MOVES.get() > last + 100, "moves: {}", MOVES.get());
}

/// Hosts that stay fill the table up to its limit: then all are looked for anew.
#[test]
fn a_full_table_is_emptied() {
    let root = TestRoot::new();
    let mut most = 0;
    let made: Vec<(Ref<Class1>, Ref<Class2>)> = (0..MOST + 500)
        .map(|_| {
            let (host, below) = (Class1::new(), Class2::new());
            drop(host.resources());
            set_child(&host, &below);
            set_child(&root, &host);
            assert_eq!(shared(&below), walk(&below).0);
            most = most.max(count());
            (host, below)
        })
        .collect();
    assert!((MOST..MOST + 8).contains(&most) && count() < MOST, "at most {most} records, {} at the end", count());
    assert!(made.iter().all(|(host, below)| shared(host) == walk(host).0 && shared(below) == walk(below).0));
}

/// Changes trees, styles and resources at random, and has some of the elements compared with a walk after each step. `before` runs before each.
fn compare_with_walks(rounds: usize, before: impl Fn()) {
    let mut seed = 0x2545_f491_4f6c_dd1d_u64;
    let mut next = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let types: [&'static TypeInfo; 2] = [Class1::TYPE, Class2::TYPE];
    let make = |at: usize| -> Ref<Layoutable> { if at % 2 == 0 { Class1::new().upcast() } else { Class2::new().upcast() } };
    let (mut hosts, mut themes, mut shared_places) = (0, 0, 0);
    for _ in 0..rounds {
        let global = global_styles();
        // The records that were asked for, also those from before a move, and the hosts with resources for the first who had each.
        let mut places: Vec<(Weak<Surroundings>, Vec<usize>)> = Vec::new();
        let mut all: Vec<Ref<Layoutable>> = vec![AppRoot::new(&global).upcast(), AppRoot::new(&global).upcast(), TestRoot::new().upcast()];
        all.extend((3..18).map(make));
        for _ in 0..200 {
            before();
            let at = next(all.len());
            match next(12) {
                0..5 if at > 2 => {
                    // Parents have lower numbers, so that nobody is above itself.
                    let parent = all[at].parent().and_then(|parent| parent.cast::<Layoutable>());
                    match parent {
                        Some(parent) => remove_child(&parent, &all[at]),
                        None => set_child(&all[next(at)], &all[at]),
                    }
                }
                5 if at > 2 => {
                    // One that goes, with others below it.
                    if let Some(parent) = all[at].parent().and_then(|parent| parent.cast::<Layoutable>()) {
                        remove_child(&parent, &all[at]);
                    }
                    for below in all[at].logical_children_snapshot().iter().flat_map(|children| children.iter()) {
                        if let Some(below) = below.clone().cast::<Layoutable>() {
                            remove_child(&all[at], &below);
                        }
                    }
                    all[at] = make(at);
                }
                6 | 7 => change(&all[at].styles(), next(6)),
                8 => change(&global.styles, next(6)),
                9 => drop(all[at].resources()),
                _ => {
                    let resources = if next(4) == 0 { global.resources.clone() } else { all[at].resources() };
                    let key = types[next(2)];
                    if !resources.remove(&ResourceKey::Type(key)) {
                        let theme: Ref<ControlTheme> = if key.derives_from(Class2::IDENTITY) { ControlTheme::for_type::<Class2>() } else { ControlTheme::for_type::<Class1>() };
                        resources.add(key, Some(boxed(theme)));
                    }
                }
            }
            // Not everybody, so that some have old numbers when the next thing happens.
            for _ in 0..6 {
                let element: &StyledElement = &all[next(all.len())];
                let found = shared(element);
                let (walked, with_resources) = walk(element);
                assert_eq!(found, walked);
                hosts += found.1.len();
                let record = Rc::downgrade(&element.surroundings());
                match places.iter().find(|(known, _)| known.ptr_eq(&record)) {
                    Some((_, known)) => {
                        assert_eq!(*known, with_resources, "one record, and other hosts with resources");
                        shared_places += usize::from(!known.is_empty());
                    }
                    None => places.push((record, with_resources)),
                }
                if !element.may_have_resources() {
                    let theme = element.surroundings().theme(std::ptr::from_ref(element.style_key()) as usize, || theme_of(element));
                    assert!(theme == theme_of(element), "a theme of a resource that changed");
                    themes += usize::from(theme.is_some());
                }
            }
        }
    }
    let least = 1000 * rounds / 60;
    assert!(hosts > least && themes > least && shared_places > least, "hosts above the elements: {hosts}, themes: {themes}, places: {shared_places}");
}

/// The elements beside each other have one record, and one that goes and comes again leaves the records of the others alone.
#[test]
fn a_record_is_made_once_for_a_host() {
    let root = TestRoot::new();
    root.styles().add(rule());
    let panel = Class1::new();
    set_child(&root, &panel);
    let children: Vec<Ref<Class2>> = (0..100).map(|_| Class2::new()).collect();
    children.iter().for_each(|child| set_child(&panel, child));
    let (count, above) = (count(), children[0].surroundings());
    assert!(children.iter().all(|child| Rc::ptr_eq(&child.surroundings(), &above)));
    assert!(Rc::ptr_eq(&panel.surroundings(), &above), "the panel is no host");
    // With others below it: they forget it with the one that moves.
    let (group, below) = (Class1::new(), Class2::new());
    set_child(&group, &below);
    for _ in 0..3 {
        set_child(&panel, &group);
        assert!(Rc::ptr_eq(&below.surroundings(), &above));
        remove_child(&panel, &group);
        assert!(!Rc::ptr_eq(&below.surroundings(), &above));
        assert!(children[0].place_number().is_some(), "the others keep theirs");
    }
    assert!(super::count() <= count + 1);
}

/// The marks a binding reads are where it looks for them, and stay whatever becomes of the record beside them.
#[test]
fn the_marks_for_a_binding_stay_beside_the_record() {
    let place = Place::new();
    // SAFETY: the word has the byte.
    let marks = unsafe { &*std::ptr::from_ref(&place).cast::<Cell<u8>>().add(Place::MARKS) };
    let both = TreePlaces::ABOVE_KNOWN | TreePlaces::ROOT;
    place.mark_root();
    marks.set(marks.get() | TreePlaces::ABOVE_KNOWN);
    for is_empty in [true, false, true] {
        place.set_empty_unlisted(is_empty);
        assert!(place.is_empty_unlisted() == is_empty && marks.get() & both == both);
    }
    for (number, inherits) in [(0x7fff, true), (0, false), (1, true)] {
        assert!(place.number().is_none(), "nothing was kept since everybody moved");
        place.keep(Number(number));
        place.asked(inherits);
        assert_eq!((place.number().map(|kept| kept.0), marks.get() & both), (Some(number), both));
        place.keep(Number(0x8000));
        assert_eq!(place.number().map(|kept| kept.0), Some(number), "there is no room for that one");
        assert!(place.forget() == if inherits { Asked::Below } else { Asked::Apart });
        assert!(place.number().is_none() && !place.hears_resources() && marks.get() & both == both);
        place.keep(Number(number));
        all_moved();
    }
    assert!(place.take_above_known() && !place.take_above_known());
    assert!(marks.get() & both == TreePlaces::ROOT && place.is_empty_unlisted());
}
