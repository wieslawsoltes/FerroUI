use super::{IServerObject, ServerCompositor};
use crate::rendering::composition::transport::BatchStreamReader;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

/// A server-side list container capable of receiving changes from the UI
/// thread: the part of the list that is another one.
///
/// Embedded by the generated property block of a list class; the items are
/// the server objects the batch names.
#[derive(Default)]
pub struct ServerList {
    list: RefCell<Vec<Rc<dyn IServerObject>>>,
}

impl ServerList {
    pub fn new() -> Self {
        Self::default()
    }

    /// A snapshot of the items.
    pub fn list(&self) -> Vec<Rc<dyn IServerObject>> {
        self.list.borrow().clone()
    }

    /// Drops the items.
    pub fn clear(&self) {
        self.list.borrow_mut().clear();
    }

    pub fn count(&self) -> usize {
        self.list.borrow().len()
    }

    /// The items viewed as their concrete type. Panics if an item is of
    /// another type.
    pub fn items<T: IServerObject>(&self) -> Vec<Rc<T>> {
        self.items_of(0..self.count())
    }

    /// The items `range` viewed as their concrete type, as [`items`](Self::items) has them.
    #[doc(hidden)]
    pub fn items_of<T: IServerObject>(&self, range: Range<usize>) -> Vec<Rc<T>> {
        self.list.borrow()[range]
            .iter()
            .map(|item| match item.clone().into_any_rc().downcast::<T>() {
                Ok(item) => item,
                Err(_) => panic!("a server list holds an item of another type"),
            })
            .collect()
    }

    /// Reads the list part of the changes of the object. The changes of the
    /// base class follow. Returns the range of the list that is another one, and how many items are there now.
    pub fn deserialize_changes_core(
        &self,
        reader: &mut BatchStreamReader<'_>,
        compositor: Option<&Rc<ServerCompositor>>,
    ) -> Option<(Range<usize>, usize)> {
        if reader.read::<u8>() == 0 {
            return None;
        }
        let first = reader.read::<u32>() as usize;
        let last = reader.read::<u32>() as usize;
        let count = reader.read::<u32>() as usize;
        let mut list = self.list.borrow_mut();
        let Some(end) = list.len().checked_sub(last).filter(|end| first <= *end) else {
            panic!("a batch keeps {first} and {last} items of a server list of {}", list.len());
        };
        let items = (0..count).map(|_| {
            let Some(id) = reader.read_server_object() else {
                panic!("a batch lists a null item in a server list");
            };
            match compositor.and_then(|c| c.get_object(id)) {
                Some(object) => object,
                None => panic!("a batch refers to server object {id:?}, which does not exist"),
            }
        });
        let left: Vec<Rc<dyn IServerObject>> = list.splice(first..end, items).collect();
        // One that goes may have something to do with the list.
        drop(list);
        drop(left);
        Some((first..end, count))
    }
}
