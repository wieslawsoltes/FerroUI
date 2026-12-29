//! The menus of the themes, whose items wait for somebody to read them (docs/xaml-themes.md, 2.7): a window makes none of
//! them, and who reads them finds the items of the document. Not a test of upstream. The tests of the other themes include
//! this file.

use super::support::*;
use crate::assets;
use ferroui_base::controls::ResourceDictionary;
use ferroui_base::metadata::from_markup_value;
use ferroui_base::styling::testing::value_as_text;
use ferroui_base::{FerroPropertyRegistry, Ref, Visual};
use ferroui_controls::primitives::{FlyoutBase, ScrollBar};
use ferroui_controls::templates::IContentOnDemand;
use ferroui_controls::{Application, Control, MenuFlyout, SelectableTextBlock, StackPanel, TextBox, Window};

fn is_waiting(menu: &MenuFlyout) -> bool {
    menu.content_on_demand().is_waiting()
}

/// Whether an item of a menu has a name in the document: its name scope knows the item from the start, so such a menu has
/// its items when it is made.
fn has_a_named_item(menu: &MenuFlyout) -> bool {
    menu.items().iter().any(|item| item.and_then(|item| Control::from_boxed(&item)).is_some_and(|item| item.name().is_some()))
}

fn menus_below(visual: &Visual, to: &mut Vec<Ref<MenuFlyout>>) {
    let flyout: Option<Ref<FlyoutBase>> = visual.downcast_ref::<Control>().and_then(Control::context_flyout);
    to.extend(flyout.and_then(|flyout| flyout.cast::<MenuFlyout>()));
    for child in visual.visual_children().snapshot().iter() {
        menus_below(child, to);
    }
}

/// The items of a menu, each with its type and the values of its properties.
fn items(menu: &MenuFlyout) -> Vec<String> {
    let mut text = Vec::new();
    for item in menu.items().iter() {
        let item = item.and_then(|item| Control::from_boxed(&item)).expect("a control");
        text.push(item.get_type().name().to_string());
        for property in FerroPropertyRegistry::instance().get_registered(item.get_type()).iter().copied() {
            if item.is_set(property) {
                text.push(format!("  {} = {}", property.name(), value_as_text(&item.get_value_untyped(property))));
            }
        }
    }
    text
}

#[test]
fn a_window_makes_no_item_of_a_menu_that_nobody_opens() {
    let _app = start_themed_application();
    let window = Window::new();
    let panel = StackPanel::new();
    let text_box = TextBox::new();
    let controls = [text_box.clone().upcast::<Control>(), SelectableTextBlock::new().upcast(), ScrollBar::new().upcast()];
    controls.iter().for_each(|control| { panel.children().add(control); });
    window.set_content(Some(Control::boxed(panel)));
    window.show();
    let mut menus = Vec::new();
    menus_below(&window.clone().upcast::<Visual>(), &mut menus);
    assert!(!menus.is_empty(), "the theme gives a text box a menu");
    assert!(menus.iter().all(|menu| is_waiting(menu) || has_a_named_item(menu)), "the window made the items of a menu");

    let menu = text_box.context_flyout().and_then(|flyout| flyout.cast::<MenuFlyout>()).expect("the menu of the text box");
    assert!(menu.items().count() > 1);
    assert!(!is_waiting(&menu));
    window.close();
}

#[test]
fn every_menu_has_the_items_of_its_document() {
    let _app = start_themed_application();
    let application = Application::current().expect("an application");
    let mut compared = 0;
    for (path, _) in assets::documents() {
        if assets::is_excluded(path) || !path.starts_with("/Controls/") || path.ends_with("Controls.xaml") {
            continue;
        }
        let loaded = try_load_document(path).unwrap_or_else(|error| panic!("{path}: {}", describe(&error)));
        let Some(document) = from_markup_value::<Ref<ResourceDictionary>>(&Some(loaded)) else { continue };
        for key in document.keys() {
            let menu = |value| from_markup_value::<Ref<MenuFlyout>>(&value);
            let Some(compiled) = application.try_get_resource(&key, None).and_then(menu) else { continue };
            let is_waiting = is_waiting(&compiled);
            // The document finds what it refers to in the application, whose theme has the other documents.
            application.resources().merged_dictionaries().add(document.clone().into());
            let interpreted = document.try_get_resource(&key, None).and_then(menu).expect("a menu");
            application.resources().merged_dictionaries().clear();
            let target = TextBox::new();
            let window = Window::new();
            window.set_content(Some(Control::boxed(target.clone())));
            window.show();
            let shown = |menu: &Ref<MenuFlyout>| {
                target.set_context_flyout(menu);
                items(menu)
            };
            assert_eq!(shown(&compiled), shown(&interpreted), "{path} {key:?}");
            assert_eq!(is_waiting, !has_a_named_item(&interpreted), "{path} {key:?}: when the items were made");
            compared += 1;
            window.close();
        }
    }
    assert!(compared > 0, "no menu was compared");
}
