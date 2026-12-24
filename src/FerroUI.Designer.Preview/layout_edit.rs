//! Prepare accepted layout patches while the editor retains the buffer and the native frame.
use crate::document::DesignDocument;
use crate::edit_selection::{authored_range, rsx_control_ranges};
use crate::edits::editor_edits;
use crate::protocol::EditResult;
use crate::renderer::Stage;
use ferroui_designer::WrapSourceChange;
use ferroui_designer_core::{Document, NodeId, TextPatch};
use ferroui_designer_rsx::RsxChildEdit;
use serde_json::Value;

pub(crate) enum LayoutSourceEdit {
    GridCell,
    GridTracks,
    Sizing,
    Flow,
    Arrangement,
    LayerAuthoring,
}

impl LayoutSourceEdit {
    pub(crate) fn prepare(
        self,
        stage: &Stage,
        design: &DesignDocument<'_>,
        args: &Value,
        selection: &[NodeId],
    ) -> Result<EditResult, String> {
        if matches!(&self, Self::Flow) && args.get("expected_model").is_some() {
            return reviewed_flow(stage, design, args, selection);
        }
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
                Self::LayerAuthoring => stage.studio.layer_authoring_rust_plan(args, selection, projection)?,
            };
            let Some(plan) = plan else {
                return editor_edits(design, Vec::new());
            };
            return rust_result(design, plan, selection);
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
                "Arrange selection",
                stage.studio.arrangement_source_plan(args, selection)?,
            ),
            Self::LayerAuthoring => (
                "Edit authored layers",
                stage.studio.layer_authoring_xaml_plan(args, selection)?,
            ),
        };
        if edits.is_empty() {
            return editor_edits(design, Vec::new());
        }
        let mut draft = stage.session.borrow().document().snapshot_without_history();
        let change = draft
            .apply(label, edits)
            .map_err(|error| error.to_string())?;
        xaml_result(design, &draft, change.patches, selection)
    }
}

fn reviewed_flow(
    stage: &Stage,
    design: &DesignDocument<'_>,
    args: &Value,
    selection: &[NodeId],
) -> Result<EditResult, String> {
    let rust = design
        .rsx
        .as_ref()
        .map(|projection| (design.source, projection));
    let draft = stage.studio.prepare_flow_layout_review_edit(args, rust)?;
    match draft.change {
        None => editor_edits(design, Vec::new()),
        Some(WrapSourceChange::Rust(edit)) => rust_result(design, edit, selection),
        Some(WrapSourceChange::Xaml(patches)) => {
            xaml_result(design, &draft.basis, patches, selection)
        }
    }
}

fn rust_result(
    design: &DesignDocument<'_>,
    plan: RsxChildEdit,
    selection: &[NodeId],
) -> Result<EditResult, String> {
    let retained = rsx_control_ranges(design, &plan.patches, selection)?;
    let mut result = crate::layer_edits::rust(design, plan)?;
    result.retained_selection = retained;
    Ok(result)
}

fn xaml_result(
    design: &DesignDocument<'_>,
    draft: &Document,
    patches: Vec<TextPatch>,
    selection: &[NodeId],
) -> Result<EditResult, String> {
    let retained = selection
        .iter()
        .filter_map(|&node| authored_range(design, draft, &patches, node))
        .collect();
    let mut result = crate::layer_edits::xaml(design, draft, patches)?;
    result.retained_selection = retained;
    Ok(result)
}
