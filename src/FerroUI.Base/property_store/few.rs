//! A list of which most objects have one item.

use std::ops::Deref;

/// A list that has its only item in its own place: it asks for a block of memory with the second one, and then for one with room for `ROOM`.
pub(crate) enum Few<T, const ROOM: usize> {
    One(T),
    List(Vec<T>),
}

impl<T, const ROOM: usize> Default for Few<T, ROOM> {
    #[inline]
    fn default() -> Self {
        Self::List(Vec::new())
    }
}

impl<T, const ROOM: usize> Deref for Few<T, ROOM> {
    type Target = [T];

    #[inline]
    fn deref(&self) -> &[T] {
        match self {
            Self::One(item) => std::slice::from_ref(item),
            Self::List(list) => list,
        }
    }
}

impl<T, const ROOM: usize> Few<T, ROOM> {
    #[inline]
    pub fn insert(&mut self, index: usize, item: T) {
        match self {
            Self::List(list) if list.capacity() > 0 => list.insert(index, item),
            Self::List(_) => *self = Self::One(item),
            Self::One(_) => self.insert_second(index, item),
        }
    }

    #[inline]
    pub fn push(&mut self, item: T) {
        self.insert(self.len(), item);
    }

    fn insert_second(&mut self, index: usize, item: T) {
        let mut list = Vec::with_capacity(ROOM);
        if let Self::One(first) = std::mem::take(self) {
            list.push(first);
        }
        list.insert(index, item);
        *self = Self::List(list);
    }

    pub fn remove(&mut self, index: usize) -> T {
        match self {
            Self::List(list) => list.remove(index),
            Self::One(_) => match std::mem::take(self) {
                Self::One(item) if index == 0 => item,
                _ => panic!("no item at {index} of one"),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Few;
    use std::rc::Rc;

    #[test]
    fn a_list_of_few_items_is_a_list() {
        for count in 0..6_usize {
            let mut few = Few::<Rc<usize>, 4>::default();
            let mut list = Vec::new();
            for item in 0..count {
                // In front of the last one each time.
                let index = item.saturating_sub(1);
                few.insert(index, Rc::new(item));
                list.insert(index, Rc::new(item));
                assert_eq!(*few, *list);
                assert_eq!(matches!(few, Few::One(_)), item == 0, "one item needs no block");
            }
            while !list.is_empty() {
                let index = list.len() / 2;
                assert_eq!(few.remove(index), list.remove(index));
                assert_eq!(*few, *list);
            }
            few.push(Rc::new(9));
            assert_eq!(*few, [Rc::new(9)]);
            few.push(Rc::new(8));
            assert_eq!(*few, [Rc::new(9), Rc::new(8)]);
        }
    }

    #[test]
    fn a_list_of_few_handles_is_as_large_as_a_vector() {
        assert_eq!(std::mem::size_of::<Few<Rc<dyn std::any::Any>, 4>>(), std::mem::size_of::<Vec<Rc<dyn std::any::Any>>>());
    }
}
