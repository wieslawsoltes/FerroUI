//! A root in a window with a layout manager of its own: that one hears what is below the root, the one of the window all others.

use super::own_layout::lay_out_with;
use super::{ILayoutManager, Layoutable};
use crate::threading::Dispatcher;
use crate::tree_tests::{TestRoot, TestSource};
use crate::utilities::HandlerList;
use crate::Ref;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A layout manager that lays nothing out: it notes what it is told, with the address of the element.
struct Notes {
    told: RefCell<Vec<(char, usize)>>,
    passes: HandlerList<dyn Fn()>,
}

fn address(element: &Layoutable) -> usize {
    std::ptr::from_ref(element).addr()
}

impl Notes {
    fn note(&self, what: char, element: usize) {
        self.told.borrow_mut().push((what, element));
    }

    fn told(&self) -> Vec<(char, usize)> {
        self.told.take()
    }
}

impl ILayoutManager for Notes {
    fn add_layout_updated(&self, handler: Rc<dyn Fn()>) -> u64 {
        self.note('+', 0);
        self.passes.add(handler)
    }
    fn remove_layout_updated(&self, token: u64) {
        self.note('-', 0);
        self.passes.remove(token);
    }
    fn invalidate_measure(&self, control: &Layoutable) {
        self.note('m', address(control));
    }
    fn invalidate_arrange(&self, control: &Layoutable) {
        self.note('a', address(control));
    }
    fn execute_layout_pass(&self) {
        self.passes.snapshot().iter().for_each(|(_, handler)| handler());
    }
    fn execute_initial_layout_pass(&self) {}
    fn register_effective_viewport_listener(&self, control: &Layoutable) {
        self.note('v', address(control));
    }
    fn unregister_effective_viewport_listener(&self, control: &Layoutable) {
        self.note('w', address(control));
    }
    fn dispose(&self) {}
}

fn below(parent: &Layoutable) -> Ref<Layoutable> {
    let child = Layoutable::new();
    parent.visual_children().add(child.clone().upcast());
    child
}

#[test]
fn a_layout_manager_of_a_root_in_a_window_hears_what_is_below_that_root() {
    let _scope = Dispatcher::unit_test_scope();
    let top = TestRoot::new();
    let (root, beside) = (below(&top), below(&top));
    let child = below(&root);
    let source = TestSource::new(top.clone(), 1.0);
    top.set_presentation_source_for_root_visual(Some(source.clone()));
    let window = source.manager();
    window.execute_initial_layout_pass();

    let notes = Rc::new(Notes { told: RefCell::default(), passes: HandlerList::new() });
    let own: Rc<dyn ILayoutManager> = notes.clone();
    let passes = Rc::new(Cell::new(0));
    let count = passes.clone();
    let heard = child.layout_updated(move || count.set(count.get() + 1));
    // The window told the element its passes: from now on the other one does.
    lay_out_with(&root, Some(&own));
    assert_eq!(notes.told(), [('+', 0)]);
    window.execute_layout_pass();
    assert_eq!(passes.get(), 0);
    own.execute_layout_pass();
    assert_eq!(passes.get(), 1);

    // Once for each element, and the window hears nothing of them.
    for element in [&child, &root, &child] {
        element.invalidate_measure();
        element.invalidate_arrange();
    }
    assert_eq!(notes.told(), [('m', address(&child)), ('m', address(&root))]);
    assert_eq!((window.to_measure_count(), window.to_arrange_count()), (0, 0));
    beside.invalidate_measure();
    assert_eq!((window.to_measure_count(), notes.told()), (1, vec![]));

    // What comes below the root later hears that one, too, until it leaves.
    let late = Layoutable::new();
    let _viewport = late.effective_viewport_changed(|_| {});
    let _passes = late.layout_updated(|| {});
    root.visual_children().add(late.clone().upcast());
    assert_eq!(notes.told(), [('+', 0), ('v', address(&late))]);
    root.visual_children().remove(&late.clone().upcast());
    assert_eq!(notes.told(), [('-', 0), ('w', address(&late))]);

    // A layout manager of a program hears of each element that leaves the logical tree, and is asked for each.
    top.logical_children().add(root.clone().upcast());
    root.logical_children().add(late.clone().upcast());
    let below_late = Layoutable::new();
    late.logical_children().add(below_late.clone().upcast());
    late.visual_children().add(below_late.clone().upcast());
    root.visual_children().add(late.clone().upcast());
    [&late, &below_late].iter().for_each(|element| element.measure(crate::Size::new(5.0, 5.0)));
    notes.told();
    root.logical_children().remove(&late.clone().upcast());
    assert_eq!(notes.told(), [('m', address(&late)), ('m', address(&below_late))]);
    root.visual_children().remove(&late.clone().upcast());
    notes.told();

    // Again the one of the window: it hears what became invalid meanwhile.
    lay_out_with(&root, None);
    assert_eq!(notes.told(), [('-', 0)]);
    window.execute_layout_pass();
    assert!([&root, &child, &beside].iter().all(|element| element.is_measure_valid() && element.is_arrange_valid()));
    assert_eq!((passes.get(), notes.told()), (2, vec![]));
    drop(heard);
    top.set_presentation_source_for_root_visual(None);
}

#[test]
fn a_root_in_no_window_has_no_layout_manager() {
    let _scope = Dispatcher::unit_test_scope();
    let root = Layoutable::new();
    let own: Rc<dyn ILayoutManager> = Rc::new(Notes { told: RefCell::default(), passes: HandlerList::new() });
    lay_out_with(&root, Some(&own));
    assert!(root.get_layout_manager().is_none());
}
