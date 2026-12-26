//! [`SharedSort`] against `slice::sort_by`.

use std::cmp::Ordering;

use crate::collections::SharedSort;

/// A generator of numbers that needs no crate.
struct Numbers(u64);

impl Numbers {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % below
    }
}

#[test]
fn the_order_is_that_of_sort_by() {
    let mut numbers = Numbers(7);
    for round in 0..400 {
        let count = round % 71;
        let items: Vec<(u64, String)> =
            (0..count).map(|place| (numbers.next(9), format!("item {place}"))).collect();
        let (mut expected, mut sorted) = (items.clone(), items);
        expected.sort_by(|a, b| b.0.cmp(&a.0));
        sorted.sort_shared_by(|a, b| b.0.cmp(&a.0));
        assert_eq!(sorted, expected);
        expected.sort_by_key(|item| item.0);
        sorted.sort_shared_by_key(|item| item.0);
        assert_eq!(sorted, expected);
    }
}

#[test]
fn items_without_a_size_and_short_lists_are_left_alone() {
    let mut units = [(); 5];
    units.sort_shared_by(|_, _| Ordering::Greater);
    let mut one = [Box::new(1)];
    one.sort_shared_by(|_, _| unreachable!());
    assert_eq!(*one[0], 1);
    <[u8]>::sort_shared_by(&mut [], |_, _| unreachable!());
}

#[test]
fn a_comparison_that_panics_leaves_the_list_as_it_was() {
    let mut items: Vec<String> = (0..40).rev().map(|number| number.to_string()).collect();
    let before = items.clone();
    let mut calls = 0;
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        items.sort_shared_by(|a, b| {
            calls += 1;
            assert!(calls < 20);
            a.cmp(b)
        })
    }));
    assert!(result.is_err());
    assert_eq!(items, before);
}
