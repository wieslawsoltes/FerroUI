//! The pane with the text of a SmartArt graphic: its nodes as the lines of an outline.

use super::pane::frame;
use crate::editor::SpreadsheetEditor;
use ferroui_base::media::TextWrapping;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::{Control, StackPanel};
use ferroui_controls_office::format::label;
use ferroui_controls_office::{DiagramOutline, DiagramSource};
use ferroui_openxml_diagram::{Diagram, OutlineEntry};
use std::rc::Rc;

/// The selected graphic of an editor.
struct Selected(WeakRef<SpreadsheetEditor>);

impl DiagramSource for Selected {
    fn outline(&self) -> Option<Vec<OutlineEntry>> {
        self.0.upgrade()?.grid().selected_diagram().map(|diagram| diagram.outline())
    }

    fn change(&self, is_typed: bool, change: &mut dyn FnMut(&mut Diagram) -> bool) -> bool {
        self.0.upgrade().is_some_and(|editor| editor.grid().change_diagram("SmartArt Text", is_typed, change))
    }

    fn select(&self, node: &str) {
        if let Some(editor) = self.0.upgrade() {
            editor.grid().select_diagram_node(Some(node));
        }
    }

    fn selected(&self) -> Option<String> {
        self.0.upgrade()?.grid().diagram_node().map(|node| node.to_string())
    }
}

pub(crate) struct DiagramPane {
    control: Ref<Control>,
    outline: Ref<DiagramOutline>,
    hint: Ref<Control>,
}

impl DiagramPane {
    pub fn new(editor: &SpreadsheetEditor) -> Self {
        let weak = editor.to_ref().downgrade();
        let (outline, content) = (DiagramOutline::new(), StackPanel::new());
        let hint = label("Select a SmartArt graphic to write its text here.");
        hint.set_text_wrapping(TextWrapping::Wrap);
        content.children().add(hint.clone());
        content.children().add(outline.clone());
        let close = |editor: &SpreadsheetEditor| editor.set_shows_diagram_pane(false);
        let control = frame("SmartArt Text", &weak, close, None, content.upcast());
        outline.set_source(Some(Rc::new(Selected(weak))));
        Self { control, outline, hint: hint.upcast() }
    }

    pub const fn control(&self) -> &Ref<Control> {
        &self.control
    }

    pub fn update(&self) {
        self.outline.update();
        self.hint.set_is_visible(self.outline.inputs().is_empty());
    }

    /// Puts the caret behind the text of the selected node, or of the first one.
    pub fn go_to_selected(&self, editor: &SpreadsheetEditor) -> bool {
        self.update();
        // The boxes of a pane that was just opened take the focus when they have a place.
        self.control.update_layout();
        let Some(diagram) = editor.grid().selected_diagram() else { return false };
        let (nodes, node) = (diagram.outline(), editor.grid().diagram_node());
        let line = nodes.iter().position(|entry| Some(&entry.id) == node.as_ref()).unwrap_or(0);
        let Some(entry) = nodes.get(line) else { return false };
        self.outline.go_to(line, entry.text.encode_utf16().count());
        true
    }
}
