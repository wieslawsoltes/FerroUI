//! Exports [`INativeMenuModel`] trees to the system: the application menu, the
//! menu of a window, of a tray icon and of the dock.

use crate::ferro_native_platform_extensions::MacOSPlatformOptions;
use crate::frn_menu::{FrnMenu, IMenuFactory};
use crate::frn_string::to_c_string;
use crate::helpers::ComResultExt;
use crate::interop::*;
use ferroui_microcom::ComPtr;
use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
use ferroui_platform_core::{application_name, Disposable, FerroLocator, IDisposable, LocatorExtensions};
use ferroui_windowing_contracts::input::{Key, KeyGesture, KeyModifiers};
use ferroui_windowing_contracts::menu::{
    INativeMenuExporter, INativeMenuItemModel, INativeMenuModel, ITopLevelNativeMenuExporter, NativeMenuItemModel,
    NativeMenuModel,
};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

type DefaultAppMenuProvider = Rc<dyn Fn() -> Option<Rc<dyn INativeMenuModel>>>;
type AppMenuQuitHandler = Rc<dyn Fn()>;

ferroui_platform_core::ferro_thread_local! {
    static DEFAULT_APP_MENU_PROVIDER: RefCell<Option<DefaultAppMenuProvider>> = const { RefCell::new(None) };
    static APP_MENU_QUIT_HANDLER: RefCell<Option<AppMenuQuitHandler>> = const { RefCell::new(None) };
}

/// Registers an optional host callback that supplies the application's menu model when
/// [`FerroNativeMenuExporter`] resets the macOS application menu (used by
/// `ferroui-platform-integration` to mirror `NativeMenu::get_menu(&app)`).
pub fn register_default_app_menu_provider(provider: Option<DefaultAppMenuProvider>) {
    DEFAULT_APP_MENU_PROVIDER.with(|slot| *slot.borrow_mut() = provider);
}

/// Registers an optional host callback invoked when the user activates the default
/// `Quit <App>` item in the macOS application menu.
pub fn register_app_menu_quit_handler(handler: Option<AppMenuQuitHandler>) {
    APP_MENU_QUIT_HANDLER.with(|slot| *slot.borrow_mut() = handler);
}

/// What a menu is exported to.
pub(crate) enum MenuTarget {
    Application,
    Window(ComPtr<IFrnWindow>),
    TrayIcon(ComPtr<IFrnTrayIcon>),
    Dock,
}

/// Combines a user-provided application menu model with the standard macOS
/// application menu items (Services, Hide, Hide Others, Show All, Quit) without
/// mutating the user's model.
struct AppMenuWithStandardItems {
    inner: Rc<dyn INativeMenuModel>,
    standard_items: Vec<Rc<dyn INativeMenuItemModel>>,
}

impl INativeMenuModel for AppMenuWithStandardItems {
    fn id(&self) -> usize {
        self.inner.id()
    }

    fn items(&self) -> Vec<Rc<dyn INativeMenuItemModel>> {
        let mut items = self.inner.items();
        items.extend(self.standard_items.iter().cloned());
        items
    }

    fn subscribe_items_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.inner.subscribe_items_changed(handler)
    }

    fn raise_needs_update(&self) {
        self.inner.raise_needs_update();
    }

    fn raise_opening(&self) {
        self.inner.raise_opening();
    }

    fn raise_closed(&self) {
        self.inner.raise_closed();
    }

    fn is_services_submenu(&self) -> bool {
        self.inner.is_services_submenu()
    }

    fn as_any(&self) -> &dyn Any {
        self.inner.as_any()
    }
}

/// Exports an [`INativeMenuModel`] to one target and keeps the native menu in sync.
pub struct FerroNativeMenuExporter {
    weak_self: Weak<FerroNativeMenuExporter>,
    factory: Rc<dyn IMenuFactory>,
    target: MenuTarget,
    reset_queued: Cell<bool>,
    exported: Cell<bool>,
    menu: RefCell<Option<Rc<dyn INativeMenuModel>>>,
    native_menu: RefCell<Option<Rc<FrnMenu>>>,
    app_menu_holder: RefCell<Option<(usize, Rc<NativeMenuModel>, Rc<NativeMenuItemModel>)>>,
    application_commands: Option<ComPtr<IFrnApplicationCommands>>,
}

fn mac_options() -> MacOSPlatformOptions {
    FerroLocator::current().get_service::<MacOSPlatformOptions>().as_deref().cloned().unwrap_or_default()
}

impl FerroNativeMenuExporter {
    fn new(
        factory: Rc<dyn IMenuFactory>,
        target: MenuTarget,
        reset_queued: bool,
        application_commands: Option<ComPtr<IFrnApplicationCommands>>,
    ) -> Rc<FerroNativeMenuExporter> {
        Rc::new_cyclic(|weak_self| FerroNativeMenuExporter {
            weak_self: weak_self.clone(),
            factory,
            target,
            reset_queued: Cell::new(reset_queued),
            exported: Cell::new(false),
            menu: RefCell::new(None),
            native_menu: RefCell::new(None),
            app_menu_holder: RefCell::new(None),
            application_commands,
        })
    }

    fn with_commands(factory: &ComPtr<IFerroNativeFactory>, target: MenuTarget) -> Rc<FerroNativeMenuExporter> {
        let application_commands = factory.create_application_commands().check();
        let this = Self::new(Rc::new(factory.clone()), target, true, application_commands);

        this.do_layout_reset(false);
        this
    }

    /// The exporter of the menu of a window.
    pub(crate) fn for_window(
        native_window: ComPtr<IFrnWindow>,
        factory: &ComPtr<IFerroNativeFactory>,
    ) -> Rc<FerroNativeMenuExporter> {
        Self::with_commands(factory, MenuTarget::Window(native_window))
    }

    /// The exporter of the application menu.
    pub(crate) fn for_application(factory: &ComPtr<IFerroNativeFactory>) -> Rc<FerroNativeMenuExporter> {
        Self::with_commands(factory, MenuTarget::Application)
    }

    /// The exporter of the menu of a tray icon.
    pub(crate) fn for_tray_icon(
        tray_icon: ComPtr<IFrnTrayIcon>,
        factory: &ComPtr<IFerroNativeFactory>,
    ) -> Rc<FerroNativeMenuExporter> {
        Self::with_commands(factory, MenuTarget::TrayIcon(tray_icon))
    }

    /// The exporter of the dock menu.
    pub(crate) fn for_dock(factory: &ComPtr<IFerroNativeFactory>) -> Rc<FerroNativeMenuExporter> {
        Self::for_dock_with(Rc::new(factory.clone()))
    }

    pub(crate) fn for_dock_with(factory: Rc<dyn IMenuFactory>) -> Rc<FerroNativeMenuExporter> {
        Self::new(factory, MenuTarget::Dock, false, None)
    }

    pub(crate) fn update_if_needed(&self) {
        if self.reset_queued.get() {
            self.do_layout_reset(false);
        }
    }

    /// The name of the application in its menu ("About", "Hide" and "Quit"): the registered
    /// application name (`ferroui_platform_core::application_name()`), else "FerroUI" (#2168).
    fn resolved_application_name() -> String {
        application_name().unwrap_or_else(|| "FerroUI".to_string())
    }

    fn command_item(
        header: &str,
        gesture: Option<KeyGesture>,
        commands: Option<ComPtr<IFrnApplicationCommands>>,
        run: fn(&ComPtr<IFrnApplicationCommands>),
    ) -> Rc<NativeMenuItemModel> {
        let item = Rc::new(NativeMenuItemModel::new(header));
        if gesture.is_some() {
            item.set_gesture(gesture);
        }
        item.set_on_click(Some(Rc::new(move || {
            if let Some(commands) = &commands {
                run(commands);
            }
        })));
        item
    }

    fn create_default_app_menu(commands: Option<ComPtr<IFrnApplicationCommands>>) -> Rc<dyn INativeMenuModel> {
        let result = Rc::new(NativeMenuModel::new());
        let name = Self::resolved_application_name();
        result.add_item(Self::command_item(&format!("About {name}"), None, commands, |commands| {
            commands.show_about_panel(Some(&to_c_string(&Self::resolved_application_name())), None).check();
        }));
        result
    }

    fn standard_osx_menu_items(&self) -> Vec<Rc<dyn INativeMenuItemModel>> {
        let mut items: Vec<Rc<dyn INativeMenuItemModel>> = Vec::new();
        items.push(Rc::new(NativeMenuItemModel::separator()));

        let services_menu = Rc::new(NativeMenuItemModel::new("Services"));
        let services_sub_menu = Rc::new(NativeMenuModel::new());
        services_sub_menu.set_is_services_submenu(true);
        services_menu.set_submenu(Some(services_sub_menu));
        items.push(services_menu);

        items.push(Rc::new(NativeMenuItemModel::separator()));

        let application_name = Self::resolved_application_name();
        let commands = &self.application_commands;
        items.push(Self::command_item(
            &format!("Hide {application_name}"),
            Some(KeyGesture::new(Key::H, KeyModifiers::META)),
            commands.clone(),
            |commands| commands.hide_app().check(),
        ));
        items.push(Self::command_item(
            "Hide Others",
            Some(KeyGesture::new(Key::Q, KeyModifiers::META | KeyModifiers::ALT)),
            commands.clone(),
            |commands| commands.hide_others().check(),
        ));
        items.push(Self::command_item(
            "Show All",
            None,
            commands.clone(),
            |commands| commands.show_all().check(),
        ));

        items.push(Rc::new(NativeMenuItemModel::separator()));

        let quit_item = Rc::new(NativeMenuItemModel::new(format!("Quit {application_name}")));
        quit_item.set_gesture(Some(KeyGesture::new(Key::Q, KeyModifiers::META)));
        quit_item.set_on_click(Some(Rc::new(|| {
            if let Some(handler) = APP_MENU_QUIT_HANDLER.with(|slot| slot.borrow().clone()) {
                handler();
            }
        })));
        items.push(quit_item);
        items
    }

    fn do_layout_reset(&self, force_update: bool) {
        if mac_options().disable_native_menus {
            return;
        }

        if self.reset_queued.get() || force_update {
            self.reset_queued.set(false);

            let menu = self.menu.borrow().clone();
            match &self.target {
                MenuTarget::Application => {
                    let app_menu = menu
                        .or_else(|| {
                            DEFAULT_APP_MENU_PROVIDER
                                .with(|slot| slot.borrow().clone())
                                .and_then(|provider| provider())
                        })
                        .unwrap_or_else(|| Self::create_default_app_menu(self.application_commands.clone()));

                    self.set_app_menu(&app_menu);
                }

                MenuTarget::Window(native_window) => {
                    if let Some(native_menu) = menu.and_then(|menu| self.ensure_native_menu(&menu)) {
                        native_window.set_main_menu(Some(native_menu.native())).check();
                    }
                }

                MenuTarget::TrayIcon(tray_icon) => {
                    if let Some(native_menu) = menu.and_then(|menu| self.ensure_native_menu(&menu)) {
                        tray_icon.set_menu(Some(native_menu.native())).check();
                    }
                }

                MenuTarget::Dock => {
                    if let Some(native_menu) = menu.and_then(|menu| self.ensure_native_menu(&menu)) {
                        self.factory.set_dock_menu(native_menu.native());
                    }
                }
            }

            self.exported.set(true);
        }
    }

    pub(crate) fn queue_reset(&self) {
        if self.reset_queued.get() {
            return;
        }
        self.reset_queued.set(true);
        let this = self.weak_self.clone();
        Dispatcher::ui_thread().post_local(
            move || {
                if let Some(this) = this.upgrade() {
                    this.do_layout_reset(false);
                }
            },
            DispatcherPriority::BACKGROUND,
        );
    }

    fn this(&self) -> Rc<FerroNativeMenuExporter> {
        self.weak_self.upgrade().expect("the exporter is alive while it is borrowed")
    }

    fn mirror(&self, menu: &Rc<dyn INativeMenuModel>) -> (Rc<FrnMenu>, bool) {
        let current = self.native_menu.borrow().clone();
        if let Some(current) = current {
            if current.mirrors(menu) {
                return (current, false);
            }
            current.deinitialise();
        }

        let native_menu = FrnMenu::create(&*self.factory);
        native_menu.initialize(&self.this(), menu, Some(""));
        *self.native_menu.borrow_mut() = Some(native_menu.clone());
        (native_menu, true)
    }

    fn ensure_native_menu(&self, menu: &Rc<dyn INativeMenuModel>) -> Option<Rc<FrnMenu>> {
        let (native_menu, created) = self.mirror(menu);

        native_menu.update(&*self.factory, menu);

        created.then_some(native_menu)
    }

    /// Exports the application menu: `menu` becomes the submenu of the
    /// first item of the menu bar.
    fn set_app_menu(&self, menu: &Rc<dyn INativeMenuModel>) {
        let menu_id = menu.id();
        let effective_menu: Rc<dyn INativeMenuModel> = if mac_options().disable_default_application_menu_items {
            menu.clone()
        } else {
            Rc::new(AppMenuWithStandardItems {
                inner: menu.clone(),
                standard_items: self.standard_osx_menu_items(),
            })
        };

        let holder: Rc<dyn INativeMenuModel> = {
            let mut slot = self.app_menu_holder.borrow_mut();
            let reuse = slot.as_ref().is_some_and(|(id, _, _)| *id == menu_id);
            if reuse {
                let (_, holder, item) = slot.as_ref().unwrap();
                item.set_submenu(Some(effective_menu));
                holder.clone()
            } else {
                let holder = Rc::new(NativeMenuModel::new());
                let item = Rc::new(NativeMenuItemModel::new(""));
                item.set_submenu(Some(effective_menu));
                holder.add_item(item.clone());
                *slot = Some((menu_id, holder.clone(), item));
                holder
            }
        };

        let (native_menu, created) = self.mirror(&holder);
        native_menu.update(&*self.factory, &holder);

        if created {
            self.factory.set_app_menu(native_menu.native());
        }
    }

    #[cfg(test)]
    pub(crate) fn native_menu(&self) -> Option<Rc<FrnMenu>> {
        self.native_menu.borrow().clone()
    }

    #[cfg(test)]
    pub(crate) fn for_tray_icon_with(
        tray_icon: ComPtr<IFrnTrayIcon>,
        factory: Rc<dyn IMenuFactory>,
    ) -> Rc<FerroNativeMenuExporter> {
        let this = Self::new(factory, MenuTarget::TrayIcon(tray_icon), true, None);
        this.do_layout_reset(false);
        this
    }

    #[cfg(test)]
    pub(crate) fn for_application_with(factory: Rc<dyn IMenuFactory>) -> Rc<FerroNativeMenuExporter> {
        Self::for_application_with_commands(factory, None)
    }

    #[cfg(test)]
    pub(crate) fn for_application_with_commands(
        factory: Rc<dyn IMenuFactory>,
        commands: Option<ComPtr<IFrnApplicationCommands>>,
    ) -> Rc<FerroNativeMenuExporter> {
        let this = Self::new(factory, MenuTarget::Application, true, commands);
        this.do_layout_reset(false);
        this
    }
}

impl INativeMenuExporter for FerroNativeMenuExporter {
    fn set_native_menu(&self, menu: Option<Rc<dyn INativeMenuModel>>) {
        if matches!(self.target, MenuTarget::Dock) {
            let has_menu = menu.is_some();
            *self.menu.borrow_mut() = menu;

            if has_menu {
                self.do_layout_reset(true);
            }
        } else {
            let menu = menu.unwrap_or_else(|| Rc::new(NativeMenuModel::new()) as Rc<dyn INativeMenuModel>);
            *self.menu.borrow_mut() = Some(menu);
            self.do_layout_reset(true);
        }
    }
}

impl ITopLevelNativeMenuExporter for FerroNativeMenuExporter {
    fn is_native_menu_exported(&self) -> bool {
        self.exported.get()
    }

    /// Never raised, as in the reference implementation.
    fn on_is_native_menu_exported_changed(&self, _handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }
}
