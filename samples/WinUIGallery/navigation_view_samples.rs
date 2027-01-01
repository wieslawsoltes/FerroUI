//! The eight original NavigationView examples and their page handlers.
//!
//! Category selection keeps the original model identity. The Gallery's
//! `MenuItemTemplateSelector` is a `DataTemplateSelector` here too, set as the
//! `MenuItemTemplateSelector` of the NavigationView: its item template for a category
//! and its header and separator templates made in code (the x:Bind of the item
//! template is Rust code that reads the category). The
//! adaptive trigger reads the host's client width, or the sample bounds when
//! there is no host. The samples 7 and 9 navigate with the recommended transition of the
//! selection, as the source's handlers do.

use ferroui_base::collections::FerroList;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, Orientation};
use ferroui_base::reactive::IDisposable;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, BoxedValue, FerroObjectImpl,
    Ref, StyledElementImpl, Visual, VisualImpl,
};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::navigation::NavigationError;
use ferroui_controls::primitives::{TemplatedControlImpl, ToggleButton};
use ferroui_controls::templates::{
    DataTemplateSelector, DataTemplateSelectorImpl, FuncDataTemplate, IDataTemplate,
};
use ferroui_controls::{
    AutoSuggestBox, CheckBox, ContentControlImpl, Control, ControlImpl, Frame, FramePage,
    FramePageImpl, NavigationView, NavigationViewBackButtonVisible, NavigationViewItem,
    NavigationViewItemHeader, NavigationViewItemSeparator, NavigationViewPaneDisplayMode,
    NavigationViewSelectionFollowsFocus, RadioButton, StackPanel, Symbol, SymbolIcon,
    TextBlock, ToolTip, TopLevel,
};
use ferroui_markup_xaml::XamlLoadError;
use ferroui_markup_xaml_loader::FerroRuntimeXamlLoader;
use std::cell::RefCell;
use std::rc::Rc;

macro_rules! sample_page {
    ($name:ident, $source:literal) => {
        #[repr(C)]
        pub(crate) struct $name { base: FramePage }
        ferro_class!($name: FramePage);
        ferro_class_info!($name {});
        ferro_impl_classes!($name: FerroObjectImpl, StyledElementImpl, VisualImpl, LayoutableImpl,
            InteractiveImpl, InputElementImpl, ControlImpl, TemplatedControlImpl, ContentControlImpl,
            FramePageImpl);
        impl $name {
            /// The page type of the page, created by the page factory the sample registers.
            pub(crate) const PAGE_TYPE: ferroui_controls::PageType = ferroui_controls::PageType::for_factory::<$name>();

            fn create() -> Result<Ref<FramePage>, NavigationError> {
                let content = FerroRuntimeXamlLoader::parse_as::<Ref<Control>>(include_str!($source), None)
                    .map_err(|error| NavigationError::FactoryFailed(error.to_string()))?;
                let page = instantiate(Self { base: FramePage::construct() });
                page.set_content(Some(Control::boxed(content)));
                Ok(page.upcast())
            }
        }
    };
}

sample_page!(SamplePage1, "Pages/NavigationSample1.xaml");
sample_page!(SamplePage2, "Pages/NavigationSample2.xaml");
sample_page!(SamplePage3, "Pages/NavigationSample3.xaml");
sample_page!(SamplePage4, "Pages/NavigationSample4.xaml");
sample_page!(SamplePage5, "Pages/NavigationSample5.xaml");
sample_page!(SamplePage6, "Pages/NavigationSample6.xaml");
sample_page!(SampleSettingsPage, "Pages/NavigationSettings.xaml");

pub(crate) fn register_pages(frame: &Frame) -> Result<(), NavigationError> {
    for (type_, factory) in [
        (SamplePage1::PAGE_TYPE, SamplePage1::create as fn() -> _),
        (SamplePage2::PAGE_TYPE, SamplePage2::create as fn() -> _),
        (SamplePage3::PAGE_TYPE, SamplePage3::create as fn() -> _),
        (SamplePage4::PAGE_TYPE, SamplePage4::create as fn() -> _),
        (SamplePage5::PAGE_TYPE, SamplePage5::create as fn() -> _),
        (SamplePage6::PAGE_TYPE, SamplePage6::create as fn() -> _),
        (
            SampleSettingsPage::PAGE_TYPE,
            SampleSettingsPage::create as fn() -> _,
        ),
    ] {
        frame.register_page_factory(type_, Rc::new(factory))?;
    }
    Ok(())
}

pub(crate) fn page_type(tag: &str) -> Option<ferroui_controls::PageType> {
    match tag {
        "SamplePage1" => Some(SamplePage1::PAGE_TYPE),
        "SamplePage2" => Some(SamplePage2::PAGE_TYPE),
        "SamplePage3" => Some(SamplePage3::PAGE_TYPE),
        "SamplePage4" => Some(SamplePage4::PAGE_TYPE),
        "SamplePage5" => Some(SamplePage5::PAGE_TYPE),
        "SamplePage6" => Some(SamplePage6::PAGE_TYPE),
        _ => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CategoryEntry {
    Category {
        name: &'static str,
        glyph: Symbol,
        tooltip: &'static str,
    },
    Header(&'static str),
    Separator,
}

/// `MenuItemTemplateSelector` of the source: `ItemTemplate` for a category, and the header and
/// separator templates it creates in code.
#[repr(C)]
struct MenuItemTemplateSelector {
    base: DataTemplateSelector,
    item_template: Rc<dyn IDataTemplate>,
    header_template: Rc<dyn IDataTemplate>,
    separator_template: Rc<dyn IDataTemplate>,
}

ferro_class!(MenuItemTemplateSelector: DataTemplateSelector);

#[ferroui_base::ferro_override]
impl FerroObjectImpl for MenuItemTemplateSelector {}

#[ferroui_base::ferro_override]
impl DataTemplateSelectorImpl for MenuItemTemplateSelector {
    /// `SelectTemplateCore(item)`: a separator, a header, or else a category.
    fn select_template_core(this: &Self, item: Option<&BoxedValue>) -> Option<Rc<dyn IDataTemplate>> {
        Some(match item.and_then(|item| item.downcast_ref::<CategoryEntry>()) {
            Some(CategoryEntry::Separator) => this.separator_template.clone(),
            Some(CategoryEntry::Header(_)) => this.header_template.clone(),
            _ => this.item_template.clone(),
        })
    }
}

impl MenuItemTemplateSelector {
    fn new() -> Ref<Self> {
        // The DataTemplate of the source: a NavigationViewItem with the name, the tooltip and the
        // glyph of the category.
        let item_template = FuncDataTemplate::for_type::<CategoryEntry>(
            |entry, _| {
                let CategoryEntry::Category { name, glyph, tooltip } = entry else {
                    return None;
                };
                let item = NavigationViewItem::new();
                item.set_content(Some(Rc::new(name.to_string())));
                item.set_icon(Some(SymbolIcon::with_symbol(*glyph).upcast()));
                ToolTip::set_tip(&item, Some(Rc::new(tooltip.to_string())));
                Some(item.upcast())
            },
            false,
        );
        let header_template = FuncDataTemplate::for_type::<CategoryEntry>(
            |entry, _| {
                let CategoryEntry::Header(name) = entry else {
                    return None;
                };
                let header = NavigationViewItemHeader::new();
                header.set_content(Some(Rc::new(name.to_string())));
                Some(header.upcast())
            },
            false,
        );
        let separator_template =
            FuncDataTemplate::for_type::<CategoryEntry>(|_, _| Some(NavigationViewItemSeparator::new().upcast()), false);
        instantiate(Self {
            base: DataTemplateSelector::construct(),
            item_template,
            header_template,
            separator_template,
        })
    }
}

fn categories(nav: &NavigationView) {
    let items = Rc::new(FerroList::<BoxedValue>::new());
    for item in [
        CategoryEntry::Category {
            name: "Category 1",
            glyph: Symbol::Home,
            tooltip: "This is category 1",
        },
        CategoryEntry::Category {
            name: "Category 2",
            glyph: Symbol::Keyboard,
            tooltip: "This is category 2",
        },
        CategoryEntry::Separator,
        CategoryEntry::Header("More categories"),
        CategoryEntry::Category {
            name: "Category 3",
            glyph: Symbol::Library,
            tooltip: "This is category 3",
        },
        CategoryEntry::Category {
            name: "Category 4",
            glyph: Symbol::Mail,
            tooltip: "This is category 4",
        },
    ] {
        items.add(Rc::new(item));
    }
    nav.set_menu_item_template_selector(Some(MenuItemTemplateSelector::new().as_data_template_selector()));
    nav.set_menu_items_source(Some(items.into()));
}

/// Keeps the source's runtime selection behavior, including its specific header
/// updates, the Top sample's fourth item targeting SamplePage3, and every Category
/// displaying SamplePage1. The tabs snippet recommends disabling history, but the
/// actual page handler calls Navigate; this port retains that observable behavior.
/// With `transition`, a page of an item comes in with the recommended transition of the
/// selection (`Navigate(pageType, null, args.RecommendedNavigationTransitionInfo)`).
fn wire_selection(
    root: &Ref<Control>,
    number: &str,
    update_header: bool,
    transition: bool,
) -> Result<(), NavigationError> {
    let nav = root.get_control::<NavigationView>(&format!("nvSample{number}"));
    let frame = root.get_control::<Frame>(&format!("contentFrame{number}"));
    register_pages(&frame)?;
    let weak_nav = nav.downgrade();
    let weak_frame = frame.downgrade();
    let weak_error = root
        .get_control::<TextBlock>("NavigationViewError")
        .downgrade();
    nav.selection_changed(move |args| {
        let (Some(nav), Some(frame), Some(error)) = (
            weak_nav.upgrade(),
            weak_frame.upgrade(),
            weak_error.upgrade(),
        ) else {
            return;
        };
        let target = if args.is_settings_selected() {
            Some(SampleSettingsPage::PAGE_TYPE)
        } else {
            args.selected_item().as_ref().and_then(|value| {
                if let Some(CategoryEntry::Category { name, .. }) =
                    value.downcast_ref::<CategoryEntry>()
                {
                    nav.set_header(Some(Rc::new(format!(
                        "Sample Page {}",
                        name.chars().last().unwrap()
                    ))));
                    Some(SamplePage1::PAGE_TYPE)
                } else {
                    let item = Control::from_boxed(value)?.cast::<NavigationViewItem>()?;
                    let tag = item.tag()?;
                    let tag = tag.downcast_ref::<String>()?;
                    let target = page_type(tag)?;
                    if update_header {
                        nav.set_header(Some(Rc::new(format!(
                            "Sample Page {}",
                            tag.chars().last().unwrap()
                        ))));
                    }
                    Some(target)
                }
            })
        };
        let Some(target) = target else { return };
        let navigated = if transition && !args.is_settings_selected() {
            frame.navigate_with_transition(target, None, args.recommended_navigation_transition_info())
        } else {
            frame.navigate(target, None)
        };
        match navigated {
            Ok(_) => {
                error.set_text(None);
                error.set_is_visible(false);
            }
            Err(reason) => {
                error.set_text(Some(&reason.to_string()));
                error.set_is_visible(true);
            }
        }
    }).detach();
    Ok(())
}

fn wire_check(
    root: &Ref<Control>,
    name: &str,
    change: impl Fn(&NavigationView, &Control, bool) + 'static,
) {
    let checkbox = root.get_control::<CheckBox>(name);
    let weak_checkbox = checkbox.downgrade();
    let weak_root = root.downgrade();
    let weak_nav = root.get_control::<NavigationView>("nvSample").downgrade();
    checkbox.click(move |_, _| {
        if let (Some(checkbox), Some(root), Some(nav)) = (
            weak_checkbox.upgrade(),
            weak_root.upgrade(),
            weak_nav.upgrade(),
        ) {
            change(&nav, &root, checkbox.is_checked() == Some(true));
        }
    });
}

fn wire_options(root: &Ref<Control>) {
    wire_check(root, "settingsCheck", |nav, _, checked| {
        nav.set_is_settings_visible(checked)
    });
    wire_check(root, "visibleCheck", |nav, _, checked| {
        nav.set_is_back_button_visible(if checked {
            NavigationViewBackButtonVisible::Visible
        } else {
            NavigationViewBackButtonVisible::Collapsed
        })
    });
    wire_check(root, "enableCheck", |nav, _, checked| {
        nav.set_is_back_enabled(checked)
    });
    wire_check(root, "headerCheck", |nav, _, checked| {
        nav.set_always_show_header(checked)
    });
    wire_check(root, "autoSuggestCheck", |nav, _, checked| {
        nav.set_auto_suggest_box(if checked {
            let search = AutoSuggestBox::new();
            search.set_query_icon(Some(SymbolIcon::with_symbol(Symbol::Find).upcast()));
            AutomationProperties::set_name(&search, Some("search"));
            Some(search)
        } else {
            None
        });
    });
    wire_check(root, "panemc_Check", |_, root, checked| {
        root.get_control::<Control>("PaneHyperlink")
            .set_is_visible(checked);
    });
    wire_check(root, "paneFooterCheck", |_, root, checked| {
        root.get_control::<StackPanel>("FooterStackPanel")
            .set_is_visible(checked);
    });
    wire_check(root, "sffCheck", |nav, _, checked| {
        nav.set_selection_follows_focus(if checked {
            NavigationViewSelectionFollowsFocus::Enabled
        } else {
            NavigationViewSelectionFollowsFocus::Disabled
        })
    });
    wire_check(
        root,
        "suppressselectionCheck_Checked",
        |_, root, checked| {
            root.get_control::<NavigationViewItem>("SamplePage2Item")
                .set_selects_on_invoked(!checked);
        },
    );
    for (name, target, mode, open) in [
        (
            "nvSampleLeft",
            "nvSample",
            NavigationViewPaneDisplayMode::Left,
            true,
        ),
        (
            "nvSampleTop",
            "nvSample",
            NavigationViewPaneDisplayMode::Top,
            false,
        ),
        (
            "nvSample8Left",
            "nvSample8",
            NavigationViewPaneDisplayMode::Left,
            true,
        ),
        (
            "nvSample8Top",
            "nvSample8",
            NavigationViewPaneDisplayMode::Top,
            false,
        ),
        (
            "nvSample8LeftCompact",
            "nvSample8",
            NavigationViewPaneDisplayMode::LeftCompact,
            false,
        ),
        (
            "nvSample9Left",
            "nvSample9",
            NavigationViewPaneDisplayMode::Left,
            true,
        ),
        (
            "nvSample9Top",
            "nvSample9",
            NavigationViewPaneDisplayMode::Top,
            false,
        ),
    ] {
        let option = root.get_control::<RadioButton>(name);
        let weak_option = option.downgrade();
        let weak_nav = root.get_control::<NavigationView>(target).downgrade();
        let weak_footer = root
            .get_control::<StackPanel>("FooterStackPanel")
            .downgrade();
        option.property_changed(move |change| {
            if change.property() != ToggleButton::is_checked_property().as_property() {
                return;
            }
            if let (Some(option), Some(nav)) = (weak_option.upgrade(), weak_nav.upgrade()) {
                if option.is_checked() != Some(true) {
                    return;
                }
                nav.set_pane_display_mode(mode);
                nav.set_is_pane_open(open);
                if target == "nvSample" {
                    if let Some(footer) = weak_footer.upgrade() {
                        footer.set_orientation(if mode == NavigationViewPaneDisplayMode::Top {
                            Orientation::Horizontal
                        } else {
                            Orientation::Vertical
                        });
                    }
                }
            }
        }).detach();
    }
}

#[derive(Default)]
struct AdaptiveSubscription(RefCell<Option<Rc<dyn IDisposable>>>);
impl AdaptiveSubscription {
    fn clear(&self) {
        if let Some(subscription) = self.0.borrow_mut().take() {
            subscription.dispose();
        }
    }
}
impl Drop for AdaptiveSubscription {
    fn drop(&mut self) {
        self.clear();
    }
}

fn adaptive_mode(nav: &NavigationView, width: f64) {
    nav.set_pane_display_mode(if width >= nav.compact_mode_threshold_width() {
        NavigationViewPaneDisplayMode::Top
    } else {
        NavigationViewPaneDisplayMode::Auto
    });
}

fn wire_adaptive(root: &Ref<Control>) {
    let nav = root.get_control::<NavigationView>("nvSample2");
    let subscription = Rc::new(AdaptiveSubscription::default());
    let weak_root = root.downgrade();
    let weak_nav = nav.downgrade();
    let attached_subscription = subscription.clone();
    root.attached_to_visual_tree(move |_| {
        attached_subscription.clear();
        let (Some(root), Some(nav)) = (weak_root.upgrade(), weak_nav.upgrade()) else {
            return;
        };
        let Some(host) = TopLevel::get_top_level(Some(&root)) else {
            return;
        };
        adaptive_mode(&nav, host.client_size().width);
        let weak_host = host.downgrade();
        let weak_nav = nav.downgrade();
        *attached_subscription.0.borrow_mut() = Some(host.property_changed(move |change| {
            if change.property() != TopLevel::client_size_property().as_property() {
                return;
            }
            if let (Some(host), Some(nav)) = (weak_host.upgrade(), weak_nav.upgrade()) {
                adaptive_mode(&nav, host.client_size().width);
            }
        }).detach());
    }).detach();
    root.detached_from_visual_tree(move |_| subscription.clear()).detach();
    let weak_root = root.downgrade();
    let weak_nav = nav.downgrade();
    root.property_changed(move |change| {
        if change.property() != Visual::bounds_property().as_property() {
            return;
        }
        if let (Some(root), Some(nav)) = (weak_root.upgrade(), weak_nav.upgrade()) {
            let width = TopLevel::get_top_level(Some(&root))
                .map_or(root.bounds().width, |host| host.client_size().width);
            adaptive_mode(&nav, width);
        }
    }).detach();
    let weak_root = root.downgrade();
    let weak_nav = nav.downgrade();
    nav.property_changed(move |change| {
        if change.property()
            != NavigationView::compact_mode_threshold_width_property().as_property()
        {
            return;
        }
        if let (Some(root), Some(nav)) = (weak_root.upgrade(), weak_nav.upgrade()) {
            let width = TopLevel::get_top_level(Some(&root))
                .map_or(root.bounds().width, |host| host.client_size().width);
            adaptive_mode(&nav, width);
        }
    }).detach();
}

pub(crate) fn wire(root: &Ref<Control>) -> Result<(), XamlLoadError> {
    if root
        .find_control::<Control>("nvSample5")
        .and_then(|x| x.cast::<NavigationView>())
        .is_none()
    {
        return Ok(());
    }
    let convert_error = |error| {
        XamlLoadError::with_inner("Could not initialize NavigationView samples.", error)
    };
    categories(&root.get_control::<NavigationView>("nvSample4"));
    for (number, header, transition) in [
        ("", true, false),
        ("2", false, false),
        ("4", true, false),
        ("5", true, false),
        ("6", false, false),
        ("7", false, true),
        ("8", true, false),
        ("9", false, true),
    ] {
        wire_selection(root, number, header, transition).map_err(convert_error)?;
    }
    wire_options(root);
    wire_adaptive(root);
    for number in ["2", "4", "5", "6", "7", "8", "9"] {
        let nav = root.get_control::<NavigationView>(&format!("nvSample{number}"));
        let first = nav
            .menu_items_source()
            .map_or_else(|| nav.menu_items().get_at(0), |source| source.get_at(0));
        nav.set_selected_item(first);
    }
    Ok(())
}
