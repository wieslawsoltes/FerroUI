//! Discoverable selection layout commands use the session's native planners.
use super::*;
use crate::selection_unwrap::{can_keep_canvas_positions, UnwrapPolicy};
use crate::{LayoutMatch, LayoutReset, WrapKind};
use ferroui_controls::MenuItem;

impl DesignerWorkspace {
    /// Remove the selected controls' local layout values in one source transaction.
    pub fn reset_selection_layout(self: &Rc<Self>, reset: LayoutReset) -> Result<(), String> {
        self.ensure_selection_layout_workspace()?;
        self.session.borrow_mut().reset_selection_layout(reset)?;
        self.refresh(true);
        Ok(())
    }

    /// Match the first selected control's native dimensions through the active layout adapters.
    pub fn match_selection_size(self: &Rc<Self>, mode: LayoutMatch) -> Result<(), String> {
        self.ensure_selection_layout_workspace()?;
        self.session.borrow_mut().match_selection_size(mode)?;
        self.refresh(true);
        Ok(())
    }

    /// Wrap the selection through the same authored operation as the editor and MCP.
    pub fn wrap_selection(self: &Rc<Self>, kind: WrapKind) -> Result<(), String> {
        self.ensure_selection_layout_workspace()?;
        self.session.borrow_mut().wrap_selection(kind)?;
        self.refresh(true);
        Ok(())
    }

    pub(super) fn ensure_selection_layout_workspace(&self) -> Result<(), String> {
        if self.pending_source.get() {
            return Err("Apply or cancel the XAML draft before changing layout".into());
        }
        if self.runtime_selection.get().is_some() {
            return Err("Select authored control layers to change their layout".into());
        }
        Ok(())
    }

    pub(super) fn connect_selection_layout(self: &Rc<Self>) {
        for (name, reset) in reset_commands() {
            let weak = Rc::downgrade(self);
            self.root.get_control::<MenuItem>(name).click(move |_, _| {
                if let Some(workspace) = weak.upgrade() {
                    workspace.report(workspace.reset_selection_layout(reset));
                }
            });
        }
        for (name, mode) in match_commands() {
            let weak = Rc::downgrade(self);
            self.root.get_control::<MenuItem>(name).click(move |_, _| {
                if let Some(workspace) = weak.upgrade() {
                    workspace.report(workspace.match_selection_size(mode));
                }
            });
        }
        for (name, kind) in wrap_commands() {
            let weak = Rc::downgrade(self);
            self.root.get_control::<MenuItem>(name).click(move |_, _| {
                if let Some(workspace) = weak.upgrade() {
                    workspace.report(workspace.wrap_selection(kind));
                }
            });
        }
        for (name, policy) in unwrap_commands() {
            let weak = Rc::downgrade(self);
            self.root.get_control::<MenuItem>(name).click(move |_, _| {
                if let Some(workspace) = weak.upgrade() {
                    workspace.schedule_unwrap_review(policy);
                }
            });
        }
        self.connect_panel_conversion();
    }

    pub(super) fn refresh_selection_layout(&self) {
        let session = self.session.borrow();
        let enabled = self.ensure_selection_layout_workspace().is_ok()
            && session.can_manipulate()
            && !session.selection().is_empty()
            && session.selection().iter().all(|node| {
                session.ensure_layer_manipulable(*node).is_ok()
                    && session.preview.visual(*node).is_some()
            });
        self.root
            .get_control::<MenuItem>("LayoutResetMenu")
            .set_is_enabled(enabled);
        self.root
            .get_control::<MenuItem>("LayoutMatchMenu")
            .set_is_enabled(enabled && session.selection().len() > 1);
        for (name, _) in reset_commands() {
            self.root
                .get_control::<MenuItem>(name)
                .set_is_enabled(enabled);
        }
        for (name, _) in match_commands() {
            self.root
                .get_control::<MenuItem>(name)
                .set_is_enabled(enabled && session.selection().len() > 1);
        }
        let wrapping = if enabled {
            crate::selection_wrap::WrapContext::new(&session, None).ok()
        } else {
            None
        };
        let mut can_wrap = false;
        for (name, kind) in wrap_commands() {
            let available = wrapping.as_ref().is_some_and(|context| context.layout(kind).is_ok());
            can_wrap |= available;
            self.root.get_control::<MenuItem>(name).set_is_enabled(available);
        }
        self.root.get_control::<MenuItem>("LayoutWrapMenu").set_is_enabled(can_wrap);
        let ast = session.document().ast();
        let can_unwrap = enabled && session.selection().len() == 1
            && ast.node(session.selection()[0]).is_some_and(|node| {
                node.parent.is_some() && !node.children.is_empty()
                    && ferroui_designer_tools::supports_layout_unwrap_wrapper(node.local_name())
            });
        self.root.get_control::<MenuItem>("UnwrapContainer").set_is_enabled(can_unwrap);
        for (name, policy) in unwrap_commands() {
            let available = can_unwrap && (policy == UnwrapPolicy::AdoptParent
                || can_keep_canvas_positions(&session, session.selection()[0]));
            self.root.get_control::<MenuItem>(name).set_is_enabled(available);
        }
        self.refresh_panel_conversion(&session, enabled);
    }
}

fn unwrap_commands() -> [(&'static str, UnwrapPolicy); 2] {
    [
        ("UnwrapAdoptParent", UnwrapPolicy::AdoptParent),
        ("UnwrapKeepCanvasPositions", UnwrapPolicy::KeepCanvasPositions),
    ]
}

fn reset_commands() -> [(&'static str, LayoutReset); 6] {
    [
        ("LayoutResetMargin", LayoutReset::Margin),
        ("LayoutResetAlignment", LayoutReset::Alignment),
        ("LayoutResetWidth", LayoutReset::Width),
        ("LayoutResetHeight", LayoutReset::Height),
        ("LayoutResetSize", LayoutReset::Size),
        ("LayoutResetAll", LayoutReset::All),
    ]
}

fn match_commands() -> [(&'static str, LayoutMatch); 3] {
    [
        ("LayoutMatchWidth", LayoutMatch::Width),
        ("LayoutMatchHeight", LayoutMatch::Height),
        ("LayoutMatchSize", LayoutMatch::Size),
    ]
}

fn wrap_commands() -> [(&'static str, WrapKind); 6] {
    [
        ("WrapVerticalStack", WrapKind::VerticalStack),
        ("WrapHorizontalStack", WrapKind::HorizontalStack),
        ("WrapFlowPanel", WrapKind::WrapPanel),
        ("WrapGrid", WrapKind::Grid),
        ("WrapCanvas", WrapKind::Canvas),
        ("WrapBorder", WrapKind::Border),
    ]
}
