use crate::{document::DesignDocument, protocol::EditResult, renderer::Stage};
use ferroui_designer::WrapSourceChange;
use ferroui_designer_core::NodeId;
use ferroui_designer_language::LineIndex;
use serde_json::Value;

pub(crate) fn source_edit(
    stage: &Stage,
    design: &mut DesignDocument<'_>,
    arguments: &Value,
    selection: &[NodeId],
) -> Result<EditResult, String> {
    let block = design
        .rsx
        .as_ref()
        .map(|rsx| design.range(rsx.invocation))
        .transpose()?;
    let plan = stage.sources.run(|| {
        stage
            .studio
            .prepare_unwrap_edit(arguments, selection, design.rsx.take())
    })?;
    let edited = match &plan.change {
        WrapSourceChange::Xaml(_) => plan.basis.source(),
        WrapSourceChange::Rust(edit) => &edit.authored_source,
    };
    let index = LineIndex::new(edited);
    let selection = plan
        .selection
        .into_iter()
        .map(|span| index.range(span))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let mut result = match plan.change {
        WrapSourceChange::Xaml(patches) => crate::layer_edits::xaml(design, &plan.basis, patches)?,
        WrapSourceChange::Rust(edit) => crate::layer_edits::rust_in_block(
            design,
            edit,
            block.ok_or("Open the current RSX view")?,
        )?,
    };
    result.retained_selection = selection;
    Ok(result)
}
