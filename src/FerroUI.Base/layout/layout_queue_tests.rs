//! Port of `LayoutQueueTests.cs`.

use super::layout_queue::{ElementPlaces, LayoutQueue};
use super::Layoutable;
use crate::Ref;
use std::collections::VecDeque;

fn s(value: &str) -> String {
    value.to_owned()
}

fn items(target: &LayoutQueue<String>) -> Vec<String> {
    target.into_iter().cloned().collect()
}

#[test]
fn should_enqueue() {
    let mut target = LayoutQueue::<String>::new(|_| true);
    let mut ref_queue = VecDeque::new();
    let items_ = ["1", "2", "3"];

    for item in items_ {
        target.enqueue(s(item));
        ref_queue.push_back(s(item));
    }

    assert_eq!(ref_queue.into_iter().collect::<Vec<_>>(), items(&target));
}

#[test]
fn should_dequeue() {
    let mut target = LayoutQueue::<String>::new(|_| true);
    let mut ref_queue = VecDeque::new();
    let items_ = ["1", "2", "3"];

    for item in items_ {
        target.enqueue(s(item));
        ref_queue.push_back(s(item));
    }

    while let Some(expected) = ref_queue.pop_front() {
        assert_eq!(expected, target.dequeue());
    }
}

#[test]
fn should_enqueue_unique_elements() {
    let mut target = LayoutQueue::<String>::new(|_| true);
    let items_ = ["1", "2", "3", "1"];

    for item in items_ {
        target.enqueue(s(item));
    }

    assert_eq!(3, target.count());
    assert_eq!(items_.iter().take(3).map(|x| s(x)).collect::<Vec<_>>(), items(&target));
}

#[test]
fn shouldnt_enqueue_more_than_limit_in_loop() {
    let mut target = LayoutQueue::<String>::new(|_| true);

    //1
    target.enqueue(s("Foo"));

    assert_eq!(1, target.count());

    target.begin_loop(3);

    target.dequeue();

    //2
    target.enqueue(s("Foo"));

    target.dequeue();

    //3
    target.enqueue(s("Foo"));

    assert_eq!(1, target.count());

    target.dequeue();

    //4 more than limit shouldn't be added
    target.enqueue(s("Foo"));

    assert_eq!(0, target.count());
}

#[test]
fn shouldnt_count_unique_enqueue_for_limit_in_loop() {
    let mut target = LayoutQueue::<String>::new(|_| true);

    //1
    target.enqueue(s("Foo"));

    assert_eq!(1, target.count());

    target.begin_loop(3);

    target.dequeue();

    //2
    target.enqueue(s("Foo"));
    target.enqueue(s("Foo"));

    target.dequeue();

    //3
    target.enqueue(s("Foo"));
    target.enqueue(s("Foo"));

    assert_eq!(1, target.count());

    target.dequeue();

    //4 more than limit shouldn't be added
    target.enqueue(s("Foo"));

    assert_eq!(0, target.count());
}

#[test]
fn should_enqueue_when_condition_true_after_loop_when_limit_met() {
    let mut target = LayoutQueue::<String>::new(|_| true);

    //1
    target.enqueue(s("Foo"));

    assert_eq!(1, target.count());

    target.begin_loop(3);

    target.dequeue();

    //2
    target.enqueue(s("Foo"));

    target.dequeue();

    //3
    target.enqueue(s("Foo"));

    assert_eq!(1, target.count());

    target.dequeue();

    //4 more than limit shouldn't be added to queue
    target.enqueue(s("Foo"));

    assert_eq!(0, target.count());

    target.end_loop();

    //after loop should be added once
    assert_eq!(1, target.count());
    assert_eq!(Some(&s("Foo")), target.into_iter().next());
}

#[test]
fn shouldnt_enqueue_when_condition_false_after_loop_when_limit_met() {
    let mut target = LayoutQueue::<String>::new(|_| false);

    //1
    target.enqueue(s("Foo"));

    assert_eq!(1, target.count());

    target.begin_loop(3);

    target.dequeue();

    //2
    target.enqueue(s("Foo"));

    target.dequeue();

    //3
    target.enqueue(s("Foo"));

    assert_eq!(1, target.count());

    target.dequeue();

    //4 more than limit shouldn't be added
    target.enqueue(s("Foo"));

    assert_eq!(0, target.count());

    target.end_loop();

    assert_eq!(0, target.count());
}

#[test]
fn an_element_is_found_by_the_place_it_has_itself() {
    let mut first = LayoutQueue::<Ref<Layoutable>, ElementPlaces<0>>::new(|_| true);
    let mut second = LayoutQueue::<Ref<Layoutable>, ElementPlaces<0>>::new(|_| true);
    let elements: Vec<_> = (0..70_000).map(|_| Layoutable::new()).collect();
    first.begin_loop(2);
    for element in &elements {
        first.enqueue(element.clone());
        first.enqueue(element.clone());
    }
    assert_eq!(first.count(), elements.len(), "one that waits is not queued again");
    for element in &elements {
        assert_eq!(first.dequeue(), *element);
    }
    first.enqueue(elements[69_999].clone());
    first.dequeue();
    first.enqueue(elements[69_999].clone());
    assert_eq!(first.count(), 0, "twice in a loop is the most");
    // In another queue it has no entry, whatever it says; and none in this one after the loop.
    second.enqueue(elements[69_999].clone());
    assert_eq!(second.count(), 1);
    first.end_loop();
    assert_eq!(first.dequeue(), elements[69_999], "what was stopped has one more attempt");
    first.enqueue(elements[0].clone());
    assert_eq!(first.dequeue(), elements[0]);
}
