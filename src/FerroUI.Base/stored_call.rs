//! Closures that are kept and called, as trait objects of one method.
//!
//! The table of a `dyn Fn` has a slot for `FnOnce::call_once`, which consumes the closure. Nothing can call it through an `Rc`, but the
//! compiler has to fill it: with a copy of the closure's code that also drops what the closure holds. Where many closures are stored for
//! different types, the copies are as large as the closures. The tables of these traits have the call alone (docs/binary-size.md, section
//! 4.40).
//!
//! Every closure of the arguments is a `Call1` or `Call2`. Its parameters need their types written out, as nothing else gives them.

/// A closure of one argument.
pub(crate) trait Call1<A, R> {
    fn run(&self, argument: A) -> R;
}

impl<A, R, F: Fn(A) -> R> Call1<A, R> for F {
    #[inline]
    fn run(&self, argument: A) -> R {
        self(argument)
    }
}

/// A closure of two arguments.
pub(crate) trait Call2<A, B, R> {
    fn run(&self, first: A, second: B) -> R;
}

impl<A, B, R, F: Fn(A, B) -> R> Call2<A, B, R> for F {
    #[inline]
    fn run(&self, first: A, second: B) -> R {
        self(first, second)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn a_stored_closure_is_called_and_dropped_once() {
        let calls = Rc::new(Cell::new(0));
        let held = calls.clone();
        let stored: Rc<dyn for<'a> Call1<&'a str, usize>> = Rc::new(move |text: &str| {
            held.set(held.get() + 1);
            text.len()
        });
        let other = stored.clone();
        assert_eq!((stored.run("four"), other.run("")), (4, 0));
        assert_eq!((calls.get(), Rc::strong_count(&calls)), (2, 2));
        drop(stored);
        assert_eq!(Rc::strong_count(&calls), 2);
        drop(other);
        assert_eq!(Rc::strong_count(&calls), 1);

        let both: Rc<dyn for<'a, 'b> Call2<&'a str, &'b str, bool>> = Rc::new(|a: &str, b: &str| a == b);
        assert!(both.run("a", "a") && !both.run("a", "b"));
    }
}
