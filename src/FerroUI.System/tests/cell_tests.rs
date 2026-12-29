use super::*;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;

fn message_of(work: impl FnOnce()) -> String {
    let fault = catch_unwind(AssertUnwindSafe(work)).expect_err("the work is refused");
    fault.downcast_ref::<&str>().map(|text| text.to_string()).or_else(|| fault.downcast_ref::<String>().cloned()).unwrap()
}

#[test]
fn a_cell_does_what_the_one_of_the_standard_library_does() {
    let cell = RefCell::new(vec![1]);
    cell.borrow_mut().push(2);
    {
        let (first, second) = (cell.borrow(), cell.borrow());
        assert!(*first == [1, 2] && *second == [1, 2]);
        assert!(cell.try_borrow().is_ok() && cell.try_borrow_mut().is_err());
    }
    assert_eq!(cell.replace(vec![3]), [1, 2]);
    assert_eq!(cell.clone(), cell);
    assert_eq!(cell.take(), [3]);
    assert!(cell.into_inner().is_empty());
}

#[test]
fn a_borrow_that_cannot_be_is_a_fault() {
    let cell = RefCell::new(0);
    {
        let _changed = cell.borrow_mut();
        assert!(message_of(|| drop(cell.borrow())).starts_with("already mutably borrowed"));
        assert!(message_of(|| drop(cell.borrow_mut())).starts_with("already borrowed"));
    }
    let _read = cell.borrow();
    assert!(message_of(|| _ = cell.replace(1)).starts_with("already borrowed"));
}

#[test]
fn a_cell_holds_a_value_behind_a_trait() {
    let cell: Rc<RefCell<dyn std::any::Any>> = Rc::new(RefCell::new(5_i32));
    assert_eq!(cell.borrow().downcast_ref::<i32>(), Some(&5));
}

#[test]
fn an_expected_value_is_given_and_a_missing_one_has_its_text() {
    assert_eq!(crate::expected!(Some(4), "a number"), 4);
    let nothing: Option<i32> = None;
    assert_eq!(message_of(|| _ = crate::expected!(nothing, "a number")), "a number");
}
