use super::i_node_info_provider::{INodeInfoProvider, NodeActionArguments, NodeActionError};
use super::node_info::{NodeInfo, ACTION_SELECT};
use super::node_info_provider::NodeInfoProvider;
use crate::explore_by_touch_helper::IVirtualViewOwner;
use ferroui_accessibility_contracts::{IAccessibilityNode, ISelectionItemPattern};
use std::rc::{Rc, Weak};

pub(crate) struct SelectionItemNodeInfoProvider {
    base: NodeInfoProvider<dyn ISelectionItemPattern>,
}

impl SelectionItemNodeInfoProvider {
    pub(crate) fn new(owner: Weak<dyn IVirtualViewOwner>, node: Rc<dyn IAccessibilityNode>, virtual_view_id: i32) -> Self {
        Self { base: NodeInfoProvider::new(owner, node, virtual_view_id, IAccessibilityNode::as_selection_item, None) }
    }
}

impl INodeInfoProvider for SelectionItemNodeInfoProvider {
    fn virtual_view_id(&self) -> i32 {
        self.base.virtual_view_id()
    }

    fn perform_node_action(&self, action: i32, _arguments: Option<&NodeActionArguments>) -> Result<bool, NodeActionError> {
        let provider = self.base.get_provider()?;
        match action {
            ACTION_SELECT => {
                provider.select()?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn populate_node_info(&self, node_info: &mut NodeInfo) -> Result<(), NodeActionError> {
        node_info.add_action(ACTION_SELECT);

        let provider = self.base.get_provider()?;
        node_info.selected = provider.is_selected();
        Ok(())
    }
}
