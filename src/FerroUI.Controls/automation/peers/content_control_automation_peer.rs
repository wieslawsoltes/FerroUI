use super::{
    content_display_name, AutomationControlType, AutomationPeerImpl, AutomationPeerImplExt, ControlAutomationPeer,
    ControlAutomationPeerImpl,
};
use crate::primitives::AccessText;
use crate::{ContentControl, Control, TextBlock};
use ferroui_base::{ferro_class, FerroObjectImpl, Ref, StyledElement};

/// An automation peer which represents a [`ContentControl`].
#[repr(C)]
pub struct ContentControlAutomationPeer {
    base: ControlAutomationPeer,
}

ferro_class!(ContentControlAutomationPeer: ControlAutomationPeer);
ferroui_base::ferro_class_info!(ContentControlAutomationPeer {});

impl FerroObjectImpl for ContentControlAutomationPeer {}
impl ControlAutomationPeerImpl for ContentControlAutomationPeer {}

impl AutomationPeerImpl for ContentControlAutomationPeer {
    fn get_automation_control_type_core(_this: &Self) -> AutomationControlType {
        AutomationControlType::Pane
    }

    fn get_name_core(this: &Self) -> Option<String> {
        let result = Self::parent_get_name_core(this);

        if !is_null_or_white_space(&result) {
            result
        } else {
            let owner = this.owner();
            // The presenter is read once: the access key check below asks it again.
            let presenter = owner.presenter();
            let child_control = presenter.as_ref().and_then(|presenter| presenter.child());
            let child_peer = child_control.as_ref().map(|child| ControlAutomationPeer::create_peer_for_element(child));
            let child_name = child_control
                .as_ref()
                .and_then(|child| child.cast_ref::<TextBlock>())
                .and_then(|text_block| AccessText::automation_text(text_block))
                .or_else(|| child_peer.map(|peer| peer.get_name()));

            if !is_null_or_white_space(&child_name) {
                return child_name;
            }

            // The content is read once for both cases.
            let content = owner.content();
            if let Some(content) = content.as_ref().and_then(Control::from_boxed) {
                // A control displays as its type name, so use the first text it shows instead.
                first_text(&content)
            } else {
                let name = content.and_then(|content| content_display_name(&content));
                // A presenter that recognizes access keys shows text content through an
                // `AccessText`, which hides the marker (#1509).
                if presenter.is_some_and(|presenter| presenter.recognizes_access_key()) {
                    AccessText::remove_access_key_marker(name.as_deref())
                } else {
                    name
                }
            }
        }
    }

    fn get_help_text_core(this: &Self) -> Option<String> {
        let child_control = this.owner().presenter().and_then(|presenter| presenter.child());
        let child_peer = child_control.as_ref().map(|child| ControlAutomationPeer::create_peer_for_element(child));

        Self::parent_get_help_text_core(this).or_else(|| child_peer.map(|peer| peer.get_help_text()))
    }

    fn is_content_element_core(_this: &Self) -> bool {
        false
    }

    fn is_control_element_core(_this: &Self) -> bool {
        false
    }
}

/// The first text that a text block shows in `logical` and its logical descendants, depth first.
// Recursive and out of line: the walk reads the children of each element from its snapshot,
// without an iterator that keeps a stack of them.
#[inline(never)]
fn first_text(logical: &StyledElement) -> Option<String> {
    let text = logical.downcast_ref::<TextBlock>().and_then(TextBlock::text);
    if !is_null_or_white_space(&text) {
        return text;
    }
    logical.logical_children_snapshot()?.iter().find_map(|child| first_text(child))
}

fn is_null_or_white_space(value: &Option<String>) -> bool {
    value.as_deref().is_none_or(|value| value.chars().all(char::is_whitespace))
}

impl ContentControlAutomationPeer {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    /// The class has no public constructor: it is the base of the peers of
    /// the content control classes.
    pub fn construct(owner: &ContentControl) -> Self {
        Self { base: ControlAutomationPeer::construct(owner) }
    }

    /// Gets the owning content control.
    pub fn owner(&self) -> Ref<ContentControl> {
        ControlAutomationPeer::owner(self).cast().expect("The owner of the peer is a content control.")
    }
}
