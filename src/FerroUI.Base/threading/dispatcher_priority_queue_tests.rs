use std::any::Any;
use std::sync::Arc;

use super::dispatcher_operation::OperationCore;
use super::dispatcher_priority_queue::DispatcherPriorityQueue;
#[cfg(feature = "language-binding")]
use super::dispatcher_priority_queue::{chain_index, IS_FIRST, IS_TAKEN, TURNS};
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
    let mut queue = DispatcherPriorityQueue::new();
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
    let (mut joined, mut own, mut followed, mut stayed) = (0, 0, 0, 0);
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
                // As the binding does it: one more where this priority has turns that others join.
                let turns = &words.turns[chain_index(priority)];
                let seen = turns.load(Ordering::Acquire);
                if seen != 0 {
                    turns.store(seen + 1, Ordering::Release);
                    joined += 1;
                    stayed += u32::from(seen & TURNS == 0);
                } else {
                    queue.enqueue_turn(priority, || OperationCore::new_turns(&dispatcher));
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
                            assert!(item.is_turns());
                            assert_eq!(item.priority(), priority);
                            queue.take_turn(&item);
                            // The binding goes on where the next turn is the next job.
                            while next(8) != 0 {
                                let turns = &words.turns[chain_index(priority)];
                                let seen = turns.load(Ordering::Acquire);
                                let highest = 31 - words.waiting.load(Ordering::Acquire).max(1).leading_zeros() as usize;
                                if seen & !IS_TAKEN <= IS_FIRST || highest != chain_index(priority) {
                                    break;
                                }
                                turns.store((seen - 1) | IS_TAKEN, Ordering::Release);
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
        // The item of a last turn stays until somebody looks at the queue, and the next turn may join it.
        if next(3) == 0 {
            continue;
        }
        let highest = jobs.iter().map(|(priority, _)| *priority).max().unwrap_or(DispatcherPriority::INVALID);
        assert_eq!(queue.max_priority(), highest);
        let waiting = words.waiting.load(Ordering::Acquire);
        assert_eq!(waiting == 0, jobs.is_empty());
        assert_eq!(DispatcherPriority::INVALID.value() + 31 - waiting.max(1).leading_zeros() as i32, highest.value());
    }
    let counts = format!("{joined} turns joined, {stayed} of them an item without any, {own} did not, {followed} followed at once");
    assert!(joined > own && followed > 200 && stayed > 20, "{counts}");
}

/// Turns of two priorities one after the other are two items, however many there are, and each priority is run through at once.
#[cfg(feature = "language-binding")]
#[test]
fn turns_of_two_priorities_in_turns_are_an_item_for_each() {
    use std::cell::Cell;
    use std::sync::atomic::Ordering;
    let _scope = Dispatcher::unit_test_scope();
    let dispatcher = Dispatcher::current_dispatcher();
    let mut queue = DispatcherPriorityQueue::new();
    let words = queue.words();
    let (made, calls) = (Cell::new(0), Cell::new(0));
    let seen = |priority: DispatcherPriority| words.turns[chain_index(priority)].load(Ordering::Acquire);
    let post = |queue: &mut DispatcherPriorityQueue, priority: DispatcherPriority| {
        if seen(priority) != 0 {
            words.turns[chain_index(priority)].fetch_add(1, Ordering::AcqRel);
            return;
        }
        calls.set(calls.get() + 1);
        queue.enqueue_turn(priority, || {
            made.set(made.get() + 1);
            OperationCore::new_turns(&dispatcher)
        });
    };
    let [high, low] = [DispatcherPriority::NORMAL, DispatcherPriority::BACKGROUND];
    for _ in 0..3 {
        for _ in 0..50 {
            post(&mut queue, high);
            post(&mut queue, low);
        }
        assert_eq!((queue.peek_all().len(), seen(high), seen(low)), (2, IS_FIRST | 50, IS_FIRST | 50));
        for priority in [high, low] {
            for left in (0..50).rev() {
                let item = queue.peek().unwrap();
                assert_eq!(item.priority(), priority);
                queue.take_turn(&item);
                assert_eq!(seen(priority) & TURNS, left);
            }
        }
        assert!(queue.peek().is_none());
    }
    assert_eq!((made.get(), calls.get()), (2, 6), "the items have their next use");

    // A job of FerroUI before the turns: they follow each other once it is done, for the item that has its turn is the first one.
    let own = operation(&dispatcher, high);
    queue.enqueue(high, own.clone());
    post(&mut queue, high);
    post(&mut queue, high);
    assert_eq!(seen(high), 2);
    queue.remove_item(&own);
    let turns = queue.peek().unwrap();
    queue.take_turn(&turns);
    assert_eq!(seen(high), IS_FIRST | IS_TAKEN | 1);

    // One after them: what comes later is behind it, at every priority.
    post(&mut queue, low);
    queue.enqueue(low, operation(&dispatcher, low));
    assert_eq!((seen(high), seen(low)), (0, 0));
    post(&mut queue, low);
    assert_eq!(seen(low), 1);
    assert_eq!(queue.peek_all().len(), 4);
}
