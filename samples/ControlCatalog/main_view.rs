//! Port of `MainView.xaml.cs`: the class of the document `MainView.xaml`.

use crate::markup::xaml_class;
use crate::models::{HomeSection, PageItem};
use crate::view_models::MainWindowViewModel;
use ferroui_base::data::model::INotifyPropertyChanged;
use ferroui_base::input::{
    FocusChangedEventArgs, FocusChangingEventArgs, FocusManager, InputElement, InputElementImpl, InputElementImplExt,
    Key, KeyDeviceType, KeyEventArgs, KeyModifiers, NavigationMethod, TappedEventArgs,
};
use ferroui_base::interactivity::{IRoutedEventArgs, InteractiveImpl, RoutedEventHandlerToken};
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::metadata::from_markup_value;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::utilities::UriRef;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, BoxedValue, FerroObjectImpl, Ref, StyledElementImpl,
    StyledElementImplExt, TypeInfo, VisualImpl, VisualImplExt, VisualTreeAttachmentEventArgs, WeakRef,
};
use ferroui_base::Thickness;
use ferroui_controls::navigation::NavigationMode;
use ferroui_controls::primitives::TemplatedControlImpl;
use ferroui_controls::{
    box_item, unbox_item, Application, AutoSuggestBox, AutoSuggestionBoxTextChangeReason, Button, ContentPage, Control,
    ControlImpl, Frame, FramePage, IconElement, ItemsControl, ItemsSource, NavigationPage, NavigationView,
    NavigationViewBackButtonVisible, NavigationViewDisplayMode, NavigationViewItem, Page, PageImpl, PageType, PathIcon,
    TitleBar, TopLevel, Window, WindowState,
};
use ferroui_controls::chrome::TitleBarDecorations;
use ferroui_base::reactive::IDisposable;
use mini_mvvm::{delay, start_async};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// The greatest width of the search box in the title bar of the shell, and its greatest height there.
const SEARCH_BOX_WIDTH: f64 = 500.0;
const SEARCH_BOX_MAX_HEIGHT: f64 = 40.0;

/// The height of the row of the toggle and back buttons of a minimal pane, above the content.
const MINIMAL_CONTENT_TOP: f64 = 48.0;

/// Where focus should return when going back to a previous `Frame` entry.
#[derive(Clone, Debug)]
enum BackFocusTarget {
    /// A card button on `HomePage` or `SectionPage` whose `PageItem` has this header.
    Card(String),
    /// A `NavigationViewItem` in the pane whose `PageItem` has this header.
    PaneItem(String),
    /// The first focusable element of the restored page.
    FirstFocusable,
}

/// The main view of the catalog: a page whose content is a navigation view. Its pane lists the
/// home page, the sections with their pages and the settings page; its frame shows them, each page
/// in a navigation page of its own so a gallery can push samples on it. Not as in upstream, whose
/// main view is a drawer page (see `MainView.xaml`).
#[repr(C)]
pub struct MainView {
    base: ContentPage,
    /// The items of the pane and the pages they stand for: the home page, the sections (their own
    /// pages) and the pages of the sections.
    entries: RefCell<Vec<(Ref<NavigationViewItem>, Rc<PageItem>)>>,
    /// The items of the sections, to open and hide them with the sections of the view model.
    section_items: RefCell<Vec<(Ref<NavigationViewItem>, Rc<HomeSection>)>>,
    /// The page item and the page the next navigation of the frame shows.
    pending: RefCell<Option<(Rc<PageItem>, Ref<Page>)>>,
    /// Focus method requested for the next forward `Frame` navigation (when opened from inside the
    /// content frame, e.g. activating a card).
    pending_forward_focus: Cell<Option<NavigationMethod>>,
    /// Focus method requested for the next back `Frame` navigation.
    pending_back_focus: Cell<Option<NavigationMethod>>,
    /// Parallel to `ContentFrame`'s back stack: the control that opened each page.
    back_focus_stack: RefCell<Vec<BackFocusTarget>>,
    /// Focus lost to `None` within the current input turn (e.g. when a `MiniCommand` temporarily
    /// disables its card button before invoking navigation).
    recent_lost_focus: RefCell<Option<(WeakRef<InputElement>, bool)>>,
    recent_lost_focus_gen: Cell<u64>,
    /// Set while the pane follows the view model, so that its selection does not navigate.
    following: Cell<bool>,
    /// Set while the pane navigates to a selected item: the navigation view toggles the expansion of
    /// the item after the selection, so the section is not opened for it first.
    selecting: Cell<bool>,
    built: Cell<bool>,
    /// Whether the title bar of the shell is shown (not in upstream, see `MainView.xaml`).
    title_bar_active: Cell<bool>,
    /// The title bar decorations of the window before the title bar of the shell hid the title of
    /// the window, to give them back.
    saved_title_bar_decorations: Cell<Option<TitleBarDecorations>>,
    window_subscription: RefCell<Option<Rc<dyn IDisposable>>>,
    back_requested_handler: RefCell<Option<(WeakRef<TopLevel>, RoutedEventHandlerToken)>>,
    /// The logo of the pane header, shown only while the title bar of the shell is not (it has the
    /// logo and the title itself, and WinUI Gallery has no pane header).
    pane_logo: RefCell<Option<Ref<Control>>>,
}

ferro_class!(MainView: ContentPage);
ferro_impl_classes!(MainView: FerroObjectImpl, LayoutableImpl, InteractiveImpl, ControlImpl, TemplatedControlImpl, PageImpl);
ferro_class_info!(MainView {
    new: MainView::new,
    markup: {
        properties: [
            ViewModel: Rc<MainWindowViewModel> { get: |this: &Ref<MainView>| this.view_model() },
        ],
        methods: [
            fn FerroIcon_OnTapped(Option<BoxedValue>, Rc<dyn IRoutedEventArgs>) =>
                |this: &Ref<MainView>, sender: Option<BoxedValue>, e: Rc<dyn IRoutedEventArgs>| {
                    if let Some(e) = e.downcast_ref::<TappedEventArgs>() {
                        this.ferro_icon_on_tapped(&sender, e)
                    }
                },
        ],
    },
});
xaml_class!(MainView, "/MainView.xaml");

#[ferroui_base::ferro_override]
impl StyledElementImpl for MainView {
    fn style_key_override(_this: &Self) -> &'static TypeInfo {
        MainView::TYPE
    }

    fn on_data_context_changed(this: &Self) {
        Self::parent_on_data_context_changed(this);

        if let Some(view_model) = this.try_view_model() {
            this.set_up_shell(&view_model);
            view_model.navigate_to_item(&view_model.home_item());
        }
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for MainView {
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);

        if this.data_context().is_none() {
            return;
        }

        let top_level = TopLevel::get_top_level(Some(this)).expect("the view is attached to a top level");
        this.follow_window(&top_level);

        let insets = top_level.insets_manager();
        if let Some(insets) = insets {
            let view_model = this.view_model();
            // In real life application these events should be unsubscribed to avoid memory leaks.
            view_model.set_safe_area_padding(insets.safe_area_padding());
            {
                let (view_model, insets_for_handler) = (view_model.clone(), insets.clone());
                insets.safe_area_changed(Rc::new(move |_| {
                    view_model.set_safe_area_padding(insets_for_handler.safe_area_padding());
                }));
            }

            view_model.set_display_edge_to_edge(insets.display_edge_to_edge_preference());
            view_model.set_is_system_bar_visible(insets.is_system_bar_visible().unwrap_or(true));

            let weak_view_model = Rc::downgrade(&view_model);
            view_model.property_changed().add(Rc::new(move |property_name: &str| {
                let Some(view_model) = weak_view_model.upgrade() else { return };
                let insets = insets.clone();
                let property_name = property_name.to_string();
                drop(start_async(async move {
                    if property_name == "DisplayEdgeToEdge" {
                        insets.set_display_edge_to_edge_preference(view_model.display_edge_to_edge());
                    } else if property_name == "IsSystemBarVisible" {
                        insets.set_is_system_bar_visible(Some(view_model.is_system_bar_visible()));
                    }

                    // Give the OS some time to apply new values and refresh the view model.
                    delay(Duration::from_millis(100)).await;
                    view_model.set_display_edge_to_edge(insets.display_edge_to_edge_preference());
                    view_model.set_is_system_bar_visible(insets.is_system_bar_visible().unwrap_or(true));
                }));
            }));
        }
    }
}

#[ferroui_base::ferro_override]
impl InputElementImpl for MainView {
    fn on_got_focus(this: &Self, e: &FocusChangedEventArgs) {
        Self::parent_on_got_focus(this, e);
        this.recent_lost_focus_gen.set(this.recent_lost_focus_gen.get().wrapping_add(1));
        *this.recent_lost_focus.borrow_mut() = None;
    }

    fn on_losing_focus(this: &Self, e: &FocusChangingEventArgs) {
        Self::parent_on_losing_focus(this, e);
        let gen = this.recent_lost_focus_gen.get().wrapping_add(1);
        this.recent_lost_focus_gen.set(gen);
        if e.new_focused_element().is_none() {
            if let Some(old) = e.old_focused_element.as_ref() {
                let visible = old.classes().contains(":focus-visible");
                *this.recent_lost_focus.borrow_mut() = Some((old.downgrade(), visible));
                let weak = this.to_ref().downgrade();
                Dispatcher::ui_thread().post_local(
                    move || {
                        if let Some(this) = weak.upgrade() {
                            if this.recent_lost_focus_gen.get() == gen {
                                *this.recent_lost_focus.borrow_mut() = None;
                            }
                        }
                    },
                    DispatcherPriority::BACKGROUND,
                );
                return;
            }
        }
        *this.recent_lost_focus.borrow_mut() = None;
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        Self::parent_on_key_down(this, e);
        if e.handled() {
            return;
        }
        let is_back = (e.key == Key::BrowserBack && e.key_modifiers == KeyModifiers::NONE)
            || (e.key == Key::Left && e.key_modifiers == KeyModifiers::ALT)
            || (e.key == Key::Escape && matches!(e.key_device_type, KeyDeviceType::Gamepad | KeyDeviceType::Remote));
        if is_back {
            if this.has_open_interactive_popup() {
                return;
            }
            if this.go_back(true) {
                e.set_handled(true);
            }
        }
    }
}

impl MainView {
    pub fn construct() -> Self {
        Self {
            base: ContentPage::construct(),
            entries: RefCell::new(Vec::new()),
            section_items: RefCell::new(Vec::new()),
            pending: RefCell::new(None),
            pending_forward_focus: Cell::new(None),
            pending_back_focus: Cell::new(None),
            back_focus_stack: RefCell::new(Vec::new()),
            recent_lost_focus: RefCell::new(None),
            recent_lost_focus_gen: Cell::new(0),
            following: Cell::new(false),
            selecting: Cell::new(false),
            built: Cell::new(false),
            title_bar_active: Cell::new(false),
            saved_title_bar_decorations: Cell::new(None),
            window_subscription: RefCell::new(None),
            back_requested_handler: RefCell::new(None),
            pane_logo: RefCell::new(None),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate(Self::construct());
        this.initialize_component();

        let view = this.downgrade();
        this.loaded(move |_, _| {
            if let Some(view) = view.upgrade() {
                view.main_view_loaded();
            }
        });
        this
    }

    /// The navigation view of the shell.
    pub fn navigation_view(&self) -> Ref<NavigationView> {
        self.get_control::<NavigationView>("Navigation")
    }

    /// The frame that shows the pages.
    pub fn content_frame(&self) -> Ref<Frame> {
        self.get_control::<Frame>("ContentFrame")
    }

    /// The navigation page of the page the frame shows: its root is the catalog page.
    pub fn current_navigation_page(&self) -> Option<Ref<NavigationPage>> {
        let page = Control::from_boxed(&self.content_frame().content()?)?;
        let page = page.cast::<FramePage>()?;
        Control::from_boxed(&page.content()?)?.cast::<NavigationPage>()
    }

    /// The item of the pane for `item`.
    pub fn entry_of(&self, item: &Rc<PageItem>) -> Option<Ref<NavigationViewItem>> {
        if Rc::ptr_eq(item, &self.view_model().settings_item()) {
            return Some(self.navigation_view().settings_item());
        }
        self.entries.borrow().iter().find(|(_, page)| Rc::ptr_eq(page, item)).map(|(entry, _)| entry.clone())
    }

    fn page_item_of(&self, entry: &Ref<NavigationViewItem>, view_model: &MainWindowViewModel) -> Option<Rc<PageItem>> {
        if *entry == self.navigation_view().settings_item() {
            return Some(view_model.settings_item());
        }
        self.entries.borrow().iter().find(|(item, _)| item == entry).map(|(_, page)| page.clone())
    }

    fn page_item_by_header(&self, header: &str, view_model: &MainWindowViewModel) -> Option<Rc<PageItem>> {
        if header == view_model.settings_item().header() {
            return Some(view_model.settings_item());
        }
        self.entries.borrow().iter().find(|(_, page)| page.header() == header).map(|(_, page)| page.clone())
    }

    fn entry(item: &Rc<PageItem>, icon: Option<Ref<ferroui_base::media::StreamGeometry>>) -> Ref<NavigationViewItem> {
        let entry = NavigationViewItem::new();
        entry.set_content(Some(Rc::new(item.header()) as BoxedValue));
        if let Some(icon) = icon {
            let path = PathIcon::new();
            path.set_data(icon);
            entry.set_icon(Some(path.upcast::<IconElement>()));
        }
        entry
    }

    /// Builds the items of the pane from the page list of the view model and connects the pane, the
    /// search box and the frame with it.
    fn set_up_shell(&self, view_model: &Rc<MainWindowViewModel>) {
        let navigation = self.navigation_view();
        let frame = self.content_frame();
        if !self.built.replace(true) {
            let home = view_model.home_item();
            let home_entry = Self::entry(&home, home.icon_data());
            navigation.menu_items().add(Some(Control::boxed(&home_entry)));
            self.entries.borrow_mut().push((home_entry, home));
            for section in view_model.home_sections().iter() {
                let section_entry = Self::entry(&section.page_item(), Some(section.icon_data()));
                for item in section.items().unwrap_or_default().iter() {
                    let entry = Self::entry(item, item.icon_data());
                    entry.set_is_visible(item.is_visible());
                    let weak_entry = entry.downgrade();
                    let weak_item = Rc::downgrade(item);
                    item.property_changed().add(Rc::new(move |name: &str| {
                        if let (Some(entry), Some(item), "IsVisible") = (weak_entry.upgrade(), weak_item.upgrade(), name) {
                            entry.set_is_visible(item.is_visible());
                        }
                    }));
                    section_entry.menu_items().add(Some(Control::boxed(&entry)));
                    self.entries.borrow_mut().push((entry, item.clone()));
                }
                section_entry.set_is_visible(section.is_section_visible());
                section_entry.set_is_expanded(section.is_expanded());
                let weak_entry = section_entry.downgrade();
                let weak_section = Rc::downgrade(section);
                let weak = self.to_ref().downgrade();
                section.property_changed().add(Rc::new(move |name: &str| {
                    let (Some(entry), Some(section)) = (weak_entry.upgrade(), weak_section.upgrade()) else { return };
                    match name {
                        "IsSectionVisible" => entry.set_is_visible(section.is_section_visible()),
                        "IsExpanded" if !weak.upgrade().is_some_and(|this| this.selecting.get()) => {
                            // A closed compact pane shows the children of an expanded item in a
                            // flyout: the sections the search of the title bar opens wait for the
                            // pane to open (`pane_opened`).
                            let pane_open = weak.upgrade().is_some_and(|this| this.navigation_view().is_pane_open());
                            if pane_open || !section.is_expanded() {
                                entry.set_is_expanded(section.is_expanded())
                            }
                        }
                        _ => {}
                    }
                }));
                navigation.menu_items().add(Some(Control::boxed(&section_entry)));
                self.section_items.borrow_mut().push((section_entry.clone(), section.clone()));
                self.entries.borrow_mut().push((section_entry, section.page_item()));
            }
            let settings = navigation.settings_item();
            settings.set_content(Some(Rc::new(view_model.settings_item().header()) as BoxedValue));

            // The pane: a selection navigates to the page of its item.
            let weak = self.to_ref().downgrade();
            navigation.selection_changed(move |args| {
                let Some(this) = weak.upgrade() else { return };
                if this.following.get() {
                    return;
                }
                let view_model = this.view_model();
                let item = if args.is_settings_selected() {
                    Some(view_model.settings_item())
                } else {
                    args.selected_item_container()
                        .and_then(|container| container.cast::<NavigationViewItem>())
                        .and_then(|entry| this.page_item_of(&entry, &view_model))
                };
                if let Some(item) = item {
                    this.selecting.set(true);
                    view_model.navigate_to_item(&item);
                    this.selecting.set(false);
                }
            }).detach();
            // The view model opens the section of the current page while the pane is open.
            let weak = self.to_ref().downgrade();
            navigation.pane_opened(move || {
                if let Some(this) = weak.upgrade() {
                    let sections = this.section_items.borrow().clone();
                    for (entry, section) in sections {
                        entry.set_is_expanded(section.is_expanded());
                    }
                    this.open_current_section();
                }
            }).detach();
            let weak = self.to_ref().downgrade();
            navigation.pane_closed(move || {
                if let Some(this) = weak.upgrade() {
                    this.view_model().set_is_drawer_opened(false);
                }
            }).detach();
            // An opened or closed section is the state of its section.
            let weak = self.to_ref().downgrade();
            navigation.expanding(move |args| {
                let Some(this) = weak.upgrade() else { return };
                let container = args.expanding_item_container();
                let sections = this.section_items.borrow().clone();
                for (entry, section) in sections {
                    if entry == container {
                        section.set_is_expanded(true);
                    }
                }
            }).detach();
            let weak = self.to_ref().downgrade();
            navigation.collapsed(move |args| {
                let Some(this) = weak.upgrade() else { return };
                let container = args.collapsed_item_container();
                let sections = this.section_items.borrow().clone();
                for (entry, section) in sections {
                    if entry == container {
                        section.set_is_expanded(false);
                    }
                }
            }).detach();
            // The back button: a sample pushed on the page first, then the journal of the frame.
            let weak = self.to_ref().downgrade();
            navigation.back_requested(move |_| {
                let Some(this) = weak.upgrade() else { return };
                let focus_visible = this.is_current_focus_visible();
                let _ = this.go_back(focus_visible);
            }).detach();
            // The title bar of the shell, as in WinUI Gallery: its back button goes back as the back
            // button of the navigation view does, its toggle button opens and closes the pane.
            let title_bar = self.title_bar();
            // The icon is the logo of the catalog (the resource AppIcon of App.xaml).
            if let Some(geometry) = self
                .try_find_resource(&ferroui_base::controls::ResourceKey::from("AppIcon"), None)
                .and_then(|value| from_markup_value::<Ref<ferroui_base::media::Geometry>>(&value))
            {
                let icon = ferroui_controls::PathIconSource::new();
                icon.set_data(Some(geometry));
                icon.set_foreground(Some(Rc::new(ferroui_base::media::immutable::ImmutableSolidColorBrush::new(
                    ferroui_base::media::Color::from_uint32(0xFF007DF9),
                )) as Rc<dyn ferroui_base::media::IBrush>));
                title_bar.set_icon_source(Some(icon.upcast()));
            }
            let weak = self.to_ref().downgrade();
            title_bar.back_requested(move |_| {
                let Some(this) = weak.upgrade() else { return };
                let focus_visible = this.is_current_focus_visible();
                let _ = this.go_back(focus_visible);
            }).detach();
            let weak = self.to_ref().downgrade();
            title_bar.pane_toggle_requested(move |_| {
                if let Some(this) = weak.upgrade() {
                    let navigation = this.navigation_view();
                    navigation.set_is_pane_open(!navigation.is_pane_open());
                }
            }).detach();
            // The search box filters the pages and opens the one chosen.
            let search = self.get_control::<AutoSuggestBox>("SearchBox");
            let weak = self.to_ref().downgrade();
            search.text_changed(move |args| {
                let Some(this) = weak.upgrade() else { return };
                if args.reason() != AutoSuggestionBoxTextChangeReason::UserInput {
                    return;
                }
                let search = this.get_control::<AutoSuggestBox>("SearchBox");
                let view_model = this.view_model();
                let text = search.text();
                view_model.set_query(Some(text.clone()));
                let matches: Vec<String> = if text.trim().is_empty() {
                    Vec::new()
                } else {
                    view_model
                        .home_sections()
                        .iter()
                        .flat_map(|section| section.items().unwrap_or_default().to_vec())
                        .filter(|item| item.is_visible())
                        .map(|item| item.header())
                        .collect()
                };
                search.set_items_source(Some(ItemsSource::from_values(matches)));
            }).detach();
            let weak = self.to_ref().downgrade();
            search.query_submitted(move |args| {
                let Some(this) = weak.upgrade() else { return };
                let view_model = this.view_model();
                let header = unbox_item::<String>(&args.chosen_suggestion()).or_else(|| {
                    // Enter without a chosen suggestion opens the first page that matches.
                    view_model
                        .home_sections()
                        .iter()
                        .flat_map(|section| section.items().unwrap_or_default().to_vec())
                        .find(|item| item.is_visible() && !args.query_text().trim().is_empty())
                        .map(|item| item.header())
                });
                if let Some(item) = header.and_then(|header| this.page_item_by_header(&header, &view_model)) {
                    view_model.navigate_to_item(&item);
                }
            }).detach();

            // The frame: a new entry shows the page the view model made, an entry of the journal
            // gets a new page of its item.
            let weak = self.to_ref().downgrade();
            frame.navigated(move |args| {
                let Some(this) = weak.upgrade() else { return };
                let view_model = this.view_model();
                let Some(frame_page) = args.content() else { return };
                let header = unbox_item::<String>(&args.parameter()).unwrap_or_default();
                let page = match this.pending.borrow_mut().take() {
                    Some((item, page)) if args.navigation_mode() == NavigationMode::New => Some((item, page)),
                    _ => this.page_item_by_header(&header, &view_model).map(|item| {
                        view_model.note_current_page(&item);
                        let page = item.create_page();
                        (item, page)
                    }),
                };
                let Some((item, page)) = page else { return };
                let navigation_page = NavigationPage::new();
                drop(navigation_page.push_async(&page));
                frame_page.set_content(Some(Control::boxed(&navigation_page)));
                let weak = this.downgrade();
                navigation_page.pushed(move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.update_back_button();
                    }
                }).detach();
                let weak = this.downgrade();
                navigation_page.popped(move |_| {
                    if let Some(this) = weak.upgrade() {
                        this.update_back_button();
                    }
                }).detach();
                view_model.set_navigator(Some(navigation_page.as_navigation()));
                this.select(&item);
                this.update_back_button();

                match args.navigation_mode() {
                    NavigationMode::New => {
                        if let Some(method) = this.pending_forward_focus.take() {
                            this.focus_page_target(&page, BackFocusTarget::FirstFocusable, method);
                        }
                    }
                    NavigationMode::Back => {
                        let target = this.back_focus_stack.borrow_mut().pop().unwrap_or(BackFocusTarget::FirstFocusable);
                        let method = this.pending_back_focus.take().unwrap_or(NavigationMethod::Unspecified);
                        this.focus_page_target(&page, target, method);
                    }
                    _ => {
                        this.pending_forward_focus.set(None);
                        this.pending_back_focus.set(None);
                    }
                }
            }).detach();
        }

        view_model.set_is_drawer_opened(navigation.is_pane_open());
        let weak = self.to_ref().downgrade();
        navigation.display_mode_changed(move |_| {
            if let Some(this) = weak.upgrade() {
                this.view_model().set_is_drawer_opened(this.navigation_view().is_pane_open());
                this.update_content_margin();
            }
        }).detach();
        self.update_content_margin();
        // The view model shows its pages in the frame.
        let weak = self.to_ref().downgrade();
        view_model.set_page_host(Some(Rc::new(move |item: &Rc<PageItem>, page: Ref<Page>| {
            let Some(this) = weak.upgrade() else { return };
            let has_existing_page = this.content_frame().content().is_some();
            if has_existing_page {
                let live_focused = TopLevel::get_top_level(Some(&this))
                    .and_then(|tl| tl.focus_manager().get_focused_element());
                let (focused, focus_visible) = if let Some(el) = live_focused {
                    let visible = el.classes().contains(":focus-visible");
                    (Some(el), visible)
                } else {
                    match this.take_recent_lost_focus() {
                        Some((el, visible)) => (Some(el), visible),
                        None => (None, false),
                    }
                };
                let focus_in_frame =
                    focused.as_ref().is_some_and(|el| this.content_frame().is_visual_ancestor_of(el));
                let back_target = if focus_in_frame {
                    let card_header = focused
                        .as_ref()
                        .and_then(|el| Self::card_header_for_element(el))
                        .unwrap_or_else(|| item.header());
                    this.pending_forward_focus.set(Some(if focus_visible {
                        NavigationMethod::Directional
                    } else {
                        NavigationMethod::Unspecified
                    }));
                    BackFocusTarget::Card(card_header)
                } else if let Some(pane_header) = focused.as_ref().and_then(|el| this.pane_header_for_element(el)) {
                    this.pending_forward_focus.set(None);
                    BackFocusTarget::PaneItem(pane_header)
                } else {
                    this.pending_forward_focus.set(None);
                    BackFocusTarget::FirstFocusable
                };
                this.back_focus_stack.borrow_mut().push(back_target);
            } else {
                this.pending_forward_focus.set(None);
                this.back_focus_stack.borrow_mut().clear();
            }
            *this.pending.borrow_mut() = Some((item.clone(), page));
            let _ = this.content_frame().navigate(PageType::of::<FramePage>(), box_item(&item.header()));
        })));
        // A page opened elsewhere (a card of the home page, a smoke run) selects its item.
        let weak = self.to_ref().downgrade();
        view_model.property_changed().add(Rc::new(move |name: &str| {
            if name != "CurrentPageItem" {
                return;
            }
            let Some(this) = weak.upgrade() else { return };
            if let Some(item) = this.view_model().current_page_item() {
                this.select(&item);
            }
        }));
    }

    /// Selects the item of `item` in the pane without navigating; the open pane shows the section
    /// of the page open.
    fn select(&self, item: &Rc<PageItem>) {
        let Some(entry) = self.entry_of(item) else { return };
        let navigation = self.navigation_view();
        if navigation.is_pane_open() && !self.selecting.get() {
            self.open_current_section();
        }
        self.following.set(true);
        navigation.set_selected_item(Some(Control::boxed(&entry)));
        self.following.set(false);
    }

    /// Opens the section of the current page, as the open pane shows it.
    fn open_current_section(&self) {
        let view_model = self.view_model();
        view_model.set_is_drawer_opened(true);
        let sections = self.section_items.borrow().clone();
        for (entry, section) in sections {
            if section.is_current() && section.items().is_some_and(|items| !items.is_empty()) {
                section.set_is_expanded(true);
                entry.set_is_expanded(true);
            }
        }
    }

    /// The minimal pane leaves the toggle and back buttons over the top left of the content (the shell
    /// shows no header of the navigation view): the frame starts below them.
    fn update_content_margin(&self) {
        let minimal = self.navigation_view().display_mode() == NavigationViewDisplayMode::Minimal && !self.title_bar_active.get();
        let top = if minimal { MINIMAL_CONTENT_TOP } else { 0.0 };
        self.content_frame().set_margin(Thickness::new(0.0, top, 0.0, 0.0));
    }

    fn take_recent_lost_focus(&self) -> Option<(Ref<InputElement>, bool)> {
        self.recent_lost_focus_gen.set(self.recent_lost_focus_gen.get().wrapping_add(1));
        self.recent_lost_focus
            .borrow_mut()
            .take()
            .and_then(|(weak, visible)| weak.upgrade().map(|el| (el, visible)))
    }

    fn has_open_interactive_popup(&self) -> bool {
        TopLevel::get_top_level(Some(self)).is_some_and(|tl| {
            tl.opened_popups()
                .into_iter()
                .any(|popup| popup.is_light_dismiss_enabled() || popup.is_keyboard_focus_within())
        })
    }

    fn is_current_focus_visible(&self) -> bool {
        TopLevel::get_top_level(Some(self))
            .and_then(|tl| tl.focus_manager().get_focused_element())
            .is_some_and(|el| el.classes().contains(":focus-visible"))
    }

    fn card_header_for_element(element: &Ref<InputElement>) -> Option<String> {
        for ancestor in element.get_self_and_visual_ancestors() {
            if let Some(button) = ancestor.cast::<Button>() {
                if let Some(item) = from_markup_value::<Rc<PageItem>>(&button.data_context()) {
                    return Some(item.header());
                }
                if let Some(item) = from_markup_value::<Rc<PageItem>>(&button.command_parameter()) {
                    return Some(item.header());
                }
            }
        }
        None
    }

    fn pane_header_for_element(&self, element: &Ref<InputElement>) -> Option<String> {
        let view_model = self.try_view_model()?;
        for ancestor in element.get_self_and_visual_ancestors() {
            if let Some(entry) = ancestor.cast::<NavigationViewItem>() {
                if let Some(item) = self.page_item_of(&entry, &view_model) {
                    return Some(item.header());
                }
            }
        }
        None
    }

    fn active_sample_navigation_page(&self) -> Option<Ref<NavigationPage>> {
        let current_page = self.current_navigation_page()?.current_page()?;
        current_page
            .get_visual_descendants()
            .filter_map(|v| v.cast::<NavigationPage>())
            .find(|nav| nav.stack_depth() > 1)
    }

    fn go_back(&self, focus_visible: bool) -> bool {
        let method = if focus_visible { NavigationMethod::Directional } else { NavigationMethod::Unspecified };
        if let Some(sample_nav) = self.active_sample_navigation_page() {
            let handle = sample_nav.pop_async();
            let weak_nav = sample_nav.downgrade();
            drop(start_async(async move {
                let _ = handle.await;
                if let Some(nav) = weak_nav.upgrade() {
                    if let Some(page) = nav.current_page() {
                        let focused = FocusManager::get_focus_manager(&nav).and_then(|fm| fm.get_focused_element());
                        let inside_visible = focused.as_ref().is_some_and(|el| {
                            (page.ptr_eq(el) || page.is_visual_ancestor_of(el))
                                && (!focus_visible || el.classes().contains(":focus-visible"))
                        });
                        if !inside_visible {
                            if let Some(first) = Self::find_first_focusable_in_page(&page) {
                                first.focus_with(method, KeyModifiers::NONE);
                            }
                        }
                    }
                }
            }));
            return true;
        }
        if let Some(page) = self.current_navigation_page().filter(|page| page.stack_depth() > 1) {
            let handle = page.pop_async();
            let weak_nav = page.downgrade();
            drop(start_async(async move {
                let _ = handle.await;
                if let Some(nav) = weak_nav.upgrade() {
                    if let Some(current) = nav.current_page() {
                        let focused = FocusManager::get_focus_manager(&nav).and_then(|fm| fm.get_focused_element());
                        let inside_visible = focused.as_ref().is_some_and(|el| {
                            (current.ptr_eq(el) || current.is_visual_ancestor_of(el))
                                && (!focus_visible || el.classes().contains(":focus-visible"))
                        });
                        if !inside_visible {
                            if let Some(first) = Self::find_first_focusable_in_page(&current) {
                                first.focus_with(method, KeyModifiers::NONE);
                            }
                        }
                    }
                }
            }));
            return true;
        }
        if self.content_frame().can_go_back() {
            self.pending_back_focus.set(Some(method));
            return self.content_frame().go_back().is_ok();
        }
        false
    }

    fn find_card_in_page(&self, page: &Ref<Page>, header: &str) -> Option<Ref<Button>> {
        let find_now = |page: &Ref<Page>| {
            page.get_visual_descendants()
                .filter_map(|v| v.cast::<Button>())
                .find(|btn| {
                    from_markup_value::<Rc<PageItem>>(&btn.data_context())
                        .or_else(|| from_markup_value::<Rc<PageItem>>(&btn.command_parameter()))
                        .is_some_and(|item| item.header() == header)
                })
        };
        if let Some(card) = find_now(page) {
            return Some(card);
        }
        // On HomePage, the section containing `header` may be virtualized off-screen; scroll it
        // into view and run layout so the card button is realized.
        if let Some(view_model) = self.try_view_model() {
            let section_idx = view_model.home_sections().iter().position(|section| {
                section
                    .items()
                    .is_some_and(|items| items.iter().any(|item| item.header() == header))
            });
            if let Some(section_idx) = section_idx {
                if let Some(items_control) = page
                    .get_visual_descendants()
                    .filter_map(|v| v.cast::<ItemsControl>())
                    .next()
                {
                    if let Some(container) = items_control.container_from_index(section_idx as i32) {
                        container.bring_into_view();
                    }
                    if let Some(lm) = page.get_layout_manager() {
                        lm.execute_layout_pass();
                    }
                    return find_now(page);
                }
            }
        }
        None
    }

    fn find_first_focusable_in_page(page: &Ref<Page>) -> Option<Ref<InputElement>> {
        if let Some(first) = FocusManager::find_first_focusable_element_in(&page.clone().upcast()) {
            if FocusManager::can_focus(&first) {
                return Some(first);
            }
        }
        page.get_visual_descendants()
            .filter_map(|v| v.cast::<InputElement>())
            .find(|el| FocusManager::can_focus(el) && el.is_tab_stop())
            .or_else(|| {
                page.get_visual_descendants()
                    .filter_map(|v| v.cast::<InputElement>())
                    .find(|el| FocusManager::can_focus(el))
            })
    }

    fn try_focus_target_in_page(&self, page: &Ref<Page>, target: &BackFocusTarget, method: NavigationMethod) -> bool {
        if let Some(lm) = page.get_layout_manager() {
            lm.execute_layout_pass();
        }
        match target {
            BackFocusTarget::Card(header) => {
                if let Some(card) = self.find_card_in_page(page, header) {
                    card.bring_into_view();
                    if FocusManager::can_focus(&card) {
                        return card.focus_with(method, KeyModifiers::NONE);
                    }
                }
            }
            BackFocusTarget::PaneItem(header) => {
                if let Some(view_model) = self.try_view_model() {
                    if let Some(item) = self.page_item_by_header(header, &view_model) {
                        if let Some(entry) = self.entry_of(&item) {
                            if FocusManager::can_focus(&entry) {
                                return entry.focus_with(method, KeyModifiers::NONE);
                            }
                        }
                    }
                }
            }
            BackFocusTarget::FirstFocusable => {}
        }
        if let Some(first) = Self::find_first_focusable_in_page(page) {
            return first.focus_with(method, KeyModifiers::NONE);
        }
        false
    }

    fn focus_page_target(&self, page: &Ref<Page>, target: BackFocusTarget, method: NavigationMethod) {
        if page.is_attached_to_visual_tree() && self.try_focus_target_in_page(page, &target, method) {
            return;
        }
        let done = Rc::new(Cell::new(false));
        let attempt = {
            let weak_self = self.to_ref().downgrade();
            let weak_page = page.downgrade();
            let target = target.clone();
            let done = done.clone();
            Rc::new(move || -> bool {
                if done.get() {
                    return true;
                }
                let (Some(this), Some(page)) = (weak_self.upgrade(), weak_page.upgrade()) else {
                    done.set(true);
                    return true;
                };
                if !this
                    .current_navigation_page()
                    .and_then(|nav| nav.current_page())
                    .is_some_and(|cur| cur.ptr_eq(&page))
                {
                    done.set(true);
                    return true;
                }
                if this.try_focus_target_in_page(&page, &target, method) {
                    done.set(true);
                    return true;
                }
                false
            })
        };

        let weak_page = page.downgrade();
        let attempt_on_loaded = attempt.clone();
        page.loaded(move |_, _| {
            if attempt_on_loaded() {
                return;
            }
            let Some(page) = weak_page.upgrade() else {
                return;
            };
            // Sample gallery pages (such as CommandBarPage) populate their nested `SampleNav`
            // inside `Loaded`. Once the nested `NavigationPage` finishes pushing its root page
            // and attaches it, focus its first focusable control.
            if let Some(sample_nav) = page.get_visual_descendants().filter_map(|v| v.cast::<NavigationPage>()).next() {
                let hook_inner = |inner: &Ref<Page>, attempt: Rc<dyn Fn() -> bool>| {
                    if !attempt() {
                        let attempt_inner = attempt.clone();
                        inner.loaded(move |_, _| {
                            let _ = attempt_inner();
                        });
                    }
                };
                if let Some(inner) = sample_nav.current_page() {
                    hook_inner(&inner, attempt_on_loaded.clone());
                } else {
                    let attempt_pushed = attempt_on_loaded.clone();
                    sample_nav
                        .pushed(move |args| {
                            if !attempt_pushed() {
                                let inner = args.page();
                                let attempt_inner = attempt_pushed.clone();
                                inner.loaded(move |_, _| {
                                    let _ = attempt_inner();
                                });
                            }
                        })
                        .detach();
                }
            } else {
                let attempt_post = attempt_on_loaded.clone();
                Dispatcher::ui_thread().post_local(
                    move || {
                        let _ = attempt_post();
                    },
                    DispatcherPriority::LOADED,
                );
            }
        });
    }

    fn update_back_button(&self) {
        let pushed = self.current_navigation_page().is_some_and(|page| page.stack_depth() > 1)
            || self.active_sample_navigation_page().is_some();
        let can_go_back = pushed || self.content_frame().can_go_back();
        self.navigation_view().set_is_back_enabled(can_go_back);
        // WinUI Gallery shows the back button of the title bar while the frame can go back.
        self.title_bar().set_is_back_button_visible(can_go_back);
    }

    /// The title bar of the shell.
    pub fn title_bar(&self) -> Ref<TitleBar> {
        self.get_control::<TitleBar>("AppTitleBar")
    }

    /// Whether the title bar of the shell is shown.
    pub fn is_title_bar_active(&self) -> bool {
        self.title_bar_active.get()
    }

    /// Follows the window of the view: whether its client area extends into the title bar, its
    /// decoration margin and its state decide where the title bar of the shell is.
    fn follow_window(&self, top_level: &Ref<TopLevel>) {
        if let Some(subscription) = self.window_subscription.borrow_mut().take() {
            subscription.dispose();
        }
        if let Some((old_tl, token)) = self.back_requested_handler.borrow_mut().take() {
            if let Some(old_tl) = old_tl.upgrade() {
                old_tl.remove_handler(TopLevel::back_requested_event(), token);
            }
        }
        let weak = self.to_ref().downgrade();
        let token = top_level.back_requested(move |_, e| {
            if e.handled() {
                return;
            }
            if let Some(this) = weak.upgrade() {
                if this.has_open_interactive_popup() {
                    return;
                }
                let focus_visible = this.is_current_focus_visible();
                if this.go_back(focus_visible) {
                    e.set_handled(true);
                }
            }
        });
        *self.back_requested_handler.borrow_mut() = Some((top_level.downgrade(), token));
        if let Some(window) = top_level.cast::<Window>() {
            let weak = self.to_ref().downgrade();
            let subscription = window.property_changed(move |change| {
                let property = change.property();
                if property == Window::is_extended_into_window_decorations_property().as_property()
                    || property == Window::window_decoration_margin_property().as_property()
                    || property == Window::window_state_property().as_property()
                {
                    if let Some(this) = weak.upgrade() {
                        this.update_title_bar_mode();
                    }
                }
            }).detach();
            *self.window_subscription.borrow_mut() = Some(subscription);
        }
        self.update_title_bar_mode();
    }

    /// Where the title bar of the shell is (not in upstream): in the title bar of a window whose
    /// client area extends into it, as WinUI Gallery has it; a plain top row where there is no
    /// window chrome (mobile and browser hosts); collapsed in a window with a title bar of its own
    /// and in full screen, where the navigation view shows its own back and toggle buttons and the
    /// search box is in its pane.
    pub(crate) fn update_title_bar_mode(&self) {
        let top_level = TopLevel::get_top_level(Some(self));
        let window = top_level.as_ref().and_then(|top_level| top_level.cast::<Window>());
        let active = match &window {
            Some(window) => window.is_extended_into_window_decorations() && window.window_state() != WindowState::FullScreen,
            None => top_level.is_some(),
        };
        let navigation = self.navigation_view();
        let title_bar = self.title_bar();
        let search = self.get_control::<AutoSuggestBox>("SearchBox");
        if self.pane_logo.borrow().is_none() {
            *self.pane_logo.borrow_mut() = navigation.pane_header();
        }
        let changed = self.title_bar_active.replace(active) != active;
        if changed || title_bar.is_visible() != active {
            if active {
                navigation.set_auto_suggest_box(None);
                navigation.set_pane_header(None);
                // As wide as the title bar leaves it, 500 at most (WinUI Gallery), and no higher than
                // the title bar.
                search.set_max_width(SEARCH_BOX_WIDTH);
                search.set_max_height(SEARCH_BOX_MAX_HEIGHT);
                title_bar.set_content(Some(search.upcast::<Control>()));
                navigation.set_is_back_button_visible(NavigationViewBackButtonVisible::Collapsed);
                navigation.set_is_pane_toggle_button_visible(false);
            } else {
                title_bar.set_content(None);
                search.set_max_width(f64::INFINITY);
                search.set_max_height(f64::INFINITY);
                navigation.set_pane_header(self.pane_logo.borrow().clone());
                navigation.set_auto_suggest_box(Some(search));
                navigation.set_is_back_button_visible(NavigationViewBackButtonVisible::Visible);
                navigation.set_is_pane_toggle_button_visible(true);
            }
            title_bar.set_is_visible(active);
        }
        // The title of the window is in the title bar of the shell: the decorations the toolkit draws
        // leave theirs out while it is shown, and get it back after.
        if let Some(window) = &window {
            use ferroui_controls::chrome::WindowDrawnDecorations;
            let decorations = WindowDrawnDecorations::get_title_bar_decorations(window);
            if active && decorations.contains(TitleBarDecorations::TITLE) {
                self.saved_title_bar_decorations.set(Some(decorations));
                WindowDrawnDecorations::set_title_bar_decorations(window, decorations & !TitleBarDecorations::TITLE);
            } else if !active {
                if let Some(saved) = self.saved_title_bar_decorations.take() {
                    WindowDrawnDecorations::set_title_bar_decorations(window, saved);
                }
            }
            // The view takes the decoration margin of the window but its top while the title bar of
            // the shell is in the title bar of the window, which it then fills.
            let margin = window.window_decoration_margin();
            self.set_margin(if active { Thickness::new(margin.left, 0.0, margin.right, margin.bottom) } else { margin });
            title_bar.set_min_height(if active { margin.top } else { 0.0 });
        }
        self.update_content_margin();
    }

    fn main_view_loaded(&self) {
        if self.data_context().is_none() {
            return;
        }

        self.view_model().set_is_drawer_opened(self.navigation_view().is_pane_open());
        if let Some(app) = Application::current() {
            // Not in the original: a start option can select another variant than Default.
            let variant = app.cast::<crate::App>().map_or_else(ThemeVariant::default, |_| crate::App::initial_theme_variant());
            app.set_requested_theme_variant(Some(variant));
        }

        Self::register_idle_prewarms();
    }

    /// Registers built-in custom runtime-shader effects for asynchronous post-frame prewarming
    /// (skipped by synchronous backends so startup is unaffected) and, on browser targets,
    /// warms Oniguruma WASM after the first frame settles so `FerroEdit` opens without a stall.
    fn register_idle_prewarms() {
        use ferroui_base::media::effects::library::{
            BurningFlameShaderEffect, DissolveTransitionEffect, GridShaderEffect, MaskTransitionEffect,
            PixelateEffect, PointerSpotlightShaderEffect, ReactiveGridShaderEffect, ScanlineShaderEffect,
            SpotlightShaderEffect, WaterRippleShaderEffect,
        };
        use ferroui_base::media::effects::register_idle_custom_effect_shader_prewarm;

        register_idle_custom_effect_shader_prewarm::<PixelateEffect>();
        register_idle_custom_effect_shader_prewarm::<ScanlineShaderEffect>();
        register_idle_custom_effect_shader_prewarm::<GridShaderEffect>();
        register_idle_custom_effect_shader_prewarm::<SpotlightShaderEffect>();
        register_idle_custom_effect_shader_prewarm::<PointerSpotlightShaderEffect>();
        register_idle_custom_effect_shader_prewarm::<ReactiveGridShaderEffect>();
        register_idle_custom_effect_shader_prewarm::<WaterRippleShaderEffect>();
        register_idle_custom_effect_shader_prewarm::<BurningFlameShaderEffect>();
        register_idle_custom_effect_shader_prewarm::<DissolveTransitionEffect>();
        register_idle_custom_effect_shader_prewarm::<MaskTransitionEffect>();

        #[cfg(target_arch = "wasm32")]
        {
            use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
            let _timer = DispatcherTimer::with_callback(
                Duration::from_millis(250),
                DispatcherPriority::BACKGROUND,
                |timer| {
                    timer.stop();
                    if !ferroui_edit::textmate::browser_oniguruma_ready() {
                        wasm_bindgen_futures::spawn_local(async {
                            let _ = ferroui_edit::textmate::initialize_browser_oniguruma().await;
                        });
                    }
                },
            );
        }
    }

    fn try_view_model(&self) -> Option<Rc<MainWindowViewModel>> {
        from_markup_value::<Rc<MainWindowViewModel>>(&self.data_context())
    }

    /// `ViewModel`: the data context as the view model of the main window.
    ///
    /// # Panics
    /// Panics if the data context is not that view model (the invalid cast
    /// of the managed original).
    pub(crate) fn view_model(&self) -> Rc<MainWindowViewModel> {
        self.try_view_model().expect("the data context of the main view is a MainWindowViewModel")
    }

    fn ferro_icon_on_tapped(&self, _sender: &Option<BoxedValue>, _e: &TappedEventArgs) {
        let top_level = TopLevel::get_top_level(Some(self)).expect("the view is attached to a top level");
        let launcher = top_level.launcher();
        drop(start_async(async move {
            if let Ok(uri) = UriRef::parse_absolute("https://github.com/wieslawsoltes/FerroUI") {
                launcher.launch_uri_async(&uri).await;
            }
        }));
    }
}

