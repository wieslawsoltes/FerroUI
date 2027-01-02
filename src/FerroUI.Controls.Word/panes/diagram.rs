//! The text pane of SmartArt: the nodes of the selected graphic as the lines of an outline.

use super::Pane;
use crate::diagrams::SelectedDiagram;
use ferroui_controls::ScrollViewer;
use ferroui_controls_office::DiagramOutline;
use std::rc::Rc;

pub(super) fn fill(pane: &Rc<Pane>) {
    let (outline, scroll) = (DiagramOutline::new(), ScrollViewer::new());
    scroll.set_content(Some(Rc::new(outline.clone())));
    pane.fill(scroll.upcast());
    let is_read_only = pane
        .editor()
        .is_none_or(|editor| editor.canvas().is_read_only());
    outline.set_is_enabled(!is_read_only);
    outline.set_source(Some(Rc::new(SelectedDiagram(pane.form.session.clone()))));
    let weak = Rc::downgrade(pane);
    let show = move || {
        outline.update();
        let inputs = outline.inputs();
        if let Some(pane) = weak.upgrade() {
            pane.set_is_needed(!inputs.is_empty());
            // The line of the selected node, or the first one.
            let line = pane.form.session.diagram_node_index().unwrap_or(0);
            pane.set_focus(inputs.into_iter().nth(line).map(|input| input.upcast()));
        }
    };
    show();
    pane.on_update(move |_| show());
}
