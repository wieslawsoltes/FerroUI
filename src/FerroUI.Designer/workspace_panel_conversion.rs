//! Review a genuinely rendered panel replacement before committing the source change.
use super::layout_review::{LayoutReview, ReviewGeometry};
use super::{DesignerSession, DesignerWorkspace, Dispatcher, DispatcherPriority, Rc};
use crate::panel_conversion::PreparedPanelConversion;
use ferroui_controls::{Button, MenuItem, PlacementMode};
use ferroui_designer_core::{Ast, NodeId};
use ferroui_designer_tools::supports_panel_conversion;
use std::sync::Arc;

const TARGETS: [(&str, &str); 4] = [
    ("ConvertToStackPanel", "StackPanel"),
    ("ConvertToReversibleStackPanel", "ReversibleStackPanel"),
    ("ConvertToWrapPanel", "WrapPanel"),
    ("ConvertToFlexPanel", "FlexPanel"),
];

impl DesignerWorkspace {
    pub(super) fn connect_panel_conversion(self: &Rc<Self>) {
        for (command, target) in TARGETS {
            let workspace = Rc::downgrade(self);
            self.root
                .get_control::<MenuItem>(command)
                .click(move |_, _| {
                    if let Some(workspace) = workspace.upgrade() {
                        workspace.report(workspace.queue_panel_conversion(target));
                    }
                });
        }
    }

    pub(super) fn refresh_panel_conversion(&self, session: &DesignerSession, enabled: bool) {
        let panel = selected_panel(session).filter(|_| enabled);
        self.root
            .get_control::<MenuItem>("ConvertPanelType")
            .set_is_enabled(panel.is_some());
        for (command, target) in TARGETS {
            self.root
                .get_control::<MenuItem>(command)
                .set_is_enabled(panel.is_some_and(|(_, source)| source != target));
        }
    }

    fn queue_panel_conversion(self: &Rc<Self>, target: &'static str) -> Result<(), String> {
        self.ensure_selection_layout_workspace()?;
        let accepted = {
            let session = self.session.borrow();
            let (panel, source) = selected_panel(&session)
                .filter(|_| session.can_manipulate())
                .ok_or("Select one authored flow panel in the current preview")?;
            if source == target {
                return Err("The selected panel already uses this type".into());
            }
            ConversionContext {
                panel,
                generation: session.generation(),
                ast: session.document().ast_snapshot(),
            }
        };
        let workspace = Rc::downgrade(self);
        Dispatcher::ui_thread().post_local(
            move || {
                if let Some(workspace) = workspace.upgrade() {
                    workspace.report(workspace.show_panel_conversion(accepted, target));
                }
            },
            DispatcherPriority::NORMAL,
        );
        Ok(())
    }

    fn show_panel_conversion(
        self: &Rc<Self>,
        accepted: ConversionContext,
        target: &'static str,
    ) -> Result<(), String> {
        let mut plan = {
            let session = self.session.borrow();
            accepted.check(self, &session)?;
            session.review_panel_conversion(accepted.panel, target, None, true)?
        };
        let review = presentation(&mut plan)?;
        let anchor = self.root.get_control::<Button>("ArrangeSelection");
        self.show_layout_review(&anchor, PlacementMode::Top, review, move |workspace| {
            let result = accepted.apply(workspace, &plan);
            if let Err(message) = &result {
                workspace.status.set_text(Some(message));
            }
            result
        })
    }
}

struct ConversionContext {
    panel: NodeId,
    generation: u64,
    ast: Arc<Ast>,
}

impl ConversionContext {
    fn check(
        &self,
        workspace: &DesignerWorkspace,
        session: &DesignerSession,
    ) -> Result<(), String> {
        workspace.ensure_selection_layout_workspace()?;
        if !session.can_manipulate()
            || session.selection() != [self.panel]
            || session.generation() != self.generation
            || !Arc::ptr_eq(&session.document().ast_snapshot(), &self.ast)
        {
            return Err("The layout changed. Reopen Convert panel type to review it again.".into());
        }
        Ok(())
    }

    fn apply(
        &self,
        workspace: &DesignerWorkspace,
        reviewed: &PreparedPanelConversion,
    ) -> Result<(), String> {
        let mut session = workspace.session.borrow_mut();
        self.check(workspace, &session)?;
        let current = session.review_panel_conversion(self.panel, &reviewed.target, None, false)?;
        if !reviewed.matches_review(&current) {
            return Err(
                "The measured layout changed. Reopen Convert panel type to review it again.".into(),
            );
        }
        session.commit_panel_conversion(current)
    }
}

fn selected_panel(session: &DesignerSession) -> Option<(NodeId, &str)> {
    let &[panel] = session.selection() else {
        return None;
    };
    let source = session.document().ast().node(panel)?.local_name();
    let visual = session.preview.visual(panel)?;
    (supports_panel_conversion(source) && visual.get_type().name() == source)
        .then_some((panel, source))
}

fn presentation(plan: &mut PreparedPanelConversion) -> Result<LayoutReview, String> {
    let mut summary = format!("{} → {}", plan.source_type, plan.target);
    if plan.panel_label != plan.source_type {
        summary = format!("{} · {summary}", plan.panel_label);
    }
    let changes = plan
        .changes
        .iter()
        .map(|change| {
            format!(
                "{} {} → {}",
                change.property,
                change.before.as_deref().unwrap_or("Unset"),
                change.after.as_deref().unwrap_or("Unset")
            )
        })
        .collect::<Vec<_>>()
        .join(" · ");
    Ok(LayoutReview {
        title: "Review panel conversion",
        summary,
        detail: (!changes.is_empty()).then(|| format!("Property changes · {changes}")),
        images: plan
            .images
            .take()
            .ok_or("The native comparison is unavailable")?,
        geometry: plan
            .items
            .iter()
            .map(|item| ReviewGeometry {
                label: item.label.clone(),
                before: item.before,
                after: item.after,
            })
            .collect(),
        geometry_label: "Positions and sizes",
        apply_label: "Apply panel conversion",
        writable: true,
    })
}
