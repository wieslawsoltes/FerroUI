use std::any::Any;
use std::sync::Arc;

use super::dispatcher_operation::OperationCore;
use super::dispatcher_priority_queue::DispatcherPriorityQueue;
use super::{Dispatcher, DispatcherPriority};

fn operation(dispatcher: &Arc<Dispatcher>, priority: DispatcherPriority) -> Arc<OperationCore> {
    OperationCore::new_send(dispatcher, priority, false, Box::new(|| Box::new(()) as Box<dyn Any + Send>))
}

fn drain(queue: &mut DispatcherPriorityQueue) -> Vec<Arc<OperationCore>> {
    let mut result = Vec::new();
    while queue.peek().is_some() {
        result.push(queue.dequeue());
    }
    result
}

fn index_of(items: &[Arc<OperationCore>], item: &Arc<OperationCore>) -> usize {
    items.iter().position(|i| Arc::ptr_eq(i, item)).unwrap()
}

#[test]
fn empty_queue_has_invalid_max_priority() {
    let queue = DispatcherPriorityQueue::new();
    assert_eq!(queue.max_priority(), DispatcherPriority::INVALID);
    assert!(queue.peek().is_none());
    assert!(queue.peek_all().is_empty());
}

#[test]
fn dequeues_by_priority_then_arrival_order() {
    let _scope = Dispatcher::unit_test_scope();
    let dispatcher = Dispatcher::current_dispatcher();
    let mut queue = DispatcherPriorityQueue::new();

    let background1 = operation(&dispatcher, DispatcherPriority::BACKGROUND);
    let render1 = operation(&dispatcher, DispatcherPriority::RENDER);
    let background2 = operation(&dispatcher, DispatcherPriority::BACKGROUND);
    let send = operation(&dispatcher, DispatcherPriority::SEND);
    let render2 = operation(&dispatcher, DispatcherPriority::RENDER);
    let inactive = operation(&dispatcher, DispatcherPriority::INACTIVE);
    let all = [&background1, &render1, &background2, &send, &render2, &inactive];
    for item in all {
        queue.enqueue(item.priority(), item.clone());
        assert!(item.is_queued());
    }

    assert_eq!(queue.max_priority(), DispatcherPriority::SEND);
    let sequential = queue.peek_all();
    for (i, item) in all.iter().enumerate() {
        assert_eq!(index_of(&sequential, item), i);
    }

    let order = drain(&mut queue);
    let expected = [&send, &render1, &render2, &background1, &background2, &inactive];
    assert_eq!(order.len(), expected.len());
    for (i, item) in expected.iter().enumerate() {
        assert!(Arc::ptr_eq(&order[i], item), "unexpected item at {i}");
        assert!(!item.is_queued());
    }
    assert_eq!(queue.max_priority(), DispatcherPriority::INVALID);
}

#[test]
fn remove_item_unlinks_from_both_chains() {
    let _scope = Dispatcher::unit_test_scope();
    let dispatcher = Dispatcher::current_dispatcher();
    let mut queue = DispatcherPriorityQueue::new();

    let a = operation(&dispatcher, DispatcherPriority::NORMAL);
    let b = operation(&dispatcher, DispatcherPriority::NORMAL);
    let c = operation(&dispatcher, DispatcherPriority::NORMAL);
    let d = operation(&dispatcher, DispatcherPriority::INPUT);
    for item in [&a, &b, &c, &d] {
        queue.enqueue(item.priority(), item.clone());
    }

    queue.remove_item(&b);
    assert!(!b.is_queued());
    assert_eq!(queue.peek_all().len(), 3);

    queue.remove_item(&a);
    assert!(Arc::ptr_eq(&queue.peek().unwrap(), &c));
    queue.remove_item(&c);
    assert_eq!(queue.max_priority(), DispatcherPriority::INPUT);
    queue.remove_item(&d);
    assert_eq!(queue.max_priority(), DispatcherPriority::INVALID);

    // Slots are reused.
    queue.enqueue(b.priority(), b.clone());
    assert!(Arc::ptr_eq(&queue.dequeue(), &b));
}

#[test]
fn change_item_priority_keeps_sequential_order_in_the_new_chain() {
    let _scope = Dispatcher::unit_test_scope();
    let dispatcher = Dispatcher::current_dispatcher();
    let mut queue = DispatcherPriorityQueue::new();

    let promoted1 = operation(&dispatcher, DispatcherPriority::BACKGROUND);
    let promoted2 = operation(&dispatcher, DispatcherPriority::INPUT);
    let render = operation(&dispatcher, DispatcherPriority::RENDER);
    let late = operation(&dispatcher, DispatcherPriority::BACKGROUND);
    for item in [&promoted1, &promoted2, &render, &late] {
        queue.enqueue(item.priority(), item.clone());
    }

    queue.change_item_priority(&promoted1, DispatcherPriority::RENDER);
    queue.change_item_priority(&promoted2, DispatcherPriority::RENDER);
    // Promoted after `render` in arrival order.
    queue.change_item_priority(&late, DispatcherPriority::RENDER);

    let order = drain(&mut queue);
    let expected = [&promoted1, &promoted2, &render, &late];
    for (i, item) in expected.iter().enumerate() {
        assert!(Arc::ptr_eq(&order[i], item), "unexpected item at {i}");
    }
}

#[test]
fn clear_empties_the_queue() {
    let _scope = Dispatcher::unit_test_scope();
    let dispatcher = Dispatcher::current_dispatcher();
    let mut queue = DispatcherPriorityQueue::new();
    let a = operation(&dispatcher, DispatcherPriority::NORMAL);
    let b = operation(&dispatcher, DispatcherPriority::BACKGROUND);
    queue.enqueue(a.priority(), a.clone());
    queue.enqueue(b.priority(), b.clone());

    let cleared = queue.clear();
    assert_eq!(cleared.len(), 2);
    assert!(!a.is_queued() && !b.is_queued());
    assert!(queue.peek().is_none());
    assert_eq!(queue.max_priority(), DispatcherPriority::INVALID);

    queue.enqueue(a.priority(), a.clone());
    assert!(Arc::ptr_eq(&queue.dequeue(), &a));
}

/// Random histories of jobs with turns of a binding among them, beside a list that has each turn for itself: the same job comes next, and what the binding
/// reads is the highest priority after each step.
#[cfg(feature = "language-binding")]
#[test]
fn joined_turns_run_in_the_order_of_items_of_their_own() {
    use std::sync::atomic::Ordering;
    /// A job in the order of its arrival: its priority, and the operation where it is no turn.
    type Job = (DispatcherPriority, Option<Arc<OperationCore>>);
    let _scope = Dispatcher::unit_test_scope();
    let dispatcher = Dispatcher::current_dispatcher();
    let mut queue = DispatcherPriorityQueue::new();
    let words = queue.words();
    let mut jobs: Vec<Job> = Vec::new();
    let (mut joined, mut own, mut followed) = (0, 0, 0);
    let mut chance = 11_u64;
    let mut next = |below: usize| {
        chance = chance.wrapping_mul(0x5851_F42D_4C95_7F2D).wrapping_add(0x1405_7B7E_F767_814F);
        (chance >> 33) as usize % below
    };
    let mut priority = DispatcherPriority::NORMAL;
    for _ in 0..20_000 {
        if next(8) == 0 {
            priority = DispatcherPriority::from_value(DispatcherPriority::NORMAL.value() - next(3) as i32);
        }
        let others: Vec<usize> = (0..jobs.len()).filter(|at| jobs[*at].1.is_some()).collect();
        match next(12) {
            0..=4 => {
                // As the binding does it: one more where the last item has turns of this priority.
                let last = words.last_turns.load(Ordering::Acquire);
                if last >> 24 & 0x7F == (priority.value() - DispatcherPriority::INVALID.value() + 1) as u32 {
                    words.last_turns.store(last + 1, Ordering::Release);
                    joined += 1;
                } else {
                    queue.enqueue_turn(priority, || OperationCore::new_turns(&dispatcher, |_| {}));
                    own += 1;
                }
                jobs.push((priority, None));
            }
            5 => {
                let item = operation(&dispatcher, priority);
                queue.enqueue(priority, item.clone());
                jobs.push((priority, Some(item)));
            }
            6 if !others.is_empty() => {
                let at = others[next(others.len())];
                if let (of, Some(item)) = &mut jobs[at] {
                    queue.change_item_priority(item, priority);
                    *of = priority;
                }
            }
            7 if !others.is_empty() => {
                if let (_, Some(item)) = jobs.remove(others[next(others.len())]) {
                    queue.remove_item(&item);
                }
            }
            8 if next(8) == 0 => queue.close_turns(),
            9 if next(200) == 0 => {
                queue.clear();
                jobs.clear();
            }
            _ => {
                let highest = jobs.iter().map(|(priority, _)| *priority).max();
                let first = jobs.iter().position(|(priority, _)| Some(*priority) == highest);
                let item = queue.peek();
                assert_eq!(item.is_some(), first.is_some());
                if let (Some(item), Some(first)) = (item, first) {
                    match jobs.remove(first) {
                        (_, Some(expected)) => {
                            assert!(Arc::ptr_eq(&item, &expected));
                            queue.remove_item(&item);
                        }
                        (priority, None) => {
                            assert!(item.turn().is_some());
                            assert_eq!(item.priority(), priority);
                            queue.take_turn(&item);
                            // The binding goes on where the next turn is the next job.
                            while next(8) != 0 {
                                let last = words.last_turns.load(Ordering::Acquire);
                                let first = 0x80 | (priority.value() - DispatcherPriority::INVALID.value() + 1) as u32;
                                if last >> 24 != first || last & 0xFF_FFFF < 2 || queue.max_priority() != priority {
                                    break;
                                }
                                words.last_turns.store(last - 1, Ordering::Release);
                                let first = jobs.iter().position(|(of, _)| *of == priority);
                                let gone = first.map(|at| jobs.remove(at));
                                assert!(matches!(gone, Some((_, None))), "a turn follows at once, and a job of FerroUI is before it");
                                followed += 1;
                            }
                        }
                    }
                }
            }
        }
        let highest = jobs.iter().map(|(priority, _)| *priority).max().unwrap_or(DispatcherPriority::INVALID);
        let waiting = words.waiting.load(Ordering::Acquire);
        assert_eq!(waiting == 0, jobs.is_empty());
        assert_eq!(DispatcherPriority::INVALID.value() + 31 - waiting.max(1).leading_zeros() as i32, highest.value());
        assert_eq!(queue.max_priority(), highest);
    }
    assert!(joined > own && followed > 200, "{joined} turns joined, {own} did not, {followed} followed at once");
}
