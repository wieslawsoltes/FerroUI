//! The control themes of the program, whose styles are data (`ferroui_base::styling::StyleTable`), beside the same
//! documents loaded at run time, which make every style and setter as an object: both give an element the same rules, and
//! who reads a theme finds the same styles. Not a test of upstream. The tests of the other themes include this file.

use super::support::*;
use crate::assets;
use ferroui_base::controls::{ResourceDictionary, ResourceKey};
use ferroui_base::metadata::from_markup_value;
use ferroui_base::styling::testing::{made_styles, setter_as_text, theme_rules_as_text};
use ferroui_base::styling::{ControlTheme, Setter, StyleBase};
use ferroui_base::{Ref, StyledElement, TypeInfo, Visual};
use ferroui_controls::{Application, Control, TopLevel, Window};

/// Every style nested in `style`, at any depth, with its setters.
fn as_text(style: &StyleBase, element: &StyledElement, depth: usize, to: &mut Vec<String>) {
    to.push(format!("{:depth$}{}", "", style.to_display_string()));
    for setter in style.setters().snapshot().iter() {
        let setter = setter.as_any().and_then(|setter| setter.downcast_ref::<Setter>()).expect("a setter");
        to.push(format!("{:depth$}  {}", "", setter_as_text(setter, element)));
    }
    for child in style.children().snapshot().iter() {
        let child = child.as_object().and_then(|child| child.downcast_ref::<StyleBase>()).expect("a style");
        as_text(child, element, depth + 4, to);
    }
}

fn elements_below(visual: &Visual, to: &mut Vec<Ref<StyledElement>>) {
    for child in visual.visual_children().snapshot().iter() {
        to.extend(child.cast::<StyledElement>());
        elements_below(child, to);
    }
}

/// The rules of `theme` for a control and for each element of its template.
fn rules(theme: &ControlTheme, control: &Ref<StyledElement>, below: &[Ref<StyledElement>]) -> Vec<String> {
    let mut rules = theme_rules_as_text(theme, control, false);
    for element in below {
        let is_of_control = element.templated_parent().is_some_and(|parent| parent.ptr_eq(control));
        if is_of_control {
            rules.push(format!("{} {:?}", element.get_type().name(), element.name()));
            rules.extend(theme_rules_as_text(theme, element, true));
        }
    }
    rules
}

fn assert_same(what: &str, of: &str, table: &[String], objects: &[String]) {
    if let Some(at) = (0..table.len().max(objects.len())).find(|at| table.get(*at) != objects.get(*at)) {
        panic!("{of}: {what} differ at {at}\n  the program: {:?}\n  the document: {:?}", table.get(at), objects.get(at));
    }
}

#[test]
fn every_control_theme_has_the_rules_of_its_document() {
    let _app = start_themed_application();
    let application = Application::current().expect("an application");
    let (mut compared, mut nested, mut made) = (0, 0, 0);
    for (path, _) in assets::documents() {
        if assets::is_excluded(path) || !path.starts_with("/Controls/") || path.ends_with("Controls.xaml") {
            continue;
        }
        let loaded = try_load_document(path).unwrap_or_else(|error| panic!("{path}: {}", describe(&error)));
        let Some(document) = from_markup_value::<Ref<ResourceDictionary>>(&Some(loaded)) else { continue };
        for key in document.keys() {
            let theme = |value| from_markup_value::<Ref<ControlTheme>>(&value);
            let Some(table) = application.try_get_resource(&key, None).and_then(theme) else { continue };
            // The document finds what it refers to in the application, whose theme has the other documents.
            application.resources().merged_dictionaries().add(document.clone().into());
            let objects = document.try_get_resource(&key, None).and_then(theme).expect("a control theme");
            application.resources().merged_dictionaries().clear();
            let of = format!("{path} {key:?}");
            let target: &'static TypeInfo = table.target_type().expect("a target type");
            assert!(objects.target_type().is_some_and(|other| std::ptr::eq(other, target)), "{of}");

            // A top level is not made: the platform of the tests has windows only. Its theme is compared for a window.
            let control = (!target.is_subclass_of(TopLevel::TYPE)).then(|| target.create_instance()).flatten();
            let window = Window::new();
            let shown = control.and_then(|control| control.cast::<Control>()).filter(|control| control.visual_parent().is_none());
            if let Some(control) = &shown {
                if !matches!(key, ResourceKey::Type(_)) {
                    control.set_theme(Some(table.clone()));
                }
                window.set_content(Some(Control::boxed(control)));
            }
            window.show();
            let control: Ref<StyledElement> = shown.unwrap_or_else(|| window.clone().upcast()).upcast();
            let mut below = Vec::new();
            elements_below(&control.cast::<Visual>().expect("a visual"), &mut below);

            let of_table = rules(&table, &control, &below);
            assert_same("the rules", &of, &of_table, &rules(&objects, &control, &below));
            made += made_styles(&table);

            // Read, the theme is one of objects, which are those the rules were made of.
            let (mut read, mut expected) = (Vec::new(), Vec::new());
            as_text(&table, &control, 0, &mut read);
            as_text(&objects, &control, 0, &mut expected);
            assert_same("the styles", &of, &read, &expected);
            assert_same("the rules after it was read", &of, &rules(&table, &control, &below), &of_table);
            let first = |theme: &ControlTheme| theme.children().snapshot().first().map(|style| style.as_object().expect("a style") as *const _);
            assert_eq!(first(&table), first(&table), "{of}");
            nested += made_styles(&table);
            compared += 1;
            window.close();
        }
    }
    assert!(compared > 40, "{compared} control themes were compared");
    // The styles that match nothing of a control and of its template stay data. They are few: a style for a state may match
    // whenever the control gets into the state, so it has a rule from the start.
    assert!(made < nested, "{made} of {nested} nested styles were objects before anybody read them");
}
