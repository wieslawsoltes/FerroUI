//! Tests of the names peers take from untyped content (#2214). NOT PORTS: an element of the visual
//! tree as content, a header or an item gives no name from its display string (its class name);
//! text, numbers and view models keep their display strings.

use super::{content_display_name, ControlAutomationPeer};
use crate::automation::provider::ISelectionProvider;
use crate::presenters::ContentPresenter;
use crate::templates::{FuncControlTemplate, FuncTemplateNameScopeExtensions, IControlTemplate};
use crate::test_support::test_scope;
use crate::{
    Border, Button, ComboBox, ComboBoxItem, ContentControl, Control, Grid, ItemsSource, ListBoxItem,
    NavigationViewItem, StackPanel, TextBlock,
};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::data::TemplateBinding;
use ferroui_base::{BoxedValue, FerroObject};
use std::fmt;
use std::rc::Rc;

/// An item of a list as an application binds it: its display form is its title.
#[derive(PartialEq)]
struct ItemViewModel {
    title: &'static str,
}

impl fmt::Display for ItemViewModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.title)
    }
}

const VIEW_MODEL_TITLE: &str = "Quarterly report";

fn text(value: &str) -> BoxedValue {
    Rc::new(value.to_owned())
}

fn number(value: i32) -> BoxedValue {
    Rc::new(value)
}

fn view_model() -> BoxedValue {
    ValueTypes::register_display::<ItemViewModel>();
    Rc::new(ItemViewModel { title: VIEW_MODEL_TITLE })
}

/// A visual subtree with text inside, as a template or markup puts in a content property.
fn visual() -> BoxedValue {
    let text_block = TextBlock::new();
    text_block.set_text(Some("Inner text"));
    let panel = StackPanel::new();
    panel.children().add(text_block);
    Control::boxed(panel)
}

/// The values of each case with the name they give: none for the visual.
fn cases() -> [(BoxedValue, Option<&'static str>); 4] {
    [
        (visual(), None),
        (text("Plain text"), Some("Plain text")),
        (number(42), Some("42")),
        (view_model(), Some(VIEW_MODEL_TITLE)),
    ]
}

#[test]
fn the_display_name_of_content_skips_visuals_only() {
    let _scope = test_scope();
    for (value, expected) in cases() {
        assert_eq!(expected.map(str::to_owned), content_display_name(&value));
    }
    assert_eq!(None, content_display_name(&Control::boxed(Grid::new())));
    assert_eq!(None, content_display_name(&Control::boxed(Border::new())));
    // A control held by another handle than the boxing convention's, as a binding passes it on.
    let object: BoxedValue = Rc::new(Border::new().upcast::<FerroObject>());
    assert_eq!(None, content_display_name(&object));
}

#[test]
fn list_item_peer_names_text_numbers_and_view_models_but_not_visuals() {
    let _scope = test_scope();
    for (value, expected) in cases() {
        let target = ListBoxItem::new();
        target.set_content(Some(value));
        let peer = ControlAutomationPeer::create_peer_for_element(&target);
        assert_eq!(expected.unwrap_or(""), peer.get_name());
    }
}

#[test]
fn button_peer_names_text_numbers_and_view_models_but_not_visuals() {
    let _scope = test_scope();
    for (value, expected) in cases() {
        let target = Button::new();
        target.set_content(Some(value));
        let peer = ControlAutomationPeer::create_peer_for_element(&target);
        assert_eq!(expected.unwrap_or(""), peer.get_name());
    }
}

fn button_template() -> Option<Rc<dyn IControlTemplate>> {
    Some(FuncControlTemplate::for_type::<Button>(|_, scope| {
        let presenter = ContentPresenter::new();
        presenter.set_name(Some("PART_ContentPresenter".to_string()));
        let property = ContentControl::content_property().as_property();
        presenter.bind_binding(property, &TemplateBinding::new(property));
        presenter.register_in_name_scope(&**scope).upcast()
    }))
}

#[test]
fn templated_button_takes_the_name_of_text_inside_and_none_from_a_panel() {
    let _scope = test_scope();
    let target = Button::new();
    target.set_template(button_template());

    // A text block as content names the button through the presenter's child.
    let text_block = TextBlock::new();
    text_block.set_text(Some("Inner text"));
    target.set_content(Some(Control::boxed(text_block)));
    target.apply_template();
    target.presenter().unwrap().update_child();
    let peer = ControlAutomationPeer::create_peer_for_element(&target);
    assert_eq!("Inner text", peer.get_name());

    // A panel as content has no name of its own: the button stays unnamed instead of
    // taking the panel's class name.
    target.set_content(Some(visual()));
    target.presenter().unwrap().update_child();
    assert_eq!("", peer.get_name());
}

#[test]
fn navigation_view_item_peer_names_text_numbers_and_view_models_but_not_visuals() {
    let _app = crate::navigation_test_support::start();
    for (value, expected) in cases() {
        let item = NavigationViewItem::new();
        item.set_content(Some(value));
        let peer = ControlAutomationPeer::create_peer_for_element(&item);
        // An item with no name of its own takes the default name of a navigation item.
        assert_eq!(expected.unwrap_or("Navigation item"), peer.get_name());
    }
}

#[test]
fn combo_box_selection_peer_names_text_numbers_and_view_models_but_not_visuals() {
    let _scope = test_scope();
    let container_with_visual = ComboBoxItem::new();
    container_with_visual.set_content(Some(visual()));
    let container_with_text = ComboBoxItem::new();
    container_with_text.set_content(Some(text("Container text")));
    let items: Vec<(BoxedValue, &str)> = cases()
        .into_iter()
        .map(|(value, expected)| (value, expected.unwrap_or("")))
        .chain([(Control::boxed(container_with_visual), ""), (Control::boxed(container_with_text), "Container text")])
        .collect();

    let target = ComboBox::new();
    target.set_items_source(Some(ItemsSource::from_items(items.iter().map(|(value, _)| Some(value.clone())))));
    let peer = ControlAutomationPeer::create_peer_for_element(&target);
    let selection = peer.get_provider::<dyn ISelectionProvider>().expect("the selection provider");

    for (index, (_, expected)) in items.iter().enumerate() {
        target.set_selected_index(index as i32);
        let selected = selection.get_selection();
        assert_eq!(1, selected.len());
        assert_eq!(*expected, selected[0].get_name(), "item {index}");
    }
}
