//! Direct Grid children share the measured layout and source planner with Studio.
use crate::workspace_tools::{measure, parent};
use crate::{DesignerSession, PreviewStatus};
use ferroui_base::data::BindingOperations;
use ferroui_base::{Rect, Ref};
use ferroui_controls::{Control, Grid};
use ferroui_designer_core::{Document, Edit, NodeId};
use ferroui_designer_rsx::{RsxChildEdit, RsxProjection};
use ferroui_designer_tools::{Affine, GridLines, LayoutAction, Point};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const CELL_PROPERTIES: [&str; 4] = ["Grid.Row", "Grid.Column", "Grid.RowSpan", "Grid.ColumnSpan"];

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CellRange {
    row: usize,
    column: usize,
    row_span: usize,
    column_span: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct CellModel {
    panel: NodeId,
    node: NodeId,
    writable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    disabled_reason: Option<String>,
    cell: CellRange,
    geometry: CellGeometry,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CellGeometry {
    #[serde(flatten)]
    lines: GridLines,
    origin: Point,
    column_unit: Point,
    row_unit: Point,
    occupied: [Point; 4],
    row_gap: f64,
    column_gap: f64,
}

pub(crate) struct GridCell<'a> {
    session: &'a DesignerSession,
    pub(crate) panel: NodeId,
    node: NodeId,
    grid: Ref<Grid>,
    child: Ref<Control>,
}

impl<'a> GridCell<'a> {
    pub(crate) fn find(session: &'a DesignerSession, node: NodeId) -> Option<Self> {
        let panel = parent(session, node).ok()?;
        let grid = session.preview.visual(panel)?.cast::<Grid>()?;
        let child = session.preview.visual(node)?.cast::<Control>()?;
        (!grid.is_items_host() && grid.children().contains(&child)).then_some(Self {
            session,
            panel,
            node,
            grid,
            child,
        })
    }

    pub(crate) fn model(
        &self,
        projection: Option<&RsxProjection<'_>>,
    ) -> Result<CellModel, String> {
        let session = self.session;
        if !session.authored_is_valid()
            || !matches!(session.preview_status(), PreviewStatus::Ready { revision }
                if *revision == session.document().revision())
        {
            return Err("Wait for the current design preview before inspecting Grid cells".into());
        }
        let mut measured = measure(session, self.panel, None)?;
        let mut lines = measured
            .grid_lines
            .remove(&self.panel)
            .ok_or("The Grid has no measured tracks")?;
        let bounds = self.grid.bounds();
        let inner =
            Rect::new(0.0, 0.0, bounds.width, bounds.height).deflate_thickness(self.grid.padding());
        if self.grid.row_definitions().count() == 0 {
            lines.rows[1] = inner.height;
        }
        if self.grid.column_definitions().count() == 0 {
            lines.columns[1] = inner.width;
        }
        lines.validate().map_err(|error| error.to_string())?;
        let cell = self.effective_cell(lines.rows.len() - 1, lines.columns.len() - 1);
        let geometry = CellGeometry::new(lines, cell, &self.grid, inner, measured.to_artboard)?;
        let disabled_reason = self
            .plan(cell)
            .and_then(|_| projection.map_or(Ok(()), |rsx| self.check_rust_mapping(rsx)))
            .err();
        Ok(CellModel {
            panel: self.panel,
            node: self.node,
            writable: disabled_reason.is_none(),
            disabled_reason,
            cell,
            geometry,
        })
    }

    pub(crate) fn plan(&self, range: CellRange) -> Result<Vec<Edit>, String> {
        for (name, property) in CELL_PROPERTIES.into_iter().zip([
            Grid::row_property().as_property(),
            Grid::column_property().as_property(),
            Grid::row_span_property().as_property(),
            Grid::column_span_property().as_property(),
        ]) {
            if self.child.has_local_value_binding(property)
                || BindingOperations::get_binding_expression_base(&self.child, property).is_some()
            {
                return Err(format!(
                    "{name} is bound; edit its source before changing the cell range"
                ));
            }
        }
        let edits = self.session.plan_layout_action(LayoutAction::GridCell {
            node: self.node,
            row: range.row,
            column: range.column,
            row_span: range.row_span,
            column_span: range.column_span,
        })?;
        let rows = self.grid.row_definitions().count().max(1);
        let columns = self.grid.column_definitions().count().max(1);
        let current = self.effective_cell(rows, columns);
        // Moving the start may unclip an oversized styled or authored span. Preserve
        // that setter only if it still gives the requested span at the new start.
        let changed = [
            current.row != range.row,
            current.column != range.column,
            effective_span(Grid::get_row_span(&self.child), rows - range.row) != range.row_span,
            effective_span(Grid::get_column_span(&self.child), columns - range.column)
                != range.column_span,
        ];
        Ok(retain_effective_changes(edits, changed))
    }

    fn effective_cell(&self, rows: usize, columns: usize) -> CellRange {
        let row = (Grid::get_row(&self.child).max(0) as usize).min(rows - 1);
        let column = (Grid::get_column(&self.child).max(0) as usize).min(columns - 1);
        CellRange {
            row,
            column,
            row_span: effective_span(Grid::get_row_span(&self.child), rows - row),
            column_span: effective_span(Grid::get_column_span(&self.child), columns - column),
        }
    }

    pub(crate) fn check_rust_mapping(&self, projection: &RsxProjection<'_>) -> Result<(), String> {
        let document = self.session.document();
        let control = projection
            .preview_markup()
            .controls
            .binary_search(
                &document
                    .ast()
                    .node(self.node)
                    .ok_or("Choose an authored control")?
                    .span
                    .start,
            )
            .ok()
            .and_then(|index| projection.nodes.get(index))
            .ok_or("The Grid child has no Rust source mapping")?;
        for name in CELL_PROPERTIES {
            if !control.supports_literal(name) || control.expressions.contains_key(name) {
                return Err(format!(
                    "{name} has no editable RSX literal; edit its Rust source"
                ));
            }
        }
        Ok(())
    }
}

fn effective_span(span: i32, available: usize) -> usize {
    (span.max(1) as usize).min(available)
}

fn retain_effective_changes(edits: Vec<Edit>, changed: [bool; 4]) -> Vec<Edit> {
    let changes_property = |name: &str| {
        let name = name.rsplit(':').next().unwrap_or(name);
        CELL_PROPERTIES
            .iter()
            .zip(changed)
            .any(|(property, changed)| *property == name && changed)
    };
    let needed_namespaces: BTreeSet<_> = edits
        .iter()
        .filter_map(|edit| {
            let Edit::SetAttribute { name, .. } = edit else {
                return None;
            };
            if !changes_property(name) {
                return None;
            }
            name.split_once(':')
                .map(|(prefix, _)| format!("xmlns:{prefix}"))
        })
        .collect();
    edits
        .into_iter()
        .filter(|edit| match edit {
            Edit::SetAttribute { name, .. } => {
                changes_property(name) || needed_namespaces.contains(name)
            }
            _ => false,
        })
        .collect()
}

impl CellGeometry {
    fn new(
        lines: GridLines,
        cell: CellRange,
        grid: &Grid,
        inner: Rect,
        transform: Affine,
    ) -> Result<Self, String> {
        let row_gap = grid.row_spacing();
        let column_gap = grid.column_spacing();
        let cell = lines
            .range_bounds(
                cell.row..cell.row + cell.row_span,
                cell.column..cell.column + cell.column_span,
                row_gap,
                column_gap,
            )
            .map_err(|error| error.to_string())?;
        let project = |x, y| {
            transform
                .transform(Point::new(inner.x + x, inner.y + y))
                .map_err(|error| error.to_string())
        };
        Ok(Self {
            lines,
            origin: project(0.0, 0.0)?,
            column_unit: Point::new(transform.m11, transform.m12),
            row_unit: Point::new(transform.m21, transform.m22),
            occupied: [
                project(cell.x, cell.y)?,
                project(cell.right(), cell.y)?,
                project(cell.right(), cell.bottom())?,
                project(cell.x, cell.bottom())?,
            ],
            row_gap,
            column_gap,
        })
    }
}

pub(crate) fn plan_rust_cell(
    document: &Document,
    projection: &RsxProjection<'_>,
    edits: Vec<Edit>,
) -> Result<Option<(RsxChildEdit, Document)>, String> {
    let mut candidate = document.snapshot_without_history();
    let change = candidate
        .apply("Set Grid cell range", edits.clone())
        .map_err(|error| error.to_string())?;
    if change.is_empty() {
        return Ok(None);
    }
    // The Rust layout planner merges source insertions at the same child, validates
    // the complete draft and leaves opaque Rust expressions and comments in place.
    let plan = projection.plan_child_edit(document, &candidate, &edits, None)?;
    Ok(Some((plan, candidate)))
}
