//! The galleries that are in the ribbon itself.

use super::{boxed, handler, short};
use ferroribbon::controls::{
    RibbonButton, RibbonGallery, RibbonGalleryItem, RibbonGalleryItemEventArgs, RibbonObjectItemsExt, RibbonTab,
};
use ferroribbon_core::RibbonItemSize;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{DrawingContext, TextTrimming};
use ferroui_base::{BoxedValue, Ref, Thickness, WeakRef};
use ferroui_controls::templates::FuncDataTemplate;
use ferroui_controls::{Control, StackPanel, TextBlock};
use ferroui_controls_office::{icon_text, DrawTile, TileView};
use ferroui_controls_presentation::{EditorFlyout, EditorStatus, FlyoutChoices, PresentationEditor};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

/// The width of the ribbon until it is laid out.
const WIDTH: f64 = 1_440.0;

/// What an item of a gallery stands for.
#[derive(Clone)]
struct Picked {
    flyout: EditorFlyout,
    index: usize,
    /// What is written under the picture.
    label: Option<String>,
    size: (f64, f64),
    draw: DrawTile,
}

/// The gallery compares what is selected with its items. Their pictures do not count.
impl PartialEq for Picked {
    fn eq(&self, other: &Self) -> bool {
        (self.flyout, self.index) == (other.flyout, other.index)
    }
}

/// The form of a gallery in the ribbon.
struct Form {
    /// The size of a picture in it.
    picture: (f64, f64),
    /// How many lines are seen at once.
    lines: i32,
    has_labels: bool,
    columns: (i32, i32),
    /// How wide all the rest of the tab is, and how much of the other room the gallery gets.
    beside: (f64, f64),
}

impl Form {
    fn of(flyout: EditorFlyout) -> Self {
        use EditorFlyout as F;
        match flyout {
            F::Themes => {
                Self { picture: (92.0, 51.0), lines: 1, has_labels: false, columns: (3, 12), beside: (540.0, 1.0) }
            }
            F::Transitions => {
                Self { picture: (54.0, 31.0), lines: 1, has_labels: true, columns: (4, 16), beside: (590.0, 1.0) }
            }
            F::Animations => {
                Self { picture: (30.0, 30.0), lines: 1, has_labels: true, columns: (4, 14), beside: (800.0, 1.0) }
            }
            F::ShapeStyles => {
                Self { picture: (66.0, 44.0), lines: 1, has_labels: false, columns: (3, 7), beside: (970.0, 0.5) }
            }
            F::TextStyles => {
                Self { picture: (44.0, 44.0), lines: 1, has_labels: false, columns: (3, 10), beside: (970.0, 0.5) }
            }
            F::PictureStyles => {
                Self { picture: (70.0, 54.0), lines: 1, has_labels: false, columns: (3, 12), beside: (980.0, 1.0) }
            }
            F::TableStyles => {
                Self { picture: (68.0, 50.0), lines: 1, has_labels: false, columns: (3, 12), beside: (760.0, 1.0) }
            }
            F::ChartStyles => {
                Self { picture: (76.0, 54.0), lines: 1, has_labels: false, columns: (3, 12), beside: (560.0, 1.0) }
            }
            F::DiagramLayouts => {
                Self { picture: (70.0, 50.0), lines: 1, has_labels: false, columns: (3, 8), beside: (900.0, 0.5) }
            }
            F::DiagramStyles => {
                Self { picture: (70.0, 50.0), lines: 1, has_labels: false, columns: (3, 8), beside: (900.0, 0.5) }
            }
            F::EquationSymbols => {
                Self { picture: (22.0, 22.0), lines: 2, has_labels: false, columns: (4, 20), beside: (1_120.0, 1.0) }
            }
            _ => Self { picture: (60.0, 44.0), lines: 1, has_labels: false, columns: (3, 8), beside: (900.0, 1.0) },
        }
    }

    fn item_width(&self) -> f64 {
        let width = if self.has_labels { self.picture.0.max(62.0) } else { self.picture.0 };
        width + if self.lines > 1 { 6.0 } else { 10.0 }
    }

    /// How many items there are in a line when the ribbon is so wide.
    fn columns_in(&self, width: f64) -> i32 {
        let (beside, share) = self.beside;
        let columns = ((width - beside) * share / self.item_width()).floor();
        (columns as i32).clamp(self.columns.0, self.columns.1)
    }
}

/// What the pictures of a gallery depend on.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    theme: usize,
    /// The picture, the chart or the diagram that the tiles show.
    shown: Option<String>,
    count: usize,
}

/// A gallery of the editor in a group of the ribbon.
pub(super) struct RibbonTiles {
    flyout: EditorFlyout,
    editor: WeakRef<PresentationEditor>,
    tab: WeakRef<RibbonTab>,
    gallery: Ref<RibbonGallery>,
    choices: Rc<RefCell<Option<FlyoutChoices>>>,
    key: RefCell<Option<Key>>,
}

impl RibbonTiles {
    pub fn new(editor: &Ref<PresentationEditor>, flyout: EditorFlyout, tab: &Ref<RibbonTab>, id: String) -> Self {
        let gallery = RibbonGallery::new();
        let form = Form::of(flyout);
        gallery.set_id(Some(id));
        gallery.set_label(Some(short(flyout.label())));
        gallery.set_icon(icon_text(flyout.icon()).and_then(boxed));
        gallery.set_show_item_labels(form.has_labels);
        gallery.set_min_columns(form.columns.0);
        gallery.set_max_columns(form.columns_in(WIDTH));
        gallery.set_item_width(form.item_width());
        gallery.set_item_height(62.0);
        gallery.set_rows(form.lines);
        gallery.set_item_template(Some(FuncDataTemplate::for_type::<Picked>(
            |picked, _| {
                let draw = Rc::clone(&picked.draw);
                let view = TileView::of(draw, picked.size.0, picked.size.1);
                let Some(label) = &picked.label else { return Some(view.upcast::<Control>()) };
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
        let choices: Rc<RefCell<Option<FlyoutChoices>>> = Rc::default();
        let index_of = |arguments: &RibbonGalleryItemEventArgs| {
            arguments.value().and_then(|value| value.downcast_ref::<Picked>().map(|picked| picked.index))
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
        let (editor, tab) = (editor.downgrade(), tab.downgrade());
        Self { flyout, editor, tab, gallery, choices, key: RefCell::new(None) }
    }

    pub fn control(&self) -> Ref<Control> {
        self.gallery.clone().upcast()
    }

    /// Gives the gallery the room that the other groups of the tab leave.
    pub fn fit(&self, width: f64) {
        let columns = Form::of(self.flyout).columns_in(width);
        if self.gallery.max_columns() != columns {
            self.gallery.set_max_columns(columns);
        }
    }

    /// Shows what there is to choose, when the gallery can be seen.
    pub fn refresh(&self, status: &EditorStatus, selected: Option<&Ref<RibbonTab>>) {
        let is_enabled = status.is_flyout_enabled(self.flyout);
        if self.gallery.is_enabled() != is_enabled {
            self.gallery.set_is_enabled(is_enabled);
        }
        let Some(tab) = self.tab.upgrade() else { return };
        if !selected.is_some_and(|selected| selected.ptr_eq(&tab)) {
            return;
        }
        let Some(editor) = self.editor.upgrade() else { return };
        let Some(choices) = editor.flyout_choices(self.flyout) else { return };
        let Some(key) = self.key_of(&editor, &choices) else { return };
        if self.key.borrow().as_ref() != Some(&key) {
            *self.key.borrow_mut() = Some(key);
            self.fill(&choices);
        }
        let selected = choices.selected().map(|index| {
            let (flyout, draw) = (self.flyout, Rc::new(|_: &mut DrawingContext, _| {}));
            let same = Picked { flyout, index, label: None, size: (0.0, 0.0), draw };
            Rc::new(same) as BoxedValue
        });
        let now = self.gallery.selected_item().and_then(|now| now.downcast_ref::<Picked>().map(|now| now.index));
        if now != choices.selected() {
            self.gallery.set_selected_item(selected);
        }
        *self.choices.borrow_mut() = Some(choices);
    }

    fn key_of(&self, editor: &PresentationEditor, choices: &FlyoutChoices) -> Option<Key> {
        use EditorFlyout as F;
        editor.session()?.read(|editor| {
            let theme = Arc::as_ptr(&editor.laid().context.theme) as usize;
            let shown = match self.flyout {
                F::PictureStyles => {
                    let fill = editor.selected().iter().find_map(|laid| laid.shape.picture_fill().cloned());
                    fill.map(|fill| format!("{:?}{:?}", fill.blip.embed, fill.crop))
                }
                F::ChartStyles => {
                    let files = editor.selected_chart().and_then(|chart| editor.chart_files(editor.view(), chart));
                    files.map(|(chart, _)| format!("{:p}", chart.as_ptr()))
                }
                // The letters are too small to draw all tiles again while text is typed.
                F::DiagramStyles => editor.diagram_id().zip(editor.diagram_format()).map(|(id, format)| {
                    let nodes = editor.diagram_outline().unwrap_or_default();
                    let levels: Vec<usize> = nodes.iter().map(|node| node.level).collect();
                    format!("{id}{:?}{:?}{}{levels:?}", format.layout, format.colors, format.is_reversed)
                }),
                _ => None,
            };
            Some(Key { theme, shown, count: choices.count() })
        })
    }

    fn fill(&self, choices: &FlyoutChoices) {
        let form = Form::of(self.flyout);
        let items = self.gallery.items();
        items.clear();
        let mut index = 0;
        for group in choices.groups() {
            for tile in group.tiles {
                let item = RibbonGalleryItem::new();
                let label = form.has_labels.then(|| tile.name.clone());
                item.set_label(Some(tile.name));
                item.set_category(Some(group.title.clone()).filter(|title| !title.is_empty()));
                let picked = Picked { flyout: self.flyout, index, label, size: form.picture, draw: tile.draw };
                item.set_item_value(Some(Rc::new(picked)));
                items.add_native(Some(Rc::new(item)));
                index += 1;
            }
        }
        let footer = self.gallery.footer_items();
        footer.clear();
        for (index, row) in choices.rows().into_iter().enumerate() {
            let button = RibbonButton::new();
            button.set_label(Some(row.text));
            button.set_size(RibbonItemSize::Medium);
            button.set_icon(icon_text(row.icon).and_then(boxed));
            button.set_is_enabled(row.is_enabled);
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
