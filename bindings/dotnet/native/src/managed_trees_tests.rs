//! The trees as .NET sees them and changes them. They need the UI thread: `tests::on_the_ui_thread` of the crate calls them.

use super::*;
use crate::managed::tests::{class, make, of_ferro, Element};
use crate::managed_calls::{ManagedCallbacks, HOOK_PLACES, HOOK_TREES};
use crate::shared::ways;
use ferroui_capi::{ferro_init, handle_of, FERRO_OK};
use ferroui_controls::{Border, ItemsControl, Window};
use std::cell::RefCell;
use std::collections::HashMap;

/// What `tree` was told: the .NET object, what happened, and the objects at the addresses.
type Told = (usize, i32, [usize; 3]);

/// What .NET has of a list it follows (`ChildrenLink` of `TreesRuntime.cs`), by the addresses of the children.
struct Follower {
    owner: *const FerroObject,
    which: i32,
    list: Vec<usize>,
    is_giving: bool,
    told: usize,
    /// How often it read the whole list.
    read: usize,
}

ferroui_base::ferro_thread_local! {
    static TOLD: RefCell<Vec<Told>> = const { RefCell::new(Vec::new()) };
    static FOLLOWER: RefCell<Option<Follower>> = const { RefCell::new(None) };
    /// What .NET has found above its objects (`_visualParent` and `_parent` of `TreesRuntime.cs`), 0 where it has not, and how often it was told to forget it.
    static ABOVE: RefCell<(HashMap<usize, [usize; 2]>, usize)> = RefCell::default();
}

unsafe extern "C" fn forget_above(data: *mut c_void) {
    ABOVE.with(|above| {
        let mut above = above.borrow_mut();
        above.1 += 1;
        assert!(above.0.remove(&(data as usize)).is_some(), "only what .NET has it is told of");
    });
}

unsafe extern "C" fn tell_tree(data: *mut c_void, what: i32, one: *const c_void, other: *const c_void, source: *const c_void) {
    // SAFETY: the addresses are those of objects, or null.
    let others = [one, other, source].map(|place| unsafe { place.cast::<FerroObject>().as_ref() }.map_or(0, |object| data_or_unknown(object) as usize));
    TOLD.with(|told| told.borrow_mut().push((data as usize, what, others)));
}

unsafe extern "C" fn tell_children(_: *mut c_void, _: i32, at: i32, removed: i32, added: i32) {
    FOLLOWER.with(|follower| {
        let mut follower = follower.borrow_mut();
        let follower = follower.as_mut().unwrap();
        follower.told += 1;
        if follower.is_giving {
            return;
        }
        let now = below(follower.owner, follower.which);
        if at < 0 || follower.list.len() as i32 - removed + added != now.len() as i32 {
            follower.list = now;
            follower.read += 1;
        } else {
            let at = at as usize;
            follower.list.splice(at..at + removed as usize, now[at..at + added as usize].iter().copied());
        }
    });
}

pub(crate) fn start() {
    assert_eq!(ferro_init(), FERRO_OK);
    let calls = ManagedCallbacks { tree: tell_tree, children_changed: tell_children, moved: forget_above, ..ManagedCallbacks::none() };
    // SAFETY: the table lives through the call.
    assert_eq!(unsafe { crate::managed::ferro_avalonia_managed_callbacks(&calls) }, FERRO_OK);
    TOLD.with(|told| told.borrow_mut().clear());
}

fn told() -> Vec<Told> {
    TOLD.with(RefCell::take)
}

/// The addresses of the children in a list.
fn below(object: *const FerroObject, which: i32) -> Vec<usize> {
    let mut children: Vec<TreeChild> = Vec::with_capacity(64);
    // SAFETY: the address is one of an object; there is room for 64.
    unsafe {
        let count = ferro_avalonia_tree_children(object, which, 0, children.as_mut_ptr(), 64);
        assert!(count <= 64);
        children.set_len(count as usize);
    }
    children.iter().map(|child| child.place as usize).collect()
}

fn change(object: *const FerroObject, which: i32, at: i32, gone: &[*const FerroObject], came: &[*const FerroObject]) -> FerroStatus {
    // SAFETY: the addresses are those of objects.
    unsafe { ferro_avalonia_tree_change(object, which, at, gone.as_ptr().cast(), gone.len() as i32, came.as_ptr().cast(), came.len() as i32) }
}

/// The word an object has at a place.
fn word(object: *const FerroObject, place: u32) -> usize {
    // SAFETY: the address is one of an object, and the place one of its class.
    unsafe { object.cast::<u8>().add(place as usize).cast::<usize>().read() }
}

/// The address of the object a word of an element is a weak reference to, 0 for none and for one that is gone.
fn held(object: *const FerroObject, place: u32) -> usize {
    let counts = word(object, place);
    // SAFETY: a weak reference keeps the counts.
    if counts != 0 && unsafe { *(counts as *const usize) } != 0 { counts + TreePlaces::ALL.object as usize } else { 0 }
}

/// The object of .NET of the object at an address as .NET finds it, by the number and the blocks: 0 for none.
fn data_in_place(object: usize) -> usize {
    const AT: TreePlaces = TreePlaces::ALL;
    // SAFETY: the object has its number at the place, and the blocks of this thread stay.
    unsafe {
        let number = *((object + AT.number as usize) as *const u32) as usize;
        let blocks = &*crate::records::ferro_avalonia_record_blocks();
        if number >> 10 < blocks.count.get() { (*(*blocks.first.get().add(number >> 10)).add(number & 1023)).data.get() as usize } else { 0 }
    }
}

/// What is above an element as .NET finds it (`AvaloniaObject.Above`): in the memory of the element where it is a word of it. Nothing of .NET is
/// above a root but what .NET put it into, as FerroUI has a window in a host.
fn up(object: *const FerroObject, what: i32) -> usize {
    const AT: TreePlaces = TreePlaces::ALL;
    // SAFETY: the address is one of an object.
    let one = unsafe { &*object };
    let is_element = one.is::<StyledElement>();
    let above = match what {
        PARENT if is_element => held(object, AT.parent),
        TEMPLATED_PARENT if is_element => held(object, AT.templated_parent),
        LOGICAL_ROOT if is_element => held(object, AT.logical_root),
        VISUAL_PARENT if is_element => held(object, AT.visual_parent),
        // SAFETY: as above.
        _ => unsafe { ferro_avalonia_above(object, what) as usize },
    };
    if above == 0 {
        return 0;
    }
    let is_top = is_root(one) || one.is::<TopLevel>();
    // SAFETY: what is above is there.
    if matches!(what, PARENT | VISUAL_PARENT | INTERACTIVE_PARENT) && is_top && !is_of_net(unsafe { &*(above as *const FerroObject) }) {
        return 0;
    }
    match data_in_place(above) {
        0 => UNKNOWN as usize,
        data => data,
    }
}

/// The children of an element as .NET reads them, by their addresses.
fn below_in_place(object: *const FerroObject, place: u32) -> Vec<usize> {
    const AT: TreePlaces = TreePlaces::ALL;
    let list = word(object, place);
    if list == 0 {
        return Vec::new();
    }
    // SAFETY: the element has the list as long as it lives, and the list has `count` references.
    unsafe {
        let view = &*((list + AT.object as usize) as *const ferroui_base::collections::ListView);
        (0..view.count.get() as usize).map(|i| *((view.items.get() as usize + i * AT.child as usize) as *const usize) + AT.object as usize).collect()
    }
}

/// All that is below an element of a class, each before what is below it: read in place, and as [`ferro_avalonia_tree_find`] finds the first.
fn all_below(object: *const FerroObject, place: u32, class: &TypeInfo) -> Vec<usize> {
    let mut found = Vec::new();
    for child in below_in_place(object, place) {
        let child = child as *const FerroObject;
        // SAFETY: the child is there.
        if class.is_assignable_from(unsafe { &*child }.get_type()) {
            found.push(child as usize);
        }
        found.extend(all_below(child, place, class));
    }
    found
}

fn owner(object: *const FerroObject) -> usize {
    // SAFETY: the address is one of an object.
    unsafe { ferro_avalonia_owner_of(object) as usize }
}

fn places(elements: &[&Element]) -> Vec<usize> {
    elements.iter().map(|element| element.at() as usize).collect()
}

pub(crate) fn those_that_go_are_found_at_another_place() {
    start();
    let (panel, border) = (make(class("StackPanel", 0)), class("Border", 0));
    let all: Vec<Element> = (0..5).map(|_| make(border)).collect();
    let [a, b, c, d, e] = &all[..] else { unreachable!() };
    for which in [LOGICAL_CHILDREN, VISUAL_CHILDREN, PANEL_CHILDREN] {
        assert_eq!(change(panel.at(), which, 0, &[], &[a.at(), b.at(), c.at()]), FERRO_OK);
        assert_eq!(below(panel.at(), which), places(&[a, b, c]));
        // At its place, at another one, and one that is not there.
        assert_eq!(change(panel.at(), which, 1, &[b.at()], &[]), FERRO_OK);
        assert_eq!(change(panel.at(), which, 5, &[a.at()], &[]), FERRO_OK);
        assert_eq!(change(panel.at(), which, 0, &[e.at()], &[]), FERRO_OK);
        assert_eq!(below(panel.at(), which), places(&[c]));
        // Those that are apart go together, and others come to where the first was to be; without a place they come last.
        assert_eq!(change(panel.at(), which, 9, &[], &[a.at(), b.at()]), FERRO_OK);
        assert_eq!(change(panel.at(), which, 0, &[c.at(), b.at()], &[d.at()]), FERRO_OK);
        assert_eq!(below(panel.at(), which), places(&[d, a]));
        assert_eq!(change(panel.at(), which, -1, &[], &[b.at()]), FERRO_OK);
        assert_eq!(below(panel.at(), which), places(&[d, a, b]));
        // SAFETY: the address is one of an object.
        assert_eq!(unsafe { ferro_avalonia_tree_move(panel.at(), which, 2, 1, 0) }, FERRO_OK);
        assert_eq!(below(panel.at(), which), places(&[b, d, a]));
        // Of many some go from here and there, in whatever order they are named, and one is not there.
        let more: Vec<Element> = (0..30).map(|_| make(border)).collect();
        assert_eq!(change(panel.at(), which, 1, &[], &more.iter().map(Element::at).collect::<Vec<_>>()), FERRO_OK);
        let is_going = |at: &usize| at % 7 < 3 || *at > 26;
        let gone: Vec<_> = (0..30).rev().filter(is_going).map(|at| more[at].at()).chain([c.at()]).collect();
        assert_eq!(change(panel.at(), which, -1, &gone, &[]), FERRO_OK);
        let stay: Vec<&Element> = (0..30).filter(|at| !is_going(at)).map(|at| &more[at]).collect();
        assert_eq!(below(panel.at(), which), places(&[&[b][..], &stay, &[d, a]].concat()));
        assert_eq!(change(panel.at(), which, -1, &stay.iter().rev().map(|one| one.at()).collect::<Vec<_>>(), &[]), FERRO_OK);
        assert_eq!(change(panel.at(), which, 0, &[b.at(), d.at(), a.at()], &[]), FERRO_OK);
        assert!(below(panel.at(), which).is_empty() && [a, b, d].iter().all(|child| up(child.at(), PARENT) == 0 && up(child.at(), VISUAL_PARENT) == 0));
    }
}

pub(crate) fn a_child_of_another_parent_leaves_it_or_stays() {
    start();
    let (panel, border) = (class("StackPanel", 0), class("Border", 0));
    let (first, second, child, sibling) = (make(panel), make(panel), make(border), make(border));
    assert_eq!(change(first.at(), VISUAL_CHILDREN, 0, &[], &[child.at(), sibling.at()]), FERRO_OK);
    // A visual child goes where it is put last.
    assert_eq!(change(second.at(), VISUAL_CHILDREN, 0, &[], &[child.at()]), FERRO_OK);
    assert_eq!((below(first.at(), VISUAL_CHILDREN), below(second.at(), VISUAL_CHILDREN)), (places(&[&sibling]), places(&[&child])));
    assert_eq!(up(child.at(), VISUAL_PARENT), second.data);
    assert_eq!(change(second.at(), VISUAL_CHILDREN, 0, &[child.at()], &[]), FERRO_OK);
    assert_eq!(change(first.at(), VISUAL_CHILDREN, 0, &[sibling.at()], &[]), FERRO_OK);
    // A child of a panel is refused by another one, as in the original: it has a parent.
    assert_eq!(change(first.at(), PANEL_CHILDREN, 0, &[], &[child.at()]), FERRO_OK);
    assert_ne!(change(second.at(), PANEL_CHILDREN, 0, &[], &[child.at()]), FERRO_OK);
    assert_eq!((up(child.at(), PARENT), up(child.at(), VISUAL_PARENT)), (first.data, first.data));
    assert_eq!(below(first.at(), PANEL_CHILDREN), places(&[&child]));
}

pub(crate) fn an_element_never_comes_below_itself() {
    start();
    let (panel, brush) = (class("StackPanel", 0), of_ferro("SolidColorBrush"));
    let (top, middle, low, other) = (make(panel), make(panel), make(panel), make(panel));
    assert_eq!(change(top.at(), PANEL_CHILDREN, 0, &[], &[middle.at()]), FERRO_OK);
    assert_eq!(change(middle.at(), PANEL_CHILDREN, 0, &[], &[low.at()]), FERRO_OK);
    for which in [LOGICAL_CHILDREN, VISUAL_CHILDREN, PANEL_CHILDREN] {
        for (parent, child) in [(&low, &top), (&low, &middle), (&low, &low), (&middle, &top), (&other, &other)] {
            assert_eq!(change(parent.at(), which, 0, &[], &[child.at()]), FERRO_INVALID_VALUE);
        }
        // What fails changes nothing, also where it is another one that can not come, or go no more.
        assert_eq!(change(middle.at(), which, 0, &[low.at()], &[other.at(), top.at()]), FERRO_INVALID_VALUE);
        assert_eq!(change(middle.at(), which, 0, &[low.at()], &[other.at(), &*brush]), FERRO_TYPE_MISMATCH);
        assert_eq!(change(&*brush, which, 0, &[], &[other.at()]), FERRO_TYPE_MISMATCH);
        assert_eq!((below(top.at(), which), below(middle.at(), which)), (places(&[&middle]), places(&[&low])));
        assert!(below(low.at(), which).is_empty() && below(other.at(), which).is_empty());
    }
    assert_eq!([&middle, &low, &other].map(|element| up(element.at(), VISUAL_PARENT)), [top.data, middle.data, 0]);
}

pub(crate) fn a_root_of_net_in_a_host_knows_nobody_above() {
    start();
    let (panel, root) = (make(class("StackPanel", 0)), make(class("Border", HOOK_ROOT | HOOK_PLACES)));
    let child = make(class("Border", 0));
    assert_eq!(change(root.at(), VISUAL_CHILDREN, 0, &[], &[child.at()]), FERRO_OK);
    assert_eq!((up(root.at(), LOGICAL_ROOT), up(root.at(), VISUAL_ROOT), up(child.at(), VISUAL_ROOT)), (root.data, root.data, root.data));
    let element: Ref<Control> = root.object.cast().unwrap();
    for is_panel in [true, false] {
        // FerroUI shows it in an element of its own, of which .NET hears nothing.
        let host = of_ferro(if is_panel { "StackPanel" } else { "Border" });
        match host.downcast_ref::<Panel>() {
            Some(panel) => panel.children().add(element.clone()),
            None => host.downcast_ref::<Visual>().unwrap().visual_children().add(element.clone().upcast()),
        }
        assert!(element.visual_parent().is_some_and(|parent| std::ptr::eq::<FerroObject>((*parent).upcast(), &*host)));
        assert_eq!((up(root.at(), VISUAL_PARENT), up(root.at(), PARENT), up(child.at(), VISUAL_ROOT)), (0, 0, root.data));
        assert!(told().is_empty());
        // The ways up end at it too, also where it was in a tree of .NET before.
        let far = |from: &Element, to: *const FerroObject| unsafe { ways::distance(from.at().cast(), to.cast(), true) };
        // SAFETY: the addresses are those of elements.
        assert_eq!((far(&child, root.at()), far(&child, &*host), unsafe { ways::depth(child.at().cast(), true) }), (1, -1, 1));
        // SAFETY: as above.
        assert_eq!(unsafe { ways::common(child.at().cast(), std::ptr::from_ref(&*host).cast()) }, std::ptr::null());
        // Where .NET puts it into a tree of its own, it leaves the host, and has a parent.
        assert_eq!(change(panel.at(), PANEL_CHILDREN, 0, &[], &[root.at()]), FERRO_OK);
        assert!(below(&*host, VISUAL_CHILDREN).is_empty() && below(&*host, PANEL_CHILDREN).is_empty());
        assert_eq!((up(root.at(), VISUAL_PARENT), up(root.at(), PARENT)), (panel.data, panel.data));
        assert_eq!(told(), [(root.data, PLACED, [0, panel.data, 0]), (root.data, PLACED + VISUAL_PARENT, [0, panel.data, 0])]);
        assert_eq!(change(panel.at(), PANEL_CHILDREN, 0, &[root.at()], &[]), FERRO_OK);
        told();
    }
    // The logical parent alone: it leaves the host for that, too.
    let host = of_ferro("StackPanel");
    host.downcast_ref::<Panel>().unwrap().children().add(element.clone());
    // SAFETY: the addresses are those of objects.
    unsafe {
        assert_eq!(ferro_avalonia_tree_parent(root.at(), PARENT, panel.at()), FERRO_OK);
        assert_eq!((element.visual_parent().is_none(), up(root.at(), PARENT)), (true, panel.data));
        assert_eq!(ferro_avalonia_tree_parent(root.at(), PARENT, &*of_ferro("SolidColorBrush")), FERRO_TYPE_MISMATCH);
        assert_eq!(ferro_avalonia_tree_parent(root.at(), PARENT, std::ptr::null()), FERRO_OK);
    }
    assert_eq!(up(root.at(), PARENT), 0);
}

pub(crate) fn the_owner_is_the_nearest_element_of_net_around() {
    start();
    let border = class("Border", 0);
    let (outer, inner, other) = (make(border), make(border), make(border));
    let ferro: Vec<Ref<Border>> = (0..3).map(|_| of_ferro("Border").cast().unwrap()).collect();
    let at = |border: &Ref<Border>| std::ptr::from_ref::<FerroObject>((**border).upcast());
    // As .NET does when it has made its objects.
    let of_net = [&outer, &inner, &other];
    of_net.iter().for_each(|one| record_of(&one.object).unwrap().class.set(1));
    // SAFETY: the addresses are those of elements.
    let is_found = |border: &Ref<Border>| of_net.map(|one| unsafe { ways::is_around(one.at().cast(), at(border).cast()) });
    // One after the other, each has the owner it has alone.
    let is_same_beside = || {
        for turn in 0..9 {
            let mut known = (std::ptr::null(), 0);
            for place in [0, turn % 3, turn / 3, 2, 1, 0] {
                let one = at(&ferro[place]);
                // SAFETY: the address is that of an element.
                assert_eq!(owner_beside(unsafe { &*one }, &mut known) as usize, owner(one), "{place} in turn {turn}");
            }
        }
    };
    assert_eq!(owner(at(&ferro[2])), 0);
    assert_eq!(is_found(&ferro[2]), [false; 3]);
    is_same_beside();
    // outer > inner > ferro 0 > ferro 1 > ferro 2
    assert_eq!(change(outer.at(), VISUAL_CHILDREN, 0, &[], &[inner.at()]), FERRO_OK);
    assert_eq!(change(inner.at(), VISUAL_CHILDREN, 0, &[], &[at(&ferro[0])]), FERRO_OK);
    ferro[0].set_child(Some(ferro[1].clone().upcast()));
    ferro[1].set_child(Some(ferro[2].clone().upcast()));
    assert_eq!(ferro.iter().map(|border| owner(at(border))).collect::<Vec<_>>(), [inner.data; 3]);
    assert_eq!((owner(inner.at()), owner(outer.at())), (outer.data, 0));
    assert!(ferro.iter().all(|border| is_found(border) == [false, true, false]), "the one farther out is not the nearest");
    is_same_beside();
    // What came from the template of a control is a part of it, wherever that has put it, also below another part.
    ferro[1].set_templated_parent(Some(other.object.clone()));
    assert_eq!((owner(at(&ferro[1])), owner(at(&ferro[2])), owner(at(&ferro[0]))), (other.data, other.data, inner.data));
    assert!(is_found(&ferro[1]) == [false, false, true] && is_found(&ferro[2]) == [false, false, true] && is_found(&ferro[0]) == [false, true, false]);
    is_same_beside();
    // The way goes on from the element whose template it is, and past what is between.
    ferro[2].set_templated_parent(Some(ferro[0].clone().upcast()));
    assert_eq!((owner(at(&ferro[2])), is_found(&ferro[2])), (inner.data, [false, true, false]));
    is_same_beside();
    ferro[1..].iter().for_each(|border| border.set_templated_parent(None));
    // One FerroUI made with an object of .NET is no owner.
    let handle = handle_of(ferro[1].clone().upcast()).unwrap();
    assert_eq!(crate::managed::ferro_avalonia_managed_attach(handle, 8 as *mut c_void, 0), FERRO_OK);
    assert_eq!((up(at(&ferro[2]), VISUAL_PARENT), owner(at(&ferro[2]))), (8, inner.data));
    // What is of a template belongs to the control it is of, wherever it is.
    ferro[2].set_templated_parent(Some(other.object.clone()));
    assert_eq!(owner(at(&ferro[2])), other.data);
    assert_eq!([&ferro[1], &ferro[2]].map(is_found), [[false, true, false], [false, false, true]]);
    // SAFETY: one handle and its object.
    assert_eq!(unsafe { crate::ferro_avalonia_batch_release(&handle, &(8 as *mut c_void), 1) }, 1);
    // Where there is no object of .NET for what is above, the address tells that there is something.
    assert_eq!((up(at(&ferro[2]), VISUAL_PARENT), up(at(&ferro[1]), VISUAL_PARENT)), (UNKNOWN as usize, UNKNOWN as usize));
}

/// A number below `end`, the same ones in every run.
fn next(chance: &Cell<u64>, end: usize) -> usize {
    chance.set(chance.get().wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F));
    (chance.get() >> 33) as usize % end
}

/// Changes a list as FerroUI does.
fn change_any(list: &FerroList<Ref<Control>>, all: &[Ref<Control>], chance: &Cell<u64>) {
    let free = || all.iter().cycle().skip(next(chance, all.len())).take(all.len()).find(|child| child.parent().is_none()).cloned();
    let count = list.count();
    match (next(chance, 8), free()) {
        (0 | 1, Some(child)) => list.insert(next(chance, count + 1), child),
        (2, Some(child)) => list.add(child),
        (3, Some(child)) if count > 0 => list.set(next(chance, count), child),
        (4, _) if count > 0 => list.remove_at(next(chance, count)),
        (5, _) if count > 1 => list.move_range(next(chance, count - 1), 1, next(chance, count - 1)),
        (6, _) if count > 2 => list.remove_range(next(chance, count - 1), 2),
        (7, _) if next(chance, 4) == 0 => list.clear(),
        _ => {}
    }
}

/// A list of .NET that follows one of FerroUI and has its own changes made there is the same one, whatever handlers do meanwhile that
/// hear of a change before .NET does, or after it.
pub(crate) fn a_list_that_follows_is_the_one_of_ferroui() {
    start();
    let panel = make(class("StackPanel", 0));
    let children = panel.object.downcast_ref::<Panel>().unwrap().children();
    let all: Vec<Ref<Control>> = (0..12).map(|_| of_ferro("Border").cast().unwrap()).collect();
    let (chance, depth) = (Rc::new(Cell::new(1_u64)), Rc::new(Cell::new(0)));
    let meddle = || {
        let (list, all, chance, depth) = (panel.object.downgrade(), all.clone(), chance.clone(), depth.clone());
        Rc::new(move |_: &NotifyCollectionChangedEventArgs<'_, Ref<Control>>| {
            if depth.get() > 0 && depth.get() < 4 && next(&chance, 3) == 0 {
                depth.set(depth.get() + 1);
                change_any(&list.upgrade().unwrap().downcast_ref::<Panel>().unwrap().children(), &all, &chance);
                depth.set(depth.get() - 1);
            }
        })
    };
    children.add_collection_changed(meddle());
    FOLLOWER.with(|follower| *follower.borrow_mut() = Some(Follower { owner: panel.at(), which: PANEL_CHILDREN, list: Vec::new(), is_giving: false, told: 0, read: 0 }));
    // SAFETY: the address is one of an object.
    assert_eq!(unsafe { ferro_avalonia_tree_watch(panel.at(), PANEL_CHILDREN) }, FERRO_OK);
    children.add_collection_changed(meddle());
    let with = |look: &mut dyn FnMut(&mut Follower)| FOLLOWER.with(|follower| look(follower.borrow_mut().as_mut().unwrap()));
    let is_same = || with(&mut |follower| assert_eq!(follower.list, below(panel.at(), PANEL_CHILDREN)));
    // Alone, a change is told by its place, but for one that moves or clears.
    for _ in 0..300 {
        change_any(&children, &all, &chance);
        is_same();
    }
    with(&mut |follower| assert!(follower.told > 150 && follower.read < follower.told / 2, "{} of {}", follower.read, follower.told));
    for round in 0..4000 {
        depth.set(1);
        if round % 2 == 0 {
            change_any(&children, &all, &chance);
        } else {
            // .NET changes its own list, and has it made here.
            let free = all.iter().skip(next(&chance, all.len())).find(|child| child.parent().is_none()).map(|child| std::ptr::from_ref::<FerroObject>((**child).upcast()));
            let (mut at, mut gone, mut before) = (0, Vec::new(), 0);
            with(&mut |follower| {
                at = next(&chance, follower.list.len() + 1);
                let goes = at < follower.list.len() && next(&chance, 2) == 0;
                gone.extend(follower.list.splice(at..at + usize::from(goes), free.map(|child| child as usize)).map(|child| child as *const FerroObject));
                (follower.is_giving, before) = (true, follower.told);
            });
            let made = change(panel.at(), PANEL_CHILDREN, at as i32, &gone, free.as_slice());
            // A handler of the one that goes may have put in the one that comes, which then has a parent.
            assert!(made == FERRO_OK || !gone.is_empty() && free.is_some_and(|child| up(child, PARENT) != 0));
            with(&mut |follower| {
                follower.is_giving = false;
                if made != FERRO_OK || follower.told - before > gone.len() + free.as_slice().len() {
                    follower.list = below(panel.at(), PANEL_CHILDREN);
                }
            });
        }
        depth.set(0);
        is_same();
    }
    children.clear();
    FOLLOWER.with(|follower| *follower.borrow_mut() = None);
}

/// .NET has the elements among the items FerroUI put into a control, by places of their own, and each side hears of what the other one changes.
pub(crate) fn the_items_of_ferroui_are_a_list_too() {
    start();
    let control = make(class("ItemsControl", 0));
    let items = control.object.downcast_ref::<ItemsControl>().unwrap().items();
    let all: Vec<Ref<FerroObject>> = (0..5).map(|_| of_ferro("Border")).collect();
    let at = |which: usize| std::ptr::from_ref::<FerroObject>(&all[which]);
    let boxed = |which: usize| Some(Control::boxed(all[which].cast::<Control>().unwrap()));
    // Who only reads makes no list.
    assert_eq!(below(control.at(), OWN_ITEMS), []);
    assert!(ferroui_controls::language_binding::known_items(control.object.downcast_ref().unwrap()).is_none());
    items.add(boxed(0));
    items.add(Some(Rc::new(String::from("text"))));
    // A control is one by whatever handle the item has it.
    items.add(Some(Rc::new(all[1].cast::<Border>().unwrap())));
    let has = |expected: &[usize]| {
        let expected: Vec<usize> = expected.iter().map(|&one| at(one) as usize).collect();
        assert_eq!(below(control.at(), OWN_ITEMS), expected);
        FOLLOWER.with(|follower| assert_eq!(follower.borrow().as_ref().map_or(&expected, |follower| &follower.list), &expected));
    };
    has(&[0, 1]);
    FOLLOWER.with(|follower| *follower.borrow_mut() = Some(Follower { owner: control.at(), which: OWN_ITEMS, list: below(control.at(), OWN_ITEMS), is_giving: false, told: 0, read: 0 }));
    // SAFETY: the address is one of an object.
    assert_eq!(unsafe { ferro_avalonia_tree_watch(control.at(), OWN_ITEMS) }, FERRO_OK);
    // The place is that among the elements: before the second one, which is behind the text.
    assert_eq!(change(control.at(), OWN_ITEMS, 1, &[], &[at(2)]), FERRO_OK);
    has(&[0, 2, 1]);
    assert_eq!(items.view().count(), 4);
    assert!(items.view().get_at(1).unwrap().is::<String>(), "the text is where it was");
    assert_eq!(change(control.at(), OWN_ITEMS, i32::MAX, &[], &[at(3), at(4)]), FERRO_OK);
    has(&[0, 2, 1, 3, 4]);
    // SAFETY: the address is one of an object.
    assert_eq!(unsafe { ferro_avalonia_tree_move(control.at(), OWN_ITEMS, 0, 2, 3) }, FERRO_OK);
    has(&[1, 3, 0, 2, 4]);
    // SAFETY: as above.
    assert_eq!(unsafe { ferro_avalonia_tree_move(control.at(), OWN_ITEMS, 2, 2, 0) }, FERRO_OK);
    has(&[0, 2, 1, 3, 4]);
    items.insert(0, None);
    items.remove(&boxed(3));
    has(&[0, 2, 1, 4]);
    assert_eq!(change(control.at(), OWN_ITEMS, 1, &[at(2), at(1)], &[]), FERRO_OK);
    has(&[0, 4]);
    assert_eq!(items.view().count(), 4, "what is no element stays");
    // One that is no control is refused before anything changes.
    let brush = of_ferro("SolidColorBrush");
    assert_ne!(change(control.at(), OWN_ITEMS, 0, &[at(0)], &[&*brush]), FERRO_OK);
    has(&[0, 4]);
    FOLLOWER.with(|follower| *follower.borrow_mut() = None);
}

/// Needs a platform for a window.
#[cfg(feature = "headless")]
pub(crate) fn a_window_is_the_top_and_its_host_is_nobody() {
    start();
    let (window, child) = (make(class("Window", HOOK_ROOT)), make(class("Border", HOOK_TREES)));
    let host = window.object.downcast_ref::<Visual>().unwrap().visual_parent().expect("a window is in its host");
    let at_host = std::ptr::from_ref::<FerroObject>((*host).upcast());
    assert_eq!([PARENT, VISUAL_PARENT, TEMPLATED_PARENT].map(|what| up(window.at(), what)), [0; 3]);
    assert_eq!((up(window.at(), VISUAL_ROOT), up(window.at(), LOGICAL_ROOT)), (window.data, window.data));
    // The host is of the window, which has nobody around it.
    assert_eq!((owner(at_host), owner(window.at()), up(at_host, PARENT)), (window.data, 0, window.data));
    let state = |object| i32::from(word(object, TreePlaces::ALL.logical_root) != 0) | i32::from(word(object, TreePlaces::ALL.presentation_source) != 0) << 1;
    for which in [LOGICAL_CHILDREN, VISUAL_CHILDREN] {
        let at = |others| [(child.data, if which == VISUAL_CHILDREN { ATTACHED_VISUAL } else { ATTACHED }, others)];
        assert_eq!(change(window.at(), which, 0, &[], &[child.at()]), FERRO_OK);
        assert_eq!(state(child.at()), which + 1);
        // The root, the parent, and where the change of the logical tree began.
        let others = [window.data, window.data, if which == VISUAL_CHILDREN { 0 } else { child.data }];
        let mut all = at(others).to_vec();
        if which == VISUAL_CHILDREN {
            // The visual tree is the last thing an element waits for.
            all.push((child.data, INITIALIZED, [0; 3]));
        }
        assert_eq!(told(), all);
        assert_eq!(up(child.at(), if which == VISUAL_CHILDREN { VISUAL_ROOT } else { LOGICAL_ROOT }), window.data);
        assert_eq!(change(window.at(), which, 0, &[child.at()], &[]), FERRO_OK);
        let left = told();
        assert_eq!((left.len(), left[0].1, left[0].2[0]), (1, at([0; 3])[0].1 + 1, window.data));
        assert_eq!(state(child.at()), 0);
    }
    // The ways up end at the window, also while those who hear that it closes ask for them: it is no root any more then, and still in its host.
    assert_eq!(change(window.at(), VISUAL_CHILDREN, 0, &[], &[child.at()]), FERRO_OK);
    let (from, top) = (child.at(), window.at());
    let ways_of = move || {
        let far = |to: *const FerroObject| unsafe { ways::distance(from.cast(), to.cast(), true) };
        // SAFETY: the addresses are those of elements, which the test holds.
        [far(top), far(at_host), unsafe { ways::depth(from.cast(), true) }, i32::from(unsafe { ways::common(from.cast(), at_host.cast()) }.is_null())]
    };
    assert_eq!(ways_of(), [1, -1, 1, 1]);
    let heard = Rc::new(Cell::new([0; 4]));
    let shown: Ref<TopLevel> = window.object.clone().cast().unwrap();
    let _closed = shown.closed({
        let heard = heard.clone();
        move || heard.set(ways_of())
    });
    shown.downcast_ref::<Window>().unwrap().close();
    assert_eq!((heard.get(), word(window.at(), TreePlaces::ALL.logical_root)), ([1, -1, 1, 1], 0));
    child.release();
    window.release();
}

/// Needs a platform for a window.
#[cfg(feature = "headless")]
pub(crate) fn an_element_outlives_its_object_of_net() {
    start();
    let window = make(class("Window", HOOK_ROOT));
    let element = make(class("Border", HOOK_TREES | HOOK_PLACES | HOOK_ROOT));
    let class = class_of(&element.object).unwrap() as *const _;
    let window_children = window.object.downcast_ref::<Visual>().unwrap().visual_children();
    let visual: Ref<Visual> = element.object.cast().unwrap();
    window_children.add(visual.clone());
    assert!(told().len() >= 2);
    element.release();
    assert!(record_of(&element.object).is_none());
    // The table is still the one of its class, whose slots find no object of .NET, and call the ones they stand before.
    assert!(std::ptr::eq(class_of(&element.object).unwrap(), class));
    let border: Ref<Border> = element.object.cast().unwrap();
    window_children.remove(&visual);
    assert!(visual.visual_parent().is_none() && !visual.is_attached_to_visual_tree());
    border.set_child(Some(of_ferro("Border").cast().unwrap()));
    border.set_width(20.0);
    window_children.add(visual.clone());
    assert!(visual.is_attached_to_visual_tree() && border.child().unwrap().is_attached_to_visual_tree());
    border.measure(ferroui_base::Size::new(50.0, 50.0));
    window_children.remove(&visual);
    assert_eq!((told(), border.desired_size().width), (Vec::new(), 20.0));
    window.release();
}

/// Needs a platform for a window.
#[cfg(feature = "headless")]
pub(crate) fn elements_that_left_are_counted_once() {
    use std::sync::atomic::Ordering;
    start();
    // SAFETY: the counter lives as long as the process.
    let left = || unsafe { &*ferro_avalonia_left().cast::<std::sync::atomic::AtomicI32>() }.load(Ordering::Relaxed);
    let (window, border) = (make(class("Window", HOOK_ROOT)), class("Border", 0));
    let (panel, children): (Element, Vec<Element>) = (make(class("StackPanel", 0)), (0..4).map(|_| make(border)).collect());
    let [a, b, c, d] = &children[..] else { unreachable!() };
    let before = left();
    assert_eq!(change(panel.at(), PANEL_CHILDREN, 0, &[], &children.iter().map(Element::at).collect::<Vec<_>>()), FERRO_OK);
    assert_eq!(change(panel.at(), PANEL_CHILDREN, 0, &[d.at()], &[]), FERRO_OK);
    assert_eq!(left(), before, "in no tree yet");
    // The panel and its three children come and go together.
    for _ in 0..2 {
        assert_eq!(change(window.at(), VISUAL_CHILDREN, 0, &[], &[panel.at()]), FERRO_OK);
        assert_eq!(left(), before);
        assert_eq!(change(window.at(), VISUAL_CHILDREN, 0, &[panel.at()], &[]), FERRO_OK);
        assert_eq!(left(), before + 4);
    }
    // .NET lets go of one that waits, and of one it took from the count itself, as its collector does.
    a.release();
    assert_eq!(left(), before + 3);
    record_of(&b.object).unwrap().unleave();
    assert_eq!(left(), before + 2);
    b.release();
    assert_eq!(left(), before + 2);
    // FerroUI shows two that .NET knows no more, and one it does: only that one counts.
    assert_eq!(change(window.at(), VISUAL_CHILDREN, 0, &[], &[panel.at()]), FERRO_OK);
    assert_eq!(left(), before);
    assert_eq!(change(window.at(), VISUAL_CHILDREN, 0, &[panel.at()], &[]), FERRO_OK);
    assert_eq!(left(), before + 2);
    [c, d, &panel, &window].iter().for_each(|element| element.release());
    assert_eq!(left(), before);
}

/// Windows come and go, and elements of both sides come, go, move and change their parent in them, some in a handler that hears of another
/// change: what .NET reads in place is what the elements say, after each step. A window that is closed is in nobody's way: what was in it
/// has nothing above it, once it is gone.
/// Needs a platform for a window.
#[cfg(feature = "headless")]
pub(crate) fn the_trees_in_place_are_those_of_the_elements() {
    const AT: TreePlaces = TreePlaces::ALL;
    start();
    let chance = Rc::new(Cell::new(7_u64));
    let (border, panel) = (class("Border", 0), class("StackPanel", 0));
    let made: Vec<Element> = (0..10).map(|i| make(if i % 3 == 0 { border } else { panel })).collect();
    let mut all: Vec<Ref<Visual>> = made.iter().map(|one| one.object.clone().cast().unwrap()).collect();
    all.extend((0..10).map(|i| of_ferro(if i % 3 == 0 { "Border" } else { "StackPanel" }).cast().unwrap()));
    let mut window = make(class("Window", HOOK_ROOT));
    let is_above = |one: &Ref<Visual>, other: &Ref<Visual>| {
        let mut at = Some(other.clone());
        std::iter::from_fn(|| at.take().inspect(|visual| at = visual.visual_parent())).any(|visual| visual == *one)
    };
    let put = |child: &Ref<Visual>, parent: &Ref<Visual>, chance: &Cell<u64>| {
        if is_above(child, parent) {
            return;
        }
        if let Some(before) = child.visual_parent() {
            before.visual_children().remove(child);
        }
        // Who heard of that may have put it somewhere, or the parent below it.
        if child.visual_parent().is_none() && !is_above(child, parent) {
            let list = parent.visual_children();
            list.insert(next(chance, list.count() + 1), child.clone());
        }
    };
    let depth = Rc::new(Cell::new(0));
    for one in &all {
        let (all, chance, depth) = (all.iter().map(Ref::downgrade).collect::<Vec<_>>(), chance.clone(), depth.clone());
        one.visual_children().add_collection_changed(Rc::new(move |_: &NotifyCollectionChangedEventArgs<'_, Ref<Visual>>| {
            // A handler finds the change it hears of, and may make another one.
            if depth.get() < 2 && next(&chance, 9) == 0 {
                depth.set(depth.get() + 1);
                let any = &all[next(&chance, all.len())].upgrade().unwrap();
                if let Some(before) = any.visual_parent() {
                    before.visual_children().remove(any);
                }
                depth.set(depth.get() - 1);
            }
        }));
    }
    let type_of = |name: &str| unsafe { &*crate::managed::tests::type_named(name) };
    for step in 0..3000 {
        let root: Ref<Visual> = window.object.clone().cast().unwrap();
        let (one, other) = (&all[next(&chance, all.len())], &all[next(&chance, all.len())]);
        match next(&chance, 12) {
            0..=4 => put(one, other, &chance),
            // The logical parent is one of its own here, maybe one below it in the visual tree.
            10 | 11 if one.parent().is_some() => one.set_parent(None),
            10 | 11 if !std::iter::successors(Some(other.clone().upcast::<StyledElement>()), |at| at.parent()).any(|at| std::ptr::addr_eq(&*at, &**one)) => {
                one.set_parent(other)
            }
            5 | 6 => put(one, &root, &chance),
            7 => other.visual_children().clear(),
            8 if step % 7 == 0 => {
                // It closes with what is in it, and another one is shown.
                let closed = std::mem::replace(&mut window, make(class("Window", HOOK_ROOT)));
                let was_in: Vec<Ref<Visual>> = root.visual_children().snapshot().iter().filter(|one| all.contains(one)).cloned().collect();
                closed.release();
                root.visual_children().clear();
                let weak = root.downgrade();
                drop((closed, root));
                assert!(was_in.iter().all(|one| up(std::ptr::from_ref((**one).upcast()), VISUAL_PARENT) == 0));
                assert!(weak.upgrade().is_none() || was_in.iter().all(|one| one.visual_parent().is_none()));
            }
            _ => one.set_is_visible(!one.is_visible()),
        }
        for visual in &all {
            let at = std::ptr::from_ref::<FerroObject>((**visual).upcast());
            let parent = visual.visual_parent();
            assert_eq!(held(at, AT.visual_parent), parent.as_ref().map_or(0, |parent| std::ptr::from_ref(&**parent) as usize), "step {step}");
            assert_eq!(up(at, VISUAL_PARENT), parent.map_or(0, |parent| data_or_unknown((*parent).upcast()) as usize));
            assert_eq!(below_in_place(at, AT.visual_children), below(at, VISUAL_CHILDREN), "step {step}");
            // SAFETY: an element has a flag at the place.
            assert_eq!(unsafe { *at.cast::<bool>().add(AT.is_effectively_visible as usize) }, visual.is_effectively_visible());
        }
        // What .NET has found above an element it takes from there, until it is told that there is another one.
        for element in &made {
            let (at, data) = (element.at(), element.data as usize);
            let now = [AT.visual_parent, AT.parent].map(|place| held(at, place));
            ABOVE.with(|above| {
                let known = &mut above.borrow_mut().0;
                let all = known.get(&data).copied().unwrap_or_default();
                assert!(all.iter().zip(now).all(|(known, now)| *known == 0 || *known == now), "step {step}: {all:x?} {now:x?}");
                let asked = next(&chance, 5);
                if asked < 2 && now[asked] != 0 {
                    // SAFETY: the address is that of an element.
                    unsafe { ways::know(at.cast::<u8>().cast_mut()) };
                    known.entry(data).or_default()[asked] = now[asked];
                }
            });
        }
        // What is above two elements, and how far: as the ways up say it, which end at a window for .NET.
        let address = |visual: &Ref<Visual>| std::ptr::from_ref::<FerroObject>((**visual).upcast());
        let above = |at: &Ref<Visual>| at.visual_parent().filter(|_| !at.is::<TopLevel>());
        let way = |from: &Ref<Visual>| std::iter::successors(Some(from.clone()), above).map(|at| address(&at)).collect::<Vec<_>>();
        let (left, right) = (way(one), way(other));
        // SAFETY: the addresses are those of objects.
        let (far, top, common) = unsafe {
            let (left, right) = (address(one).cast(), address(other).cast());
            (ways::distance(left, right, true), ways::depth(left, true), ways::common(left, right).cast())
        };
        assert_eq!(far, left.iter().position(|at| *at == right[0]).map_or(-1, |steps| steps as i32), "step {step}");
        assert_eq!((top as usize, common), (left.len() - 1, left.iter().copied().find(|at| right.contains(at)).unwrap_or(std::ptr::null())), "step {step}");
        let top = window.at();
        for name in ["Border", "Panel", "TextBlock"] {
            let (class, below) = (type_of(name), all_below(top, AT.visual_children, type_of(name)));
            // SAFETY: the address is one of an object, and the type one of the library.
            assert_eq!(unsafe { ferro_avalonia_tree_find(top, true, class) } as usize, below.first().copied().unwrap_or(0), "step {step}");
        }
    }
    all.iter().for_each(|one| one.visual_children().clear());
    all.iter().for_each(|one| one.set_parent(None));
    assert!(ABOVE.with(|above| above.borrow().0.is_empty() && above.borrow().1 > 300), "all of it has gone");
    made.iter().chain([&window]).for_each(Element::release);
}

/// What [`ferro_avalonia_take`] makes ready on a way down the visual tree, for .NET without weak handles of its own.
fn take_down(object: *const FerroObject, way: &[WayStep], room: i32) -> Vec<(Made, Taken)> {
    let (mut made, mut taken) = (Vec::<Made>::with_capacity(AT_ONCE), Vec::<Taken>::with_capacity(AT_ONCE));
    // SAFETY: the addresses are those of objects, and there is room; as many as it says are written.
    unsafe {
        let count = ferro_avalonia_take(object, way.as_ptr(), way.len() as i32, true, 0, made.as_mut_ptr(), taken.as_mut_ptr(), room) as usize;
        made.set_len(count);
        taken.set_len(count);
    }
    made.into_iter().zip(taken).collect()
}

/// What FerroUI does for each element it made that .NET takes on its first way down, and when it lets go of it. It measures, and tests nothing: called by
/// `tests::on_the_ui_thread` of the crate with `--include-ignored`.
pub(crate) fn times_of_a_way_down() {
    const PARTS: usize = 1024;
    start();
    let around = make(class("Border", 0));
    let panel = Panel::new();
    let list: &FerroObject = (*panel).upcast();
    assert_eq!(change(around.at(), VISUAL_CHILDREN, 0, &[], &[list]), FERRO_OK);
    let parts: Vec<Ref<Border>> = (0..PARTS / 2)
        .flat_map(|_| {
            let (outer, inner) = (Border::new(), Border::new());
            outer.set_child(Some(inner.clone().upcast()));
            panel.children().add(&outer);
            [&outer, &inner].iter().for_each(|part| part.set_templated_parent(Some(around.object.clone())));
            [outer, inner]
        })
        .collect();
    let mut least = [f64::MAX; 5];
    for _ in 0..500 {
        let mut all = Vec::with_capacity(PARTS);
        let mut took = [0.0; 5];
        while all.len() < PARTS {
            let (mut made, mut taken) = (Vec::<Made>::with_capacity(AT_ONCE), Vec::<Taken>::with_capacity(AT_ONCE));
            let (first, way): (&FerroObject, _) = ((*parts[all.len()]).upcast(), [WayStep { element: list, next: all.len() as u32 / 2 + 1 }]);
            let from = std::time::Instant::now();
            // SAFETY: what is on the way is an element.
            let passed = Down::after(first, &way, true).take(AT_ONCE - 1).filter(|place| record_of(unsafe { &**place }).is_none()).count();
            took[3] += from.elapsed().as_nanos() as f64;
            assert_eq!(passed, AT_ONCE - 1);
            let from = std::time::Instant::now();
            // SAFETY: the addresses are those of objects, and there is room; as many as it says are written.
            unsafe {
                let count = ferro_avalonia_take(first, way.as_ptr(), 1, true, 0, made.as_mut_ptr(), taken.as_mut_ptr(), AT_ONCE as i32) as usize;
                made.set_len(count);
                taken.set_len(count);
            }
            took[0] += from.elapsed().as_nanos() as f64;
            let from = std::time::Instant::now();
            let mut known = (std::ptr::null(), 0);
            // SAFETY: the handles keep the objects.
            assert!(made.iter().all(|one| owner_beside(unsafe { &*one.object }, &mut known) as usize == around.data));
            took[4] += from.elapsed().as_nanos() as f64;
            assert!(taken.iter().all(|one| one.owner as usize == around.data));
            // SAFETY: a record lives as long as the process.
            made.iter().enumerate().for_each(|(at, one)| unsafe { &*one.record }.data.set(((all.len() + at + 1) * 16) as *mut c_void));
            let from = std::time::Instant::now();
            // SAFETY: as many are there.
            unsafe { crate::managed_collected::ferro_avalonia_elements_made(made.as_ptr(), made.len() as i32, true) };
            took[1] += from.elapsed().as_nanos() as f64;
            all.extend(made);
        }
        // As after a collection that took the objects of all.
        crate::managed_collected::tests::look(false, &|_| crate::managed_collected::GONE);
        let from = std::time::Instant::now();
        crate::managed_released::ferro_avalonia_release_now();
        took[2] = from.elapsed().as_nanos() as f64;
        assert!(all.iter().all(|one| ferroui_capi::object_of(one.handle).is_none()));
        least.iter_mut().zip(took).for_each(|(least, took)| *least = least.min(took / PARTS as f64));
    }
    println!("for each part: taken in {:.1} ns, of which found in {:.1} ns and its owner in {:.1} ns; noted in {:.1} ns, let go of in {:.1} ns", least[0], least[3], least[4], least[1], least[2]);
    around.release();
}

/// Who walks down a tree gets the elements FerroUI made with those after them: each once, in the order of the way, and none that has an object of .NET.
pub(crate) fn those_on_a_way_down_are_taken_together() {
    start();
    let around = make(class("Border", 0));
    let (panel, named) = (Panel::new(), unsafe { ferroui_capi::ferro_type_id(c"Border".as_ptr(), -1) });
    let list: &FerroObject = (*panel).upcast();
    assert_eq!(change(around.at(), VISUAL_CHILDREN, 0, &[], &[list]), FERRO_OK);
    let mut all = Vec::new();
    for _ in 0..40 {
        let (outer, inner) = (Border::new(), Border::new());
        outer.set_child(Some(inner.clone().upcast()));
        panel.children().add(&outer);
        all.extend([outer, inner]);
    }
    let object = |place: usize| -> &FerroObject { (*all[place]).upcast() };
    let known = handle_of(all[4].clone().upcast()).unwrap();
    assert_eq!(crate::managed::ferro_avalonia_managed_attach(known, 8 as *mut c_void, 0), FERRO_OK);
    let mut held = vec![(known, 8 as *mut c_void)];
    // The way to one of them: a child of the panel, or the child of one.
    let way = |place: usize| {
        let mut way = vec![WayStep { element: list, next: place as u32 / 2 + 1 }];
        way.extend((place % 2 == 1).then(|| WayStep { element: object(place - 1), next: 1 }));
        way
    };
    // The walk is there and has room for so many. The last one finds only some that have an object, and does not go through the tree for the one that has none.
    let steps: [(usize, i32, Vec<usize>); 6] =
        [(2, 1, vec![2]), (2, 4, vec![2, 3, 5, 6]), (1, 8, vec![1, 7, 8, 9, 10, 11, 12, 13]), (78, 64, vec![78, 79]), (14, 64, (14..78).collect()), (0, 2, vec![0])];
    for (from, room, expected) in steps {
        let taken = take_down(object(from), &way(from), room);
        let expected: Vec<_> = expected.iter().map(|place| std::ptr::from_ref(object(*place))).collect();
        assert_eq!(taken.iter().map(|(made, _)| made.object).collect::<Vec<_>>(), expected, "{room} from {from}");
        for (made, taken) in taken {
            assert!(taken.class == named && taken.owner as usize == around.data);
            // SAFETY: the object is there.
            let record = record_of(unsafe { &*made.object }).unwrap();
            assert!(std::ptr::eq(record, made.record) && ferroui_capi::object_of(made.handle).is_some_and(|object| std::ptr::eq(&*object, made.object)));
            if record.data.get().is_null() {
                record.data.set(16 as *mut c_void);
            }
            record.end_due();
            held.push((made.handle, record.data.get()));
        }
    }
    // The table of its class tells .NET the changes of each: no element has anything of its own for that.
    assert!(all.iter().all(|one| ferroui_base::language_binding::watched_by((**one).upcast()).low == 0));
    for (handle, data) in held {
        // SAFETY: one handle and its object.
        assert_eq!(unsafe { crate::ferro_avalonia_batch_release(&handle, &data, 1) }, 1);
    }
    assert!((0..all.len()).all(|place| record_of(object(place)).is_none()));
    // One of those .NET is making asks for another of them: that is the same one, with one handle, and .NET looks at it once.
    let several = take_down(object(0), &way(0), 3);
    let data: Vec<_> = several.iter().enumerate().map(|(at, (made, _))| unsafe { (*made.record).data.replace((32 + at * 8) as *mut c_void) }).collect();
    data.into_iter().filter(|weak| !weak.is_null()).for_each(crate::managed_released::reuse);
    let asked = take_down(object(1), &way(1), 64);
    assert!(asked.len() == 1 && asked[0].0.handle == several[1].0.handle && std::ptr::eq(asked[0].0.record, several[1].0.record) && asked[0].1.class == named);
    for made in [asked, several].map(|all| all.into_iter().map(|(made, _)| made).collect::<Vec<_>>()) {
        // SAFETY: as many as there are.
        unsafe { crate::managed_collected::ferro_avalonia_elements_made(made.as_ptr(), made.len() as i32, true) };
    }
    let own: Vec<_> = (0..3).map(|place| ferroui_capi::known_handle(object(place)).unwrap()).collect();
    let mut looked = crate::managed_collected::tests::look(false, &|one| if own.contains(&one.handle) { 2 } else { 0 });
    looked.retain(|handle| own.contains(handle));
    assert_eq!(looked, [own[1], own[0], own[2]]);
    crate::managed_released::ferro_avalonia_release_now();
    assert!((0..3).all(|place| ferroui_capi::known_handle(object(place)).is_none()), "nobody holds one any more");
    assert_eq!(change(around.at(), VISUAL_CHILDREN, 0, &[list], &[]), FERRO_OK);
    around.release();
}

/// Objects .NET made ahead on a way down are of the tree as it is when somebody comes to them: an element that has left meanwhile, or is in another place, is not where
/// the way goes, has what is above it now, and is the same one when it comes back.
pub(crate) fn what_was_made_ahead_follows_the_tree() {
    start();
    let around = make(class("Border", 0));
    let (panel, other) = (Panel::new(), Panel::new());
    let (list, elsewhere): (&FerroObject, &FerroObject) = ((*panel).upcast(), (*other).upcast());
    assert_eq!(change(around.at(), VISUAL_CHILDREN, 0, &[], &[list, elsewhere]), FERRO_OK);
    let mut pairs: Vec<(Ref<Border>, Ref<Border>)> = (0..6).map(|_| (Border::new(), Border::new())).collect();
    for (outer, inner) in &pairs {
        outer.set_child(Some(inner.clone().upcast()));
        panel.children().add(outer);
    }
    let at = |border: &Ref<Border>| std::ptr::from_ref::<FerroObject>((**border).upcast());
    let (panel_at, first) = (std::ptr::from_ref(list), at(&pairs[0].0));
    // Without the memory of .NET there is a number for each.
    let mut held = Vec::new();
    let mut give = |made: &Made| {
        let data = ((held.len() + 1) * 16) as *mut c_void;
        // SAFETY: a record lives as long as the process.
        let record = unsafe { &*made.record };
        record.data.set(data);
        record.end_due();
        held.push((made.handle, data));
    };
    let taken = take_down(first, &[WayStep { element: around.at(), next: 1 }, WayStep { element: panel_at, next: 1 }], 64);
    assert_eq!(taken.len(), 13, "the twelve and the panel beside theirs");
    taken.iter().for_each(|(made, _)| give(made));
    let data = |border: &Ref<Border>| record_of((**border).upcast()).map_or(0, |record| record.data.get() as usize);
    let way = || Down::new(&around.object, true).map(|one| one as usize).collect::<Vec<_>>();
    let expected = |pairs: &[(Ref<Border>, Ref<Border>)], behind: &[&Ref<Border>]| -> Vec<usize> {
        let of = pairs.iter().flat_map(|(outer, inner)| [at(outer) as usize, at(inner) as usize]);
        std::iter::once(panel_at as usize).chain(of).chain([std::ptr::from_ref(elsewhere) as usize]).chain(behind.iter().map(|one| at(one) as usize)).collect()
    };
    assert_eq!(way(), expected(&pairs, &[]));
    // One leaves with what is below it, and a child of another one goes to the other panel.
    let (gone, below) = pairs.remove(3);
    assert_eq!(change(panel_at, PANEL_CHILDREN, 3, &[at(&gone)], &[]), FERRO_OK);
    let (left, moved) = pairs.remove(3);
    left.set_child(None);
    other.children().add(&moved);
    assert_eq!(change(panel_at, PANEL_CHILDREN, 3, &[at(&left)], &[]), FERRO_OK);
    assert_eq!(way(), expected(&pairs, &[&moved]));
    assert_eq!((up(at(&gone), VISUAL_PARENT), up(at(&below), VISUAL_PARENT), up(at(&left), VISUAL_PARENT)), (0, data(&gone), 0));
    assert_eq!((owner(at(&gone)), owner(at(&below)), owner(at(&left)), owner(at(&moved))), (0, 0, 0, around.data));
    assert_eq!(up(at(&moved), VISUAL_PARENT), 13 * 16, "the object of the other panel, which was the last one");
    // Nobody but .NET has it, and it comes back as it was.
    let (data_before, address) = (data(&gone), at(&gone));
    let handle = ferroui_capi::known_handle((*gone).upcast()).unwrap();
    drop((gone, below));
    let back = ferroui_capi::object_of(handle).unwrap();
    assert!(std::ptr::eq(&*back, address) && record_of(&back).unwrap().data.get() as usize == data_before);
    let back: Ref<Border> = back.cast().unwrap();
    assert_eq!(change(panel_at, PANEL_CHILDREN, 0, &[], &[address]), FERRO_OK);
    pairs.insert(0, (back.clone(), back.child().unwrap().cast().unwrap()));
    assert_eq!(way(), expected(&pairs, &[&moved]));
    assert_eq!((data(&back), owner(at(&back))), (data_before, around.data));
    // Two lists of the logical tree may have the same element: it gets one handle.
    let (one, two) = (Border::new(), Border::new());
    let twice = Border::new();
    let places = [&one, &two].map(at);
    assert_eq!(change(places[0], LOGICAL_CHILDREN, 0, &[], &[places[1], at(&twice)]), FERRO_OK);
    assert_eq!(change(places[1], LOGICAL_CHILDREN, 0, &[], &[at(&twice)]), FERRO_OK);
    let (mut made, mut known) = (Vec::<Made>::with_capacity(8), Vec::<Taken>::with_capacity(8));
    // SAFETY: the addresses are those of elements, there is room for eight, and as many as it says are written.
    unsafe {
        let step = WayStep { element: places[0], next: 1 };
        let count = ferro_avalonia_take(places[1], &step, 1, false, 0, made.as_mut_ptr(), known.as_mut_ptr(), 8) as usize;
        made.set_len(count);
    }
    assert_eq!(made.iter().map(|one| one.object).collect::<Vec<_>>(), [places[1], at(&twice)]);
    made.iter().for_each(give);
    drop((back, pairs, left, moved, one, two, twice));
    for (handle, data) in held {
        // SAFETY: one handle and its object.
        assert_eq!(unsafe { crate::ferro_avalonia_batch_release(&handle, &data, 1) }, 1);
        assert!(ferroui_capi::object_of(handle).is_none(), "one reference was all there was");
    }
    around.release();
}

/// An element FerroUI made gets a .NET object, loses it to the collector and gets another: its table is copied from the one of its class
/// both times, and not from the copy.
pub(crate) fn an_element_gets_a_second_object_of_net() {
    use ferroui_capi::ferro_release;
    start();
    let (border, first, second) = (Border::new(), Border::new(), Border::new());
    let object: &FerroObject = (*border).upcast();
    let named = unsafe { ferroui_capi::ferro_type_id(c"Border".as_ptr(), -1) };
    let taken = take_down(object, &[], 1);
    assert!(taken.len() == 1 && taken[0].1.class == named && ferroui_capi::object_of(taken[0].0.handle).is_some_and(|found| std::ptr::eq(&*found, object)));
    crate::records::take_record(object);
    ferro_release(taken[0].0.handle);
    for data in 1_usize..4 {
        let handle = handle_of(object.to_ref()).unwrap();
        assert_eq!(crate::managed::ferro_avalonia_managed_attach(handle, data as *mut c_void, HOOK_PLACES | HOOK_TREES), FERRO_OK);
        TOLD.with(|told| told.borrow_mut().clear());
        first.set_child(Some(border.clone().upcast()));
        first.set_child(None);
        assert!(TOLD.with(|told| told.borrow().iter().all(|(of, ..)| *of == data) && !told.borrow().is_empty()));
        crate::records::take_record(object);
        assert_eq!(ferro_release(handle), FERRO_OK);
        // Nobody of .NET is there: it does what its class does.
        second.set_child(Some(border.clone().upcast()));
        second.set_child(None);
    }
}

/// A function that looks at what .NET wrote takes the notes of that itself, whatever it answers: .NET makes no call for it before.
pub(crate) fn what_was_written_is_taken_by_the_call_that_looks() {
    use ferroui_base::language_binding::MEASURE;
    start();
    crate::changes::take();
    let (panel, child) = (make(class("StackPanel", 0)), make(class("Border", 0)));
    // SAFETY: a record lives as long as the program.
    let (note, noted) = (|| unsafe { crate::shared::changes::note(record_of(&child.object).unwrap(), MEASURE.into()) }, || unsafe { crate::shared::changes::waiting() });
    note();
    assert_eq!((noted(), change(panel.at(), PANEL_CHILDREN, 0, &[], &[child.at()])), (1, FERRO_OK));
    assert_eq!((noted(), record_of(&child.object).unwrap().dirty.get()), (0, 0));
    note();
    assert_eq!((change(panel.at(), PANEL_CHILDREN, 0, &[], &[panel.at()]), noted()), (FERRO_INVALID_VALUE, 0), "a refused change takes them too");
    child.release();
    panel.release();
}

/// Hearing one global place property tells only that property on elements without `HOOK_PLACES`, not the other place properties.
pub(crate) fn a_global_place_listener_hears_only_its_property() {
    start();
    let prev = GLOBAL_PLACES.swap(0, Ordering::SeqCst);
    let (panel, child, host) = (make(class("StackPanel", 0)), make(class("Border", 0)), make(class("Border", 0)));
    ferro_avalonia_hear_place(2); // TemplatedParent only
    TOLD.with(|told| told.borrow_mut().clear());
    assert_eq!(change(panel.at(), PANEL_CHILDREN, 0, &[], &[child.at()]), FERRO_OK);
    // Parent / VisualParent must NOT be told when only TemplatedParent is globally heard.
    assert!(TOLD.with(|told| told.borrow().is_empty()), "unexpected place notification for Parent/VisualParent");
    // TemplatedParent MUST be told even without HOOK_PLACES.
    let styled: Ref<StyledElement> = child.object.cast().unwrap();
    styled.set_templated_parent(Some(host.object.clone()));
    assert!(TOLD.with(|told| told.borrow().iter().any(|&(of, what, [_, new, _])| of == child.data && what == PLACED + TEMPLATED_PARENT && new == host.data)));
    styled.set_templated_parent(None);
    assert_eq!(change(panel.at(), PANEL_CHILDREN, 0, &[child.at()], &[]), FERRO_OK);
    GLOBAL_PLACES.store(prev, Ordering::SeqCst);
    child.release();
    host.release();
    panel.release();
}
