//! A list of a pane. Only the rows that are seen are made, so it can be as long as the document.

use crate::dialogs::form::{later, View};
use ferroui_base::input::{InputElement, Key, KeyEventArgs};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::HorizontalAlignment;
use ferroui_base::{BoxedValue, Ref, Thickness};
use ferroui_controls::templates::FuncDataTemplate;
use ferroui_controls::{ItemsSource, ListBox, ListBoxItem, ScrollViewer};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type Make = Rc<dyn Fn(usize) -> Option<View>>;

#[derive(Clone)]
pub(super) struct Rows {
    pub view: Ref<ListBox>,
    /// The selection is set by the pane and not by the user.
    is_filling: Rc<Cell<bool>>,
    make: Rc<RefCell<Option<Make>>>,
}

impl Rows {
    pub fn new() -> Self {
        let view = ListBox::new();
        view.set_horizontal_alignment(HorizontalAlignment::Stretch);
        view.set_border_thickness(Thickness::default());
        view.set_padding(Thickness::default());
        view.set_background(None);
        let make: Rc<RefCell<Option<Make>>> = Rc::default();
        let own = Rc::downgrade(&make);
        let template = FuncDataTemplate::for_type::<usize>(
            move |index, _| {
                let make = own.upgrade()?.borrow().clone()?;
                make(*index)
            },
            false,
        );
        view.set_item_template(Some(template));
        view.container_prepared(|e| {
            let container = e.container();
            if let Some(item) = container.downcast_ref::<ListBoxItem>() {
                item.set_padding(Thickness::new(8.0, 4.0, 8.0, 4.0));
                item.set_min_height(0.0);
            }
        })
        .detach();
        Self {
            view,
            is_filling: Rc::default(),
            make,
        }
    }

    /// Calls something with the row that the user chooses. A click on the chosen row does it
    /// again.
    pub fn on_pick(&self, pick: impl Fn(usize) + 'static) {
        let pick = Rc::new(pick);
        let (own, is_filling) = (Rc::clone(&pick), Rc::clone(&self.is_filling));
        let list = self.view.downgrade();
        let last: Rc<Cell<Option<usize>>> = Rc::default();
        let known = Rc::clone(&last);
        self.view.selection_changed(move |_, _| {
            let chosen = list.upgrade().and_then(|list| chosen(&list));
            if let (false, Some(index)) = (is_filling.get(), chosen) {
                known.set(Some(index));
                own(index);
            }
        });
        let list = self.view.downgrade();
        self.view
            .add_handler(InputElement::tapped_event(), move |_, _| {
                let chosen = list.upgrade().and_then(|list| chosen(&list));
                // The click that chose it has done it already.
                if last.take() != chosen {
                    if let Some(index) = chosen {
                        pick(index);
                    }
                }
            });
    }

    /// Calls something for a double click and for the Enter key.
    pub fn on_enter(&self, enter: impl Fn(usize) + 'static) {
        let enter = Rc::new(enter);
        let (own, list) = (Rc::clone(&enter), self.view.downgrade());
        self.view
            .add_handler(InputElement::double_tapped_event(), move |_, _| {
                if let Some(index) = list.upgrade().and_then(|list| chosen(&list)) {
                    own(index);
                }
            });
        let list = self.view.downgrade();
        // Before the row has it, which would only choose itself again.
        self.view.add_handler_with(
            InputElement::key_down_event(),
            move |_, e: &KeyEventArgs| {
                let chosen = list.upgrade().and_then(|list| chosen(&list));
                if let (Key::Enter, Some(index)) = (e.key, chosen) {
                    e.set_handled(true);
                    enter(index);
                }
            },
            RoutingStrategies::TUNNEL,
            false,
        );
    }

    /// Shows other rows, which are made by their index.
    pub fn fill(
        &self,
        count: usize,
        chosen: Option<usize>,
        make: impl Fn(usize) -> Option<View> + 'static,
    ) {
        self.is_filling.set(true);
        let had_focus = self.view.is_keyboard_focus_within();
        let offset = scroller(&self.view).map(|scroll| scroll.offset());
        *self.make.borrow_mut() = Some(Rc::new(make));
        let indices = (0..count).map(|index| Rc::new(index) as BoxedValue);
        self.view
            .set_items_source(Some(ItemsSource::from_values(indices.collect::<Vec<_>>())));
        self.view
            .set_selected_index(chosen.map_or(-1, |index| index as i32));
        self.is_filling.set(false);
        if had_focus {
            // The row that had it is gone.
            let list = self.view.clone();
            later(move || focus_row(&list));
        }
        // The list stays where it was scrolled to.
        if let Some(offset) = offset.filter(|offset| offset.y > 0.0) {
            let list = self.view.clone();
            later(move || {
                if let Some(scroll) = scroller(&list) {
                    scroll.set_offset(offset);
                }
            });
        }
    }

    /// Marks the row that belongs to what is selected in the document.
    pub fn choose(&self, index: Option<usize>, show: bool) {
        let index = index.map_or(-1, |index| index as i32);
        if self.view.selected_index() == index {
            return;
        }
        self.is_filling.set(true);
        self.view.set_selected_index(index);
        self.is_filling.set(false);
        if show && index >= 0 {
            let list = self.view.clone();
            later(move || list.scroll_into_view(index));
        }
    }

    pub fn chosen(&self) -> Option<usize> {
        chosen(&self.view)
    }
}

/// Focuses the chosen row. The list itself cannot have the focus.
pub(super) fn focus_row(list: &ListBox) {
    list.update_layout();
    if let Some(row) = list.container_from_index(list.selected_index().max(0)) {
        row.focus();
    }
}

fn scroller(list: &ListBox) -> Option<Ref<ScrollViewer>> {
    list.scroll()?.downcast::<ScrollViewer>().ok()
}

fn chosen(list: &ListBox) -> Option<usize> {
    usize::try_from(list.selected_index()).ok()
}
