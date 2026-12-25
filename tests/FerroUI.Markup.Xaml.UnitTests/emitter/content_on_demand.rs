//! The content generated code leaves for the first reader of a property (docs/xaml-themes.md, 2.7), on the menu flyouts
//! of the corpus: when it is built, what it finds, and what the run-time loader, which adds the items at once, gives
//! for the same document. Not from upstream.

use super::corpus::DOCUMENTS;
use super::differential_tests::build_generated;
use crate::support::app::xaml_test_base;
use crate::support::loader::try_load;
use ferroui_base::controls::ResourceKey;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::media::{Colors, IBrush, SolidColorBrush};
use ferroui_base::metadata::{IServiceProvider, MarkupValue};
use ferroui_base::{BoxedValue, Ref, StyledElement};
use ferroui_controls::templates::IContentOnDemand;
use ferroui_controls::{Border, Control, MenuFlyout, MenuItem};
use ferroui_markup_xaml::xaml_error_scope::with_xaml_errors;
use ferroui_markup_xaml::xaml_il::runtime::compiled as rt;
use ferroui_markup_xaml::XamlLoadError;
use std::rc::Rc;

/// The root of a document of the corpus: built by generated code, and by the run-time loader.
fn roots(name: &str) -> [Ref<Border>; 2] {
    let (_, xaml) = DOCUMENTS.iter().find(|(document, _)| *document == name).expect("a corpus document");
    let root = |value: Result<BoxedValue, XamlLoadError>| {
        let value = value.unwrap_or_else(|error| panic!("{name}: {}", error.message()));
        ValueTypes::as_object(&*value).and_then(|object| object.cast::<Border>()).expect("a border")
    };
    [root(build_generated(name).expect("the document is eligible")), root(try_load(xaml))]
}

/// The resource `Menu` of a root, or the error of the load it is part of.
fn menu(root: &Ref<Border>) -> Result<Ref<MenuFlyout>, XamlLoadError> {
    with_xaml_errors(|| {
        let value = root.upcast_ref::<StyledElement>().try_get_resource(&ResourceKey::from("Menu"), None).flatten();
        let object = value.as_ref().and_then(|value| ValueTypes::as_object(&**value));
        object.and_then(|object| object.cast::<MenuFlyout>()).ok_or_else(|| XamlLoadError::with_message("no menu"))
    })
}

fn is_waiting(menu: &MenuFlyout) -> bool {
    menu.content_on_demand().is_waiting()
}

fn items(menu: &MenuFlyout) -> Vec<Ref<Control>> {
    let control = |item: Option<BoxedValue>| item.and_then(|item| Control::from_boxed(&item));
    menu.items().iter().map(|item| control(item).expect("a control")).collect()
}

fn color(item: &Ref<Control>) -> Option<ferroui_base::media::Color> {
    let foreground: Option<Rc<dyn IBrush>> = item.cast::<MenuItem>()?.foreground();
    foreground.as_ref().and_then(|brush| brush.as_solid_color_brush()).map(|brush| brush.color())
}

#[test]
fn the_items_of_a_menu_that_is_a_resource_wait_for_a_reader() {
    let _base = xaml_test_base();
    let [generated, interpreted] = roots("menu_flyout_resource.xaml").map(|root| (menu(&root).expect("the menu"), root));
    assert!(is_waiting(&generated.0), "nobody has read the items");
    assert!(!is_waiting(&interpreted.0), "the run-time loader adds the items at once");
    assert_eq!(generated.0.placement(), interpreted.0.placement(), "the properties of the menu are there");
    let types = |menu: &MenuFlyout| items(menu).iter().map(|item| item.get_type().name()).collect::<Vec<_>>();
    assert_eq!(types(&generated.0), ["MenuItem", "Separator", "MenuItem"]);
    assert_eq!(types(&generated.0), types(&interpreted.0));
    assert!(!is_waiting(&generated.0));
    assert_eq!(items(&generated.0), items(&generated.0), "the second reader finds the same items");
}

#[test]
fn a_static_resource_of_the_items_is_the_one_of_the_declaration() {
    let _base = xaml_test_base();
    for root in roots("menu_flyout_resource.xaml") {
        let menu = menu(&root).expect("the menu");
        root.resources().set("Mark", Some(Rc::new(SolidColorBrush::with_color(Colors::BLUE)) as BoxedValue));
        assert_eq!(color(&items(&menu)[0]), Some(Colors::RED), "the brush of the time the menu was declared");
    }
    for root in roots("menu_flyout_resource.xaml") {
        let menu = menu(&root).expect("the menu");
        root.resources().remove(&ResourceKey::from("Mark"));
        assert_eq!(color(&items(&menu)[0]), Some(Colors::RED), "a brush that is taken away stays the brush of the item");
    }
}

#[test]
fn a_resource_of_an_item_is_nearer_than_the_one_of_the_declaration() {
    let _base = xaml_test_base();
    let text = |item: &Ref<Control>| {
        let header = item.cast::<MenuItem>().expect("a menu item").header().expect("a header");
        header.downcast_ref::<String>().expect("a text").clone()
    };
    let [generated, interpreted] = roots("menu_flyout_resource_nearer.xaml").map(|root| (menu(&root).expect("the menu"), root));
    assert!(is_waiting(&generated.0), "a converter that is a static resource does not keep the items from waiting");
    for (menu, _root) in [&generated, &interpreted] {
        let items = items(menu);
        assert_eq!(text(&items[0]), "Copy it");
        let inner = items[1].cast::<MenuItem>().expect("a menu item").items().iter().next().flatten().expect("an inner item");
        assert_eq!(text(&Control::from_boxed(&inner).expect("a control")), "Mine");
    }
}

#[test]
fn a_dynamic_resource_of_the_items_follows_the_resources() {
    let _base = xaml_test_base();
    let headers = roots("menu_flyout_resource.xaml").map(|root| {
        let menu = menu(&root).expect("the menu");
        root.resources().set("Copy", Some(Rc::new("Copied".to_string()) as BoxedValue));
        root.set_context_flyout(&menu);
        let item = items(&menu)[0].cast::<MenuItem>().expect("a menu item");
        item.header().and_then(|header| header.downcast_ref::<String>().cloned())
    });
    assert_eq!(headers[0], headers[1]);
}

/// The header is a property of any type, for which generated code chooses the setter when it runs. A dynamic resource is a
/// binding, so there is nothing to choose, and nothing to make the extension for.
#[test]
fn a_dynamic_resource_of_a_property_of_any_type_is_bound_directly() {
    let generated = include_str!("generated.rs");
    assert!(generated.contains("rt::bind_dynamic_resource(&context, menu_item_0."));
    assert!(!generated.contains("DynamicResourceExtension::__markup_new_1("));
}

#[test]
fn an_item_with_a_name_is_there_when_the_menu_is() {
    let _base = xaml_test_base();
    let [generated, interpreted] = roots("menu_flyout_resource_named.xaml").map(|root| menu(&root).expect("the menu"));
    assert!(!is_waiting(&generated), "the name scope of the document knows the item from the start");
    assert_eq!(items(&generated).len(), items(&interpreted).len());
    assert_eq!(items(&generated)[0].name(), Some("Item".to_string()));
}

#[test]
fn items_that_name_a_static_resource_that_is_missing_are_there_when_the_menu_is() {
    let _base = xaml_test_base();
    // A control looks for the resource once more when it is initialised, so nothing fails.
    let [generated, interpreted] = roots("menu_flyout_resource_missing.xaml").map(|root| menu(&root).expect("the menu"));
    assert!(!is_waiting(&generated), "the item looks for the resource when the menu is made");
    let foregrounds = |menu: &MenuFlyout| items(menu).iter().map(color).collect::<Vec<_>>();
    assert_eq!(foregrounds(&generated), foregrounds(&interpreted));
}

#[test]
fn an_error_of_items_that_cannot_wait_is_the_error_of_the_document() {
    fn build(_services: &Rc<dyn IServiceProvider>, _resources: &rt::HeldResources) -> Result<MarkupValue, XamlLoadError> {
        Err(XamlLoadError::with_message("Static resource 'Missing' not found."))
    }
    let _base = xaml_test_base();
    let context = rt::create_context(None, None, &[]);
    let menu = MenuFlyout::new();
    let error = rt::content_on_demand(&context, &menu, &["Missing"], build, 3, 7).expect_err("the resource is missing");
    assert!(error.message().contains("Static resource 'Missing' not found."), "{}", error.message());
    assert!(!is_waiting(&menu));
}

#[test]
fn an_error_of_an_item_has_the_same_text_when_the_items_are_read() {
    let _base = xaml_test_base();
    let [generated, interpreted] = roots("menu_flyout_resource_wrong_type.xaml");
    let expected = menu(&interpreted).expect_err("a text is no brush").message().to_string();
    let menu = menu(&generated).expect("the menu, whose items nobody has read");
    let read = || with_xaml_errors(|| Ok(menu.items().count())).expect_err("a text is no brush").message().to_string();
    assert_eq!(read(), expected);
    // Nothing is left of the items that were made, and who reads them next hears of the error too.
    assert!(is_waiting(&menu));
    assert_eq!(read(), expected);
}

#[test]
fn the_items_live_after_the_document_is_gone() {
    let _base = xaml_test_base();
    let menu = {
        let [generated, _] = roots("menu_flyout_resource.xaml");
        menu(&generated).expect("the menu")
    };
    assert_eq!(items(&menu).len(), 3);
    assert_eq!(color(&items(&menu)[0]), Some(Colors::RED), "the content holds the static resources it names");
}
