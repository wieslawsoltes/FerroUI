use super::{AutomationPeer, ControlAutomationPeer};
use crate::automation::{AutomationElementIdentifiers, AutomationProperties, AutomationPropertyChangedEventArgs};
use crate::presenters::ContentPresenter;
use crate::templates::{FuncControlTemplate, FuncTemplateNameScopeExtensions};
use crate::test_support::{test_scope, TestRoot};
use crate::{Border, Button, ContentControl, Control, Decorator, InfoBar, Panel, ToolTip};
use ferroui_base::data::TemplateBinding;
use ferroui_base::{AnyValue, BoxedValue, Rect, Ref, Size, Visual};
use std::cell::RefCell;
use std::rc::Rc;

fn create_peer(control: &Control) -> Ref<AutomationPeer> {
    ControlAutomationPeer::create_peer_for_element(control)
}

fn owner_of(peer: &Ref<AutomationPeer>) -> Ref<Visual> {
    peer.cast::<ControlAutomationPeer>().expect("a control automation peer").owner().upcast()
}

fn panel_with_two_borders() -> Ref<Panel> {
    let panel = Panel::new();
    panel.children().add(Border::new());
    panel.children().add(Border::new());
    panel
}

fn record(peer: &Ref<AutomationPeer>) -> Rc<RefCell<Vec<AutomationPropertyChangedEventArgs>>> {
    let raised = Rc::new(RefCell::new(Vec::new()));
    let sink = raised.clone();
    peer.property_changed(move |e| sink.borrow_mut().push(e.clone())).detach();
    raised
}

fn string_value(e: &AutomationPropertyChangedEventArgs) -> Option<String> {
    let value: &dyn AnyValue = &**e.new_value()?;
    value.downcast_ref::<String>().cloned()
}

mod children {
    use super::*;

    #[test]
    fn creates_children_for_controls_in_visual_tree() {
        let _scope = test_scope();
        let panel = panel_with_two_borders();

        let target = create_peer(&panel);

        assert_eq!(
            panel.visual_children().to_vec(),
            target.get_children().iter().map(owner_of).collect::<Vec<_>>()
        );
    }

    #[test]
    fn creates_children_when_controls_attached_to_visual_tree() {
        let _scope = test_scope();
        let content_control = ContentControl::new();
        content_control.set_template(Some(FuncControlTemplate::for_type::<ContentControl>(|_, scope| {
            let presenter = ContentPresenter::new();
            presenter.set_name(Some("PART_ContentPresenter".to_string()));
            let property = ContentControl::content_property().as_property();
            presenter.bind_binding(property, &TemplateBinding::new(property));
            presenter.register_in_name_scope(&**scope).upcast()
        })));
        content_control.set_content(Some(Control::boxed(Border::new())));

        let target = create_peer(&content_control);

        assert!(target.get_children().is_empty());

        content_control.measure(Size::INFINITY);

        assert_eq!(1, target.get_children().len());
    }

    #[test]
    fn updates_children_when_visual_children_added() {
        let _scope = test_scope();
        let panel = panel_with_two_borders();

        let target = create_peer(&panel);
        let children = target.get_children();

        assert_eq!(2, children.len());

        panel.children().add(Decorator::new());

        let children = target.get_children();
        assert_eq!(3, children.len());
    }

    #[test]
    fn updates_children_when_visual_children_removed() {
        let _scope = test_scope();
        let panel = panel_with_two_borders();

        let target = create_peer(&panel);
        let children = target.get_children();

        assert_eq!(2, children.len());

        panel.children().remove_at(1);

        let children = target.get_children();
        assert_eq!(1, children.len());
    }

    #[test]
    fn updates_children_when_visibility_changes_from_visible_to_invisible() {
        let _scope = test_scope();
        let panel = panel_with_two_borders();

        let target = create_peer(&panel);
        let children = target.get_children();

        assert_eq!(2, children.len());

        panel.children().get(1).set_is_visible(false);
        let children = target.get_children();
        assert_eq!(1, children.len());

        panel.children().get(1).set_is_visible(true);
        let children = target.get_children();
        assert_eq!(2, children.len());
    }

    #[test]
    fn updates_children_when_visibility_changes_from_invisible_to_visible() {
        let _scope = test_scope();
        let panel = Panel::new();
        panel.children().add(Border::new());
        let hidden = Border::new();
        hidden.set_is_visible(false);
        panel.children().add(hidden);

        let target = create_peer(&panel);
        let children = target.get_children();
        assert_eq!(1, children.len());

        panel.children().get(1).set_is_visible(true);
        let children = target.get_children();
        assert_eq!(2, children.len());
    }
}

mod parent {
    use super::*;

    #[test]
    fn connects_peer_to_tree_when_get_parent_called() {
        let _scope = test_scope();
        let border = Border::new();
        let inner = Decorator::new();
        inner.set_child(border.clone());
        let tree = Decorator::new();
        tree.set_child(inner);

        // We're accessing Border directly without going via its ancestors. Because the tree
        // is built lazily, ensure that calling GetParent causes the ancestor tree to be built.
        let target = create_peer(&border);

        let parent_peer = target.get_parent().expect("a parent peer");
        assert!(parent_peer.is::<ControlAutomationPeer>());
        assert_eq!(border.get_visual_parent().unwrap(), owner_of(&parent_peer));
        drop(tree);
    }

    #[test]
    fn parent_updated_when_moved_to_separate_visual_tree() {
        let _scope = test_scope();
        let border = Border::new();
        let root1 = Decorator::new();
        root1.set_child(border.clone());
        let root2 = Decorator::new();
        let target = create_peer(&border);

        let parent_peer = target.get_parent().expect("a parent peer");
        assert!(parent_peer.is::<ControlAutomationPeer>());
        assert_eq!(root1.clone().upcast::<Visual>(), owner_of(&parent_peer));

        root1.set_child(None);

        assert!(target.get_parent().is_none());

        root2.set_child(border.clone());

        let parent_peer = target.get_parent().expect("a parent peer");
        assert!(parent_peer.is::<ControlAutomationPeer>());
        assert_eq!(root2.clone().upcast::<Visual>(), owner_of(&parent_peer));
    }

    // Not a port: upstream's peer holds its control, so the control outlives every peer of
    // it. Here the control owns its peer and the peer holds the control weakly, and a peer
    // that a platform still has (the node of UI Automation of a page that was replaced, asked
    // for its fragment root while the native control host of the page goes) asks for its
    // parent after its control is gone.
    #[test]
    fn a_peer_whose_control_is_gone_has_no_parent() {
        let _scope = test_scope();
        let border = Border::new();
        let tree = Decorator::new();
        tree.set_child(border.clone());
        let target = create_peer(&border);

        drop(tree);
        drop(border);

        assert!(target.cast::<ControlAutomationPeer>().expect("a control automation peer").try_owner().is_none());
        assert!(target.get_parent().is_none());
    }
}

mod text_notifications {
    use super::*;

    #[test]
    fn attached_name_updates_an_existing_peer_and_restores_content_fallback() {
        let _scope = test_scope();
        let button = Button::new();
        button.set_content(Some(Rc::new("Navigation".to_string()) as BoxedValue));
        AutomationProperties::set_name(&button, Some("Show navigation"));
        let peer = create_peer(&button);
        let raised = record(&peer);

        AutomationProperties::set_name(&button, Some("Hide navigation"));
        AutomationProperties::set_name(&button, Some("Show navigation"));
        AutomationProperties::set_name(&button, None);

        assert_eq!("Navigation", peer.get_name());
        assert_eq!(peer, create_peer(&button));
        let raised = raised.borrow();
        assert_eq!(3, raised.len());
        for (change, expected) in raised.iter().zip(["Hide navigation", "Show navigation", "Navigation"]) {
            assert!(change.property() == AutomationElementIdentifiers::name_property());
            assert_eq!(Some(expected.to_string()), string_value(change));
            assert!(change.old_value().is_none());
        }
    }

    #[test]
    fn attached_help_text_updates_an_existing_peer_and_restores_tooltip_fallback() {
        let _scope = test_scope();
        let button = Button::new();
        ToolTip::set_tip(&button, Some(Rc::new("Navigation help".to_string())));
        let peer = create_peer(&button);
        let raised = record(&peer);

        AutomationProperties::set_help_text(&button, Some("Open the list navigation"));
        AutomationProperties::set_help_text(&button, Some("Close the list navigation"));
        AutomationProperties::set_help_text(&button, None);

        assert_eq!("Navigation help", peer.get_help_text());
        let raised = raised.borrow();
        assert_eq!(3, raised.len());
        for (change, expected) in raised.iter().zip([
            "Open the list navigation", "Close the list navigation", "Navigation help",
        ]) {
            assert!(change.property() == AutomationElementIdentifiers::help_text_property());
            assert_eq!(Some(expected.to_string()), string_value(change));
            assert!(change.old_value().is_none());
        }
    }

    #[test]
    fn full_description_and_a_named_custom_landmark_reach_an_existing_peer() {
        use crate::automation::peers::AutomationLandmarkType;
        let _scope = test_scope();
        let button = Button::new();
        let peer = create_peer(&button);
        assert_eq!(None, peer.get_full_description());
        assert_eq!(None, peer.get_localized_landmark_type());
        let raised = record(&peer);

        AutomationProperties::set_full_description(&button, Some("Removes the saved files"));
        AutomationProperties::set_landmark_type(&button, Some(AutomationLandmarkType::Custom));
        AutomationProperties::set_localized_landmark_type(&button, Some("Current viewers"));
        // An empty value is no value.
        AutomationProperties::set_full_description(&button, Some(""));

        assert_eq!(None, peer.get_full_description());
        assert_eq!(Some(AutomationLandmarkType::Custom), peer.get_landmark_type());
        assert_eq!(Some("Current viewers".to_owned()), peer.get_localized_landmark_type());
        let raised = raised.borrow();
        let properties: Vec<_> = raised.iter().map(|change| change.property()).collect();
        assert_eq!(4, properties.len());
        assert!(properties[0] == AutomationElementIdentifiers::full_description_property());
        assert_eq!(Some("Removes the saved files".to_owned()), string_value(&raised[0]));
        assert!(properties[1] == AutomationElementIdentifiers::landmark_type_property());
        assert!(properties[2] == AutomationElementIdentifiers::localized_landmark_type_property());
        assert_eq!(Some("Current viewers".to_owned()), string_value(&raised[2]));
        assert!(properties[3] == AutomationElementIdentifiers::full_description_property());
        assert!(raised[3].new_value().is_none());
    }

    #[test]
    fn tooltip_changes_update_and_clear_help_text_without_recreating_the_peer() {
        let _scope = test_scope();
        let button = Button::new();
        let peer = create_peer(&button);
        let raised = record(&peer);

        ToolTip::set_tip(&button, Some(Rc::new("Show navigation".to_string())));
        ToolTip::set_tip(&button, Some(Rc::new("Hide navigation".to_string())));
        ToolTip::set_tip(&button, None);

        assert_eq!("", peer.get_help_text());
        assert_eq!(peer, create_peer(&button));
        let raised = raised.borrow();
        assert_eq!(3, raised.len());
        for (change, expected) in raised.iter().zip(["Show navigation", "Hide navigation", ""]) {
            assert!(change.property() == AutomationElementIdentifiers::help_text_property());
            assert_eq!(Some(expected.to_string()), string_value(change));
        }
    }

    #[test]
    fn tooltip_notification_preserves_explicit_help_text_precedence() {
        let _scope = test_scope();
        let button = Button::new();
        ToolTip::set_tip(&button, Some(Rc::new("Original tooltip".to_string())));
        AutomationProperties::set_help_text(&button, Some("Explicit help"));
        let peer = create_peer(&button);
        let raised = record(&peer);

        ToolTip::set_tip(&button, Some(Rc::new("Updated tooltip".to_string())));
        assert_eq!("Explicit help", peer.get_help_text());
        AutomationProperties::set_help_text(&button, None);

        assert_eq!("Updated tooltip", peer.get_help_text());
        let raised = raised.borrow();
        assert_eq!(2, raised.len());
        for (change, expected) in raised.iter().zip(["Explicit help", "Updated tooltip"]) {
            assert!(change.property() == AutomationElementIdentifiers::help_text_property());
            assert_eq!(Some(expected.to_string()), string_value(change));
        }
    }

    #[test]
    fn info_bar_reports_attached_name_once_and_keeps_its_fallback_cache_current() {
        let _scope = test_scope();
        let bar = InfoBar::new();
        bar.set_title("Original title");
        let peer = create_peer(&bar);
        let raised = record(&peer);

        AutomationProperties::set_name(&bar, Some("Explicit name"));
        bar.set_title("Changed title");
        AutomationProperties::set_name(&bar, None);
        bar.set_title("Final title");

        assert_eq!("Final title", peer.get_name());
        let raised = raised.borrow();
        assert_eq!(3, raised.len());
        for (change, expected) in raised.iter().zip(["Explicit name", "Changed title", "Final title"]) {
            assert!(change.property() == AutomationElementIdentifiers::name_property());
            assert_eq!(Some(expected.to_string()), string_value(change));
        }
        let previous: &dyn AnyValue = &**raised[2].old_value().expect("the previous effective name");
        assert_eq!(Some(&"Changed title".to_string()), previous.downcast_ref::<String>());
    }
}

mod automation_id_notifications {
    use super::*;

    #[test]
    fn raises_property_changed_when_automation_id_set() {
        let _scope = test_scope();
        let button = Button::new();
        let peer = create_peer(&button);
        let raised = record(&peer);

        AutomationProperties::set_automation_id(&button, Some("btn1"));

        let raised = raised.borrow();
        assert_eq!(1, raised.len());
        assert!(std::ptr::eq(AutomationElementIdentifiers::automation_id_property(), raised[0].property()));
        assert_eq!(Some("btn1".to_string()), string_value(&raised[0]));
    }

    #[test]
    fn automation_id_overrides_name_fallback_in_notification() {
        let _scope = test_scope();
        // Name="fallback" is set before styles apply (the only valid window),
        // then AutomationId is set at runtime and the notification should reflect
        // the explicit AutomationId, not the Name fallback.
        let button = Button::new();
        button.set_name(Some("fallback".to_string()));
        let peer = create_peer(&button);
        let raised = record(&peer);

        AutomationProperties::set_automation_id(&button, Some("explicit"));

        let raised = raised.borrow();
        assert_eq!(1, raised.len());
        assert!(std::ptr::eq(AutomationElementIdentifiers::automation_id_property(), raised[0].property()));
        assert_eq!(Some("explicit".to_string()), string_value(&raised[0]));
    }
}

mod enabled_notifications {
    use super::*;

    fn bool_value(value: Option<&BoxedValue>) -> Option<bool> {
        let value: &dyn AnyValue = &**value?;
        value.downcast_ref::<bool>().copied()
    }

    fn enabled_changes(raised: &[AutomationPropertyChangedEventArgs]) -> Vec<(Option<bool>, Option<bool>)> {
        raised
            .iter()
            .filter(|e| std::ptr::eq(AutomationElementIdentifiers::is_enabled_property(), e.property()))
            .map(|e| (bool_value(e.old_value()), bool_value(e.new_value())))
            .collect()
    }

    #[test]
    fn an_existing_peer_reports_its_control_being_disabled_and_enabled() {
        let _scope = test_scope();
        let button = Button::new();
        let peer = create_peer(&button);
        let raised = record(&peer);

        button.set_is_enabled(false);
        assert!(!peer.is_enabled());
        button.set_is_enabled(true);
        assert!(peer.is_enabled());

        assert_eq!(vec![(None, Some(false)), (None, Some(true))], enabled_changes(&raised.borrow()));
    }

    #[test]
    fn a_disabled_ancestor_is_reported_by_the_peers_below_it() {
        let _scope = test_scope();
        let decorator = Decorator::new();
        let button = Button::new();
        decorator.set_child(button.clone());
        let peer = create_peer(&button);
        let raised = record(&peer);

        decorator.set_is_enabled(false);
        assert!(!peer.is_enabled());
        decorator.set_is_enabled(true);
        assert!(peer.is_enabled());

        assert_eq!(vec![(None, Some(false)), (None, Some(true))], enabled_changes(&raised.borrow()));
    }

    #[test]
    fn an_unchanged_effective_state_raises_nothing() {
        let _scope = test_scope();
        let decorator = Decorator::new();
        let button = Button::new();
        decorator.set_child(button.clone());
        button.set_is_enabled(false);
        let peer = create_peer(&button);
        let raised = record(&peer);

        // The button stays disabled by its own IsEnabled.
        decorator.set_is_enabled(false);
        decorator.set_is_enabled(true);

        assert!(enabled_changes(&raised.borrow()).is_empty());
    }
}

mod to_screen {
    use super::*;

    #[test]
    fn converts_rect_when_attached_to_rooted_tree() {
        let _scope = test_scope();
        let border = Border::new();
        let _root = TestRoot::with_child(border.clone());
        let peer = create_peer(&border);

        assert_eq!(Some(Rect::new(10.0, 20.0, 30.0, 40.0)), peer.to_screen(Rect::new(10.0, 20.0, 30.0, 40.0)));
    }

    #[test]
    fn returns_null_when_detached() {
        let _scope = test_scope();
        let border = Border::new();
        let root = TestRoot::with_child(border.clone());
        let peer = create_peer(&border);

        root.set_child(None);

        assert_eq!(None, peer.to_screen(Rect::new(10.0, 20.0, 30.0, 40.0)));
    }
}

// Not in the reference (its peer holds its control): a platform can hold the peer of a control
// that is gone (UI Automation asked for the fragment root of the peers of a page while the page
// was replaced, and reached `owner()` of a `NoneAutomationPeer`). The peer answers every member
// a platform bridge calls with an empty value and does not reach its control.
mod a_control_that_is_gone {
    use super::*;
    use crate::automation::peers::{AutomationControlType, NoneAutomationPeer};
    use crate::automation::provider::IInvokeProvider;
    use crate::automation::AutomationLiveSetting;

    #[test]
    fn the_peer_of_a_control_reports_its_element_while_the_control_exists() {
        let _scope = test_scope();
        let border = Border::new();
        let target = create_peer(&border);

        assert!(target.is_element_available());
        drop(border);
        assert!(!target.is_element_available());
    }

    #[test]
    fn a_none_peer_answers_every_member_with_an_empty_value() {
        let _scope = test_scope();
        let border = Border::new();
        let tree = Decorator::new();
        tree.set_child(border.clone());
        let target = create_peer(&border);
        assert!(target.cast::<NoneAutomationPeer>().is_some());
        let parent = create_peer(&tree);
        assert_eq!(parent.get_children().len(), 1);

        drop(tree);
        drop(border);

        // The members a platform bridge calls: none panics, none reaches the control.
        assert!(!target.is_element_available());
        assert!(target.get_automation_root().is_none());
        assert!(target.get_visual_root().is_none());
        assert!(target.get_parent().is_none());
        assert!(target.get_children().is_empty());
        assert_eq!(target.get_name(), "");
        assert_eq!(target.get_help_text(), "");
        assert_eq!(target.get_class_name(), "");
        assert!(target.get_automation_id().is_none());
        assert!(target.get_labeled_by().is_none());
        assert_eq!(target.get_bounding_rectangle(), Rect::default());
        assert!(target.to_screen(Rect::new(0.0, 0.0, 1.0, 1.0)).is_none());
        assert_eq!(target.get_automation_control_type(), AutomationControlType::None);
        assert!(!target.is_enabled());
        assert!(!target.is_keyboard_focusable());
        assert!(!target.has_keyboard_focus());
        assert!(!target.is_content_element());
        assert!(!target.is_control_element());
        assert!(target.is_offscreen());
        assert_eq!(target.get_live_setting(), AutomationLiveSetting::Off);
        assert!(!target.show_context_menu());
        target.set_focus();
        target.bring_into_view();
    }

    #[test]
    fn the_peer_of_a_button_that_is_gone_provides_no_pattern() {
        let _scope = test_scope();
        let button = Button::new();
        let target = create_peer(&button);
        assert!(target.get_provider::<dyn IInvokeProvider>().is_some());

        drop(button);

        assert!(target.get_provider::<dyn IInvokeProvider>().is_none());
        assert!(target.ensure_enabled().is_err());
        assert_eq!(target.get_name(), "");
    }
}

mod upstream_12_2 {
    use super::*;
    use crate::automation::provider::IExpandCollapseProvider;
    use crate::automation::{ExpandCollapsePatternIdentifiers, ExpandCollapseState};
    use crate::test_support::boxed_str;
    use crate::{StackPanel, TextBlock, TreeViewItem};

    #[test]
    fn parent_kept_when_new_parent_reads_children_before_old_parent() {
        let _scope = test_scope();
        let border = Border::new();
        let old_parent = Decorator::new();
        old_parent.set_child(&border);
        let new_parent = Decorator::new();
        let root = StackPanel::new();
        root.children().add(&old_parent);
        root.children().add(&new_parent);
        let old_parent_peer = create_peer(&old_parent);
        let new_parent_peer = create_peer(&new_parent);
        let target = create_peer(&border);

        create_peer(&root).get_children();
        assert_eq!(Some(old_parent_peer.clone()), target.get_parent());

        old_parent.set_child(None::<Ref<Control>>);
        new_parent.set_child(&border);

        // An automation client may read the children of the new parent first.
        assert!(new_parent_peer.get_children().contains(&target));
        assert!(!old_parent_peer.get_children().contains(&target));
        assert_eq!(Some(new_parent_peer), target.get_parent());
    }

    fn name_of_content(content: Option<BoxedValue>) -> String {
        let target = Button::new();
        target.set_content(content);
        create_peer(&target).get_name()
    }

    #[test]
    fn name_is_string_content() {
        let _scope = test_scope();
        assert_eq!("Hello", name_of_content(boxed_str("Hello")));
    }

    #[test]
    fn name_is_not_type_name_when_content_is_a_control() {
        let _scope = test_scope();
        assert_eq!("", name_of_content(Some(Control::boxed(&Border::new()))));
    }

    #[test]
    fn name_is_not_type_name_when_content_is_a_panel_wrapping_text() {
        let _scope = test_scope();
        let text = TextBlock::new();
        text.set_text(Some("Inner"));
        let border = Border::new();
        border.set_child(&text);
        // #2214: a visual subtree as untyped content does not leak its class name or walk into
        // descendant controls; a templated TextBlock content names the control via the presenter.
        assert_eq!("", name_of_content(Some(Control::boxed(&border))));
    }

    #[test]
    fn automation_name_wins_over_content() {
        let _scope = test_scope();
        let target = Button::new();
        target.set_content(boxed_str("Content"));
        AutomationProperties::set_name(&target, Some("Explicit"));
        assert_eq!("Explicit", create_peer(&target).get_name());
    }

    #[test]
    fn tree_view_item_expands_collapses_and_reports_a_leaf() {
        let _scope = test_scope();
        let item = TreeViewItem::new();
        let peer = create_peer(&item);
        let provider = peer.get_provider::<dyn IExpandCollapseProvider>().expect("the provider");
        assert_eq!(ExpandCollapseState::LeafNode, provider.expand_collapse_state());
        assert!(provider.expand().is_err());
        assert!(!item.is_expanded());

        let raised = record(&peer);
        item.items().add(boxed_str("child"));
        assert_eq!(ExpandCollapseState::Collapsed, provider.expand_collapse_state());
        provider.expand().unwrap();
        assert!(item.is_expanded());
        assert_eq!(ExpandCollapseState::Expanded, provider.expand_collapse_state());
        provider.collapse().unwrap();
        assert!(!item.is_expanded());

        let state_events = raised
            .borrow()
            .iter()
            .filter(|e| std::ptr::eq(e.property(), ExpandCollapsePatternIdentifiers::expand_collapse_state_property()))
            .count();
        assert_eq!(3, state_events);
    }

    #[test]
    fn automation_keeps_a_style_value_of_an_expander() {
        use crate::Expander;
        use ferroui_base::data::BindingPriority;
        let _scope = test_scope();
        let target = Expander::new();
        let style_value =
            target.set_value_with_priority(Expander::is_expanded_property(), true, BindingPriority::Style);
        let peer = create_peer(&target);
        let provider = peer.get_provider::<dyn IExpandCollapseProvider>().expect("the provider");

        provider.collapse().unwrap();
        assert!(!target.is_expanded());
        // A current value leaves the value of its priority in place.
        target.clear_value(Expander::is_expanded_property());
        assert!(target.is_expanded());
        drop(style_value);
    }
}

/// The name of a control whose text content is shown through an `AccessText` has no access-key
/// marker, as the text on screen has none (#1509); the access key itself still works.
mod access_key_marker {
    use super::*;
    use crate::primitives::AccessText;

    /// A button in a root whose template presents its content in a presenter that recognizes
    /// access keys (or not), as the button templates of the themes do. The presenter makes its
    /// child once it is in a logical tree.
    fn button_with_content(content: &str, recognizes_access_key: bool) -> (Ref<TestRoot>, Ref<Button>) {
        let button = Button::new();
        button.set_template(Some(FuncControlTemplate::for_type::<Button>(move |_, scope| {
            let presenter = ContentPresenter::new();
            presenter.set_name(Some("PART_ContentPresenter".to_string()));
            presenter.set_recognizes_access_key(recognizes_access_key);
            let property = ContentControl::content_property().as_property();
            presenter.bind_binding(property, &TemplateBinding::new(property));
            presenter.register_in_name_scope(&**scope).upcast()
        })));
        button.set_content(Some(Rc::new(content.to_string()) as BoxedValue));
        let root = TestRoot::with_child(button.clone());
        button.measure(Size::INFINITY);
        (root, button)
    }

    fn access_text_of(button: &Ref<Button>) -> Ref<AccessText> {
        let child = button.presenter().and_then(|presenter| presenter.child());
        child.and_then(|child| child.cast::<AccessText>()).expect("the content is shown through an access text")
    }

    #[test]
    fn the_name_of_a_button_has_no_access_key_marker() {
        let _scope = test_scope();
        let (_root, button) = button_with_content("Standard _button", true);

        assert_eq!("Standard button", create_peer(&button).get_name());
        // The access key is still the character after the marker, and the text keeps the marker.
        let access_text = access_text_of(&button);
        assert_eq!(Some("b"), access_text.access_key().as_deref());
        assert_eq!(Some("Standard _button"), access_text.text().as_deref());
    }

    #[test]
    fn a_doubled_marker_is_named_as_the_one_underscore_it_shows() {
        let _scope = test_scope();
        let (_root, button) = button_with_content("Save__as", true);

        assert_eq!("Save_as", create_peer(&button).get_name());
    }

    #[test]
    fn the_name_of_a_button_that_does_not_recognize_access_keys_keeps_the_underscore() {
        let _scope = test_scope();
        let (_root, button) = button_with_content("snake_case", false);

        assert_eq!("snake_case", create_peer(&button).get_name());
    }

    #[test]
    fn an_explicit_name_is_kept_as_it_is() {
        let _scope = test_scope();
        let (_root, button) = button_with_content("Standard _button", true);
        AutomationProperties::set_name(&button, Some("Main_action"));

        assert_eq!("Main_action", create_peer(&button).get_name());
    }

    #[test]
    fn automation_text_removes_the_marker_of_an_access_text_only() {
        let _scope = test_scope();
        let access_text = AccessText::new();
        access_text.set_text(Some("_Open"));
        let text_block = crate::TextBlock::new();
        text_block.set_text(Some("_Open"));

        assert_eq!(Some("Open"), AccessText::automation_text(&access_text).as_deref());
        assert_eq!(Some("_Open"), AccessText::automation_text(&text_block).as_deref());
    }
}
