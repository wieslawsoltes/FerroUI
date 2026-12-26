//! The content generated code leaves for the first reader of a property (docs/xaml-themes.md, 2.7), on the menu flyouts
//! of the corpus: when it is built, what it finds, and what the run-time loader, which adds the items at once, gives
//! for the same document. Not from upstream.

use super::corpus::DOCUMENTS;
use super::differential_tests::build_generated;
use crate::support::app::xaml_test_base;
use crate::support::loader::{load_as, try_load};
use ferroui_base::controls::{IDeferredContent, ResourceDictionary, ResourceKey};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::media::{Color, Colors, IBrush, SolidColorBrush};
use ferroui_base::metadata::{IServiceProvider, MarkupValue};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{BoxedValue, FerroObject, Ref, StyledElement};
use ferroui_controls::templates::IContentOnDemand;
use ferroui_controls::{Border, Control, MenuFlyout, MenuItem};
use ferroui_markup_xaml::xaml_error_scope::with_xaml_errors;
use ferroui_markup_xaml::xaml_il::runtime::compiled as rt;
use ferroui_markup_xaml::XamlLoadError;
use std::cell::Cell;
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

fn color(item: &Ref<Control>) -> Option<Color> {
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

/// `x:Shared="False"`: every look-up makes the resource anew, so two items that name it get an object each. The same holds
/// when the items are made a second time, after one of them could not be made.
#[test]
fn a_resource_that_is_not_shared_is_made_for_each_item_that_names_it() {
    struct Icon;
    impl IDeferredContent for Icon {
        fn build(&self, _services: Option<&Rc<dyn IServiceProvider>>) -> Option<BoxedValue> {
            Some(Control::boxed(Border::new()))
        }
    }
    static DOCUMENT: rt::DocumentInfo = rt::DocumentInfo { base_uri: None, namespaces: &[] };
    ferroui_base::ferro_thread_local! {
        static FAILS: Cell<bool> = const { Cell::new(true) };
    }
    fn build(services: &Rc<dyn IServiceProvider>, resources: &rt::HeldResources) -> Result<MarkupValue, XamlLoadError> {
        let context = rt::deferred_context(services, &DOCUMENT);
        let menu = rt::content_owner::<MenuFlyout>(services);
        for line in [4, 5] {
            let item = MenuItem::new();
            item.set_icon(rt::held_resource_value(&context, resources, MenuItem::icon_property().as_property(), "Icon", line, 1)?);
            menu.items().add(Some(Control::boxed(item)));
            if FAILS.take() {
                return Err(XamlLoadError::with_message("an item could not be made"));
            }
        }
        Ok(None)
    }
    let _base = xaml_test_base();
    let root = Border::new();
    root.resources().add_not_shared_deferred("Icon", Rc::new(Icon));
    let context = rt::create_context(None, None, &[]);
    rt::push_parent(&context, &root);
    let menu = MenuFlyout::new();
    rt::content_on_demand(&context, &menu, &["Icon", "Icon"], build, 3, 7).expect("the resource is there");
    assert!(is_waiting(&menu));
    let error = with_xaml_errors(|| Ok(menu.items().count())).expect_err("the first item fails");
    assert!(error.message().contains("an item could not be made"), "{}", error.message());

    let icons: Vec<_> = items(&menu)
        .iter()
        .map(|item| item.cast::<MenuItem>().expect("a menu item").icon().and_then(|icon| Control::from_boxed(&icon)).expect("an icon"))
        .collect();
    assert_eq!(icons.len(), 2);
    assert_ne!(icons[0], icons[1], "each item has an icon of its own");
}

/// A menu in a theme dictionary gets the resources of the theme variant that the dictionary has as its key when the menu is
/// made, and so do its items, whatever key the dictionary has when somebody opens the menu. That is what the items always
/// got while they were made with the menu, and what the run-time loader, which makes them so, still gives them.
///
/// No element is around this menu: a dynamic resource takes the theme variant of its place only then. In the resources of an
/// element it follows the theme variant of that element, whatever key a dictionary has, and that did not change either.
#[test]
fn the_items_have_the_theme_variant_that_the_menu_was_made_for() {
    const XAML: &str = "
<ResourceDictionary xmlns='https://github.com/ferroui' xmlns:x='http://schemas.microsoft.com/winfx/2006/xaml'>
  <ResourceDictionary.ThemeDictionaries>
    <ResourceDictionary x:Key='Light'><Color x:Key='Tone'>Red</Color></ResourceDictionary>
    <ResourceDictionary x:Key='Dark'><Color x:Key='Tone'>Blue</Color></ResourceDictionary>
  </ResourceDictionary.ThemeDictionaries>
  <ResourceDictionary.MergedDictionaries>
    <ResourceDictionary>
      <ResourceDictionary.ThemeDictionaries>
        <ResourceDictionary x:Key='Light'>
          <MenuFlyout x:Key='Menu'>
            <MenuItem Icon='{StaticResource Tone}'/>
            <SolidColorBrush Color='{DynamicResource Tone}'/>
          </MenuFlyout>
        </ResourceDictionary>
      </ResourceDictionary.ThemeDictionaries>
    </ResourceDictionary>
  </ResourceDictionary.MergedDictionaries>
</ResourceDictionary>";
    static DOCUMENT: rt::DocumentInfo = rt::DocumentInfo { base_uri: None, namespaces: &[] };
    fn build(services: &Rc<dyn IServiceProvider>, resources: &rt::HeldResources) -> Result<MarkupValue, XamlLoadError> {
        let context = rt::deferred_context(services, &DOCUMENT);
        let menu = rt::content_owner::<MenuFlyout>(services);
        let item = MenuItem::new();
        item.set_icon(rt::held_resource_value(&context, resources, MenuItem::icon_property().as_property(), "Tone", 13, 15)?);
        menu.items().add(Some(Control::boxed(item)));
        let brush = SolidColorBrush::new();
        rt::push_parent(&context, &brush);
        rt::bind_dynamic_resource(&context, brush.upcast_ref::<FerroObject>(), SolidColorBrush::color_property().as_property(), "Tone", 14, 15)?;
        context.pop_parent();
        menu.items().add(rt::to_value(brush));
        Ok(None)
    }
    fn dictionary(provider: Option<&FerroObject>) -> Ref<ResourceDictionary> {
        provider.and_then(|object| object.downcast_ref::<ResourceDictionary>()).expect("a dictionary").to_ref()
    }
    /// The menu of generated code in the innermost of the dictionaries.
    fn generated(dictionaries: &[Ref<ResourceDictionary>; 3]) -> Ref<MenuFlyout> {
        let context = rt::create_context(None, None, &[]);
        dictionaries.iter().for_each(|dictionary| rt::push_parent(&context, dictionary));
        let menu = MenuFlyout::new();
        rt::content_on_demand(&context, &menu, &["Tone"], build, 12, 11).expect("the resource is there");
        assert!(is_waiting(&menu));
        menu
    }
    /// The menu of the document, which the run-time loader makes with its items.
    fn loaded(dictionaries: &[Ref<ResourceDictionary>; 3]) -> Ref<MenuFlyout> {
        let value = dictionaries[2].try_get_value(&ResourceKey::from("Menu")).flatten().expect("the menu");
        ValueTypes::as_object(&*value).and_then(|object| object.cast::<MenuFlyout>()).expect("a menu")
    }
    let _base = xaml_test_base();
    let (light, dark) = (ThemeVariant::light(), ThemeVariant::dark());
    for (made_for, then, expected) in [(&light, &dark, Colors::RED), (&dark, &light, Colors::BLUE)] {
        for make in [generated, loaded] {
            let document: Ref<ResourceDictionary> = load_as(XAML);
            let merged = dictionary(document.merged_dictionaries().get(0).as_object());
            let with_menu = dictionary(merged.theme_dictionary(&light).expect("the dictionary of the menu").as_object());
            let host = Border::new();
            host.set_resources(document.clone());
            with_menu.set_key(Some(made_for.clone()));
            let menu = make(&[document, merged, with_menu.clone()]);
            with_menu.set_key(Some(then.clone()));
            let items: Vec<Option<BoxedValue>> = menu.items().iter().collect();
            let icon = items[0].as_ref().and_then(Control::from_boxed).and_then(|item| item.cast::<MenuItem>()).and_then(|item| item.icon());
            assert_eq!(icon.and_then(|icon| icon.downcast_ref::<Color>().copied()), Some(expected), "the static resource");
            let brush = items[1].as_ref().and_then(|brush| ValueTypes::as_object(&**brush)).and_then(|brush| brush.cast::<SolidColorBrush>());
            assert_eq!(brush.expect("the brush").color(), expected, "the dynamic resource of an object that is no element");
        }
    }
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
