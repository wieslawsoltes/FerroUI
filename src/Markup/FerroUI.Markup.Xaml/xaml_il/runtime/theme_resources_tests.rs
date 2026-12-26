//! Tests of the row tables of theme resources ([`super`]). Not tests of upstream: each builder
//! is compared with the statements of generated code it replaces (the build functions and the
//! additions the emitter wrote before #568), written out here as the emitter wrote them.

use super::*;
use crate::xaml_il::runtime::compiled::{
    add_deferred_resource, cast, populate_context, property_value, provide_value_invoked, service_provider, static_resource_content,
    CONTEXTS, TEXTS,
};
use ferroui_base::controls::IResourceDictionary;
use ferroui_base::data::core::ValueTypes;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::BoxedValue;

const NAMESPACES: XmlNamespaceTable =
    &[("", &[("FerroUI.Controls", "FerroUI.Controls", &[]), ("FerroUI.Media", "FerroUI.Base", &[])]), ("x", &[])];

/// The namespaces of a declaration that imports another prefix than the document.
const SCOPED: XmlNamespaceTable = &[("", &[("FerroUI.Media", "FerroUI.Base", &[])]), ("local", &[("Tests.Views", "Tests", &[])])];

static DOCUMENT: DocumentInfo = DocumentInfo { base_uri: Some("ferres://tests/Theme.xaml"), namespaces: NAMESPACES };

const ACCENT: u32 = 0xFF33_6699;

static IDENTITY_BRUSHES: &[LiteralBrushRow] = &[
    LiteralBrushRow { key: "Identity", color: ACCENT, namespaces: None, line: 2, position: 8 },
];

#[test]
fn compiled_rows_capture_each_declaration_after_reentrant_registration_notifications() {
    use ferroui_controls::Border;
    use std::cell::Cell;
    static ROWS: &[ResourceAliasRow] = &[
        ResourceAliasRow { key: "Before", target: "Accent", namespaces: None, line: 1, position: 2, value_line: 1, value_position: 10 },
        ResourceAliasRow { key: "After", target: "Accent", namespaces: None, line: 2, position: 2, value_line: 2, value_position: 10 },
    ];
    crate::register_types();
    let host = Border::new();
    let dictionary = host.resources();
    dictionary.add("Accent", Some(Rc::new(Color::from_uint32(ACCENT))));
    let context = populate_context(None, &DOCUMENT, to_value(dictionary.clone()));
    context.push_parent(to_value(dictionary.clone()));
    let nearer = ResourceDictionary::new();
    nearer.add("Accent", Some(Rc::new(Color::from_uint32(0xFF00_0000))));
    let done = Rc::new(Cell::new(false));
    let notification_context = context.clone();
    let weak = dictionary.downgrade();
    let _subscription = host.resources_changed(move |_| {
        if !done.replace(true) {
            let dictionary = weak.upgrade().unwrap();
            // An observer can realize the just-inserted row immediately.
            assert_eq!(resource(&dictionary, "Before").downcast_ref::<Color>(), Some(&Color::from_uint32(ACCENT)));
            notification_context.push_parent(to_value(nearer.clone()));
        }
    });
    add_resource_aliases(&dictionary, &context, &DOCUMENT, ROWS).unwrap();
    assert_eq!(resource(&dictionary, "After").downcast_ref::<Color>(), Some(&Color::from_uint32(0xFF00_0000)));
}

#[test]
fn compiled_dynamic_brush_keeps_its_resource_subscription_after_realization() {
    use ferroui_controls::Border;
    static ROWS: &[DynamicBrushRow] = &[
        DynamicBrushRow { key: "Brush", color_key: "Accent", namespaces: None, line: 1, position: 2, value_line: 1, value_position: 10 },
    ];
    static PROGRAM: TypedResourceProgram<DynamicBrushRow> =
        TypedResourceProgram::new(&[1, 3, 1, 0, 2, 4, 0, 0, 16, 1], &["Brush", "Accent"], &[]);
    for typed in [false, true] {
        crate::register_types();
        let host = Border::new();
        let dictionary = host.resources();
        dictionary.add("Accent", Some(Rc::new(Color::from_uint32(ACCENT))));
        let context = populate_context(None, &DOCUMENT, to_value(host.clone()));
        context.push_parent(to_value(host.clone()));
        context.push_parent(to_value(dictionary.clone()));
        if typed {
            PROGRAM.add_dynamic_brushes(&dictionary, &context, &DOCUMENT).unwrap();
        } else {
            add_dynamic_brushes(&dictionary, &context, &DOCUMENT, ROWS).unwrap();
        }
        let value = resource(&dictionary, "Brush");
        assert_eq!(brush_color(&value), Color::from_uint32(ACCENT));
        drop(context);
        dictionary.set("Accent", Some(Rc::new(Color::from_uint32(0xFF00_0000))));
        assert_eq!(brush_color(&value), Color::from_uint32(0xFF00_0000));
        assert!(Rc::ptr_eq(&value, &resource(&dictionary, "Brush")));
    }
}

#[cfg(not(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions))))]
#[test]
fn compiled_rows_release_owned_plain_roots_per_resource_in_mixed_groups() {
    use ferroui_controls::Border;
    use std::cell::Cell;
    #[derive(PartialEq)]
    struct Root { id: u8, drops: Rc<Cell<usize>> }
    impl Drop for Root { fn drop(&mut self) { self.drops.set(self.drops.get()+1); } }
    static ROWS: &[LiteralBrushRow] = &[
        LiteralBrushRow { key: "Before", color: ACCENT, namespaces: None, line: 1, position: 2 },
        LiteralBrushRow { key: "Middle", color: 0xFF00_0000, namespaces: None, line: 2, position: 2 },
        LiteralBrushRow { key: "After", color: ACCENT, namespaces: None, line: 3, position: 2 },
    ];
    crate::register_types();
    let host = Border::new();
    let dictionary = host.resources();
    let drops = Rc::new(Cell::new(0));
    let first: BoxedValue = Rc::new(Root { id: 1, drops: drops.clone() });
    let second: BoxedValue = Rc::new(Root { id: 2, drops: drops.clone() });
    let weak = Rc::downgrade(&first);
    let context = populate_context(None, &DOCUMENT, Some(first.clone()));
    context.set_intermediate_root_object(None);
    context.push_parent(to_value(dictionary.clone()));
    let notification_context = context.clone();
    let dictionary_weak = dictionary.downgrade();
    let events = Cell::new(0);
    let _subscription = host.resources_changed(move |_| {
        let event = events.get();
        events.set(event + 1);
        match event {
            0 => notification_context.set_root_object(to_value(dictionary_weak.upgrade().unwrap())),
            1 => notification_context.set_root_object(Some(second.clone())),
            _ => {},
        }
    });
    add_literal_brushes(&dictionary, &context, &DOCUMENT, ROWS).unwrap();
    drop(first);
    assert!(weak.upgrade().is_some());
    assert_eq!(drops.get(), 0);
    assert_eq!(brush_color(&resource(&dictionary, "Before")), Color::from_uint32(ACCENT));
    assert!(weak.upgrade().is_none());
    assert_eq!(drops.get(), 1);
    assert!(deferred(&dictionary, "After"));
    // The compact descriptor's index must still refer to the middle static row.
    assert_eq!(brush_color(&resource(&dictionary, "Middle")), Color::from_uint32(0xFF00_0000));
}

#[cfg(not(any(feature = "source-overlays", all(feature = "hot-reload", debug_assertions))))]
#[test]
fn compiled_rows_under_unchanged_parents_share_one_capture_and_keep_their_indices() {
    #[derive(PartialEq)]
    struct Model;
    static ROWS: &[LiteralBrushRow] = &[
        LiteralBrushRow { key: "First", color: ACCENT, namespaces: None, line: 1, position: 2 },
        LiteralBrushRow { key: "Second", color: 0xFF00_0000, namespaces: None, line: 2, position: 2 },
        LiteralBrushRow { key: "Third", color: 0xFFFF_FFFF, namespaces: None, line: 3, position: 2 },
    ];
    crate::register_types();
    ValueTypes::register_reference::<Model>();
    let dictionary = ResourceDictionary::new();
    // A model root is captured weakly: its weak count shows the captures.
    let root: BoxedValue = Rc::new(Model);
    let context = populate_context(None, &DOCUMENT, Some(root.clone()));
    context.set_intermediate_root_object(None);
    context.push_parent(to_value(dictionary.clone()));
    let before = Rc::weak_count(&root);
    add_literal_brushes(&dictionary, &context, &DOCUMENT, ROWS).unwrap();
    // One capture for the three rows (#1519), and the one the context keeps for the next
    // declaration under the same parents.
    assert_eq!(Rc::weak_count(&root), before + 2);
    drop(context);
    assert_eq!(Rc::weak_count(&root), before + 1);

    assert_eq!(brush_color(&resource(&dictionary, "Second")), Color::from_uint32(0xFF00_0000));
    assert_eq!(brush_color(&resource(&dictionary, "Second")), Color::from_uint32(0xFF00_0000));
    // The rows on both sides of the realized one are still deferred and build their own row.
    assert!(deferred(&dictionary, "First") && deferred(&dictionary, "Third"));
    assert_eq!(Rc::weak_count(&root), before + 1);
    assert_eq!(brush_color(&resource(&dictionary, "Third")), Color::from_uint32(0xFFFF_FFFF));
    assert_eq!(brush_color(&resource(&dictionary, "First")), Color::from_uint32(ACCENT));
    // The group goes with its last deferred row, and the capture with it.
    assert_eq!(Rc::weak_count(&root), before);
}

#[test]
fn packed_rows_are_captured_again_when_a_notification_between_rows_changes_the_parent_stack() {
    use ferroui_controls::Border;
    use std::cell::Cell;
    // "Before", "Middle" and "After", each an alias of "Accent".
    static ROWS: PackedRows = PackedRows {
        strings: "BeforeAccentMiddleAfter",
        namespaces: &[],
        records: &[0, 6, 6, 6, 0, 1, 2, 1, 10, 12, 6, 6, 6, 0, 2, 2, 2, 10, 18, 5, 6, 6, 0, 3, 2, 3, 10],
    };
    crate::register_types();
    let host = Border::new();
    let dictionary = host.resources();
    dictionary.add("Accent", Some(Rc::new(Color::from_uint32(ACCENT))));
    let context = populate_context(None, &DOCUMENT, to_value(dictionary.clone()));
    context.push_parent(to_value(dictionary.clone()));
    let nearer = ResourceDictionary::new();
    nearer.add("Accent", Some(Rc::new(Color::from_uint32(0xFF00_0000))));
    let notification_context = context.clone();
    let events = Rc::new(Cell::new(0));
    let counted = events.clone();
    let _subscription = host.resources_changed(move |_| {
        let event = counted.get();
        counted.set(event + 1);
        match event {
            // After "Before": a nearer dictionary on the stack of the declaration.
            0 => notification_context.push_parent(to_value(nearer.clone())),
            // After "Middle": the stack as it was.
            1 => notification_context.pop_parent(),
            _ => {}
        }
    });
    add_packed_resource_aliases(&dictionary, &context, &DOCUMENT, &ROWS).unwrap();
    assert_eq!(events.get(), 3);
    assert!(deferred(&dictionary, "Before") && deferred(&dictionary, "Middle") && deferred(&dictionary, "After"));
    // Realized in the reverse order: each row has the capture of its own insertion.
    assert_eq!(resource(&dictionary, "After").downcast_ref::<Color>(), Some(&Color::from_uint32(ACCENT)));
    assert_eq!(resource(&dictionary, "Middle").downcast_ref::<Color>(), Some(&Color::from_uint32(0xFF00_0000)));
    assert_eq!(resource(&dictionary, "Before").downcast_ref::<Color>(), Some(&Color::from_uint32(ACCENT)));
}

#[test]
fn deferred_resources_of_one_context_are_captured_again_after_the_parent_stack_changes() {
    use crate::xaml_il::runtime::compiled::deferred_content;
    use crate::xaml_il::runtime::DeferredContentBuilder;
    let (_dictionary, context) = populated();
    let declare = |line| deferred_content(ValueType::object(), &context, DeferredContentBuilder::new(|_| None), line, 2).unwrap();
    let first = declare(1);
    let second = declare(2);
    let nearer = ResourceDictionary::new();
    context.push_parent(to_value(nearer.clone()));
    let third = declare(3);
    context.pop_parent();
    let fourth = declare(4);
    let nodes: Vec<usize> = [&first, &second, &third, &fourth].iter().map(|content| content.captured_resource_node_count()).collect();
    assert_eq!(nodes, [1, 1, 2, 1]);
}

#[test]
fn compiled_rows_are_lazy_shared_per_dictionary_and_do_not_keep_owners_alive() {
    static ROWS: &[LiteralBrushRow] = &[
        LiteralBrushRow { key: "Identity", color: ACCENT, namespaces: None, line: 2, position: 8 },
        LiteralBrushRow { key: "Unbuilt", color: ACCENT, namespaces: None, line: 3, position: 8 },
    ];
    let (first, first_context) = populated();
    let (second, second_context) = populated();
    add_literal_brushes(&first, &first_context, &DOCUMENT, ROWS).unwrap();
    add_literal_brushes(&second, &second_context, &DOCUMENT, ROWS).unwrap();
    assert!(deferred(&first, "Identity") && deferred(&second, "Identity"));
    let value = resource(&first, "Identity");
    assert!(Rc::ptr_eq(&value, &resource(&first, "Identity")));
    let other = resource(&second, "Identity");
    let brush = ValueTypes::as_object(&*value).unwrap().cast::<SolidColorBrush>().unwrap();
    let other_brush = ValueTypes::as_object(&*other).unwrap().cast::<SolidColorBrush>().unwrap();
    assert!(!brush.ptr_eq(&other_brush));
    brush.set_color(Color::from_uint32(0xFF00_0000));
    assert_eq!(other_brush.color(), Color::from_uint32(ACCENT));
    assert!(deferred(&first, "Unbuilt"));
    let weak = first.downgrade();
    drop(first_context);
    drop(first);
    assert!(weak.upgrade().is_none());
}

#[test]
fn compiled_failed_alias_retries_and_removal_replacement_clear_work_without_realization() {
    static ROWS: &[ResourceAliasRow] = &[
        ResourceAliasRow { key: "Retry", target: "Later", namespaces: None, line: 6, position: 2, value_line: 6, value_position: 20 },
    ];
    let (dictionary, context) = populated();
    add_resource_aliases(&dictionary, &context, &DOCUMENT, ROWS).unwrap();
    let failed = crate::xaml_error_scope::with_xaml_errors(|| {
        assert!(dictionary.try_get_value(&ResourceKey::from("Retry")).is_none());
        Ok(())
    });
    assert!(failed.is_err());
    assert!(deferred(&dictionary, "Retry"));
    let brush = SolidColorBrush::new();
    dictionary.add("Later", to_value(brush.clone()));
    assert!(ValueTypes::as_object(&*resource(&dictionary, "Retry")).unwrap().ptr_eq(&brush));
    add_literal_brushes(&dictionary, &context, &DOCUMENT, IDENTITY_BRUSHES).unwrap();
    assert!(dictionary.remove(&ResourceKey::from("Identity")));
    assert!(!dictionary.contains_key(&ResourceKey::from("Identity")));
    add_literal_brushes(&dictionary, &context, &DOCUMENT, IDENTITY_BRUSHES).unwrap();
    dictionary.set("Identity", to_value(brush.clone()));
    assert!(!deferred(&dictionary, "Identity"));
    dictionary.clear();
    assert_eq!(dictionary.count(), 0);
}

#[cfg(all(feature = "hot-reload", debug_assertions))]
#[test]
fn compiled_alias_hot_reload_rebases_to_preserved_dictionary_before_first_lookup() {
    use ferroui_base::controls::ResourceDictionaryOwnership;
    use crate::xaml_il::runtime::DeferredContentReloadScope;
    static ROWS: &[ResourceAliasRow] = &[
        ResourceAliasRow { key: "Alias", target: "ApplicationAccent", namespaces: None, line: 6, position: 2, value_line: 6, value_position: 20 },
    ];
    crate::register_types();
    let live = ResourceDictionary::new();
    let ownership = ResourceDictionaryOwnership::capture(&live);
    let brush = SolidColorBrush::new();
    live.add("ApplicationAccent", to_value(brush.clone()));
    let scope = DeferredContentReloadScope::new();
    let (candidate, context) = populated();
    add_resource_aliases(&candidate, &context, &DOCUMENT, ROWS).unwrap();
    let mut change = ownership.prepare(&candidate).unwrap();
    let mut rebase = scope.prepare_rebase(&[(to_value(candidate.clone()).unwrap(), to_value(live.clone()).unwrap())]);
    rebase.commit();
    change.commit().unwrap();
    drop(change);
    drop(rebase);
    drop(scope);
    let weak = candidate.downgrade();
    drop(context);
    drop(candidate);
    assert!(weak.upgrade().is_none());
    assert!(deferred(&live, "Alias"));
    let resolved = resource(&live, "Alias");
    assert!(ValueTypes::as_object(&*resolved).unwrap().ptr_eq(&brush));
    assert!(Rc::ptr_eq(&resolved, &resource(&live, "Alias")));
}

#[cfg(all(feature = "hot-reload", debug_assertions))]
#[test]
fn compiled_rows_reload_rollback_restores_realized_identity_and_detects_application_writes() {
    use ferroui_base::controls::ResourceDictionaryOwnership;
    let (live, context) = populated();
    add_literal_brushes(&live, &context, &DOCUMENT, IDENTITY_BRUSHES).unwrap();
    let ownership = ResourceDictionaryOwnership::capture(&live);
    let original = resource(&live, "Identity");
    let (candidate, candidate_context) = populated();
    add_literal_brushes(&candidate, &candidate_context, &DOCUMENT, IDENTITY_BRUSHES).unwrap();
    let mut change = ownership.prepare(&candidate).unwrap();
    change.commit().unwrap();
    assert!(!Rc::ptr_eq(&original, &resource(&live, "Identity")));
    change.rollback();
    assert!(Rc::ptr_eq(&original, &resource(&live, "Identity")));
    live.set("Identity", Some(original));
    assert!(ownership.prepare(&candidate).is_err());
}

/// A dictionary being populated, as generated code populates one: the context of the document
/// with the dictionary as its root and on its parent stack, and the resources the rows refer to.
fn populated() -> (Ref<ResourceDictionary>, Rc<XamlIlContext>) {
    crate::register_types();
    let dictionary = ResourceDictionary::new();
    let context = populate_context(None, &DOCUMENT, to_value(dictionary.clone()));
    context.push_parent(to_value(dictionary.clone()));
    dictionary.add("Accent", Some(Rc::new(Color::from_uint32(ACCENT)) as BoxedValue));
    dictionary.add("Text", Some(Rc::new(String::from("not a colour")) as BoxedValue));
    (dictionary, context)
}

/// The resource `key` of `dictionary`, built if it is deferred.
fn resource(dictionary: &Ref<ResourceDictionary>, key: &str) -> BoxedValue {
    dictionary.try_get_value(&ResourceKey::from(key)).flatten().unwrap_or_else(|| panic!("the resource {key}"))
}

fn deferred(dictionary: &Ref<ResourceDictionary>, key: &str) -> bool {
    dictionary.contains_deferred_key(&ResourceKey::from(key))
}

fn brush_color(value: &BoxedValue) -> Color {
    ValueTypes::as_object(&**value)
        .and_then(|object| object.cast::<SolidColorBrush>())
        .expect("a solid colour brush")
        .color()
}

fn at_position(error: &XamlLoadError, line: i32, position: i32) -> bool {
    error.message().ends_with(&format!("Line {line}, position {position}. (line {line} position {position})"))
}

// --- resource aliases ---------------------------------------------------------------------

static ALIASES: &[ResourceAliasRow] = &[
    ResourceAliasRow { key: "First", target: "Accent", namespaces: None, line: 3, position: 5, value_line: 3, value_position: 40 },
    ResourceAliasRow { key: "Second", target: "Text", namespaces: Some(SCOPED), line: 4, position: 5, value_line: 4, value_position: 40 },
];

#[test]
fn resource_aliases_are_deferred_and_build_the_resource_they_name() {
    let (dictionary, context) = populated();
    add_resource_aliases(&dictionary, &context, &DOCUMENT, ALIASES).expect("the aliases are added");
    assert_eq!(dictionary.count(), 4);
    assert!(deferred(&dictionary, "First") && deferred(&dictionary, "Second"));
    assert_eq!(resource(&dictionary, "First").downcast_ref::<Color>(), Some(&Color::from_uint32(ACCENT)));
    assert_eq!(resource(&dictionary, "Second").downcast_ref::<String>().map(String::as_str), Some("not a colour"));
    // Built on first lookup, then held as the value.
    assert!(!deferred(&dictionary, "First") && !deferred(&dictionary, "Second"));
}

#[test]
fn a_row_that_names_a_resource_is_built_without_a_context() {
    static ALIASES: &[ResourceAliasRow] =
        &[ResourceAliasRow { key: "Alias", target: "Accent", namespaces: None, line: 6, position: 5, value_line: 7, value_position: 9 }];
    static LITERALS: &[LiteralBrushRow] = &[LiteralBrushRow { key: "Literal", color: ACCENT, namespaces: None, line: 8, position: 5 }];
    static STATICS: &[StaticBrushRow] = &[StaticBrushRow {
        key: "Static", color_key: "Accent", namespaces: None, line: 9, position: 8, value_line: 9, value_position: 70,
    }];
    let (dictionary, context) = populated();
    // The variant of the dictionary around the declaration is the one the value is looked up for.
    let dark = ResourceDictionary::new();
    dark.add("Accent", Some(Rc::new(Color::from_uint32(0xFF00_0000)) as BoxedValue));
    dictionary.remove(&"Accent".into());
    dictionary.add_theme_dictionary(ThemeVariant::dark(), dark.clone());
    dictionary.add_theme_dictionary(ThemeVariant::light(), {
        let light = ResourceDictionary::new();
        light.add("Accent", Some(Rc::new(Color::from_uint32(ACCENT)) as BoxedValue));
        light
    });
    let declared = ResourceDictionary::new();
    declared.set_key(Some(ThemeVariant::dark()));
    context.push_parent(to_value(declared.clone()));
    add_resource_aliases(&declared, &context, &DOCUMENT, ALIASES).expect("the alias is added");
    add_literal_brushes(&declared, &context, &DOCUMENT, LITERALS).expect("the brush is added");
    add_static_brushes(&declared, &context, &DOCUMENT, STATICS).expect("the brush is added");
    let before = CONTEXTS.with(std::cell::Cell::get);
    assert_eq!(resource(&declared, "Alias").downcast_ref::<Color>(), Some(&Color::from_uint32(0xFF00_0000)));
    assert_eq!(brush_color(&resource(&declared, "Literal")), Color::from_uint32(ACCENT));
    assert_eq!(brush_color(&resource(&declared, "Static")), Color::from_uint32(0xFF00_0000));
    assert_eq!(CONTEXTS.with(std::cell::Cell::get), before);
}

#[test]
fn a_failed_alias_is_the_error_of_the_static_resource_at_the_value_position() {
    static MISSING: ResourceAliasRow =
        ResourceAliasRow { key: "Alias", target: "Missing", namespaces: None, line: 6, position: 5, value_line: 7, value_position: 9 };
    let (_dictionary, context) = populated();
    let provider = service_provider(&context);
    let error = build_resource_alias(&Place::Provider(&provider), &DOCUMENT, &MISSING).err().expect("the target is missing");
    // The statement of the build function the emitter wrote for the alias.
    let expected = static_resource_content(&provider, &DOCUMENT, "Missing", 7, 9).err().expect("the target is missing");
    assert_eq!(error.message(), expected.message());
    assert!(at_position(&error, 7, 9), "{}", error.message());
    // And the extension itself at the same place.
    let extension = StaticResourceExtension::__markup_new_1(string_object("Missing"));
    let provided = invoked(extension.provide_value(&provider), 7, 9).err().expect("the target is missing");
    assert_eq!(error.message(), provided.message());
    assert!(error.message().starts_with("Static resource 'Missing' not found."), "{}", error.message());
}

/// A resource that names one that names a missing one: the error is that of the missing one, at the row that names it, and all
/// of them are there as soon as it is.
#[test]
fn a_chain_of_aliases_that_ends_nowhere_says_what_is_missing() {
    static CHAIN: &[ResourceAliasRow] = &[
        ResourceAliasRow { key: "Outer", target: "Inner", namespaces: None, line: 6, position: 2, value_line: 6, value_position: 20 },
        ResourceAliasRow { key: "Inner", target: "Missing", namespaces: None, line: 7, position: 2, value_line: 7, value_position: 20 },
    ];
    let (dictionary, context) = populated();
    add_resource_aliases(&dictionary, &context, &DOCUMENT, CHAIN).expect("the aliases are added");
    let error = crate::xaml_error_scope::with_xaml_errors(|| {
        assert!(dictionary.try_get_value(&ResourceKey::from("Outer")).is_none());
        Ok(())
    })
    .expect_err("the chain ends nowhere");
    assert!(error.message().starts_with("Static resource 'Missing' not found."), "{}", error.message());
    assert!(at_position(&error, 7, 20), "{}", error.message());
    assert!(deferred(&dictionary, "Outer") && deferred(&dictionary, "Inner"));
    dictionary.add("Missing", Some(Rc::new(String::from("found")) as BoxedValue));
    let (outer, inner) = (resource(&dictionary, "Outer"), resource(&dictionary, "Inner"));
    assert!(Rc::ptr_eq(&outer, &inner) && Rc::ptr_eq(&outer, &resource(&dictionary, "Outer")));
}

/// Two resources that name each other: neither is found while the other one is built, which is the error of the row that asks.
#[test]
fn aliases_that_name_each_other_are_an_error() {
    static RING: &[ResourceAliasRow] = &[
        ResourceAliasRow { key: "One", target: "Two", namespaces: None, line: 6, position: 2, value_line: 6, value_position: 20 },
        ResourceAliasRow { key: "Two", target: "One", namespaces: None, line: 7, position: 2, value_line: 7, value_position: 20 },
    ];
    let (dictionary, context) = populated();
    add_resource_aliases(&dictionary, &context, &DOCUMENT, RING).expect("the aliases are added");
    for (key, missing, line) in [("One", "One", 7), ("Two", "Two", 6)] {
        let error = crate::xaml_error_scope::with_xaml_errors(|| {
            assert!(dictionary.try_get_value(&ResourceKey::from(key)).is_none());
            Ok(())
        })
        .expect_err("a ring has no value");
        assert!(error.message().starts_with(&format!("Static resource '{missing}' not found.")), "{}", error.message());
        assert!(at_position(&error, line, 20), "{}", error.message());
    }
    // One of them gets a value: the other one finds it.
    dictionary.set("Two", Some(Rc::new(String::from("found")) as BoxedValue));
    assert_eq!(resource(&dictionary, "One").downcast_ref::<String>().map(String::as_str), Some("found"));
}

#[test]
fn rows_are_added_in_order_and_the_first_failure_stops_the_run() {
    static DUPLICATE: &[ResourceAliasRow] = &[
        ResourceAliasRow { key: "One", target: "Accent", namespaces: None, line: 1, position: 2, value_line: 1, value_position: 3 },
        ResourceAliasRow { key: "One", target: "Text", namespaces: None, line: 5, position: 6, value_line: 5, value_position: 7 },
        ResourceAliasRow { key: "Two", target: "Accent", namespaces: None, line: 8, position: 9, value_line: 8, value_position: 10 },
    ];
    let (dictionary, context) = populated();
    let error = add_resource_aliases(&dictionary, &context, &DOCUMENT, DUPLICATE).expect_err("a key is added twice");
    assert!(error.message().contains("An item with the same key has already been added"), "{}", error.message());
    assert!(at_position(&error, 5, 6), "{}", error.message());
    // The first row was added and kept its build; the row after the failure was not added.
    assert_eq!(resource(&dictionary, "One").downcast_ref::<Color>(), Some(&Color::from_uint32(ACCENT)));
    assert!(dictionary.try_get_value(&ResourceKey::from("Two")).is_none());
}

// --- brushes ------------------------------------------------------------------------------

/// The build function the emitter wrote for a brush with a literal colour.
fn generated_literal_brush(service_provider: &Rc<dyn IServiceProvider>) -> Result<MarkupValue, XamlLoadError> {
    let _context = deferred_context(service_provider, &DOCUMENT);
    let solid_color_brush_0 = SolidColorBrush::new();
    let value_0 = Color::__markup_FromUInt32_2(0x8010_2030);
    solid_color_brush_0.set_value(SolidColorBrush::color_property(), value_0);
    Ok(to_value(solid_color_brush_0.clone()))
}

#[test]
fn literal_brushes_build_a_brush_of_their_colour() {
    static BRUSHES: &[LiteralBrushRow] = &[
        LiteralBrushRow { key: "Literal", color: 0x8010_2030, namespaces: None, line: 2, position: 8 },
        LiteralBrushRow { key: "Scoped", color: ACCENT, namespaces: Some(SCOPED), line: 3, position: 8 },
    ];
    let (dictionary, context) = populated();
    add_literal_brushes(&dictionary, &context, &DOCUMENT, BRUSHES).expect("the brushes are added");
    assert!(deferred(&dictionary, "Literal") && deferred(&dictionary, "Scoped"));
    add_deferred_resource(&dictionary, "Reference", ValueType::object(), &context, generated_literal_brush, 2, 8)
        .expect("the reference is added");
    assert_eq!(brush_color(&resource(&dictionary, "Literal")), brush_color(&resource(&dictionary, "Reference")));
    assert_eq!(brush_color(&resource(&dictionary, "Literal")), Color::from_uint32(0x8010_2030));
    assert_eq!(brush_color(&resource(&dictionary, "Scoped")), Color::from_uint32(ACCENT));
}

/// The build function the emitter wrote for a brush bound to the dynamic resource `Accent`.
fn generated_dynamic_brush(service_provider: &Rc<dyn IServiceProvider>) -> Result<MarkupValue, XamlLoadError> {
    let context = deferred_context(service_provider, &DOCUMENT);
    let solid_color_brush_0 = SolidColorBrush::new();
    context.push_parent(to_value(solid_color_brush_0.clone()));
    bind_dynamic_resource(&context, solid_color_brush_0.upcast_ref::<FerroObject>(), SolidColorBrush::color_property(), "Accent", 4, 60)?;
    context.pop_parent();
    Ok(to_value(solid_color_brush_0.clone()))
}

#[test]
fn dynamic_brushes_bind_their_colour_as_the_generated_build_does() {
    static BRUSHES: &[DynamicBrushRow] = &[DynamicBrushRow {
        key: "Dynamic", color_key: "Accent", namespaces: None, line: 4, position: 8, value_line: 4, value_position: 60,
    }];
    let (dictionary, context) = populated();
    add_dynamic_brushes(&dictionary, &context, &DOCUMENT, BRUSHES).expect("the brush is added");
    assert!(deferred(&dictionary, "Dynamic"));
    add_deferred_resource(&dictionary, "Reference", ValueType::object(), &context, generated_dynamic_brush, 4, 8)
        .expect("the reference is added");
    let built = resource(&dictionary, "Dynamic");
    let reference = resource(&dictionary, "Reference");
    assert_eq!(brush_color(&built), brush_color(&reference));
}

/// The build function the emitter wrote for a brush whose colour is `{StaticResource key}`.
fn generated_static_brush(service_provider: &Rc<dyn IServiceProvider>, key: &str) -> Result<MarkupValue, XamlLoadError> {
    let context = deferred_context(service_provider, &DOCUMENT);
    let solid_color_brush_0 = SolidColorBrush::new();
    context.push_parent(to_value(solid_color_brush_0.clone()));
    let static_resource_extension_0 = StaticResourceExtension::__markup_new_1(string_object(key));
    let provided_0 = provide_value_invoked(
        &context,
        property_value(SolidColorBrush::color_property()),
        &static_resource_extension_0,
        StaticResourceExtension::__markup_ProvideValue_0,
        9,
        70,
    )?;
    let value_0: MarkupValue = to_value(provided_0);
    if is_instance(&value_0, markup_handle(<UnsetValueType as MarkupTyped>::MARKUP)) {
        unset_value(solid_color_brush_0.upcast_ref::<FerroObject>(), SolidColorBrush::color_property());
    } else if is_instance(&value_0, markup_handle(<dyn BindingBase as MarkupTyped>::MARKUP)) {
        bind(solid_color_brush_0.upcast_ref::<FerroObject>(), SolidColorBrush::color_property(), value_0.clone(), 9, 70)?;
    } else if is_instance(&value_0, markup_handle(<Color as MarkupTyped>::MARKUP)) {
        solid_color_brush_0
            .set_value(SolidColorBrush::color_property(), exact(value_0.clone(), "FerroUI.Media.SolidColorBrush.set_Color", 0, 9, 70)?);
    } else {
        return Err(no_setter("Color", &value_0, 9, 70));
    }
    context.pop_parent();
    Ok(to_value(solid_color_brush_0.clone()))
}

fn static_row(color_key: &'static str) -> StaticBrushRow {
    StaticBrushRow { key: "Static", color_key, namespaces: None, line: 9, position: 8, value_line: 9, value_position: 70 }
}

#[test]
fn static_brushes_set_the_colour_they_look_up() {
    static BRUSHES: &[StaticBrushRow] = &[StaticBrushRow {
        key: "Static", color_key: "Accent", namespaces: None, line: 9, position: 8, value_line: 9, value_position: 70,
    }];
    let (dictionary, context) = populated();
    add_static_brushes(&dictionary, &context, &DOCUMENT, BRUSHES).expect("the brush is added");
    assert!(deferred(&dictionary, "Static"));
    assert_eq!(brush_color(&resource(&dictionary, "Static")), Color::from_uint32(ACCENT));
}

#[test]
fn a_static_brush_fails_with_the_errors_of_the_generated_build() {
    let (_dictionary, context) = populated();
    let provider = service_provider(&context);
    // A value no setter of the colour takes, then a key that is not found.
    for key in ["Text", "Missing"] {
        let row = static_row(key);
        let error = build_static_brush(&Place::Provider(&provider), &DOCUMENT, &row).err().expect("the build fails");
        let expected = generated_static_brush(&provider, key).err().expect("the generated build fails");
        assert_eq!(error.message(), expected.message());
        assert!(at_position(&error, 9, 70), "{}", error.message());
    }
    let error = build_static_brush(&Place::Provider(&provider), &DOCUMENT, &static_row("Text")).err().expect("no setter");
    assert!(error.message().starts_with("No setter of property Color accepts a value of type "), "{}", error.message());
}

// --- plain values -------------------------------------------------------------------------

#[test]
fn plain_values_are_added_with_their_types() {
    let (dictionary, _context) = populated();
    add_double_resources(&dictionary, &[
        ValueRow { key: "Width", value: 24.0, line: 1, position: 1 },
        ValueRow { key: "Opacity", value: 0.5, line: 2, position: 1 },
    ])
    .expect("the numbers are added");
    add_thickness_resources(&dictionary, &[ValueRow { key: "Padding", value: [1.0, 2.0, 3.0, 4.0], line: 3, position: 1 }])
        .expect("the thickness is added");
    add_corner_radius_resources(&dictionary, &[ValueRow { key: "Radius", value: [4.0, 4.0, 0.0, 0.0], line: 4, position: 1 }])
        .expect("the corner radius is added");
    add_color_resources(&dictionary, &[ValueRow { key: "Colour", value: ACCENT, line: 5, position: 1 }]).expect("the colour is added");
    add_string_resources(&dictionary, &[ValueRow { key: "Spline", value: "0,0,0,1", line: 6, position: 1 }])
        .expect("the text is added");
    assert_eq!(resource(&dictionary, "Width").downcast_ref::<f64>(), Some(&24.0));
    assert_eq!(resource(&dictionary, "Opacity").downcast_ref::<f64>(), Some(&0.5));
    assert_eq!(resource(&dictionary, "Padding").downcast_ref::<Thickness>(), Some(&Thickness::new(1.0, 2.0, 3.0, 4.0)));
    assert_eq!(resource(&dictionary, "Radius").downcast_ref::<CornerRadius>(), Some(&CornerRadius::new(4.0, 4.0, 0.0, 0.0)));
    assert_eq!(resource(&dictionary, "Colour").downcast_ref::<Color>(), Some(&Color::from_uint32(ACCENT)));
    assert_eq!(resource(&dictionary, "Spline").downcast_ref::<String>().map(String::as_str), Some("0,0,0,1"));
    assert!(!deferred(&dictionary, "Width"));
}

#[test]
fn a_plain_value_row_is_the_statement_the_emitter_wrote() {
    let (dictionary, _context) = populated();
    let reference = ResourceDictionary::new();
    // The statement of an addition of a number, as the emitter wrote it.
    invoked(
        <dyn IResourceDictionary>::__markup_Add_0(&cast(reference.clone(), 1, 2).unwrap(), string_object("Width"), to_object(24.0_f64)),
        1,
        2,
    )
    .expect("the reference is added");
    add_double_resources(&dictionary, &[ValueRow { key: "Width", value: 24.0, line: 1, position: 2 }]).expect("the row is added");
    let built = resource(&dictionary, "Width");
    let expected = resource(&reference, "Width");
    assert_eq!(built.value_type_id(), expected.value_type_id());
    assert_eq!(built.downcast_ref::<f64>(), expected.downcast_ref::<f64>());
}

/// The key of a resource is the text of the row: no object is made of it on the way.
#[test]
fn a_resource_is_added_with_its_key_alone() {
    fn build(_: &Rc<dyn IServiceProvider>) -> Result<MarkupValue, XamlLoadError> {
        Ok(to_object(2.0_f64))
    }
    let (dictionary, context) = populated();
    let before = TEXTS.with(std::cell::Cell::get);
    add_double_resources(&dictionary, &[ValueRow { key: "Width", value: 24.0, line: 1, position: 2 }]).expect("a number");
    add_color_resources(&dictionary, &[ValueRow { key: "Shade", value: ACCENT, line: 2, position: 2 }]).expect("a colour");
    add_deferred_resource(&dictionary, "Late", ValueType::object(), &context, build, 3, 2).expect("deferred content");
    assert_eq!(TEXTS.with(std::cell::Cell::get), before);
    assert_eq!(resource(&dictionary, "Width").downcast_ref::<f64>(), Some(&24.0));
    assert_eq!(resource(&dictionary, "Late").downcast_ref::<f64>(), Some(&2.0));
    let error = add_deferred_resource(&dictionary, "Late", ValueType::object(), &context, build, 7, 8).expect_err("a key is added twice");
    assert!(error.message().contains("An item with the same key has already been added. Key: Late"), "{}", error.message());
    assert!(at_position(&error, 7, 8), "{}", error.message());
}

#[test]
fn a_plain_value_added_twice_is_the_error_at_its_row() {
    let (dictionary, _context) = populated();
    let error = add_thickness_resources(&dictionary, &[
        ValueRow { key: "Margin", value: [1.0; 4], line: 1, position: 2 },
        ValueRow { key: "Margin", value: [2.0; 4], line: 3, position: 4 },
        ValueRow { key: "After", value: [3.0; 4], line: 5, position: 6 },
    ])
    .expect_err("a key is added twice");
    assert!(error.message().contains("An item with the same key has already been added"), "{}", error.message());
    assert!(at_position(&error, 3, 4), "{}", error.message());
    assert_eq!(resource(&dictionary, "Margin").downcast_ref::<Thickness>(), Some(&Thickness::new(1.0, 1.0, 1.0, 1.0)));
    assert!(dictionary.try_get_value(&ResourceKey::from("After")).is_none());
}

// --- packed tables (#855) -----------------------------------------------------------------

/// `ALIASES` as a packed table: the pool "FirstAccentSecondText", the scoped namespaces as
/// table 1.
static PACKED_ALIASES: PackedRows = PackedRows {
    strings: "FirstAccentSecondText",
    namespaces: &[SCOPED],
    records: &[0, 5, 5, 6, 0, 3, 5, 3, 40, 11, 6, 17, 4, 1, 4, 5, 4, 40],
};

#[test]
fn a_packed_table_decodes_to_the_rows_it_was_written_from() {
    use super::compact::RowSource;
    let source = packed::PackedSource::<ResourceAliasRow>::new(&PACKED_ALIASES);
    assert_eq!(source.len(), ALIASES.len());
    for (index, expected) in ALIASES.iter().enumerate() {
        let row = source.row(index).expect("a row in range");
        assert_eq!((row.key, row.target, row.line, row.position), (expected.key, expected.target, expected.line, expected.position));
        assert_eq!((row.value_line, row.value_position), (expected.value_line, expected.value_position));
        assert_eq!(row.namespaces.map(<[_]>::len), expected.namespaces.map(<[_]>::len));
    }
    assert!(source.row(2).is_err());
}

#[test]
fn packed_aliases_build_what_the_rows_build() {
    let (dictionary, context) = populated();
    add_packed_resource_aliases(&dictionary, &context, &DOCUMENT, &PACKED_ALIASES).expect("the aliases are added");
    assert_eq!(dictionary.count(), 4);
    assert!(deferred(&dictionary, "First") && deferred(&dictionary, "Second"));
    assert_eq!(resource(&dictionary, "First").downcast_ref::<Color>(), Some(&Color::from_uint32(ACCENT)));
    assert_eq!(resource(&dictionary, "Second").downcast_ref::<String>().map(String::as_str), Some("not a colour"));
}

#[test]
fn packed_rows_keep_the_order_and_the_position_of_the_first_failure() {
    // The rows of `rows_are_added_in_order_and_the_first_failure_stops_the_run`.
    static DUPLICATE: PackedRows = PackedRows {
        strings: "OneAccentTextTwo",
        namespaces: &[],
        records: &[0, 3, 3, 6, 0, 1, 2, 1, 3, 0, 3, 9, 4, 0, 5, 6, 5, 7, 13, 3, 3, 6, 0, 8, 9, 8, 10],
    };
    let (dictionary, context) = populated();
    let error = add_packed_resource_aliases(&dictionary, &context, &DOCUMENT, &DUPLICATE).expect_err("a key is added twice");
    assert!(error.message().contains("An item with the same key has already been added"), "{}", error.message());
    assert!(at_position(&error, 5, 6), "{}", error.message());
    assert_eq!(resource(&dictionary, "One").downcast_ref::<Color>(), Some(&Color::from_uint32(ACCENT)));
    assert!(dictionary.try_get_value(&ResourceKey::from("Two")).is_none());
}

#[test]
fn packed_brushes_build_what_the_rows_build() {
    static LITERAL: PackedRows =
        PackedRows { strings: "Literal", namespaces: &[], records: &[0, 7, (ACCENT & 0xFFFF) as u16, (ACCENT >> 16) as u16, 0, 2, 8] };
    static DYNAMIC: PackedRows = PackedRows { strings: "DynamicAccent", namespaces: &[], records: &[0, 7, 7, 6, 0, 1, 2, 1, 10] };
    static STATIC: PackedRows = PackedRows { strings: "StaticAccent", namespaces: &[], records: &[0, 6, 6, 6, 0, 1, 2, 1, 10] };
    static SLICES: (&[LiteralBrushRow], &[DynamicBrushRow], &[StaticBrushRow]) = (
        &[LiteralBrushRow { key: "Literal", color: ACCENT, namespaces: None, line: 2, position: 8 }],
        &[DynamicBrushRow { key: "Dynamic", color_key: "Accent", namespaces: None, line: 1, position: 2, value_line: 1, value_position: 10 }],
        &[StaticBrushRow { key: "Static", color_key: "Accent", namespaces: None, line: 1, position: 2, value_line: 1, value_position: 10 }],
    );
    let (dictionary, context) = populated();
    add_packed_literal_brushes(&dictionary, &context, &DOCUMENT, &LITERAL).expect("the literal brush");
    add_packed_dynamic_brushes(&dictionary, &context, &DOCUMENT, &DYNAMIC).expect("the dynamic brush");
    add_packed_static_brushes(&dictionary, &context, &DOCUMENT, &STATIC).expect("the static brush");
    let (sliced, sliced_context) = populated();
    add_literal_brushes(&sliced, &sliced_context, &DOCUMENT, SLICES.0).expect("the literal brush");
    add_dynamic_brushes(&sliced, &sliced_context, &DOCUMENT, SLICES.1).expect("the dynamic brush");
    add_static_brushes(&sliced, &sliced_context, &DOCUMENT, SLICES.2).expect("the static brush");
    // The packed rows build what the slices build (a dynamic brush of a dictionary outside a tree
    // has no value of its resource yet).
    for key in ["Literal", "Dynamic", "Static"] {
        assert_eq!(brush_color(&resource(&dictionary, key)), brush_color(&resource(&sliced, key)), "{key}");
    }
    assert_eq!(brush_color(&resource(&dictionary, "Literal")), Color::from_uint32(ACCENT));
    assert_eq!(brush_color(&resource(&dictionary, "Static")), Color::from_uint32(ACCENT));
}

#[test]
fn a_packed_record_out_of_range_is_an_error_not_a_panic() {
    static BROKEN: PackedRows = PackedRows { strings: "Key", namespaces: &[], records: &[0, 9, 0, 3, 0, 1, 2, 1, 3] };
    static NO_TABLE: PackedRows = PackedRows { strings: "KeyTarget", namespaces: &[], records: &[0, 3, 3, 6, 2, 1, 2, 1, 3] };
    static SHORT: PackedRows = PackedRows { strings: "Key", namespaces: &[], records: &[0, 3, 0, 3, 0, 1, 2, 1, 3, 0, 3] };
    let (dictionary, context) = populated();
    for table in [&BROKEN, &NO_TABLE] {
        let error = add_packed_resource_aliases(&dictionary, &context, &DOCUMENT, table).expect_err("out of range");
        assert!(error.message().contains("out of range"), "{}", error.message());
    }
    // A trailing partial record is not a row.
    add_packed_resource_aliases(&dictionary, &context, &DOCUMENT, &SHORT).expect("the complete record");
    assert!(deferred(&dictionary, "Key"));
}

/// #855: a packed table of plain values adds what the slices of rows add.
#[test]
fn packed_values_are_added_with_their_types() {
    static DOUBLES: PackedValueRows = PackedValueRows {
        strings: "WidthOpacity",
        numbers: &[24.0, 0.5],
        records: &[0, 5, 1, 1, 0, 5, 7, 2, 1, 1],
    };
    static THICKNESSES: PackedValueRows =
        PackedValueRows { strings: "Padding", numbers: &[1.0, 2.0, 3.0, 4.0], records: &[0, 7, 3, 1, 0, 1, 2, 3] };
    static RADII: PackedValueRows = PackedValueRows { strings: "Radius", numbers: &[4.0, 0.0], records: &[0, 6, 4, 1, 0, 0, 1, 1] };
    static COLORS: PackedValueRows = PackedValueRows {
        strings: "Colour",
        numbers: &[],
        records: &[0, 6, 5, 1, (ACCENT & 0xFFFF) as u16, (ACCENT >> 16) as u16],
    };
    static TEXTS: PackedValueRows = PackedValueRows { strings: "Spline0,0,0,1", numbers: &[], records: &[0, 6, 6, 1, 6, 7] };
    let (dictionary, _context) = populated();
    add_packed_double_resources(&dictionary, &DOUBLES).expect("the numbers are added");
    add_packed_thickness_resources(&dictionary, &THICKNESSES).expect("the thickness is added");
    add_packed_corner_radius_resources(&dictionary, &RADII).expect("the corner radius is added");
    add_packed_color_resources(&dictionary, &COLORS).expect("the colour is added");
    add_packed_string_resources(&dictionary, &TEXTS).expect("the text is added");
    assert_eq!(resource(&dictionary, "Width").downcast_ref::<f64>(), Some(&24.0));
    assert_eq!(resource(&dictionary, "Opacity").downcast_ref::<f64>(), Some(&0.5));
    assert_eq!(resource(&dictionary, "Padding").downcast_ref::<Thickness>(), Some(&Thickness::new(1.0, 2.0, 3.0, 4.0)));
    assert_eq!(resource(&dictionary, "Radius").downcast_ref::<CornerRadius>(), Some(&CornerRadius::new(4.0, 4.0, 0.0, 0.0)));
    assert_eq!(resource(&dictionary, "Colour").downcast_ref::<Color>(), Some(&Color::from_uint32(ACCENT)));
    assert_eq!(resource(&dictionary, "Spline").downcast_ref::<String>().map(String::as_str), Some("0,0,0,1"));
    assert!(!deferred(&dictionary, "Width"));
}

/// #855: the first failure of a packed table of values is the failure of the row at its position,
/// with the rows before it added.
#[test]
fn packed_values_keep_the_order_and_the_position_of_the_first_failure() {
    static DUPLICATE: PackedValueRows = PackedValueRows {
        strings: "FirstAfter",
        numbers: &[1.0],
        records: &[0, 5, 11, 22, 0, 0, 5, 33, 44, 0, 5, 5, 55, 66, 0],
    };
    let (dictionary, _context) = populated();
    let error = add_packed_double_resources(&dictionary, &DUPLICATE).expect_err("the key is added twice");
    assert!(error.message().contains("An item with the same key has already been added"), "{}", error.message());
    assert!(at_position(&error, 33, 44), "{}", error.message());
    assert!(dictionary.try_get_value(&ResourceKey::from("First")).is_some());
    assert!(dictionary.try_get_value(&ResourceKey::from("After")).is_none());
}

#[test]
fn a_packed_value_out_of_range_is_an_error_not_a_panic() {
    static KEY: PackedValueRows = PackedValueRows { strings: "Key", numbers: &[1.0], records: &[0, 9, 1, 1, 0] };
    static NUMBER: PackedValueRows = PackedValueRows { strings: "Key", numbers: &[1.0], records: &[0, 3, 1, 1, 1] };
    static TEXT: PackedValueRows = PackedValueRows { strings: "Key", numbers: &[], records: &[0, 3, 1, 1, 2, 9] };
    static SHORT: PackedValueRows = PackedValueRows { strings: "Key", numbers: &[1.0], records: &[0, 3, 1, 1, 0, 0, 3] };
    let (dictionary, _context) = populated();
    for error in [
        add_packed_double_resources(&dictionary, &KEY).expect_err("the key is out of range"),
        add_packed_double_resources(&dictionary, &NUMBER).expect_err("the number is out of range"),
        add_packed_string_resources(&dictionary, &TEXT).expect_err("the text is out of range"),
    ] {
        assert!(error.message().contains("out of range"), "{}", error.message());
    }
    // A trailing partial record is not a row.
    add_packed_double_resources(&dictionary, &SHORT).expect("the complete record");
    assert_eq!(resource(&dictionary, "Key").downcast_ref::<f64>(), Some(&1.0));
}

#[test]
fn typed_resource_programs_build_all_resolved_shapes_and_preserve_deferred_identity() {
    static ALIAS: TypedResourceProgram<ResourceAliasRow> =
        TypedResourceProgram::new(&[1,1,1,0,12,16,1,2,2,1], &["Alias", "Accent"], &[SCOPED]);
    static LITERAL: TypedResourceProgram<LiteralBrushRow> =
        TypedResourceProgram::new(&[1,2,1,0,2,4,0,0x99,0x66,0x33,0xff], &["Literal"], &[]);
    static DYNAMIC: TypedResourceProgram<DynamicBrushRow> =
        TypedResourceProgram::new(&[1,3,1,0,2,4,0,0,0,1], &["Dynamic", "Accent"], &[]);
    static STATIC_BRUSH: TypedResourceProgram<StaticBrushRow> =
        TypedResourceProgram::new(&[1,4,1,0,2,4,0,0,0,1], &["Static", "Accent"], &[]);
    static NUMBERS: TypedResourceProgram<ValueRow<f64>> =
        TypedResourceProgram::new(&[1,5,2,0,6,8,255,0,0,0,0,0,0,0,128,1,1,5,56], &["NegativeZero","Width"], &[]);
    static THICKNESS: TypedResourceProgram<ValueRow<[f64; 4]>> =
        TypedResourceProgram::new(&[1,6,1,0,2,4,33,34,35,36], &["Padding"], &[]);
    static RADIUS: TypedResourceProgram<ValueRow<[f64; 4]>> =
        TypedResourceProgram::new(&[1,7,1,0,2,4,36,35,34,33], &["Radius"], &[]);
    static COLOR: TypedResourceProgram<ValueRow<u32>> =
        TypedResourceProgram::new(&[1,8,1,0,2,4,0x99,0x66,0x33,0xff], &["Color"], &[]);
    static TEXT: TypedResourceProgram<ValueRow<&'static str>> =
        TypedResourceProgram::new(&[1,9,1,0,2,4,1], &["String","é\0\n"], &[]);

    let (dict, context) = populated();
    ALIAS.add_resource_aliases(&dict, &context, &DOCUMENT).unwrap();
    LITERAL.add_literal_brushes(&dict, &context, &DOCUMENT).unwrap();
    DYNAMIC.add_dynamic_brushes(&dict, &context, &DOCUMENT).unwrap();
    STATIC_BRUSH.add_static_brushes(&dict, &context, &DOCUMENT).unwrap();
    NUMBERS.add_double_resources(&dict).unwrap();
    THICKNESS.add_thickness_resources(&dict).unwrap();
    RADIUS.add_corner_radius_resources(&dict).unwrap();
    COLOR.add_color_resources(&dict).unwrap();
    TEXT.add_string_resources(&dict).unwrap();
    assert!(deferred(&dict, "Alias"));
    assert_eq!(resource(&dict, "Alias").downcast_ref::<Color>(), Some(&Color::from_uint32(ACCENT)));
    for key in ["Literal","Static","Dynamic"] {
        assert!(deferred(&dict, key));
        let brush = resource(&dict, key);
        assert!(Rc::ptr_eq(&brush, &resource(&dict, key)));
        if key != "Dynamic" { assert_eq!(brush_color(&brush), Color::from_uint32(ACCENT)); }
    }
    assert_eq!(resource(&dict, "NegativeZero").downcast_ref::<f64>().unwrap().to_bits(), (-0.0_f64).to_bits());
    assert_eq!(resource(&dict, "Width").downcast_ref::<f64>(), Some(&24.0));
    assert_eq!(resource(&dict, "Padding").downcast_ref::<Thickness>(), Some(&Thickness::new(1.0,2.0,3.0,4.0)));
    assert_eq!(resource(&dict, "Radius").downcast_ref::<CornerRadius>(), Some(&CornerRadius::new(4.0,3.0,2.0,1.0)));
    assert_eq!(resource(&dict, "Color").downcast_ref::<Color>(), Some(&Color::from_uint32(ACCENT)));
    assert_eq!(resource(&dict, "String").downcast_ref::<String>().unwrap(), "é\0\n");
}

#[test]
fn typed_resource_diagnostics_preserve_insertion_order_and_both_source_positions() {
    static DUPLICATE: TypedResourceProgram<ValueRow<f64>> =
        TypedResourceProgram::new(&[1,5,3,0,2,4,33,0,8,8,34,1,2,2,35], &["One","After"], &[]);
    static MISSING: TypedResourceProgram<ResourceAliasRow> =
        TypedResourceProgram::new(&[1,1,1,0,12,16,1,2,2,1], &["Alias", "Missing"], &[SCOPED]);
    let (dict, context) = populated();
    let error = DUPLICATE.add_double_resources(&dict).unwrap_err();
    assert!(at_position(&error, 5, 6), "{error}");
    assert_eq!(resource(&dict, "One").downcast_ref::<f64>(), Some(&1.0));
    assert!(dict.try_get_value(&"After".into()).is_none());
    MISSING.add_resource_aliases(&dict, &context, &DOCUMENT).unwrap();
    assert!(deferred(&dict, "Alias"));
    let failure = crate::xaml_error_scope::with_xaml_errors(|| { let _ = dict.try_get_value(&"Alias".into()); Ok(()) })
        .expect_err("the missing alias reports its value position");
    assert!(at_position(&failure, 7, 9), "{failure}");
}

#[test]
fn invalid_resource_program_fails_before_dictionary_insertion() {
    static BAD_INDEX: TypedResourceProgram<ValueRow<f64>> =
        TypedResourceProgram::new(&[1,5,2,0,2,4,32,1,0,0,33], &["First"], &[]);
    static TRUNCATED: TypedResourceProgram<ValueRow<f64>> =
        TypedResourceProgram::new(&[1,5,1,0,0,0,255], &["First"], &[]);
    static WRONG_KIND: TypedResourceProgram<ValueRow<f64>> =
        TypedResourceProgram::new(&[1,9,1,0,0,0,0], &["First"], &[]);
    let (dict, _) = populated();
    for program in [&BAD_INDEX, &TRUNCATED, &WRONG_KIND] {
        assert!(program.add_double_resources(&dict).unwrap_err().message().contains("Invalid compiled XAML resource program"));
        assert!(dict.try_get_value(&"First".into()).is_none());
    }
}

#[test]
fn scheduled_units_capture_deferred_factories_and_apply_rows_in_declaration_order() {
    use crate::xaml_il::runtime::compiled as rt;
    use ferroui_markup::theme_run_opcodes as op;
    static ROW: TypedResourceProgram<ValueRow<&str>> =
        TypedResourceProgram::new(&[1, 9, 1, 0, 2, 4, 1], &["Later", "first value"], &[]);
    fn build(provider: &Rc<dyn IServiceProvider>) -> Result<MarkupValue, XamlLoadError> {
        rt::static_resource_content(provider, &DOCUMENT, "Later", 12, 8)
    }
    fn run(context: &Rc<XamlIlContext>, dict: &Ref<ResourceDictionary>) -> Result<(), XamlLoadError> {
        rt::apply_theme_run(
            &[op::VERSION, op::DEFER_TEXT, 0, 1, 2, 4, op::TEXT, 2],
            &[rt::ThemeRunImport::Text("Lazy"), rt::ThemeRunImport::Factory(build), rt::ThemeRunImport::Rows(&ROW)],
            &DOCUMENT, context, dict,
        )
    }
    static UNIT: rt::ThemeUnit = rt::ThemeUnit { name: "Button", index: 1, runs: &[run] };
    let (dict, context) = populated();
    rt::apply_theme_unit(&[], 1, 0, &context, &dict).unwrap();
    assert!(!dict.contains_key(&"Lazy".into()) && !dict.contains_key(&"Later".into()));
    rt::apply_theme_unit(&[&UNIT], 1, 0, &context, &dict).unwrap();
    assert!(deferred(&dict, "Lazy"));
    assert_eq!(resource(&dict, "Lazy").downcast_ref::<String>().map(String::as_str), Some("first value"));
    assert!(!deferred(&dict, "Lazy"));
    let error = run(&context, &dict).unwrap_err();
    assert!(at_position(&error, 1, 2), "{error}");
}

#[test]
fn scheduled_type_key_duplicate_reports_its_insertion_position_and_stops_before_the_next_entry() {
    use crate::xaml_il::runtime::compiled as rt;
    use ferroui_base::StaticType;
    use ferroui_markup::theme_run_opcodes as op;
    let (dict, context) = populated();
    let ty = <ResourceDictionary as StaticType>::TYPE;
    static IMPORTS: &[rt::ThemeRunImport] = &[
        rt::ThemeRunImport::Type(<ResourceDictionary as StaticType>::TYPE),
        rt::ThemeRunImport::Factory(generated_literal_brush),
        rt::ThemeRunImport::Text("After"),
    ];
    let error = rt::apply_theme_run(
        &[op::VERSION, op::DEFER_TYPE, 0, 1, 2, 4, 6, 8,
          op::DEFER_TYPE, 0, 1, 10, 12, 14, 16, op::BOOL, 2, 18, 20, 1],
        IMPORTS, &DOCUMENT, &context, &dict,
    ).unwrap_err();
    assert!(at_position(&error, 7, 8), "{error}");
    assert!(dict.contains_deferred_key(&ResourceKey::Type(ty)));
    assert!(!dict.contains_key(&"After".into()));
}

#[test]
fn malformed_schedule_operands_leave_the_current_entry_unapplied() {
    use crate::xaml_il::runtime::compiled as rt;
    use ferroui_base::StaticType;
    use ferroui_markup::theme_run_opcodes as op;
    static IMPORTS: &[rt::ThemeRunImport] = &[
        rt::ThemeRunImport::Text("Value"),
        rt::ThemeRunImport::Type(<ResourceDictionary as StaticType>::TYPE),
        rt::ThemeRunImport::Factory(generated_literal_brush),
    ];
    let (dict, context) = populated();
    for code in [&[][..], &[99], &[1, 255], &[1, op::TEXT, 0], &[1, op::DEFER_TEXT, 5],
                 &[1, op::BOOL, 0, 0, 0, 2], &[1, op::DEFER_TYPE, 1, 2, 0, 0, 0],
                 &[1, op::INT, 0, 0, 0, 128, 0]] {
        let error = rt::apply_theme_run(code, IMPORTS, &DOCUMENT, &context, &dict).unwrap_err();
        assert!(error.message().contains("Invalid compiled XAML dictionary run"), "{error}");
        assert_eq!(dict.count(), 2);
    }
}
