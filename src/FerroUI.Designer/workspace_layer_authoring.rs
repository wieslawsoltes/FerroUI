//! Source-backed layer commands beside Studio's preview-only layer controls.
use super::super::{DesignerSession, DesignerWorkspace, Rc};
use crate::layer_authoring::{apply, inspect, Action, Item, Model};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Button, MenuFlyout, MenuItem, ToolTip};
use std::cell::Cell;

const ACTIONS: [(&str, Action); 6] = [
    ("LayerApplicationShow", Action::Show),
    ("LayerApplicationHide", Action::Hide),
    ("LayerRaiseZIndex", Action::Raise),
    ("LayerLowerZIndex", Action::Lower),
    ("LayerFrontZIndex", Action::Front),
    ("LayerBackZIndex", Action::Back),
];

impl DesignerWorkspace {
    pub(super) fn connect_authored_layer_commands(self: &Rc<Self>) {
        let accepted = Rc::new(Cell::new(None));
        if let Some(menu) = self
            .root
            .get_control::<Button>("LayerActions")
            .flyout()
            .and_then(|flyout| flyout.cast::<MenuFlyout>())
        {
            let workspace = Rc::downgrade(self);
            let accepted = accepted.clone();
            menu.opening(move |_| {
                if let Some(workspace) = workspace.upgrade() {
                    let session = workspace.session.borrow();
                    workspace.refresh_authored_layer_commands(&session);
                    accepted.set(Some((session.instance_id, session.generation())));
                }
            })
            .detach();
        }
        for (name, action) in ACTIONS {
            let workspace = Rc::downgrade(self);
            let accepted = accepted.clone();
            self.root.get_control::<MenuItem>(name).click(move |_, _| {
                if let Some(workspace) = workspace.upgrade() {
                    workspace.report(workspace.author_layer(action, accepted.get()));
                }
            });
        }
    }

    pub(super) fn refresh_authored_layer_commands(&self, session: &DesignerSession) {
        let result = self.authored_layer_model(session);
        let status_item = self.root.get_control::<MenuItem>("LayerAuthoredStatus");
        status_item.set_is_visible(result.as_ref().is_ok_and(|model| !model.items.is_empty()));
        let status = result.as_ref().map(|model| selection_status(&model.items));
        if let Ok((text, detail)) = &status {
            status_item.set_header(Some(Rc::new(text.clone())));
            describe(&status_item, Some(detail));
        }
        for name in ["LayerApplicationVisibility", "LayerAuthoredStacking"] {
            let item = self.root.get_control::<MenuItem>(name);
            item.set_is_enabled(result.is_ok());
            let detail = match &status {
                Ok((_, detail)) => Some(detail.as_str()),
                Err(error) => Some(error.as_str()),
            };
            describe(&item, detail);
        }
        for (name, action) in ACTIONS {
            let item = self.root.get_control::<MenuItem>(name);
            let available = result.as_ref().map_err(String::as_str).and_then(|model| {
                model
                    .actions
                    .iter()
                    .find(|availability| availability.id == action)
                    .ok_or("This action is unavailable for the selection")
            });
            let (enabled, detail) = match available {
                Ok(availability) if availability.reason.is_none() => (
                    true,
                    availability
                        .changes
                        .iter()
                        .map(|change| {
                            format!("{} · {} = {}", change.label, change.property, change.value)
                        })
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
                Ok(availability) => (false, availability.reason.clone().unwrap_or_default()),
                Err(error) => (false, error.to_owned()),
            };
            item.set_is_enabled(enabled);
            describe(&item, Some(&detail));
        }
    }

    fn authored_layer_model(&self, session: &DesignerSession) -> Result<Model, String> {
        self.ensure_selection_layout_workspace()?;
        inspect(session, session.selection(), None)
    }

    fn author_layer(
        self: &Rc<Self>,
        action: Action,
        accepted: Option<(u64, u64)>,
    ) -> Result<(), String> {
        self.ensure_selection_layout_workspace()?;
        {
            let mut session = self.session.borrow_mut();
            if accepted != Some((session.instance_id, session.generation())) {
                return Err("The layer selection changed. Open Layer actions again.".into());
            }
            let selection = session.selection().to_vec();
            apply(&mut session, &selection, action)?;
        }
        self.refresh(true);
        Ok(())
    }
}

fn describe(item: &MenuItem, detail: Option<&str>) {
    ToolTip::set_show_on_disabled(item, true);
    ToolTip::set_tip(item, detail.map(|detail| Rc::new(detail.to_owned()) as _));
    AutomationProperties::set_help_text(item, detail);
}

fn selection_status(items: &[Item]) -> (String, String) {
    if let [item] = items {
        let text = if item.visibility.visible {
            "Visible in application"
        } else if item.visibility.local_visible && item.visibility.hidden_by_ancestor {
            "Hidden by an ancestor"
        } else {
            "Hidden in application"
        };
        let mut detail = vec![format!("{} · {text}", item.label)];
        if let Some(authored) = &item.visibility.authored {
            detail.push(format!("Authored IsVisible = {authored}"));
        }
        detail.push(format!("ZIndex {}", item.z_index));
        if let Some(reason) = &item.visibility.reason {
            detail.push(reason.clone());
        }
        for (active, description) in [
            (item.design.hidden, "Hidden in preview"),
            (item.design.locked, "Locked in preview"),
            (item.design.outside_isolation, "Outside isolation"),
            (item.clipped == Some(true), "Clipped"),
            (item.obscured == Some(true), "Center covered"),
        ] {
            if active {
                detail.push(description.into());
            }
        }
        return (text.into(), detail.join(" · "));
    }
    let visible = items.iter().filter(|item| item.visibility.visible).count();
    let text = format!("{visible} of {} visible in application", items.len());
    let mut detail = vec![text.clone()];
    for (count, label) in [
        (
            items.iter().filter(|item| item.design.hidden).count(),
            "hidden in preview",
        ),
        (
            items.iter().filter(|item| item.design.locked).count(),
            "locked in preview",
        ),
        (
            items
                .iter()
                .filter(|item| item.design.outside_isolation)
                .count(),
            "outside isolation",
        ),
        (
            items
                .iter()
                .filter(|item| item.clipped == Some(true))
                .count(),
            "clipped",
        ),
        (
            items
                .iter()
                .filter(|item| item.obscured == Some(true))
                .count(),
            "with centers covered",
        ),
    ] {
        if count > 0 {
            detail.push(format!("{count} {label}"));
        }
    }
    (text, detail.join(" · "))
}
