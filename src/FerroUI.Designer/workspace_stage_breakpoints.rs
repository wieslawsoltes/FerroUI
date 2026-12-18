//! Keep Studio breakpoint previews independent from the authoritative source transaction.
use super::{DesignerWorkspace, Rc};
use crate::rsx_document::RustDocument;
use crate::{
    BreakpointChange, BreakpointReview, PreviewStageId, PreviewStageInfo, PreviewStageMatrix,
};
use ferroui_designer_core::Document;
use ferroui_designer_rsx::RsxProjection;

impl DesignerWorkspace {
    /// Inspect a current, mounted preview at its accepted stage epoch.
    pub fn preview_stage_breakpoint_review(
        &self,
        id: PreviewStageId,
        epoch: u64,
    ) -> Result<BreakpointReview, String> {
        self.with_breakpoint_source(id, epoch, |_, document, source, projection| {
            self.preview_stages
                .board
                .borrow()
                .review_breakpoints(id, document, source, projection)
        })
    }

    /// Apply one reviewed change to the owning source document and its ordinary Undo history.
    pub fn edit_preview_stage_breakpoint(
        self: &Rc<Self>,
        id: PreviewStageId,
        epoch: u64,
        change: &BreakpointChange,
    ) -> Result<(), String> {
        let (uri, source, patches, rust) =
            self.with_breakpoint_source(id, epoch, |stage, document, source, projection| {
                let review = self
                    .preview_stages
                    .board
                    .borrow()
                    .review_breakpoints(id, document, source, projection)?;
                let patches = match projection {
                    Some(rsx) => review.rust_patches(document, rsx, change)?,
                    None => review.xaml_patches(document, change)?,
                };
                Ok((
                    stage.configuration.source_uri.clone(),
                    source.to_owned(),
                    patches,
                    projection.is_some(),
                ))
            })?;
        if patches.is_empty() {
            return Ok(());
        }
        if self.session.borrow().document_uri() != uri {
            self.activate_document(&uri)?;
        }
        {
            let mut session = self.session.borrow_mut();
            if self.pending_source.get()
                || session.document_uri() != uri
                || session.authored_source() != source
            {
                return Err(
                    "The breakpoint source changed. Reopen the current stage review.".into(),
                );
            }
            session
                .ensure_writable()
                .map_err(|error| error.to_string())?;
            let label = "Edit breakpoint";
            let change = if rust {
                session.commit_rust_patches(label, patches)
            } else {
                session.commit_xaml_patches(label.into(), patches)
            }
            .map_err(|error| error.to_string())?;
            if rust && !change.is_empty() {
                session.changed(true);
            }
        }
        self.refresh(true);
        Ok(())
    }

    /// Add the exact reviewed viewport probes, preserving other axes and fixture identity.
    pub fn compare_preview_stage_breakpoint(
        self: &Rc<Self>,
        id: PreviewStageId,
        epoch: u64,
        model: &str,
        rule: &str,
        field: &str,
    ) -> Result<(), String> {
        let review = self.preview_stage_breakpoint_review(id, epoch)?;
        if review.model != model {
            return Err("The breakpoint review changed. Read the current stage again.".into());
        }
        let field = review
            .rules
            .iter()
            .find(|row| row.id == rule)
            .and_then(|row| row.fields.iter().find(|value| value.id == field))
            .ok_or("Choose an authored breakpoint field")?;
        if field.probes.is_empty() {
            return Err(field
                .probe_reason
                .clone()
                .unwrap_or_else(|| "No viewport probes are available for this field".into()));
        }
        let matrix = PreviewStageMatrix {
            sizes: field.probes.clone(),
            ..Default::default()
        };
        self.compare_preview_stage_matrix(id, matrix).map(|_| ())
    }

    fn with_breakpoint_source<T>(
        &self,
        id: PreviewStageId,
        epoch: u64,
        read: impl FnOnce(
            &PreviewStageInfo,
            &Document,
            &str,
            Option<&RsxProjection<'_>>,
        ) -> Result<T, String>,
    ) -> Result<T, String> {
        let stage = self.accepted_preview_stage(id, epoch)?;
        if !self.preview_stage_source_is_current(id) {
            return Err("The breakpoint source changed. Refresh the stage.".into());
        }
        let uri = &stage.configuration.source_uri;
        let session = self.session.borrow();
        if session.document_uri() == uri {
            return inspect_source(&stage, session.document(), session.rust.as_ref(), read);
        }
        let project = self.project.borrow();
        let tab = project
            .tabs
            .values()
            .find(|tab| &tab.preview_uri == uri)
            .ok_or("Open the stage's source document before reviewing breakpoints")?;
        inspect_source(&stage, &tab.document, tab.rust.as_ref(), read)
    }
}

fn inspect_source<T>(
    stage: &PreviewStageInfo,
    document: &Document,
    rust: Option<&RustDocument>,
    read: impl FnOnce(
        &PreviewStageInfo,
        &Document,
        &str,
        Option<&RsxProjection<'_>>,
    ) -> Result<T, String>,
) -> Result<T, String> {
    match rust {
        Some(source) => read(
            stage,
            document,
            source.source(),
            Some(&source.projection()?),
        ),
        None => read(stage, document, document.source(), None),
    }
}
