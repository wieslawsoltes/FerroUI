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

/// What is far outside a clip is drawn, in the next frame, when something else than the layout brings it in: a transform, a clip that ends, a
/// composition visual that is given out and may be shown elsewhere.
#[test]
fn what_is_left_out_is_drawn_when_it_can_be_seen_without_a_layout() {
    let move_up = |visual: &Ref<TestBorder>| {
        let up = Matrix::create_translation(0.0, -2900.0);
        visual.set_render_transform(Some(Rc::new(crate::media::immutable::ImmutableTransform::new(up))));
    };
    let mut missed = Vec::new();
    // Without a composition visual of the panel, and with one for the number of its children.
    for count in [20, 60] {
        for way in ["transform", "transform of a row", "translation", "clip", "given out"] {
            let s = CompositorCanvas::new();
            let viewport = viewport(&s);
            let (panel, last) = long_panel(count);
            viewport.add(&panel);
            s.run_jobs();
            assert!(!last.has_composition_item(), "the last row is far outside the clip");
            match way {
                "transform" => move_up(&panel),
                "transform of a row" => move_up(&last),
                "translation" => panel.set_translation(Vector3D::new(0.0, -2900.0, 0.0)),
                "clip" => viewport.set_clip_to_bounds(false),
                _ => assert!(panel.composition_visual().is_some()),
            }
            s.run_jobs();
            let is_drawn = last.has_composition_item()
                || last.own_composition_visual().is_some_and(|visual| visual.draw_list().is_some());
            if !is_drawn {
                missed.push((count, way));
            }
        }
    }
    assert_eq!(missed, [], "the last row is still not drawn");
}

/// What is at the far end of a wide panel is at its near end when the panel is mirrored.
#[test]
fn what_is_left_out_is_drawn_when_a_panel_is_mirrored() {
    let s = CompositorCanvas::new();
    let viewport = viewport(&s);
    let wide = panel(0.0, 0.0, 3000.0, 100.0);
    let last = TestBorder::filled(2950.0, 10.0, 40.0, 40.0);
    wide.add(&last);
    viewport.add(&wide);
    s.run_jobs();
    assert!(!last.has_composition_item(), "it is far outside the clip");
    wide.set_has_mirror_transform(true);
    s.run_jobs();
    assert!(last.has_composition_item(), "it is at 10, 10 of the viewport");
    s.assert_hit_test_first(15.0, 15.0, None, Some(&last));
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

/// One that is left out and gets a composition visual is drawn with what is below it.
#[test]
fn what_is_below_one_left_out_is_drawn_when_that_gets_a_composition_visual() {
    let s = CompositorCanvas::new();
    let viewport = viewport(&s);
    let world = panel(0.0, 0.0, 100.0, 3000.0);
    let tile = TestBorder::filled(0.0, 2900.0, 100.0, 50.0);
    let child = TestBorder::filled(10.0, 10.0, 20.0, 20.0);
    tile.add(&child);
    world.add(&tile);
    viewport.add(&world);
    s.run_jobs();
    assert!(!tile.has_composition_item() && !child.has_composition_item());
    tile.set_opacity(0.5);
    tile.invalidate_visual();
    s.run_jobs();
    world.set_bounds(Rect::new(0.0, -2850.0, 100.0, 3000.0));
    s.run_jobs();
    assert!(tile.has_composition_visual());
    assert!(child.has_composition_item(), "the child is at 10, 60 of the viewport");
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

/// A composition visual that is given out may be moved by the render thread, of which nothing is heard here: all that is below it is recorded, once,
/// and what comes below it later is, too. The renderer is told of it when it is given out for the first time, and never of what the layout moves.
#[test]
fn nothing_is_left_out_below_a_composition_visual_that_was_given_out() {
    let s = CompositorCanvas::new();
    let viewport = viewport(&s);
    let (panel, last) = long_panel(60);
    viewport.add(&panel);
    s.run_jobs();
    let told = || s.renderer.given_out_count.get();
    for step in 1..5 {
        panel.set_bounds(Rect::new(0.0, -f64::from(step), 100.0, 3000.0));
        s.run_jobs();
    }
    assert!(!last.has_composition_item());
    assert_eq!((0, true), (told(), s.renderer.left_out_count() > 0), "the layout moved it");
    let given_out = panel.composition_visual().expect("a composition visual");
    s.run_jobs();
    assert_eq!((1, 0), (told(), s.renderer.left_out_count()));
    let rows = || panel.visual_children().snapshot().iter().filter(|row| row.has_composition_item()).count();
    assert_eq!(60, rows());
    // What it is moved by is not the layout: the last row is hit where it is shown.
    given_out.set_offset(Vector3D::new(0.0, -2900.0, 0.0));
    s.assert_hit_test_first(5.0, 55.0, None, Some(&last));
    let below = TestBorder::filled(0.0, 5000.0, 100.0, 9.0);
    panel.add(&below);
    for _ in 0..3 {
        assert!(panel.composition_visual().is_some());
        s.run_jobs();
    }
    assert!(below.has_composition_item());
    assert_eq!((1, 0), (told(), s.renderer.left_out_count()));
}

/// What only its own clip cuts stays left out when a viewport is given out or gets a transform: it moves with that clip. And a panel that is shown
/// where the layout put it, with another opacity, brings nothing in.
#[test]
fn what_stays_outside_the_clip_stays_left_out() {
    for way in ["given out", "transform", "opacity"] {
        let s = CompositorCanvas::new();
        let viewport = viewport(&s);
        let (panel, last) = long_panel(60);
        viewport.add(&panel);
        s.run_jobs();
        let left_out = s.renderer.left_out_count();
        assert!(left_out > 40);
        match way {
            "given out" => assert!(viewport.composition_visual().is_some()),
            "transform" => {
                let aside = Matrix::create_translation(20.0, 0.0);
                viewport.set_render_transform(Some(Rc::new(crate::media::immutable::ImmutableTransform::new(aside))));
            }
            _ => panel.set_opacity(0.5),
        }
        s.run_jobs();
        assert!(!last.has_composition_item(), "{way}");
        assert_eq!((left_out, 0), (s.renderer.left_out_count(), s.renderer.given_out_count.get()), "{way}");
    }
}

/// A visual below one that is left out has a transform that brings it alone into view.
#[test]
fn a_child_with_a_transform_is_drawn_though_its_parent_is_left_out() {
    let s = CompositorCanvas::new();
    let viewport = viewport(&s);
    let world = panel(0.0, 2900.0, 100.0, 100.0);
    let (mover, other) = (TestBorder::filled(10.0, 10.0, 20.0, 20.0), TestBorder::filled(40.0, 10.0, 20.0, 20.0));
    let inner = TestBorder::filled(5.0, 5.0, 10.0, 10.0);
    mover.add(&inner);
    world.add(&mover);
    world.add(&other);
    viewport.add(&world);
    s.run_jobs();
    let up = Matrix::create_translation(0.0, -2900.0);
    mover.set_render_transform(Some(Rc::new(crate::media::immutable::ImmutableTransform::new(up))));
    s.assert_hit_test_first(12.0, 12.0, None, Some(&mover));
    assert!(mover.own_composition_visual().is_some_and(|visual| visual.draw_list().is_some()));
    assert!(inner.has_composition_item(), "it is at 15, 15 of the viewport");
    assert!(!other.has_composition_item(), "it is still far outside");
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

/// A panel of `rows` rows, each a visual without a composition visual, which draws, and one with a composition visual over a part of it.
fn mixed_rows(rows: usize) -> (Ref<TestBorder>, Vec<[Ref<TestBorder>; 2]>) {
    let panel = panel(0.0, 0.0, 200.0, rows as f64 * 10.0);
    let rows = (0..rows).map(|index| {
        let y = index as f64 * 10.0;
        let row = [TestBorder::filled(0.0, y, 90.0, 9.0), TestBorder::layer(50.0, y, 90.0, 9.0)];
        row.iter().for_each(|part| panel.add(part));
        row
    });
    let rows = rows.collect();
    (panel, rows)
}

/// The items between child visuals that nothing is drawn of are looked through once, however many child visuals there are.
#[test]
fn the_items_between_child_visuals_that_are_left_are_one_range() {
    for count in [40, 90] {
        let s = CompositorCanvas::new();
        let (panel, rows) = mixed_rows(count);
        s.canvas.add(&panel);
        s.run_jobs();
        let log = s.render_interface.log().clone();
        for (at, part, drawn_now) in [(count / 2, 1, ["Red", "Blue"]), (count / 2, 0, ["Green", "Blue"]), (count - 1, 0, ["Green", "Red"])] {
            let brush = if part == 1 { Brushes::blue() } else { Brushes::green() };
            rows[at][part].set_background(Some(brush));
            super::super::server::take_item_ranges_drawn();
            log.clear();
            s.run_jobs();
            // Before the child visual of the row and after it, each with those next to it, and after the last one.
            let ranges = super::super::server::take_item_ranges_drawn();
            assert!((1..=5).contains(&ranges), "{count} rows, row {at}: {ranges} ranges");
            assert_eq!(drawn_now.to_vec(), rectangles(&log), "{count} rows, row {at}");
        }
    }
}

/// Whatever changes, moves, comes and goes among many items and child visuals that lie over each other: each frame draws what it draws where every
/// child visual is visited, in the same order.
#[test]
fn items_between_child_visuals_that_are_left_are_drawn_as_where_none_is_left() {
    let frames = |without_tables: bool| {
        super::super::server::set_without_children_tables(without_tables);
        let s = CompositorCanvas::new();
        let log = s.render_interface.log().clone();
        let holder = TestBorder::layer(20.0, 10.0, 900.0, 800.0);
        holder.set_clip_to_bounds(true);
        s.canvas.add(&holder);
        let mut random = Xorshift(0x2545_F491_4F6C_DD1D);
        let part = |random: &mut Xorshift| {
            let bounds = random.rect();
            let part = TestBorder::filled(bounds.x, bounds.y, bounds.width, bounds.height);
            part.layer.set(random.next(3) != 0);
            // Some of the items clip what is below them.
            part.set_clip_to_bounds(random.next(4) == 0);
            if random.next(4) == 0 {
                part.add(&TestBorder::filled(3.0, 3.0, 40.0, 40.0));
            }
            part
        };
        let mut parts: Vec<_> = (0..150).map(|_| part(&mut random)).collect();
        parts.iter().for_each(|part| holder.add(part));
        s.run_jobs();
        let brushes = [Brushes::red(), Brushes::blue(), Brushes::green(), Brushes::yellow()];
        let mut frames = Vec::new();
        super::super::server::take_item_ranges_drawn();
        for _ in 0..200 {
            log.clear();
            for _ in 0..1 + random.next(3) {
                let at = random.next(parts.len());
                match random.next(6) {
                    0 | 1 => parts[at].set_bounds(random.rect()),
                    2 | 3 => parts[at].set_background(Some(brushes[random.next(brushes.len())].clone())),
                    4 => {
                        let one = part(&mut random);
                        holder.add(&one);
                        parts.push(one);
                    }
                    _ => holder.remove(&parts.remove(at)),
                }
            }
            s.run_jobs();
            // What is drawn, and where: how often the canvas is told a place is not of interest.
            let mut place = String::new();
            let mut drawn = Vec::new();
            for entry in log.take() {
                if entry.starts_with("SetTransform ") {
                    place = entry;
                } else if entry.starts_with("Pop") {
                    drawn.push(entry);
                } else {
                    drawn.push(format!("{entry} {place}"));
                }
            }
            frames.push(drawn);
        }
        super::super::server::set_without_children_tables(false);
        (frames, super::super::server::take_item_ranges_drawn())
    };
    let ((now, ranges), (all, all_ranges)) = (frames(false), frames(true));
    for (frame, (now, all)) in now.iter().zip(&all).enumerate() {
        assert_eq!(all, now, "frame {frame}");
    }
    assert!(ranges * 2 < all_ranges, "{ranges} ranges, and {all_ranges} where every child visual is visited");
}

/// A tick in which nothing changed walks no tree, and one that brings a change or a move walks it once.
#[test]
fn a_tick_that_changed_nothing_walks_no_tree() {
    use super::super::server::take_update_walks;
    let s = CompositorCanvas::new();
    let (panel, rows) = mixed_rows(5);
    s.canvas.add(&panel);
    s.run_jobs();
    s.run_jobs();
    take_update_walks();
    for _ in 0..10 {
        s.run_jobs();
    }
    assert_eq!(0, take_update_walks());
    let log = s.render_interface.log().clone();
    let changes: [(&str, &dyn Fn()); 5] = [
        ("a drawing", &|| rows[1][0].set_background(Some(Brushes::blue()))),
        ("the drawing of a child visual", &|| rows[1][1].set_background(Some(Brushes::green()))),
        ("a place", &|| rows[2][1].set_bounds(Rect::new(60.0, 20.0, 90.0, 9.0))),
        ("an opacity", &|| rows[3][1].set_opacity(0.5)),
        ("one less", &|| panel.remove(&rows[4][0])),
    ];
    for (name, change) in changes {
        log.clear();
        change();
        s.run_jobs();
        assert_eq!(1, take_update_walks(), "{name}");
        assert!(!log.take().is_empty(), "{name} is drawn");
        s.run_jobs();
        assert_eq!(0, take_update_walks(), "after {name}");
    }
}
