use super::{PreviewStageBoard, PreviewStageId, with_runtime_errors};
use crate::{DesignerSession, PreviewSourceAnchor, PreviewStatus, runtime::RuntimePreview};
use ferroui_base::{Ref, Visual, diagnostics::DesignTextEnvironment};
use ferroui_designer_core::NodeId;
use ferroui_inspect::{Inspector, LayoutSample};

impl PreviewStageBoard {
    /// Measure an authored control in its current stage's logical image coordinates.
    pub fn layout_sample(
        &self,
        id: PreviewStageId,
        epoch: u64,
        anchor: &PreviewSourceAnchor,
    ) -> Result<(LayoutSample, u64), String> {
        let stage = &self.stages[self.index(id)?];
        if stage.epoch != epoch {
            return Err("The stage changed. Sample its current preview.".into());
        }
        let rendered = self.current(stage)?;
        let node = anchor.resolve(&rendered.document)?;
        let root = stage.control.clone().upcast::<Visual>();
        let environment = DesignTextEnvironment::get(&rendered.scope);
        let sample = DesignTextEnvironment::run(environment.as_ref(), || {
            rendered
                .source_snapshot
                .run(|| sample_visual(&rendered.preview, node, &root))
        })?;
        Ok((sample, rendered.document.revision()))
    }
}

impl DesignerSession {
    /// Measure an authored control in the accepted isolated preview.
    pub fn layout_sample(&self, node: NodeId) -> Result<LayoutSample, String> {
        if !self.authored_is_valid()
            || !matches!(self.preview_status(), PreviewStatus::Ready { revision } if *revision == self.document().revision())
        {
            return Err("Refresh the design before sampling its layout".into());
        }
        if !self
            .document()
            .ast()
            .node(node)
            .is_some_and(|node| node.is_element())
        {
            return Err("The selected control has no current authored source".into());
        }
        sample_visual(&self.preview, node, &self.preview_host().upcast())
    }
}

fn sample_visual(
    preview: &RuntimePreview,
    node: NodeId,
    root: &Ref<Visual>,
) -> Result<LayoutSample, String> {
    if !root.is_attached_to_visual_tree() {
        return Err("Open the current preview to sample its native layout".into());
    }
    with_runtime_errors("layout inspection", || {
        let visual = preview
            .unique_scenario_visual(node)
            .map_err(|_| "The selected source has multiple native instances. Open a definition stage to sample one.")?
            .ok_or("The selected source has no realized native visual")?;
        Inspector::layout_sample(&visual, root)
    })
}
