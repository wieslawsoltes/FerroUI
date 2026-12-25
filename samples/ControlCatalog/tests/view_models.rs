//! Tests of the main view model, its models and the main view.
//!
//! Not ports: the upstream sample has no tests.

use super::support::*;
use crate::models::{HomeSection, PageItem};
use crate::view_models::MainWindowViewModel;
use ferroui_base::media::StreamGeometry;
use ferroui_base::threading::Dispatcher;
use ferroui_controls::chrome::TitleBarDecorations;
use ferroui_controls::ContentPage;
use std::cell::RefCell;
use std::rc::Rc;

fn icon() -> ferroui_base::Ref<StreamGeometry> {
    StreamGeometry::parse("M0,0L1,1").unwrap()
}

fn page_item(header: &str, description: &str, section: Option<&Rc<HomeSection>>) -> Rc<PageItem> {
    PageItem::new(header, || ContentPage::new().upcast(), icon(), description, section, None)
}

fn record_changes(section: &Rc<HomeSection>) -> Rc<RefCell<Vec<String>>> {
    use ferroui_base::data::model::INotifyPropertyChanged;
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    section.property_changed().add(Rc::new(move |name: &str| sink.borrow_mut().push(name.to_string())));
    seen
}

#[test]
fn a_page_item_matches_its_header_description_and_section() {
    let _app = start_application();
    let section = HomeSection::new("Basic Input", icon());
    let item = page_item("CheckBox", "Two- and three-state check boxes", Some(&section));

    assert_eq!("Basic Input", item.section());
    assert!(item.matches_search(&PageItem::create_search_key(&["check"])));
    assert!(item.matches_search(&PageItem::create_search_key(&["three state"])));
    assert!(item.matches_search(&PageItem::create_search_key(&["basic"])));
    assert!(!item.matches_search(&PageItem::create_search_key(&["slider"])));
}

#[test]
fn hiding_a_page_item_notifies_the_visibility_of_its_section() {
    let _app = start_application();
    let section = HomeSection::new("Text", icon());
    let first = page_item("Label", "", Some(&section));
    let second = page_item("TextBox", "", Some(&section));
    section.set_items(Some(Rc::new(vec![first.clone(), second.clone()])));
    let seen = record_changes(&section);

    first.set_is_visible(false);
    assert!(section.is_section_visible());
    second.set_is_visible(false);
    assert!(!section.is_section_visible());
    assert_eq!(vec!["IsSectionVisible".to_string(), "IsSectionVisible".to_string()], *seen.borrow());
}

#[test]
fn a_section_shows_the_selection_for_its_own_page_or_while_it_is_collapsed() {
    let _app = start_application();
    let section = HomeSection::new("Text", icon());
    let item = page_item("Label", "", Some(&section));
    section.set_items(Some(Rc::new(vec![item.clone()])));
    assert!(!section.shows_selection());

    section.set_current_page(Some(item));
    assert!(section.is_current());
    assert!(section.shows_selection());
    section.set_is_expanded(true);
    assert!(!section.shows_selection());

    section.set_current_page(Some(section.page_item()));
    assert!(section.shows_selection());
}

#[test]
fn the_view_model_lists_every_upstream_page_as_available_or_unavailable() {
    let _app = start_catalog_application();
    let view_model = MainWindowViewModel::new();

    assert_eq!(14, view_model.home_sections().len());
    let available: usize = view_model.home_sections().iter().map(|s| s.items().map_or(0, |items| items.len())).sum();
    // The upstream list has 75 entries (including BackdropEffectPage in 12.2.0).
    // The native catalog also offers these pages, each exactly once and
    // available through its page factory.
    let additional_pages = ["TreeDataGrid", "FerroBoard", "FerroEdit", "Video", "Camera", "QR codes", "MediaPlayerElement", "MediaPlayerPresenter", "MediaTransportControls", "CameraCaptureUI", "InkCanvas", "InkToolbar", "IconElement", "InfoBadge", "InfoBar", "ProgressRing", "NumberBox", "RadioButtons", "RatingControl", "PersonPicture", "PagerControl", "ListView", "GridView", "SwipeControl", "Pivot", "AutoSuggestBox", "NavigationView", "ScrollView", "AnnotatedScrollBar", "SemanticZoom", "SelectorBar", "ContentDialog", "TabView", "ItemsRepeater", "Visual States", "RichTextBlock", "RichEditBox", "CartesianChart", "PieChart", "PolarChart", "SankeyChart", "TreemapChart", "GeoMap", "MapControl", "Renderer parity", "ParallaxView", "Gamepad", "Keyboard & IME", "Mouse", "Pen & Stylus", "Touch & Multi-Touch", "Scroll physics", "Key Tips", "Implicit transitions", "Theme transitions", "BreadcrumbBar", "MarkdownTextBlock", "WebView2", "PdfView", "AnimatedIcon", "AnimatedVisualPlayer", "Wizard", "HelpCard", "HelpOverlay", "Printing", "PrintPreview", "XamlUICommand", "StandardUICommand", "CommandBarFlyout", "VariableSizedWrapGrid"]
        .into_iter()
        // The first page of the section "Composition" is the upstream page "Composition".
        .chain(COMPOSITION_PAGES.into_iter().skip(1))
        .chain(CUSTOM_EFFECTS_PAGES)
        .chain(PAGES_3D)
        .collect::<Vec<_>>();
    assert_eq!(75 + additional_pages.len(), available + view_model.unavailable_pages().len());
    for header in additional_pages {
        let matches: usize = view_model.home_sections().iter().map(|section| {
            section.items().map_or(0, |items| items.iter().filter(|page| page.header() == header).count())
        }).sum();
        assert_eq!(matches, 1, "{header} must be available exactly once");
    }
    for page in view_model.unavailable_pages() {
        assert!(!page.reason.is_empty(), "{} has no reason", page.document);
    }
}

#[test]
fn ferro_edit_catalog_page_hosts_the_interactive_sample() {
    use crate::pages::FerroEditPage;
    use ferroui_base::interactivity::RoutedEventArgs;
    use ferroui_controls::{Border, Button, UserControl};
    use ferroui_edit::TextEditor;

    let _app = start_catalog_application();
    let view_model = MainWindowViewModel::new();
    let sections = view_model.home_sections();
    let item = sections.iter()
        .filter_map(|section| section.items())
        .find_map(|items| items.iter().find(|page| page.header() == "FerroEdit").cloned())
        .expect("the FerroEdit navigation item");
    let page = item.create_page().cast::<FerroEditPage>().expect("the FerroEdit page");
    let view = page.get_control::<Border>("DemoHost").child()
        .and_then(|child| child.cast::<UserControl>())
        .expect("the editor demo view");
    let editor = view.find_control::<TextEditor>("Editor").expect("the editor");
    assert!(editor.text().contains("fn main()"));

    let wrap = view.find_control::<Button>("Wrap").expect("the Word wrap button");
    assert!(!editor.word_wrap());
    wrap.raise_event(&RoutedEventArgs::with_event(Button::click_event()));
    assert!(editor.word_wrap());
}

/// The pages of the section "Composition" (not from upstream): the composition page of the
/// original, then one per feature of the WinUI composition API and of the WinUI materials, in the
/// order of the page list.
const COMPOSITION_PAGES: [&str; 20] = [
    "Composition overview",
    "Connected animations",
    "Implicit animations",
    "Pointer position",
    "Parallax",
    "Visuals",
    "Composition brushes",
    "Spring and key frame animations",
    "Shadows and lights",
    "InteractionTracker",
    "Effect brushes",
    "Alpha mask shadows",
    "ThemeShadow",
    "Zoom and manipulation",
    "Acrylic brush",
    "Blend and colour effects",
    "Lighting",
    "Reveal",
    "System backdrops",
    "Acrylic menus",
];

/// The section "Composition" follows "Media & Graphics" and has a page per feature; the pages of
/// the smoke run of the desktop entry point are among them, and the single pages they replace are
/// gone.
#[test]
fn the_composition_section_has_a_page_per_feature() {
    let _app = start_catalog_application();
    let view_model = MainWindowViewModel::new();
    let sections = view_model.home_sections();
    let titles: Vec<String> = sections.iter().map(|section| section.title()).collect();
    let media = titles.iter().position(|title| title == "Media & Graphics").expect("the section Media & Graphics");
    assert_eq!(Some("Composition"), titles.get(media + 1).map(String::as_str), "{titles:?}");
    let headers: Vec<String> =
        sections[media + 1].items().map(|items| items.iter().map(|page| page.header()).collect()).unwrap_or_default();
    assert_eq!(COMPOSITION_PAGES.to_vec(), headers);
    for header in ["Acrylic", "BitmapCache"] {
        let media_pages = sections[media].items().unwrap();
        assert!(media_pages.iter().any(|page| page.header() == header), "{header} stays in Media & Graphics");
    }
    for index in 0..crate::pages::smoke_section_count() {
        let header = crate::pages::smoke_section_header(index).expect("the header of a section of the smoke run");
        assert!(COMPOSITION_PAGES.contains(&header), "section {index} of the smoke run: {header}");
    }
    let all: Vec<String> = sections.iter().flat_map(|section| section.items().unwrap().to_vec()).map(|page| page.header()).collect();
    for header in ["Composition (WinUI)", "Materials (WinUI)"] {
        assert!(!all.iter().any(|page| page == header), "{header} is no longer a page");
    }
}

/// The pages of the section "Custom effects" (not from upstream, #455): one per family of the
/// custom effects gallery (`samples/CustomEffects`), in its order.
const CUSTOM_EFFECTS_PAGES: [&str; 5] = ["Colour effects", "Image effects", "Shader effects", "Interactive effects", "Page transitions"];

/// The section "Custom effects" follows "Composition" and has a page per family of the gallery,
/// headed by the title of the family; the single page it replaces is gone.
#[test]
fn the_custom_effects_section_has_a_page_per_family() {
    let _app = start_catalog_application();
    let view_model = MainWindowViewModel::new();
    let sections = view_model.home_sections();
    let titles: Vec<String> = sections.iter().map(|section| section.title()).collect();
    let composition = titles.iter().position(|title| title == "Composition").expect("the section Composition");
    assert_eq!(Some("Custom effects"), titles.get(composition + 1).map(String::as_str), "{titles:?}");
    let headers: Vec<String> =
        sections[composition + 1].items().map(|items| items.iter().map(|page| page.header()).collect()).unwrap_or_default();
    assert_eq!(CUSTOM_EFFECTS_PAGES.to_vec(), headers);
    let families: Vec<&str> = custom_effects::Family::ALL.iter().map(|family| family.title()).collect();
    assert_eq!(CUSTOM_EFFECTS_PAGES.to_vec(), families);
    let all: Vec<String> = sections.iter().flat_map(|section| section.items().unwrap().to_vec()).map(|page| page.header()).collect();
    assert!(!all.iter().any(|page| page == "Custom effects"), "Custom effects is a section, no longer a page");
}

/// The pages of the section "3D" (not from upstream): the pages of the 3D API of the framework, in
/// the order of the page list.
const PAGES_3D: [&str; 4] = ["Viewport3D", "3D Interaction", "3D Transforms and animation", "Diegetic 3D UI"];

/// The section "3D" follows "Custom effects" and has the pages of the 3D API.
#[test]
fn the_3d_section_follows_the_custom_effects() {
    let _app = start_catalog_application();
    let view_model = MainWindowViewModel::new();
    let sections = view_model.home_sections();
    let titles: Vec<String> = sections.iter().map(|section| section.title()).collect();
    let effects = titles.iter().position(|title| title == "Custom effects").expect("the section Custom effects");
    assert_eq!(Some("3D"), titles.get(effects + 1).map(String::as_str), "{titles:?}");
    let headers: Vec<String> =
        sections[effects + 1].items().map(|items| items.iter().map(|page| page.header()).collect()).unwrap_or_default();
    assert_eq!(PAGES_3D.to_vec(), headers);
}

/// The OpenGL pages are hidden from the side bar for now, not removed: they are in no section, each
/// is recorded as left out with the reason of a hidden page (the lease page with what it waits for,
/// as before), and the classes of the two pages that load are still those of their documents.
#[test]
fn the_open_gl_pages_are_hidden_from_the_side_bar() {
    let _app = start_catalog_application();
    let view_model = MainWindowViewModel::new();
    let all: Vec<String> = view_model
        .home_sections()
        .iter()
        .flat_map(|section| section.items().unwrap().to_vec())
        .map(|page| page.header())
        .collect();
    for (header, document) in [
        ("OpenGL", "/Pages/OpenGlPage.xaml"),
        ("OpenGL Lease", "/Pages/OpenGl/OpenGlLeasePage.xaml"),
        ("OpenGL Interop", "/Pages/OpenGl/OpenGlInteropPage.xaml"),
    ] {
        assert!(!all.iter().any(|page| page == header), "{header} is not in the side bar");
        let page = view_model
            .unavailable_pages()
            .iter()
            .find(|page| page.document == document)
            .unwrap_or_else(|| panic!("{document} is recorded as left out"));
        assert_eq!(page.header, header);
        assert_eq!(page.section, "Media & Graphics");
        match crate::excluded(document) {
            // The lease page waits for its code-behind, as before.
            Some(excluded) => assert_eq!(page.reason, excluded.reason),
            None => {
                assert_eq!(page.reason, crate::view_models::HIDDEN);
                assert!(crate::markup::XamlClass::find(document).is_some(), "{document} keeps its class");
            }
        }
    }
}

#[test]
fn filter_shows_the_matching_pages_and_expands_their_sections() {
    let _app = start_catalog_application();
    let view_model = MainWindowViewModel::new();
    let sections = view_model.home_sections();
    let all_pages = || sections.iter().flat_map(|s| s.items().unwrap().to_vec()).collect::<Vec<_>>();
    assert!(all_pages().iter().all(|page| page.is_visible()));
    assert!(sections.iter().all(|section| !section.is_expanded()));

    view_model.set_query(Some("border".to_string()));
    let visible: Vec<String> = all_pages().iter().filter(|p| p.is_visible()).map(|p| p.header()).collect();
    assert!(visible.contains(&"Border".to_string()), "{visible:?}");
    assert!(visible.len() < all_pages().len());
    for section in sections.iter() {
        assert_eq!(section.is_section_visible(), section.is_expanded(), "{}", section.title());
    }

    view_model.set_query(Some("  ".to_string()));
    assert!(all_pages().iter().all(|page| page.is_visible()));
    assert!(sections.iter().all(|section| !section.is_expanded()));
}

#[test]
fn the_title_bar_decoration_switches_change_the_decorations() {
    let _app = start_application();
    let view_model = MainWindowViewModel::new();
    assert!(view_model.show_title());

    view_model.set_show_title(false);
    assert!(!view_model.show_title());
    assert_eq!(TitleBarDecorations::ALL & !TitleBarDecorations::TITLE, view_model.title_bar_decorations());
    view_model.set_show_title(true);
    assert_eq!(TitleBarDecorations::ALL, view_model.title_bar_decorations());
}

/// The main window with the view model as its data context, shown.
fn show_main_window(view_model: &Rc<MainWindowViewModel>) -> ferroui_base::Ref<crate::MainWindow> {
    let window = crate::MainWindow::new();
    window.set_data_context(Some(view_model.clone() as ferroui_base::BoxedValue));
    window.show();
    Dispatcher::ui_thread().run_jobs(None);
    window
}

#[test]
fn the_main_view_navigates_to_the_home_page_and_gives_the_view_model_its_navigator() {
    let _app = start_catalog_application();
    let view_model = MainWindowViewModel::new();
    let window = show_main_window(&view_model);

    let navigator = view_model.navigator().expect("the navigation page of the main view");
    assert_eq!(1, navigator.stack_depth());
    assert!(view_model.current_page_item().is_some_and(|current| Rc::ptr_eq(&current, &view_model.home_item())));
    window.close();
}

#[test]
fn navigating_to_an_item_replaces_the_page_and_marks_its_section() {
    let _app = start_catalog_application();
    let view_model = MainWindowViewModel::new();
    let window = show_main_window(&view_model);
    let item = view_model.home_sections()[0].items().unwrap()[0].clone();

    view_model.navigate_to_item(&item);
    Dispatcher::ui_thread().run_jobs(None);

    assert!(view_model.current_page_item().is_some_and(|current| Rc::ptr_eq(&current, &item)));
    assert_eq!(1, view_model.navigator().unwrap().stack_depth());
    let section = view_model.home_sections().iter().find(|s| s.title() == item.section()).cloned().unwrap();
    assert!(section.is_current());
    // The open pane of the shell opens the section too (tests/shell.rs).
    window.close();
}

/// Every page the application offers constructs and is shown by the
/// navigation page of the main view (the settings page needs the
/// application of the catalog and is left to the smoke run of the desktop
/// entry point).
#[test]
fn every_available_page_is_shown_by_the_main_view() {
    let _app = start_catalog_application();
    let view_model = MainWindowViewModel::new();
    let window = show_main_window(&view_model);

    let mut shown = 0;
    for item in crate::smoke::pages(&view_model) {
        if Rc::ptr_eq(&item, &view_model.settings_item()) {
            continue;
        }
        view_model.navigate_to_item(&item);
        Dispatcher::ui_thread().run_jobs(None);
        assert!(
            view_model.current_page_item().is_some_and(|current| Rc::ptr_eq(&current, &item)),
            "{} is not the current page",
            item.header()
        );
        shown += 1;
    }
    assert!(shown > 1);
    window.close();
}
