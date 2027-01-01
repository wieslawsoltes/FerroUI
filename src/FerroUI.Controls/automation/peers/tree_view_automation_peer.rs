use super::{
    AutomationControlType, AutomationPeer, AutomationPeerImpl, ControlAutomationPeer, ControlAutomationPeerImpl,
    ItemsControlAutomationPeer, ItemsControlAutomationPeerImpl,
};
use crate::automation::provider::{ISelectionProvider, ProviderAdapter};
use crate::automation::SelectionPatternIdentifiers;
use crate::primitives::SelectingItemsControl;
use crate::{ItemsControl, SelectionMode, TreeView, TreeViewItem};
use ferroui_base::interactivity::{Interactive, RoutedEventArgs};
use ferroui_base::reactive::Subscription;
use ferroui_base::{ferro_class, instantiate, FerroObjectImpl, FerroObjectImplExt, Ref};
use std::cell::RefCell;
use std::rc::Rc;

/// An automation peer which represents a [`TreeView`].
#[repr(C)]
pub struct TreeViewAutomationPeer {
    base: ItemsControlAutomationPeer,
    /// The rows that opened or closed since the last layout, and what waits for the next one.
    toggled_rows: RefCell<Option<(Vec<Ref<TreeViewItem>>, Subscription)>>,
}

ferro_class!(TreeViewAutomationPeer: ItemsControlAutomationPeer);
ferroui_base::ferro_class_info!(TreeViewAutomationPeer { interfaces: [Rc<dyn ISelectionProvider> => ProviderAdapter::as_selection_provider] });

#[ferroui_base::ferro_override]
impl FerroObjectImpl for TreeViewAutomationPeer {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);

        // The tree view tells of its selection itself (`TreeView::raise_selection_changed`).
        for event in [TreeViewItem::expanded_event(), TreeViewItem::collapsed_event()] {
            let weak = this.to_ref().downgrade();
            this.tree_view().add_handler_with(
                &event,
                move |_, e: &RoutedEventArgs| {
                    if let Some(this) = weak.upgrade() {
                        this.row_toggled(e);
                    }
                },
                Interactive::DEFAULT_ROUTES,
                true,
            );
        }
    }
}
ferroui_base::ferro_impl_classes!(TreeViewAutomationPeer: ControlAutomationPeerImpl);
ferroui_base::ferro_impl_classes!(TreeViewAutomationPeer: ItemsControlAutomationPeerImpl);

ferroui_base::ferro_overrides! { impl AutomationPeerImpl for TreeViewAutomationPeer {
    fn get_automation_control_type_core(_this: &Self) -> AutomationControlType {
        AutomationControlType::Tree
    }
} }

impl ISelectionProvider for ProviderAdapter<TreeViewAutomationPeer> {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn can_select_multiple(&self) -> bool {
        self.0.tree_view().selection_mode().contains(SelectionMode::MULTIPLE)
    }

    fn is_selection_required(&self) -> bool {
        false
    }

    fn get_selection(&self) -> Vec<Ref<AutomationPeer>> {
        self.0.selected_rows()
    }
}

impl TreeViewAutomationPeer {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct(owner: &TreeView) -> Self {
        Self { base: ItemsControlAutomationPeer::construct(owner), toggled_rows: RefCell::new(None) }
    }

    /// Initializes a new peer of `owner`.
    pub fn new(owner: &TreeView) -> Ref<Self> {
        instantiate(Self::construct(owner))
    }

    fn tree_view(&self) -> Ref<TreeView> {
        ControlAutomationPeer::owner(self).cast().expect("The owner of the peer is a tree view.")
    }

    /// The peers of the selected rows that show, in the order of the tree. The tree is walked once: a search for each item would walk it again.
    fn selected_rows(&self) -> Vec<Ref<AutomationPeer>> {
        let owner = self.tree_view();
        if owner.selected_items().count() == 0 {
            return Vec::new();
        }
        let rows = owner.get_realized_tree_containers();
        let selected = rows.iter().filter(|row| SelectingItemsControl::get_is_selected(row) && row.is_effectively_visible());
        selected.map(|row| self.get_or_create(row)).collect()
    }

    pub(crate) fn raise_selection_changed(&self) {
        self.raise_property_changed_event(SelectionPatternIdentifiers::selection_property(), None, None);
    }

    /// A row opened or closed: which selected rows show changes with it. The rows below one that opens for the first time are there after
    /// the next layout.
    fn row_toggled(&self, e: &RoutedEventArgs) {
        let owner = self.tree_view();
        let Some(row) = e.source().and_then(|source| source.cast::<TreeViewItem>()) else { return };
        if owner.selected_items().count() == 0 || !row.tree_view_owner().is_some_and(|tree| tree.ptr_eq(&owner)) {
            return;
        }
        if let Some((rows, _)) = &mut *self.toggled_rows.borrow_mut() {
            rows.push(row);
            return;
        }
        let weak = self.to_ref().downgrade();
        let laid_out = owner.layout_updated(move || {
            if let Some(this) = weak.upgrade() {
                this.toggled_rows_laid_out();
            }
        });
        *self.toggled_rows.borrow_mut() = Some((vec![row], laid_out));
    }

    fn toggled_rows_laid_out(&self) {
        let Some((rows, laid_out)) = self.toggled_rows.take() else { return };
        laid_out.dispose();
        if rows.iter().any(|row| has_selected_descendant(row)) {
            self.raise_selection_changed();
        }
    }
}

fn has_selected_descendant(parent: &ItemsControl) -> bool {
    parent.get_realized_containers().iter().any(|child| {
        SelectingItemsControl::get_is_selected(child) || child.downcast_ref::<ItemsControl>().is_some_and(has_selected_descendant)
    })
}
