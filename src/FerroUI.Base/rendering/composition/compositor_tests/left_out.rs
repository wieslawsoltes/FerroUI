//! What is far outside a clip is not recorded until it comes near (`Visual::is_offscreen_in_clip`): it is drawn when it can be seen, whatever
//! brings it in, and nothing else is shown in its place. And the order in which child visuals and items are painted.

use super::*;

/// A viewport that clips to 100 x 200, and has a composition visual.
fn viewport(s: &CompositorCanvas) -> Ref<TestBorder> {
    let viewport = TestBorder::new();
    viewport.set_bounds(Rect::new(0.0, 0.0, 100.0, 200.0));
    viewport.set_clip_to_bounds(true);
    viewport.layer.set(true);
    s.canvas.add(&viewport);
    viewport
}

/// A visual that draws nothing itself.
fn panel(x: f64, y: f64, width: f64, height: f64) -> Ref<TestBorder> {
    let panel = TestBorder::new();
    panel.set_bounds(Rect::new(x, y, width, height));
    panel
}

/// A panel of 100 x 3000 with `count` rows of the same height, and the last of them.
fn long_panel(count: usize) -> (Ref<TestBorder>, Ref<TestBorder>) {
    let panel = panel(0.0, 0.0, 100.0, 3000.0);
    let step = 3000.0 / count as f64;
    let rows: Vec<_> = (0..count).map(|index| TestBorder::filled(0.0, index as f64 * step, 100.0, 9.0)).collect();
    rows.iter().for_each(|row| panel.add(row));
    (panel, rows[count - 1].clone())
}

/// A visual that moves in alone is drawn, also when it was looked at before and drew nothing.
#[test]
fn what_is_left_out_is_drawn_when_it_moves_in_alone() {
    let s = CompositorCanvas::new();
    let viewport = viewport(&s);
    let tile = panel(0.0, 0.0, 50.0, 50.0);
    viewport.add(&tile);
    s.run_jobs();
    tile.set_bounds(Rect::new(0.0, 2900.0, 50.0, 50.0));
    tile.set_background(Some(Brushes::red()));
    s.run_jobs();
    assert!(!tile.has_composition_item(), "it is far outside the clip");
    tile.set_bounds(Rect::new(0.0, 0.0, 50.0, 50.0));
    s.run_jobs();
    assert!(tile.has_composition_item(), "it is inside the clip");
}

/// The clip that leaves something out may end, and the one around it leave it out from then on: what moves between the two brings it in.
#[test]
fn what_another_clip_leaves_out_is_drawn_when_it_comes_near() {
    let s = CompositorCanvas::new();
    let viewport = viewport(&s);
    let mover = panel(0.0, 0.0, 100.0, 3000.0);
    let (list, last) = long_panel(60);
    list.set_bounds(Rect::new(0.0, 0.0, 100.0, 200.0));
    list.set_clip_to_bounds(true);
    mover.add(&list);
    viewport.add(&mover);
    s.run_jobs();
    assert!(!last.has_composition_item(), "the last row is far outside the clip of the list");
    list.set_clip_to_bounds(false);
    s.run_jobs();
    assert!(!last.has_composition_item(), "the last row is far outside the clip of the viewport");
    mover.set_bounds(Rect::new(0.0, -2850.0, 100.0, 3000.0));
    s.run_jobs();
    assert!(last.has_composition_item(), "the last row is at 100 of the viewport");
    s.assert_hit_test_first(5.0, 105.0, None, Some(&last));
}

/// What moves far outside is not shown where it was, also when it has another size there and so another drawing.
#[test]
fn what_moves_far_outside_is_not_shown_where_it_was() {
    for size in [50.0, 60.0] {
        let s = CompositorCanvas::new();
        let viewport = viewport(&s);
        let tile = TestBorder::filled(0.0, 0.0, 50.0, 50.0);
        let child = TestBorder::filled(5.0, 5.0, 20.0, 20.0);
        tile.add(&child);
        viewport.add(&tile);
        s.run_jobs();
        assert_eq!(2, server_items(&s, &viewport).len());
        tile.set_bounds(Rect::new(0.0, 5000.0, size, size));
        s.run_jobs();
        let items = server_items(&s, &viewport);
        let shown: Vec<_> = items.iter().map(|item| item.position(&items)).filter(|(_, y)| *y < 200.0).collect();
        assert_eq!(shown, [], "with the size {size}");
    }
}

/// What is under a visual that is far outside the clip and clips nothing itself may be inside: it is looked at where it is, when it is shown and
/// when it, or the one above it, is placed anew.
#[test]
fn a_child_inside_the_clip_is_drawn_when_its_parent_is_far_outside() {
    let s = CompositorCanvas::new();
    let viewport = viewport(&s);
    let world = panel(-5000.0, 0.0, 100.0, 100.0);
    let inside = TestBorder::filled(5010.0, 10.0, 20.0, 20.0);
    let outside = TestBorder::filled(7010.0, 40.0, 20.0, 20.0);
    let with_world = TestBorder::filled(10.0, 70.0, 20.0, 20.0);
    for child in [&inside, &outside, &with_world] {
        world.add(child);
    }
    viewport.add(&world);
    s.run_jobs();
    let drawn = || [&inside, &outside, &with_world].map(|child| child.has_composition_item());
    assert_eq!([true, false, false], drawn(), "the first is at 10, 10 of the viewport");
    s.assert_hit_test_first(15.0, 15.0, None, Some(&inside));
    // It leaves the bounds of its parent, which stays.
    with_world.set_bounds(Rect::new(5010.0, 70.0, 20.0, 20.0));
    s.run_jobs();
    assert_eq!([true, false, true], drawn());
    s.assert_hit_test_first(15.0, 75.0, None, Some(&with_world));
    // The parent moves farther away.
    world.set_bounds(Rect::new(-7000.0, 0.0, 100.0, 100.0));
    s.run_jobs();
    assert!(outside.has_composition_item());
    s.assert_hit_test_first(15.0, 45.0, None, Some(&outside));
    s.assert_hit_test(15.0, 15.0, None, &[]);
}

/// A child is not cut by the clip of its parent any more, or is outside the bounds of its parent when that gets smaller.
#[test]
fn a_child_inside_the_clip_is_drawn_when_its_parent_does_not_hold_it_any_more() {
    for way in ["clip", "size"] {
        let s = CompositorCanvas::new();
        let viewport = viewport(&s);
        let world = if way == "clip" { panel(-5000.0, 0.0, 100.0, 100.0) } else { panel(-15000.0, 0.0, 6000.0, 100.0) };
        world.set_clip_to_bounds(way == "clip");
        let child = TestBorder::filled(5010.0, 10.0, 20.0, 20.0);
        world.add(&child);
        viewport.add(&world);
        s.run_jobs();
        assert!(!child.has_composition_item(), "{way}: it is far outside, or cut");
        match way {
            "clip" => world.set_clip_to_bounds(false),
            _ => world.set_bounds(Rect::new(-5000.0, 0.0, 100.0, 100.0)),
        }
        s.run_jobs();
        assert!(child.has_composition_item(), "{way}: the child is at 10, 10 of the viewport");
        s.assert_hit_test_first(15.0, 15.0, None, Some(&child));
    }
}

/// A visual with a composition visual and one without that change places are drawn in the other order, though neither changed itself, and what
/// they did not pass is not drawn again.
#[test]
fn a_child_visual_and_an_item_that_change_places_are_drawn_again() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let item = TestBorder::filled(40.0, 60.0, 20.0, 10.0);
    let layer = TestBorder::layer(40.0, 60.0, 20.0, 10.0);
    layer.set_background(Some(Brushes::blue()));
    let other = TestBorder::filled(400.0, 600.0, 20.0, 10.0);
    other.set_background(Some(Brushes::green()));
    for border in [&item, &layer, &other] {
        s.canvas.add(border);
    }
    log.clear();
    s.run_jobs();
    assert_eq!(vec!["Red", "Blue", "Green"], drawn(&log));
    for (from, to, order, first) in [(0, 1, ["Blue", "Red"], &item), (1, 0, ["Red", "Blue"], &layer)] {
        log.clear();
        s.canvas.visual_children().move_item(from, to);
        s.assert_hit_test_first(45.0, 65.0, None, Some(first));
        assert_eq!(order.to_vec(), drawn(&log), "from {from} to {to}");
    }
}

/// As many items are before the child visual as were, and one of them is another one, which was after it.
#[test]
fn an_item_that_passes_a_child_visual_among_as_many_items_is_drawn_again() {
    let s = CompositorCanvas::new();
    let log = s.render_interface.log().clone();
    let first = TestBorder::filled(400.0, 600.0, 20.0, 10.0);
    let layer = TestBorder::layer(40.0, 60.0, 20.0, 10.0);
    layer.set_background(Some(Brushes::blue()));
    let item = TestBorder::filled(40.0, 60.0, 20.0, 10.0);
    let last = TestBorder::filled(200.0, 300.0, 20.0, 10.0);
    last.set_background(Some(Brushes::green()));
    for border in [&first, &layer, &item, &last] {
        s.canvas.add(border);
    }
    s.run_jobs();
    s.assert_hit_test_first(45.0, 65.0, None, Some(&item));
    log.clear();
    s.canvas.visual_children().remove(&first.clone().upcast());
    s.canvas.visual_children().move_item(1, 0);
    s.assert_hit_test_first(45.0, 65.0, None, Some(&layer));
    assert_eq!(vec!["Red", "Blue"], drawn(&log));
}

/// Where an item is in the composition visual that shows it is what `ServerDrawItem::offset` says, however many clips of other items are around it.
#[test]
fn the_offset_of_an_item_is_the_one_in_the_composition_visual_that_shows_it() {
    let s = CompositorCanvas::new();
    let clip = |x, y| {
        let border = TestBorder::filled(x, y, 60.0, 60.0);
        border.set_clip_to_bounds(true);
        border
    };
    let (outer, middle) = (clip(30.0, 50.0), clip(5.0, 2.0));
    let inner = TestBorder::filled(3.0, 4.0, 10.0, 10.0);
    middle.add(&inner);
    outer.add(&middle);
    s.canvas.add(&outer);
    s.run_jobs();
    let offsets = || server_items(&s, &s.root).iter().map(|item| item.offset()).collect::<Vec<_>>();
    assert_eq!(vec![(30.0, 50.0), (35.0, 52.0), (38.0, 56.0)], offsets());
    outer.set_bounds(Rect::new(40.0, 50.0, 60.0, 60.0));
    s.run_jobs();
    assert_eq!(vec![(40.0, 50.0), (45.0, 52.0), (48.0, 56.0)], offsets());
}

/// One that is left out for itself below one that is left out is listed once, however often either changes, and comes in with it or without.
#[test]
fn what_is_left_out_below_something_left_out_is_listed_once() {
    let s = CompositorCanvas::new();
    let viewport = viewport(&s);
    let world = panel(0.0, 5000.0, 100.0, 100.0);
    let beside = TestBorder::filled(0.0, 3000.0, 20.0, 20.0);
    let within = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    world.add(&beside);
    world.add(&within);
    viewport.add(&world);
    s.run_jobs();
    let listed = || s.renderer.left_out_count();
    assert_eq!(2, listed(), "the one above, and the one beside it");
    for step in 0..6 {
        world.set_bounds(Rect::new(0.0, 5000.0 + f64::from(step), 100.0, 100.0));
        beside.set_bounds(Rect::new(0.0, 3000.0 + f64::from(step), 20.0, 20.0));
        beside.invalidate_visual();
        world.invalidate_visual();
        s.run_jobs();
        assert_eq!(2, listed(), "step {step}");
    }
    world.set_bounds(Rect::new(0.0, 50.0, 100.0, 100.0));
    s.run_jobs();
    assert_eq!([false, true], [&beside, &within].map(|child| child.has_composition_item()));
    assert_eq!(1, listed(), "the one beside it is still far outside");
    world.set_bounds(Rect::new(0.0, -2950.0, 100.0, 100.0));
    s.run_jobs();
    assert!(beside.has_composition_item(), "it is at 55 of the viewport");
    assert_eq!(0, listed());
}
