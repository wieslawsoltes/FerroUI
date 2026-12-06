//! Grid definitions and child cell edits share the native Studio transaction.
use super::{integer, node_id, number, schema as s, state, text};
use crate::{DesignerSession, LayoutHelperSnapshot, NodeId};
use ferroui_base::Point;
use ferroui_controls::Grid;
use ferroui_designer_tools::{
    Axis, GridLength, GridTrackChange, LayoutGuideGeometry, LayoutGuideRole, LayoutHandleAction,
    Point as LayoutPoint, grid_track_values,
};
use serde_json::{Value, json};

pub(super) fn handles(name: &str) -> bool {
    matches!(name, "designer_grid_tracks" | "designer_grid_track_edit")
}

pub(super) fn tools() -> Vec<Value> {
    let axes = json!({"enum":["rows","columns"]});
    let schema = json!({"panel":s::id(),"axis":axes,"index":{"type":"integer","minimum":0},"length":s::string()});
    vec![
        s::tool(
            "designer_grid_tracks",
            "Find the nearest authored Grid and inspect its row and column definitions, guides and resize handles in artboard coordinates.",
            s::object(json!({"node":s::id()}), &["node"]),
            false,
        ),
        s::actions(
            "designer_grid_track_edit",
            "Set a Grid track length, insert or remove a track by zero-based index, or resize a measured track with an artboard drag delta. A bound cell or span rejects structural edits.",
            vec![
                s::action(
                    "set",
                    schema.clone(),
                    &["panel", "axis", "index", "length"],
                    true,
                ),
                s::action(
                    "insert",
                    schema.clone(),
                    &["panel", "axis", "index", "length"],
                    true,
                ),
                s::action(
                    "remove",
                    json!({"panel":schema["panel"],"axis":schema["axis"],"index":schema["index"]}),
                    &["panel", "axis", "index"],
                    true,
                ),
                s::action(
                    "resize",
                    json!({"panel":schema["panel"],"axis":schema["axis"],"index":schema["index"],
                    "delta":s::object(json!({"x":s::number(),"y":s::number()}), &["x","y"])}),
                    &["panel", "axis", "index", "delta"],
                    true,
                ),
            ],
            true,
        ),
    ]
}

pub(super) fn call(
    session: &mut DesignerSession,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    if name == "designer_grid_tracks" {
        let panel = nearest_grid(session, node_id(args, "node")?);
        let mut model = json!({
            "panel":panel,
            "writable":session.can_manipulate(),
            "axes":panel.map(|panel| vec![
                axis_model(session, panel, Axis::Vertical, "rows"),
                axis_model(session, panel, Axis::Horizontal, "columns"),
            ]).unwrap_or_default(),
        });
        if let Some(geometry) = panel
            .and_then(|panel| session.layout_helper_snapshot(panel, None, &[]).ok())
            .and_then(|snapshot| track_geometry(&snapshot))
        {
            model["geometry"] = geometry;
        }
        return Ok(model);
    }
    let panel = node_id(args, "panel")?;
    let axis = match args["axis"].as_str() {
        Some("rows") => Axis::Vertical,
        Some("columns") => Axis::Horizontal,
        _ => return Err("Choose Grid rows or columns".into()),
    };
    let index = usize::try_from(integer(args, "index")?).map_err(|_| "Invalid Grid track index")?;
    let length = || GridLength::parse(&text(args, "length")?).map_err(|error| error.to_string());
    let change = match args["action"].as_str() {
        Some("set") => GridTrackChange::Set {
            index,
            length: length()?,
        },
        Some("insert") => GridTrackChange::Insert {
            index,
            length: length()?,
        },
        Some("remove") => GridTrackChange::Remove { index },
        Some("resize") => {
            let delta = &args["delta"];
            resize_track(
                session,
                panel,
                axis,
                index,
                Point::new(number(delta, "x")?, number(delta, "y")?),
            )?;
            return Ok(state(session));
        }
        _ => return Err("Unknown Grid track action".into()),
    };
    session.edit_grid_tracks(panel, axis, change)?;
    Ok(state(session))
}

fn track_geometry(snapshot: &LayoutHelperSnapshot) -> Option<Value> {
    let project = |point| snapshot.to_artboard.transform(point).ok();
    let mut lines = Vec::new();
    let mut labels = Vec::new();
    for guide in &snapshot.scene.primitives {
        if guide.role != LayoutGuideRole::Track {
            continue;
        }
        match &guide.geometry {
            LayoutGuideGeometry::Line { start, end } => {
                lines.push(json!({"start":project(*start)?,"end":project(*end)?}));
            }
            LayoutGuideGeometry::Label { position, text } => {
                labels.push(json!({"position":project(*position)?,"text":text}));
            }
            LayoutGuideGeometry::Rectangle { .. } => {}
        }
    }
    let mut handles = Vec::new();
    for (handle_index, handle) in snapshot.scene.handles.iter().enumerate() {
        let LayoutHandleAction::GridTrack { axis, index, .. } = &handle.action else {
            continue;
        };
        let unit = 1.0 / handle.direction;
        let delta = match handle.axis {
            Axis::Horizontal => LayoutPoint::new(unit, 0.0),
            Axis::Vertical => LayoutPoint::new(0.0, unit),
        };
        let vector = snapshot
            .handle_delta_to_artboard(handle_index, delta)
            .ok()?;
        handles.push(json!({
            "axis":match axis { Axis::Horizontal => "columns", Axis::Vertical => "rows" },
            "index":index,"label":handle.label,"position":project(handle.position)?,
            "vector":vector,"value":handle.value,"disabledReason":handle.disabled_reason,
        }));
    }
    Some(json!({"lines":lines,"labels":labels,"handles":handles}))
}

fn resize_track(
    session: &mut DesignerSession,
    panel: NodeId,
    axis: Axis,
    index: usize,
    delta: Point,
) -> Result<(), String> {
    if nearest_grid(session, panel) != Some(panel) {
        return Err("Select an authored Grid with a live preview".into());
    }
    let snapshot = session.layout_helper_snapshot(panel, None, &[])?;
    let handle = snapshot.scene.handles.iter().position(|handle| matches!(
        &handle.action,
        LayoutHandleAction::GridTrack { panel: owner, axis: track_axis, index: track_index, .. }
            if (*owner, *track_axis, *track_index) == (panel, axis, index)
    )).ok_or("The measured Grid track handle is no longer available")?;
    let preview = session.preview_layout_handle(&snapshot, handle, delta)?;
    session.commit_layout_preview(&preview)
}

fn nearest_grid(session: &DesignerSession, mut node: NodeId) -> Option<NodeId> {
    let ast = session.document().ast();
    loop {
        let authored = ast.node(node)?;
        if session
            .preview
            .visual(node)
            .and_then(|visual| visual.cast::<Grid>())
            .is_some()
        {
            return Some(node);
        }
        node = authored.parent?;
    }
}

fn axis_model(session: &DesignerSession, panel: NodeId, axis: Axis, name: &str) -> Value {
    match grid_track_values(session.document(), panel, axis) {
        Ok(values) => {
            let tracks = values
                .into_iter()
                .map(|length| {
                    json!({
                        "editable":GridLength::parse(&length).is_ok(),"length":length
                    })
                })
                .collect::<Vec<_>>();
            json!({"axis":name,"tracks":tracks})
        }
        Err(error) => json!({"axis":name,"error":error.to_string()}),
    }
}

#[cfg(test)]
#[path = "mcp_grid_tests.rs"]
mod tests;
