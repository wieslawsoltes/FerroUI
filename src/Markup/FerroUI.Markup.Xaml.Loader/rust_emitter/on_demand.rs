//! The content of an object that waits for its first reader (docs/xaml-themes.md, 2.7): which of the statements
//! written for an object add to a property whose content can wait, and what they ask of the place they are written at.
//!
//! The statements are judged as they are written. What a statement asks of the place goes through the context, so
//! statements that only push and pop parents, bind, and name static resources by text say the same whenever they
//! run: a binding is resolved by its target, and the static resources are looked up when the content is left
//! (`rt::content_on_demand`) and handed to it ([`with_held_resources`]). Anything else (a name in the name scope,
//! the root object of an event handler, a template, another markup extension) is a reason to build the content
//! where it is declared.

use super::theme_rows::split_string_literal;
use super::{declared_local, identifiers, COMPILED_BINDING_EXTENSION};
use std::collections::HashSet;
use std::ops::Range;
use xamlx::ast::XamlAstClrProperty;

/// The statements that add one element to a property whose content can wait.
pub(super) struct Addition {
    /// Their lines in the function that is being written.
    pub(super) lines: Range<usize>,
    /// The path of the class that declares the property.
    pub(super) class: String,
}

/// The paths of the markup extensions the statements may use.
pub(super) struct Extensions {
    pub(super) static_resource: String,
    pub(super) dynamic_resource: String,
}

/// Whether the content of `property` can wait: the declaration of the property has the attribute.
pub(super) fn can_wait(property: &XamlAstClrProperty) -> bool {
    let attribute = crate::core_table::attribute_type_name(crate::core_table::CONTENT_ON_DEMAND);
    property.custom_attributes.borrow().iter().any(|found| found.type_().full_name() == attribute)
}

/// The lines from `start` on initialise `element`. They belong to the last addition if it added the element: an element
/// can be added first and initialised then (`UsableDuringInitialization`).
pub(super) fn add_initialization(additions: &mut [Addition], lines: &[String], start: usize, element: &str) {
    let Some(last) = additions.last_mut().filter(|last| last.lines.end == start) else { return };
    let declares = |line: &String| declared_local(line.trim_start()).is_some_and(|(name, _)| name == element);
    if lines[last.lines.clone()].iter().any(declares) {
        last.lines.end = lines.len();
    }
}

/// Where the additions at the end of a function of `end` lines begin: those with no other statement after them.
pub(super) fn start_of_last(additions: &[Addition], end: usize) -> usize {
    additions.iter().rev().fold(end, |start, addition| match addition.lines.end == start {
        true => addition.lines.start,
        false => start,
    })
}

/// The keys, as Rust literals, of the static resources the statements `added` look up, each once; `None` if they
/// ask the place for anything that can answer differently when they run later. `before` are the statements in
/// front of them and `owner` the local of the object they add to.
pub(super) fn static_resources(before: &[String], added: &[String], owner: &str, extensions: &Extensions) -> Option<Vec<String>> {
    let outer: HashSet<String> =
        before.iter().filter_map(|line| declared_local(line.trim_start())).map(|(name, _)| name).filter(|name| name != owner).collect();
    let mut keys: Vec<String> = Vec::new();
    for statement in added.iter().map(|line| line.trim()).filter(|line| !line.starts_with("//")) {
        let names = identifiers(statement);
        let asks = |word: &str| names.iter().any(|name| name == word);
        if names.iter().any(|name| outer.contains(name)) || asks("name_scope") || asks("service_provider") {
            return None;
        }
        if asks("context") && !is_same_later(statement, extensions) {
            return None;
        }
        // An object with a theme variant of its own looks its static resources up for that one.
        if statement.contains("theme_variant") || statement.contains("ThemeVariant") {
            return None;
        }
        if let Some((_, member)) = statement.split_once(&format!("{}::", extensions.static_resource)) {
            if let Some(key) = key_of(member)? {
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
        }
    }
    Some(keys)
}

/// The `statements` of content that waits, with the static resources (of the extension at the path `extension`) taken from those that
/// were looked up where the content is declared, and the name of the parameter of its function that has them.
pub(super) fn with_held_resources(statements: Vec<String>, extension: &str) -> (Vec<String>, &'static str) {
    const VALUE: &str = "rt::static_resource_value(&context, ";
    const PROVIDED: &str = "rt::provide_value_invoked(&context, ";
    let provide = format!(", {extension}::__markup_ProvideValue_0, ");
    let mut held = false;
    let mut take = |line: String| {
        let taken = if line.contains(VALUE) {
            line.replacen(VALUE, "rt::held_resource_value(&context, resources, ", 1)
        } else if line.contains(PROVIDED) && line.contains(&provide) {
            line.replacen(PROVIDED, "rt::held_resource(&context, resources, ", 1).replacen(&provide, ", ", 1)
        } else {
            return line;
        };
        held = true;
        taken
    };
    let statements = statements.into_iter().map(&mut take).collect();
    (statements, if held { "resources" } else { "_resources" })
}

/// Whether `statement`, which names the context, does the same when the content is built later.
fn is_same_later(statement: &str, extensions: &Extensions) -> bool {
    const CALLS: [&str; 8] = [
        "rt::push_parent(&context, ",
        "context.push_parent(rt::to_value(",
        "context.pop_parent();",
        "rt::pop_parent_end_init(&context, ",
        "rt::bind_compiled_binding(&context, ",
        "rt::bind_dynamic_resource(&context, ",
        "context.set_target_property(rt::property_value(",
        "context.set_target_property(::core::option::Option::None);",
    ];
    if CALLS.iter().any(|call| statement.starts_with(call)) {
        return true;
    }
    let Some((_, call)) = statement.strip_prefix("let ").and_then(|statement| statement.split_once(" = ")) else { return false };
    // A compiled binding asks the place for the nearest control, which is the element itself or the object it is in.
    if call.strip_prefix(COMPILED_BINDING_EXTENSION).is_some_and(|call| call.starts_with("::__markup_ProvideValue_0(&")) {
        return true;
    }
    let provides = |extension: &str| call.contains(&format!(", {extension}::__markup_ProvideValue_0"));
    (call.starts_with("rt::provide_value(&context, ") && provides(&extensions.dynamic_resource))
        || (call.starts_with("rt::provide_value_invoked(&context, ") && provides(&extensions.static_resource))
}

/// The key a statement gives `StaticResourceExtension` with `member`, if it gives one; `None` if the key is no text
/// or the member is none a key is known from.
fn key_of(member: &str) -> Option<Option<String>> {
    if member == "__markup_new_0();" || member.starts_with("__markup_ProvideValue_0") {
        return Some(None);
    }
    let value = member.strip_prefix("__markup_new_1(").or_else(|| {
        let (_, value) = member.strip_prefix("__markup_set_ResourceKey(")?.split_once(", ")?;
        Some(value)
    })?;
    let (key, rest) = split_string_literal(value.strip_prefix("rt::string_object(")?)?;
    rest.starts_with("))").then(|| Some(key.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATIC: &str = "::x::StaticResourceExtension";
    const DYNAMIC: &str = "::x::DynamicResourceExtension";

    fn asked(before: &[&str], added: &[&str]) -> Option<Vec<String>> {
        let lines = |lines: &[&str]| lines.iter().map(|line| format!("    {line}")).collect::<Vec<_>>();
        let extensions = Extensions { static_resource: STATIC.to_string(), dynamic_resource: DYNAMIC.to_string() };
        static_resources(&lines(before), &lines(added), "menu_0", &extensions)
    }

    #[test]
    fn content_that_only_binds_and_names_resources_can_wait() {
        let added = [
            "// menu.xaml(3,4) MenuItem of the context and the name_scope",
            "let items_0 = ::x::Menu::__markup_get_Items(&menu_0);",
            "rt::push_parent(&context, &item_0);",
            "let extension_0 = ::x::DynamicResourceExtension::__markup_new_1(rt::string_object(\"A\"));",
            "let provided_0 = rt::provide_value(&context, rt::property_value(p()), &extension_0, ::x::DynamicResourceExtension::__markup_ProvideValue_0);",
            "let extension_1 = ::x::StaticResourceExtension::__markup_new_1(rt::string_object(\"B \\\" context\"));",
            "let provided_1 = rt::provide_value_invoked(&context, rt::property_value(p()), &extension_1, ::x::StaticResourceExtension::__markup_ProvideValue_0, 3, 4)?;",
            "let extension_2 = ::x::StaticResourceExtension::__markup_new_0();",
            "::x::StaticResourceExtension::__markup_set_ResourceKey(&extension_2, rt::string_object(\"C\"));",
            "let extension_3 = ::x::StaticResourceExtension::__markup_new_1(rt::string_object(\"C\"));",
            "context.set_target_property(rt::property_value(p()));",
            "let provided_2 = ::ferroui_markup_xaml::markup_extensions::CompiledBindingExtension::__markup_ProvideValue_0(&binding_0, ::core::option::Option::Some(rt::service_provider(&context)));",
            "context.set_target_property(::core::option::Option::None);",
            "rt::pop_parent_end_init(&context, &item_0, 3, 4)?;",
        ];
        assert_eq!(asked(&["let menu_0 = ::x::Menu::new();"], &added), Some(vec!["\"B \\\" context\"".to_string(), "\"C\"".to_string()]));
    }

    #[test]
    fn content_that_asks_the_place_for_more_is_built_where_it_is_declared() {
        for statement in [
            "rt::register_name(name_scope.as_ref(), \"Item\", item_0.upcast(), 3, 4)?;",
            "rt::set_event(&context, &item_0);",
            "let deferred_0 = rt::defer(::x::T, &context, build_deferred_1, 3, 4)?;",
            "let provided_0 = rt::provide_value(&context, rt::property_value(p()), &extension_0, ::app::ClockExtension::__markup_ProvideValue_0);",
            "let provided_0 = ::app::ClockExtension::__markup_ProvideValue_0(&extension_0, ::core::option::Option::Some(rt::service_provider(&context)));",
            "let provided_0 = rt::provide_value(&context, rt::property_value(p()), &extension_0, ::x::StaticResourceExtension::__markup_ProvideValue_0);",
            "let extension_0 = ::x::StaticResourceExtension::__markup_new_1(rt::class_object(::x::Button::TYPE));",
            "let extension_0 = ::x::StaticResourceExtension::from_text(\"A\");",
            "item_0.set_value(p(), value_0.clone());",
            "item_0.set_value(::x::Scope::requested_theme_variant_property(), ::x::dark());",
        ] {
            assert_eq!(asked(&["let menu_0 = ::x::Menu::new();", "let value_0 = 1;"], &[statement]), None, "{statement}");
        }
    }

    #[test]
    fn content_that_waits_takes_the_resources_of_its_declaration() {
        let taken = |line: &str| {
            let (lines, name) = with_held_resources(vec![line.to_string()], STATIC);
            (lines.into_iter().next().unwrap(), name)
        };
        assert_eq!(
            taken("    let value_0: ::V = rt::static_resource_value(&context, ::x::Item::data_property(), \"A\", 3, 4)?;"),
            ("    let value_0: ::V = rt::held_resource_value(&context, resources, ::x::Item::data_property(), \"A\", 3, 4)?;".to_string(), "resources")
        );
        assert_eq!(
            taken("let provided_1 = rt::provide_value_invoked(&context, rt::property_value(p()), &extension_1, ::x::StaticResourceExtension::__markup_ProvideValue_0, 3, 4)?;"),
            ("let provided_1 = rt::held_resource(&context, resources, rt::property_value(p()), &extension_1, 3, 4)?;".to_string(), "resources")
        );
        let other = "let provided_0 = rt::provide_value(&context, rt::property_value(p()), &extension_0, ::x::DynamicResourceExtension::__markup_ProvideValue_0);";
        assert_eq!(taken(other), (other.to_string(), "_resources"));
    }

    #[test]
    fn an_element_that_is_initialised_after_it_was_added_belongs_to_its_addition() {
        let lines = ["let menu_0 = ::x::Menu::new();", "let item_0 = ::x::Item::new();", "::x::add(&menu_0, &item_0);", "item_0.end_init();"];
        let lines = lines.map(|line| format!("    {line}"));
        let ends = |start: usize, element: &str| {
            let mut additions = [Addition { lines: 1..3, class: String::new() }];
            add_initialization(&mut additions, &lines, start, element);
            additions[0].lines.end
        };
        assert_eq!(ends(3, "item_0"), 4);
        assert_eq!(ends(3, "menu_0"), 3, "another object");
        assert_eq!(ends(2, "item_0"), 3, "other statements are between them");
    }

    #[test]
    fn the_last_additions_end_where_another_statement_begins() {
        let addition = |lines: Range<usize>| Addition { lines, class: String::new() };
        assert_eq!(start_of_last(&[addition(2..5), addition(5..9)], 9), 2);
        assert_eq!(start_of_last(&[addition(2..5), addition(6..9)], 9), 6);
        assert_eq!(start_of_last(&[addition(2..5)], 6), 6);
        assert_eq!(start_of_last(&[], 6), 6);
    }
}
