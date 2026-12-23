//! The order in which child visuals and items are painted, and where an item is.

use super::*;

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
