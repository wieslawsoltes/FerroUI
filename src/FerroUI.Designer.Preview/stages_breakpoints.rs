//! Read and plan source edits from a retained native stage. VS Code owns its undo history.
use super::{StageTarget, Stages};
use crate::{
    document::DesignDocument, edits::editor_edits, projects::Projects, stages_sources::StageSource,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use ferroui_designer::{BreakpointChange, BreakpointReview, PreviewStageId};
use ferroui_designer_language::TextEdit;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    id: PreviewStageId,
    epoch: u64,
    rule: String,
    field: String,
    value: String,
    expected_model: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Plan {
    uri: String,
    source_revision: String,
    edits: Vec<TextEdit>,
}

impl Stages {
    pub(crate) fn breakpoints(
        &mut self,
        target: StageTarget,
        projects: &Projects,
    ) -> Result<BreakpointReview, String> {
        self.mounted(&target)?;
        let source = self.current_breakpoint_source(&target)?;
        let design = DesignDocument::parse(&source.authored, projects.source(&source.authored)?)?;
        self.board.review_breakpoints(
            target.id,
            source.document(),
            design.source,
            design.rsx.as_ref(),
        )
    }

    pub(crate) fn breakpoint_edit(
        &mut self,
        request: Request,
        projects: &Projects,
    ) -> Result<Plan, String> {
        let target = StageTarget {
            id: request.id,
            epoch: request.epoch,
        };
        self.mounted(&target)?;
        let source = self.current_breakpoint_source(&target)?;
        let design = DesignDocument::parse(&source.authored, projects.source(&source.authored)?)?;
        let review = self.board.review_breakpoints(
            target.id,
            source.document(),
            design.source,
            design.rsx.as_ref(),
        )?;
        let change = BreakpointChange {
            rule: request.rule,
            field: request.field,
            value: request.value,
            expected_model: request.expected_model,
        };
        let patches = match &design.rsx {
            Some(rsx) => review.rust_patches(source.document(), rsx, &change)?,
            None => review.xaml_patches(source.document(), &change)?,
        };
        Ok(Plan {
            uri: source.authored.uri.clone(),
            source_revision: STANDARD.encode(Sha256::digest(design.source.as_bytes())),
            edits: editor_edits(&design, patches)?.edits,
        })
    }

    fn current_breakpoint_source(&self, target: &StageTarget) -> Result<&StageSource, String> {
        let stage = self.stage_info(target)?;
        let source = self
            .sources
            .get(&stage.configuration.source_uri)
            .ok_or("Open the stage's source document before reviewing breakpoints")?;
        if !source.frame_is_current(&self.board, target.id) {
            return Err("The breakpoint source changed. Refresh the stage.".into());
        }
        Ok(source)
    }
}
