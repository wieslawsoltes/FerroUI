use super::{DesignerMcp, ensure_revision, node_id, schema as s, state};
use crate::DesignerSession;
use crate::grid_cell::{CellRange, GridCell, plan_rust_cell};
use ferroui_designer_core::Edit;
use ferroui_designer_rsx::{RsxChildEdit, RsxProjection};
use ferroui_mcp::UiToolProvider;
use serde_json::{Value, json};

pub const GRID_CELL: &str = "designer_grid_cell";
pub const GRID_CELL_EDIT: &str = "designer_grid_cell_edit";
const LABEL: &str = "Set Grid cell range";

pub(super) fn handles(name: &str) -> bool {
    matches!(name, GRID_CELL | GRID_CELL_EDIT)
}

pub(super) fn tools() -> [Value; 2] {
    let index = json!({"type":"integer","minimum":0,"maximum":i32::MAX});
    let span = json!({"type":"integer","minimum":1,"maximum":i32::MAX});
    [
        s::tool(
            GRID_CELL,
            "Inspect the effective cell and measured row and column boundaries of a direct authored Grid child, including its occupied range in artboard coordinates.",
            s::object(json!({"node":s::id()}), &["node"]),
            false,
        ),
        s::tool(
            GRID_CELL_EDIT,
            "Set a direct authored Grid child's zero-based row and column and positive spans in one source transaction. Bound, computed, generated and out-of-range placements are rejected.",
            s::object(
                json!({"panel":s::id(),"node":s::id(),"row":index,"column":index,
                "rowSpan":span,"columnSpan":span,"expected_revision":s::revision()}),
                &[
                    "panel",
                    "node",
                    "row",
                    "column",
                    "rowSpan",
                    "columnSpan",
                    "expected_revision",
                ],
            ),
            true,
        ),
    ]
}

pub(super) fn call(
    session: &mut DesignerSession,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    let projection = session
        .rust
        .as_ref()
        .map(|rust| rust.projection())
        .transpose()?;
    if name == GRID_CELL {
        return report(session, args, projection.as_ref());
    }
    let edits = planned_edits(session, args, projection.as_ref())?;
    if edits.is_empty() {
        return Ok(state(session));
    }
    if let Some(projection) = projection {
        if let Some((plan, draft)) = plan_rust_cell(session.document(), &projection, edits)? {
            let change = session
                .commit_rust_child_edit(LABEL, plan, &draft)
                .map_err(|error| error.to_string())?;
            if !change.is_empty() {
                session.changed(true);
            }
        }
    } else {
        session
            .apply(LABEL, edits)
            .map_err(|error| error.to_string())?;
    }
    Ok(state(session))
}

fn report(
    session: &DesignerSession,
    args: &Value,
    projection: Option<&RsxProjection<'_>>,
) -> Result<Value, String> {
    let model = GridCell::find(session, node_id(args, "node")?)
        .map(|cell| cell.model(projection))
        .transpose()?;
    serde_json::to_value(model).map_err(|error| error.to_string())
}

fn planned_edits(
    session: &DesignerSession,
    args: &Value,
    projection: Option<&RsxProjection<'_>>,
) -> Result<Vec<Edit>, String> {
    ensure_revision(session, args)?;
    let panel = node_id(args, "panel")?;
    let node = node_id(args, "node")?;
    let cell = GridCell::find(session, node)
        .filter(|cell| cell.panel == panel)
        .ok_or("Select a direct authored child of the current Grid")?;
    if let Some(projection) = projection {
        cell.check_rust_mapping(projection)?;
    }
    let range: CellRange =
        serde_json::from_value(args.clone()).map_err(|error| error.to_string())?;
    cell.plan(range)
}

impl DesignerMcp {
    /// Include the accepted editor's Rust source mapping in a native Grid cell report.
    pub fn grid_cell_rust_query(
        &self,
        args: &Value,
        projection: &RsxProjection<'_>,
    ) -> Result<Value, String> {
        self.validate(GRID_CELL, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        report(&session, args, Some(projection))
    }

    /// Plan a cell edit for an editor that owns the XAML buffer and undo history.
    pub fn grid_cell_source_plan(&self, args: &Value) -> Result<Vec<Edit>, String> {
        self.validate(GRID_CELL_EDIT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        planned_edits(&session, args, None)
    }

    /// Plan a mapped cell edit for an editor that owns the Rust buffer and undo history.
    pub fn grid_cell_rust_plan(
        &self,
        args: &Value,
        projection: &RsxProjection<'_>,
    ) -> Result<Option<RsxChildEdit>, String> {
        self.validate(GRID_CELL_EDIT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        let edits = planned_edits(&session, args, Some(projection))?;
        Ok(plan_rust_cell(session.document(), projection, edits)?.map(|(plan, _)| plan))
    }
}

#[cfg(test)]
#[path = "mcp_grid_cell_tests.rs"]
mod tests;
