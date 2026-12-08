//! Not from upstream: the scroll physics comparison page (#1841, docs/porting/native-os-integration.md,
//! section 5) in the section "Window & Platform". A list of the platform (a native control, given by
//! the host of the platform through [`PlatformListSample::set_implementation`]) next to a FerroUI
//! list with the same items, so that a fling, the end of a fling and the edge effect can be compared
//! by hand on the device. The physics and the effect the platform reports are shown above them.

use super::input_diagnostics::{boxed_text, subtle_text, text};
use ferroui_base::input::InputElementImpl;
use ferroui_base::input::{OverscrollEffect, ScrollPhysicsKind};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::FontWeight;
use ferroui_base::platform::{IPlatformSettings, PlatformThemeVariant};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroLocator, FerroObjectImpl, LocatorExtensions,
    Ref, StyledElementImpl, Thickness, VisualImpl,
};
use ferroui_controls::platform::IPlatformHandle;
use ferroui_controls::{
    ColumnDefinitions, ContentPage, Control, ControlImpl, DockPanel, Grid, ItemsSource, ListBox, NativeControlHost,
    NativeControlHostImpl, NativeControlHostImplExt, RowDefinitions, StackPanel,
};
use std::cell::RefCell;
use std::rc::Rc;

/// The number of items of both lists.
pub const ITEM_COUNT: usize = 200;

/// The text of item `index` (0-based) of both lists.
pub fn item_text(index: usize) -> String {
    format!("Item {}", index + 1)
}

/// The list of the platform, made by the host of the platform.
pub trait INativeListControl {
    /// Creates a list of the platform that shows `items`, in the theme of `dark`, as a child of
    /// `parent`. `create_default` makes the default native control of the host.
    fn create_list(
        &self,
        items: &[String],
        dark: bool,
        parent: Rc<dyn IPlatformHandle>,
        create_default: &dyn Fn() -> Rc<dyn IPlatformHandle>,
    ) -> Rc<dyn IPlatformHandle>;
}

ferroui_base::ferro_thread_local! {
    static IMPLEMENTATION: RefCell<Option<Rc<dyn INativeListControl>>> = const { RefCell::new(None) };
}

/// A native control host that shows the list of the platform.
#[repr(C)]
pub struct PlatformListSample {
    base: NativeControlHost,
}

ferro_class!(PlatformListSample: NativeControlHost);
ferro_impl_classes!(
    PlatformListSample: FerroObjectImpl,
    StyledElementImpl,
    VisualImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl,
    ControlImpl
);
ferro_class_info!(PlatformListSample { new: PlatformListSample::new });

impl NativeControlHostImpl for PlatformListSample {
    fn create_native_control_core(this: &Self, parent: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformHandle> {
        match Self::implementation() {
            Some(implementation) => {
                let items: Vec<String> = (0..ITEM_COUNT).map(item_text).collect();
                let dark = ThemeVariant::to_platform_theme_variant(this.actual_theme_variant().as_ref())
                    == Some(PlatformThemeVariant::Dark);
                implementation.create_list(&items, dark, parent.clone(), &|| {
                    Self::parent_create_native_control_core(this, parent.clone())
                })
            }
            None => Self::parent_create_native_control_core(this, parent),
        }
    }

    fn destroy_native_control_core(this: &Self, control: Rc<dyn IPlatformHandle>) {
        Self::parent_destroy_native_control_core(this, control);
    }
}

impl PlatformListSample {
    /// The list of the platform; set by the application of the platform (the Android host of the
    /// catalog).
    pub fn implementation() -> Option<Rc<dyn INativeListControl>> {
        IMPLEMENTATION.with(|implementation| implementation.borrow().clone())
    }

    pub fn set_implementation(value: Option<Rc<dyn INativeListControl>>) {
        IMPLEMENTATION.with(|implementation| *implementation.borrow_mut() = value);
    }

    pub fn construct() -> Self {
        Self { base: NativeControlHost::construct() }
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }
}

/// The physics, the effect and the fling velocities the platform reports, as one line.
pub fn platform_physics_description() -> String {
    let settings = FerroLocator::current().get_service::<dyn IPlatformSettings>();
    let physics = settings.as_ref().map_or(ScrollPhysicsKind::Standard, |settings| settings.scroll_physics());
    let effect = settings.as_ref().map_or(OverscrollEffect::None, |settings| settings.overscroll_effect());
    let velocities = match settings.as_ref().and_then(|settings| settings.fling_velocity_range()) {
        Some((min, max)) => format!("fling {min:.0} to {max:.0} DIP/s"),
        None => "fling range of the velocity tracker".to_string(),
    };
    format!("Platform physics: {physics:?}, overscroll effect: {effect:?}, {velocities}")
}

/// One column: a title over a list.
fn column(title: &str, list: Ref<Control>, index: i32) -> Ref<DockPanel> {
    let panel = DockPanel::new();
    let heading = text(title, 15.0, FontWeight::SemiBold);
    heading.set_margin(Thickness::new(0.0, 0.0, 0.0, 6.0));
    DockPanel::set_dock(&heading, ferroui_controls::Dock::Top);
    panel.children().add(heading.upcast::<Control>());
    panel.children().add(list);
    Grid::set_column(&panel, index);
    panel
}

/// The page: the description and the two lists side by side.
pub(crate) fn page() -> Ref<ContentPage> {
    let root = Grid::new();
    root.set_margin(Thickness::uniform(16.0));
    root.set_row_definitions(RowDefinitions::parse("Auto, *").unwrap_or_else(|error| panic!("{error}")));
    root.set_column_definitions(ColumnDefinitions::parse("*, 12, *").unwrap_or_else(|error| panic!("{error}")));

    let intro = StackPanel::new();
    intro.set_spacing(4.0);
    intro.set_margin(Thickness::new(0.0, 0.0, 0.0, 12.0));
    intro.children().add(text("Scroll physics", 22.0, FontWeight::SemiBold).upcast::<Control>());
    intro.children().add(
        subtle_text(
            "Fling both lists and pull them past their ends: the FerroUI list follows the physics and the edge effect of the platform.",
            13.5,
        )
        .upcast::<Control>(),
    );
    intro.children().add(subtle_text(&platform_physics_description(), 13.5).upcast::<Control>());
    Grid::set_column_span(&intro, 3);
    root.children().add(intro.upcast::<Control>());

    let platform_list: Ref<Control> = if PlatformListSample::implementation().is_some() {
        PlatformListSample::new().upcast::<Control>()
    } else {
        subtle_text("The list of the platform is shown on Android.", 13.5).upcast::<Control>()
    };
    let platform = column("Platform list", platform_list, 0);
    Grid::set_row(&platform, 1);
    root.children().add(platform.upcast::<Control>());

    let list = ListBox::new();
    list.set_items_source(Some(ItemsSource::from_values((0..ITEM_COUNT).map(item_text))));
    let ferro = column("FerroUI list", list.upcast::<Control>(), 2);
    Grid::set_row(&ferro, 1);
    root.children().add(ferro.upcast::<Control>());

    let page = ContentPage::new();
    page.set_header(Some(boxed_text("Scroll physics")));
    page.set_content(Some(Control::boxed(root)));
    page
}
