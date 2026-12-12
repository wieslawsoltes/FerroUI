//! Grid definitions and child cell edits share the native Studio transaction.
use super::{DesignerMcp, ensure_revision, integer, node_id, number, schema as s, state, text};
use crate::layout_source::plan_rust_layout_edit;
use crate::grid_tracks::{GRID_LENGTH_LABEL, GRID_REORDER_LABEL, grid_track_length_bound};
use crate::{DesignerSession, LayoutHelperSnapshot, NodeId};
use ferroui_base::Point;
use ferroui_controls::Grid;
use ferroui_designer_core::Edit;
use ferroui_designer_rsx::{RsxChildEdit, RsxProjection};
use ferroui_designer_tools::{
    Axis, GridLength, GridTrackChange, GridTrackLengthEdit, LayoutGuideGeometry, LayoutGuideRole,
    LayoutHandleAction, MAX_GRID_TRACK_LENGTH_EDITS, MAX_GRID_TRACK_MOVE_LENGTH, Point as LayoutPoint,
    grid_track_values,
};
use serde_json::{Value, json};
use ferroui_mcp::UiToolProvider;

pub const GRID_TRACK_EDIT: &str = "designer_grid_track_edit";

pub fn grid_track_source_action(action: Option<&str>) -> bool {
    matches!(action, Some("set" | "set_batch" | "reorder"))
}

pub(super) fn handles(name: &str) -> bool {
    matches!(name, "designer_grid_tracks" | GRID_TRACK_EDIT)
}

pub(super) fn tools() -> Vec<Value> {
    let axes = json!({"enum":["rows","columns"]});
    let schema = json!({"panel":s::id(),"axis":axes,"index":{"type":"integer","minimum":0},"length":s::string()});
    let mut tracks = s::array(s::object(json!({"axis":schema["axis"],"index":schema["index"],"length":schema["length"]}),
        &["axis", "index", "length"]), MAX_GRID_TRACK_LENGTH_EDITS);
    tracks["minItems"] = json!(1);
    vec![
        s::tool(
            "designer_grid_tracks",
            "Find the nearest authored Grid and inspect its row and column definitions, guides and resize handles in artboard coordinates.",
            s::object(json!({"node":s::id()}), &["node"]),
            false,
        ),
        s::actions(
            GRID_TRACK_EDIT,
            "Set Grid lengths, insert or remove a track, resize a measured track, or move consecutive tracks without splitting a child span. A bound cell or span rejects structural edits.",
            vec![
                s::action(
                    "set",
                    schema.clone(),
                    &["panel", "axis", "index", "length"],
                    true,
                ),
                s::action("set_batch", json!({"panel":schema["panel"],"tracks":tracks}), &["panel", "tracks"], true),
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
                s::action("reorder", json!({"panel":schema["panel"],"axis":schema["axis"],"start":schema["index"],
                    "count":{"type":"integer","minimum":1,"maximum":MAX_GRID_TRACK_MOVE_LENGTH},
                    "destination":{"type":"integer","minimum":0,"description":"Final zero-based first index after removing the selected tracks."}}),
                    &["panel", "axis", "start", "count", "destination"], true),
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
            "writable":panel.is_some_and(|panel| session.grid_track_owner(panel).is_ok()),
            "batchEditable":true,
            "reorderEditable":true,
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
    if grid_track_source_action(args["action"].as_str()) {
        let (label, edits) = plan_grid_track_source(session, args)?;
        session.apply_layout_source(label, edits)?;
        return Ok(state(session));
    }
    let panel = node_id(args, "panel")?;
    let (axis, index) = track_address(args)?;
    let change = match args["action"].as_str() {
        Some("insert") => GridTrackChange::Insert {
            index,
            length: track_length(args)?,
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

fn plan_grid_track_source(session: &DesignerSession, args: &Value) -> Result<(&'static str, Vec<Edit>), String> {
    ensure_revision(session, args)?;
    let panel = node_id(args, "panel")?;
    let (label, edits) = match args["action"].as_str() {
        Some("set") => {
            let (axis, index) = track_address(args)?;
            let edits = session.plan_grid_track_lengths(panel, &[GridTrackLengthEdit { axis, index, length: track_length(args)? }])?;
            (GRID_LENGTH_LABEL, edits)
        }
        Some("set_batch") => {
            let tracks = args["tracks"].as_array().ok_or("Select Grid tracks to edit")?;
            let tracks = tracks.iter().map(|track| {
                let (axis, index) = track_address(track)?;
                Ok(GridTrackLengthEdit { axis, index, length: track_length(track)? })
            }).collect::<Result<Vec<_>, String>>()?;
            (GRID_LENGTH_LABEL, session.plan_grid_track_lengths(panel, &tracks)?)
        }
        Some("reorder") => {
            let edits = session.plan_grid_track_edit(panel, track_axis(args)?, GridTrackChange::Reorder {
                start: track_index(args, "start")?, count: track_index(args, "count")?,
                destination: track_index(args, "destination")?,
            })?;
            (GRID_REORDER_LABEL, edits)
        }
        _ => return Err("Choose an exact length edit or Grid track reorder".into()),
    };
    Ok((label, edits))
}

impl DesignerMcp {
    /// Plan exact track edits for an editor that owns the XAML source and undo history.
    pub fn grid_track_source_plan(&self, args: &Value) -> Result<(&'static str, Vec<Edit>), String> {
        self.validate(GRID_TRACK_EDIT, args)?;
        let owner = self.session()?;
        let session = owner.try_borrow().map_err(|_| "Designer is already processing a transaction")?;
        plan_grid_track_source(&session, args)
    }

    /// Translate the checked track plan into a single editor-owned Rust transaction.
    pub fn grid_track_rust_plan(&self, args: &Value, projection: &RsxProjection<'_>) -> Result<Option<RsxChildEdit>, String> {
        self.validate(GRID_TRACK_EDIT, args)?;
        let owner = self.session()?;
        let session = owner.try_borrow().map_err(|_| "Designer is already processing a transaction")?;
        let (label, edits) = plan_grid_track_source(&session, args)?;
        Ok(plan_rust_layout_edit(session.document(), projection, label, edits)?.map(|(plan, _)| plan))
    }
}

fn track_address(args: &Value) -> Result<(Axis, usize), String> {
    Ok((track_axis(args)?, track_index(args, "index")?))
}

fn track_axis(args: &Value) -> Result<Axis, String> {
    match args["axis"].as_str() {
        Some("rows") => Ok(Axis::Vertical),
        Some("columns") => Ok(Axis::Horizontal),
        _ => Err("Choose Grid rows or columns".into()),
    }
}

fn track_index(args: &Value, key: &str) -> Result<usize, String> {
    usize::try_from(integer(args, key)?).map_err(|_| format!("Invalid Grid track {key}"))
}

fn track_length(args: &Value) -> Result<GridLength, String> {
    GridLength::parse(&text(args, "length")?).map_err(|error| error.to_string())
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
    let grid = session.grid_track_owner(panel)?;
    session.ensure_authored_grid_axis(panel, &grid, axis)?;
    if grid_track_length_bound(&grid, axis, index) {
        return Err("A selected Grid track length is bound; edit its source".into());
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
            let grid = session.preview.visual(panel).and_then(|visual| visual.cast::<Grid>());
            let authored = grid.as_ref().is_some_and(|grid| session.ensure_authored_grid_axis(panel, grid, axis).is_ok());
            let tracks = values
                .into_iter()
                .enumerate()
                .map(|(index, length)| {
                    let editable = authored && GridLength::parse(&length).is_ok()
                        && grid.as_ref().is_some_and(|grid| !grid_track_length_bound(grid, axis, index));
                    json!({
                        "editable":editable,"length":length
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
