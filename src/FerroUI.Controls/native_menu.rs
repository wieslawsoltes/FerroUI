use crate::i_native_menu_exporter_events_impl_bridge::INativeMenuExporterEventsImplBridge;
use crate::utils::debug_display::debug_type_name;
use crate::{NativeMenuItem, NativeMenuItemBase};
use ferroui_base::collections::{FerroList, NotifyCollectionChangedEventArgs, ResetBehavior};
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_properties, instantiate, DirectProperty, FerroObject,
    FerroObjectImpl, FerroObjectImplExt, FerroProperty, IntoRef, Ref, WeakRef,
};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;

static NATIVE_MENU_TO_MODEL: OnceLock<fn(&NativeMenu) -> Rc<dyn ferroui_windowing_contracts::menu::INativeMenuModel>> =
    OnceLock::new();
static NATIVE_MENU_ITEM_TO_MODEL: OnceLock<
    fn(&NativeMenuItemBase) -> Rc<dyn ferroui_windowing_contracts::menu::INativeMenuItemModel>,
> = OnceLock::new();

pub(crate) fn register_native_menu_item_to_model() {
    let _ = NATIVE_MENU_ITEM_TO_MODEL.set(|item| Rc::new(NativeMenuItemModelAdapter(item.to_ref())));
}

/// A menu that is shown by the platform: the menu of a window or of the
/// application, the menu of a tray icon or of the dock.
#[repr(C)]
pub struct NativeMenu {
    base: FerroObject,
    items: FerroList<Ref<NativeMenuItemBase>>,
    /// The item the menu is the submenu of. A back pointer: the item owns
    /// its menu.
    parent: RefCell<Option<WeakRef<NativeMenuItem>>>,
    needs_update: HandlerList<dyn Fn(&NativeMenu)>,
    opening: HandlerList<dyn Fn(&NativeMenu)>,
    closed: HandlerList<dyn Fn(&NativeMenu)>,
}

ferro_class!(NativeMenu: FerroObject);
ferro_class_info!(NativeMenu { new: NativeMenu::new });

#[ferroui_base::ferro_override]
impl FerroObjectImpl for NativeMenu {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);

        let weak = this.to_ref().downgrade();
        this.items.set_validate(Some(Rc::new({
            let weak = weak.clone();
            move |item: &Ref<NativeMenuItemBase>| Self::validate(&weak, item)
        })));
        this.items.add_collection_changed(Rc::new(
            move |e: &NotifyCollectionChangedEventArgs<'_, Ref<NativeMenuItemBase>>| Self::items_changed(&weak, e),
        ));
    }
}

/// The native menu viewed through the interface it implements.
struct NativeMenuHandle(Ref<NativeMenu>);

impl INativeMenuExporterEventsImplBridge for NativeMenuHandle {
    fn raise_needs_update(&self) {
        for (_, handler) in self.0.needs_update.snapshot().iter() {
            handler(&self.0);
        }
    }

    fn raise_opening(&self) {
        for (_, handler) in self.0.opening.snapshot().iter() {
            handler(&self.0);
        }
    }

    fn raise_closed(&self) {
        for (_, handler) in self.0.closed.snapshot().iter() {
            handler(&self.0);
        }
    }
}

ferro_properties! {
    impl NativeMenu, also [NativeMenu::register_export_properties] {
        /// Defines the `Parent` property.
        pub fn parent_property() -> DirectProperty<NativeMenu, Option<Ref<NativeMenuItem>>> {
            FerroProperty::register_direct::<NativeMenu, _>("Parent", |o| o.parent(), None, None)
        }
    }
}

impl NativeMenu {
    fn static_constructor() {
        Self::static_constructor_export();
    }

    /// Creates the class data; see [`FerroObject::construct`].
    pub fn construct() -> Self {
        let _ = NATIVE_MENU_TO_MODEL.set(|menu| Rc::new(NativeMenuModelAdapter(menu.to_ref())));
        let items = FerroList::new();
        items.set_reset_behavior(ResetBehavior::Remove);
        Self {
            base: FerroObject::construct(),
            items,
            parent: RefCell::new(None),
            needs_update: HandlerList::new(),
            opening: HandlerList::new(),
            closed: HandlerList::new(),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    /// The items of the menu.
    pub fn items(&self) -> FerroList<Ref<NativeMenuItemBase>> {
        self.items.clone()
    }

    /// Raised when the menu requests an update.
    ///
    /// Use this event to add, remove or modify menu items before a menu is
    /// shown or a hotkey is pressed.
    ///
    /// Dropping the returned guard removes the handler; [`Subscription::detach`] keeps it for the
    /// life of the menu.
    pub fn needs_update(&self, handler: impl Fn(&NativeMenu) + 'static) -> Subscription {
        Subscription::new(self.subscribe(|menu| &menu.needs_update, handler))
    }

    /// Raised before the menu is opened.
    ///
    /// Do not update the menu in this event; use
    /// [`needs_update`](Self::needs_update).
    ///
    /// Dropping the returned guard removes the handler; [`Subscription::detach`] keeps it for the
    /// life of the menu.
    pub fn opening(&self, handler: impl Fn(&NativeMenu) + 'static) -> Subscription {
        Subscription::new(self.subscribe(|menu| &menu.opening, handler))
    }

    /// Raised after the menu is closed.
    ///
    /// Do not update the menu in this event; use
    /// [`needs_update`](Self::needs_update).
    ///
    /// Dropping the returned guard removes the handler; [`Subscription::detach`] keeps it for the
    /// life of the menu.
    pub fn closed(&self, handler: impl Fn(&NativeMenu) + 'static) -> Subscription {
        Subscription::new(self.subscribe(|menu| &menu.closed, handler))
    }

    fn subscribe(
        &self,
        event: fn(&NativeMenu) -> &HandlerList<dyn Fn(&NativeMenu)>,
        handler: impl Fn(&NativeMenu) + 'static,
    ) -> Rc<dyn IDisposable> {
        let token = event(self).add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                event(&this).remove(token);
            }
        })
    }

    fn validate(this: &WeakRef<NativeMenu>, item: &Ref<NativeMenuItemBase>) {
        if let Some(parent) = item.parent() {
            ferroui_base::refuse!(State, return,
                "The menu item {} already has a parent {} while trying to add it as a child of {}.",
                debug_display(item),
                debug_display(&parent),
                this.upgrade().map_or_else(|| NativeMenu::TYPE.name().to_string(), |this| debug_display(&this)),
            );
        }
    }

    fn items_changed(this: &WeakRef<NativeMenu>, e: &NotifyCollectionChangedEventArgs<'_, Ref<NativeMenuItemBase>>) {
        for i in e.old_items {
            i.set_parent(None);
        }
        for i in e.new_items {
            i.set_parent(this.upgrade());
        }
    }

    /// The item the menu is the submenu of.
    pub fn parent(&self) -> Option<Ref<NativeMenuItem>> {
        let parent = self.parent.borrow().clone();
        parent.and_then(|parent| parent.upgrade())
    }

    pub(crate) fn set_parent(&self, value: Option<Ref<NativeMenuItem>>) {
        let old = self.parent();
        if old == value {
            return;
        }
        *self.parent.borrow_mut() = value.as_ref().map(|value| value.downgrade());
        self.raise_direct_property_changed(Self::parent_property(), &old, &value);
    }

    /// The menu viewed as the contract through which the platform exporter
    /// of the menu raises its events.
    pub fn to_exporter_events_bridge(&self) -> Rc<dyn INativeMenuExporterEventsImplBridge> {
        Rc::new(NativeMenuHandle(self.to_ref()))
    }

    /// Adds an item to the menu.
    pub fn add(&self, item: impl IntoRef<NativeMenuItemBase>) {
        self.items.add(item.into_ref());
    }

    /// Enumerates the items of the menu.
    pub fn iter(&self) -> std::vec::IntoIter<Ref<NativeMenuItemBase>> {
        self.items.to_vec().into_iter()
    }

    /// Wraps this [`NativeMenu`] as a UI-agnostic [`ferroui_windowing_contracts::menu::INativeMenuModel`].
    pub fn to_model(&self) -> Rc<dyn ferroui_windowing_contracts::menu::INativeMenuModel> {
        let adapter = NATIVE_MENU_TO_MODEL
            .get()
            .expect("NativeMenu::construct registers the native menu model adapter");
        adapter(self)
    }
}

impl NativeMenuItemBase {
    /// Wraps this [`NativeMenuItemBase`] as a UI-agnostic [`ferroui_windowing_contracts::menu::INativeMenuItemModel`].
    pub fn to_model(&self) -> Rc<dyn ferroui_windowing_contracts::menu::INativeMenuItemModel> {
        let adapter = NATIVE_MENU_ITEM_TO_MODEL
            .get()
            .expect("NativeMenuItemBase::construct registers the native menu item model adapter");
        adapter(self)
    }
}

/// Extracts the underlying [`NativeMenu`] from an [`INativeMenuModel`](ferroui_windowing_contracts::menu::INativeMenuModel)
/// created by [`NativeMenu::to_model`].
pub fn native_menu_from_model(
    model: &dyn ferroui_windowing_contracts::menu::INativeMenuModel,
) -> Option<Ref<NativeMenu>> {
    model
        .as_any()
        .downcast_ref::<NativeMenuModelAdapter>()
        .map(|adapter| adapter.0.clone())
}

ferroui_base::ferro_thread_local! {
    static SERVICES_SUBMENU_PREDICATE: std::cell::RefCell<Option<Rc<dyn Fn(&Ref<NativeMenu>) -> bool>>> =
        const { std::cell::RefCell::new(None) };
}

/// Registers a predicate that determines whether a [`NativeMenu`] is marked as the macOS Services submenu.
pub fn register_services_submenu_predicate(predicate: Option<Rc<dyn Fn(&Ref<NativeMenu>) -> bool>>) {
    SERVICES_SUBMENU_PREDICATE.with(|slot| *slot.borrow_mut() = predicate);
}

struct NativeMenuModelAdapter(Ref<NativeMenu>);

impl ferroui_windowing_contracts::menu::INativeMenuModel for NativeMenuModelAdapter {
    fn id(&self) -> usize {
        &*self.0 as *const NativeMenu as usize
    }

    fn items(&self) -> Vec<Rc<dyn ferroui_windowing_contracts::menu::INativeMenuItemModel>> {
        self.0
            .items
            .to_vec()
            .into_iter()
            .map(|item| Rc::new(NativeMenuItemModelAdapter(item)) as Rc<dyn ferroui_windowing_contracts::menu::INativeMenuItemModel>)
            .collect()
    }

    fn subscribe_items_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let token = self.0.items.add_collection_changed(Rc::new(move |_| handler()));
        let items = self.0.items.clone();
        Disposable::create(move || {
            let _ = items.remove_collection_changed(token);
        })
    }

    fn raise_needs_update(&self) {
        self.0.to_exporter_events_bridge().raise_needs_update();
    }

    fn raise_opening(&self) {
        self.0.to_exporter_events_bridge().raise_opening();
    }

    fn raise_closed(&self) {
        self.0.to_exporter_events_bridge().raise_closed();
    }

    fn is_services_submenu(&self) -> bool {
        SERVICES_SUBMENU_PREDICATE
            .with(|slot| slot.borrow().clone())
            .is_some_and(|pred| pred(&self.0))
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

struct NativeMenuItemModelAdapter(Ref<NativeMenuItemBase>);

impl ferroui_windowing_contracts::menu::INativeMenuItemModel for NativeMenuItemModelAdapter {
    fn id(&self) -> usize {
        &*self.0 as *const NativeMenuItemBase as usize
    }

    fn is_separator(&self) -> bool {
        self.0.downcast_ref::<crate::NativeMenuItemSeparator>().is_some()
            || self.0.downcast_ref::<NativeMenuItem>().is_none()
    }

    fn header(&self) -> Option<String> {
        self.0.downcast_ref::<NativeMenuItem>().and_then(|item| item.header())
    }

    fn tool_tip(&self) -> Option<String> {
        self.0.downcast_ref::<NativeMenuItem>().and_then(|item| item.tool_tip())
    }

    fn icon_bitmap(&self) -> Option<Rc<ferroui_base::media::imaging::Bitmap>> {
        let icon = self.0.downcast_ref::<NativeMenuItem>()?.icon()?;
        Some(Rc::new(ferroui_base::media::imaging::Bitmap::from_ref(icon.platform_impl())))
    }

    fn icon_png(&self) -> Option<Vec<u8>> {
        let icon = self.0.downcast_ref::<NativeMenuItem>()?.icon()?;
        let mut buf = Vec::new();
        icon.save(
            &mut buf,
            &ferroui_base::media::imaging::BitmapEncoderOptions::Png(
                ferroui_base::media::imaging::PngBitmapEncoderOptions::default(),
            ),
        )
        .ok()?;
        Some(buf)
    }

    fn icon_size(&self) -> Option<ferroui_base::PixelSize> {
        self.0
            .downcast_ref::<NativeMenuItem>()?
            .icon()
            .map(|icon| icon.pixel_size())
    }

    fn gesture(&self) -> Option<ferroui_base::input::KeyGesture> {
        self.0.downcast_ref::<NativeMenuItem>().and_then(|item| item.gesture())
    }

    fn is_enabled(&self) -> bool {
        self.0.downcast_ref::<NativeMenuItem>().is_some_and(|item| item.is_enabled())
    }

    fn is_visible(&self) -> bool {
        self.0.downcast_ref::<NativeMenuItem>().is_none_or(|item| item.is_visible())
    }

    fn is_checked(&self) -> bool {
        self.0.downcast_ref::<NativeMenuItem>().is_some_and(|item| item.is_checked())
    }

    fn toggle_type(&self) -> crate::MenuItemToggleType {
        self.0
            .downcast_ref::<NativeMenuItem>()
            .map_or(crate::MenuItemToggleType::None, |item| item.toggle_type())
    }

    fn has_click_handler(&self) -> bool {
        self.0
            .downcast_ref::<NativeMenuItem>()
            .is_some_and(|item| item.has_click_handlers() || item.command().is_some())
    }

    fn submenu(&self) -> Option<Rc<dyn ferroui_windowing_contracts::menu::INativeMenuModel>> {
        self.0
            .downcast_ref::<NativeMenuItem>()
            .and_then(|item| item.menu())
            .map(|menu| menu.to_model())
    }

    fn raise_clicked(&self) {
        if let Some(item) = self.0.downcast_ref::<NativeMenuItem>() {
            item.to_exporter_events_bridge().raise_clicked();
        }
    }

    fn subscribe_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let sub = self.0.property_changed(move |_| handler());
        Disposable::create(move || sub.dispose())
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl IntoIterator for &NativeMenu {
    type Item = Ref<NativeMenuItemBase>;
    type IntoIter = std::vec::IntoIter<Ref<NativeMenuItemBase>>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// The text that describes an object of the native menu classes in
/// diagnostics: the name of its class and, for a menu item, its header.
pub(crate) fn debug_display(object: &FerroObject) -> String {
    let mut builder = String::new();
    match object.downcast_ref::<NativeMenuItem>() {
        Some(item) => item.build_debug_display(&mut builder, true),
        None => builder.push_str(&debug_type_name(object)),
    }
    builder
}
