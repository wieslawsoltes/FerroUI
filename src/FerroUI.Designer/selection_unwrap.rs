//! Prepare a source-safe container removal against the accepted native document.
use crate::selection_wrap::WrapSourceChange;
use crate::workspace_tools::{is_custom_panel, measured_artboard_bounds};
use crate::{DesignerSession, PreviewStatus};
use ferroui_designer_core::{Document, NodeId, NodeKind, SourceSpan};
use ferroui_designer_rsx::RsxProjection;
use ferroui_designer_tools::{plan_selection_unwrap, Rect, SelectionUnwrap};

pub struct PreparedUnwrap {
    pub(crate) layout: SelectionUnwrap,
    pub(crate) before: Vec<(NodeId, Rect)>,
    pub basis: Document,
    pub change: WrapSourceChange,
    pub selection: Vec<SourceSpan>,
}

pub(crate) fn prepare(
    session: &DesignerSession,
    selection: &[NodeId],
    rsx: Option<RsxProjection<'_>>,
) -> Result<PreparedUnwrap, String> {
    if !session.authored_is_valid()
        || !matches!(session.preview_status(), PreviewStatus::Ready { revision } if *revision == session.document().revision())
        || session.definition_scope().is_some()
    {
        return Err("Open the current document artboard in Select mode before unwrapping".into());
    }
    if !session.layer_isolation().is_empty()
        || session
            .document()
            .ast()
            .elements()
            .any(|node| session.layer_state(node.id).hidden)
    {
        return Err(
            "Show all layers and exit isolation before reviewing a layout conversion".into(),
        );
    }
    if session.is_playing()
        || session.time() != 0.0
        || session.recording()
        || !session.animation.target_elapsed.is_empty()
        || session.has_interaction_preview()
    {
        return Err(
            "Stop the timeline and clear interaction previews before reviewing a layout conversion"
                .into(),
        );
    }
    let &[wrapper] = selection else {
        return Err("Select one authored container to unwrap".into());
    };
    let document = session.document();
    let layout = plan_selection_unwrap(document, wrapper).map_err(|error| error.to_string())?;
    let wrapper_span = document
        .ast()
        .node(wrapper)
        .ok_or("The wrapper changed")?
        .span;
    for node in document.ast().elements().filter(|node| {
        node.kind == NodeKind::Element
            && node.span.start >= wrapper_span.start
            && node.span.end <= wrapper_span.end
    }) {
        session.ensure_layer_manipulable(node.id)?;
    }
    for node in [layout.wrapper, layout.parent] {
        session.ensure_layer_manipulable(node)?;
        if session.preview.visual(node).is_none() || is_custom_panel(session, node) {
            return Err("Unwrapping requires source-owned native layout containers".into());
        }
    }
    if session
        .runtime_layout_capabilities(layout.parent)
        .is_none_or(|capabilities| capabilities.generated_items || !capabilities.drop_items)
    {
        return Err("The parent layout has no editable authored child slot".into());
    }
    let before = measured_artboard_bounds(session, &layout.children)?;
    for &(_, bounds) in &before {
        bounds.validate().map_err(|error| error.to_string())?;
    }
    let mut basis = document.snapshot_without_history();
    let patches = layout.xaml_patches().to_vec();
    basis
        .apply_text_patches(document.revision(), "Unwrap container", patches.clone())
        .map_err(|error| error.to_string())?;
    let rsx = match rsx {
        Some(rsx) => Some(rsx),
        None => session
            .rust
            .as_ref()
            .map(|document| document.projection())
            .transpose()?,
    };
    let (change, selection) = if let Some(rsx) = rsx {
        let edit = rsx.unwrap_layout(document, &basis, wrapper)?;
        let selection = layout
            .children
            .iter()
            .map(|id| {
                edit.controls
                    .get(id)
                    .copied()
                    .ok_or("A promoted control has no Rust source range")
            })
            .collect::<Result<Vec<_>, _>>()?;
        (WrapSourceChange::Rust(edit), selection)
    } else {
        let selection = layout
            .children
            .iter()
            .map(|&id| {
                basis
                    .ast()
                    .node(id)
                    .map(|child| child.name_span)
                    .ok_or("A promoted control lost its source identity")
            })
            .collect::<Result<Vec<_>, _>>()?;
        (WrapSourceChange::Xaml(patches), selection)
    };
    Ok(PreparedUnwrap {
        layout,
        before,
        basis,
        change,
        selection,
    })
}

impl DesignerSession {
    pub(crate) fn commit_unwrap(&mut self, plan: PreparedUnwrap) -> Result<(), String> {
        let label = "Unwrap container";
        match plan.change {
            WrapSourceChange::Xaml(patches) => self.commit_xaml_patches(label.to_owned(), patches),
            WrapSourceChange::Rust(edit) => self.commit_rust_child_edit(label, edit, &plan.basis),
        }
        .map_err(|error| error.to_string())?;
        self.changed(true);
        self.select(plan.layout.children);
        Ok(())
    }
}
