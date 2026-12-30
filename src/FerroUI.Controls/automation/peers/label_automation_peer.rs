use super::{
    AutomationControlType, AutomationPeerImpl, AutomationPeerImplExt, ControlAutomationPeer, ControlAutomationPeerImpl,
};
use crate::primitives::AccessText;
use crate::Label;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::{ferro_class, instantiate, FerroObjectImpl, Ref};
use std::borrow::Cow;

/// An automation peer which represents a [`Label`].
#[repr(C)]
pub struct LabelAutomationPeer {
    base: ControlAutomationPeer,
}

ferro_class!(LabelAutomationPeer: ControlAutomationPeer);
ferroui_base::ferro_class_info!(LabelAutomationPeer {});

#[ferroui_base::ferro_override]
impl FerroObjectImpl for LabelAutomationPeer {}
ferroui_base::ferro_impl_classes!(LabelAutomationPeer: ControlAutomationPeerImpl);

ferroui_base::ferro_overrides! { impl AutomationPeerImpl for LabelAutomationPeer {
    fn get_class_name_core(_this: &Self) -> String {
        "Text".to_owned()
    }

    fn get_automation_control_type_core(_this: &Self) -> AutomationControlType {
        AutomationControlType::Text
    }

    fn get_name_core(this: &Self) -> Option<String> {
        let owner = ControlAutomationPeer::owner(this).cast::<Label>().expect("The owner of the peer is a label.");
        let content = owner.content().and_then(|content| ValueTypes::text_of(&*content).map(Cow::into_owned));

        match content {
            Some(content) if !content.is_empty() => {
                Some(AccessText::remove_access_key_marker(Some(&content)).unwrap_or_default())
            }
            _ => Self::parent_get_name_core(this),
        }
    }
} }

impl LabelAutomationPeer {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct(owner: &Label) -> Self {
        Self { base: ControlAutomationPeer::construct(owner) }
    }

    /// Initializes a new peer of `owner`.
    pub fn new(owner: &Label) -> Ref<Self> {
        instantiate(Self::construct(owner))
    }
}
