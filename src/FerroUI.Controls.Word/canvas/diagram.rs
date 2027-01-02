//! The nodes of a selected SmartArt graphic: a click selects one, and text is typed into it.

use super::overlay::{circle, pen, polygon, words, HANDLE, OUTLINE, RADIUS};
use super::WordCanvas;
use crate::diagrams;
use ferroui_base::media::DrawingContext;
use ferroui_base::Point;
use ferroui_controls_office::change_node_text;
use ferroui_openxml::SmallStr;
use ferroui_openxml_diagram::NodePlace;
use ferroui_word_layout::{EmptyPlace, ObjectPlace};

/// The color of the words in the places without text where the shape has none for its text.
const HINT: u32 = 0xC0_80_80_80;

impl WordCanvas {
    /// The node of the selected graphic at a point; `None` for another object.
    fn node_hit(&self, object: &ObjectPlace, at: Point) -> Option<Option<SmallStr>> {
        let session = self.session()?;
        if session.read(|editor| editor.selected_object())? != object.position {
            return None;
        }
        let diagram = session.selected_diagram()?;
        let point = self.to_chart(object, at)?;
        Some(diagram.hit(point).cloned())
    }

    /// Selects the node at a point of the selected graphic. `false` beside the nodes, where all of
    /// it is moved, for another object, and when the click opens the text pane.
    pub(super) fn press_diagram(&self, object: &ObjectPlace, at: Point, clicks: i32) -> bool {
        let (Some(hit), Some(session)) = (self.node_hit(object, at), self.session()) else {
            return false;
        };
        session.select_diagram_node(hit.as_deref());
        hit.is_some() && clicks != 2
    }

    /// Whether a click selects a node there.
    pub(super) fn is_on_node(&self, object: &ObjectPlace, at: Point) -> bool {
        self.node_hit(object, at).flatten().is_some()
    }

    /// Changes the text of the selected node. `false` when none is selected.
    fn edit_node(&self, change: impl FnOnce(&str) -> String) -> bool {
        self.edit(|editor| {
            let (Some(node), Some(diagram)) = (diagrams::node(editor), diagrams::diagram(editor))
            else {
                return false;
            };
            let all = diagram.outline();
            let Some(entry) = all.into_iter().find(|entry| entry.id == node) else {
                return false;
            };
            let text = change(&entry.text);
            diagrams::change_diagram(editor, true, |diagram| {
                change_node_text(diagram, &node, &text)
            });
            true
        })
        .unwrap_or(false)
    }

    /// Writes at the end of the text of the selected node.
    pub(super) fn type_in_node(&self, text: &str) -> bool {
        self.edit_node(|known| format!("{known}{text}"))
    }

    /// Takes the last letter of the selected node away, or the node when it has no text or when
    /// the key deletes forward.
    pub(super) fn delete_in_node(&self, forward: bool) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let is_empty = session.read(|editor| {
            let node = diagrams::node(editor)?;
            let diagram = diagrams::diagram(editor)?;
            let text = diagram.text(&node);
            Some(text.is_none_or(|text| text.is_empty()))
        });
        match is_empty {
            None => false,
            Some(false) if !forward => self.edit_node(|known| {
                let mut text = known.to_owned();
                text.pop();
                text
            }),
            Some(_) => {
                session.edit(diagrams::delete_node);
                true
            }
        }
    }

    /// Adds a node after the selected one.
    pub(super) fn split_node(&self) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        session.diagram_node().is_some()
            && session.edit(|editor| diagrams::add_node(editor, NodePlace::After))
    }

    /// Shows the selected node, and where texts are missing.
    pub(super) fn draw_node(&self, context: &mut DrawingContext, object: &ObjectPlace) {
        let Some(session) = self.session() else {
            return;
        };
        let Some(diagram) = session.selected_diagram() else {
            return;
        };
        let zoom = self.zoom();
        for EmptyPlace {
            middle,
            size,
            color,
        } in diagram.empty_places()
        {
            let height = (size.height * 0.4).min(size.width * 0.25).min(28.0) * zoom;
            if height < 4.0 {
                continue;
            }
            let color = color.map_or(HINT, |color| {
                let color = color.to_color();
                u32::from_be_bytes([0xC0, color.r, color.g, color.b])
            });
            let text = words("[Text]", height, color);
            let middle = self.point_of_chart(object, middle);
            let corner = Point::new(
                middle.x - text.width() / 2.0,
                middle.y - text.height() / 2.0,
            );
            context.draw_text(&text, corner);
        }
        let Some(node) = session.diagram_node() else {
            return;
        };
        let outline = pen(OUTLINE, 1.0);
        for corners in diagram.outlines(&node) {
            let corners = corners.map(|corner| self.point_of_chart(object, corner));
            polygon(context, &outline, &corners, true);
            for corner in corners {
                circle(context, HANDLE, OUTLINE, corner, RADIUS - 1.5);
            }
        }
    }
}
