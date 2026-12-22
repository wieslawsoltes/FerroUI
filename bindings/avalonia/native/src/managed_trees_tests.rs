//! The trees as .NET sees them and changes them. They need the UI thread: `tests::on_the_ui_thread` of the crate calls them.

use super::*;
use crate::managed::tests::{class, make, of_ferro, Element};
use crate::managed_calls::{ManagedCallbacks, HOOK_PLACES, HOOK_TREES};
use ferroui_capi::{ferro_init, FERRO_OK};
use ferroui_controls::Border;
use std::cell::RefCell;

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
}

unsafe extern "C" fn tell_tree(data: *mut c_void, what: i32, one: *const c_void, other: *const c_void, source: *const c_void) {
    // SAFETY: the addresses are those of objects, or null.
    let others = [one, other, source].map(|place| unsafe { ferro_avalonia_data_at(place.cast()) as usize });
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
    let calls = ManagedCallbacks { tree: tell_tree, children_changed: tell_children, ..ManagedCallbacks::none() };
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

fn up(object: *const FerroObject, what: i32) -> usize {
    // SAFETY: the address is one of an object.
    unsafe { ferro_avalonia_above(object, what) as usize }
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

/// The elements on a way, asked for in blocks of `room`.
fn walk(from: &Element, how: i32, class: *const TypeInfo, room: usize) -> Vec<usize> {
    let mut all: Vec<usize> = Vec::new();
    loop {
        let mut found: Vec<TreeChild> = Vec::with_capacity(room);
        let after = all.last().map_or(std::ptr::null(), |place| *place as *const FerroObject);
        // SAFETY: the addresses are those of objects; there is room for as many.
        unsafe {
            let count = ferro_avalonia_tree_walk(from.at(), after, how, class, found.as_mut_ptr(), room as i32);
            found.set_len(count as usize);
        }
        all.extend(found.iter().map(|child| child.place as usize));
        if found.len() < room {
            return all;
        }
    }
}

pub(crate) fn a_way_through_a_tree_goes_on_where_it_stopped() {
    start();
    let (panel, border) = (class("StackPanel", 0), class("Border", 0));
    let elements: Vec<Element> = (0..7).map(|at| make(if at == 0 || at == 2 { panel } else { border })).collect();
    let [root, first, middle, last, inner, deep, second] = &elements[..] else { unreachable!() };
    // root > first, middle > (inner > deep, second), last
    assert_eq!(change(root.at(), PANEL_CHILDREN, 0, &[], &[first.at(), middle.at(), last.at()]), FERRO_OK);
    assert_eq!(change(middle.at(), PANEL_CHILDREN, 0, &[], &[inner.at(), second.at()]), FERRO_OK);
    assert_eq!(change(inner.at(), VISUAL_CHILDREN, 0, &[], &[deep.at()]), FERRO_OK);
    for room in 1..8 {
        assert_eq!(walk(root, WALK_VISUAL_DESCENDANTS, std::ptr::null(), room), places(&[first, middle, inner, deep, second, last]));
        assert_eq!(walk(root, WALK_LOGICAL_DESCENDANTS, std::ptr::null(), room), places(&[first, middle, inner, second, last]));
        assert_eq!(walk(middle, WALK_VISUAL_DESCENDANTS, std::ptr::null(), room), places(&[inner, deep, second]));
        assert_eq!(walk(root, WALK_VISUAL_DESCENDANTS, panel, room), places(&[middle]));
        assert_eq!(walk(deep, WALK_VISUAL_ANCESTORS, std::ptr::null(), room), places(&[inner, middle, root]));
        assert_eq!(walk(deep, WALK_VISUAL_ANCESTORS, panel, room), places(&[middle, root]));
        assert!(walk(deep, WALK_LOGICAL_ANCESTORS, std::ptr::null(), room).is_empty() && walk(deep, WALK_VISUAL_DESCENDANTS, std::ptr::null(), room).is_empty());
    }
}

pub(crate) fn the_owner_is_the_nearest_element_of_net_around() {
    start();
    let border = class("Border", 0);
    let (outer, inner, other) = (make(border), make(border), make(border));
    let ferro: Vec<Ref<Border>> = (0..3).map(|_| of_ferro("Border").cast().unwrap()).collect();
    let at = |border: &Ref<Border>| std::ptr::from_ref::<FerroObject>((**border).upcast());
    assert_eq!(owner(at(&ferro[2])), 0);
    // outer > inner > ferro 0 > ferro 1 > ferro 2
    assert_eq!(change(outer.at(), VISUAL_CHILDREN, 0, &[], &[inner.at()]), FERRO_OK);
    assert_eq!(change(inner.at(), VISUAL_CHILDREN, 0, &[], &[at(&ferro[0])]), FERRO_OK);
    ferro[0].set_child(Some(ferro[1].clone().upcast()));
    ferro[1].set_child(Some(ferro[2].clone().upcast()));
    assert_eq!(ferro.iter().map(|border| owner(at(border))).collect::<Vec<_>>(), [inner.data; 3]);
    assert_eq!((owner(inner.at()), owner(outer.at())), (outer.data, 0));
    // One FerroUI made with an object of .NET is no owner.
    let handle = handle_of(ferro[1].clone().upcast()).unwrap();
    assert_eq!(crate::managed::ferro_avalonia_managed_attach(handle, 8 as *mut c_void, 0), FERRO_OK);
    assert_eq!((up(at(&ferro[2]), VISUAL_PARENT), owner(at(&ferro[2]))), (8, inner.data));
    // What is of a template belongs to the control it is of, wherever it is.
    ferro[2].set_templated_parent(Some(other.object.clone()));
    assert_eq!(owner(at(&ferro[2])), other.data);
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
    // SAFETY: the address is one of an object.
    let state = |object| unsafe { ferro_avalonia_tree_state(object) } & 3;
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

/// An element FerroUI made gets a .NET object, loses it to the collector and gets another: its table is copied from the one of its class
/// both times, and not from the copy.
pub(crate) fn an_element_gets_a_second_object_of_net() {
    use ferroui_capi::{ferro_release, handle_of};
    start();
    let (border, first, second) = (Border::new(), Border::new(), Border::new());
    let object: &FerroObject = (*border).upcast();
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
