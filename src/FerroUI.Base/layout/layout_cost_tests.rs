//! What a layout costs for one change of a tree, in instructions of the thread, which do not move with what else the machine does:
//! `cargo test --profile fast-release -p ferroui-base --lib layout_cost -- --ignored --nocapture`.

use super::{ILayoutManager, Layoutable};
use crate::threading::Dispatcher;
use crate::tree_tests::{TestRoot, TestSource};
use crate::{Ref, Visual};
use std::rc::Rc;

/// A window with elements in the levels of `counts`, each of them with as many below it as the next number says; those of the last level.
pub(super) fn window_of(counts: &[usize]) -> (Ref<TestRoot>, Rc<TestSource>, Vec<Ref<Layoutable>>) {
    let root = TestRoot::new();
    let source = TestSource::new(root.clone(), 1.0);
    let mut level: Vec<Ref<Visual>> = vec![root.clone().upcast()];
    let mut leaves: Vec<Ref<Layoutable>> = Vec::new();
    for count in counts {
        leaves.clear();
        for above in &level {
            for _ in 0..*count {
                let element = Layoutable::new();
                above.visual_children().add(element.clone().upcast());
                leaves.push(element);
            }
        }
        level = leaves.iter().map(|element| element.clone().upcast()).collect();
    }
    root.set_presentation_source_for_root_visual(Some(source.clone()));
    source.manager().execute_initial_layout_pass();
    (root, source, leaves)
}

/// The instructions the calling thread retired up to now, where the system counts them for a thread (macOS on Apple silicon), else zero.
#[cfg(target_os = "macos")]
fn instructions() -> u64 {
    /// Asks for the pair of the instructions and the cycles.
    const INSTRUCTIONS_AND_CYCLES: i32 = 1;
    unsafe extern "C" {
        fn thread_selfcounts(kind: i32, buffer: *mut u64, bytes: usize) -> i32;
    }
    let mut counts = [0_u64; 2];
    // SAFETY: the call writes the two 64-bit counts it is asked for, and the buffer has room for both.
    let status = unsafe { thread_selfcounts(INSTRUCTIONS_AND_CYCLES, counts.as_mut_ptr(), std::mem::size_of_val(&counts)) };
    if status == 0 { counts[0] } else { 0 }
}

#[cfg(not(target_os = "macos"))]
fn instructions() -> u64 {
    0
}

/// The mean of 20 changes, each with the layout after it, once a few are made.
fn print(name: &str, source: &TestSource, mut change: impl FnMut(usize)) {
    let mut before = 0;
    for i in 0..24 {
        if i == 4 {
            before = instructions();
        }
        change(i);
        source.manager().execute_layout_pass();
    }
    println!("COST {name}: {} instructions", (instructions() - before) / 20);
}

#[test]
#[ignore = "prints what a change costs"]
fn report() {
    let _scope = Dispatcher::unit_test_scope();
    for depth in [10, 50] {
        let (_root, source, leaves) = window_of(&vec![1; depth]);
        print(&format!("a leaf {depth} levels deep, the same size"), &source, |_| leaves[0].invalidate_measure());
        print(&format!("a leaf {depth} levels deep, another size"), &source, |i| leaves[0].set_width(1.0 + i as f64));
    }
    for (name, counts) in [("in one panel", [1, 1_000]), ("in 100 panels", [100, 10])] {
        let (_root, source, leaves) = window_of(&counts);
        print(&format!("1,000 elements {name}, the same size"), &source, |_| {
            leaves.iter().for_each(|leaf| leaf.invalidate_measure());
        });
        print(&format!("1,000 elements {name}, another size"), &source, |i| {
            leaves.iter().for_each(|leaf| leaf.set_width(1.0 + i as f64));
        });
        print(&format!("1,000 elements {name}, arranged alone"), &source, |_| {
            leaves.iter().for_each(|leaf| leaf.invalidate_arrange());
        });
    }

    let (root, source, _leaves) = window_of(&[1, 10, 10, 100]);
    let tree = root.visual_children().get(0);
    let (mut leaves, mut comes) = (0, 0);
    for _ in 0..20 {
        let before = instructions();
        root.visual_children().remove(&tree);
        source.manager().execute_layout_pass();
        let between = instructions();
        root.visual_children().add(tree.clone());
        source.manager().execute_layout_pass();
        leaves += between - before;
        comes += instructions() - between;
    }
    println!("COST a tree of 10,111 elements leaves: {} instructions", leaves / 20);
    println!("COST a tree of 10,111 elements comes back: {} instructions", comes / 20);
}
