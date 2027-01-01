use super::{
    Flyout, FlyoutBaseImpl, MenuFlyoutPresenter, PopupFlyoutBase, PopupFlyoutBaseImpl, PopupFlyoutBaseImplExt,
};
use crate::item_collection::{ItemCollection, ItemCollectionList};
use crate::items_source::ItemsSource;
use crate::templates::{ContentOnDemand, IContentOnDemand, IDataTemplate};
use crate::platform_menu::MenuAnchor;
use crate::{Control, ItemsControl};
use ferroui_base::controls::Classes;
use ferroui_base::styling::ControlTheme;
use ferroui_base::utilities::CancelEventArgs;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl,
    FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Nullable, Rect, Ref, StyledElement, StyledProperty,
};
use std::cell::OnceCell;
use std::rc::Rc;

/// A flyout that displays a menu.
#[repr(C)]
pub struct MenuFlyout {
    base: PopupFlyoutBase,
    items: ItemCollection,
    /// The items as the items source of the presenter.
    presenter_items_source: ItemsSource,
    classes: OnceCell<Classes>,
    /// The items a document leaves for the first reader of `items`.
    content: ContentOnDemand,
}

ferro_class!(MenuFlyout: PopupFlyoutBase);
ferro_class_info!(MenuFlyout {
    new: MenuFlyout::new,
    markup: {
        content: Items,
        properties: [
            Items: ItemCollection { get: MenuFlyout::items } [ContentOnDemand],
        ],
    },
});
ferro_impl_classes!(MenuFlyout: FlyoutBaseImpl);

#[ferroui_base::ferro_override]
impl FerroObjectImpl for MenuFlyout {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);

        if change.property() == Self::items_source_property().as_property() {
            this.items().set_items_source(change.get_new_value::<Option<ItemsSource>>());
        }
    }
}

impl IContentOnDemand for MenuFlyout {
    fn content_on_demand(&self) -> &ContentOnDemand {
        &self.content
    }

    fn withdraw_content(&self) {
        if !self.items.is_read_only() {
            self.items.clear();
        }
    }
}

#[ferroui_base::ferro_override]
impl PopupFlyoutBaseImpl for MenuFlyout {
    fn create_presenter(this: &Self) -> Ref<Control> {
        ContentOnDemand::add_to(this);
        let presenter = MenuFlyoutPresenter::new();
        presenter.set_items_source(Some(this.presenter_items_source.clone()));
        presenter.bind_indexer(
            &ItemsControl::item_template_property().bind(),
            &this.indexer(&Self::item_template_property().bind()),
        );
        presenter.bind_indexer(
            &ItemsControl::item_container_theme_property().bind(),
            &this.indexer(&Self::item_container_theme_property().bind()),
        );
        presenter.upcast()
    }

    fn on_opening(this: &Self, args: &CancelEventArgs) {
        if let Some(presenter) = this.popup().child() {
            if let Some(classes) = this.classes.get() {
                PopupFlyoutBase::set_presenter_classes(Some(&presenter), classes);
            }

            if let Some(theme) = this.flyout_presenter_theme() {
                presenter.set_value(StyledElement::theme_property(), Some(theme));
            }
        }

        // The menu of the platform raised `Opening` for this showing before it handed it back
        // (#1857); the drawn menu does not raise it again.
        if crate::platform_menu::PlatformMenu::take_opening_raised(this) {
            return;
        }
        Self::parent_on_opening(this, args);
    }

    fn show_at_core(this: &Self, placement_target: &Control, show_at_pointer: bool) -> bool {
        let anchor = if show_at_pointer { MenuAnchor::Pointer } else { MenuAnchor::Target };
        match crate::platform_menu::PlatformMenu::try_show_flyout(this, placement_target, anchor) {
            Some(shown) => shown,
            None => {
                let shown = Self::parent_show_at_core(this, placement_target, show_at_pointer);
                crate::platform_menu::PlatformMenu::take_opening_raised(this);
                shown
            }
        }
    }

    fn show_at_rect_core(this: &Self, placement_target: &Control, placement_rect: Rect) -> bool {
        match crate::platform_menu::PlatformMenu::try_show_flyout(this, placement_target, MenuAnchor::Rect(placement_rect)) {
            Some(shown) => shown,
            None => {
                let shown = Self::parent_show_at_rect_core(this, placement_target, placement_rect);
                crate::platform_menu::PlatformMenu::take_opening_raised(this);
                shown
            }
        }
    }

    fn hide_core(this: &Self, can_cancel: bool) -> bool {
        let hidden = Self::parent_hide_core(this, can_cancel);
        if !this.is_session_open() {
            // A menu of the platform showing the flyout closes with it.
            crate::platform_menu::PlatformMenu::close_for(this);
        }
        hidden
    }
}

ferro_properties! {
    impl MenuFlyout {
        /// Defines the `ItemsSource` property.
        pub fn items_source_property() -> StyledProperty<Option<ItemsSource>> {
            FerroProperty::register::<MenuFlyout, _>("ItemsSource", None)
        }

        /// Defines the `ItemTemplate` property.
        pub fn item_template_property() -> StyledProperty<Option<Rc<dyn IDataTemplate>>> {
            FerroProperty::register::<MenuFlyout, _>("ItemTemplate", None)
        }

        /// Defines the `ItemContainerTheme` property.
        pub fn item_container_theme_property() -> StyledProperty<Option<Ref<ControlTheme>>> {
            ItemsControl::item_container_theme_property().add_owner::<MenuFlyout>()
        }

        /// Defines the `FlyoutPresenterTheme` property.
        pub fn flyout_presenter_theme_property() -> StyledProperty<Option<Ref<ControlTheme>>> {
            Flyout::flyout_presenter_theme_property().add_owner::<MenuFlyout>()
        }
    }
}

impl MenuFlyout {
    fn static_constructor() {
        // The context request a menu flyout is shown for, for a menu of the platform (#1857).
        PopupFlyoutBase::set_context_request_handlers(
            crate::platform_menu::ContextRequestScope::begin,
            crate::platform_menu::ContextRequestScope::end,
        );
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct() -> Self {
        let items = ItemCollection::new();
        let presenter_items_source = ItemsSource::new(Rc::new(ItemCollectionList(items.view().clone())));
        Self { base: PopupFlyoutBase::construct(), items, presenter_items_source, classes: OnceCell::new(), content: ContentOnDemand::new() }
    }

    /// Creates a menu flyout.
    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// The classes collection to apply to the flyout presenter this flyout
    /// is hosting.
    pub fn flyout_presenter_classes(&self) -> Classes {
        self.classes.get_or_init(Classes::new).clone()
    }

    /// The items of the menu flyout. Items that a resource or the value of a setter gives it are made when they
    /// are first asked for ([`IContentOnDemand`]).
    pub fn items(&self) -> ItemCollection {
        ContentOnDemand::add_to(self);
        self.items.clone()
    }

    /// The items as they are: those of a document that wait for their first reader stay where they wait.
    #[cfg(feature = "language-binding")]
    pub(crate) fn known_items(&self) -> &ItemCollection {
        &self.items
    }

    /// Gets or sets the items of the menu flyout.
    pub fn items_source(&self) -> Option<ItemsSource> {
        self.get_value(Self::items_source_property())
    }

    pub fn set_items_source(&self, value: Option<ItemsSource>) {
        self.set_value(Self::items_source_property(), value)
    }

    /// Gets or sets the template used for the items.
    pub fn item_template(&self) -> Option<Rc<dyn IDataTemplate>> {
        self.get_value(Self::item_template_property())
    }

    pub fn set_item_template(&self, value: Option<Rc<dyn IDataTemplate>>) {
        self.set_value(Self::item_template_property(), value)
    }

    /// Gets or sets the control theme that is applied to the container
    /// element generated for each item.
    pub fn item_container_theme(&self) -> Option<Ref<ControlTheme>> {
        self.get_value(Self::item_container_theme_property())
    }

    pub fn set_item_container_theme(&self, value: impl Into<Nullable<ControlTheme>>) {
        self.set_value(Self::item_container_theme_property(), value.into().0)
    }

    /// Gets or sets the control theme that is applied to the container
    /// element generated for the flyout presenter.
    pub fn flyout_presenter_theme(&self) -> Option<Ref<ControlTheme>> {
        self.get_value(Self::flyout_presenter_theme_property())
    }

    pub fn set_flyout_presenter_theme(&self, value: impl Into<Nullable<ControlTheme>>) {
        self.set_value(Self::flyout_presenter_theme_property(), value.into().0)
    }
}
