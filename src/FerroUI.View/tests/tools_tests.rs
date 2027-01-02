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

#[cfg(feature = "hot-reload")]
#[test]
fn hot_reload_patches_nested_rsx_in_for_each_classes_tuples_negatives_enums_and_attached_props() {
    use crate::for_each;
    use ferroui_base::layout::HorizontalAlignment;
    use ferroui_base::Thickness;
    use ferroui_controls::Grid;

    let _seen = collect();
    let owner = Owner::new_root();
    let items = owner.with(|| signal(vec![1i32, 2i32]));
    let root = owner.with(|| {
        let items = items;
        let element: crate::Element = rsx! {
            Grid {
                TextBlock {
                    classes: "tag-a tag-b",
                    margin: (8.0, 4.0),
                    horizontal_alignment: HorizontalAlignment::Left,
                    grid_row: 0,
                    text: "RICH_A",
                }
                StackPanel {
                    {for_each(
                        move || items.get(),
                        |id| *id,
                        |_id| rsx! { TextBlock { text: "ITEM_A", opacity: 0.9 } },
                    )}
                }
            }
        };
        element.mount()
    });

    let grid = root.cast::<Grid>().unwrap();
    let grid_kids = grid.children().to_vec();
    let label = grid_kids[0].cast::<TextBlock>().unwrap();
    let list_panel = grid_kids[1].cast::<StackPanel>().unwrap();
    let item_0 = list_panel.children().to_vec()[0].cast::<TextBlock>().unwrap();
    let item_1 = list_panel.children().to_vec()[1].cast::<TextBlock>().unwrap();

    // Add a runtime-only class that hot reload must never strip.
    label.classes().add("runtime-keep");
    assert!(label.classes().contains("tag-a"));
    assert!(label.classes().contains("tag-b"));
    assert_eq!(label.margin(), Thickness::symmetric(8.0, 4.0));
    assert_eq!(label.horizontal_alignment(), HorizontalAlignment::Left);
    assert_eq!(Grid::get_row(&label), 0);

    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tools_tests.rs")).expect("source");
    let edited = source
        .replacen(&format!("classes: \"tag-{}\"", "a tag-b"), "classes: \"tag-b tag-c\"", 1)
        .replacen("margin: (8.0, 4.0),", "margin: (12.0, 6.0, 2.0, 1.0),", 1)
        .replacen(
            &format!("horizontal_alignment: HorizontalAlignment::{},", "Left"),
            "horizontal_alignment: HorizontalAlignment::Center,",
            1,
        )
        .replacen(&format!("grid_row: {},", 0), "grid_row: 2,", 1)
        .replacen(&format!("\"RICH_{}\"", "A"), "\"RICH_B\"", 1)
        .replacen(&format!("\"ITEM_{}\"", "A"), "\"ITEM_B\"", 1)
        .replacen("opacity: 0.9 }", "opacity: 0.5, width: 75.0 }", 1);

    let outcome = crate::hot::apply_source_with_outcome(file!(), &edited);
    assert!(!outcome.needs_rebuild, "{outcome:?}");
    assert!(outcome.error.is_none(), "{outcome:?}");

    assert!(!label.classes().contains("tag-a"));
    assert!(label.classes().contains("tag-b"));
    assert!(label.classes().contains("tag-c"));
    assert!(label.classes().contains("runtime-keep"), "runtime classes must survive hot reload");
    assert_eq!(label.margin(), Thickness::new(12.0, 6.0, 2.0, 1.0));
    assert_eq!(label.horizontal_alignment(), HorizontalAlignment::Center);
    assert_eq!(Grid::get_row(&label), 2);
    assert_eq!(label.text().as_deref(), Some("RICH_B"));

    // Both mounted `for_each` item TextBlocks kept identity and patched in place!
    let after_items = list_panel.children().to_vec();
    assert!(item_0.ptr_eq(&after_items[0].cast::<TextBlock>().unwrap()));
    assert!(item_1.ptr_eq(&after_items[1].cast::<TextBlock>().unwrap()));
    assert_eq!(item_0.text().as_deref(), Some("ITEM_B"));
    assert_eq!(item_1.text().as_deref(), Some("ITEM_B"));
    assert!((item_0.opacity() - 0.5).abs() < 1e-6);
    assert_eq!(item_0.width(), 75.0);
    assert_eq!(item_1.width(), 75.0);

    // Negative scalar literal on Thickness also patches cleanly in place.
    let neg_edited = source.replacen("margin: (8.0, 4.0),", "margin: -4.0,", 1);
    let neg_outcome = crate::hot::apply_source_with_outcome(file!(), &neg_edited);
    assert!(!neg_outcome.needs_rebuild, "{neg_outcome:?}");
    assert_eq!(label.margin(), Thickness::uniform(-4.0));

    crate::hot::apply_source(file!(), &source);
    assert!(label.classes().contains("tag-a"));
    assert!(!label.classes().contains("tag-c"));
    assert!(label.classes().contains("runtime-keep"));
    assert_eq!(label.margin(), Thickness::symmetric(8.0, 4.0));
    assert_eq!(item_0.text().as_deref(), Some("ITEM_A"));
    clear_diagnostics_handler();
    owner.dispose();
}

#[cfg(feature = "hot-reload")]
#[test]
fn hot_reload_patches_one_shot_styles_preserving_cascade_order_and_prevalidates_errors() {
    use crate::style;
    use ferroui_base::styling::{Setter, SetterValue, Style};

    let _seen = collect();
    let owner = Owner::new_root();
    let root = owner.with(|| {
        let element: crate::Element = rsx! {
            StackPanel {
                styles: [
                    style("TextBlock.os-accent")
                        .set(TextBlock::font_size_property(), 13.0)
                ],
                TextBlock { class: "os-accent", text: "OS_STYLE_A" }
            }
        };
        element.mount()
    });
    let panel = root.cast::<StackPanel>().unwrap();
    let label = panel.children().to_vec()[0].cast::<TextBlock>().unwrap();

    // Surround the RSX style with caller-owned styles to verify cascade order preservation.
    let before_style = style("TextBlock.before").build();
    let after_style = style("TextBlock.after").build();
    panel.styles().insert(0, before_style.clone());
    panel.styles().add(after_style.clone());
    assert_eq!(panel.styles().count(), 3);

    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tools_tests.rs")).expect("source");

    // 1. One-shot `styles: [...]` literal edit patches in place at index 1 (preserving cascade order).
    let style_edited = source.replacen(
        ".set(TextBlock::font_size_property(), 13.0)",
        ".set(TextBlock::font_size_property(), 21.0)",
        1,
    );
    let outcome = crate::hot::apply_source_with_outcome(file!(), &style_edited);
    assert!(!outcome.needs_rebuild, "{outcome:?}");
    assert!(outcome.error.is_none(), "{outcome:?}");
    let snap = panel.styles().snapshot();
    assert_eq!(snap.len(), 3);
    assert_eq!(
        snap[0].as_object().and_then(|o| o.downcast_ref::<Style>()).unwrap().to_display_string(),
        before_style.to_display_string()
    );
    assert_eq!(
        snap[2].as_object().and_then(|o| o.downcast_ref::<Style>()).unwrap().to_display_string(),
        after_style.to_display_string()
    );
    let mid = snap[1].as_object().and_then(|o| o.downcast_ref::<Style>()).unwrap();
    let setters = mid.setters().to_vec();
    let setter = setters[0].as_any().and_then(|v| v.downcast_ref::<Setter>()).unwrap();
    match setter.value() {
        Some(SetterValue::Value(v)) => assert_eq!(v.downcast_ref::<f64>(), Some(&21.0)),
        _ => panic!("expected updated one-shot font size setter value"),
    }

    // 2. Invalid selector is rejected cleanly before mutating styles (no panic).
    let bad_selector = source.replacen(
        &format!("style(\"TextBlock.{}\")", "os-accent"),
        "style(\":::invalid[[[\")",
        1,
    );
    let bad_sel_outcome = crate::hot::apply_source_with_outcome(file!(), &bad_selector);
    assert!(bad_sel_outcome.error.is_some(), "invalid selector must report error: {bad_sel_outcome:?}");
    assert_eq!(panel.styles().count(), 3);

    // 3. Pseudo-class in `class:` is rejected cleanly before mutating `Classes` (no panic).
    let bad_class = source.replacen(
        &format!("class: \"os-{}\"", "accent"),
        "class: \":pointerover\"",
        1,
    );
    let bad_cls_outcome = crate::hot::apply_source_with_outcome(file!(), &bad_class);
    assert!(bad_cls_outcome.error.is_some(), "pseudo-class must be rejected: {bad_cls_outcome:?}");
    assert!(label.classes().contains("os-accent"));

    // 4. Invalid brush string is rejected cleanly (no panic).
    let bad_brush = source.replacen(
        &format!("text: \"OS_STYLE_{}\"", "A"),
        "text: \"OS_STYLE_A\", background: \"#not-a-color\"",
        1,
    );
    let bad_brush_outcome = crate::hot::apply_source_with_outcome(file!(), &bad_brush);
    assert!(bad_brush_outcome.error.is_some(), "invalid brush must be rejected: {bad_brush_outcome:?}");

    crate::hot::apply_source(file!(), &source);
    clear_diagnostics_handler();
    owner.dispose();
}

#[cfg(feature = "hot-reload")]
#[test]
fn hot_reload_preserves_branch1_literals_across_branch2_and_enforces_multi_invocation_atomicity() {
    let _seen = collect();
    let owner = Owner::new_root();
    let root = owner.with(|| {
        stack_panel()
            .child(rerender(|| {
                let element: crate::Element = rsx! {
                    StackPanel {
                        spacing: 3.0,
                        TextBlock { text: "ATOM_A" }
                    }
                };
                element
            }))
            .child(rerender(|| {
                let element: crate::Element = rsx! {
                    TextBlock { text: "ATOM_B" }
                };
                element
            }))
            .into_element()
            .mount()
    });

    let outer = root.cast::<StackPanel>().unwrap();
    let panel_a = outer.children().to_vec()[0].cast::<StackPanel>().unwrap();
    let label_a = panel_a.children().to_vec()[0].cast::<TextBlock>().unwrap();
    let label_b = outer.children().to_vec()[1].cast::<TextBlock>().unwrap();
    assert_eq!(label_a.text().as_deref(), Some("ATOM_A"));
    assert_eq!(label_b.text().as_deref(), Some("ATOM_B"));

    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/tools_tests.rs")).expect("source");

    // Step 1 (Branch 1): edit ATOM_A -> ATOM_A_EDITED.
    let step1 = source.replacen(&format!("\"ATOM_{}\"", "A"), "\"ATOM_A_EDITED\"", 1);
    let out1 = crate::hot::apply_source_with_outcome(file!(), &step1);
    assert!(!out1.needs_rebuild, "{out1:?}");
    assert_eq!(label_a.text().as_deref(), Some("ATOM_A_EDITED"));

    // Step 2 (Branch 2): add `margin: 5.0` while keeping `ATOM_A_EDITED` -> must NOT snap back to `ATOM_A`!
    let step2 = step1.replacen("spacing: 3.0,", "spacing: 3.0, margin: 5.0,", 1);
    let out2 = crate::hot::apply_source_with_outcome(file!(), &step2);
    assert!(!out2.needs_rebuild, "{out2:?}");
    assert_eq!(label_a.text().as_deref(), Some("ATOM_A_EDITED"));
    assert_eq!(panel_a.margin(), ferroui_base::Thickness::uniform(5.0));

    // Step 3 (Multi-invocation atomicity): edit first invocation AND structurally break second ->
    // whole file apply must abort without partially mutating the first invocation!
    let step3 = step2
        .replacen("\"ATOM_A_EDITED\"", "\"ATOM_A_PARTIAL\"", 1)
        .replacen(
            &format!("TextBlock {{ text: \"ATOM_{}\" }}", "B"),
            "Button { text: \"ATOM_B\" }",
            1,
        );
    let out3 = crate::hot::apply_source_with_outcome(file!(), &step3);
    assert!(out3.needs_rebuild, "{out3:?}");
    assert_eq!(
        label_a.text().as_deref(),
        Some("ATOM_A_EDITED"),
        "partial invocation apply must not happen when another invocation needs rebuild"
    );

    crate::hot::apply_source(file!(), &source);
    assert_eq!(label_a.text().as_deref(), Some("ATOM_A"));
    assert_eq!(panel_a.margin(), ferroui_base::Thickness::uniform(0.0));
    clear_diagnostics_handler();
    owner.dispose();
}

