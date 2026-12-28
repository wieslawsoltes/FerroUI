//! What the binding has for a single class of controls: the events it registers when somebody first asks for them, what its objects need beyond
//! their table, and the members .NET takes part in.
//!
//! Nothing else in the binding names these classes in a way that keeps them (a class test names only the identity of a class), so a program the
//! library is linked into has the parts of the classes it uses: what enters a class of .NET (`FerroClassMap`) offers its part and those of the
//! classes above it (`ferro_avalonia_class_<class>`). The shared library has them all when .NET asks for its table of functions ([`all`]).

use crate::managed_automation::{ShownText, SHOWN_TEXT};
use crate::managed_gestures::ManagedRecognizer;
use crate::managed_media::transitions_of;
use crate::managed_object::ManagedObject;
use crate::managed_panels::ManagedPanel;
use crate::managed_range::{ManagedFlyout, ManagedRange};
use crate::managed_top_level::ManagedTopLevel;
use crate::managed_trees::ChildList;
use crate::object_parts::{self, PartList, PartsOf};
use crate::offered::Offered;
use ferroui_base::animation::IPageTransition;
use ferroui_base::input::gesture_recognizers::GestureRecognizer;
use ferroui_base::interactivity::RoutedEvent;
use ferroui_base::media::{DrawingGroup, GeometryGroup, GradientBrush, PathFigure, PathGeometry, PolyBezierSegment, PolyLineSegment, PolylineGeometry, TransformGroup};
use ferroui_base::{BoxedValue, FerroObject, ObjectType, Ref, StyledProperty, TypeIdentity, TypeInfo};
use ferroui_controls::documents::Span;
use ferroui_controls::presenters::{ItemsPresenter, ScrollContentPresenter};
use ferroui_controls::primitives::{FlyoutBase, OverlayPopupHost, Popup, PopupFlyoutBase, RangeBase, SelectingItemsControl, Thumb};
use ferroui_controls::shapes::{Path, Shape};
use ferroui_controls::{
    AutoCompleteBox, CalendarDatePicker, Carousel, CarouselPage, CommandBar, ContextMenu, DataValidationErrors, DrawerPage, Expander, Flyout, Grid, ItemsControl, ItemsSource, MenuFlyout, MultiPage, NativeMenu, NavigationPage, NotificationCard, Page, Panel, PipsPagerTemplateSettings, ScrollViewer, Spinner, SplitView, TabControl, TabItem, TabbedPage, TableView, TextBlock, TextBox,
    ToolTip, TopLevel, TrayIcon, TransitioningContentControl, TreeView, TreeViewItem, VirtualizingCarouselPanel, VirtualizingPanel,
};
use std::any::TypeId;
use std::rc::Rc;

/// Finds a list of the children of an object by its number.
type ListsOf = fn(&FerroObject, i32, &mut dyn FnMut(&dyn ChildList));

/// The property an object has the items .NET has for it in.
pub(crate) type ItemsOf = fn() -> &'static StyledProperty<Option<ItemsSource>>;

/// Reads a transition between pages from its text.
type PageTransitionOf = fn(&str) -> Option<Rc<dyn IPageTransition>>;

/// Makes a value of FerroUI of an object of .NET.
type ValueOf = fn(ManagedObject) -> BoxedValue;

/// The part of one class.
pub(crate) struct ClassPart {
    class: &'static TypeIdentity,
    /// The events, by their names.
    events: &'static [(&'static str, fn() -> RoutedEvent)],
    /// Has FerroUI tell .NET what an object of the class does.
    connect: Option<fn(&Ref<FerroObject>)>,
    /// Tells an object of .NET what it has to know from the start.
    tell: Option<fn(&FerroObject)>,
    /// Replaces members in a table of the class for the hooks given.
    ///
    /// # Safety
    /// The table is one of the class.
    patch: Option<unsafe fn(*mut u8, u32)>,
    /// Calls a function with the list of children that has this number, where only this class has it (`FerroTreeList` in .NET).
    lists: Option<ListsOf>,
    /// Where an object has the items of .NET (`ferro_avalonia_items_changed`), where it is no items control.
    items: Option<ItemsOf>,
    /// Calls a function with the collection of an object that has its parts (`ferro_avalonia_set_parts`).
    parts: Option<PartsOf>,
    /// What reads a transition between pages from its text, for a class with a property for one.
    page_transition: Option<PageTransitionOf>,
    /// What an object of .NET is made as whose class derives from this one, which can not be made. Its constructor is known then.
    stand_in: Option<fn() -> &'static TypeInfo>,
    /// What the peer of a text box says of a text that is hidden.
    shown_text: Option<&'static ShownText>,
    /// Has the functions of the interfaces the class implements take its objects ([`crate::managed_views`]).
    views: Option<fn()>,
    /// The type of the values of a property that .NET has as objects, and such a value of one.
    object_value: Option<(fn() -> TypeId, ValueOf)>,
}

impl ClassPart {
    const fn of(class: &'static TypeIdentity) -> Self {
        Self { class, events: &[], connect: None, tell: None, patch: None, lists: None, items: None, parts: None, page_transition: None, stand_in: None, shown_text: None, views: None, object_value: None }
    }
}

static PARTS: Offered<ClassPart, COUNT> = Offered::new();

/// Where a popup goes, which the classes that have one take as a function of .NET.
const PLACEMENT: Option<(fn() -> TypeId, ValueOf)> = Some((crate::managed_popups::placement_type, crate::managed_popups::placement_by));

/// The classes that have something, with it. Few have one of these, and the classes above an object are looked through for those alone.
fn with<T: 'static>(what: fn(&'static ClassPart) -> Option<T>) -> impl Iterator<Item = (&'static TypeIdentity, T)> {
    PARTS.iter().filter_map(move |part| Some((part.class, what(part)?)))
}

/// The event `name` of the class `owner`, by its name in .NET.
pub(crate) fn event(owner: &str, name: &str) -> Option<RoutedEvent> {
    let (_, event) = PARTS.iter().filter(|part| part.class.name() == owner).flat_map(|part| part.events).find(|(known, _)| *known == name)?;
    Some(event())
}

/// Whether an object of a class needs something beyond its table ([`connect`]).
pub(crate) fn connects(class: &TypeInfo) -> bool {
    PARTS.iter().any(|part| part.connect.is_some() && class.derives_from(part.class))
}

/// The parts of a class and of those above it that have something for an object itself.
pub(crate) fn of(class: &TypeInfo) -> Vec<&'static ClassPart> {
    PARTS.iter().filter(|part| (part.connect.is_some() || part.tell.is_some()) && class.derives_from(part.class)).collect()
}

/// Tells the object .NET made for one of FerroUI with these parts what it has to know from the start.
pub(crate) fn tell(parts: &[&ClassPart], object: &FerroObject) {
    parts.iter().filter_map(|part| part.tell).for_each(|tell| tell(object));
}

/// What an object with these parts needs from the first time on that .NET knows it.
pub(crate) fn connect(parts: &[&ClassPart], object: &Ref<FerroObject>) {
    parts.iter().filter_map(|part| part.connect).for_each(|connect| connect(object));
}

/// Replaces members in the table of an object for the hooks given.
///
/// # Safety
/// `table` is a table of `object`.
pub(crate) unsafe fn patch(table: *mut u8, object: &FerroObject, hooks: u32) {
    for (_, patch) in with(|part| part.patch).filter(|(class, _)| object.get_type().derives_from(class)) {
        // SAFETY: the object is of the class, and a table starts with that of its base.
        unsafe { patch(table, hooks) };
    }
}

/// Calls a function with the list of children of an object that only its class has, by its number. Not at all for an object without it.
pub(crate) fn with_list(object: &FerroObject, which: i32, with: &mut dyn FnMut(&dyn ChildList)) {
    self::with(|part| part.lists).filter(|(class, _)| object.get_type().derives_from(class)).for_each(|(_, lists)| lists(object, which, with));
}

/// Where an object that is no items control has the items of .NET; none for one without items.
pub(crate) fn items(object: &FerroObject) -> Option<ItemsOf> {
    with(|part| part.items).find(|(class, _)| object.get_type().derives_from(class)).map(|(_, items)| items)
}

/// Calls a function with the collection of parts of an object; not at all for an object without one.
pub(crate) fn with_parts(object: &Ref<FerroObject>, with: &mut dyn FnMut(&dyn PartList)) {
    PARTS.iter().filter_map(|part| part.parts).any(|parts| parts(object, with));
}

/// The transition between pages a text says, for a property of an object: none for one of a class without such a property.
pub(crate) fn page_transition(object: &FerroObject, text: &str) -> Option<Rc<dyn IPageTransition>> {
    let (_, of) = with(|part| part.page_transition).find(|(class, _)| object.get_type().derives_from(class))?;
    of(text)
}

/// What an object is made as whose class derives from one that can not be made; none for a class that has nothing for that.
pub(crate) fn stand_in(class: &TypeInfo) -> Option<&'static TypeInfo> {
    let identity = class.identity()?;
    let made_as = PARTS.iter().filter(|part| std::ptr::eq(part.class, identity)).find_map(|part| part.stand_in)?;
    Some(made_as())
}

/// What the peers of text boxes say of a text that is hidden; none in a program without text boxes.
pub(crate) fn shown_text() -> Option<&'static ShownText> {
    PARTS.iter().find_map(|part| part.shown_text)
}

/// What makes a value of an object of .NET, for a property of a class here with values of a type; none for any other type.
pub(crate) fn object_value(of: TypeId) -> Option<ValueOf> {
    PARTS.iter().filter_map(|part| part.object_value).find(|(taken, _)| taken() == of).map(|(_, make)| make)
}

/// The functions that offer the part of one class each, and [`all`], which calls them.
macro_rules! class_parts {
    ($($function:ident: $class:ty { $($field:ident: $value:expr),* $(,)? })*) => {
        $(#[doc = concat!("Offers what the binding has for `", stringify!($class), "` alone. Never fails. Any thread.")]
        #[no_mangle]
        pub extern "C" fn $function() {
            static PART: ClassPart = ClassPart { $($field: $value,)* ..ClassPart::of(<$class as ObjectType>::IDENTITY) };
            PARTS.offer(&PART);
            if let Some(views) = PART.views {
                views();
            }
        })*

        /// How many there are.
        const COUNT: usize = [$(stringify!($function)),*].len();

        /// Offers the parts of all classes.
        pub(crate) fn all() {
            $($function();)*
        }
    };
}

class_parts! {
    ferro_avalonia_class_auto_complete_box: AutoCompleteBox {
        events: &[("TextChanged", || AutoCompleteBox::text_changed_event().as_routed_event())],
        connect: Some(|object| if let Some(control) = object.downcast_ref::<AutoCompleteBox>() { crate::managed_search::connect(object, control); }),
        items: Some(AutoCompleteBox::items_source_property),
    }
    ferro_avalonia_class_calendar_date_picker: CalendarDatePicker {
        connect: Some(|object| if let Some(picker) = object.downcast_ref::<CalendarDatePicker>() { crate::managed_search::connect_picker(object, picker); }),
    }
    ferro_avalonia_class_carousel: Carousel { page_transition: Some(transitions_of) }
    ferro_avalonia_class_carousel_page: CarouselPage { page_transition: Some(transitions_of) }
    ferro_avalonia_class_command_bar: CommandBar {
        events: &[
            ("Closed", || CommandBar::closed_event().as_routed_event()),
            ("Closing", || CommandBar::closing_event().as_routed_event()),
            ("Opened", || CommandBar::opened_event().as_routed_event()),
            ("Opening", || CommandBar::opening_event().as_routed_event()),
        ],
        connect: Some(|object| if let Some(bar) = object.downcast_ref::<CommandBar>() { crate::managed_lists::connect(object, bar); }),
        lists: Some(crate::managed_lists::lists_of_bar),
    }
    ferro_avalonia_class_context_menu: ContextMenu {
        connect: Some(|object| if let Some(menu) = object.downcast_ref::<ContextMenu>() { crate::managed_popups::connect_menu(object, menu); }),
        object_value: PLACEMENT,
    }
    // The themes show the errors of a control, and give them to a box in it.
    ferro_avalonia_class_data_validation_errors: DataValidationErrors {
        object_value: Some((TypeId::of::<Option<Vec<BoxedValue>>>, crate::managed_resources::entries_of)),
    }
    ferro_avalonia_class_drawer_page: DrawerPage {
        events: &[
            ("Closed", || DrawerPage::closed_event().as_routed_event()),
            ("Closing", || DrawerPage::closing_event().as_routed_event()),
            ("Opened", || DrawerPage::opened_event().as_routed_event()),
        ],
    }
    ferro_avalonia_class_drawing_group: DrawingGroup { parts: Some(object_parts::drawings_of_group) }
    ferro_avalonia_class_expander: Expander {
        events: &[
            ("Collapsing", || Expander::collapsing_event().as_routed_event()),
            ("Expanding", || Expander::expanding_event().as_routed_event()),
        ],
        page_transition: Some(transitions_of),
    }
    ferro_avalonia_class_flyout_base: FlyoutBase {
        connect: Some(|object| if let Some(flyout) = object.downcast_ref::<FlyoutBase>() { crate::managed_popups::connect_flyout(object, flyout); }),
        stand_in: Some(TypeInfo::register_constructor::<ManagedFlyout>),
    }
    ferro_avalonia_class_geometry_group: GeometryGroup { parts: Some(object_parts::geometries_of_group) }
    ferro_avalonia_class_gesture_recognizer: GestureRecognizer {
        patch: Some(crate::managed_gestures::patch),
        stand_in: Some(TypeInfo::register_constructor::<ManagedRecognizer>),
    }
    ferro_avalonia_class_gradient_brush: GradientBrush { parts: Some(object_parts::stops_of_gradient) }
    ferro_avalonia_class_grid: Grid { lists: Some(crate::managed_trees::lists_of_grid) }
    ferro_avalonia_class_items_control: ItemsControl { patch: Some(crate::managed::patch_items), lists: Some(crate::managed_lists::lists_of_items) }
    ferro_avalonia_class_items_presenter: ItemsPresenter { views: Some(crate::managed_views::scrolls) }
    ferro_avalonia_class_menu_flyout: MenuFlyout { lists: Some(crate::managed_lists::lists_of_menu) }
    ferro_avalonia_class_multi_page: MultiPage {
        lists: Some(crate::managed_lists::lists_of_pages),
        items: Some(MultiPage::items_source_property),
    }
    ferro_avalonia_class_native_menu: NativeMenu { parts: Some(object_parts::items_of_menu) }
    ferro_avalonia_class_navigation_page: NavigationPage { page_transition: Some(transitions_of) }
    ferro_avalonia_class_notification_card: NotificationCard {
        events: &[("NotificationClosed", || NotificationCard::notification_closed_event().as_routed_event())],
    }
    ferro_avalonia_class_overlay_popup_host: OverlayPopupHost { views: Some(crate::managed_views::is_placed) }
    ferro_avalonia_class_page: Page { connect: Some(|object| if let Some(page) = object.downcast_ref::<Page>() { crate::managed_pages::connect(page); }) }
    ferro_avalonia_class_panel: Panel { views: Some(crate::managed_views::has_places) }
    ferro_avalonia_class_path_figure: PathFigure { parts: Some(object_parts::segments_of_figure) }
    ferro_avalonia_class_path_geometry: PathGeometry { parts: Some(object_parts::figures_of_path) }
    ferro_avalonia_class_pips_pager_template_settings: PipsPagerTemplateSettings {
        connect: Some(|object| if let Some(settings) = object.downcast_ref::<PipsPagerTemplateSettings>() { crate::managed_made::connect(object, settings); }),
        tell: Some(crate::managed_made::tell_pages),
    }
    ferro_avalonia_class_poly_bezier_segment: PolyBezierSegment { parts: Some(object_parts::points_of_curves) }
    ferro_avalonia_class_poly_line_segment: PolyLineSegment { parts: Some(object_parts::points_of_lines) }
    ferro_avalonia_class_polyline_geometry: PolylineGeometry { parts: Some(object_parts::points_of_geometry) }
    ferro_avalonia_class_popup: Popup { object_value: PLACEMENT }
    ferro_avalonia_class_popup_flyout_base: PopupFlyoutBase {
        connect: Some(|object| if let Some(flyout) = object.downcast_ref::<PopupFlyoutBase>() { crate::managed_popups::connect_popup(object, flyout); }),
        patch: Some(crate::managed::patch_flyout),
        stand_in: Some(TypeInfo::register_constructor::<Flyout>),
        object_value: PLACEMENT,
    }
    ferro_avalonia_class_range_base: RangeBase { stand_in: Some(TypeInfo::register_constructor::<ManagedRange>) }
    ferro_avalonia_class_scroll_content_presenter: ScrollContentPresenter { views: Some(crate::managed_views::has_anchors) }
    ferro_avalonia_class_scroll_viewer: ScrollViewer {
        connect: Some(|object| if let Some(viewer) = object.downcast_ref::<ScrollViewer>() { crate::managed_scroll::connect(viewer); }),
    }
    ferro_avalonia_class_selecting_items_control: SelectingItemsControl { patch: Some(crate::managed_selection::patch) }
    ferro_avalonia_class_shape: Shape {
        patch: Some(crate::managed::patch_shape),
        stand_in: Some(TypeInfo::register_constructor::<Path>),
    }
    ferro_avalonia_class_span: Span { lists: Some(crate::managed_trees::lists_of_span) }
    ferro_avalonia_class_spinner: Spinner { events: &[("Spin", || Spinner::spin_event().as_routed_event())] }
    ferro_avalonia_class_split_view: SplitView {
        events: &[
            ("PaneClosed", || SplitView::pane_closed_event().as_routed_event()),
            ("PaneClosing", || SplitView::pane_closing_event().as_routed_event()),
            ("PaneOpened", || SplitView::pane_opened_event().as_routed_event()),
            ("PaneOpening", || SplitView::pane_opening_event().as_routed_event()),
        ],
    }
    ferro_avalonia_class_tab_control: TabControl { page_transition: Some(transitions_of) }
    // The styles of .NET show which tab is selected.
    ferro_avalonia_class_tab_item: TabItem {
        connect: Some(|object| if let Some(tab) = object.downcast_ref::<TabItem>() { tab.leave_indicator_to_theme(); }),
    }
    ferro_avalonia_class_tabbed_page: TabbedPage { page_transition: Some(transitions_of) }
    ferro_avalonia_class_table_view: TableView { lists: Some(crate::managed_trees::lists_of_table) }
    ferro_avalonia_class_text_block: TextBlock { lists: Some(crate::managed_trees::lists_of_block) }
    ferro_avalonia_class_text_box: TextBox {
        events: &[
            ("TextChanged", || TextBox::text_changed_event().as_routed_event()),
            ("TextChanging", || TextBox::text_changing_event().as_routed_event()),
        ],
        shown_text: Some(&SHOWN_TEXT),
    }
    ferro_avalonia_class_thumb: Thumb {
        events: &[
            ("DragStarted", || Thumb::drag_started_event().as_routed_event()),
            ("DragDelta", || Thumb::drag_delta_event().as_routed_event()),
            ("DragCompleted", || Thumb::drag_completed_event().as_routed_event()),
        ],
    }
    ferro_avalonia_class_tool_tip: ToolTip {
        events: &[("ToolTipOpening", || ToolTip::tool_tip_opening_event().as_routed_event())],
        object_value: PLACEMENT,
    }
    ferro_avalonia_class_top_level: TopLevel { stand_in: Some(TypeInfo::register_constructor::<ManagedTopLevel>) }
    ferro_avalonia_class_transform_group: TransformGroup { parts: Some(object_parts::transforms_of_group) }
    ferro_avalonia_class_transitioning_content_control: TransitioningContentControl {
        events: &[("TransitionCompleted", || TransitioningContentControl::transition_completed_event().as_routed_event())],
        page_transition: Some(transitions_of),
    }
    // They are parts of an application, which every program has.
    ferro_avalonia_class_tray_icon: TrayIcon { parts: Some(object_parts::icons_of_application) }
    ferro_avalonia_class_tree_view: TreeView {
        patch: Some(crate::managed_selection::patch_tree),
        views: Some(crate::managed_views::navigates),
    }
    ferro_avalonia_class_tree_view_item: TreeViewItem {
        events: &[
            ("Collapsed", || TreeViewItem::collapsed_event().as_routed_event()),
            ("Expanded", || TreeViewItem::expanded_event().as_routed_event()),
        ],
    }
    ferro_avalonia_class_virtualizing_carousel_panel: VirtualizingCarouselPanel { views: Some(crate::managed_views::scrolls) }
    ferro_avalonia_class_virtualizing_panel: VirtualizingPanel {
        patch: Some(crate::managed_panels::patch),
        stand_in: Some(TypeInfo::register_constructor::<ManagedPanel>),
    }
}
