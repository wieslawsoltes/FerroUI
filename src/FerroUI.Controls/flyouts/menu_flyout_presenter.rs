use crate::platform::{DefaultMenuInteractionHandler, IMenuInteractionHandler};
use crate::primitives::{Popup, SelectingItemsControlImpl, TemplatedControlImpl};
use crate::{ControlImpl, ItemsControlImpl, MenuBase, MenuBaseImpl, MenuItem};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StyledElement,
    StyledElementImpl, VisualImpl, VisualImplExt, VisualTreeAttachmentEventArgs,
};
use ferroui_base::ferro_property;
use std::rc::Rc;

/// The control that hosts the items of a menu flyout.
#[repr(C)]
pub struct MenuFlyoutPresenter {
    base: MenuBase,
    /// The system backdrop of the presenter (winui-materials.md).
    element_backdrop: crate::media::ElementSystemBackdrop,
}

ferro_class!(MenuFlyoutPresenter: MenuBase);
ferro_class_info!(MenuFlyoutPresenter { new: MenuFlyoutPresenter::new });

ferro_impl_classes!(
    MenuFlyoutPresenter: StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl,
    TemplatedControlImpl,
    ItemsControlImpl,
    SelectingItemsControlImpl
);

ferroui_base::ferro_overrides! { impl FerroObjectImpl for MenuFlyoutPresenter {
    // What the handler below compares with. A name added to the handler is added here.
    binding_reactions: |property| matches!(property.name(), "SystemBackdrop").into();

    fn on_property_changed(this: &Self, change: &ferroui_base::FerroPropertyChangedEventArgs<'_>) {
        <Self as ferroui_base::FerroObjectImplExt>::parent_on_property_changed(this, change);
        if change.property() == Self::system_backdrop_property().as_property() && this.is_attached_to_visual_tree() {
            this.element_backdrop.connect(this, this.system_backdrop());
        }
    }
} }

#[ferroui_base::ferro_override]
impl VisualImpl for MenuFlyoutPresenter {
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        this.element_backdrop.connect(this, this.system_backdrop());
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree(this, e);
        this.element_backdrop.disconnect();

        let children = StyledElement::logical_children(this).to_vec();
        for i in children {
            if let Some(menu_item) = i.cast::<MenuItem>() {
                menu_item.set_is_sub_menu_open(false);
            }
        }
    }
}

ferroui_base::ferro_properties! { impl MenuFlyoutPresenter {
    ferro_property!(
        /// Defines the `SystemBackdrop` property.
        pub fn system_backdrop_property() -> ferroui_base::StyledProperty<Option<Ref<crate::media::SystemBackdrop>>> {
            ferroui_base::FerroProperty::register::<MenuFlyoutPresenter, _>("SystemBackdrop", None)
        }
    );
} }

#[ferroui_base::ferro_override]
impl MenuBaseImpl for MenuFlyoutPresenter {
    fn close(this: &Self) {
        // The default menu interaction handler calls this
        let host = this.find_logical_ancestor_of_type::<Popup>(false);
        if let Some(host) = host {
            this.set_selected_index(-1);
            host.set_is_open(false);
        }
    }

    fn open(_this: &Self) {
        ferroui_base::refuse!(NotSupported, return, "Use MenuFlyout.ShowAt(Control) instead");
    }
}

impl MenuFlyoutPresenter {
    /// Creates the class data of a presenter that uses the default menu
    /// interaction handler of context menus; see
    /// [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self::construct_with(DefaultMenuInteractionHandler::new(true))
    }

    /// Creates the class data of a presenter that uses
    /// `menu_interaction_handler`.
    #[ferroui_base::constructor]
    pub fn construct_with(menu_interaction_handler: Rc<dyn IMenuInteractionHandler>) -> Self {
        Self {
            base: MenuBase::construct_with(menu_interaction_handler),
            element_backdrop: Default::default(),
        }
    }

    /// `SystemBackdrop` (WinUI `MenuFlyoutPresenter.SystemBackdrop`): the
    /// system backdrop drawn as the background of the presenter.
    pub fn system_backdrop(&self) -> Option<Ref<crate::media::SystemBackdrop>> {
        self.get_value(Self::system_backdrop_property())
    }

    pub fn set_system_backdrop(&self, value: Option<Ref<crate::media::SystemBackdrop>>) {
        self.set_value(Self::system_backdrop_property(), value)
    }

    /// Creates a menu flyout presenter.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Creates a menu flyout presenter that uses `menu_interaction_handler`.
    pub fn with_interaction_handler(menu_interaction_handler: Rc<dyn IMenuInteractionHandler>) -> Ref<Self> {
        instantiate!(Self::construct_with(menu_interaction_handler))
    }
}
