//! Elements beside each other and above each other share the way to the root (`LayoutManager::lay_out`): a layout does the same, in the same order,
//! as when each of them goes it.

use super::layout_cost_tests::window_of;
use super::layout_manager::{SHARED_WAYS, WAY_MARKS, WAY_STEPS};
use super::{ILayoutManager, Layoutable, LayoutableImpl, LayoutableImplExt};
use crate::threading::Dispatcher;
use crate::tree_tests::{TestRoot, TestSource};
use crate::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Rect, Ref, Size, StyledElementImpl, Visual, VisualImpl,
};
use std::cell::RefCell;

const NODES: usize = 24;
const ROUNDS: usize = 12;

/// An element that notes when it is measured and arranged, and may change the tree then.
#[repr(C)]
struct Node {
    base: Layoutable,
    number: usize,
}

ferro_class!(Node: Layoutable);
ferro_impl_classes!(Node: FerroObjectImpl, StyledElementImpl, VisualImpl);

#[crate::ferro_override]
impl LayoutableImpl for Node {
    fn measure_override(this: &Self, available_size: Size) -> Size {
        happens('m', this.number, available_size);
        let size = Self::parent_measure_override(this, available_size);
        let wanted = with(|world| world.wanted[this.number]);
        Size::new(size.width.max(wanted), size.height.max(wanted / 2.0))
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        happens('a', this.number, final_size);
        Self::parent_arrange_override(this, final_size)
    }
}

struct World {
    nodes: Vec<Ref<Node>>,
    wanted: Vec<f64>,
    random: u64,
    /// How many changes the layout that runs still makes itself.
    within: u64,
    calls: Vec<(char, usize, Size)>,
}

#[derive(Clone, Copy)]
struct Change {
    kind: u64,
    node: usize,
    under: usize,
    wanted: f64,
}

crate::ferro_thread_local! {
    static WORLD: RefCell<Option<World>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with(|world| f(world.borrow_mut().as_mut().expect("a world")))
}

impl World {
    fn below(&mut self, limit: usize) -> usize {
        self.random ^= self.random << 13;
        self.random ^= self.random >> 7;
        self.random ^= self.random << 17;
        (self.random >> 8) as usize % limit
    }

    fn change(&mut self) -> Change {
        Change {
            kind: self.below(9) as u64,
            node: 1 + self.below(NODES - 1),
            under: self.below(NODES),
            wanted: self.below(8) as f64 * 10.0,
        }
    }
}

fn happens(what: char, number: usize, size: Size) {
    let change = with(|world| {
        world.calls.push((what, number, size));
        if world.within == 0 || world.below(5) != 0 {
            return None;
        }
        world.within -= 1;
        Some(world.change())
    });
    if let Some(change) = change {
        make(change);
    }
}

fn leave(element: &Ref<Node>) {
    if let Some(parent) = element.visual_parent() {
        parent.visual_children().remove(&element.clone().upcast());
    }
}

/// Whether an element is another one, or above it.
fn holds(element: &Ref<Node>, other: &Ref<Node>) -> bool {
    let element: Ref<Visual> = element.clone().upcast();
    let mut at: Option<Ref<Visual>> = Some(other.clone().upcast());
    while let Some(visual) = at {
        if visual == element {
            return true;
        }
        at = visual.visual_parent();
    }
    false
}

fn make(change: Change) {
    let (element, under) = with(|world| (world.nodes[change.node].clone(), world.nodes[change.under].clone()));
    match change.kind {
        0 | 1 => element.invalidate_measure(),
        2 | 3 => element.invalidate_arrange(),
        4 => element.set_is_visible(!element.is_visible()),
        5 => leave(&element),
        6 if !holds(&element, &under) => {
            leave(&element);
            under.visual_children().add(element.clone().upcast());
        }
        _ => {
            with(|world| world.wanted[change.node] = change.wanted);
            element.invalidate_measure();
        }
    }
}

/// What a layout did, and what the elements were in the end.
#[derive(Debug, PartialEq)]
struct Done {
    calls: Vec<(char, usize, Size)>,
    elements: Vec<(bool, bool, Size, Rect)>,
}

/// Lays the trees of `windows` windows out again and again while they change, and tells how many elements shared the way of the one before.
fn lay_out(seed: u64, shared: bool, windows: usize) -> (Done, u32) {
    let _scope = Dispatcher::unit_test_scope();
    SHARED_WAYS.with(|ways| ways.set(shared.then_some(0)));
    let nodes: Vec<Ref<Node>> = (0..NODES).map(|number| instantiate(Node { base: Layoutable::construct(), number })).collect();
    let world = World { nodes: nodes.clone(), wanted: vec![0.0; NODES], random: seed, within: 0, calls: Vec::new() };
    WORLD.with(|slot| *slot.borrow_mut() = Some(world));
    for number in windows..NODES {
        // Few that have others below them, so that many are beside each other.
        let above = with(|world| world.below(number.div_ceil(4)));
        nodes[above].visual_children().add(nodes[number].clone().upcast());
    }
    let sources: Vec<_> = nodes[..windows]
        .iter()
        .map(|node| {
            let root = TestRoot::new();
            root.visual_children().add(node.clone().upcast());
            let source = TestSource::new(root.clone(), 1.0);
            root.set_presentation_source_for_root_visual(Some(source.clone()));
            source.manager().execute_initial_layout_pass();
            (root, source)
        })
        .collect();
    for round in 0..ROUNDS {
        for _ in 0..with(|world| 1 + world.below(10)) {
            make(with(World::change));
        }
        // Every other layout changes nothing itself.
        with(|world| world.within = if round % 2 == 0 { 0 } else { 3 });
        sources.iter().for_each(|(_, source)| source.manager().execute_layout_pass());
        with(|world| world.within = 0);
    }
    sources.iter().for_each(|(root, _)| root.set_presentation_source_for_root_visual(None));
    let elements = nodes
        .iter()
        .map(|node| (node.is_measure_valid(), node.is_arrange_valid(), node.desired_size(), node.bounds()))
        .collect();
    let calls = WORLD.with(|slot| slot.borrow_mut().take()).expect("a world").calls;
    let ways = SHARED_WAYS.with(|ways| ways.replace(Some(0)));
    (Done { calls, elements }, ways.unwrap_or(0))
}

#[test]
fn a_layout_does_the_same_as_when_each_element_goes_to_the_root() {
    let mut ways = 0;
    for seed in 1..=300u64 {
        let random = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        let windows = 1 + (seed % 3 == 0) as usize;
        let (shared, count) = lay_out(random, true, windows);
        let (each, _) = lay_out(random, false, windows);
        assert_eq!(shared, each, "history {seed}");
        ways += count;
    }
    assert!(ways > 100, "the elements of these histories share {ways} ways");
}

#[test]
fn the_way_of_elements_beside_each_other_is_gone_once() {
    let _scope = Dispatcher::unit_test_scope();
    let (root, middle) = (TestRoot::new(), Layoutable::new());
    root.visual_children().add(middle.clone().upcast());
    let leaves: Vec<Ref<Layoutable>> = (0..40).map(|_| Layoutable::new()).collect();
    for leaf in &leaves {
        middle.visual_children().add(leaf.clone().upcast());
    }
    let source = TestSource::new(root.clone(), 1.0);
    root.set_presentation_source_for_root_visual(Some(source.clone()));
    let manager = source.manager();
    manager.execute_initial_layout_pass();
    for leaf in &leaves {
        leaf.invalidate_measure();
    }
    SHARED_WAYS.with(|ways| ways.set(Some(0)));
    manager.execute_layout_pass();
    assert!(leaves.iter().all(|leaf| leaf.is_measure_valid() && leaf.is_arrange_valid()));
    assert_eq!(SHARED_WAYS.with(|ways| ways.get()), Some(39 + 39), "one to measure and one to arrange go to the root");
}

/// How many elements a layout looks at on the ways of those of its queues.
fn steps_of(source: &TestSource) -> u32 {
    WAY_STEPS.with(|steps| steps.set(0));
    WAY_MARKS.with(|marks| marks.set(0));
    source.manager().execute_layout_pass();
    WAY_STEPS.with(|steps| steps.get())
}

/// How many elements that layout left on the way for the next one.
fn marks() -> u32 {
    WAY_MARKS.with(|marks| marks.get())
}

#[test]
fn elements_with_parents_beside_each_other_share_the_way_above_those() {
    let _scope = Dispatcher::unit_test_scope();
    let (_root, source, leaves) = window_of(&[1, 5, 8]);
    leaves.iter().for_each(|leaf| leaf.invalidate_measure());
    // To measure and to arrange, the first leaf goes to the root, the first one of each other tile to the panel, and all others to their tile.
    assert_eq!(steps_of(&source), 2 * (4 + 4 * 2 + 35));
    assert!(leaves.iter().all(|leaf| leaf.is_measure_valid() && leaf.is_arrange_valid()));
}

#[test]
fn the_elements_above_one_with_another_size_do_not_each_go_to_the_root() {
    let _scope = Dispatcher::unit_test_scope();
    let (_root, source, leaves) = window_of(&[1; 50]);
    for size in 1..4 {
        leaves[0].set_width(size as f64);
        // The leaf goes to the root, and the others, which are measured after it, find that way. All are arranged from the root when the leaf is.
        // Each on its own would look at 1,377 elements.
        let steps = steps_of(&source);
        assert!(steps <= 3 * 51, "{steps} elements");
        assert!(marks() <= 51, "{} elements on the way", marks());
        assert_eq!(leaves[0].bounds().width, size as f64);
    }
}

#[test]
fn elements_leave_only_the_way_that_another_one_can_take() {
    let _scope = Dispatcher::unit_test_scope();
    // A panel with eight tiles, each with four elements above one another in it.
    let (_root, source, leaves) = window_of(&[1, 8, 1, 1, 1, 1]);
    for _ in 0..3 {
        leaves.iter().for_each(|leaf| leaf.invalidate_measure());
        // To measure and to arrange, the first leaf goes to the root and the others to the panel. The root and the panel are left on the way: no
        // other leaf comes to what is in the tile of one.
        assert_eq!(steps_of(&source), 2 * (7 + 7 * 5));
        assert_eq!(marks(), 2 * 2);
        assert!(leaves.iter().all(|leaf| leaf.is_measure_valid() && leaf.is_arrange_valid()));
    }

    // One leaf makes all above it larger: they are measured one after the other, and each finds the one above it on the way.
    for size in 1..4 {
        leaves[3].set_width(size as f64);
        let steps = steps_of(&source);
        assert!(steps <= 7 + 6 + 7, "{steps} elements");
        assert_eq!(leaves[3].bounds().width, size as f64);
    }

    // One element alone leaves no way.
    leaves[5].invalidate_measure();
    assert_eq!(steps_of(&source), 7 + 7);
    assert_eq!(marks(), 0);
}

#[test]
fn a_layout_leaves_no_way_and_no_element_behind() {
    let _scope = Dispatcher::unit_test_scope();
    let (_root, source, mut leaves) = window_of(&[1, 5, 8]);
    leaves.iter().for_each(|leaf| leaf.invalidate_measure());
    source.manager().execute_layout_pass();
    let tile = leaves[0].visual_parent().expect("a tile");
    assert!(leaves.iter().all(|leaf| !leaf.is_on_way()));
    assert!(!tile.downcast_ref::<Layoutable>().expect("a tile").is_on_way());
    let known = tile.downgrade();
    leaves.clear();
    tile.visual_parent().expect("the panel").visual_children().remove(&tile);
    drop(tile);
    assert!(known.upgrade().is_none(), "the layout manager holds an element that was on a way");
}
