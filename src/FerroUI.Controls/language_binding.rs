//! What a binding of another language hears of the selections of its controls (docs/c-abi.md): the feature `language-binding`. What a content
//! presenter leaves to it is in [`content`], and the handler of the input of a menu in [`menus`].
//!
//! The items of a binding are its own, and FerroUI knows them by their places. So a binding is told a change of a selection in one call, by
//! the ranges of the indexes that joined it and left it: neither a list of items nor the arguments of an event are made for it. The selection
//! itself is read where the model has it ([`selected`]).
//!
//! A binding keeps the list of the selected items an application asks for, the value of the selected item, and what is selected
//! when the items are others ([`InternalSelectionModel::leave_items`](crate::selection::InternalSelectionModel)).
//!
//! A window of a binding can have a platform the binding has for it, beside the one FerroUI made: [`GivenPlatform`].

pub mod content;
pub mod menus;

use crate::application_lifetimes::ClassicDesktopStyleApplicationLifetime;
use crate::notifications::{NotificationCard, WindowNotificationManager};
use crate::platform::PlatformRequestedDrawnDecoration;
use crate::presenters::ScrollContentPresenter;
use crate::primitives::popup_positioning::{IManagedPopupPositionerPopup, IPopupPositioner, PopupPositionerParameters};
use crate::primitives::{OverlayPopupHost, PopupRoot, SelectingItemsControl};
use crate::selection::{ISelectionModel, IndexRange, InternalSelectionModel, SelectionModel};
use crate::{Carousel, ContentControl, Control, DefinitionBase, Design, Grid, ItemsControl, ItemsSource, MenuFlyout, PreviewTarget, ScrollViewer, SelectionMode, TabbedPage, TableViewColumn, TableViewColumnHeader, TextBlock, TopLevel, TreeView, VirtualizingCarouselPanel, VirtualizingStackPanel};
use ferroui_base::animation::SlideAxis;
use ferroui_base::collections::FerroList;
use ferroui_base::data::model::INotifyPropertyChanged;
use ferroui_base::data::BindingBase;
use ferroui_base::input::{Cursor, ICommandSource, InputElement};
use ferroui_base::language_binding::is_own;
use ferroui_base::reactive::IDisposable;
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, PixelPoint, Point, Ref, Size, StyledElement};
use std::cell::Cell;
use std::rc::Rc;

/// The grid a row or a column belongs to.
pub fn grid_of(definition: &DefinitionBase) -> Option<Ref<Grid>> {
    definition.parent()
}

/// What happens to the selection of a control that has the model of FerroUI.
#[derive(Clone, Copy)]
pub enum SelectionChange<'a> {
    /// Items joined it, and others left it.
    Changed {
        /// The indexes of those that joined.
        joined: &'a [IndexRange],
        /// The indexes of those that left, without the ones in `gone`.
        left: &'a [IndexRange],
        /// The items that left the source with the same change.
        gone: Option<&'a [Option<BoxedValue>]>,
        /// Whether the indexes of `left` are those of the items the control has now.
        is_known: bool,
        /// Whether the selected index and the selected item may have changed with it, which is not told in another way.
        has_properties: bool,
    },
    /// A property of the model has another value: the selected index and the selected item where no [`Changed`](Self::Changed)
    /// follows, the source, and all of them for a model that is watched ([`watch`]).
    Property(&'a str),
    /// The indexes from `start` on are others by `delta`, for a model that is watched.
    Indexes {
        /// The first of them.
        start: i32,
        /// How much is added to each.
        delta: i32,
    },
    /// All items are others: the binding selects those again that it still finds.
    Reset,
    /// Nothing is selected any more.
    Lost,
}

/// The name of the class of a control. The type of a class of the binding has all of it, and a reader of a screen is told the name without the
/// namespace, the classes around it and the types a generic one is for.
pub(crate) fn class_name(control: &Control) -> &'static str {
    let name = control.get_type().name();
    if !is_own(control) {
        return name;
    }
    let name = name.split('[').next().unwrap_or(name);
    name.rsplit(['.', '+']).next().unwrap_or(name)
}

/// The first text the content of a control of the binding shows, itself or one below it in the logical tree: the name of an element that has none
/// of its own. None for content that is no element.
pub(crate) fn first_text(control: &Control, content: &BoxedValue) -> Option<String> {
    let content = is_own(control).then(|| Control::from_boxed(content))??;
    let shown = |element: &StyledElement| element.downcast_ref::<TextBlock>()?.text().filter(|text| !text.trim().is_empty());
    content.get_self_and_logical_descendants().find_map(|element| shown(&element))
}

/// The functions of a binding FerroUI calls.
#[derive(Clone, Copy)]
pub struct Hooks {
    /// Whether the binding has an object for a control.
    pub is_own: fn(&FerroObject) -> bool,
    /// Something happened to the selection of a control of the binding.
    pub selection: fn(&SelectingItemsControl, SelectionChange<'_>),
    /// Items left the selection of a tree of the binding, and others joined it.
    pub tree_selection: fn(&TreeView, &[Option<BoxedValue>], &[Option<BoxedValue>]),
    /// A control gives an element values that are from an object of the binding, as a table gives a cell those of the column, or takes them away.
    /// The function given does it, once: what the binding has beside them goes with them.
    pub copied: fn(&FerroObject, &[Copied<'_>], &mut dyn FnMut()),
    /// So many updates of a control run now, in which what is to be selected waits: one began or ended.
    pub updates: fn(&SelectingItemsControl, i32),
    /// Makes the binding of a content to the item an element of the binding shows, which is an object of the binding.
    pub item: fn() -> Rc<dyn BindingBase>,
    /// An element shows the value of a property of the control whose template it is in: what the binding has beside the two follows, after them.
    pub bound: fn(&FerroObject, &'static FerroProperty, &FerroObject) -> Option<Rc<dyn IDisposable>>,
    /// An object whose class of the binding is a command source by itself, as one.
    pub command_source: fn(&FerroObject) -> Option<Rc<dyn ICommandSource>>,
}

/// A value a control gives an element.
#[derive(Clone, Copy)]
pub struct Copied<'a> {
    /// The property that gets it.
    pub property: &'static FerroProperty,
    /// Where it is from.
    pub from: CopiedFrom<'a>,
    /// Whether the element keeps who gives the property its value otherwise ([`FerroObject::set_current_value`]).
    pub is_current: bool,
}

/// Where a value is from that a control gives an element.
#[derive(Clone, Copy)]
pub enum CopiedFrom<'a> {
    /// There is none any more.
    Nothing,
    /// Another object has it, in a property.
    Property(&'a FerroObject, &'static FerroProperty),
    /// It is the item a container is prepared for.
    Item,
}

impl<'a> Copied<'a> {
    /// The value of a property of another object, or none.
    pub(crate) fn of(property: &'static FerroProperty, from: Option<(&'a FerroObject, &'static FerroProperty)>) -> Self {
        Self { property, from: from.map_or(CopiedFrom::Nothing, |(object, property)| CopiedFrom::Property(object, property)), is_current: false }
    }
}

ferroui_base::ferro_thread_local! {
    static HOOKS: Cell<Option<&'static Hooks>> = const { Cell::new(None) };
}

/// Sets the functions of the binding of this thread.
pub fn set_hooks(hooks: &'static Hooks) {
    HOOKS.with(|slot| slot.set(Some(hooks)));
}

/// The functions of the binding, where it has an object for a control.
#[inline]
pub(crate) fn hooks_of(control: &FerroObject) -> Option<&'static Hooks> {
    HOOKS.with(Cell::get).filter(|hooks| (hooks.is_own)(control))
}

/// Gives an element values with `write`, and has the binding give it what it has beside them.
pub(crate) fn copy_values(target: &FerroObject, values: &[Copied<'_>], write: impl FnOnce()) {
    let Some(hooks) = HOOKS.with(Cell::get) else { return write() };
    let mut write = Some(write);
    (hooks.copied)(target, values, &mut || {
        if let Some(write) = write.take() {
            write();
        }
    });
}

/// Binds what the binding has beside a property of an element to what it has beside that of a control, once FerroUI has bound the two.
pub(crate) fn bind_beside(target: &FerroObject, property: &'static FerroProperty, from: &FerroObject) -> Option<Rc<dyn IDisposable>> {
    HOOKS.with(Cell::get).and_then(|hooks| (hooks.bound)(target, property, from))
}

/// Whether the panel of a container that is cleared gives it to another item after this one, and only hides it until then. An item that is its own
/// container has the key of its panel as well, and is never cleared.
pub fn is_reused(container: &Control) -> bool {
    [VirtualizingStackPanel::recycle_key_property(), VirtualizingCarouselPanel::recycle_key_property()].into_iter().any(|key| container.get_value(key).is_some())
}

/// Takes the theme, the template and the content away from a control an application gets from another one, with `write`.
pub(crate) fn clear_content(control: &ContentControl, write: impl FnOnce()) {
    let properties = [StyledElement::theme_property().as_property(), ContentControl::content_template_property().as_property(), ContentControl::content_property().as_property()];
    copy_values(control, &properties.map(|property| Copied::of(property, None)), write);
}

/// An object of the binding as a command source, where its class there is one.
pub(crate) fn command_source_of(object: &FerroObject) -> Option<Rc<dyn ICommandSource>> {
    hooks_of(object).and_then(|hooks| (hooks.command_source)(object))
}

/// The binding of a content to the item of an object of the binding.
pub(crate) fn item_binding(object: &FerroObject) -> Option<Rc<dyn BindingBase>> {
    hooks_of(object).map(|hooks| (hooks.item)())
}

/// Gives a scroll viewer the extent of its content, as its presenter does.
pub fn set_extent(viewer: &ScrollViewer, value: Size) {
    viewer.set_extent(value);
}

/// Gives a scroll viewer the size of its viewport, as its presenter does.
pub fn set_viewport(viewer: &ScrollViewer, value: Size) {
    viewer.set_viewport(value);
}

/// Has a presenter take the scroll viewer above it, which it does by itself when it comes into a tree.
pub fn attach_to_scroll_viewer(presenter: &ScrollContentPresenter) {
    presenter.attach_to_scroll_viewer();
}

/// Gives a column of a table the width the layout found for it.
pub fn set_actual_width(column: &TableViewColumn, value: f64) {
    column.set_actual_width(value);
}

/// Gives the header of a column its column, as the presenter of the headers does.
pub fn set_header_column(header: &TableViewColumnHeader, column: Option<Ref<TableViewColumn>>) {
    header.set_column(column);
}

/// Who runs the main loop of an application and shuts its dispatcher down where that is not FerroUI: the dispatcher of a language binding, whose loops
/// run the jobs of both.
#[derive(Clone, Copy)]
pub struct MainLoopHost {
    /// Runs a main loop until the dispatcher shuts down.
    pub run: fn(),
    /// Shuts the dispatcher down.
    pub end: fn(),
}

/// Has the dispatcher of a binding run the main loop of an application.
pub fn host_main_loop(lifetime: &ClassicDesktopStyleApplicationLifetime, host: MainLoopHost) {
    lifetime.set_main_loop_host(host);
}

/// Asks a lifetime for a shutdown as a platform does, and says whether somebody cancelled it. One that was disposed does not listen.
pub fn request_shutdown(lifetime: &ClassicDesktopStyleApplicationLifetime, is_os_shutdown: bool) -> bool {
    lifetime.request_shutdown(is_os_shutdown)
}

/// Installs a manager of notifications in the adorner layer of a window, as one that is made for the window does.
pub fn install_notifications(manager: &WindowNotificationManager, window: &Ref<TopLevel>) {
    manager.install_from_top_level(window);
}

/// The notifications a manager shows.
pub fn notifications(manager: &WindowNotificationManager) -> Vec<Ref<NotificationCard>> {
    manager.notifications()
}

/// The control the previewer shows for `target`, with the control the binding has for it to be previewed with, and the data context it has for a data
/// template.
pub fn preview(target: &PreviewTarget, preview_with: Option<Ref<Control>>, data_context: Option<BoxedValue>) -> Option<Ref<Control>> {
    Design::create_preview(target, || preview_with, || data_context)
}

/// Begins an update of a control: what is selected waits for its end.
pub fn begin_update(control: &SelectingItemsControl) {
    control.begin_updating();
}

/// Ends an update the binding began. What is to be selected after the last one is for the binding to say, after [`take_source`].
pub fn end_update(control: &SelectingItemsControl) {
    control.forget_update();
}

/// Has the selection of a control be one of the items the control has now.
pub fn take_source(control: &SelectingItemsControl) {
    let model = own_model(control);
    if let Some(source) = control.items_view().try_get_initialized_source() {
        model.set_source(Some(source));
    }
}

/// Selects one item of a control, or none for -1, and returns the index that is selected then. With `is_untold` the binding hears of it only what a
/// change of the items does meanwhile: it makes the change, and keeps what it has of the selection itself.
pub fn select(control: &SelectingItemsControl, index: i32, is_untold: bool) -> i32 {
    control.change_untold(is_untold, || {
        let model = own_model(control);
        model.set_selected_index(index);
        model.selected_index()
    })
}

/// Runs another change of the binding, which it is told of, also where it makes this one below [`select`].
pub fn told<R>(control: &SelectingItemsControl, change: impl FnOnce() -> R) -> R {
    control.change_untold(false, change)
}

/// Selects the items at these places, or the first of them where a control selects one only, unless some are selected.
pub fn select_marked(control: &SelectingItemsControl, places: &[i32]) {
    if places.is_empty() || control.selection().count() > 0 {
        return;
    }
    let count = if control.selection_mode().contains(SelectionMode::MULTIPLE) { places.len() } else { 1 };
    places[..count].iter().for_each(|place| control.selection().select(*place));
}

/// Selects the first item of a control where one is always selected and none is.
pub fn select_first(control: &SelectingItemsControl) {
    control.select_first_if_always_selected();
}

/// The model of a control, which is made where there is none.
pub fn own_model(control: &SelectingItemsControl) -> Rc<dyn ISelectionModel> {
    let model = control.selection();
    if let Some(own) = model.as_internal_selection_model() {
        own.leave_items();
    }
    model
}

/// Has the own model of a control select what the list of the selected items of the binding has, in one change with `select`. The list does not follow
/// it ([`is_listed`]).
pub fn select_listed(control: &SelectingItemsControl, select: impl FnOnce(&SelectionModel<BoxedValue>)) {
    if let Some(own) = own_model(control).as_internal_selection_model() {
        own.select_listed(select);
    }
}

/// Whether the list of the selected items of the binding follows the change of the selection it is told now: the list did not make it, and does not say
/// afterwards what is selected.
pub fn is_listed(control: &SelectingItemsControl) -> bool {
    control.known_selection().is_some_and(|model| model.as_internal_selection_model().is_some_and(InternalSelectionModel::is_followed))
}

/// The inlines of a text block, `None` where nobody asked for them yet: a leaf reads them, and makes nothing.
pub fn known_inlines(block: &TextBlock) -> Option<crate::documents::InlineCollection> {
    block.known_inlines()
}

/// The list of the items a control has itself, as those a theme gives it: `None` where it has none yet, and where it shows an items source. A leaf reads it, and makes nothing.
#[doc(hidden)]
pub fn known_items(control: &ItemsControl) -> Option<Rc<FerroList<Option<BoxedValue>>>> {
    control.items().known_list()
}

/// That of a menu, as [`known_items`].
#[doc(hidden)]
pub fn known_items_of_menu(menu: &MenuFlyout) -> Option<Rc<FerroList<Option<BoxedValue>>>> {
    menu.known_items().known_list()
}

/// That of a menu for the first who asks for it: the items of a document that wait for a reader are made then. `None` only where the menu shows an items source.
#[doc(hidden)]
pub fn items_of_menu(menu: &MenuFlyout) -> Option<Rc<FerroList<Option<BoxedValue>>>> {
    let items = menu.items();
    (!items.is_read_only()).then(|| items.writable_source())
}

/// The model a control has.
pub fn model_of(control: &SelectingItemsControl) -> Option<Rc<dyn ISelectionModel>> {
    control.known_selection()
}

/// The indexes a model has selected.
pub enum Selected {
    /// The one index of a model that selects one, or -1.
    One(i32),
    /// The ranges of the others.
    Many(Rc<Vec<IndexRange>>),
}

/// What is selected in a model: the ranges are those the model has, until it changes.
pub fn selected(model: &SelectionModel<BoxedValue>) -> Selected {
    if model.single_select() || !model.node().ranges_enabled() {
        Selected::One(model.selected_index())
    } else {
        Selected::Many(model.node().ranges())
    }
}

/// The items a model selects as soon as it has a source: they are among those of the source.
pub fn select_with_source(model: &SelectionModel<BoxedValue>, items: ItemsSource) {
    model.set_init_selected_items(items);
}

/// Has a binding be told what happens to a model that belongs to no control, as long as that lives: every property, and what the control would tell of
/// it.
pub fn follow(model: &SelectionModel<BoxedValue>, tell: Rc<dyn Fn(SelectionChange<'_>)>) {
    let to = tell.clone();
    model.property_changed().add(Rc::new(move |name: &str| to(SelectionChange::Property(name))));
    let to = tell.clone();
    model.selection_changed(move |e| e.tell(false, |change| to(change))).detach();
    let to = tell.clone();
    model.lost_selection(move || to(SelectionChange::Lost)).detach();
    let to = tell.clone();
    model.source_reset(move || to(SelectionChange::Reset)).detach();
    model.indexes_changed(move |e| tell(SelectionChange::Indexes { start: e.start_index(), delta: e.delta() })).detach();
}

/// Has the binding be told every property of a model, and the indexes that are others.
pub fn watch(model: &InternalSelectionModel, is_watched: bool) {
    model.watch(is_watched);
}

/// A popup on the overlay layer as what its positioner places.
pub fn placed_popup(host: &OverlayPopupHost) -> Rc<dyn IManagedPopupPositionerPopup> {
    host.placed_popup()
}

/// The axis the pages of a carousel slide on, none where its transition slides nothing.
pub fn transition_axis(carousel: &Carousel) -> Option<SlideAxis> {
    carousel.get_transition_axis()
}

/// The first tab of a page that can be chosen, from the index `start` on in steps of `direction`, -1 for none.
pub fn next_enabled_tab(page: &TabbedPage, start: i32, direction: i32) -> i32 {
    page.find_next_enabled_tab(start, direction)
}

/// The platform a binding has for a window. FerroUI's own shows the window; this one is told what a platform is told and offers features, which come before
/// those of the own one.
pub trait GivenPlatform: ferroui_base::platform::IOptionalFeatureProvider {
    /// The window shows a cursor, the default one for `None`. It is that of `element` where that has one of its name.
    fn set_cursor(&self, cursor: Option<&Cursor>, element: Option<&Ref<InputElement>>);

    /// The decorations the platform wants the window to draw, `None` for one that says nothing of them.
    fn drawn_decorations(&self) -> Option<PlatformRequestedDrawnDecoration> {
        None
    }

    /// Where a point of the window is on the screens, `None` for a platform that leaves it to FerroUI's own.
    fn point_to_screen(&self, _point: Point) -> Option<PixelPoint> {
        None
    }

    /// Where a point of the screens is in the window, `None` for a platform that leaves it to FerroUI's own.
    fn point_to_client(&self, _point: PixelPoint) -> Option<Point> {
        None
    }

    /// Makes a popup of the platform, which is asked for each one. `None` where it makes none for the window: the popup is drawn in that.
    fn create_popup(&self) -> Option<Box<dyn GivenPopup>>;

    /// Has the platform of a popup place it, whenever FerroUI's own places it. `window` is where the window is on the screens that the place is in.
    fn place_popup(&self, parameters: &PopupPositionerParameters, window: Option<PixelPoint>);

    /// The platform as the binding knows it.
    fn as_any(&self) -> &dyn std::any::Any;
}

/// A popup the platform of a binding made. It goes with this value, unless a root got it: FerroUI's own platform has no window for it then.
pub trait GivenPopup {
    /// The popup is the platform of `root`, and goes when that closes.
    fn give_to(self: Box<Self>, root: &PopupRoot);
}

/// The positioner of a popup that has a platform of a binding.
struct BothPositioners {
    own: Rc<dyn IPopupPositioner>,
    given: Rc<dyn GivenPlatform>,
    window: Option<Ref<TopLevel>>,
}

impl IPopupPositioner for BothPositioners {
    fn update(&self, parameters: PopupPositionerParameters) {
        self.own.update(parameters);
        let window = self.window.as_ref().and_then(|window| window.platform_impl());
        self.given.place_popup(&parameters, window.map(|platform| platform.point_to_screen(Point::default())));
    }
}

/// What places the popup of a root: beside FerroUI's own positioner the one of the platform a binding has for it.
pub(crate) fn popup_positioner(root: &PopupRoot, own: Rc<dyn IPopupPositioner>) -> Rc<dyn IPopupPositioner> {
    match root.given_platform() {
        Some(given) => Rc::new(BothPositioners { own, given: given.clone(), window: root.parent_top_level() }),
        None => own,
    }
}

/// Gives a window the platform a binding has for it; the first one stays.
pub fn give_platform(window: &TopLevel, platform: Rc<dyn GivenPlatform>) {
    window.set_given_platform(platform);
}

/// The platform a binding gave a window.
pub fn given_platform(window: &TopLevel) -> Option<&Rc<dyn GivenPlatform>> {
    window.given_platform()
}

/// The input method of the platform a binding gave the window `root` is, if that has one.
pub(crate) fn given_input_method(root: &InputElement) -> Option<Rc<dyn ferroui_base::input::text_input::ITextInputMethodImpl>> {
    let given: &dyn ferroui_base::platform::IOptionalFeatureProvider = &**root.downcast_ref::<TopLevel>()?.given_platform()?;
    given.try_get::<dyn ferroui_base::input::text_input::ITextInputMethodImpl>()
}

/// Tells the platform a binding gave the window `root` is, which cursor that shows.
pub(crate) fn show_cursor(root: &InputElement, cursor: Option<&Cursor>, element: Option<&Ref<InputElement>>) {
    if let Some(platform) = root.downcast_ref::<TopLevel>().and_then(TopLevel::given_platform) {
        platform.set_cursor(cursor, element);
    }
}
