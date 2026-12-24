use crate::{Control, Panel};
use ferroui_base::{Ref, StyledElement, Visual};
use std::cell::RefCell;
use std::rc::Rc;

fn logical(children: &[&Ref<Control>]) -> Vec<Ref<StyledElement>> {
    children.iter().map(|c| (*c).clone().upcast()).collect()
}

fn visual(children: &[&Ref<Control>]) -> Vec<Ref<Visual>> {
    children.iter().map(|c| (*c).clone().upcast()).collect()
}

#[test]
fn adding_control_to_panel_should_set_child_controls_parent() {
    let panel = Panel::new();
    let child = Control::new();

    panel.children().add(&child);

    assert_eq!(child.parent().unwrap(), panel);
    assert_eq!(child.visual_parent().unwrap(), panel);
}

#[test]
fn removing_control_from_panel_should_clear_child_controls_parent() {
    let panel = Panel::new();
    let child = Control::new();

    panel.children().add(&child);
    panel.children().remove(&child);

    assert!(child.parent().is_none());
    assert!(child.visual_parent().is_none());
}

#[test]
fn clearing_panel_children_should_clear_child_controls_parent() {
    let panel = Panel::new();
    let child1 = Control::new();
    let child2 = Control::new();

    panel.children().add(&child1);
    panel.children().add(&child2);
    panel.children().clear();

    assert!(child1.parent().is_none());
    assert!(child1.visual_parent().is_none());
    assert!(child2.parent().is_none());
    assert!(child2.visual_parent().is_none());
}

#[test]
fn replacing_panel_children_should_clear_and_set_control_parent() {
    let panel = Panel::new();
    let child1 = Control::new();
    let child2 = Control::new();

    panel.children().add(&child1);
    panel.children().set(0, &child2);

    assert!(child1.parent().is_none());
    assert!(child1.visual_parent().is_none());
    assert_eq!(child2.parent().unwrap(), panel);
    assert_eq!(child2.visual_parent().unwrap(), panel);
}

#[test]
fn child_control_should_appear_in_panel_logical_and_visual_children() {
    let panel = Panel::new();
    let child = Control::new();

    panel.children().add(&child);

    assert_eq!(panel.children().to_vec(), vec![child.clone()]);
    assert_eq!(panel.logical_children().to_vec(), logical(&[&child]));
    assert_eq!(panel.visual_children().to_vec(), visual(&[&child]));
}

#[test]
fn removing_child_control_should_remove_from_panel_logical_and_visual_children() {
    let panel = Panel::new();
    let child = Control::new();

    panel.children().add(&child);
    panel.children().remove(&child);

    assert!(panel.children().is_empty());
    assert!(panel.logical_children().is_empty());
    assert!(panel.visual_children().is_empty());
}

/// Not from the reference: the panel removes a child at its index in the lists that mirror its
/// children, and reports each removal as the reference does (desktop-performance.md, 9.80).
#[test]
fn children_removed_one_at_a_time_and_as_a_range_leave_the_lists_in_step() {
    let panel = Panel::new();
    let children: Vec<Ref<Control>> = (0..6).map(|_| Control::new()).collect();
    panel.children().add_range(children.iter().cloned());
    let removals = Rc::new(RefCell::new(Vec::new()));
    let seen = removals.clone();
    panel.visual_children().add_collection_changed(Rc::new(move |e| {
        seen.borrow_mut().push((e.old_starting_index, e.old_items.len()));
    }));

    panel.children().remove_at(4);
    panel.children().remove(&children[1]);
    panel.children().remove_range(1, 2);

    let left = [&children[0], &children[5]];
    assert_eq!(panel.logical_children().to_vec(), logical(&left));
    assert_eq!(panel.visual_children().to_vec(), visual(&left));
    assert_eq!(*removals.borrow(), [(4, 1), (1, 1), (1, 2)]);
    assert!(children[4].parent().is_none() && children[4].visual_parent().is_none());
}

/// A list that does not have the children where the panel has them (a derived panel that keeps
/// a visual of its own in front of them) still loses the child, wherever it is.
#[test]
fn a_child_is_removed_from_a_list_that_has_it_at_another_index() {
    let panel = Panel::new();
    let children: Vec<Ref<Control>> = (0..3).map(|_| Control::new()).collect();
    panel.children().add_range(children.iter().cloned());
    let own = Control::new();
    panel.visual_children().insert(0, own.clone().upcast::<Visual>());

    panel.children().remove_at(1);
    panel.children().remove_at(1);

    assert_eq!(panel.logical_children().to_vec(), logical(&[&children[0]]));
    assert_eq!(panel.visual_children().to_vec(), visual(&[&own, &children[0]]));
}

#[test]
fn moving_panel_children_should_reoder_logical_and_visual_children() {
    let panel = Panel::new();
    let child1 = Control::new();
    let child2 = Control::new();

    panel.children().add(&child1);
    panel.children().add(&child2);
    panel.children().move_item(1, 0);

    assert_eq!(panel.logical_children().to_vec(), logical(&[&child2, &child1]));
    assert_eq!(panel.visual_children().to_vec(), visual(&[&child2, &child1]));
}

#[test]
fn adding_control_to_items_host_panel_should_not_affect_logical_children() {
    // The reference test uses a content control as the real parent; any
    // logical parent shows the same behaviour.
    let child = Control::new();
    let real_parent = Control::new();
    real_parent.logical_children().add(child.clone().upcast());
    let panel = Panel::new();
    panel.set_is_items_host(true);

    panel.children().add(&child);

    assert!(panel.logical_children().is_empty());
    assert_eq!(child.parent().unwrap(), real_parent);
    assert_eq!(child.visual_parent().unwrap(), panel);
}

#[test]
fn child_index_provider_reports_children_and_changes() {
    use ferroui_base::logical_tree::ChildIndexChangedAction;
    use std::cell::RefCell;
    use std::rc::Rc;

    let panel = Panel::new();
    let child1 = Control::new();
    let child2 = Control::new();
    let provider = panel.child_index_provider().unwrap();
    let actions = Rc::new(RefCell::new(Vec::new()));
    let recorded = actions.clone();
    let subscription = provider.child_index_changed(Rc::new(move |e| recorded.borrow_mut().push(e.action())));

    panel.children().add(&child1);
    panel.children().add(&child2);

    assert_eq!(provider.get_child_index(&child2), 1);
    assert_eq!(provider.try_get_total_count(), Some(2));
    assert_eq!(
        *actions.borrow(),
        vec![
            ChildIndexChangedAction::ChildIndexesReset,
            ChildIndexChangedAction::TotalCountChanged,
            ChildIndexChangedAction::ChildIndexesReset,
            ChildIndexChangedAction::TotalCountChanged,
        ]
    );

    subscription.dispose();
    panel.children().clear();
    assert_eq!(actions.borrow().len(), 4);
}

/// Section 9.89: a visual that draws nothing of its size is not drawn again when it is resized.
/// A panel, a border and a content presenter without a background, a border or a shadow draw
/// nothing; a shape draws its geometry. With something to draw as large as they are, they are
/// drawn again.
#[test]
fn a_visual_that_draws_nothing_of_its_size_is_not_drawn_again_when_it_is_resized() {
    use crate::presenters::ContentPresenter;
    use crate::shapes::{Polyline, Rectangle};
    use crate::test_support::{MarkingRenderer, TestRoot};
    use crate::{Border, Decorator, Grid, StackPanel};
    use ferroui_base::media::{Brushes, Points};
    use ferroui_base::{Point, Thickness};

    let _scope = crate::test_support::test_scope();
    let _app = crate::test_support_shapes::MockRenderInterfaceScope::install();

    let plain_panel = Grid::new();
    let filled_panel = Grid::new();
    filled_panel.set_background(Some(Brushes::white()));
    let plain_border = Border::new();
    let framed_border = Border::new();
    framed_border.set_border_brush(Some(Brushes::black()));
    framed_border.set_border_thickness(Thickness::uniform(1.0));
    let decorator = Decorator::new();
    let presenter = ContentPresenter::new();
    let rectangle = Rectangle::new();
    rectangle.set_fill(Some(Brushes::red()));
    rectangle.set_height(4.0);
    let polyline = Polyline::new();
    polyline.set_stroke(Some(Brushes::red()));
    polyline.set_points(Some(Points::from_items([Point::new(0.0, 0.0), Point::new(10.0, 5.0)])));

    let stack = StackPanel::new();
    let children: Vec<(&str, ferroui_base::Ref<Control>)> = vec![
        ("a panel without a background", plain_panel.upcast()),
        ("a panel with a background", filled_panel.upcast()),
        ("a border that draws nothing", plain_border.upcast()),
        ("a border with a border", framed_border.upcast()),
        ("a decorator", decorator.upcast()),
        ("a content presenter that draws nothing", presenter.upcast()),
        ("a rectangle", rectangle.upcast()),
        ("a polyline", polyline.upcast()),
    ];
    for (_, child) in &children {
        child.set_min_height(4.0);
        stack.children().add(child);
    }
    let host = Border::new();
    host.set_child(&stack);
    host.set_width(400.0);
    let root = TestRoot::with_child(&host);
    let renderer = Rc::new(MarkingRenderer::default());
    root.set_renderer(renderer.clone());
    root.execute_initial_layout_pass();
    for (_, child) in &children {
        let visual: &Visual = child;
        renderer.take(visual);
    }

    host.set_width(360.0);
    root.layout_manager().execute_layout_pass();
    let mut drawn_again = Vec::new();
    for (name, child) in &children {
        let visual: &Visual = child;
        assert_eq!(child.bounds().width, 360.0, "{name}");
        if renderer.take(visual).0 > 0 {
            drawn_again.push(*name);
        }
    }
    // The rectangle's geometry is made of its size: the shape is measured again for it, which
    // records it again (a layout invalidation, not one of the visual), and it is not in the list.
    assert_eq!(drawn_again, ["a panel with a background", "a border with a border"]);
}

// Not from the reference tests: a child is searched beside the one found last.
#[test]
fn a_child_is_found_wherever_it_is_after_every_change() {
    let panel = Panel::new();
    let children: Vec<Ref<Control>> = (0..60).map(|_| Control::new()).collect();
    panel.children().add_range(children.iter().cloned());
    let mut out: Vec<Ref<Control>> = Vec::new();

    let mut seed = 11u32;
    let mut random = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    };
    for step in 0..200 {
        if out.is_empty() || (random(3) > 0 && panel.children().count() > 1) {
            let child = panel.children().get(random(panel.children().count()));
            assert!(panel.children().remove(&child), "step {step}");
            assert!(!panel.children().remove(&child), "step {step}: a child that left is not found");
            out.push(child);
        } else {
            let child = out.swap_remove(random(out.len()));
            panel.children().insert(random(panel.children().count() + 1), child);
        }
        let expected = panel.children().to_vec();
        for child in &children {
            let place = expected.iter().position(|c| c == child);
            assert_eq!(panel.children().index_of(child), place, "step {step}");
        }
        assert_eq!(panel.logical_children().to_vec(), logical(&expected.iter().collect::<Vec<_>>()), "step {step}");
        assert_eq!(panel.visual_children().to_vec(), visual(&expected.iter().collect::<Vec<_>>()), "step {step}");
    }
}
