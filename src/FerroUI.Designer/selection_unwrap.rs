//! Prepare a source-safe container removal against the accepted native document.
use crate::layout_candidate::{self, LayoutCandidate};
use crate::layout_review_origin::AcceptedLayout;
use crate::selection_wrap::WrapSourceChange;
use crate::unwrap_canvas_source::UnwrapAnchorEdit;
use crate::workspace_tools::{is_custom_panel, measured_artboard_bounds};
use crate::{unwrap_canvas_geometry, unwrap_canvas_source, DesignerSession};
use ferroui_controls::Canvas;
use ferroui_designer_core::{Document, NodeId, NodeKind, SourceSpan, TextPatch};
use ferroui_designer_rsx::RsxProjection;
use ferroui_designer_tools::{plan_selection_unwrap, Rect, SelectionUnwrap};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum UnwrapPolicy {
    #[default]
    AdoptParent,
    KeepCanvasPositions,
}

impl UnwrapPolicy {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::AdoptParent => "Adopt parent layout",
            Self::KeepCanvasPositions => "Keep Canvas Positions",
        }
    }
}

pub struct PreparedUnwrap {
    pub(crate) layout: SelectionUnwrap,
    pub(crate) before: Vec<(NodeId, Rect)>,
    pub(crate) candidate: LayoutCandidate,
    pub(crate) policy: UnwrapPolicy,
    pub(crate) anchors: Vec<UnwrapAnchorEdit>,
    pub basis: Document,
    pub change: WrapSourceChange,
    pub selection: Vec<SourceSpan>,
    accepted: AcceptedLayout,
}

impl PreparedUnwrap {
    #[cfg(feature = "mcp")]
    pub(crate) fn layout_scale(&self) -> f64 {
        self.accepted.scale
    }

    pub(crate) fn matches_review(&self, current: &Self) -> bool {
        self.accepted == current.accepted
            && self.policy == current.policy
            && self.layout == current.layout
            && self.before == current.before
            && self.candidate.bounds == current.candidate.bounds
            && self.anchors == current.anchors
            && self.change.patches() == current.change.patches()
    }
}

fn checked_layout(
    session: &DesignerSession,
    selection: &[NodeId],
) -> Result<(AcceptedLayout, SelectionUnwrap), String> {
    if session.definition_scope().is_some() {
        return Err("Open the current document artboard in Select mode before unwrapping".into());
    }
    let accepted = AcceptedLayout::capture(session)?;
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
    Ok((accepted, layout))
}

pub(crate) fn can_keep_canvas_positions(session: &DesignerSession, wrapper: NodeId) -> bool {
    crate::workspace_tools::parent(session, wrapper)
        .ok()
        .is_some_and(|parent| {
            session
                .document()
                .ast()
                .node(parent)
                .is_some_and(|node| node.local_name() == "Canvas")
                && session
                    .preview
                    .visual(parent)
                    .is_some_and(|visual| visual.cast::<Canvas>().is_some())
                && !is_custom_panel(session, parent)
        })
}

#[cfg(feature = "mcp")]
pub(crate) fn policy_choices(
    session: &DesignerSession,
    selection: &[NodeId],
) -> Result<(NodeId, bool), String> {
    let (_, layout) = checked_layout(session, selection)?;
    Ok((
        layout.wrapper,
        can_keep_canvas_positions(session, layout.wrapper),
    ))
}

pub(crate) fn prepare(
    session: &DesignerSession,
    selection: &[NodeId],
    rsx: Option<RsxProjection<'_>>,
    policy: UnwrapPolicy,
    images: bool,
) -> Result<PreparedUnwrap, String> {
    let (accepted, layout) = checked_layout(session, selection)?;
    let document = session.document();
    if policy == UnwrapPolicy::KeepCanvasPositions
        && !can_keep_canvas_positions(session, layout.wrapper)
    {
        return Err("Keep Canvas Positions requires an authored Canvas parent".into());
    }
    let before = measured_artboard_bounds(session, &layout.children)?;
    for &(_, bounds) in &before {
        bounds.validate().map_err(|error| error.to_string())?;
    }
    let mut patches = layout.xaml_patches().to_vec();
    let mut basis = draft(document, patches.clone())?;
    let rsx = match rsx {
        Some(rsx) => Some(rsx),
        None => session
            .rust
            .as_ref()
            .map(|document| document.projection())
            .transpose()?,
    };
    let (attributes, anchors) = if policy == UnwrapPolicy::KeepCanvasPositions {
        let native = unwrap_canvas_geometry::plan(session, &layout, &basis)?;
        let rust = rsx
            .as_ref()
            .map(|projection| (projection.source(), projection));
        unwrap_canvas_source::plan(session, native, rust)?
    } else {
        (Vec::new(), Vec::new())
    };
    if !attributes.is_empty() {
        patches.extend(
            document
                .plan_attribute_patches(attributes.clone())
                .map_err(|error| error.to_string())?,
        );
        patches.sort_by_key(|patch| patch.span.start);
        basis = draft(document, patches.clone())?;
        if layout.children.iter().any(|&node| {
            basis
                .ast()
                .node(node)
                .is_none_or(|child| child.parent != Some(layout.container))
        }) {
            return Err("The Canvas edits changed the promoted controls' source identities".into());
        }
    }
    let (change, selection) = if let Some(rsx) = rsx {
        let edit =
            rsx.unwrap_layout_with_attributes(document, &basis, layout.wrapper, &attributes)?;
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
    let candidate =
        layout_candidate::compare_checked(session, &basis, &layout.children, images, |preview| {
            if policy == UnwrapPolicy::KeepCanvasPositions {
                unwrap_canvas_geometry::verify(session, &layout, preview)?;
            }
            Ok(())
        })?;
    Ok(PreparedUnwrap {
        layout,
        before,
        candidate,
        anchors,
        policy,
        basis,
        change,
        selection,
        accepted,
    })
}

fn draft(document: &Document, patches: Vec<TextPatch>) -> Result<Document, String> {
    let mut basis = document.snapshot_without_history();
    basis
        .apply_text_patches(document.revision(), "Unwrap container", patches)
        .map_err(|error| error.to_string())?;
    Ok(basis)
}

impl DesignerSession {
    pub(crate) fn commit_unwrap(&mut self, plan: PreparedUnwrap) -> Result<(), String> {
        self.ensure_writable().map_err(|error| error.to_string())?;
        if AcceptedLayout::capture(self)? != plan.accepted {
            return Err("The accepted layout changed. Review Unwrap Container again.".into());
        }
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

#[test]
fn unwrap_canvas_preserves_native_positions_and_authored_anchor_alias() {
    use ferroui_base::rendering::{testing::ManualRenderLoop, IRenderLoop};
    use ferroui_base::FerroLocator;
    use ferroui_controls::testing::{TestServices, UnitTestApplication};
    use ferroui_controls::{ContentControl, Control, Window};
    use std::{rc::Rc, sync::Arc};

    let _app = UnitTestApplication::start(TestServices::styled_window());
    let render_loop: Arc<dyn IRenderLoop> = ManualRenderLoop::new();
    FerroLocator::current_mutable()
        .bind::<Arc<dyn IRenderLoop>>()
        .to_constant(Rc::new(render_loop));
    let source = r#"<Canvas xmlns="https://github.com/ferroui" xmlns:c="clr-namespace:FerroUI.Controls">
  <StackPanel Canvas.Left="-20" Canvas.Top="44" Orientation="Horizontal" Spacing="6">
    <!-- Preserve the 🍃 child comment -->
    <Border Name="Lead" c:Canvas.Left="10" Margin="1,2,0,0" Width="80" Height="40" />
    <Border Name="Notes" Canvas.Right="20" Width="72" Height="30" />
  </StackPanel>
  <Border Name="Sibling" Canvas.Left="240" Width="80" Height="40" />
</Canvas>"#;
    let host = ContentControl::new();
    let mut session = DesignerSession::new(source, host.clone()).unwrap();
    let window = Window::new();
    window.set_width(640.0);
    window.set_height(420.0);
    window.set_content(Some(Control::boxed(host)));
    window.show();
    window.update_layout();
    session.refresh_runtime_mapping();

    let ast = session.document().ast();
    let [lead, notes] = ["Lead", "Notes"].map(|name| ast.find_name(name).unwrap());
    let wrapper = ast.node(lead).unwrap().parent.unwrap();
    let adopted = prepare(&session, &[wrapper], None, UnwrapPolicy::AdoptParent, false).unwrap();
    assert_ne!(adopted.before, adopted.candidate.bounds);
    let kept = prepare(
        &session,
        &[wrapper],
        None,
        UnwrapPolicy::KeepCanvasPositions,
        false,
    )
    .unwrap();
    assert_eq!(kept.before, kept.candidate.bounds);
    assert!(kept.anchors.iter().any(|edit| edit.node == lead
        && edit.property == "c:Canvas.Left"
        && edit.value.as_deref() == Some("-20")));
    assert!(kept
        .anchors
        .iter()
        .any(|edit| edit.node == notes && edit.property == "Canvas.Right" && edit.value.is_none()));
    assert_eq!(session.authored_source(), source);
    session.commit_unwrap(kept).unwrap();
    assert_eq!(session.selection(), &[lead, notes]);
    assert!(session
        .authored_source()
        .contains("<!-- Preserve the 🍃 child comment -->"));
    session.undo().unwrap();
    assert_eq!(session.authored_source(), source);
    window.close();
}
