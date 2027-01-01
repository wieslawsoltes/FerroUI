//! The galleries that are in the ribbon itself.

use super::{boxed, handler, short};
use crate::{Choices, GalleryForm, Host};
use ferroribbon::controls::{
    RibbonButton, RibbonGallery, RibbonGalleryItem, RibbonGalleryItemEventArgs,
    RibbonObjectItemsExt, RibbonTab,
};
use ferroribbon_core::RibbonItemSize;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{DrawingContext, TextTrimming};
use ferroui_base::{BoxedValue, Ref, Thickness, WeakRef};
use ferroui_controls::templates::FuncDataTemplate;
use ferroui_controls::{Control, StackPanel, TextBlock};
use ferroui_controls_office::{icon_text, DrawTile, TileView};
use std::cell::RefCell;
use std::rc::Rc;

/// The width of the ribbon until it is laid out.
const WIDTH: f64 = 1_440.0;

/// What an item of a gallery stands for.
#[derive(Clone)]
struct Picked {
    index: usize,
    /// What is written under the picture.
    label: Option<String>,
    size: (f64, f64),
    draw: DrawTile,
}

/// The gallery compares what is selected with its items. Their pictures do not count.
impl PartialEq for Picked {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index
    }
}

impl GalleryForm {
    fn item_width(&self) -> f64 {
        let width = if self.has_labels {
            self.picture.0.max(62.0)
        } else {
            self.picture.0
        };
        width + 10.0
    }

    /// How many items there are in a line when the ribbon is so wide.
    fn columns_in(&self, width: f64) -> i32 {
        let (beside, share) = self.beside;
        let columns = ((width - beside) * share / self.item_width()).floor();
        (columns as i32).clamp(self.columns.0, self.columns.1)
    }
}

/// A gallery of the editor in a group of the ribbon.
pub(super) struct RibbonTiles<H: Host> {
    pub flyout: H::Flyout,
    form: GalleryForm,
    host: Rc<H>,
    tab: WeakRef<RibbonTab>,
    gallery: Ref<RibbonGallery>,
    choices: Rc<RefCell<Option<Box<dyn Choices>>>>,
    /// What the pictures that are shown depend on, and how many there are.
    key: RefCell<Option<(String, usize)>>,
}

impl<H: Host> RibbonTiles<H> {
    pub fn new(host: &Rc<H>, flyout: H::Flyout, tab: &Ref<RibbonTab>, id: String) -> Self {
        let gallery = RibbonGallery::new();
        let form = host.gallery_form(flyout);
        let about = host.about_flyout(flyout);
        gallery.set_id(Some(id));
        gallery.set_label(Some(short(&about.label)));
        gallery.set_icon(icon_text(about.icon).and_then(boxed));
        gallery.set_show_item_labels(form.has_labels);
        gallery.set_min_columns(form.columns.0);
        gallery.set_max_columns(form.columns_in(WIDTH));
        gallery.set_item_width(form.item_width());
        gallery.set_item_height(62.0);
        gallery.set_item_template(Some(FuncDataTemplate::for_type::<Picked>(
            |picked, _| {
                let draw = Rc::clone(&picked.draw);
                let view = TileView::of(draw, picked.size.0, picked.size.1);
                let Some(label) = &picked.label else {
                    return Some(view.upcast::<Control>());
                };
                let text = TextBlock::new();
                text.set_text(Some(label));
                text.set_font_size(11.0);
                text.set_horizontal_alignment(HorizontalAlignment::Center);
                text.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
                text.set_margin(Thickness::new(0.0, 3.0, 0.0, 0.0));
                let panel = StackPanel::new();
                panel.set_vertical_alignment(VerticalAlignment::Center);
                panel.children().add(view);
                panel.children().add(text);
                Some(panel.upcast())
            },
            false,
        )));
        let choices: Rc<RefCell<Option<Box<dyn Choices>>>> = Rc::default();
        let index_of = |arguments: &RibbonGalleryItemEventArgs| {
            let value = arguments.value()?;
            value.downcast_ref::<Picked>().map(|picked| picked.index)
        };
        let seen = Rc::clone(&choices);
        gallery.add_item_preview(handler(move |arguments: Rc<RibbonGalleryItemEventArgs>| {
            if let Some(choices) = &*seen.borrow() {
                choices.preview(index_of(&arguments));
            }
        }));
        let picked = Rc::clone(&choices);
        gallery.add_item_click(handler(move |arguments: Rc<RibbonGalleryItemEventArgs>| {
            // What is picked changes what there is to choose from.
            let choices = picked.borrow_mut().take();
            if let (Some(choices), Some(index)) = (choices, index_of(&arguments)) {
                choices.pick(index);
            }
        }));
        Self {
            flyout,
            form,
            host: Rc::clone(host),
            tab: tab.downgrade(),
            gallery,
            choices,
            key: RefCell::new(None),
        }
    }

    pub fn control(&self) -> Ref<Control> {
        self.gallery.clone().upcast()
    }

    /// Gives the gallery the room that the other groups of the tab leave.
    pub fn fit(&self, width: f64) {
        let columns = self.form.columns_in(width);
        if self.gallery.max_columns() != columns {
            self.gallery.set_max_columns(columns);
        }
    }

    /// Shows what there is to choose, when the gallery can be seen.
    pub fn refresh(&self, status: &H::Status, selected: Option<&Ref<RibbonTab>>) {
        let is_enabled = self.host.is_flyout_enabled(status, self.flyout);
        if self.gallery.is_enabled() != is_enabled {
            self.gallery.set_is_enabled(is_enabled);
        }
        let Some(tab) = self.tab.upgrade() else {
            return;
        };
        if !selected.is_some_and(|selected| selected.ptr_eq(&tab)) {
            return;
        }
        let Some(choices) = self.host.choices(self.flyout) else {
            return;
        };
        let key = (self.host.gallery_key(self.flyout), choices.count());
        if self.key.borrow().as_ref() != Some(&key) {
            *self.key.borrow_mut() = Some(key);
            self.fill(&*choices);
        }
        let now = self.gallery.selected_item();
        let now = now.and_then(|now| now.downcast_ref::<Picked>().map(|now| now.index));
        if now != choices.selected() {
            self.gallery
                .set_selected_item(choices.selected().map(|index| {
                    Rc::new(Picked {
                        index,
                        label: None,
                        size: (0.0, 0.0),
                        draw: Rc::new(|_: &mut DrawingContext, _| {}),
                    }) as BoxedValue
                }));
        }
        *self.choices.borrow_mut() = Some(choices);
    }

    fn fill(&self, choices: &dyn Choices) {
        let items = self.gallery.items();
        items.clear();
        let mut index = 0;
        for group in choices.groups() {
            for tile in group.tiles {
                let item = RibbonGalleryItem::new();
                let label = self.form.has_labels.then(|| tile.name.clone());
                item.set_label(Some(tile.name));
                item.set_category(Some(group.title.clone()).filter(|title| !title.is_empty()));
                item.set_item_value(Some(Rc::new(Picked {
                    index,
                    label,
                    size: self.form.picture,
                    draw: tile.draw,
                })));
                items.add_native(Some(Rc::new(item)));
                index += 1;
            }
        }
        let footer = self.gallery.footer_items();
        footer.clear();
        for (index, (text, icon, is_enabled)) in choices.rows().into_iter().enumerate() {
            let button = RibbonButton::new();
            button.set_label(Some(text));
            button.set_size(RibbonItemSize::Medium);
            button.set_icon(icon_text(icon).and_then(boxed));
            button.set_is_enabled(is_enabled);
            let (choices, gallery) = (Rc::clone(&self.choices), self.gallery.downgrade());
            button.click(move |_, _| {
                if let Some(gallery) = gallery.upgrade() {
                    gallery.close_drop_down();
                }
                let choices = choices.borrow_mut().take();
                if let Some(choices) = choices {
                    choices.pick_row(index);
                }
            });
            footer.add(Some(button.upcast()));
        }
    }
}
