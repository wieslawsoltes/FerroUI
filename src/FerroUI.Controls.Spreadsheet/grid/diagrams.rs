//! Selecting and moving the nodes of SmartArt: a click on the selected graphic selects one of them.

use super::charts::ShownFrame;
use super::overlay::{HANDLE, OUTLINE};
use super::pointer::{Drag, DRAG_DISTANCE};
use super::{GridRequest, SpreadsheetGrid};
use crate::charts::object_of;
use crate::util::dashed_pen;
use ferroui_base::input::StandardCursorType;
use ferroui_base::media::DrawingContext;
use ferroui_base::{Point, Vector};
use ferroui_openxml::SmallStr;
use ferroui_openxml_diagram::{Diagram, NodePlace};
use ferroui_spreadsheet_core::drawing::DrawingContent;
use ferroui_spreadsheet_core::Workbook;
use ferroui_spreadsheet_rendering::PaintedDiagram;
use ferroui_spreadsheet_xlsx::DrawingObject;
use std::rc::Rc;
use std::sync::Arc;

/// The selected SmartArt graphic as it is on the screen.
pub(crate) struct ShownDiagram {
    pub id: u32,
    pub painted: Rc<PaintedDiagram>,
    pub frame: ShownFrame,
}

/// A node that is moved.
#[derive(Clone, Debug)]
pub(super) struct NodeDrag {
    node: SmallStr,
    start: Point,
    now: Point,
    is_moved: bool,
}

impl NodeDrag {
    pub fn follow(&mut self, at: Point, is_straight: bool) {
        self.is_moved |= Point::distance(at, self.start) >= DRAG_DISTANCE;
        let moved = at - self.start;
        self.now = match is_straight {
            true if moved.x.abs() > moved.y.abs() => Point::new(at.x, self.start.y),
            true => Point::new(self.start.x, at.y),
            false => at,
        };
    }
}

impl SpreadsheetGrid {
    /// The selected drawing, when it is one SmartArt graphic.
    pub(crate) fn shown_diagram(&self) -> Option<ShownDiagram> {
        let [id] = self.selected_drawings()[..] else { return None };
        let painted = self.scene.borrow_mut().as_mut()?.painted(id)?.diagram.clone()?;
        let frame = ShownFrame { frame: self.frame_of(id)?, size: self.size_of(id)? };
        Some(ShownDiagram { id, painted, frame })
    }

    /// The diagram of the selected drawing, when it is one SmartArt graphic.
    pub(crate) fn selected_diagram(&self) -> Option<Rc<Diagram>> {
        let [id] = self.selected_drawings()[..] else { return None };
        let content = self.read(|_, sheet| {
            let drawing = sheet.drawings.iter().find(|drawing| drawing.id == id)?;
            object_of(drawing)?.has_diagram().then(|| drawing.content.clone())
        });
        let content = content.flatten()?;
        let DrawingContent::Other(object) = &content else { return None };
        if let Some((DrawingContent::Other(known), diagram)) = &*self.known_diagram.borrow() {
            if Arc::ptr_eq(known, object) {
                return Some(Rc::clone(diagram));
            }
        }
        let diagram = Rc::new(object.as_any().downcast_ref::<DrawingObject>()?.diagram()?);
        *self.known_diagram.borrow_mut() = Some((content.clone(), Rc::clone(&diagram)));
        Some(diagram)
    }

    /// The selected node of the selected SmartArt graphic; `None` while the graphic is selected as a
    /// whole.
    pub fn diagram_node(&self) -> Option<SmallStr> {
        let node = self.diagram_node.borrow().clone()?;
        self.selected_diagram()?.data.point(&node).is_some_and(|point| point.is_node()).then_some(node)
    }

    /// Selects a node of the selected SmartArt graphic, or the graphic as a whole.
    pub fn select_diagram_node(&self, node: Option<&str>) {
        if self.diagram_node.borrow().as_deref() == node {
            return;
        }
        *self.diagram_node.borrow_mut() = node.map(Into::into);
        self.update_overlay();
        self.raise_state();
    }

    /// What a press on the selected graphic does to its nodes. `false` for its ground, by which all
    /// of it is moved.
    pub(super) fn press_diagram(&self, at: Point, clicks: i32) -> bool {
        let Some(shown) = self.shown_diagram() else { return false };
        let node = shown.painted.hit(shown.frame.to_drawing(at)).cloned();
        self.select_diagram_node(node.as_deref());
        let Some(node) = node else { return false };
        if clicks == 2 {
            self.request(&GridRequest::OpenDrawing(shown.id));
        } else if clicks == 1 && !self.is_read_only.get() {
            self.start_drag(Drag::Node(NodeDrag { node, start: at, now: at, is_moved: false }));
        }
        true
    }

    /// What a press of the other button selects in the selected graphic.
    pub(super) fn press_diagram_right(&self, at: Point) {
        let Some(shown) = self.shown_diagram() else { return };
        self.select_diagram_node(shown.painted.hit(shown.frame.to_drawing(at)).map(|node| &**node));
    }

    pub(super) fn diagram_cursor(&self, at: Point) -> Option<StandardCursorType> {
        let shown = self.shown_diagram()?;
        let hit = shown.painted.hit(shown.frame.to_drawing(at))?;
        let is_selected = self.diagram_node().as_ref() == Some(hit);
        Some(if is_selected { StandardCursorType::SizeAll } else { StandardCursorType::Arrow })
    }

    pub(super) fn release_node(&self, drag: &NodeDrag) {
        let Some(shown) = self.shown_diagram().filter(|_| drag.is_moved) else { return };
        let by = shown.frame.to_drawing(drag.now) - shown.frame.to_drawing(drag.start);
        let moved = shown.painted.with_node_moved(&drag.node, (by.x, by.y));
        self.change_diagram("Move Shape", false, |diagram| {
            *diagram = moved;
            true
        });
    }

    /// Changes the selected SmartArt graphic as one step; `false` from `change` is for nothing done.
    /// Steps that are typed follow each other as one.
    pub(crate) fn change_diagram(&self, name: &'static str, is_typed: bool, change: impl FnOnce(&mut Diagram) -> bool) -> bool {
        let (Some(session), &[id]) = (self.session(), &self.selected_drawings()[..]) else { return false };
        if self.is_read_only.get() {
            return false;
        }
        let object = self.read(|_, sheet| sheet.drawings.iter().find(|drawing| drawing.id == id).and_then(object_of).cloned());
        let Some(object) = object.flatten() else { return false };
        let Some(mut diagram) = object.diagram() else { return false };
        if !change(&mut diagram) {
            return false;
        }
        let (sheet, content) = (session.active_sheet(), DrawingContent::Other(Arc::new(object.with_diagram(&diagram, None))));
        let edit = |workbook: &mut Workbook| workbook.change_drawings(sheet, &[id], |drawing| drawing.content = content.clone());
        match is_typed {
            true => session.edit_joined(name, &format!("diagram {id}"), edit).is_some(),
            false => session.edit(name, None, edit).is_some(),
        }
    }

    /// Adds a node beside the selected one and selects it.
    pub(crate) fn add_diagram_node(&self, place: NodePlace) -> bool {
        let (node, mut added) = (self.diagram_node(), None);
        let is_changed = self.change_diagram("Add Shape", false, |diagram| {
            added = diagram.add_node(node.as_deref(), place, "");
            added.is_some()
        });
        if is_changed {
            self.select_diagram_node(added.as_deref());
        }
        is_changed
    }

    /// Deletes the selected node. Says whether one was selected.
    pub(super) fn delete_diagram_node(&self) -> bool {
        let Some(node) = self.diagram_node() else { return false };
        if self.change_diagram("Delete", false, |diagram| diagram.delete_node(&node)) {
            self.select_diagram_node(None);
        }
        true
    }

    /// Selects the next node in the order of the outline, or the one before it.
    pub(super) fn step_diagram_node(&self, is_back: bool) -> bool {
        let Some(diagram) = self.selected_diagram() else { return false };
        let nodes = diagram.outline();
        if nodes.is_empty() {
            return true;
        }
        let now = self.diagram_node().and_then(|node| nodes.iter().position(|entry| entry.id == node));
        let next = match (now, is_back) {
            (None, false) => 0,
            (None, true) => nodes.len() - 1,
            (Some(at), false) => (at + 1) % nodes.len(),
            (Some(at), true) => (at + nodes.len() - 1) % nodes.len(),
        };
        self.select_diagram_node(Some(&nodes[next].id));
        true
    }

    /// Shows which node is selected, and where it is dragged to.
    pub(super) fn draw_diagram_node(&self, context: &mut DrawingContext, accent: u32) {
        let (Some(node), Some(shown)) = (self.diagram_node(), self.shown_diagram()) else { return };
        let Some(corners) = shown.painted.corners(&node) else { return };
        let corners = corners.map(|corner| shown.frame.to_grid(corner));
        let polygon = |context: &mut DrawingContext, dashes: &[f64], by: Vector| {
            let pen = dashed_pen(accent, 1.0, dashes);
            for (at, point) in corners.iter().enumerate() {
                context.draw_line(&pen, *point + by, corners[(at + 1) % corners.len()] + by);
            }
        };
        polygon(context, &[], Vector::new(0.0, 0.0));
        let (handle, edge) = (crate::util::brush(HANDLE), dashed_pen(OUTLINE, 1.0, &[]));
        for corner in corners {
            context.draw_ellipse_at(Some(&handle), Some(&edge), corner, 3.0, 3.0);
        }
        if let Drag::Node(drag) = &*self.drag.borrow() {
            if drag.is_moved {
                polygon(context, &[3.0, 2.0], (drag.now - drag.start).into());
            }
        }
    }
}
