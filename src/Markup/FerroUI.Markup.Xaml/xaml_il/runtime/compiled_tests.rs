//! Tests of the context factory of compiled markup ([`super::compiled`]).
//! Not tests of upstream: upstream's compiler generates the context class;
//! these check that the factory gives generated code the context the
//! run-time loader's framework language creates.

use std::rc::Rc;

use ferroui_base::controls::{NameScope, NameScopeRef};
use ferroui_base::metadata::IServiceProvider;
use ferroui_base::BoxedValue;

use super::XmlNamespaceTypes;
use super::compiled::{create_context, populate_context, to_value, DocumentInfo, XmlNamespaceTable, FRAMEWORK_CONTEXT};
use super::{IFerroXamlIlEagerParentStackProvider, IFerroXamlIlParentStackProvider, IFerroXamlIlXmlNamespaceInfoProvider};
use crate::test_support::{boxed, TestServiceProvider};
use crate::{IRootObjectProvider, IUriContext};

const NAMESPACES: XmlNamespaceTable =
    &[("", &[("FerroUI.Controls", "FerroUI.Controls", &[]), ("FerroUI.Media", "FerroUI.Base", &[])]), ("x", &[])];

fn values(list: &[BoxedValue]) -> Vec<i32> {
    list.iter().map(|value| *value.downcast_ref::<i32>().expect("an i32")).collect()
}

#[test]
fn the_context_has_every_service_of_the_framework_language() {
    let context = create_context(None, Some("ferres://Assembly/Views/Main.xaml"), NAMESPACES);
    assert_eq!(context.definition(), FRAMEWORK_CONTEXT);
    let provider: Rc<dyn IServiceProvider> = context.clone();
    assert!(provider.get_service_of::<Rc<dyn IRootObjectProvider>>().is_some());
    assert!(provider.get_service_of::<Rc<dyn IFerroXamlIlParentStackProvider>>().is_some());
    let uri_context = provider.get_service_of::<Rc<dyn IUriContext>>().expect("a URI context");
    // The base URI is the URL of the canonical text of the document's URI: the scheme and the
    // authority in lower case, as the `Uri` of the text compared and resolved it (C5 of #423).
    assert_eq!(uri_context.base_uri().as_ref().map(url::Url::as_str), Some("ferres://assembly/Views/Main.xaml"));
}

#[test]
fn the_namespace_information_is_the_table_of_the_document() {
    let context = create_context(None, None, NAMESPACES);
    let provider: Rc<dyn IServiceProvider> = context;
    let info = provider
        .get_service_of::<Rc<dyn IFerroXamlIlXmlNamespaceInfoProvider>>()
        .expect("the namespace information");
    let namespaces = info.xml_namespaces();
    assert_eq!(namespaces.len(), 2);
    let default: Vec<(String, String)> =
        namespaces[""].iter().map(|info| (info.clr_namespace(), info.clr_assembly_name())).collect();
    assert_eq!(
        default,
        [
            ("FerroUI.Controls".to_string(), "FerroUI.Controls".to_string()),
            ("FerroUI.Media".to_string(), "FerroUI.Base".to_string())
        ]
    );
    assert!(namespaces["x"].is_empty());
}

#[test]
fn the_namespace_information_has_the_types_the_compiler_resolved() {
    use ferroui_base::data::core::expression_nodes::CastTarget;
    use ferroui_base::StaticType;
    const TYPED: XmlNamespaceTable = &[(
        "",
        &[
            ("FerroUI.Controls", "FerroUI.Controls", &[("TextBox", || CastTarget::Class(<ferroui_controls::TextBox as StaticType>::TYPE))]),
            ("FerroUI.Media", "FerroUI.Base", &[]),
        ],
    )];
    let context = create_context(None, None, TYPED);
    let provider: Rc<dyn IServiceProvider> = context;
    let info = provider
        .get_service_of::<Rc<dyn IFerroXamlIlXmlNamespaceInfoProvider>>()
        .expect("the namespace information");
    let namespaces = info.xml_namespaces();
    let controls = &namespaces[""][0];
    assert_eq!(controls.types().iter().map(|(name, _)| *name).collect::<Vec<_>>(), ["TextBox"]);
    match controls.find_type("TextBox") {
        Some(CastTarget::Class(class)) => assert!(std::ptr::eq(class, <ferroui_controls::TextBox as StaticType>::TYPE)),
        _ => panic!("the class of the entry was expected"),
    }
    assert!(controls.find_type("Button").is_none());
    assert!(namespaces[""][1].types().is_empty());
}

const FERRO_XML: &str = "https://github.com/ferroui";

fn listed(entries: &[(&'static str, &'static str, XmlNamespaceTypes)]) -> Vec<(String, String, usize)> {
    super::compiled::expand_xml_namespace_entries(entries)
        .iter()
        .map(|info| (info.clr_namespace(), info.clr_assembly_name(), info.types().len()))
        .collect()
}

#[test]
fn a_reference_stands_for_every_namespace_its_assembly_maps_in_its_order() {
    ferroui_controls::register_types();
    let assembly = ferroui_base::metadata::MarkupAssembly::find("FerroUI.Controls").expect("registered");
    let expected: Vec<(String, String, usize)> = assembly
        .xmlns_definitions
        .iter()
        .filter(|definition| definition.xml_namespace == FERRO_XML)
        .map(|definition| (definition.namespace.to_owned(), "FerroUI.Controls".to_owned(), 0))
        .collect();
    assert!(expected.len() > 1);
    assert_eq!(listed(&[(FERRO_XML, "FerroUI.Controls", &[])]), expected);
}

#[test]
fn types_the_compiler_resolved_stay_on_their_entry_in_place() {
    use ferroui_base::data::core::expression_nodes::CastTarget;
    use ferroui_base::StaticType;
    ferroui_controls::register_types();
    const TYPES: XmlNamespaceTypes =
        &[("TextBox", || CastTarget::Class(<ferroui_controls::TextBox as StaticType>::TYPE))];
    let found = listed(&[(FERRO_XML, "FerroUI.Controls", &[]), ("FerroUI.Controls", "FerroUI.Controls", TYPES)]);
    assert_eq!(found.iter().filter(|entry| entry.0 == "FerroUI.Controls").count(), 1, "not listed twice");
    assert_eq!(found.iter().find(|entry| entry.0 == "FerroUI.Controls").unwrap().2, 1);
    assert!(found.len() > 1, "the other namespaces of the assembly are still there");
}

#[test]
fn an_assembly_that_is_not_registered_keeps_only_what_the_compiler_resolved() {
    use ferroui_base::data::core::expression_nodes::CastTarget;
    use ferroui_base::StaticType;
    const TYPES: XmlNamespaceTypes =
        &[("TextBox", || CastTarget::Class(<ferroui_controls::TextBox as StaticType>::TYPE))];
    assert!(listed(&[(FERRO_XML, "Not.Registered", &[])]).is_empty());
    let found = listed(&[(FERRO_XML, "Not.Registered", &[]), ("Some.Namespace", "Not.Registered", TYPES)]);
    assert_eq!(found, [("Some.Namespace".to_owned(), "Not.Registered".to_owned(), 1)]);
}

#[test]
fn a_table_written_with_every_namespace_reads_as_it_did() {
    let entries: &[(&'static str, &'static str, XmlNamespaceTypes)] =
        &[("FerroUI.Controls", "FerroUI.Controls", &[]), ("FerroUI.Media", "FerroUI.Base", &[])];
    assert_eq!(
        listed(entries),
        [
            ("FerroUI.Controls".to_owned(), "FerroUI.Controls".to_owned(), 0),
            ("FerroUI.Media".to_owned(), "FerroUI.Base".to_owned(), 0)
        ]
    );
}

#[test]
fn compiled_namespace_scopes_shadow_restore_and_keep_captured_tables_stable() {
    use super::compiled::push_namespace_scope;
    let context = create_context(None, None, NAMESPACES);
    let provider: Rc<dyn IServiceProvider> = context.clone();
    let namespaces = || provider.get_service_of::<Rc<dyn IFerroXamlIlXmlNamespaceInfoProvider>>().unwrap().xml_namespaces();
    let outer = push_namespace_scope(&context, &[("p", &[("Outer.Views", "App", &[])])]);
    let captured = namespaces();
    assert_eq!(captured["p"][0].clr_namespace(), "Outer.Views");
    let inner = push_namespace_scope(&context, &[("p", &[("Inner.Views", "App", &[])])]);
    assert_eq!(namespaces()["p"][0].clr_namespace(), "Inner.Views");
    // Out-of-order cleanup must not expose a dropped outer scope underneath the active one.
    drop(outer);
    assert_eq!(namespaces()["p"][0].clr_namespace(), "Inner.Views");
    drop(inner);
    assert!(!namespaces().contains_key("p"));
    assert!(namespaces().contains_key(""));
    assert_eq!(captured["p"][0].clr_namespace(), "Outer.Views");
    let failed = (|| -> Result<(), ()> {
        let _guard = push_namespace_scope(&context, &[("p", &[("Failed.Views", "App", &[])])]);
        Err(())
    })();
    assert!(failed.is_err());
    assert!(!namespaces().contains_key("p"));
}

#[test]
fn emitted_deferred_context_uses_declaration_namespaces_after_parent_scope_ends() {
    use super::compiled::{deferred_context, push_namespace_scope};
    let context = create_context(None, None, NAMESPACES);
    let declaration: XmlNamespaceTable = &[("local", &[("Inner.Views", "App", &[])])];
    let guard = push_namespace_scope(&context, declaration);
    let provider: Rc<dyn IServiceProvider> = context;
    drop(guard);
    let deferred = deferred_context(&provider, &DocumentInfo {
        base_uri: Some("ferres://App/Template.xaml"), namespaces: declaration,
    });
    let deferred_provider: Rc<dyn IServiceProvider> = deferred;
    let info = deferred_provider.get_service_of::<Rc<dyn IFerroXamlIlXmlNamespaceInfoProvider>>().unwrap();
    assert_eq!(info.xml_namespaces()["local"][0].clr_namespace(), "Inner.Views");
    assert!(!provider.get_service_of::<Rc<dyn IFerroXamlIlXmlNamespaceInfoProvider>>().unwrap().xml_namespaces().contains_key("local"));
}

#[test]
fn the_base_uri_of_a_deferred_build_is_the_one_a_context_of_the_document_has() {
    use super::compiled::deferred_context;
    let parent: Rc<dyn IServiceProvider> = create_context(None, None, NAMESPACES);
    // An upper-case scheme and authority (read in lower case), two documents whose texts differ
    // only in their last segment, a text that is not an absolute URI, and no URI at all.
    let documents = [
        Some("FERRES://App/Views/Template.xaml"),
        Some("ferres://App/Views/Other.xaml"),
        Some("Views/Template.xaml"),
        None,
    ];
    // Every document is asked twice: the second build has the URI kept for the document.
    for _ in 0..2 {
        for base_uri in documents {
            let expected = create_context(None, base_uri, NAMESPACES).base_uri();
            let deferred = deferred_context(&parent, &DocumentInfo { base_uri, namespaces: NAMESPACES });
            assert_eq!(deferred.base_uri(), expected, "{base_uri:?}");
        }
    }
    let first = deferred_context(&parent, &DocumentInfo { base_uri: documents[0], namespaces: NAMESPACES });
    assert_eq!(first.base_uri().map(String::from).as_deref(), Some("ferres://app/Views/Template.xaml"));
    // The context has a URI of its own: replacing it does not reach the next build.
    first.set_base_uri(None);
    let next = deferred_context(&parent, &DocumentInfo { base_uri: documents[0], namespaces: NAMESPACES });
    assert!(next.base_uri().is_some());
}

#[test]
fn the_name_scope_field_is_the_scope_of_the_parent() {
    let scope = NameScopeRef::new(NameScope::new());
    let parent = TestServiceProvider::new().with_name_scope(scope.clone()).sp();
    let context = create_context(Some(parent), None, NAMESPACES);
    let field = context.name_scope_field().expect("the name scope field");
    assert!(Rc::ptr_eq(&field, &scope.0));

    let orphan = create_context(None, None, NAMESPACES);
    assert!(orphan.name_scope_field().is_none());
}

#[test]
fn the_parent_stack_is_the_pushed_objects_then_the_parents_of_the_parent() {
    // The parents of the parent provider, the outermost first: 10 holds 11.
    let parent = TestServiceProvider::new().with_parents(vec![boxed(10i32), boxed(11i32)]).sp();
    let context = create_context(Some(parent), None, NAMESPACES);
    context.push_parent(to_value(1i32));
    context.push_parent(to_value(2i32));
    let provider: Rc<dyn IServiceProvider> = context.clone();
    let stack = provider.get_service_of::<Rc<dyn IFerroXamlIlParentStackProvider>>().expect("a parent stack");
    assert_eq!(values(&stack.parents()), [2, 1, 11, 10]);
    let eager: Rc<dyn IFerroXamlIlEagerParentStackProvider> = context.clone();
    assert_eq!(values(&eager.direct_parents_stack()), [1, 2]);
    context.pop_parent();
    assert_eq!(values(&stack.parents()), [1, 11, 10]);
}

#[test]
fn the_populate_context_has_the_root_object() {
    let context = populate_context(None, &DocumentInfo { base_uri: None, namespaces: NAMESPACES }, to_value(7i32));
    let provider: Rc<dyn IServiceProvider> = context;
    let root = provider.get_service_of::<Rc<dyn IRootObjectProvider>>().expect("a root object provider");
    assert_eq!(root.root_object().and_then(|root| root.downcast_ref::<i32>().copied()), Some(7));
}

#[test]
fn an_object_is_an_instance_of_its_class_and_its_bases() {
    use ferroui_base::StaticType;
    use ferroui_controls::{Button, Control, TextBlock};
    use super::compiled::{class_handle, is_instance};
    let button = to_value(Button::new());
    assert!(is_instance(&button, class_handle(<Button as StaticType>::TYPE)));
    assert!(is_instance(&button, class_handle(<Control as StaticType>::TYPE)));
    assert!(!is_instance(&button, class_handle(<TextBlock as StaticType>::TYPE)));
    assert!(!is_instance(&None, class_handle(<Button as StaticType>::TYPE)));
}

#[test]
fn a_value_in_a_nullable_form_is_an_instance_of_what_it_holds() {
    use super::compiled::{is_instance, markup_handle};
    use ferroui_base::media::{Brushes, IBrush};
    use ferroui_base::metadata::MarkupTyped;
    crate::register_types();
    // What `ResolveByName` provides for a property of type `Option<Rc<dyn IBrush>>`: the
    // element in the form the property stores.
    let brush: Rc<dyn IBrush> = Brushes::red();
    let stored: BoxedValue = Rc::new(Some(brush));
    let value = Some(stored);
    let contract = markup_handle(<dyn IBrush as MarkupTyped>::MARKUP);
    assert!(is_instance(&value, contract));
    // The null of the form is not an instance (`isinst` of null).
    let null: BoxedValue = Rc::new(Option::<Rc<dyn IBrush>>::None);
    assert!(!is_instance(&Some(null), contract));
}

#[test]
fn a_value_cast_to_a_handle_is_held_untyped() {
    use super::compiled::cast_untyped;
    use ferroui_base::data::core::ValueType;
    crate::register_types();
    // A value of a type with a registered cast: the value as the target, then untyped.
    let value = cast_untyped(Some(String::from("text")), ValueType::of::<String>(), 1, 2).expect("the text");
    assert_eq!(value.and_then(|value| value.downcast_ref::<String>().cloned()).as_deref(), Some("text"));
    let null = cast_untyped(Option::<String>::None, ValueType::of::<Option<String>>(), 1, 2).expect("null");
    assert!(null.is_none());
    let error = cast_untyped(1.5_f64, ValueType::of::<String>(), 3, 4).expect_err("a number is no text");
    assert!(error.message().starts_with("Unable to cast the value to "), "{}", error.message());
    assert!(error.message().ends_with("Line 3, position 4. (line 3 position 4)"), "{}", error.message());
}

#[test]
fn a_value_is_an_instance_of_the_types_it_is_assignable_to() {
    use ferroui_base::data::core::ValueType;
    use super::compiled::is_instance;
    let text = to_value(String::from("text"));
    assert!(is_instance(&text, ValueType::of::<String>()));
    assert!(!is_instance(&text, ValueType::of::<f64>()));
}

#[test]
fn an_untyped_value_converts_to_the_declared_type_or_fails_as_the_loader_does() {
    use super::compiled::exact;
    let value: Option<String> = exact(to_value(String::from("a")), "T.M", 0, 1, 2).expect("a string");
    assert_eq!(value.as_deref(), Some("a"));
    let null: Option<String> = exact(None, "T.M", 0, 1, 2).expect("null converts to a nullable");
    assert_eq!(null, None);
    let error = exact::<f64>(to_value(String::from("a")), "T.M", 0, 3, 4).expect_err("a string is no number");
    assert!(error.message().starts_with("T.M: "), "{}", error.message());
    assert!(error.message().ends_with("Line 3, position 4. (line 3 position 4)"), "{}", error.message());
}

#[test]
fn the_error_of_an_assignment_without_a_setter_names_the_type_of_the_value() {
    use super::compiled::no_setter;
    use ferroui_base::StaticType;
    use ferroui_controls::Button;
    // The type is named by the full name of its class.
    let error = no_setter("Background", &to_value(Button::new()), 1, 2);
    assert_eq!(
        error.message(),
        format!(
            "No setter of property Background accepts a value of type '{}' Line 1, position 2. (line 1 position 2)",
            <Button as StaticType>::TYPE.full_name()
        )
    );
    let error = no_setter("Background", &None, 1, 2);
    assert_eq!(error.message(), "No setter of property Background accepts null Line 1, position 2. (line 1 position 2)");
}

// --- the binds of a template build -----------------------------------------------------------
//
// `bind_dynamic_resource` and `bind_template_binding` make the expression of the binding
// without the extension the statements of generated code created. Each is compared here with
// those statements, written out as the emitter wrote them.

mod template_binds {
    use std::rc::Rc;

    use ferroui_base::controls::ResourceDictionary;
    use ferroui_base::data::TemplateBinding;
    use ferroui_base::media::{Color, Colors, SolidColorBrush};
    use ferroui_base::metadata::IServiceProvider;
    use ferroui_base::styling::ThemeVariant;
    use ferroui_base::{FerroObject, FerroProperty, Ref};
    use ferroui_controls::primitives::TemplatedControl;
    use ferroui_controls::{Border, Button};

    use super::super::compiled::{
        bind, bind_dynamic_resource, bind_template_binding, create_context, property_value, provide_value, string_object,
        to_value,
    };
    use super::super::IFerroXamlIlEagerParentStackProvider;
    use super::{values, NAMESPACES};
    use crate::markup_extensions::DynamicResourceExtension;
    use crate::test_support::{boxed, TestServiceProvider};
    use crate::xaml_il::runtime::XamlIlContext;

    type Bind = fn(&Rc<XamlIlContext>, &Ref<FerroObject>, &'static FerroProperty, &str);

    /// The bind of the runtime.
    fn direct(context: &Rc<XamlIlContext>, target: &Ref<FerroObject>, property: &'static FerroProperty, key: &str) {
        bind_dynamic_resource(context, target, property, key, 3, 9).expect("the resource is bound");
    }

    /// The statements of generated code the bind of the runtime stands for.
    fn statements(context: &Rc<XamlIlContext>, target: &Ref<FerroObject>, property: &'static FerroProperty, key: &str) {
        let extension = DynamicResourceExtension::__markup_new_1(string_object(key));
        let provided =
            provide_value(context, property_value(property), &extension, DynamicResourceExtension::__markup_ProvideValue_0);
        bind(target, property, provided, 3, 9).expect("the resource is bound");
    }

    const BINDS: [(&str, Bind); 2] = [("direct", direct), ("statements", statements)];

    fn brush(color: Color) -> Option<ferroui_base::BoxedValue> {
        Some(boxed(SolidColorBrush::with_color(color)))
    }

    fn background_color(border: &Border) -> Option<Color> {
        border.background().map(|brush| brush.as_solid_color_brush().expect("a solid color brush").color())
    }

    /// A border with the resource `brush`, and a context whose parent service provider is
    /// `parent`, with the border pushed as the element being built.
    fn element(parent: Rc<dyn IServiceProvider>) -> (Ref<Border>, Rc<XamlIlContext>) {
        let border = Border::new();
        border.resources().add("brush", brush(Colors::BLUE));
        let context = create_context(Some(parent), None, NAMESPACES);
        context.push_parent(to_value(border.clone()));
        (border, context)
    }

    #[test]
    fn a_dynamic_resource_of_a_template_is_bound_at_the_template_priority() {
        for (name, bind) in BINDS {
            let (border, context) = element(TestServiceProvider::new().in_control_template().sp());
            bind(&context, border.upcast_ref::<FerroObject>(), Border::background_property(), "brush");
            assert_eq!(background_color(&border), Some(Colors::BLUE), "{name}");
            // A local value is above the binding, and does not replace it.
            border.set_value(Border::background_property(), Some(SolidColorBrush::with_color(Colors::RED).into()));
            assert_eq!(background_color(&border), Some(Colors::RED), "{name}");
            border.clear_value(Border::background_property());
            assert_eq!(background_color(&border), Some(Colors::BLUE), "{name}");
            // The target property was cleared after the bind, as after `ProvideValue`.
            assert!(context.target_property().is_none(), "{name}");
        }
    }

    #[test]
    fn a_dynamic_resource_outside_a_template_is_bound_as_a_local_value() {
        for (name, bind) in BINDS {
            let (border, context) = element(TestServiceProvider::new().sp());
            bind(&context, border.upcast_ref::<FerroObject>(), Border::background_property(), "brush");
            assert_eq!(background_color(&border), Some(Colors::BLUE), "{name}");
            // A local value replaces the binding.
            border.set_value(Border::background_property(), Some(SolidColorBrush::with_color(Colors::RED).into()));
            border.clear_value(Border::background_property());
            assert_eq!(background_color(&border), None, "{name}");
        }
    }

    /// An element looks its resources up itself: its place is asked for once, however many it has.
    #[cfg(not(all(feature = "hot-reload", debug_assertions)))]
    #[test]
    fn the_resources_of_the_elements_of_a_template_ask_the_services_of_the_place_once() {
        struct Asked(std::cell::Cell<usize>);
        impl crate::xaml_il::runtime::IStaticServiceProvider for Asked {
            fn get_static_service(&self, _: std::any::TypeId) -> Option<Rc<dyn std::any::Any>> {
                self.0.set(self.0.get() + 1);
                None
            }
        }
        let (border, context) = element(TestServiceProvider::new().in_control_template().sp());
        let asked = Rc::new(Asked(Default::default()));
        let _scope = context.push_static_provider(asked.clone());
        let bind = |target: &Ref<Border>| {
            direct(&context, target.upcast_ref::<FerroObject>(), Border::background_property(), "brush");
            direct(&context, target.upcast_ref::<FerroObject>(), Border::border_brush_property(), "brush");
        };
        bind(&border);
        let once = asked.0.get();
        assert!(once <= 1, "{once}");
        let child = Border::new();
        context.push_parent(to_value(child.clone()));
        bind(&child);
        context.pop_parent();
        assert_eq!(asked.0.get(), once);
        assert_eq!(background_color(&border), Some(Colors::BLUE));
    }

    #[test]
    fn a_dynamic_resource_of_an_object_that_is_no_element_finds_resources_from_its_nearest_parent() {
        for (name, bind) in BINDS {
            let host = Border::new();
            host.resources().add("accent", Some(boxed(Colors::BLUE)));
            let context = create_context(Some(TestServiceProvider::new().sp()), None, NAMESPACES);
            context.push_parent(to_value(host.clone()));
            let brush = SolidColorBrush::new();
            context.push_parent(to_value(brush.clone()));
            bind(&context, brush.upcast_ref::<FerroObject>(), SolidColorBrush::color_property(), "accent");
            context.pop_parent();
            assert_eq!(brush.color(), Colors::BLUE, "{name}");
            host.resources().set("accent", Some(boxed(Colors::RED)));
            assert_eq!(brush.color(), Colors::RED, "{name}");
        }
    }

    #[test]
    fn a_dynamic_resource_in_a_theme_dictionary_is_of_the_variant_of_the_dictionary() {
        for (name, bind) in BINDS {
            let themed = ResourceDictionary::new();
            let dark = ResourceDictionary::new();
            dark.add("accent", Some(boxed(Colors::BLUE)));
            // The key of a theme dictionary, as the markup that declares it sets it.
            dark.set_key(Some(ThemeVariant::dark()));
            let light = ResourceDictionary::new();
            light.add("accent", Some(boxed(Colors::RED)));
            themed.add_theme_dictionary(ThemeVariant::dark(), dark.clone());
            themed.add_theme_dictionary(ThemeVariant::light(), light);

            let host = Border::new();
            host.resources().add_merged_dictionary(themed);
            host.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::light()));

            // The brush is declared in the dark dictionary: the dictionary is its nearest parent,
            // and its variant is the one the resource is looked up in, whatever the host has.
            let context = create_context(Some(TestServiceProvider::new().sp()), None, NAMESPACES);
            context.push_parent(to_value(dark.clone()));
            let brush = SolidColorBrush::new();
            context.push_parent(to_value(brush.clone()));
            bind(&context, brush.upcast_ref::<FerroObject>(), SolidColorBrush::color_property(), "accent");
            context.pop_parent();
            assert_eq!(brush.color(), Colors::BLUE, "{name}");
        }
    }

    /// A brush bound to the resource `key` as an object of the place: pushed, bound, popped, as
    /// the value of a setter or a property element is.
    fn bound_brush(context: &Rc<XamlIlContext>, bind: Bind, key: &str) -> Ref<SolidColorBrush> {
        let brush = SolidColorBrush::new();
        context.push_parent(to_value(brush.clone()));
        bind(context, brush.upcast_ref::<FerroObject>(), SolidColorBrush::color_property(), key);
        context.pop_parent();
        brush
    }

    fn host(color: Color) -> Ref<Border> {
        let host = Border::new();
        host.resources().add("accent", Some(boxed(color)));
        host
    }

    #[test]
    fn the_objects_of_one_parent_share_its_place_and_a_parent_pushed_between_them_is_their_anchor() {
        for (name, bind) in BINDS {
            let outer = host(Colors::BLUE);
            let context = create_context(Some(TestServiceProvider::new().sp()), None, NAMESPACES);
            context.push_parent(to_value(outer.clone()));
            let first = bound_brush(&context, bind, "accent");
            let second = bound_brush(&context, bind, "accent");
            // A parent pushed between two resources is the anchor of the ones under it.
            let inner = host(Colors::RED);
            context.push_parent(to_value(inner.clone()));
            let third = bound_brush(&context, bind, "accent");
            context.pop_parent();
            // And no longer once it is popped.
            let fourth = bound_brush(&context, bind, "accent");
            for (brush, color) in [(&first, Colors::BLUE), (&second, Colors::BLUE), (&third, Colors::RED), (&fourth, Colors::BLUE)] {
                assert_eq!(brush.color(), color, "{name}");
            }
            // Each follows the resources of its own anchor.
            outer.resources().set("accent", Some(boxed(Colors::GREEN)));
            inner.resources().set("accent", Some(boxed(Colors::YELLOW)));
            for (brush, color) in [(&first, Colors::GREEN), (&second, Colors::GREEN), (&third, Colors::YELLOW), (&fourth, Colors::GREEN)] {
                assert_eq!(brush.color(), color, "{name}");
            }
        }
    }

    #[test]
    fn a_resource_of_a_parent_dictionary_is_found_and_follows_the_theme_variant() {
        for (name, bind) in BINDS {
            // The resource is in a theme dictionary of the element above the anchor.
            let themed = ResourceDictionary::new();
            let dark = ResourceDictionary::new();
            dark.add("accent", Some(boxed(Colors::BLUE)));
            let light = ResourceDictionary::new();
            light.add("accent", Some(boxed(Colors::RED)));
            themed.add_theme_dictionary(ThemeVariant::dark(), dark);
            themed.add_theme_dictionary(ThemeVariant::light(), light);
            let outer = Border::new();
            outer.resources().add_merged_dictionary(themed);
            outer.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::light()));
            let anchor = Border::new();
            outer.set_child(Some(anchor.clone().upcast()));

            let context = create_context(Some(TestServiceProvider::new().sp()), None, NAMESPACES);
            context.push_parent(to_value(anchor.clone()));
            let brushes = [bound_brush(&context, bind, "accent"), bound_brush(&context, bind, "accent")];
            for brush in &brushes {
                assert_eq!(brush.color(), Colors::RED, "{name}");
            }
            outer.set_value(ThemeVariant::requested_theme_variant_property(), Some(ThemeVariant::dark()));
            for brush in &brushes {
                assert_eq!(brush.color(), Colors::BLUE, "{name}");
            }
        }
    }

    #[test]
    fn theme_dictionaries_pushed_one_after_another_give_their_own_variant() {
        for (name, bind) in BINDS {
            let themed = ResourceDictionary::new();
            let dark = ResourceDictionary::new();
            dark.add("accent", Some(boxed(Colors::BLUE)));
            dark.set_key(Some(ThemeVariant::dark()));
            let light = ResourceDictionary::new();
            light.add("accent", Some(boxed(Colors::RED)));
            light.set_key(Some(ThemeVariant::light()));
            themed.add_theme_dictionary(ThemeVariant::dark(), dark.clone());
            themed.add_theme_dictionary(ThemeVariant::light(), light.clone());
            let host = Border::new();
            host.resources().add_merged_dictionary(themed);

            let context = create_context(Some(TestServiceProvider::new().sp()), None, NAMESPACES);
            context.push_parent(to_value(dark.clone()));
            let in_dark = bound_brush(&context, bind, "accent");
            context.pop_parent();
            context.push_parent(to_value(light.clone()));
            let in_light = bound_brush(&context, bind, "accent");
            context.pop_parent();
            assert_eq!(in_dark.color(), Colors::BLUE, "{name}");
            assert_eq!(in_light.color(), Colors::RED, "{name}");
        }
    }

    #[test]
    fn a_nested_context_takes_the_parents_of_the_context_above_it_as_they_are_now() {
        for (name, bind) in BINDS {
            let outer_host = host(Colors::BLUE);
            let outer = create_context(Some(TestServiceProvider::new().sp()), None, NAMESPACES);
            outer.push_parent(to_value(outer_host.clone()));
            // A template built inside: its own stack is empty, the anchor is above it.
            let inner = create_context(Some(outer.clone() as Rc<dyn IServiceProvider>), None, NAMESPACES);
            let first = bound_brush(&inner, bind, "accent");
            // The context above changes between two resources of the one inside.
            let other_host = host(Colors::RED);
            outer.push_parent(to_value(other_host.clone()));
            let second = bound_brush(&inner, bind, "accent");
            outer.pop_parent();
            let third = bound_brush(&inner, bind, "accent");
            assert_eq!(first.color(), Colors::BLUE, "{name}");
            assert_eq!(second.color(), Colors::RED, "{name}");
            assert_eq!(third.color(), Colors::BLUE, "{name}");
        }
    }

    #[test]
    fn the_objects_of_one_parent_in_a_template_share_the_template_priority() {
        for (name, bind) in BINDS {
            let (border, context) = element(TestServiceProvider::new().in_control_template().sp());
            border.resources().add("tint", Some(boxed(Colors::BLUE)));
            let brushes = [bound_brush(&context, bind, "tint"), bound_brush(&context, bind, "tint")];
            for brush in &brushes {
                assert_eq!(brush.color(), Colors::BLUE, "{name}");
                // A local value is above a binding of a template, and does not replace it.
                brush.set_value(SolidColorBrush::color_property(), Colors::RED);
                assert_eq!(brush.color(), Colors::RED, "{name}");
                brush.clear_value(SolidColorBrush::color_property());
                assert_eq!(brush.color(), Colors::BLUE, "{name}");
            }
        }
    }

    #[test]
    fn a_template_binding_is_bound_as_the_statements_of_generated_code_bind_it() {
        fn direct(target: &Ref<FerroObject>, property: &'static FerroProperty, source: &'static FerroProperty) {
            bind_template_binding(target, property, source, 5, 11).expect("the binding is bound");
        }
        fn statements(target: &Ref<FerroObject>, property: &'static FerroProperty, source: &'static FerroProperty) {
            let binding = TemplateBinding::__markup_new_1(source);
            let provided = TemplateBinding::__markup_ProvideValue_0(&binding);
            bind(target, property, provided, 5, 11).expect("the binding is bound");
        }
        let binds: [(&str, fn(&Ref<FerroObject>, &'static FerroProperty, &'static FerroProperty)); 2] =
            [("direct", direct), ("statements", statements)];
        for (name, bind) in binds {
            let button = Button::new();
            button.set_value(TemplatedControl::background_property(), Some(SolidColorBrush::with_color(Colors::BLUE).into()));
            let border = Border::new();
            bind(border.upcast_ref::<FerroObject>(), Border::background_property(), TemplatedControl::background_property());
            assert_eq!(background_color(&border), None, "{name}");
            border.set_templated_parent(Some(button.upcast_ref::<FerroObject>().clone()));
            assert_eq!(background_color(&border), Some(Colors::BLUE), "{name}");
            button.set_value(TemplatedControl::background_property(), Some(SolidColorBrush::with_color(Colors::RED).into()));
            assert_eq!(background_color(&border), Some(Colors::RED), "{name}");
        }
    }

    #[test]
    fn the_direct_parents_are_the_objects_of_the_stack_and_a_list_handed_out_does_not_change() {
        let context = create_context(None, None, NAMESPACES);
        let eager: Rc<dyn IFerroXamlIlEagerParentStackProvider> = context.clone();
        assert!(eager.direct_parents_stack().is_empty());
        context.push_parent(to_value(1i32));
        // A null parent is on the stack and not among the objects.
        context.push_parent(None);
        context.push_parent(to_value(2i32));
        let held = eager.direct_parents_stack();
        assert_eq!(values(&held), [1, 2]);
        // The list is the one the context keeps, not a copy, until the stack changes.
        assert!(Rc::ptr_eq(&held, &eager.direct_parents_stack()));
        context.push_parent(to_value(3i32));
        assert_eq!(values(&held), [1, 2]);
        assert_eq!(values(&eager.direct_parents_stack()), [1, 2, 3]);
        context.pop_parent();
        context.pop_parent();
        assert_eq!(values(&eager.direct_parents_stack()), [1]);
        // Popping the null parent takes no object away.
        context.pop_parent();
        assert_eq!(values(&eager.direct_parents_stack()), [1]);
        assert_eq!(context.parents_stack().len(), 1);
        context.pop_parent();
        assert!(eager.direct_parents_stack().is_empty());
        assert_eq!(values(&held), [1, 2]);
    }
}

mod conditional_indexer_regression {
    // Pure SDK reproducer: declared read-only metadata, runtime-conditional notifications.
    use ferroui_base::{
        data::{
            core::ValueType,
            model::{BindableList, IBindableList, INotifyCollectionChanged, ModelTypes},
            CompiledBinding, CompiledBindingPathBuilder,
        },
        metadata::{MarkupType, MarkupTyped},
        BoxedValue,
    };
    use ferroui_controls::{Border, Control};
    use std::rc::Rc;
    struct ConditionalList {
        items: Rc<BindableList<i32>>,
        notifying: bool,
    }
    impl PartialEq for ConditionalList {
        fn eq(&self, o: &Self) -> bool {
            std::ptr::eq(self, o)
        }
    }
    impl IBindableList for ConditionalList {
        fn count(&self) -> usize {
            self.items.items().count()
        }
        fn item_type(&self) -> ValueType {
            ValueType::of::<i32>()
        }
        fn get_item(&self, index: usize) -> Option<BoxedValue> {
            self.items.get_item(index)
        }
        fn set_item(&self, _: usize, _: &BoxedValue) -> bool {
            false
        }
        fn as_notify_collection_changed(&self) -> Option<&dyn INotifyCollectionChanged> {
            self.notifying
                .then_some(self.items.as_ref() as &dyn INotifyCollectionChanged)
        }
    }
    ferroui_base::ferro_markup_type!(class ConditionalList{this:Rc<ConditionalList>,handles:[ConditionalList,Rc<ConditionalList>],indexers:[(i32)->i32{get:|v:&Rc<ConditionalList>,i|*v.items.get_item(usize::try_from(i).unwrap()).unwrap().downcast_ref::<i32>().unwrap()}]});
    #[test]
    fn compiled_indexer_uses_runtime_notifications_even_when_declared_type_does_not() {
        ferroui_controls::register_types();
        MarkupType::register(ConditionalList::MARKUP);
        ModelTypes::register::<ConditionalList>(|b| b.list());
        for notifying in [true, false] {
            let source = Rc::new(ConditionalList {
                items: BindableList::new([1]),
                notifying,
            });
            let builder = CompiledBindingPathBuilder::new();
            let path = crate::xaml_il::runtime::compiled::path_indexer(
                &builder,
                ConditionalList::MARKUP,
                0,
                false,
            )
            .build();
            let binding = CompiledBinding::new(path).with_source(Some(source.clone()));
            let target = Border::new();
            let expression = target.bind_binding(Control::tag_property(), &binding);
            assert_eq!(target.tag().unwrap().downcast_ref::<i32>(), Some(&1));
            source.items.items().set(0, 2);
            assert_eq!(
                target.tag().unwrap().downcast_ref::<i32>(),
                Some(if notifying { &2 } else { &1 })
            );
            expression.dispose();
            assert!(!source.items.collection_changed().has_handlers());
        }
    }
}

// --- `{StaticResource}` in a template ---------------------------------------------------------
//
// `static_resource_value` asks the parents of the place itself. It is compared here with the statements that ask the
// services of the place, written out as the emitter wrote them, at every kind of place.

mod static_resources {
    use std::any::{Any, TypeId};
    use std::cell::RefCell;
    use std::rc::Rc;

    use ferroui_base::controls::ResourceDictionary;
    use ferroui_base::data::core::ValueType;
    use ferroui_base::media::{Color, Colors, IBrush, SolidColorBrush};
    use ferroui_base::metadata::{IServiceProvider, MarkupValue};
    use ferroui_base::styling::{Setter, ThemeVariant};
    use ferroui_base::{FerroProperty, Ref, UnsetValueType};
    use ferroui_controls::{Border, ThemeVariantScope};

    use super::super::compiled::{
        create_context, deferred_content, deferred_context, invoked, property_value, provide_value_invoked, service_provider,
        static_resource_value, string_object, to_value, DocumentInfo,
    };
    use super::super::xaml_il_runtime_helpers::DeferredParentServiceProvider;
    use super::super::DeferredContentBuilder;
    use super::NAMESPACES;
    use crate::markup_extensions::StaticResourceExtension;
    use crate::test_support::boxed;
    use crate::xaml_il::runtime::{IFerroXamlIlParentStackProvider, XamlIlContext};
    use crate::XamlLoadError;

    type Look = fn(&Rc<XamlIlContext>, &'static FerroProperty, &str) -> Result<MarkupValue, XamlLoadError>;

    fn direct(context: &Rc<XamlIlContext>, property: &'static FerroProperty, key: &str) -> Result<MarkupValue, XamlLoadError> {
        static_resource_value(context, property, key, 5, 7)
    }

    /// The extension with the context as its service provider.
    fn statements(context: &Rc<XamlIlContext>, property: &'static FerroProperty, key: &str) -> Result<MarkupValue, XamlLoadError> {
        let extension = StaticResourceExtension::__markup_new_1(string_object(key));
        let provide = StaticResourceExtension::__markup_ProvideValue_0;
        provide_value_invoked(context, property_value(property), &extension, provide, 5, 7).map(to_value)
    }

    /// The services of a context, for who is not told that they are those of one.
    struct Services(Rc<XamlIlContext>);

    impl IServiceProvider for Services {
        fn get_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
            self.0.get_service(service_type)
        }
    }

    /// The parents of a context, without its other services.
    struct Parents(Rc<XamlIlContext>);

    impl IServiceProvider for Parents {
        fn get_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
            let is_asked = service_type == TypeId::of::<Rc<dyn IFerroXamlIlParentStackProvider>>();
            is_asked.then(|| self.0.get_service(service_type)).flatten()
        }
    }

    /// The extension with a service provider it does not know, so that it asks for each service.
    fn services(context: &Rc<XamlIlContext>, property: &'static FerroProperty, key: &str) -> Result<MarkupValue, XamlLoadError> {
        context.set_target_property(property_value(property));
        let provider: Rc<dyn IServiceProvider> = Rc::new(Services(context.clone()));
        let provided = invoked(StaticResourceExtension::__markup_new_1(string_object(key)).provide_value(&provider), 5, 7);
        context.set_target_property(None);
        provided.map(to_value)
    }

    static DOCUMENT: DocumentInfo = DocumentInfo { base_uri: None, namespaces: NAMESPACES };

    /// What was found, or the text of the error.
    fn said(found: Result<MarkupValue, XamlLoadError>) -> String {
        let value = match found {
            Err(error) => return error.message().to_string(),
            Ok(None) => return "nothing".into(),
            Ok(Some(value)) => value,
        };
        if value.is::<UnsetValueType>() {
            return "unset".into();
        }
        match (value.downcast_ref::<Color>(), value.downcast_ref::<Rc<dyn IBrush>>()) {
            (Some(color), _) => format!("the color {color}"),
            (_, Some(brush)) => format!("a brush of {}", brush.as_solid_color_brush().expect("a solid color brush").color()),
            _ => format!("a {}", (*value).type_name()),
        }
    }

    /// A dictionary with the resources of a theme.
    fn theme() -> Ref<ResourceDictionary> {
        let theme = ResourceDictionary::new();
        theme.add("accent", Some(boxed(Colors::BLUE)));
        for (variant, color) in [(ThemeVariant::light(), Colors::WHITE), (ThemeVariant::dark(), Colors::BLACK)] {
            let of_variant = ResourceDictionary::new();
            of_variant.add("themed", Some(boxed(color)));
            theme.add_theme_dictionary(variant, of_variant);
        }
        theme
    }

    /// Runs `place` in the context of content that is declared in `declared` in a document with the root `root`.
    fn in_template(
        root: &Ref<ResourceDictionary>,
        declared: &Ref<ResourceDictionary>,
        place: impl Fn(&Rc<XamlIlContext>) -> String + 'static,
    ) -> String {
        let context = create_context(None, None, NAMESPACES);
        context.push_parent(to_value(root.clone()));
        context.push_parent(to_value(declared.clone()));
        let said: Rc<RefCell<String>> = Rc::default();
        let written = said.clone();
        let builder = DeferredContentBuilder::try_new(move |services| {
            *written.borrow_mut() = place(&deferred_context(services, &DOCUMENT));
            Ok(None)
        });
        let content = deferred_content(ValueType::object(), &context, builder, 1, 1).expect("the content is declared");
        content.try_build_with(None).expect("the content is built");
        said.take()
    }

    #[test]
    fn a_static_resource_of_a_template_is_the_one_its_services_find() {
        let background = Border::background_property().as_property();
        let radius = Border::corner_radius_property().as_property();
        type Place = fn(&Rc<XamlIlContext>, Look, &'static FerroProperty, &'static FerroProperty) -> String;
        let places: [(&str, &str, Place); 11] = [
            ("the resource of the theme", "a brush of", |context, look, background, _| {
                context.push_element(Border::new().upcast());
                said(look(context, background, "accent"))
            }),
            ("for a property that is no brush", "the color", |context, look, _, radius| {
                context.push_element(Border::new().upcast());
                said(look(context, radius, "accent"))
            }),
            ("an element around it is nearer", "a brush of", |context, look, background, _| {
                let around = Border::new();
                around.resources().add("accent", Some(boxed(Colors::RED)));
                context.push_element(around.upcast());
                context.push_element(Border::new().upcast());
                said(look(context, background, "accent"))
            }),
            ("of the variant of the element", "a brush of", |context, look, background, _| {
                let scope = ThemeVariantScope::new();
                scope.set_requested_theme_variant(Some(ThemeVariant::dark()));
                context.push_element(scope.upcast());
                said(look(context, background, "themed"))
            }),
            ("of the variant of the dictionary, for the property of the setter", "a brush of", |context, look, _, radius| {
                let setter = Setter::new(Border::background_property(), None);
                context.push_parent(to_value(setter));
                said(look(context, radius, "themed"))
            }),
            ("without a parent", "a brush of", |context, look, background, _| said(look(context, background, "themed"))),
            ("missing, for an object that is no control", "Static resource 'missing' not found.", |context, look, background, _| {
                context.push_element(SolidColorBrush::new().upcast());
                said(look(context, background, "missing"))
            }),
            ("missing, for a control that is made", "found later", |context, look, background, _| {
                let border = Border::new();
                border.begin_init();
                context.push_element(border.clone().upcast());
                assert_eq!(said(look(context, background, "late")), "unset");
                border.resources().add("late", Some(boxed(Colors::RED)));
                border.end_init();
                // An element is initialized when it is rooted; the test stands in for that.
                border.initialize_if_needed();
                let found = border.background().and_then(|brush| brush.as_solid_color_brush().map(|brush| brush.color()));
                (if found == Some(Colors::RED) { "found later" } else { "lost" }).to_string()
            }),
            ("in a context in the context of a template", "a brush of", |context, look, background, _| {
                let around = Border::new();
                around.resources().add("accent", Some(boxed(Colors::RED)));
                context.push_element(around.upcast());
                let inner = create_context(Some(service_provider(context)), None, NAMESPACES);
                inner.push_element(Border::new().upcast());
                said(look(&inner, background, "accent"))
            }),
            ("in a document that another service provider loads", "a brush of", |context, look, background, _| {
                let around = Border::new();
                around.resources().add("themed", Some(boxed(Colors::RED)));
                context.push_element(around.upcast());
                let inner = create_context(Some(Rc::new(Services(context.clone()))), None, NAMESPACES);
                inner.push_parent(to_value(ResourceDictionary::new()));
                inner.push_element(SolidColorBrush::new().upcast());
                format!("{}, {}", said(look(&inner, background, "accent")), said(look(&inner, background, "themed")))
            }),
            ("where an inner service provider has the parents", "a brush of", |context, look, background, _| {
                let around = Border::new();
                around.resources().add("accent", Some(boxed(Colors::RED)));
                let other = create_context(None, None, NAMESPACES);
                other.push_element(around.upcast());
                context.push_element(Border::new().upcast());
                context.set_inner_service_provider(Some(Rc::new(Parents(other))));
                said(look(context, background, "accent"))
            }),
        ];
        for (name, begins, place) in places {
            let answers = [direct as Look, statements as Look, services as Look].map(|look| {
                let (root, dark) = (theme(), ResourceDictionary::new());
                dark.set_key(Some(ThemeVariant::dark()));
                in_template(&root, &dark, move |context| place(context, look, background, radius))
            });
            assert!(answers[0].contains(begins), "{name}: {}", answers[0]);
            assert_eq!((&answers[0], &answers[1]), (&answers[2], &answers[2]), "{name}");
        }
    }

    /// An element can get a dictionary after it was pushed, and after a place below it asked for a resource: an entry of the stack
    /// keeps what the object is, not whether it has resources.
    #[test]
    fn a_static_resource_is_found_in_an_element_that_gets_its_dictionary_late() {
        for look in [direct as Look, statements as Look, services as Look] {
            let found = in_template(&theme(), &ResourceDictionary::new(), move |context| {
                let background = Border::background_property().as_property();
                let outer = Border::new();
                context.push_element(outer.clone().upcast());
                context.push_element(Border::new().upcast());
                let before = said(look(context, background, "accent"));
                outer.resources().add("accent", Some(boxed(Colors::RED)));
                format!("{before}, then {}", said(look(context, background, "accent")))
            });
            assert_eq!(found, format!("a brush of {}, then a brush of {}", Colors::BLUE, Colors::RED));
        }
    }

    /// A context and the content that is built answer for themselves: with themselves, and with no handle in a box of its own.
    /// Who forwards the question to one is not taken for it.
    #[test]
    fn a_context_and_the_content_that_is_built_give_themselves() {
        struct Forwards(Rc<dyn IServiceProvider>);

        impl IServiceProvider for Forwards {
            fn get_service(&self, service_type: TypeId) -> Option<Rc<dyn Any>> {
                self.0.get_service(service_type)
            }
        }

        fn gives_itself<T: 'static>(provider: &Rc<dyn IServiceProvider>, of: fn(&Rc<dyn IServiceProvider>) -> Option<Rc<T>>) {
            let forwards: Rc<dyn IServiceProvider> = Rc::new(Forwards(provider.clone()));
            for asked in [provider, &forwards] {
                let answer = asked.get_service(TypeId::of::<T>()).expect("an answer");
                assert!(answer.is::<T>() && std::ptr::addr_eq(Rc::as_ptr(&answer), Rc::as_ptr(provider)));
            }
            assert!(of(provider).is_some_and(|found| std::ptr::addr_eq(Rc::as_ptr(&found), Rc::as_ptr(provider))));
            assert!(of(&forwards).is_none());
        }

        let context = create_context(None, None, NAMESPACES);
        gives_itself(&service_provider(&context), XamlIlContext::of);
        let builder = DeferredContentBuilder::try_new(|services| {
            gives_itself(services, DeferredParentServiceProvider::of);
            Ok(None)
        });
        let content = deferred_content(ValueType::object(), &context, builder, 1, 1).expect("the content is declared");
        content.try_build_with(None).expect("the content is built");
    }

    /// An element of a template is put into a box for who asks the services of the place for its parents. The look-up does not.
    #[cfg(not(all(feature = "hot-reload", debug_assertions)))]
    #[test]
    fn a_static_resource_of_a_template_puts_no_parent_into_a_box() {
        let boxes = |look: Look| {
            in_template(&theme(), &ResourceDictionary::new(), move |context| {
                let background = Border::background_property().as_property();
                for _ in 0..3 {
                    context.push_element(Border::new().upcast());
                    assert!(said(look(context, background, "accent")).starts_with("a brush of"));
                }
                context.parents_in_boxes().to_string()
            })
        };
        assert_eq!([direct as Look, statements as Look, services as Look].map(boxes), ["0", "0", "3"]);
    }

    /// The same in a document that another service provider loads, as an application loads its themes and windows: only the
    /// parents of that provider are asked for.
    #[cfg(not(all(feature = "hot-reload", debug_assertions)))]
    #[test]
    fn a_static_resource_of_a_document_puts_no_parent_into_a_box() {
        let boxes = |look: Look| {
            in_template(&theme(), &ResourceDictionary::new(), move |outer| {
                outer.push_element(Border::new().upcast());
                let context = create_context(Some(Rc::new(Services(outer.clone()))), None, NAMESPACES);
                let background = Border::background_property().as_property();
                for _ in 0..3 {
                    context.push_element(Border::new().upcast());
                    assert!(said(look(&context, background, "accent")).starts_with("a brush of"));
                }
                format!("{} {}", context.parents_in_boxes(), outer.parents_in_boxes())
            })
        };
        assert_eq!([direct as Look, statements as Look, services as Look].map(boxes), ["0 1", "0 1", "3 1"]);
    }
}

/// Deferred content captures the parents it is declared under from the context itself. What it sees of them is compared with
/// content that asked the services of the same place.
mod captures {
    use std::cell::RefCell;
    use std::rc::Rc;

    use ferroui_base::controls::ResourceDictionary;
    use ferroui_base::data::core::{ValueType, ValueTypes};
    use ferroui_base::media::SolidColorBrush;
    use ferroui_base::styling::{Setter, Styles};
    use ferroui_base::BoxedValue;
    use ferroui_controls::Border;

    use super::super::compiled::{create_context, deferred_content, deferred_context, service_provider, to_value, DocumentInfo};
    use super::super::{DeferredContent, DeferredContentBuilder, IFerroXamlIlParentStackProvider, XamlIlRuntimeHelpers};
    use super::NAMESPACES;
    use crate::xaml_il::runtime::XamlIlContext;

    static DOCUMENT: DocumentInfo = DocumentInfo { base_uri: None, namespaces: NAMESPACES };

    type Declare = fn(&Rc<XamlIlContext>, DeferredContentBuilder) -> Rc<DeferredContent>;

    fn direct(context: &Rc<XamlIlContext>, builder: DeferredContentBuilder) -> Rc<DeferredContent> {
        deferred_content(ValueType::object(), context, builder, 1, 1).expect("the content is declared")
    }

    fn by_services(context: &Rc<XamlIlContext>, builder: DeferredContentBuilder) -> Rc<DeferredContent> {
        let provider = service_provider(context);
        XamlIlRuntimeHelpers::try_deferred_transformation_factory_for(ValueType::object(), builder, &provider).expect("declared")
    }

    /// The parents that content declared in `context` sees.
    fn seen(context: &Rc<XamlIlContext>, declare: Declare) -> Vec<BoxedValue> {
        let seen: Rc<RefCell<Vec<BoxedValue>>> = Rc::default();
        let write = seen.clone();
        let content = declare(context, DeferredContentBuilder::try_new(move |services| {
            let parents = services.get_service_of::<Rc<dyn IFerroXamlIlParentStackProvider>>().expect("the parents");
            *write.borrow_mut() = parents.parents();
            Ok(None)
        }));
        content.try_build_with(None).expect("the content is built");
        seen.take()
    }

    /// Both ways of declaring content in `context` see the same parents, in boxes of the same types. Gives their number.
    fn same_parents(context: &Rc<XamlIlContext>, place: &str) -> usize {
        let (found, expected) = (seen(context, direct), seen(context, by_services));
        let same = |(a, b): (&BoxedValue, &BoxedValue)| {
            ValueTypes::identity_equals(Some(a), Some(b)) && a.value_type_id() == b.value_type_id()
        };
        assert_eq!(found.len(), expected.len(), "{place}");
        assert!(found.iter().zip(&expected).all(same), "{place}");
        found.len()
    }

    #[test]
    fn deferred_content_captures_the_parents_its_services_name() {
        crate::register_types();
        let root = ResourceDictionary::new();
        let context = create_context(None, None, NAMESPACES);
        assert_eq!(same_parents(&context, "without a parent"), 0);
        context.push_parent(to_value(root.clone()));
        assert_eq!(same_parents(&context, "in a dictionary"), 1);
        let (styles, border, brush) = (Styles::new(), Border::new(), SolidColorBrush::new());
        context.push_element(styles.clone().upcast());
        context.push_element(border.clone().upcast());
        assert_eq!(same_parents(&context, "in an element"), 3);
        context.push_element(brush.clone().upcast());
        context.push_parent(to_value(Setter::new(Border::background_property(), None)));
        assert_eq!(same_parents(&context, "in an object without resources"), 3);
        context.pop_parent();
        context.pop_parent();
        context.pop_parent();
        assert_eq!(same_parents(&context, "after the element"), 2);
        let other = Border::new();
        context.push_element(other.clone().upcast());
        assert_eq!(same_parents(&context, "in another element at the same place"), 3);

        // Content of content: the parents around the one that is built come first, the dead ones are gone.
        let counts: Rc<RefCell<Vec<usize>>> = Rc::default();
        let write = counts.clone();
        let content = direct(&context, DeferredContentBuilder::try_new(move |services| {
            let inner = deferred_context(services, &DOCUMENT);
            let before = same_parents(&inner, "in content");
            let element = Border::new();
            inner.push_element(element.clone().upcast());
            let below = same_parents(&inner, "in an element of content");
            inner.pop_parent();
            write.borrow_mut().extend([before, below]);
            Ok(None)
        }));
        content.try_build_with(None).expect("the content is built");
        context.pop_parent();
        drop(other);
        content.try_build_with(None).expect("the content is built without its nearest parent");
        assert_eq!(*counts.borrow(), [3, 4, 2, 3]);
    }

    /// Content in the elements of a template puts none of them into a box, and content declared under the same nodes shares
    /// what it captured, also when other objects were on the stack in between.
    #[cfg(not(all(feature = "hot-reload", debug_assertions)))]
    #[test]
    fn deferred_content_puts_no_parent_into_a_box() {
        crate::register_types();
        let boxes = |declare: Declare| {
            let context = create_context(None, None, NAMESPACES);
            let elements = [Border::new(), Border::new()];
            elements.iter().for_each(|element| context.push_element(element.clone().upcast()));
            let nothing = || DeferredContentBuilder::new(|_| None);
            let first = declare(&context, nothing());
            let (brush, setter) = (SolidColorBrush::new(), Setter::new(Border::background_property(), None));
            context.push_element(brush.upcast());
            context.pop_parent();
            context.push_parent(to_value(setter));
            let second = declare(&context, nothing());
            assert_eq!((first.captured_resource_node_count(), second.captured_resource_node_count()), (2, 2));
            assert!(first.shares_its_nodes_with(&second));
            context.parents_in_boxes()
        };
        // The setter is one that is given in a box.
        assert_eq!((boxes(direct), boxes(by_services)), (1, 3));
    }
}

/// A `{CompiledBinding}` that generated code describes in the binding itself, compared with the binding its extension provides.
mod described_bindings {
    use std::rc::Rc;

    use ferroui_base::controls::ResourceDictionary;
    use ferroui_base::data::{BindingMode, CompiledBinding, CompiledBindingPath};
    use ferroui_base::media::SolidColorBrush;
    use ferroui_base::styling::{ControlTheme, Styles};
    use ferroui_base::{FerroObject, Ref};
    use ferroui_controls::{Border, Button};

    use super::super::compiled::{create_context, deferred_context, provided_binding, service_provider, string_object, to_value, DocumentInfo};
    use super::super::{DeferredContentBuilder, XamlIlRuntimeHelpers};
    use super::NAMESPACES;
    use crate::markup_extensions::CompiledBindingExtension;
    use crate::xaml_il::runtime::XamlIlContext;

    static DOCUMENT: DocumentInfo = DocumentInfo { base_uri: None, namespaces: NAMESPACES };

    fn describe(binding: &CompiledBinding, path: &CompiledBindingPath) {
        binding.set_path(Some(path.clone()));
        binding.set_mode(BindingMode::TwoWay);
        binding.set_fallback_value(string_object("fallback"));
        binding.set_converter_parameter(string_object("parameter"));
        binding.set_string_format(Some("{0}!".into()));
        binding.set_delay(3);
    }

    /// The anchor of the binding, the same for both ways to make it.
    fn anchor(context: &Rc<XamlIlContext>) -> Option<Ref<FerroObject>> {
        let path = CompiledBindingPath::new();
        let (described, extension) = (CompiledBinding::empty(), CompiledBindingExtension::new());
        describe(&described, &path);
        describe(&extension, &path);
        let binding = provided_binding(context, &described);
        let expected = extension.provide_value(Some(&service_provider(context)));
        assert!(Rc::ptr_eq(&binding, &described), "nothing is copied");
        assert!(binding.path() == expected.path() && binding.mode() == expected.mode() && binding.delay() == expected.delay());
        assert!(binding.fallback_value() == expected.fallback_value() && binding.string_format() == expected.string_format());
        assert!(binding.converter_parameter() == expected.converter_parameter());
        assert!(binding.source() == expected.source() && binding.target_null_value() == expected.target_null_value());
        let anchors = [binding, expected].map(|binding| binding.default_anchor().and_then(|anchor| anchor.upgrade()));
        match anchors {
            [Some(anchor), Some(expected)] => assert!(anchor.ptr_eq(&expected)),
            [anchor, expected] => assert!(anchor.is_none() && expected.is_none()),
        }
        described.default_anchor().and_then(|anchor| anchor.upgrade())
    }

    #[test]
    fn a_described_binding_is_the_one_its_extension_provides() {
        crate::register_types();
        let is = |anchor: Option<Ref<FerroObject>>, expected: &Ref<FerroObject>| anchor.is_some_and(|anchor| anchor.ptr_eq(expected));
        let context = create_context(None, None, NAMESPACES);
        assert!(anchor(&context).is_none());
        context.push_parent(to_value(ResourceDictionary::new()));
        assert!(anchor(&context).is_none());

        // The outermost style is the anchor where there is no control, and it is one the services find.
        let styles = Styles::new();
        context.push_element(styles.clone().upcast());
        context.push_element(ControlTheme::new().upcast());
        assert!(is(anchor(&context), &styles.clone().upcast()));

        // The nearest control, whatever is declared in it.
        let (outer, inner) = (Border::new(), Button::new());
        context.push_element(outer.clone().upcast());
        context.push_parent(to_value(inner.clone()));
        context.push_element(SolidColorBrush::new().upcast());
        context.push_parent(to_value(CompiledBinding::empty()));
        assert!(is(anchor(&context), &inner.clone().upcast()));
        (0..3).for_each(|_| context.pop_parent());
        assert!(is(anchor(&context), &outer.clone().upcast()));

        // In a template: a control of the template, or else the one the template is declared in.
        let element: Ref<FerroObject> = outer.clone().upcast();
        let builder = DeferredContentBuilder::try_new(move |services| {
            let context = deferred_context(services, &DOCUMENT);
            assert!(anchor(&context).is_some_and(|anchor| anchor.ptr_eq(&element)));
            let own = Border::new();
            context.push_element(own.clone().upcast());
            assert!(anchor(&context).is_some_and(|anchor| anchor.ptr_eq(&own.upcast::<FerroObject>())));
            Ok(None)
        });
        let content = XamlIlRuntimeHelpers::deferred_content_in(ferroui_base::data::core::ValueType::object(), builder, &context);
        content.expect("the content is declared").try_build_with(None).expect("the content is built");
    }
}
