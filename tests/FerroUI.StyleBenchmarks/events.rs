//! Raises of an event on a chain of elements (a measurement, not for the engines).

use crate::harness::{Case, Run};
use ferroui_base::interactivity::{Interactive, InteractiveImpl, RoutedEvent, RoutedEventArgs, RoutingStrategies};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StaticType, StyledElementImpl, Visual, VisualImpl};
use std::cell::Cell;
use std::hint::black_box;
use std::rc::Rc;

const DEPTH: usize = 16;

#[repr(C)]
struct Node {
    base: Interactive,
}

ferro_class!(Node: Interactive);
ferro_impl_classes!(Node: FerroObjectImpl, StyledElementImpl, VisualImpl, LayoutableImpl, InteractiveImpl);

/// A class no element of the chain is.
#[repr(C)]
struct OtherNode {
    base: Interactive,
}

ferro_class!(OtherNode: Interactive);
ferro_impl_classes!(OtherNode: FerroObjectImpl, StyledElementImpl, VisualImpl, LayoutableImpl, InteractiveImpl);

/// `listen` adds the handlers, which add to the number.
fn raise_in(depth: usize, strategies: RoutingStrategies, listen: impl FnOnce(&RoutedEvent<RoutedEventArgs>, &[Ref<Node>], &Rc<Cell<u64>>)) -> Case {
    let chain: Vec<_> = (0..depth).map(|_| instantiate(Node { base: Interactive::construct() })).collect();
    for pair in chain.windows(2) {
        pair[0].visual_children().add(pair[1].clone().upcast::<Visual>());
    }
    let event = RoutedEvent::<RoutedEventArgs>::new("BenchmarkEvent", strategies, Node::TYPE);
    let seen = Rc::new(Cell::new(0));
    listen(&event, &chain, &seen);
    let args = RoutedEventArgs::with_event(&event);
    Case::new(1_000, || {}, move || {
        for _ in 0..1_000 {
            black_box(&chain[depth - 1]).raise_event(black_box(&args));
        }
        black_box(seen.get());
    })
}

fn raise(strategies: RoutingStrategies, listen: impl FnOnce(&RoutedEvent<RoutedEventArgs>, &[Ref<Node>], &Rc<Cell<u64>>)) -> Case {
    raise_in(DEPTH, strategies, listen)
}

fn to_each(event: &RoutedEvent<RoutedEventArgs>, chain: &[Ref<Node>], seen: &Rc<Cell<u64>>, count: usize) {
    for element in chain {
        for _ in 0..count {
            let seen = seen.clone();
            element.add_handler(event, move |_, _: &RoutedEventArgs| seen.set(seen.get() + 1));
        }
    }
}

fn to_class<T: ferroui_base::ObjectType>(event: &RoutedEvent<RoutedEventArgs>, seen: &Rc<Cell<u64>>) {
    let seen = seen.clone();
    event.add_class_handler::<T>(move |_, _: &RoutedEventArgs| seen.set(seen.get() + 1)).detach();
}

pub fn run(run: &Run) {
    let bubble = RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE;
    let both = bubble | RoutingStrategies::TUNNEL;
    run.case("event: raise, nobody listens", || raise(bubble, |_, _, _| ()));
    run.case("event: raise, a handler of each element", || raise(bubble, |event, chain, seen| to_each(event, chain, seen, 1)));
    run.case("event: raise, three handlers of each element", || raise(bubble, |event, chain, seen| to_each(event, chain, seen, 3)));
    run.case("event: raise, a handler of the only element", || raise_in(1, bubble, |event, chain, seen| to_each(event, chain, seen, 1)));
    run.case("event: raise, a class handler", || raise(bubble, |event, _, seen| to_class::<Node>(event, seen)));
    run.case("event: raise, a class handler of another class", || raise(bubble, |event, _, seen| to_class::<OtherNode>(event, seen)));
    run.case("event: raise, a class handler and a handler of each element, two passes", || {
        raise(both, |event, chain, seen| {
            to_class::<Node>(event, seen);
            to_each(event, chain, seen, 1);
        })
    });
}
