//! Identity and presentation guards shared by native layout reviews.
use crate::{layout_candidate, DesignerSession, PreviewStatus};
use ferroui_base::Size;
use ferroui_designer_core::Ast;
use std::sync::Arc;

#[derive(PartialEq)]
pub(crate) struct AcceptedLayout {
    instance: u64,
    revision: u64,
    generation: u64,
    scope_epoch: u64,
    layer_epoch: u64,
    host_epoch: u64,
    pub(crate) viewport: Size,
    pub(crate) scale: f64,
    // Keep the accepted snapshot alive so its address remains an unambiguous identity.
    syntax: SnapshotIdentity,
}

struct SnapshotIdentity(Arc<Ast>);

impl PartialEq for SnapshotIdentity {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl AcceptedLayout {
    pub(crate) fn capture(session: &DesignerSession) -> Result<Self, String> {
        if !session.authored_is_valid()
            || !matches!(session.preview_status(), PreviewStatus::Ready { revision } if *revision == session.document().revision())
        {
            return Err("Open the current design artboard before reviewing layout changes".into());
        }
        if !session.layer_isolation().is_empty()
            || session
                .document()
                .ast()
                .elements()
                .any(|node| session.layer_state(node.id).hidden)
        {
            return Err(
                "Show all layers and exit isolation before reviewing layout changes".into(),
            );
        }
        if session.is_playing()
            || session.time() != 0.0
            || session.recording()
            || !session.animation.target_elapsed.is_empty()
            || session.has_interaction_preview()
        {
            return Err(
                "Stop the timeline and clear interaction previews before reviewing layout changes"
                    .into(),
            );
        }
        Ok(Self {
            instance: session.instance_id,
            revision: session.document().revision(),
            generation: session.generation(),
            scope_epoch: session.definition_scope_epoch(),
            layer_epoch: session.layer_view_epoch(),
            host_epoch: session.preview_host_options_epoch(),
            viewport: layout_candidate::accepted_size(session)?,
            scale: ferroui_base::layout::LayoutHelper::get_layout_scale(&session.preview.host),
            syntax: SnapshotIdentity(session.document().ast_snapshot()),
        })
    }
}
