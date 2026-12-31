//! Exercises the WinUI Repeater port using compiled XAML and the native
//! collection, layout, scrolling, template, and control implementations.

use crate::markup::{content_page_class, xaml_class};
use ferroui_base::collections::FerroList;
use ferroui_base::metadata::from_markup_value;
use ferroui_base::{ferro_class_info, instantiate, Ref, WeakRef};
use ferroui_controls::{Button, ContentPage, ItemsSource, TextBlock};
use ferroui_controls_repeater::{ItemsRepeater, Layout, LinedFlowLayout};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const DEFAULT_CARD_MIN_WIDTH: f64 = 128.0;
const INSERTED_CARD_MIN_WIDTH: f64 = 192.0;
const CARD_LINE_HEIGHT: f64 = 64.0;

#[repr(C)]
pub struct ItemsRepeaterPage {
    base: ContentPage,
    items: Rc<FerroList<String>>,
    lined_minimums: RefCell<Vec<f64>>,
    lined_ratios: RefCell<Vec<f64>>,
    repeater: RefCell<Option<WeakRef<ItemsRepeater>>>,
    status_text: RefCell<Option<WeakRef<TextBlock>>>,
    last_status: Cell<Option<(usize, usize, usize, usize)>>,
    next_item: Cell<usize>,
    prepared_count: Cell<usize>,
    cleared_count: Cell<usize>,
}

content_page_class!(ItemsRepeaterPage);
ferro_class_info!(ItemsRepeaterPage {
    new: ItemsRepeaterPage::new
});
xaml_class!(ItemsRepeaterPage, "/Pages/ItemsRepeaterPage.xaml");

impl ItemsRepeaterPage {
    pub fn construct() -> Self {
        Self {
            base: ContentPage::construct(),
            items: Rc::new(FerroList::new()),
            lined_minimums: RefCell::new(Vec::new()),
            lined_ratios: RefCell::new(Vec::new()),
            repeater: RefCell::new(None),
            status_text: RefCell::new(None),
            last_status: Cell::new(None),
            next_item: Cell::new(10_000),
            prepared_count: Cell::new(0),
            cleared_count: Cell::new(0),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();
        this.reset_items();
        let repeater = this.get_control::<ItemsRepeater>("Repeater");
        let status_text = this.get_control::<TextBlock>("RealizationStatus");
        *this.repeater.borrow_mut() = Some(repeater.downgrade());
        *this.status_text.borrow_mut() = Some(status_text.downgrade());
        repeater.set_items_source(Some(ItemsSource::from(this.items.clone())));

        for name in [
            "StackLayoutButton",
            "UniformGridLayoutButton",
            "FlowLayoutButton",
            "LinedFlowLayoutButton",
        ] {
            let button = this.get_control::<Button>(name);
            let layout =
                from_markup_value::<Ref<Layout>>(&button.tag()).expect("the layout of the button");
            if let Some(lined) = layout.cast::<LinedFlowLayout>() {
                let owner = this.downgrade();
                lined.items_info_requested(move |args| {
                    if let Some(owner) = owner.upgrade() {
                        // These text cards have known minimum widths and a fixed 64-DIP height.
                        // Supplying the complete source lets the metadata path wrap at those
                        // minimums. The estimated regular path intentionally retains WinUI's
                        // overflowing rows when a hard MinWidth prevents its items from shrinking.
                        let minimums = owner.lined_minimums.borrow();
                        let ratios = owner.lined_ratios.borrow();
                        args.set_items_range_start_index(0)
                            .expect("the source starts at zero");
                        args.set_desired_aspect_ratios(&ratios)
                            .expect("the complete source covers the requested range");
                        args.set_min_widths(&minimums)
                            .expect("each aspect ratio has a matching minimum width");
                    }
                });
            }
            let owner = this.downgrade();
            button.click(move |_, _| {
                if let Some(owner) = owner.upgrade() {
                    if let Some(repeater) = owner.repeater() {
                        repeater.set_layout(Some(layout.clone()));
                    }
                }
            });
        }
        let owner = this.downgrade();
        this.get_control::<Button>("InsertItemButton")
            .click(move |_, _| {
                if let Some(owner) = owner.upgrade() {
                    let index = owner.next_item.get();
                    owner.next_item.set(index + 1);
                    owner
                        .lined_minimums
                        .borrow_mut()
                        .insert(0, INSERTED_CARD_MIN_WIDTH);
                    owner
                        .lined_ratios
                        .borrow_mut()
                        .insert(0, INSERTED_CARD_MIN_WIDTH / CARD_LINE_HEIGHT);
                    owner.items.insert(0, format!("Inserted item {index:05}"));
                    owner.refresh_status();
                }
            });
        let owner = this.downgrade();
        this.get_control::<Button>("RemoveItemButton")
            .click(move |_, _| {
                if let Some(owner) = owner.upgrade() {
                    if owner.items.count() != 0 {
                        owner.lined_minimums.borrow_mut().remove(0);
                        owner.lined_ratios.borrow_mut().remove(0);
                        owner.items.remove_at(0);
                    }
                    owner.refresh_status();
                }
            });
        let owner = this.downgrade();
        this.get_control::<Button>("MoveItemButton")
            .click(move |_, _| {
                if let Some(owner) = owner.upgrade() {
                    let count = owner.items.count();
                    if count > 1 {
                        {
                            let mut minimums = owner.lined_minimums.borrow_mut();
                            let first = minimums.remove(0);
                            minimums.push(first);
                        }
                        {
                            let mut ratios = owner.lined_ratios.borrow_mut();
                            let first = ratios.remove(0);
                            ratios.push(first);
                        }
                        owner.items.move_item(0, count - 1);
                    }
                }
            });
        let owner = this.downgrade();
        this.get_control::<Button>("ResetItemsButton")
            .click(move |_, _| {
                if let Some(owner) = owner.upgrade() {
                    owner.reset_items();
                    owner.refresh_status();
                }
            });
        let owner = this.downgrade();
        repeater.element_prepared(move |_| {
            if let Some(owner) = owner.upgrade() {
                owner.prepared_count.set(owner.prepared_count.get() + 1);
            }
        });
        let owner = this.downgrade();
        repeater.element_clearing(move |_| {
            if let Some(owner) = owner.upgrade() {
                owner.cleared_count.set(owner.cleared_count.get() + 1);
            }
        });
        let owner = this.downgrade();
        repeater.layout_updated(move || {
            if let Some(owner) = owner.upgrade() {
                owner.refresh_status();
            }
        }).detach();
        this.refresh_status();
        this
    }

    fn repeater(&self) -> Option<Ref<ItemsRepeater>> {
        self.repeater.borrow().as_ref().and_then(WeakRef::upgrade)
    }

    fn status_text(&self) -> Option<Ref<TextBlock>> {
        self.status_text
            .borrow()
            .as_ref()
            .and_then(WeakRef::upgrade)
    }

    fn reset_items(&self) {
        self.items.clear();
        self.items
            .add_range((0..10_000).map(|index| format!("Item {index:05}")));
        let mut minimums = self.lined_minimums.borrow_mut();
        minimums.clear();
        minimums.resize(10_000, DEFAULT_CARD_MIN_WIDTH);
        let mut ratios = self.lined_ratios.borrow_mut();
        ratios.clear();
        ratios.resize(10_000, DEFAULT_CARD_MIN_WIDTH / CARD_LINE_HEIGHT);
        self.next_item.set(10_000);
    }

    fn refresh_status(&self) {
        if self.repeater().is_none() {
            return;
        }
        let prepared = self.prepared_count.get();
        let cleared = self.cleared_count.get();
        let snapshot = (
            self.items.count(),
            prepared.saturating_sub(cleared),
            prepared,
            cleared,
        );
        if self.last_status.get() == Some(snapshot) {
            return;
        }
        self.last_status.set(Some(snapshot));
        if let Some(status_text) = self.status_text() {
            let status = format!(
                "{} items · {} realized · {} prepared · {} cleared",
                snapshot.0, snapshot.1, snapshot.2, snapshot.3,
            );
            status_text.set_text(Some(&status));
        }
    }
}
