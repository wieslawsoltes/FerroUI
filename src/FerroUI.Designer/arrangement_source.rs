//! Source guards and local Canvas translations for an accepted arrangement draft.
use super::{geometry, rounding};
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
        let target = &targets[&item.node];
        let delta = rounding::translation(&target.layout, delta)?;
        let transform = measured.to_artboard;
        if !rounding::close(
            delta.x * transform.m11 + delta.y * transform.m21,
            item.delta.x,
        ) || !rounding::close(
            delta.x * transform.m12 + delta.y * transform.m22,
            item.delta.y,
        ) {
            return Err("The Canvas transform cannot represent this measured move".into());
        }
        if delta.x == 0.0 && delta.y == 0.0 {
            return Err("The Canvas transform cannot represent this measured move".into());
        }
        if delta.x != 0.0 {
            check_horizontal_anchors(target)?;
        }
        if delta.y != 0.0 {
            check_vertical_anchors(target)?;
        }
        edits.extend(
            plan_canvas_axis_translation(&context, item.node, delta)
                .map_err(|error| error.to_string())?,
        );
    }
    Ok(edits)
}

pub(super) fn check_horizontal_anchors(target: &LayoutTarget<'_>) -> Result<(), String> {
    check_anchors(
        target,
        [
            ("Canvas.Left", Canvas::left_property().as_property()),
            ("Canvas.Right", Canvas::right_property().as_property()),
        ],
    )
}

pub(super) fn check_vertical_anchors(target: &LayoutTarget<'_>) -> Result<(), String> {
    check_anchors(
        target,
        [
            ("Canvas.Top", Canvas::top_property().as_property()),
            ("Canvas.Bottom", Canvas::bottom_property().as_property()),
        ],
    )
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
