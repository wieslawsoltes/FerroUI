//! The pane with the slides of another presentation, to take some of them.

use super::form::{button, label, Form};
use super::rows::Rows;
use super::Pane;
use crate::editor::PresentationEditor;
use crate::flyouts::slide_tile;
use ferroui_base::input::InputElement;
use ferroui_base::layout::{HorizontalAlignment, Orientation};
use ferroui_base::media::{TextTrimming, TextWrapping};
use ferroui_base::reactive::Subscription;
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::{CheckBox, Control, SelectionMode, StackPanel, WrapPanel};
use ferroui_controls_office::{DrawTile, TileView};
use ferroui_presentation::model::{PasteLook, SheetRef};
use std::cell::RefCell;
use std::rc::Rc;

/// The size of the picture of a slide.
const SLIDE: (f64, f64) = (200.0, 120.0);

struct Row {
    number: usize,
    title: String,
    draw: DrawTile,
}

impl PartialEq for Row {
    /// Two rows with the same picture are of the same slide.
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.draw, &other.draw)
    }
}

type Owner = Rc<RefCell<Option<WeakRef<PresentationEditor>>>>;

pub(super) struct ReusePane {
    form: Form,
    control: Ref<Control>,
    editor: Owner,
    update: Rc<dyn Fn()>,
    changes: RefCell<Option<Subscription>>,
}

impl Pane for ReusePane {
    fn control(&self) -> Ref<Control> {
        self.control.clone()
    }

    fn set_editor(&self, editor: Option<&PresentationEditor>) {
        *self.editor.borrow_mut() = editor.map(|editor| editor.to_ref().downgrade());
        *self.changes.borrow_mut() = editor.map(|editor| {
            let update = Rc::clone(&self.update);
            editor.source_changed(move || update())
        });
        let session = editor.and_then(|editor| editor.session());
        self.form.set_session(session.as_ref());
        (self.update)();
    }
}

fn make_row(row: &Row, insert: &Rc<dyn Fn(usize)>) -> Ref<Control> {
    let panel = StackPanel::new();
    panel.set_margin(Thickness::new(0.0, 2.0, 0.0, 2.0));
    panel.children().add(TileView::of(Rc::clone(&row.draw), SLIDE.0, SLIDE.1));
    let name = match &*row.title {
        "" => format!("{}", row.number + 1),
        title => format!("{}  {title}", row.number + 1),
    };
    let text = label(&name);
    text.set_max_width(SLIDE.0);
    text.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    text.set_horizontal_alignment(HorizontalAlignment::Center);
    panel.children().add(text);
    ferroui_controls::automation::AutomationProperties::set_name(&panel, Some(&name));
    let (insert, number) = (Rc::clone(insert), row.number);
    panel.add_handler(InputElement::double_tapped_event(), move |_, e| {
        e.set_handled(true);
        insert(number);
    });
    panel.upcast()
}

impl ReusePane {
    pub fn create() -> Rc<dyn Pane> {
        let form = Form::new();
        let editor: Owner = Rc::default();
        // Does something with the editor the pane belongs to.
        let with = {
            let editor = Rc::clone(&editor);
            move |run: &dyn Fn(&PresentationEditor)| {
                let editor = editor.borrow().as_ref().and_then(WeakRef::upgrade);
                if let Some(editor) = editor {
                    run(&editor);
                }
            }
        };
        let keeps_look = CheckBox::new();
        keeps_look.set_content(Some(Rc::new("Keep source formatting".to_owned())));
        let look = {
            let keeps_look = keeps_look.downgrade();
            move || match keeps_look.upgrade().and_then(|check| check.is_checked()) {
                Some(true) => PasteLook::Source,
                _ => PasteLook::Destination,
            }
        };
        let insert: Rc<dyn Fn(usize)> = {
            let (with, look) = (with.clone(), look.clone());
            Rc::new(move |slide| {
                with(&|editor| {
                    editor.insert_source_slides(Some(&[slide]), look());
                })
            })
        };
        let rows = Rows::new(move |row: &Row| make_row(row, &insert), |_| {});
        rows.list.set_selection_mode(SelectionMode::MULTIPLE);

        let browse = {
            let with = with.clone();
            button("Browse…", move || {
                with(&|editor| {
                    editor.browse_for_slides();
                })
            })
        };
        let insert_selected = {
            let (with, look, list) = (with.clone(), look.clone(), rows.list.downgrade());
            button("Insert", move || {
                let Some(list) = list.upgrade() else { return };
                let chosen = list.selection().selected_indexes();
                let mut chosen: Vec<usize> = chosen.iter().filter_map(|index| index.try_into().ok()).collect();
                chosen.sort_unstable();
                with(&|editor| {
                    editor.insert_source_slides(Some(&chosen), look());
                })
            })
        };
        let insert_all = {
            let with = with.clone();
            button("Insert All", move || {
                with(&|editor| {
                    editor.insert_source_slides(None, look());
                })
            })
        };
        let design = {
            let with = with.clone();
            button("Use Design", move || {
                with(&|editor| {
                    editor.apply_source_design();
                })
            })
        };
        let tip = "Gives this presentation the design of the other one";
        ferroui_controls::ToolTip::set_tip(&design, Some(Rc::new(tip.to_owned())));
        insert_selected.set_is_enabled(false);
        let weak = insert_selected.downgrade();
        rows.list.selection_changed(move |sender, _| {
            let list = sender.downcast_ref::<ferroui_controls::ListBox>();
            if let (Some(button), Some(list)) = (weak.upgrade(), list) {
                button.set_is_enabled(list.selection().count() > 0);
            }
        });

        let name = label("");
        name.set_text_wrapping(TextWrapping::Wrap);
        let actions = WrapPanel::new();
        actions.set_item_spacing(6.0);
        actions.set_line_spacing(6.0);
        for button in [insert_selected, insert_all, design] {
            actions.children().add(button);
        }
        let top = StackPanel::new();
        top.set_orientation(Orientation::Vertical);
        top.set_spacing(8.0);
        browse.set_horizontal_alignment(HorizontalAlignment::Left);
        top.children().add(browse);
        top.children().add(name.clone());
        top.children().add(actions.clone());
        top.children().add(keeps_look.clone());
        form.add(rows.list.clone());

        let update: Rc<dyn Fn()> = {
            let (owner, shown) = (Rc::clone(&editor), RefCell::new(None));
            Rc::new(move || {
                let Some(editor) = owner.borrow().as_ref().and_then(WeakRef::upgrade) else { return };
                let source = editor.slide_source();
                let has_slides = source.is_some();
                name.set_text(Some(match &source {
                    Some(source) => &source.name,
                    None => "Choose a presentation to take slides from.",
                }));
                actions.set_is_visible(has_slides);
                keeps_look.set_is_visible(has_slides);
                rows.list.set_is_visible(has_slides);
                let is_same = |old: &Option<Rc<_>>| match (old, &source) {
                    (Some(old), Some(new)) => Rc::ptr_eq(old, new),
                    (None, None) => true,
                    _ => false,
                };
                if is_same(&shown.borrow()) {
                    return;
                }
                let renderer = editor.session().map(|session| session.renderer());
                let make = |(source, renderer): (_, Rc<_>)| {
                    let source: &Rc<crate::editor::SlideSource> = source;
                    let row = |number| {
                        let (own, slide) = (Rc::clone(source), source.document.slide(number));
                        let title = slide.title().unwrap_or_default();
                        let make = move || Some((own.document.clone(), SheetRef::Slide(number)));
                        Row { number, title, draw: slide_tile(&renderer, "", make).draw }
                    };
                    (0..source.document.slide_count()).map(row).collect::<Vec<_>>()
                };
                rows.set(source.as_ref().zip(renderer).map(make).unwrap_or_default(), &[]);
                *shown.borrow_mut() = source;
            })
        };
        let control = super::frame("Reuse Slides", &editor, Some(top.upcast()), form.panel().clone().upcast()).upcast();
        Rc::new(Self { form, control, editor, update, changes: RefCell::default() })
    }
}
