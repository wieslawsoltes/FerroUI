//! Read layout and exact source identity from the same retained stage.
use super::{StageTarget, Stages};
use crate::{
    document::DesignDocument, layout_sample::source_revision, projects::Projects,
    protocol::Language,
};
use ferroui_designer::{PreviewSourceAnchor, PreviewStageId, PreviewStageSpec, PreviewStageStatus};
use ferroui_designer_language::Range;
use ferroui_inspect::LayoutSample;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Request {
    id: PreviewStageId,
    epoch: u64,
    anchor: PreviewSourceAnchor,
}

#[derive(Serialize)]
pub(crate) struct Report {
    id: PreviewStageId,
    epoch: u64,
    configuration: PreviewStageSpec,
    rendered_revision: u64,
    source_uri: String,
    source_revision: String,
    projected_revision: String,
    active_block: Option<Range>,
    sample: LayoutSample,
}

impl Stages {
    pub(crate) fn layout_sample(
        &mut self,
        request: Request,
        projects: &Projects,
    ) -> Result<Report, String> {
        let target = StageTarget {
            id: request.id,
            epoch: request.epoch,
        };
        if !matches!(
            self.stage_info(&target)?.status,
            PreviewStageStatus::Ready { .. }
        ) {
            return Err("Refresh the stage before sampling its layout".into());
        }
        self.mounted(&target)?;
        let stage = self.stage_info(&target)?;
        let uri = stage.configuration.source_uri;
        let source = self
            .sources
            .get(&uri)
            .ok_or("Open the stage's source document")?;
        if !source.frame_is_current(&self.board, target.id) {
            return Err("The layout sample source changed. Refresh the stage.".into());
        }
        let projected = source.document().valid_source();
        let active_block = match source.authored.language {
            Language::Xaml => None,
            Language::Rust => {
                let design =
                    DesignDocument::parse(&source.authored, projects.source(&source.authored)?)?;
                if design.xaml.valid_source() != projected {
                    return Err("The staged Rust projection changed. Refresh the stage.".into());
                }
                let invocation = design
                    .rsx
                    .as_ref()
                    .ok_or("The stage has no mapped RSX invocation")?
                    .invocation;
                Some(design.range(invocation)?)
            }
        };
        let (sample, rendered_revision) =
            self.board
                .layout_sample(target.id, target.epoch, &request.anchor)?;
        let configuration = self
            .board
            .stage_spec(target.id)
            .ok_or("The stage was removed")?;
        Ok(Report {
            id: target.id,
            epoch: target.epoch,
            configuration,
            rendered_revision,
            source_uri: uri,
            source_revision: source_revision(&source.authored.source),
            projected_revision: source_revision(projected),
            active_block,
            sample,
        })
    }
}
