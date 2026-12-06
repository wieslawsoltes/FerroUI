//! Reviewed orientation and direction edits against the accepted native artboard.

use crate::layout_property::RustSource;
use crate::{
    layout_candidate, DesignerSession, PreviewStageImage, PreviewStatus, WrapSourceChange,
};
use ferroui_base::Size;
use ferroui_designer_core::{Ast, Document, Edit, NodeId, TextPatch};
use ferroui_designer_tools::Rect;
use serde::Serialize;
use std::sync::Arc;

#[path = "flow_layout_review_geometry.rs"]
mod geometry;
use geometry::{label, native_layout};

const LABEL: &str = "Change panel direction";

pub(crate) struct FlowLayoutReviewRequest<'a> {
    pub(crate) node: NodeId,
    pub(crate) field_node: NodeId,
    pub(crate) key: &'a str,
    pub(crate) value: &'a str,
}

pub(crate) fn is_reviewed_flow_field(key: &str) -> bool {
    matches!(key, "Orientation" | "Direction")
}

pub struct PreparedFlowLayoutReview {
    pub panel: NodeId,
    pub panel_type: String,
    pub panel_label: String,
    pub key: String,
    pub field_label: String,
    pub from: String,
    pub to: String,
    pub viewport: Size,
    pub items: Vec<FlowLayoutReviewItem>,
    pub images: Option<(PreviewStageImage, PreviewStageImage)>,
    pub basis: Document,
    pub change: Option<WrapSourceChange>,
    accepted: AcceptedLayout,
}

#[derive(PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlowLayoutReviewItem {
    pub node: NodeId,
    pub label: String,
    pub before: Rect,
    pub after: Rect,
}

impl PreparedFlowLayoutReview {
    pub(crate) fn layout_scale(&self) -> f64 {
        self.accepted.scale
    }

    pub(crate) fn matches_review(&self, current: &Self) -> bool {
        self.accepted == current.accepted
            && self.panel == current.panel
            && self.key == current.key
            && self.from == current.from
            && self.to == current.to
            && self.items == current.items
            && self.patches() == current.patches()
    }

    fn patches(&self) -> &[TextPatch] {
        self.change
            .as_ref()
            .map(WrapSourceChange::patches)
            .unwrap_or_default()
    }
}

impl DesignerSession {
    pub(crate) fn review_flow_layout(
        &self,
        request: FlowLayoutReviewRequest<'_>,
        rust: Option<RustSource<'_>>,
        include_images: bool,
    ) -> Result<PreparedFlowLayoutReview, String> {
        let accepted = AcceptedLayout::capture(self)?;
        let native_projection = if rust.is_none() {
            self.rust
                .as_ref()
                .map(|rust| rust.projection())
                .transpose()?
        } else {
            None
        };
        let rust = rust.or_else(|| {
            native_projection
                .as_ref()
                .map(|projection| (self.authored_source(), projection))
        });
        let document = self.document();
        let panel_id = request.field_node;
        if !is_reviewed_flow_field(request.key) {
            return Err("Review the orientation or direction of a native Flow panel".into());
        }
        let source = document
            .ast()
            .node(panel_id)
            .ok_or("The Flow panel changed")?;
        let current = native_layout(&self.preview, document, panel_id)?;
        if current.key != request.key {
            return Err("This orientation or direction does not belong to the Flow panel".into());
        }
        let edits =
            self.plan_flow_layout_draft(request.node, panel_id, request.key, request.value, rust)?;
        if let Some((_, projection)) = rust {
            let markup = projection.preview_markup();
            let mapped = |id| {
                let offset = document.ast().node(id)?.span.start;
                let index = markup.controls.binary_search(&offset).ok()?;
                projection.nodes.get(index)
            };
            if mapped(panel_id).is_none_or(|panel| panel.has_dynamic_children())
                || current.members.iter().any(|&id| mapped(id).is_none())
            {
                return Err("Direction review needs a complete authored RSX child list".into());
            }
        }

        let (basis, change) = plan_source(document, rust, edits)?;
        let mut plan = PreparedFlowLayoutReview {
            panel: panel_id,
            panel_type: source.local_name().into(),
            panel_label: label(document, panel_id),
            key: current.key.into(),
            field_label: current.key.into(),
            from: current.value,
            to: request.value.into(),
            viewport: accepted.viewport,
            items: Vec::new(),
            images: None,
            basis,
            change,
            accepted,
        };
        if plan.change.is_none() {
            return Ok(plan);
        }

        let nodes: Vec<_> = std::iter::once(panel_id)
            .chain(current.visible.iter().copied())
            .collect();
        let before = crate::workspace_tools::measured_artboard_bounds(self, &nodes)?;
        let candidate = layout_candidate::compare_checked(
            self,
            &plan.basis,
            &nodes,
            include_images,
            |candidate| {
                let proposed = native_layout(candidate, &plan.basis, panel_id)?;
                if proposed.key != current.key || proposed.value != request.value {
                    return Err(
                        "The proposed direction did not take effect in native layout".into(),
                    );
                }
                if proposed.members != current.members || proposed.visible != current.visible {
                    return Err(
                        "Direction review needs the same visible authored children in both layouts"
                            .into(),
                    );
                }
                Ok(())
            },
        )?;
        plan.viewport = candidate.size;
        plan.images = candidate.images;
        plan.items = before
            .into_iter()
            .zip(candidate.bounds)
            .map(|((node, before), (_, after))| {
                before.validate().map_err(|error| error.to_string())?;
                Ok(FlowLayoutReviewItem {
                    node,
                    label: label(document, node),
                    before,
                    after,
                })
            })
            .collect::<Result<_, String>>()?;
        Ok(plan)
    }

    pub(crate) fn commit_flow_layout_review(
        &mut self,
        plan: PreparedFlowLayoutReview,
    ) -> Result<(), String> {
        self.ensure_writable().map_err(|error| error.to_string())?;
        if plan.accepted != AcceptedLayout::capture(self)? {
            return Err(
                "The accepted Flow layout changed. Review the current result before applying."
                    .into(),
            );
        }
        let result = match plan.change {
            Some(WrapSourceChange::Xaml(patches)) => {
                self.commit_xaml_patches(LABEL.into(), patches)
            }
            Some(WrapSourceChange::Rust(edit)) => {
                self.commit_rust_child_edit(LABEL, edit, &plan.basis)
            }
            None => return Ok(()),
        }
        .map_err(|error| error.to_string())?;
        if !result.is_empty() {
            self.changed(true);
        }
        Ok(())
    }
}

fn plan_source(
    document: &Document,
    rust: Option<RustSource<'_>>,
    edits: Vec<Edit>,
) -> Result<(Document, Option<WrapSourceChange>), String> {
    if let Some((_, projection)) = rust {
        return Ok(
            match crate::layout_source::plan_rust_layout_edit(document, projection, LABEL, edits)? {
                Some((edit, draft)) => (draft, Some(WrapSourceChange::Rust(edit))),
                None => (document.snapshot_without_history(), None),
            },
        );
    }
    let mut draft = document.snapshot_without_history();
    let change = draft
        .apply(LABEL, edits)
        .map_err(|error| error.to_string())?;
    let source = (!change.is_empty()).then_some(WrapSourceChange::Xaml(change.patches));
    Ok((draft, source))
}

#[derive(PartialEq)]
struct AcceptedLayout {
    instance: u64,
    revision: u64,
    generation: u64,
    scope_epoch: u64,
    layer_epoch: u64,
    host_epoch: u64,
    viewport: Size,
    scale: f64,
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
    fn capture(session: &DesignerSession) -> Result<Self, String> {
        if !session.authored_is_valid()
            || !matches!(session.preview_status(), PreviewStatus::Ready { revision } if *revision == session.document().revision())
        {
            return Err("Open the current design artboard before reviewing direction".into());
        }
        if !session.layer_isolation().is_empty()
            || session
                .document()
                .ast()
                .elements()
                .any(|node| session.layer_state(node.id).hidden)
        {
            return Err("Show all layers and exit isolation before reviewing direction".into());
        }
        if session.is_playing()
            || session.time() != 0.0
            || session.recording()
            || !session.animation.target_elapsed.is_empty()
            || session.has_interaction_preview()
        {
            return Err(
                "Stop the timeline and clear interaction previews before reviewing direction"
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
