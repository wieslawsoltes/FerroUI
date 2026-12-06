//! Prepare accepted layout patches while the editor retains the buffer and the native frame.
use crate::document::DesignDocument;
use crate::edit_selection::{authored_range, rsx_control_ranges};
use crate::edits::editor_edits;
use crate::protocol::EditResult;
use crate::renderer::Stage;
use ferroui_designer_core::NodeId;
use serde_json::Value;

pub(crate) enum LayoutSourceEdit {
    GridCell,
    GridTracks,
    Sizing,
    Flow,
    Arrangement,
}

impl LayoutSourceEdit {
    pub(crate) fn prepare(
        self,
        stage: &Stage,
        design: &DesignDocument<'_>,
        args: &Value,
        selection: &[NodeId],
    ) -> Result<EditResult, String> {
        if let Some(projection) = &design.rsx {
            let plan = match self {
                Self::GridCell => stage.studio.grid_cell_rust_plan(args, projection)?,
                Self::GridTracks => stage.studio.grid_track_rust_plan(args, projection)?,
                Self::Sizing => stage
                    .studio
                    .sizing_rust_plan(args, design.source, projection)?,
                Self::Flow => {
                    stage
                        .studio
                        .flow_layout_rust_plan(args, design.source, projection)?
                }
                Self::Arrangement => stage.studio.arrangement_rust_plan(
                    args,
                    selection,
                    design.source,
                    projection,
                )?,
            };
            let Some(plan) = plan else {
                return editor_edits(design, Vec::new());
            };
            let retained = rsx_control_ranges(design, &plan.patches, selection)?;
            let mut result = crate::layer_edits::rust(design, plan)?;
            result.retained_selection = retained;
            return Ok(result);
        }
        let (label, edits) = match self {
            Self::GridCell => (
                "Set Grid cell range",
                stage.studio.grid_cell_source_plan(args)?,
            ),
            Self::GridTracks => stage.studio.grid_track_source_plan(args)?,
            Self::Sizing => (
                "Edit responsive sizing",
                stage.studio.sizing_source_plan(args)?,
            ),
            Self::Flow => (
                "Edit flow layout",
                stage.studio.flow_layout_source_plan(args)?,
            ),
            Self::Arrangement => (
                "Arrange Canvas selection",
                stage.studio.arrangement_source_plan(args, selection)?,
            ),
        };
        if edits.is_empty() {
            return editor_edits(design, Vec::new());
        }
        let mut draft = stage.session.borrow().document().snapshot_without_history();
        let change = draft
            .apply(label, edits)
            .map_err(|error| error.to_string())?;
        let retained = selection
            .iter()
            .filter_map(|&node| authored_range(design, &draft, &change.patches, node))
            .collect();
        let mut result = crate::layer_edits::xaml(design, &draft, change.patches)?;
        result.retained_selection = retained;
        Ok(result)
    }
}
