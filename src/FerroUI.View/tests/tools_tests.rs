//! Phase 4: the diagnostics and hot reload of `rsx!`.

use crate::generated::builders::*;
use crate::reactive::{signal, Owner};
use crate::{rerender, rsx, set_diagnostics_handler, clear_diagnostics_handler, Diagnostic, IntoElement};
use ferroui_controls::{StackPanel, TextBlock};
use std::cell::RefCell;
use std::rc::Rc;

fn collect() -> Rc<RefCell<Vec<Diagnostic>>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    set_diagnostics_handler(move |diagnostic| sink.borrow_mut().push(diagnostic.clone()));
    seen
}

#[cfg(debug_assertions)]
#[test]
fn a_list_without_keys_and_duplicate_keys_are_reported() {
    let seen = collect();
    let owner = Owner::new_root();
    owner.with(|| {
        let names = ["a", "b", "c"];
        let _ = rsx! {
            StackPanel {
                for name in names { TextBlock { text: name } }
            }
        }
        .mount();
        let _ = stack_panel()
            .child(text_block().key(1).text("one"))
            .child(text_block().key(1).text("again"))
            .into_element()
            .mount();
    });
    let seen = seen.borrow();
    assert!(seen.iter().any(|d| matches!(d, Diagnostic::MissingKeys { items: 3, first } if first == "TextBlock")), "{seen:?}");
    assert!(seen.iter().any(|d| matches!(d, Diagnostic::DuplicateKey { .. })), "{seen:?}");
    drop(seen);
    clear_diagnostics_handler();
    owner.dispose();
}

#[cfg(debug_assertions)]
#[test]
fn a_component_that_writes_what_it_reads_is_reported() {
    let seen = collect();
    let owner = Owner::new_root();
    owner.with(|| {
        let count = signal(0);
        let _ = rerender(move || {
            let value = count.get();
            if value < 150 {
                count.set(value + 1);
            }
            text_block().text(value.to_string())
        })
        .into_element()
        .mount();
    });
    assert!(seen.borrow().iter().any(|d| matches!(d, Diagnostic::RunawayComponent { runs: 101, .. })), "{:?}", seen.borrow());
    clear_diagnostics_handler();
    owner.dispose();
}

#[cfg(feature = "hot-reload")]
#[test]
fn hot_reload_changes_the_literals_of_a_component_and_keeps_its_controls() {
    let seen = collect();
    let owner = Owner::new_root();
    let panel = owner.with(|| {
        rerender(|| {
            let element: crate::Element = rsx! {
                StackPanel { spacing: 4.0,
                    TextBlock { name: "Label", text: "HOT_A", width: 80.0 }
                    "HOT_TEXT_A"
                }
            };
            element
        })
        .into_element()
        .mount()
    });
    let panel = panel.cast::<StackPanel>().unwrap();
    let label = || panel.children().to_vec()[0].cast::<TextBlock>().unwrap();
    let first = label();
    assert_eq!(first.text().as_deref(), Some("HOT_A"));
    assert_eq!(first.width(), 80.0);

    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tools_tests.rs")).expect("the source");
    let edited = source
        .replacen(&format!("\"HOT_{}\"", "A"), "\"HOT_B\"", 1)
        .replacen("width: 80.0 }", "width: 120.0 }", 1)
        .replacen(&format!("\"HOT_TEXT_{}\"", "A"), "\"HOT_TEXT_B\"", 1);
    crate::hot::apply_source(file!(), &edited);
    assert_eq!(label().text().as_deref(), Some("HOT_B"));
    assert_eq!(label().width(), 120.0);
    assert!(first.ptr_eq(&label()), "the controls are patched, not made again");
    let texts: Vec<String> = panel.children().to_vec().into_iter().filter_map(|c| c.cast::<TextBlock>()).filter_map(|t| t.text()).collect();
    assert!(texts.contains(&String::from("HOT_TEXT_B")), "{texts:?}");
    assert!(seen.borrow().iter().any(|d| matches!(d, Diagnostic::HotReloaded { literals: 3, .. })), "{:?}", seen.borrow());

    // Adding a literal attribute patches live in place without needing a rebuild.
    let added_attr = source.replacen("spacing: 4.0,", "spacing: 4.0, margin: 2.0,", 1);
    let added_outcome = crate::hot::apply_source_with_outcome(file!(), &added_attr);
    assert!(!added_outcome.needs_rebuild, "{added_outcome:?}");
    assert_eq!(panel.margin(), ferroui_base::Thickness::uniform(2.0));
    assert!(first.ptr_eq(&label()), "adding a literal attribute keeps the controls");

    // Genuine structural change (changing element type) reports NeedsRebuild.
    let structural = source.replacen("TextBlock { name: \"Label\",", "Button { name: \"Label\",", 1);
    crate::hot::apply_source(file!(), &structural);
    assert!(seen.borrow().iter().any(|d| matches!(d, Diagnostic::NeedsRebuild { .. })), "{:?}", seen.borrow());

    // Reverting restores baseline literals and clears the added margin attribute.
    crate::hot::apply_source(file!(), &source);
    assert_eq!(label().text().as_deref(), Some("HOT_A"), "the source as built gives the literals back");
    assert_eq!(panel.margin(), ferroui_base::Thickness::uniform(0.0));
    clear_diagnostics_handler();
    owner.dispose();
}

#[cfg(feature = "hot-reload")]
#[test]
fn hot_reload_patches_only_affected_component_preserving_signals_scroll_and_selection() {
    use crate::hooks::use_signal;
    use ferroui_base::Vector;
    use ferroui_controls::testing::{TestServices, UnitTestApplication};
    use ferroui_controls::{Border, ListBox, ScrollViewer, TextBox, Window};
    use std::cell::Cell;

    let _app = UnitTestApplication::start(TestServices::styled_window());
    let _seen = collect();
    let owner = Owner::new_root();
    let runs_a = Rc::new(Cell::new(0u32));
    let runs_b = Rc::new(Cell::new(0u32));
    let runs_a_c = runs_a.clone();
    let runs_b_c = runs_b.clone();
    let sig_a_holder: Rc<RefCell<Option<crate::reactive::Signal<i32>>>> = Rc::new(RefCell::new(None));
    let sig_a_ref = sig_a_holder.clone();

    let root = owner.with(|| {
        stack_panel()
            .child(rerender(move || {
                runs_a_c.set(runs_a_c.get() + 1);
                let count = use_signal(|| 42i32);
                *sig_a_ref.borrow_mut() = Some(count);
                let element: crate::Element = rsx! {
                    StackPanel {
                        TextBlock { text: "FINE_GRAINED_A", width: 90.0 }
                        ScrollViewer { name: "Scroller", width: 100.0, height: 120.0,
                            Border { width: 400.0, height: 600.0 }
                        }
                        TextBox { name: "Editor" }
                        ListBox { name: "Picker" }
                    }
                };
                element
            }))
            .child(rerender(move || {
                runs_b_c.set(runs_b_c.get() + 1);
                let _kept = use_signal(|| 99i32);
                let element: crate::Element = rsx! {
                    TextBlock { text: "UNRELATED_B" }
                };
                element
            }))
            .into_element()
            .mount()
    });

    let window = Window::new();
    window.set_width(400.0);
    window.set_height(600.0);
    window.set_content(Some(Rc::new(root.clone())));
    window.show();
    window.update_layout();

    let outer = root.cast::<StackPanel>().unwrap();
    let inner_a = outer.children().to_vec()[0].cast::<StackPanel>().unwrap();
    let kids_a = inner_a.children().to_vec();
    let label_a = kids_a[0].cast::<TextBlock>().unwrap();
    let scroller = kids_a[1].cast::<ScrollViewer>().unwrap();
    let editor = kids_a[2].cast::<TextBox>().unwrap();
    let picker = kids_a[3].cast::<ListBox>().unwrap();

    // Mutate live state: signal, scroll position, text selection/caret, and list selection.
    sig_a_holder.borrow().unwrap().set(777);
    let scroll_template = ferroui_controls::templates::FuncControlTemplate::for_type::<ScrollViewer>(|parent, scope| {
        use ferroui_controls::templates::FuncTemplateNameScopeExtensions;
        let presenter = ferroui_controls::presenters::ScrollContentPresenter::new();
        presenter.set_name(Some("PART_ContentPresenter".to_string()));
        presenter.set_content(parent.content());
        let panel = ferroui_controls::Panel::new();
        panel.children().add(presenter.register_in_name_scope(&**scope));
        panel.upcast()
    });
    scroller.set_template(Some(scroll_template));
    scroller.set_horizontal_scroll_bar_visibility(ferroui_controls::primitives::ScrollBarVisibility::Auto);
    scroller.set_vertical_scroll_bar_visibility(ferroui_controls::primitives::ScrollBarVisibility::Auto);
    window.update_layout();
    scroller.set_offset(Vector::new(15.0, 120.0));
    assert_eq!(scroller.offset(), Vector::new(15.0, 120.0));
    editor.set_text(Some("hello world"));
    editor.set_caret_index(5);
    editor.set_selection_start(2);
    editor.set_selection_end(5);
    picker.items().add(Some(Rc::new(String::from("alpha"))));
    picker.items().add(Some(Rc::new(String::from("beta"))));
    picker.set_selected_index(1);
    assert_eq!(runs_a.get(), 1);
    assert_eq!(runs_b.get(), 1);

    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tools_tests.rs")).expect("source");
    let edited = source
        .replacen(&format!("\"FINE_GRAINED_{}\"", "A"), "\"FINE_GRAINED_UPDATED\"", 1)
        .replacen("width: 90.0 }", "width: 144.0 }", 1);
    let outcome = crate::hot::apply_source_with_outcome(file!(), &edited);
    assert!(!outcome.needs_rebuild, "{outcome:?}");
    assert_eq!(label_a.text().as_deref(), Some("FINE_GRAINED_UPDATED"));
    assert_eq!(label_a.width(), 144.0);
    // Fine-grained: component A reran once, unrelated component B NEVER reran!
    assert_eq!(runs_a.get(), 2);
    assert_eq!(runs_b.get(), 1, "unrelated RSX component must not re-run");
    // Signals, scroll position, text caret/selection, and list selection all survive!
    assert_eq!(sig_a_holder.borrow().unwrap().get(), 777);
    assert_eq!(scroller.offset(), Vector::new(15.0, 120.0));
    assert_eq!(editor.text().as_deref(), Some("hello world"));
    assert_eq!(editor.selection_start(), 2);
    assert_eq!(editor.selection_end(), 5);
    assert_eq!(picker.selected_index(), 1);

    crate::hot::apply_source(file!(), &source);
    window.close();
    clear_diagnostics_handler();
    owner.dispose();
}

#[cfg(feature = "hot-reload")]
#[test]
fn hot_reload_patches_bool_styles_and_one_shot_rsx_controls_in_place() {
    use crate::style;
    use ferroui_base::styling::{Setter, SetterValue, Style};

    let _seen = collect();
    let owner = Owner::new_root();

    // 1. Rerender component with boolean literal and hot `styles: [style(...).set(..., lit)]`.
    let styled_root = owner.with(|| {
        rerender(|| {
            let element: crate::Element = rsx! {
                StackPanel {
                    is_enabled: true,
                    styles: [
                        style("TextBlock.hot-accent")
                            .set(TextBlock::font_size_property(), 14.0)
                    ],
                    TextBlock { class: "hot-accent", text: "STYLE_HOT_A" }
                }
            };
            element
        })
        .into_element()
        .mount()
    });
    let styled_panel = styled_root.cast::<StackPanel>().unwrap();
    let styled_label = styled_panel.children().to_vec()[0].cast::<TextBlock>().unwrap();
    assert!(styled_panel.is_enabled());

    // 2. One-shot (non-rerender) RSX view patched directly in place!
    let one_shot_root = owner.with(|| {
        let element: crate::Element = rsx! {
            StackPanel {
                spacing: 6.0,
                TextBlock { text: "ONESHOT_A", opacity: 1.0 }
            }
        };
        element.mount()
    });
    let one_shot_panel = one_shot_root.cast::<StackPanel>().unwrap();
    let one_shot_label = one_shot_panel.children().to_vec()[0].cast::<TextBlock>().unwrap();
    assert_eq!(one_shot_label.text().as_deref(), Some("ONESHOT_A"));
    assert_eq!(one_shot_label.opacity(), 1.0);

    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tools_tests.rs")).expect("source");
    let edited = source
        .replacen("is_enabled: true,", "is_enabled: false,", 1)
        .replacen(".set(TextBlock::font_size_property(), 14.0)", ".set(TextBlock::font_size_property(), 26.0)", 1)
        .replacen(&format!("\"ONESHOT_{}\"", "A"), "\"ONESHOT_B\"", 1)
        .replacen("opacity: 1.0 }", "opacity: 0.4 }", 1);
    let outcome = crate::hot::apply_source_with_outcome(file!(), &edited);
    assert!(!outcome.needs_rebuild, "{outcome:?}");

    // Verify boolean & style hot reload kept the controls and updated live styles.
    assert!(!styled_panel.is_enabled());
    assert!(styled_label.ptr_eq(&styled_panel.children().to_vec()[0].cast::<TextBlock>().unwrap()));
    let styles = styled_panel.styles().snapshot();
    assert_eq!(styles.len(), 1);
    let style_obj = styles[0].as_object().and_then(|o| o.downcast_ref::<Style>()).unwrap();
    let setters = style_obj.setters().to_vec();
    let setter = setters[0].as_any().and_then(|v| v.downcast_ref::<Setter>()).unwrap();
    match setter.value() {
        Some(SetterValue::Value(v)) => assert_eq!(v.downcast_ref::<f64>(), Some(&26.0)),
        _ => panic!("expected updated font size setter value"),
    }

    // Verify one-shot (!rerender) RSX control was patched directly in place!
    assert_eq!(one_shot_label.text().as_deref(), Some("ONESHOT_B"));
    assert!((one_shot_label.opacity() - 0.4).abs() < 1e-6);

    crate::hot::apply_source(file!(), &source);
    assert!(styled_panel.is_enabled());
    assert_eq!(one_shot_label.text().as_deref(), Some("ONESHOT_A"));
    clear_diagnostics_handler();
    owner.dispose();
}

#[test]
fn the_inspector_describes_the_mounted_trees() {
    use crate::{for_each, mounted_trees, InstanceKind, InstanceNode};
    let owner = Owner::new_root();
    let items = owner.with(|| {
        let items = signal(vec![1, 2]);
        let count = signal(0);
        let _ = rerender(move || {
            stack_panel()
                .name("Root")
                .class("panel")
                .child(text_block().text(move || format!("{}", count.get())))
                .child(for_each(move || items.get(), |n| *n, |n| text_block().text(format!("item {n}"))))
        })
        .into_element()
        .mount();
        items
    });
    fn find<'a>(node: &'a InstanceNode, test: &dyn Fn(&InstanceNode) -> bool) -> Option<&'a InstanceNode> {
        if test(node) {
            return Some(node);
        }
        node.children.iter().find_map(|child| find(child, test))
    }
    let trees = mounted_trees();
    let component = trees
        .iter()
        .flat_map(|tree| tree.roots.iter())
        .find_map(|root| find(root, &|node| matches!(&node.kind, InstanceKind::Component { runs: 1, .. })))
        .expect("the component");
    let panel = find(component, &|node| matches!(&node.kind, InstanceKind::Control { name: Some(name), .. } if name == "Root")).expect("the panel");
    let InstanceKind::Control { class, classes, .. } = &panel.kind else { unreachable!() };
    assert_eq!(class, "StackPanel");
    assert_eq!(classes, &vec![String::from("panel")]);
    let text = find(panel, &|node| matches!(&node.kind, InstanceKind::Control { class, .. } if class == "TextBlock")).expect("a text");
    let InstanceKind::Control { properties, .. } = &text.kind else { unreachable!() };
    assert!(properties.iter().any(|p| p.name == "Text" && p.value == "\"0\"" && p.source == "follows state"), "{properties:?}");
    let list = find(panel, &|node| matches!(node.kind, InstanceKind::Dynamic { .. })).expect("the list");
    assert_eq!(list.children.len(), 2);
    assert_eq!(list.children[1].key, Some(crate::Key::Int(2)));
    assert!(component.label().contains("runs 1"));

    items.set(vec![3]);
    let trees = mounted_trees();
    let list = trees
        .iter()
        .flat_map(|tree| tree.roots.iter())
        .find_map(|root| find(root, &|node| matches!(node.kind, InstanceKind::Dynamic { .. })))
        .expect("the list");
    assert_eq!(list.children.len(), 1, "the snapshot follows the list");

    let view = owner.with(|| crate::inspector().mount());
    let list = view.get_logical_descendants().find_map(|d| d.cast::<ferroui_controls::ListBox>()).expect("the list of the inspector");
    assert!(list.items().count() > 4, "the inspector lists the instances of the trees ({})", list.items().count());
    owner.dispose();
}
