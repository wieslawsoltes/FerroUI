//! `PlatformMenu`: the choice between the menus of the platform and the menus the framework draws
//! for `MenuFlyout` and `ContextMenu` (docs/porting/native-os-integration.md, #1857). Not in the
//! original: there these menus are always drawn.

use crate::flyouts::MenuFlyout;
use crate::menu_request::{context_request_anchor, to_top_level, top_level_feature};
use crate::primitives::{AccessText, OverlayLayer, TemplatedControl};
use crate::{
    Canvas, Control, FontIcon, ItemsControl, MenuItem, MenuItemToggleType, PathIcon, Separator, SymbolIcon, TopLevel,
};
use ferroui_base::input::{ContextRequestedEventArgs, PointerType};
use ferroui_base::interactivity::RoutedEventArgs;
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::platform::{
    AlphaFormat, IPlatformMenuIcon, IPlatformMenuImpl, PixelFormat, PlatformMenuEntry, PlatformMenuImage,
    PlatformMenuItem, PlatformMenuKind, PlatformMenuRequest, PlatformMenuToggleType,
};
use ferroui_base::rendering::composition::ElementComposition;
use ferroui_base::{
    ferro_properties, ferro_property, ferro_static_type, AttachedProperty, BoxedValue, FerroObject, FerroProperty,
    PixelRect, Rect, Ref, Size, StyledPropertyOptions, Visual, WeakRef,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Holds `PlatformMenu.UseSystemMenu`, the choice of the menus of `MenuFlyout` and `ContextMenu`.
///
/// With `true` (the default) a menu flyout (a `ContextFlyout`, or one shown with `ShowAt`) and a
/// `ContextMenu` open as a menu of the platform where the platform has one: `NSMenu` on macOS,
/// the context menu of iOS and iPadOS, `PopupMenu` on Android. With `false`, on a platform without
/// one, when the platform cannot show it, or when the menu has item templates, items that are not
/// `MenuItem` or `Separator`, header or item content other than text, or its own item container or
/// presenter theme, the framework draws the menu as before. The value is inherited, so one setter
/// on a window, a page or an application style applies to every menu below it; it can also be set
/// on a `MenuFlyout` or `ContextMenu` itself.
pub struct PlatformMenu;

ferro_static_type!(PlatformMenu);

ferro_properties! { impl PlatformMenu {
    ferro_property!(
        /// Defines the `UseSystemMenu` attached property.
        pub fn use_system_menu_property() -> AttachedProperty<bool> {
            FerroProperty::register_attached_with::<PlatformMenu, FerroObject, _>(
                "UseSystemMenu",
                StyledPropertyOptions::new(true).inherits(true),
            )
        }
    );
}}

/// Where a menu flyout was asked to open.
#[derive(Clone, Copy, Debug)]
pub(crate) enum MenuAnchor {
    /// At the pointer (a context flyout).
    Pointer,
    /// At the placement target.
    Target,
    /// At a rectangle of the placement target.
    Rect(Rect),
}

/// The size of a menu icon, in device-independent pixels.
const ICON_SIZE: f64 = 16.0;

impl PlatformMenu {
    /// Enables platform-menu dispatch for `MenuFlyout` and `ContextMenu` on the current thread.
    ///
    /// Platforms that provide `IPlatformMenuImpl` call this when creating a top level, so
    /// applications built without a platform menu implementation dead-strip `platform_menu`.
    pub fn enable() {
        HOOKS.set(Some(&PLATFORM_MENU_HOOKS));
    }

    /// Whether the menus at `element` and below open as menus of the platform.
    pub fn get_use_system_menu(element: &FerroObject) -> bool {
        element.get_value(Self::use_system_menu_property())
    }

    /// Sets whether the menus at `element` and below open as menus of the platform.
    pub fn set_use_system_menu(element: &FerroObject, value: bool) {
        element.set_value(Self::use_system_menu_property(), value);
    }

    /// The menus of the platform for a menu (`owner`, a menu flyout or a context menu) shown at
    /// `target`, when the menu is to use them: the value set on the menu, or the one `target`
    /// inherits, says so, and the top level of `target` has them.
    fn service(owner: &FerroObject, target: &Control) -> Option<Rc<dyn IPlatformMenuImpl>> {
        let property = Self::use_system_menu_property();
        let use_system_menu = if owner.is_set(property.as_property()) {
            owner.get_value(property)
        } else {
            target.get_value(property)
        };
        if !use_system_menu {
            return None;
        }
        top_level_feature::<dyn IPlatformMenuImpl>(target)
    }

    /// Shows `flyout` as a menu of the platform (#1857). `None` when the flyout is drawn instead;
    /// otherwise whether the request was handled, as `show_at_core`.
    pub(crate) fn try_show_flyout(flyout: &MenuFlyout, target: &Control, anchor: MenuAnchor) -> Option<bool> {
        let hooks = HOOKS.get()?;
        (hooks.try_show_flyout)(flyout, target, anchor)
    }

    fn try_show_flyout_impl(flyout: &MenuFlyout, target: &Control, anchor: MenuAnchor) -> Option<bool> {
        let service = Self::service(flyout, target)?;
        if flyout.item_template().is_some()
            || has_local(flyout, ItemsControl::item_container_theme_property())
            || has_local(flyout, MenuFlyout::flyout_presenter_theme_property())
        {
            return None;
        }
        if flyout.is_session_open() {
            // A drawn menu that is open stays drawn for this request, as before.
            if !Self::is_open_for(flyout) {
                return None;
            }
            if flyout.target().as_deref().is_some_and(|open| std::ptr::eq(open, target))
                && !matches!(anchor, MenuAnchor::Rect(_))
            {
                return Some(false);
            }
            flyout.hide_core(false);
            if flyout.is_session_open() {
                return Some(false);
            }
        }
        let generation = match flyout.begin_platform_session(target) {
            Ok(generation) => generation,
            Err(handled) => return Some(handled),
        };
        // From here a menu the platform does not show is drawn, without a second `Opening`.
        let draw = || {
            OPENING_RAISED.with(|raised| raised.set(address(flyout)));
            None
        };
        let Some(model) = MenuModel::build(flyout.items().view().iter(), target) else { return draw() };
        let Some((anchor, kind)) = Self::anchor(target, anchor) else { return draw() };
        let weak = flyout.to_ref().downgrade();
        let shown = Self::show(flyout, &service, anchor, kind, model, move || {
            if let Some(flyout) = weak.upgrade() {
                flyout.hide_core(false);
            }
        });
        if !shown {
            return draw();
        }
        if flyout.is_platform_request(generation) {
            flyout.open_platform_session(target, generation);
        }
        Some(true)
    }

    /// Whether `Opening` of `flyout` was raised for the showing that is now drawn; clears it.
    pub(crate) fn take_opening_raised(flyout: &MenuFlyout) -> bool {
        HOOKS.get().is_some_and(|hooks| (hooks.take_opening_raised)(flyout))
    }

    fn take_opening_raised_impl(flyout: &MenuFlyout) -> bool {
        OPENING_RAISED.with(|raised| {
            let is_flyout = raised.get() == address(flyout);
            if is_flyout {
                raised.set(0);
            }
            is_flyout
        })
    }

    /// Shows `menu` (a context menu) as a menu of the platform at `control` (#1857); `opened` runs
    /// when it is shown and `closed` when it closes. Returns whether it is shown; the menu is
    /// drawn otherwise.
    pub(crate) fn try_show_context_menu(
        menu: &crate::ContextMenu,
        control: &Control,
        placement_target: &Control,
        placement_rect: Option<Rect>,
        at_pointer: bool,
        prepare: impl FnOnce(),
        closed: impl Fn() + 'static,
    ) -> bool {
        let Some(hooks) = HOOKS.get() else { return false };
        let mut prepare = Some(prepare);
        let mut run_prepare = || {
            if let Some(f) = prepare.take() {
                f();
            }
        };
        let mut closed = Some(closed);
        let mut make_closed = || -> Rc<dyn Fn()> {
            Rc::new(closed.take().expect("closed callback constructed once"))
        };
        (hooks.try_show_context_menu)(
            menu,
            control,
            placement_target,
            placement_rect,
            at_pointer,
            &mut run_prepare,
            &mut make_closed,
        )
    }

    fn try_show_context_menu_impl(
        menu: &crate::ContextMenu,
        control: &Control,
        placement_target: &Control,
        placement_rect: Option<Rect>,
        at_pointer: bool,
        prepare: &mut dyn FnMut(),
        make_closed: &mut dyn FnMut() -> Rc<dyn Fn()>,
    ) -> bool {
        let Some(service) = Self::service(menu, control) else { return false };
        if menu.item_template().is_some() || has_local(menu, ItemsControl::item_container_theme_property()) {
            return false;
        }
        // The menu enters the logical tree of the control first, for the data context, the
        // styles and the commands of its items.
        prepare();
        let Some(model) = MenuModel::build(menu.items_view().iter(), placement_target) else { return false };
        let anchor = match placement_rect {
            Some(rect) => MenuAnchor::Rect(rect),
            None if at_pointer => MenuAnchor::Pointer,
            None => MenuAnchor::Target,
        };
        let Some((anchor, kind)) = Self::anchor(placement_target, anchor) else { return false };
        let closed = make_closed();
        Self::show(menu, &service, anchor, kind, model, move || closed())
    }

    /// Closes the menu of the platform `owner` shows, if it shows one; its `closed` does not run.
    /// Returns whether it showed one.
    pub(crate) fn close_for(owner: &FerroObject) -> bool {
        HOOKS.get().is_some_and(|hooks| (hooks.close_for)(owner))
    }

    fn close_for_impl(owner: &FerroObject) -> bool {
        let open = OPEN.with(|open| {
            let mut open = open.borrow_mut();
            if open.as_ref().is_some_and(|open| open.is_owner(owner)) { open.take() } else { None }
        });
        match open {
            Some(open) => {
                if open.menu.is_open() {
                    open.menu.hide();
                }
                true
            }
            None => false,
        }
    }

    /// Whether `owner` shows a menu of the platform.
    pub(crate) fn is_open_for(owner: &FerroObject) -> bool {
        HOOKS.get().is_some_and(|hooks| (hooks.is_open_for)(owner))
    }

    fn is_open_for_impl(owner: &FerroObject) -> bool {
        OPEN.with(|open| open.borrow().as_ref().is_some_and(|open| open.is_owner(owner)))
    }

    fn show(
        owner: &FerroObject,
        service: &Rc<dyn IPlatformMenuImpl>,
        anchor: Rect,
        kind: PlatformMenuKind,
        model: MenuModel,
        closed: impl Fn() + 'static,
    ) -> bool {
        let token = NEXT_TOKEN.with(|next| {
            let token = next.get().wrapping_add(1);
            next.set(token);
            token
        });
        let table = Rc::new(model.table);
        let request = PlatformMenuRequest {
            anchor,
            kind,
            items: model.entries,
            invoked: Rc::new(move |id| table.invoke(id)),
            closed: Rc::new(move || {
                let is_open = OPEN.with(|open| {
                    let mut open = open.borrow_mut();
                    let is_open = open.as_ref().is_some_and(|open| open.token == token);
                    if is_open {
                        open.take();
                    }
                    is_open
                });
                if is_open {
                    closed();
                }
            }),
        };
        if !service.show(request) {
            return false;
        }
        let owner = owner.to_ref().downgrade();
        OPEN.with(|open| *open.borrow_mut() = Some(OpenMenu { owner, token, menu: service.clone() }));
        true
    }

    /// The anchor in the top level and the kind of a menu shown at `target`: those of the context
    /// request being handled at `target`, if there is one.
    fn anchor(target: &Control, anchor: MenuAnchor) -> Option<(Rect, PlatformMenuKind)> {
        let pending = PENDING.with(|pending| {
            pending
                .borrow()
                .as_ref()
                .filter(|pending| pending.control.upgrade().is_some_and(|control| std::ptr::eq(&*control, target)))
                .map(|pending| (pending.anchor, pending.kind))
        });
        if let Some((Some(anchor), kind)) = pending {
            return Some((anchor, kind));
        }
        let kind = pending.map_or(PlatformMenuKind::Pointer, |(_, kind)| kind);
        let bounds = Rect::from_size(target.bounds().size());
        let rect = match anchor {
            MenuAnchor::Rect(rect) => to_top_level(target, rect)?,
            MenuAnchor::Pointer => Self::pointer(target).map_or_else(|| to_top_level(target, bounds), Some)?,
            MenuAnchor::Target => to_top_level(target, bounds)?,
        };
        Some((rect, kind))
    }

    /// The last position of the pointer in the top level of `target`, as a point.
    fn pointer(target: &Control) -> Option<Rect> {
        let top_level = TopLevel::get_top_level(Some(target))?;
        let position = top_level.last_pointer_position()?;
        let point = top_level.platform_impl()?.point_to_client(position);
        Some(Rect::new(point.x, point.y, 0.0, 0.0))
    }
}

/// The context request a menu flyout or a context menu is being shown for, while it is shown: a
/// menu of the platform opens where the request was made, and by touch for a long press.
pub(crate) struct ContextRequestScope {
    active: bool,
}

impl ContextRequestScope {
    pub(crate) fn new(control: &Control, e: &ContextRequestedEventArgs) -> Self {
        Self { active: Self::begin(control, e) }
    }

    /// Keeps the request until [`end`](Self::end); `false` when nothing is kept.
    pub(crate) fn begin(control: &Control, e: &ContextRequestedEventArgs) -> bool {
        HOOKS.get().is_some_and(|hooks| (hooks.begin_context_request)(control, e))
    }

    fn begin_impl(control: &Control, e: &ContextRequestedEventArgs) -> bool {
        // Nothing is read from the request unless the top level has menus of the platform.
        if top_level_feature::<dyn IPlatformMenuImpl>(control).is_none() {
            return false;
        }
        let bounds = Rect::from_size(control.bounds().size());
        let has_anchor = e.try_get_position(None).is_some() || e.try_get_placement_rect(control).is_some();
        let anchor = has_anchor.then(|| to_top_level(control, context_request_anchor(control, e, bounds))).flatten();
        let kind = if e.is_holding() || e.pointer_type() == Some(PointerType::Touch) {
            PlatformMenuKind::Touch
        } else {
            PlatformMenuKind::Pointer
        };
        let request = PendingRequest { control: control.to_ref().downgrade(), anchor, kind };
        PENDING.with(|pending| *pending.borrow_mut() = Some(request));
        true
    }

    /// Ends the keeping of the request.
    pub(crate) fn end() {
        if let Some(hooks) = HOOKS.get() {
            (hooks.end_context_request)();
        }
    }

    fn end_impl() {
        PENDING.with(|pending| pending.borrow_mut().take());
    }
}

impl Drop for ContextRequestScope {
    fn drop(&mut self) {
        if self.active {
            Self::end();
        }
    }
}

struct PendingRequest {
    control: WeakRef<Control>,
    /// `None` for the keyboard: the menu opens where the menu itself says.
    anchor: Option<Rect>,
    kind: PlatformMenuKind,
}

struct OpenMenu {
    owner: WeakRef<FerroObject>,
    token: u64,
    menu: Rc<dyn IPlatformMenuImpl>,
}

impl OpenMenu {
    fn is_owner(&self, owner: &FerroObject) -> bool {
        self.owner.upgrade().is_some_and(|open| std::ptr::eq(&*open, owner))
    }
}

struct PlatformMenuHooks {
    try_show_flyout: fn(&MenuFlyout, &Control, MenuAnchor) -> Option<bool>,
    take_opening_raised: fn(&MenuFlyout) -> bool,
    try_show_context_menu: fn(
        &crate::ContextMenu,
        &Control,
        &Control,
        Option<Rect>,
        bool,
        &mut dyn FnMut(),
        &mut dyn FnMut() -> Rc<dyn Fn()>,
    ) -> bool,
    close_for: fn(&FerroObject) -> bool,
    is_open_for: fn(&FerroObject) -> bool,
    begin_context_request: fn(&Control, &ContextRequestedEventArgs) -> bool,
    end_context_request: fn(),
}

static PLATFORM_MENU_HOOKS: PlatformMenuHooks = PlatformMenuHooks {
    try_show_flyout: PlatformMenu::try_show_flyout_impl,
    take_opening_raised: PlatformMenu::take_opening_raised_impl,
    try_show_context_menu: PlatformMenu::try_show_context_menu_impl,
    close_for: PlatformMenu::close_for_impl,
    is_open_for: PlatformMenu::is_open_for_impl,
    begin_context_request: ContextRequestScope::begin_impl,
    end_context_request: ContextRequestScope::end_impl,
};

ferroui_base::ferro_thread_local! {
    /// Dispatch table populated by [`PlatformMenu::enable`] when a platform provides
    /// `IPlatformMenuImpl`; `None` on builds without platform menus so LTO dead-strips the module.
    static HOOKS: Cell<Option<&'static PlatformMenuHooks>> = const { Cell::new(None) };
    /// The menu flyout or context menu whose menu of the platform is open, and that menu.
    static OPEN: RefCell<Option<OpenMenu>> = const { RefCell::new(None) };
    /// The context request being handled.
    static PENDING: RefCell<Option<PendingRequest>> = const { RefCell::new(None) };
    /// The address of the menu flyout whose `Opening` was raised for a menu the platform did not
    /// show.
    static OPENING_RAISED: Cell<usize> = const { Cell::new(0) };
    static NEXT_TOKEN: Cell<u64> = const { Cell::new(0) };
}

fn address(object: &FerroObject) -> usize {
    object as *const FerroObject as usize
}

fn has_local<T: ferroui_base::StyledValue>(object: &FerroObject, property: &'static ferroui_base::StyledProperty<Option<T>>) -> bool {
    object.get_local_value(property).flatten().is_some()
}

/// The entries of a menu and the items they name.
struct MenuModel {
    entries: Vec<PlatformMenuEntry>,
    table: ItemTable,
}

impl MenuModel {
    /// The model of `items`, or `None` when an item is not a plain `MenuItem` or `Separator`
    /// with text, or when no item is visible.
    fn build(items: impl Iterator<Item = Option<BoxedValue>>, target: &Control) -> Option<MenuModel> {
        let mut table = ItemTable { entries: Vec::new(), lists: 0 };
        let entries = table.build(items, target)?;
        entries.iter().any(|entry| matches!(entry, PlatformMenuEntry::Item(_))).then_some(MenuModel { entries, table })
    }
}

/// The items of a shown menu, by id.
struct ItemTable {
    entries: Vec<TableEntry>,
    lists: u32,
}

struct TableEntry {
    item: WeakRef<MenuItem>,
    radio_group: Option<RadioGroup>,
}

#[derive(PartialEq)]
enum RadioGroup {
    /// The items of one menu or sub-menu without a group name.
    List(u32),
    Named(String),
}

impl ItemTable {
    fn build(
        &mut self,
        items: impl Iterator<Item = Option<BoxedValue>>,
        target: &Control,
    ) -> Option<Vec<PlatformMenuEntry>> {
        let list = self.lists;
        self.lists += 1;
        let mut entries = Vec::new();
        for item in items {
            let control = Control::from_boxed(item.as_ref()?)?;
            if !control.is_visible() {
                continue;
            }
            if control.is::<Separator>() {
                entries.push(PlatformMenuEntry::Separator);
                continue;
            }
            // A plain item: its subclasses have templates of their own.
            if !std::ptr::eq(control.get_type(), MenuItem::TYPE) {
                return None;
            }
            let item = control.cast::<MenuItem>()?;
            if item.header_template().is_some()
                || item.item_template().is_some()
                || has_local(&item, TemplatedControl::template_property())
            {
                return None;
            }
            let header = match item.header() {
                None => String::new(),
                Some(header) => ferroui_base::data::core::ValueTypes::text_of(&*header)?.into_owned(),
            };
            let access_key = AccessText::find_access_key_marker(&header).and_then(|index| header[index + 1..].chars().next());
            let text = AccessText::remove_access_key_marker(Some(&header)).unwrap_or_default();
            let icon = match item.icon() {
                None => None,
                Some(icon) => Some(MenuIcon::new(Control::from_boxed(&icon)?, target)),
            };
            let sub_items: Vec<_> = item.items_view().iter().collect();
            let has_sub_menu = !sub_items.is_empty();
            let toggle_type = match item.toggle_type() {
                MenuItemToggleType::None => PlatformMenuToggleType::None,
                MenuItemToggleType::CheckBox => PlatformMenuToggleType::CheckBox,
                MenuItemToggleType::Radio => PlatformMenuToggleType::Radio,
            };
            let radio_group = (toggle_type == PlatformMenuToggleType::Radio)
                .then(|| item.group_name().map_or(RadioGroup::List(list), RadioGroup::Named));
            let gesture = item.input_gesture();
            let id = self.entries.len() as u32;
            self.entries.push(TableEntry { item: item.downgrade(), radio_group });
            let items = if has_sub_menu { self.build(sub_items.into_iter(), target)? } else { Vec::new() };
            entries.push(PlatformMenuEntry::Item(PlatformMenuItem {
                id,
                text,
                access_key,
                icon,
                toggle_type,
                is_checked: item.is_checked(),
                is_enabled: is_enabled(&item, has_sub_menu),
                keyboard_accelerator_text: gesture.as_ref().and_then(|gesture| gesture.to_string_format(Some("p"), None).ok()),
                keyboard_accelerator: gesture,
                items,
            }));
        }
        Some(entries)
    }

    /// Runs the item the user chose: its toggle, its `Click` and its command, as the drawn menu.
    fn invoke(&self, id: u32) {
        let Some(entry) = self.entries.get(id as usize) else { return };
        let Some(item) = entry.item.upgrade() else { return };
        let has_sub_menu = item.items_view().count() > 0;
        if has_sub_menu || !is_enabled(&item, false) {
            return;
        }
        match item.toggle_type() {
            MenuItemToggleType::CheckBox => item.set_current_value(MenuItem::is_checked_property(), !item.is_checked()),
            MenuItemToggleType::Radio if !item.is_checked() => {
                item.set_current_value(MenuItem::is_checked_property(), true);
                for (other_id, other) in self.entries.iter().enumerate() {
                    if other_id != id as usize && other.radio_group.is_some() && other.radio_group == entry.radio_group {
                        if let Some(other) = other.item.upgrade() {
                            other.set_current_value(MenuItem::is_checked_property(), false);
                        }
                    }
                }
            }
            _ => {}
        }
        item.raise_event(&RoutedEventArgs::with_event(MenuItem::click_event()));
    }
}

/// Whether the item can be chosen: enabled, and its command can run (an item with a sub-menu
/// needs no command).
fn is_enabled(item: &MenuItem, has_sub_menu: bool) -> bool {
    item.is_enabled()
        && (has_sub_menu
            || item.command().is_none_or(|command| command.can_execute(item.command_parameter().as_ref())))
}

/// The icon of a menu item. It is drawn by the compositor of the top level of the menu's target,
/// on the GPU, the first time the platform asks for it at a scale; the pixels are read back once.
struct MenuIcon(Rc<MenuIconState>);

struct MenuIconState {
    icon: WeakRef<Control>,
    target: WeakRef<Control>,
    is_template: bool,
    images: RefCell<Vec<(u64, Rc<PlatformMenuImage>)>>,
    waiting: RefCell<Vec<(u64, ImageCallback)>>,
}

type ImageCallback = Box<dyn FnOnce(Option<Rc<PlatformMenuImage>>)>;

impl MenuIcon {
    fn new(icon: Ref<Control>, target: &Control) -> Rc<dyn IPlatformMenuIcon> {
        let is_template = icon.is::<PathIcon>() || icon.is::<SymbolIcon>() || icon.is::<FontIcon>();
        Rc::new(MenuIcon(Rc::new(MenuIconState {
            icon: icon.downgrade(),
            target: target.to_ref().downgrade(),
            is_template,
            images: RefCell::new(Vec::new()),
            waiting: RefCell::new(Vec::new()),
        })))
    }
}

impl IPlatformMenuIcon for MenuIcon {
    fn size(&self) -> Size {
        Size::new(ICON_SIZE, ICON_SIZE)
    }

    fn is_template(&self) -> bool {
        self.0.is_template
    }

    fn request_image(&self, scale: f64, done: ImageCallback) {
        if !(scale.is_finite() && scale > 0.0) {
            done(None);
            return;
        }
        let key = scale.to_bits();
        let cached = self.0.images.borrow().iter().find(|(scale, _)| *scale == key).map(|(_, image)| image.clone());
        if let Some(image) = cached {
            done(Some(image));
            return;
        }
        let is_drawing = self.0.waiting.borrow().iter().any(|(scale, _)| *scale == key);
        self.0.waiting.borrow_mut().push((key, done));
        if !is_drawing {
            MenuIconState::draw(&self.0, scale);
        }
    }
}

impl MenuIconState {
    /// Draws the icon in a host of the overlay layer of the target's top level, outside the
    /// window, and takes a snapshot of it with the compositor, on the GPU of the backend.
    fn draw(this: &Rc<Self>, scale: f64) {
        let key = scale.to_bits();
        let (Some(icon), Some(target)) = (this.icon.upgrade(), this.target.upgrade()) else {
            return this.finish(key, None);
        };
        // An icon shown elsewhere at the moment (a drawn menu) is not moved.
        if icon.visual_parent().is_some() {
            return this.finish(key, None);
        }
        let Some(overlay) = OverlayLayer::get_overlay_layer(&target) else { return this.finish(key, None) };
        let host = Canvas::new();
        host.set_is_hit_test_visible(false);
        Canvas::set_left(&host, -10_000.0);
        Canvas::set_top(&host, -10_000.0);
        overlay.children().add(host.clone());
        let visual: Ref<Visual> = icon.clone().upcast();
        host.visual_children().add(visual.clone());
        let size = Size::new(ICON_SIZE, ICON_SIZE);
        icon.measure(size);
        icon.arrange(Rect::from_size(size));
        let remove = move || {
            host.visual_children().remove(&visual);
            overlay.children().remove(host.clone());
        };
        let Some(composition) = ElementComposition::get_element_visual(&icon) else {
            remove();
            return this.finish(key, None);
        };
        // The icon gets its place below the composition target with the update of the renderer, which
        // runs before the next commit: the snapshot is asked for after it.
        let this = this.clone();
        let compositor = composition.compositor().clone();
        let snapshots = compositor.clone();
        compositor.request_composition_update(move || {
            let task = snapshots.create_composition_visual_snapshot(&composition, scale);
            let result = task.clone();
            task.on_completed(move || {
                remove();
                let image = result.take_result().and_then(Result::ok).and_then(|bitmap| image_of(&bitmap));
                this.finish(key, image.map(Rc::new));
            });
        });
    }

    fn finish(&self, key: u64, image: Option<Rc<PlatformMenuImage>>) {
        if let Some(image) = &image {
            self.images.borrow_mut().push((key, image.clone()));
        }
        let waiting: Vec<_> = {
            let mut waiting = self.waiting.borrow_mut();
            let (done, rest): (Vec<_>, Vec<_>) = waiting.drain(..).partition(|(scale, _)| *scale == key);
            *waiting = rest;
            done
        };
        for (_, done) in waiting {
            done(image.clone());
        }
    }
}

/// The pixels of a snapshot as RGBA with premultiplied alpha.
fn image_of(bitmap: &Bitmap) -> Option<PlatformMenuImage> {
    let format = bitmap.format()?;
    let is_bgra = if format == PixelFormat::BGRA8888 {
        true
    } else if format == PixelFormat::RGBA8888 {
        false
    } else {
        return None;
    };
    let pixel_size = bitmap.pixel_size();
    let (width, height) = (usize::try_from(pixel_size.width).ok()?, usize::try_from(pixel_size.height).ok()?);
    if width == 0 || height == 0 {
        return None;
    }
    let stride = width * 4;
    let mut pixels = vec![0; stride * height];
    bitmap.copy_pixels(PixelRect::default(), &mut pixels, i32::try_from(stride).ok()?);
    let premultiply = bitmap.alpha_format() == Some(AlphaFormat::Unpremul);
    for pixel in pixels.chunks_exact_mut(4) {
        if is_bgra {
            pixel.swap(0, 2);
        }
        if premultiply {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u16::from(*channel) * alpha + 127) / 255) as u8;
            }
        }
    }
    Some(PlatformMenuImage { pixel_size, pixels })
}
