//! A list whose rows are made anew only when what they show is another.

use ferroui_base::Ref;
use ferroui_controls::{Control, ListBox};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub(super) struct Rows<T> {
    pub list: Ref<ListBox>,
    shown: RefCell<Vec<T>>,
    #[allow(clippy::type_complexity)]
    make: Box<dyn Fn(&T) -> Ref<Control>>,
    is_updating: Cell<bool>,
}

impl<T: PartialEq + 'static> Rows<T> {
    /// `pick` is called with the rows that the user chose, in their order.
    pub fn new(make: impl Fn(&T) -> Ref<Control> + 'static, pick: impl Fn(&[usize]) + 'static) -> Rc<Self> {
        let list = ListBox::new();
        let rows =
            Self { list: list.clone(), shown: RefCell::default(), make: Box::new(make), is_updating: Cell::new(false) };
        let rows = Rc::new(rows);
        let weak = Rc::downgrade(&rows);
        list.selection_changed(move |sender, _| {
            if weak.upgrade().is_none_or(|rows| rows.is_updating.get()) {
                return;
            }
            let Some(list) = sender.downcast_ref::<ListBox>() else { return };
            let chosen = list.selection().selected_indexes();
            let mut chosen: Vec<usize> = chosen.iter().filter_map(|index| index.try_into().ok()).collect();
            chosen.sort_unstable();
            if !chosen.is_empty() {
                pick(&chosen);
            }
        });
        rows
    }

    /// What a row shows.
    pub fn item(&self, index: usize) -> Option<T>
    where
        T: Clone,
    {
        self.shown.borrow().get(index).cloned()
    }

    pub fn set(&self, items: Vec<T>, selected: &[usize]) {
        self.is_updating.set(true);
        if *self.shown.borrow() != items {
            let list = self.list.items();
            let mut shown = self.shown.borrow_mut();
            // The rows before the first one that changed stay, with the focus that they may have.
            let same = shown.iter().zip(&items).take_while(|(old, new)| old == new).count();
            for index in (same..shown.len()).rev() {
                list.remove_at(index);
            }
            for item in &items[same..] {
                list.add(Some(Rc::new((self.make)(item))));
            }
            *shown = items;
        }
        let selection = self.list.selection();
        let mut known: Vec<i32> = selection.selected_indexes().iter().collect();
        known.sort_unstable();
        if !known.iter().map(|index| *index as usize).eq(selected.iter().copied()) {
            selection.clear();
            selected.iter().for_each(|index| selection.select(*index as i32));
        }
        self.is_updating.set(false);
    }
}
