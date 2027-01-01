//! The text pane of SmartArt: the nodes of the selected graphic as the lines of an outline.

use super::form::label;
use super::{frame, Pane};
use crate::editor::PresentationEditor;
use crate::session::PresentationSession;
use ferroui_base::media::TextWrapping;
use ferroui_base::reactive::Subscription;
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::{Control, StackPanel};
use ferroui_controls_office::{DiagramOutline, DiagramSource};
use ferroui_openxml_diagram::{Diagram, OutlineEntry};
use std::cell::RefCell;
use std::rc::Rc;

/// The selected graphic of a session.
struct Selected(Rc<PresentationSession>);

impl DiagramSource for Selected {
    fn outline(&self) -> Option<Vec<OutlineEntry>> {
        self.0.read(|editor| editor.diagram_outline())
    }

    fn change(&self, is_typed: bool, change: &mut dyn FnMut(&mut Diagram) -> bool) -> bool {
        self.0.edit(|editor| match editor.diagram_id() {
            Some(id) if is_typed => editor.type_in_diagram(id, change),
            _ => editor.change_diagram("SmartArt Text", change),
        })
    }

    fn select(&self, node: &str) {
        self.0.edit(|editor| editor.select_diagram_node(node));
    }

    fn selected(&self) -> Option<String> {
        self.0.read(|editor| editor.diagram_node()).map(|node| node.to_string())
    }
}

pub(super) struct DiagramPane {
    control: Ref<Control>,
    outline: Ref<DiagramOutline>,
    hint: Ref<Control>,
    editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>>,
    changes: RefCell<Option<Subscription>>,
}

fn show(outline: &DiagramOutline, hint: &Control) {
    outline.update();
    hint.set_is_visible(outline.inputs().is_empty());
}

impl DiagramPane {
    pub fn create() -> Rc<dyn Pane> {
        let editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>> = Rc::default();
        let (outline, content) = (DiagramOutline::new(), StackPanel::new());
        let hint = label("Select a SmartArt graphic to write its text here.");
        hint.set_text_wrapping(TextWrapping::Wrap);
        hint.set_margin(Thickness::uniform(10.0));
        content.children().add(hint.clone());
        content.children().add(outline.clone());
        let control = frame("SmartArt Text", &editor, None, content.upcast()).upcast();
        Rc::new(Self { control, outline, hint: hint.upcast(), editor, changes: RefCell::default() })
    }
}

impl Pane for DiagramPane {
    fn control(&self) -> Ref<Control> {
        self.control.clone()
    }

    fn set_editor(&self, editor: Option<&PresentationEditor>) {
        *self.editor.borrow_mut() = editor.map(|editor| editor.to_ref().downgrade());
        let session = editor.and_then(|editor| editor.session());
        *self.changes.borrow_mut() = session.as_ref().map(|session| {
            let (outline, hint) = (self.outline.clone(), self.hint.clone());
            session.changed(move |_| show(&outline, &hint))
        });
        self.outline.set_source(session.map(|session| Rc::new(Selected(session)) as Rc<dyn DiagramSource>));
        self.outline.set_is_enabled(editor.is_some_and(|editor| !editor.is_read_only()));
        show(&self.outline, &self.hint);
    }
}
