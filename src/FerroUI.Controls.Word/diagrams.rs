//! The SmartArt graphic that is selected: its nodes, its looks, and their changes.

use crate::look::{drawing, object, Kept};
use crate::session::{SessionChange, WordSession};
use ferroui_controls_office::{diagram_nodes, DiagramSource};
use ferroui_openxml::units::EMU_PER_INCH;
use ferroui_openxml::SmallStr;
use ferroui_openxml_diagram::model::HierarchyBranch;
use ferroui_openxml_diagram::{
    ColorsKind, Diagram, LayoutKind, NodePlace, OutlineEntry, StyleKind,
};
use ferroui_word_layout::{read_diagram, write_diagram, DocumentDiagram};
use ferroui_word_model::edit::Editor;
use ferroui_word_model::{Object, Position};
use std::rc::Rc;
use std::sync::Arc;

/// The size of a new graphic.
const SIZE: (i64, i64) = (6 * EMU_PER_INCH, 7 * EMU_PER_INCH / 2);

/// What the selected graphic looks like.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DiagramLook {
    /// `None` for a layout that is not in the gallery. The same for the others.
    pub layout: Option<LayoutKind>,
    pub style: Option<StyleKind>,
    pub colors: Option<ColorsKind>,
    pub is_reversed: bool,
    pub can_be_reversed: bool,
    /// How the nodes under the selected one of an organization chart are placed.
    pub branch: Option<HierarchyBranch>,
    /// Whether the layout is an organization chart, which has assistants.
    pub is_organization_chart: bool,
    /// Whether a node is selected.
    pub has_node: bool,
}

/// The selected graphic.
fn selected_diagram(editor: &Editor) -> Option<(Position, Arc<Object>)> {
    object(editor).filter(|(_, object)| {
        drawing(object).is_some_and(|drawing| drawing.diagram_ids().is_some())
    })
}

/// What is in the selected graphic.
pub(crate) fn diagram(editor: &Editor) -> Option<Rc<Diagram>> {
    let (at, object) = selected_diagram(editor)?;
    let kept = Kept::of(editor).map(|kept| &kept.diagram);
    if let Some((of, diagram)) = kept
        .map(|kept| kept.borrow())
        .as_deref()
        .and_then(Option::as_ref)
    {
        if Arc::ptr_eq(of, &object) {
            return Some(Rc::clone(diagram));
        }
    }
    let diagram = Rc::new(read_diagram(&editor.document().diagram_at(&at)?)?);
    if let Some(kept) = kept {
        *kept.borrow_mut() = Some((object, Rc::clone(&diagram)));
    }
    Some(diagram)
}

/// The selected node of the selected graphic; `None` while that is selected as a whole.
pub(crate) fn node(editor: &Editor) -> Option<SmallStr> {
    let known = Kept::of(editor)?.node.borrow();
    let (at, node) = known.as_ref()?;
    let is_there = editor.selected_object().as_ref() == Some(at)
        && diagram(editor)?.data.point(node).is_some();
    is_there.then(|| node.clone())
}

/// Selects a node of the selected graphic, or the graphic as a whole. Returns whether another one
/// was selected.
fn set_node(editor: &mut Editor, node: Option<&str>) -> bool {
    let at = selected_diagram(editor).map(|(at, _)| at);
    let is_there = |node: &&str| diagram(editor).is_some_and(|all| all.data.point(node).is_some());
    let node = at.zip(node.filter(is_there).map(SmallStr::from));
    let Some(kept) = Kept::of(editor) else {
        return false;
    };
    let is_other = kept.node.replace(node.clone()) != node;
    if is_other {
        // What is typed in another node is a step of its own.
        editor.end_typing();
    }
    is_other
}

/// Changes the selected graphic. `false` where nothing was changed.
pub(crate) fn change_diagram(
    editor: &mut Editor,
    is_typed: bool,
    change: impl FnOnce(&mut Diagram) -> bool,
) -> bool {
    let (Some((at, _)), Some(known)) = (selected_diagram(editor), diagram(editor)) else {
        return false;
    };
    let Some(parts) = editor.document().diagram_at(&at) else {
        return false;
    };
    let mut diagram = Diagram::clone(&known);
    if !change(&mut diagram) {
        return false;
    }
    let parts = write_diagram(&diagram, None, parts.pictures);
    match is_typed {
        true => editor.type_in_diagram(&at, &parts),
        false => editor.set_diagram(&at, &parts),
    }
}

/// Changes the selected node with the graphic around it.
fn change_node(editor: &mut Editor, change: impl FnOnce(&mut Diagram, &str) -> bool) -> bool {
    let node = node(editor);
    node.is_some_and(|node| change_diagram(editor, false, |diagram| change(diagram, &node)))
}

/// Puts a graphic with empty nodes at the caret.
pub(crate) fn insert_diagram(editor: &mut Editor, kind: LayoutKind) -> bool {
    let nodes: Vec<(usize, &str)> = diagram_nodes(kind)
        .iter()
        .map(|level| (*level, ""))
        .collect();
    let diagram = Diagram::create(kind, &nodes);
    let parts = write_diagram(&diagram, None, Default::default());
    editor.insert_diagram(&parts, SIZE, "Diagram")
}

/// Adds a node beside the selected one, or at the end, and selects it.
pub(crate) fn add_node(editor: &mut Editor, place: NodePlace) -> bool {
    let near = node(editor);
    let mut added = None;
    change_diagram(editor, false, |diagram| {
        added = diagram.add_node(near.as_deref(), place, "");
        added.is_some()
    });
    set_node(editor, added.as_deref());
    added.is_some()
}

/// Deletes the selected node. What is under it moves up.
pub(crate) fn delete_node(editor: &mut Editor) -> bool {
    let node = node(editor);
    node.is_some_and(|node| {
        let all = diagram(editor).map(|diagram| diagram.outline());
        let all = all.unwrap_or_default();
        let index = all.iter().position(|entry| entry.id == node);
        let is_changed = change_diagram(editor, false, |diagram| diagram.delete_node(&node));
        if is_changed {
            // The one behind it is next, or the one before it.
            let index = index.unwrap_or(0);
            let next = all.get(index + 1).or(all.get(index.wrapping_sub(1)));
            set_node(editor, next.map(|entry| &*entry.id));
        }
        is_changed
    })
}

pub(crate) fn promote_node(editor: &mut Editor) -> bool {
    change_node(editor, |diagram, node| diagram.promote(node))
}

pub(crate) fn demote_node(editor: &mut Editor) -> bool {
    change_node(editor, |diagram, node| diagram.demote(node))
}

pub(crate) fn move_node(editor: &mut Editor, is_down: bool) -> bool {
    change_node(editor, |diagram, node| match is_down {
        true => diagram.move_down(node),
        false => diagram.move_up(node),
    })
}

pub(crate) fn set_branch(editor: &mut Editor, branch: HierarchyBranch) -> bool {
    change_node(editor, |diagram, node| {
        diagram.set_branch_layout(node, branch)
    })
}

pub(crate) fn reverse(editor: &mut Editor) -> bool {
    change_diagram(editor, false, |diagram| {
        let is_reversed = diagram.is_reversed();
        diagram.set_reversed(!is_reversed)
    })
}

/// Takes back what was changed of the shapes, and the looks of the layout come again.
pub(crate) fn reset(editor: &mut Editor) -> bool {
    change_diagram(editor, false, |diagram| {
        diagram.reset_shapes();
        true
    })
}

pub(crate) fn can_have_picture(editor: &Editor) -> bool {
    let node = node(editor).zip(diagram(editor));
    node.is_some_and(|(node, diagram)| diagram.can_have_picture(&node))
}

/// Puts a picture of the document into the selected node.
pub(crate) fn set_picture(editor: &mut Editor, picture: u32) -> bool {
    let Some((at, _)) = selected_diagram(editor).filter(|_| can_have_picture(editor)) else {
        return false;
    };
    let (Some(known), Some(node)) = (diagram(editor), node(editor)) else {
        return false;
    };
    let Some(mut parts) = editor.document().diagram_at(&at) else {
        return false;
    };
    let Some(relationship) = parts.add_resource(editor.document(), picture) else {
        return false;
    };
    let mut diagram = Diagram::clone(&known);
    diagram.set_picture(&node, Some(&relationship))
        && editor.set_diagram(&at, &write_diagram(&diagram, None, parts.pictures))
}

pub(crate) fn look(editor: &Editor) -> Option<DiagramLook> {
    let diagram = diagram(editor)?;
    let node = node(editor);
    let layout = LayoutKind::from_id(diagram.layout.id());
    Some(DiagramLook {
        layout,
        style: StyleKind::from_id(&diagram.style.description.id),
        colors: ColorsKind::from_id(&diagram.colors.description.id),
        is_reversed: diagram.is_reversed(),
        can_be_reversed: diagram.can_be_reversed(),
        branch: node.as_ref().and_then(|node| diagram.branch_layout(node)),
        is_organization_chart: layout == Some(LayoutKind::OrganizationChart),
        has_node: node.is_some(),
    })
}

impl WordSession {
    /// Whether a SmartArt graphic is selected.
    pub fn has_diagram(&self) -> bool {
        self.read(selected_diagram).is_some()
    }

    /// The selected SmartArt graphic as it is drawn.
    pub fn selected_diagram(&self) -> Option<Rc<DocumentDiagram>> {
        let (_, object) = self.read(selected_diagram)?;
        let known = self.drawn_diagram().borrow();
        if let Some((_, diagram)) = known.as_ref().filter(|(of, _)| Arc::ptr_eq(of, &object)) {
            return Some(diagram.clone());
        }
        drop(known);
        let drawing = drawing(&object)?;
        let diagram = self.layout(|layout, painter| painter.diagram(layout, drawing));
        let diagram = Rc::new(diagram?);
        *self.drawn_diagram().borrow_mut() = Some((object, diagram.clone()));
        Some(diagram)
    }

    /// What the selected SmartArt graphic looks like.
    pub fn diagram_look(&self) -> Option<DiagramLook> {
        self.read(look)
    }

    /// The identifier of the selected node of the selected graphic.
    pub fn diagram_node(&self) -> Option<SmallStr> {
        self.read(node)
    }

    /// The size of the text of the selected node, or of the first one, in half-points. `None`
    /// when no graphic is selected.
    pub(crate) fn diagram_text_size(&self) -> Option<i32> {
        let drawn = self.selected_diagram()?;
        let first = || drawn.diagram.outline().into_iter().next();
        let node = self
            .diagram_node()
            .or_else(|| first().map(|entry| entry.id))?;
        drawn.text_size(&node).map(|size| size / 50)
    }

    /// Selects a node of the selected graphic, or the graphic as a whole.
    pub fn select_diagram_node(&self, node: Option<&str>) {
        if self.ask(|editor| set_node(editor, node)) {
            self.raise(SessionChange {
                selection: true,
                ..SessionChange::default()
            });
        }
    }

    /// Changes the selected graphic as one step that can be undone.
    pub fn change_diagram(&self, change: impl FnOnce(&mut Diagram) -> bool) -> bool {
        self.edit(|editor| change_diagram(editor, false, change))
    }

    /// The place of the selected node in the outline of its graphic.
    pub(crate) fn diagram_node_index(&self) -> Option<usize> {
        let node = self.diagram_node()?;
        let all = self.read(diagram)?.outline();
        all.iter().position(|entry| entry.id == node)
    }

    /// Selects the next or the previous node. `false` when none is selected.
    pub(crate) fn step_diagram_node(&self, is_back: bool) -> bool {
        let (Some(index), Some(diagram)) = (self.diagram_node_index(), self.read(diagram)) else {
            return false;
        };
        let all = diagram.outline();
        let next = match is_back {
            true => index.checked_sub(1).unwrap_or(all.len() - 1),
            false => (index + 1) % all.len(),
        };
        self.select_diagram_node(Some(&all[next].id));
        true
    }
}

/// The selected graphic for its text pane.
pub(crate) struct SelectedDiagram(pub Rc<WordSession>);

impl DiagramSource for SelectedDiagram {
    fn outline(&self) -> Option<Vec<OutlineEntry>> {
        Some(self.0.read(diagram)?.outline())
    }

    fn change(&self, is_typed: bool, change: &mut dyn FnMut(&mut Diagram) -> bool) -> bool {
        self.0
            .edit(|editor| change_diagram(editor, is_typed, change))
    }

    fn select(&self, node: &str) {
        self.0.select_diagram_node(Some(node));
    }

    fn selected(&self) -> Option<String> {
        self.0.diagram_node().map(|node| node.to_string())
    }
}
