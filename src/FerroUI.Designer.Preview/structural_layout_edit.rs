use crate::{document::DesignDocument, protocol::EditResult, renderer::Stage};
use ferroui_designer::WrapSourceChange;
use ferroui_designer_core::{Document, NodeId, SourceSpan};
use ferroui_designer_language::{LineIndex, Range};
use serde_json::Value;

pub(crate) fn unwrap(
    stage: &Stage,
    design: &mut DesignDocument<'_>,
    arguments: &Value,
    selection: &[NodeId],
) -> Result<EditResult, String> {
    let block = invocation(design)?;
    let plan = stage.sources.run(|| {
        stage
            .studio
            .prepare_unwrap_edit(arguments, selection, design.rsx.take())
    })?;
    apply_plan(design, &plan.basis, plan.change, plan.selection, block)
}

pub(crate) fn panel_conversion(
    stage: &Stage,
    design: &DesignDocument<'_>,
    arguments: &Value,
) -> Result<EditResult, String> {
    let plan = stage.sources.run(|| {
        stage
            .studio
            .prepare_panel_conversion_edit(arguments, design.rsx.as_ref())
    })?;
    apply_plan(
        design,
        &plan.basis,
        plan.change,
        [plan.selection],
        invocation(design)?,
    )
}

fn invocation(design: &DesignDocument<'_>) -> Result<Option<Range>, String> {
    design
        .rsx
        .as_ref()
        .map(|rsx| design.range(rsx.invocation))
        .transpose()
}

fn apply_plan(
    design: &DesignDocument<'_>,
    draft: &Document,
    change: WrapSourceChange,
    selection: impl IntoIterator<Item = SourceSpan>,
    block: Option<Range>,
) -> Result<EditResult, String> {
    let edited = match &change {
        WrapSourceChange::Xaml(_) => draft.source(),
        WrapSourceChange::Rust(edit) => &edit.authored_source,
    };
    let index = LineIndex::new(edited);
    let selection = selection
        .into_iter()
        .map(|span| index.range(span))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let mut result = match change {
        WrapSourceChange::Xaml(patches) => crate::layer_edits::xaml(design, draft, patches)?,
        WrapSourceChange::Rust(edit) => crate::layer_edits::rust_in_block(
            design,
            edit,
            block.ok_or("Open the current RSX view")?,
        )?,
    };
    result.retained_selection = selection;
    Ok(result)
}
