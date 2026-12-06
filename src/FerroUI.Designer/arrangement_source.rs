//! Source guards and local Canvas translations for an accepted arrangement draft.
use super::geometry;
use crate::DesignerSession;
use crate::layout_property::LayoutTarget;
use crate::workspace_tools::measure;
use ferroui_base::FerroProperty;
use ferroui_controls::Canvas;
use ferroui_designer_core::{Edit, NodeId};
use ferroui_designer_tools::plan_canvas_axis_translation;
use std::collections::BTreeMap;

pub(super) fn source_plan(
    session: &DesignerSession,
    owner: NodeId,
    targets: &BTreeMap<NodeId, LayoutTarget<'_>>,
    draft: &geometry::Draft,
) -> Result<Vec<Edit>, String> {
    let measured = measure(session, owner, Some(draft.items[0].node))?;
    let context = measured.context(session.document());
    let mut edits = Vec::new();
    for item in &draft.items {
        if item.delta.x == 0.0 && item.delta.y == 0.0 {
            continue;
        }
        let delta = measured.delta(item.delta)?;
        if delta.x == 0.0 && delta.y == 0.0 {
            return Err("The Canvas transform cannot represent this measured move".into());
        }
        let target = &targets[&item.node];
        if delta.x != 0.0 {
            check_anchors(
                target,
                [
                    ("Canvas.Left", Canvas::left_property().as_property()),
                    ("Canvas.Right", Canvas::right_property().as_property()),
                ],
            )?;
        }
        if delta.y != 0.0 {
            check_anchors(
                target,
                [
                    ("Canvas.Top", Canvas::top_property().as_property()),
                    ("Canvas.Bottom", Canvas::bottom_property().as_property()),
                ],
            )?;
        }
        edits.extend(
            plan_canvas_axis_translation(&context, item.node, delta)
                .map_err(|error| error.to_string())?,
        );
    }
    Ok(edits)
}

fn check_anchors(
    target: &LayoutTarget<'_>,
    anchors: [(&str, &'static FerroProperty); 2],
) -> Result<(), String> {
    for (name, property) in anchors {
        target.check_property(property, name)?;
    }
    Ok(())
}
