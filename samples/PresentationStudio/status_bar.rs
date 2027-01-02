//! The bar at the bottom: where one is in the presentation, and how it is shown.

use ferroribbon::controls::{RibbonButton, RibbonStatusBar, RibbonToggleButton, RibbonZoomControl};
use ferroribbon_core::RibbonItemSize;
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{Control, TextBlock};
use ferroui_controls_office::icon_text;
use ferroui_controls_presentation::{EditorCommand, EditorStatus, PresentationEditor};
use ferroui_presentation::model::SheetRef;
use std::rc::Rc;

struct Inner {
    editor: Ref<PresentationEditor>,
    bar: Ref<RibbonStatusBar>,
    place: Ref<TextBlock>,
    section: Ref<TextBlock>,
    toggles: Vec<(EditorCommand, Ref<RibbonToggleButton>)>,
    buttons: Vec<(EditorCommand, Ref<RibbonButton>)>,
    zoom: Ref<RibbonZoomControl>,
}

#[derive(Clone)]
pub struct StatusBar(Rc<Inner>);

fn text() -> Ref<TextBlock> {
    let text = TextBlock::new();
    text.set_vertical_alignment(VerticalAlignment::Center);
    text.set_margin(Thickness::new(10.0, 0.0, 10.0, 0.0));
    text
}

fn toggle(editor: &Ref<PresentationEditor>, command: EditorCommand) -> (EditorCommand, Ref<RibbonToggleButton>) {
    let button = RibbonToggleButton::new();
    let label = command.label().trim_end_matches('…').to_owned();
    button.set_screen_tip(Some(Rc::new(label.clone())));
    button.set_label(Some(label));
    button.set_icon(command.icon().and_then(icon_text).map(|icon| Rc::new(icon) as _));
    button.set_size(RibbonItemSize::Small);
    let (weak, own) = (editor.downgrade(), button.downgrade());
    button.click(move |_, _| {
        let Some(editor) = weak.upgrade() else { return };
        editor.execute(command);
        // A click changes the button also when the command did nothing.
        if let (Some(button), Some(status)) = (own.upgrade(), editor.status()) {
            button.set_is_checked(Some(status.is_checked(command)));
        }
    });
    (command, button)
}

fn button(editor: &Ref<PresentationEditor>, command: EditorCommand) -> (EditorCommand, Ref<RibbonButton>) {
    let button = RibbonButton::new();
    let label = command.label().to_owned();
    button.set_screen_tip(Some(Rc::new(label.clone())));
    button.set_label(Some(label));
    button.set_icon(command.icon().and_then(icon_text).map(|icon| Rc::new(icon) as _));
    button.set_size(RibbonItemSize::Small);
    let weak = editor.downgrade();
    button.click(move |_, _| {
        if let Some(editor) = weak.upgrade() {
            editor.execute(command);
        }
    });
    (command, button)
}

impl StatusBar {
    pub fn new(editor: &Ref<PresentationEditor>) -> Self {
        use EditorCommand as C;
        let bar = RibbonStatusBar::new();
        let (place, section) = (text(), text());
        bar.items().add(Some(place.clone().upcast::<Control>()));
        bar.items().add(Some(section.clone().upcast()));
        let commands = [C::Notes, C::CommentsPane, C::NormalView, C::SorterView, C::MasterView];
        let toggles: Vec<_> = commands.into_iter().map(|command| toggle(editor, command)).collect();
        // The ways to look at the presentation are known by their icons.
        for (_, button) in &toggles[2..] {
            button.set_show_label(false);
        }
        for (_, button) in &toggles {
            bar.end_items().add(Some(button.clone().upcast()));
        }
        let buttons = vec![button(editor, C::ShowFromCurrent)];
        for (_, button) in &buttons {
            button.set_show_label(false);
            bar.end_items().add(Some(button.clone().upcast()));
        }
        let zoom = RibbonZoomControl::new();
        zoom.set_minimum(10.0);
        zoom.set_maximum(400.0);
        let weak = editor.downgrade();
        let set_zoom = move |percent: f64| {
            let Some(editor) = weak.upgrade() else { return };
            let now = editor.status().map_or(0.0, |status| status.zoom * 100.0);
            if (now - percent).abs() > 0.5 {
                editor.slide_editor().set_zoom_factor(percent / 100.0);
            }
        };
        zoom.value_changed(move |_, percent| set_zoom(percent));
        let weak = editor.downgrade();
        zoom.zoom_dialog_requested(move |_| {
            if let Some(editor) = weak.upgrade() {
                editor.execute(C::ZoomToFit);
            }
        });
        bar.end_items().add(Some(zoom.clone().upcast()));
        let this = Self(Rc::new(Inner { editor: editor.clone(), bar, place, section, toggles, buttons, zoom }));
        let weak = Rc::downgrade(&this.0);
        editor
            .status_changed(move || {
                if let Some(inner) = weak.upgrade() {
                    inner.refresh();
                }
            })
            .detach();
        this.0.refresh();
        this
    }

    pub fn control(&self) -> Ref<Control> {
        self.0.bar.clone().upcast()
    }

    pub fn place(&self) -> String {
        self.0.place.text().unwrap_or_default()
    }
}

/// Says which sheet is shown.
fn place_of(status: &EditorStatus) -> String {
    match (status.sheet, status.slide) {
        (SheetRef::Slide(_), Some(slide)) => {
            format!("Slide {} of {}", slide + 1, status.slide_count)
        }
        (SheetRef::Notes(_), Some(slide)) => format!("Notes {} of {}", slide + 1, status.slide_count),
        (SheetRef::NotesMaster, _) => "Notes Master".to_owned(),
        (SheetRef::HandoutMaster, _) => "Handout Master".to_owned(),
        _ if status.is_master() => "Slide Master".to_owned(),
        _ => match status.slide_count {
            0 => "No slides".to_owned(),
            count => format!("{count} slides"),
        },
    }
}

impl Inner {
    fn refresh(&self) {
        let Some(status) = self.editor.status() else { return };
        let place = place_of(&status);
        if self.place.text().as_deref() != Some(&place) {
            self.place.set_text(Some(&place));
        }
        let section = status.section.and_then(|section| {
            let session = self.editor.session()?;
            session.read(|editor| editor.document().sections().get(section).map(|section| section.name.clone()))
        });
        if self.section.text() != section {
            self.section.set_text(section.as_deref());
        }
        for (command, button) in &self.toggles {
            button.set_is_enabled(status.is_enabled(*command));
            button.set_is_checked(Some(status.is_checked(*command)));
        }
        for (command, button) in &self.buttons {
            button.set_is_enabled(status.is_enabled(*command));
        }
        let percent = (status.zoom * 100.0).round();
        if (self.zoom.value() - percent).abs() > 0.5 {
            self.zoom.set_numeric_value(percent);
        }
    }
}
