//! What the handlers of a layout write without a call is laid out in the same pass.

use super::{ILayoutManager, Layoutable};
use crate::language_binding::{set_hooks, Hears, Hooks};
use crate::threading::Dispatcher;
use crate::tree_tests::{TestRoot, TestSource};
use crate::Ref;
use std::cell::{Cell, RefCell};

crate::ferro_thread_local! {
    static WRITTEN: RefCell<Option<(Ref<Layoutable>, fn(&Layoutable))>> = const { RefCell::new(None) };
    static LOOKS: Cell<u32> = const { Cell::new(0) };
}

/// Lays an element out again after a change, and has `write` noted while that layout runs.
fn written_in_a_layout(write: fn(&Layoutable)) -> Ref<Layoutable> {
    let _scope = Dispatcher::unit_test_scope();
    let (root, element) = (TestRoot::new(), Layoutable::new());
    root.visual_children().add(element.clone().upcast());
    let source = TestSource::new(root.clone(), 1.0);
    root.set_presentation_source_for_root_visual(Some(source.clone()));
    let manager = source.manager();
    manager.execute_initial_layout_pass();
    assert!(element.is_measure_valid() && element.is_arrange_valid());
    set_hooks(&Hooks {
        watch: |_, _| {},
        is_own: |_| false,
        hears: |_, _| true,
        hearer: |_| None, hears_on: |_, _| Hears::Yes, hears_inherited: |_, _| true, asks_inherited: |_, _| true, assets: |_, _| None, keys: |_, _| {},
        look: || {
            // The first look is the one before the pass.
            LOOKS.set(LOOKS.get() + 1);
            if LOOKS.get() == 2 {
                if let Some((element, write)) = WRITTEN.take() {
                    write(&element);
                }
            }
        },
    });
    LOOKS.set(0);
    WRITTEN.set(Some((element.clone(), write)));
    element.invalidate_measure();
    manager.execute_layout_pass();
    assert!(WRITTEN.take().is_none(), "the layout looked");
    element
}

#[test]
fn a_measure_is_not_left() {
    let element = written_in_a_layout(Layoutable::invalidate_measure);
    assert!(element.is_measure_valid() && element.is_arrange_valid());
}

#[test]
fn an_arrangement_alone_is_not_left() {
    let element = written_in_a_layout(Layoutable::invalidate_arrange);
    assert!(element.is_arrange_valid());
}
