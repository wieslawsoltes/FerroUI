//! The child visuals of a visual, put at once: a child that stays keeps its parent and its root, and of all of them the list alone is sent
//! (docs/porting/desktop-performance.md, section 9.r8-frame-13). What is seen, what is drawn again for it and what the render thread knows is the same as where the
//! list is cleared and each child is put in again, which sends all of them and what is below them.

use super::super::compositor::WRITTEN_FOR_TESTS;
use super::super::server::ServerObjectId;
use super::*;
use crate::media::Color;
use crate::rendering::composition::{CompositionOptions, CompositionVisual, ICompositionObject};

struct Dice(u64);

impl Dice {
    fn below(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % below
    }
}

/// Puts `children` below `parent` in this order: at once, or as they are put into a list that is cleared first.
fn put(parent: &Rc<CompositionVisual>, children: &[Rc<CompositionVisual>], at_once: bool) {
    let list = parent.children();
    if at_once {
        return list.set_all(children.to_vec(), 0);
    }
    let before = list.items();
    if before.len() == children.len() && before.iter().zip(children).all(|(one, other)| Rc::ptr_eq(one, other)) {
        return;
    }
    list.clear();
    for child in children {
        if let Some(parent) = child.parent() {
            parent.children().remove(child);
        }
        list.add(child.clone());
    }
}

/// A frame: what is drawn, which places are drawn again, the children of both lists on the render thread, and the objects that were sent to it.
struct Shown {
    drawn: Vec<String>,
    places: Vec<String>,
    children: [Vec<usize>; 2],
    sent: Vec<ServerObjectId>,
    /// Whether the lists alone were changed, and each of them once.
    is_simple: bool,
}

const CHILDREN: usize = 14;

/// Two visuals whose children go to other places, from one to the other, out of both and back. Below each child are a visual with an opacity, one that clips, and one an adorner
/// in a layer above both follows.
struct Lists {
    s: CompositorCanvas,
    parents: [Rc<CompositionVisual>; 2],
    children: Vec<Rc<CompositionVisual>>,
    faded: Vec<Rc<CompositionVisual>>,
    clipping: Vec<Rc<CompositionVisual>>,
    colors: u32,
}

impl Lists {
    fn new() -> Lists {
        let options = CompositionOptions { use_region_dirty_rect_clipping: Some(true), ..Default::default() };
        let s = CompositorCanvas::with_options(Size::new(100.0, 100.0), Some(options), |_| {});
        // A frame draws each place that changed by itself, and nothing between two of them.
        s.render_interface.log().clip_regions_per_draw(true);
        s.render_interface.log().draw_rects_freely(true);
        // One of no size of its own shows what is in it.
        let container = || {
            let visual = s.compositor.create_container_visual();
            visual.set_clip_to_bounds(false);
            visual
        };
        let (top, parents, layer) = (container(), [container(), container()], container());
        for visual in [&parents[0], &parents[1], &layer] {
            top.children().add(visual.clone());
        }
        parents[1].set_offset(Vector3D::new(9.0, 4.0, 0.0));
        ElementComposition::set_element_child_visual(&s.canvas, Some(top));
        let mut lists = Lists { s, parents, children: Vec::new(), faded: Vec::new(), clipping: Vec::new(), colors: 0 };
        for index in 0..CHILDREN {
            let child = lists.colored((index * 37 % 70, index * 53 % 74), (26, 22));
            let faded = lists.s.compositor.create_container_visual();
            faded.set_opacity(0.5);
            faded.set_clip_to_bounds(false);
            faded.children().add(lists.colored((2, 2), (9, 9)));
            let clipping = lists.colored((12, 3), (10, 10));
            clipping.set_clip_to_bounds(true);
            let followed = lists.colored((4, 2), (14, 5));
            clipping.children().add(followed.clone());
            child.children().add(faded.clone());
            child.children().add(clipping.clone());
            let adorner = lists.colored((0, 0), (14, 2));
            adorner.set_adorned_visual(Some(followed));
            adorner.set_adorner_is_clipped(index % 2 == 0);
            layer.children().add(adorner);
            lists.children.push(child);
            lists.faded.push(faded);
            lists.clipping.push(clipping);
        }
        // The canvas gets a composition visual, which shows the two.
        lists.s.run_jobs();
        lists
    }

    fn colored(&mut self, (x, y): (usize, usize), (width, height): (usize, usize)) -> Rc<CompositionVisual> {
        let visual = self.s.compositor.create_solid_color_visual();
        self.colors += 1;
        visual.set_color(Color::from_uint32(0xFF10_0001 | self.colors << 4));
        visual.set_offset(Vector3D::new(x as f64, y as f64, 0.0));
        visual.set_size(Vector::new(width as f64, height as f64));
        (*visual).clone()
    }

    /// The children of a parent as the render thread has them. Each of them has it as its parent, and is in the window.
    fn on_the_server(&self, parent: &Rc<CompositionVisual>) -> Vec<usize> {
        let server = |visual: &Rc<CompositionVisual>| self.s.compositor.server().get::<ServerCompositionVisual>(visual.server()).expect("it was sent");
        let parent = server(parent);
        let list = parent.children().map(|children| children.list()).unwrap_or_default();
        for child in list.iter() {
            assert!(child.has_root() && child.parent().is_some_and(|one| Rc::ptr_eq(&one, &parent)));
        }
        list.iter().map(|child| self.children.iter().position(|one| Rc::ptr_eq(&server(one), child)).expect("one of the children")).collect()
    }

    fn frame(&self, is_simple: bool) -> Shown {
        self.s.events.reset();
        self.s.run_jobs();
        self.s.run_jobs();
        Shown {
            drawn: self.s.render_interface.log().take(),
            places: self.s.events.rects.take().iter().map(|rect| rect.to_string()).collect(),
            children: [0, 1].map(|list| self.on_the_server(&self.parents[list])),
            sent: WRITTEN_FOR_TESTS.take(),
            is_simple,
        }
    }
}

/// The frames of the history `seed`.
fn history(seed: u64, at_once: bool, frames: usize) -> Vec<Shown> {
    let lists = Lists::new();
    let mut dice = Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mut now: [Vec<usize>; 2] = [(0..CHILDREN / 2).collect(), (CHILDREN / 2..CHILDREN - 2).collect()];
    let put_list = |list: usize, now: &[usize]| {
        let children: Vec<_> = now.iter().map(|child| lists.children[*child].clone()).collect();
        put(&lists.parents[list], &children, at_once);
        // Each child that is in the list has it as its parent and is in the window.
        for child in &children {
            assert!(child.root().is_some() && child.parent().is_some_and(|parent| Rc::ptr_eq(&parent, &lists.parents[list])));
        }
    };
    (0..2).for_each(|list| put_list(list, &now[list]));
    WRITTEN_FOR_TESTS.take();
    let mut shown = vec![lists.frame(false)];
    for _ in 0..frames {
        // Mostly the lists are put once before a frame, and now and then again before it, in the same batch or in one of its own.
        let times = if dice.below(3) == 0 { 2 + dice.below(2) } else { 1 };
        for time in 0..times {
            for _ in 0..1 + dice.below(4) {
                let child = dice.below(CHILDREN);
                let to = dice.below(5);
                now.iter_mut().for_each(|list| list.retain(|one| *one != child));
                if let Some(list) = now.get_mut(to / 2) {
                    list.insert(dice.below(list.len() + 1), child);
                }
            }
            if dice.below(12) == 0 {
                now[0].reverse();
            }
            // Where one goes to the other list, that one is put first in one half of the cases, and the one it leaves in the other half.
            let first = dice.below(2);
            [first, 1 - first].into_iter().for_each(|list| put_list(list, &now[list]));
            if time + 1 < times && dice.below(2) == 0 {
                Dispatcher::ui_thread().run_jobs(None);
                lists.s.compositor.commit();
            }
        }
        let changes = if dice.below(2) == 0 { 0 } else { 1 + dice.below(3) };
        for _ in 0..changes {
            let (child, value) = (dice.below(CHILDREN), dice.below(8));
            match dice.below(5) {
                0 | 1 => lists.children[child].set_offset(Vector3D::new(value as f64 * 9.0, dice.below(9) as f64 * 8.0, 0.0)),
                2 => lists.faded[child].set_opacity(if value < 4 { 0.5 } else { 0.8 }),
                3 => lists.clipping[child].set_clip_to_bounds(value < 6),
                _ => lists.children[child].set_visible(value != 0),
            }
        }
        shown.push(lists.frame(times == 1 && changes == 0));
        assert_eq!(now, shown[shown.len() - 1].children, "history {seed}");
    }
    (0..2).for_each(|list| put_list(list, &[]));
    shown
}

/// Children in random orders that come, leave and go to the other list: each frame draws the same at the same places as one beside it where the lists are cleared and filled again,
/// and the render thread has the same children. What is sent is a part of what is sent there, in the same order.
#[test]
fn children_that_are_put_at_once_are_shown_as_those_of_a_list_that_is_filled_again() {
    let (mut sent, mut sent_again, mut drawn) = (0, 0, 0);
    for seed in 1..=40 {
        let (at_once, again) = (history(seed, true, 40), history(seed, false, 40));
        for (frame, (one, other)) in at_once.iter().zip(&again).enumerate() {
            assert_eq!(other.children, one.children, "history {seed}, frame {frame}");
            assert_eq!(other.places, one.places, "history {seed}, frame {frame}");
            assert_eq!(other.drawn, one.drawn, "history {seed}, frame {frame}");
            drawn += usize::from(!one.places.is_empty());
            if one.is_simple {
                let mut there = other.sent.iter();
                assert!(one.sent.iter().all(|object| there.any(|one| one == object)), "history {seed}, frame {frame}: {:?} and {:?}", one.sent, other.sent);
                (sent, sent_again) = (sent + one.sent.len(), sent_again + other.sent.len());
            }
        }
    }
    assert!(drawn > 1000, "{drawn} frames drew something");
    assert!(sent * 3 < sent_again, "{sent} objects were sent, {sent_again} where the lists are filled again");
}

/// A child that leaves and is put in again before the batch is sent has its parent again: the render thread is told of it as where the list is filled again, first of the child, then of
/// the list, and no place is drawn again. One that is put in again at another place, or in another list, is drawn at that one.
#[test]
fn a_child_that_leaves_and_comes_back_in_one_batch_is_drawn_again_where_it_goes() {
    for at_once in [true, false] {
        let lists = Lists::new();
        let of = |numbers: &[usize]| numbers.iter().map(|child| lists.children[*child].clone()).collect::<Vec<_>>();
        let [parent, other] = &lists.parents;
        put(parent, &of(&[0, 1, 2, 3]), at_once);
        put(other, &of(&[4]), at_once);
        lists.frame(true);

        put(parent, &of(&[0, 1, 3]), at_once);
        assert!(lists.children[2].parent().is_none() && lists.children[2].root().is_none());
        assert!(lists.faded[2].root().is_none() && lists.faded[2].parent().is_some());
        put(parent, &of(&[0, 1, 2, 3]), at_once);
        assert!(lists.children[2].parent().is_some() && lists.faded[2].root().is_some());
        let shown = lists.frame(true);
        assert!(shown.places.is_empty() && shown.children == [vec![0, 1, 2, 3], vec![4]], "{at_once}: {:?}", shown.places);
        let place = |id: ServerObjectId| shown.sent.iter().position(|one| *one == id).expect("it was sent");
        assert!(place(lists.children[2].server()) < place(ICompositionObject::server(&**parent.children())));
        assert!(!at_once || !shown.sent.contains(&lists.children[1].server()));

        put(parent, &of(&[0, 1, 3]), at_once);
        put(other, &of(&[2, 4]), at_once);
        let shown = lists.frame(true);
        assert!(!shown.places.is_empty() && shown.children == [vec![0, 1, 3], vec![2, 4]], "{at_once}: {:?}, {:?}, {:?}", shown.places, shown.children, shown.drawn);
        // The other list takes it before the one it leaves is put.
        put(parent, &of(&[2, 0, 1, 3]), at_once);
        assert!(!other.children().contains(&lists.children[2]));
        put(other, &of(&[4]), at_once);
        assert_eq!(lists.frame(true).children, [vec![2, 0, 1, 3], vec![4]]);
        WRITTEN_FOR_TESTS.take();
    }
}

/// Children that are put in, taken out and replaced one by one, as often as it may be before a batch: the render thread, which is told of one range of the list, has the list there is.
#[test]
fn a_list_that_is_changed_child_by_child_is_the_one_the_render_thread_has() {
    let lists = Lists::new();
    let list = lists.parents[0].children();
    let mut dice = Dice(77);
    let mut now: Vec<usize> = Vec::new();
    for round in 0..500 {
        for _ in 0..dice.below(6) {
            let (child, place) = (dice.below(CHILDREN), dice.below(now.len() + 1));
            match now.iter().position(|one| *one == child) {
                None if dice.below(3) == 0 && place < now.len() => {
                    list.set(place, lists.children[child].clone());
                    now[place] = child;
                }
                None => {
                    list.insert(place, lists.children[child].clone());
                    now.insert(place, child);
                }
                Some(at) => {
                    match dice.below(2) {
                        0 => list.remove_at(at),
                        _ => assert!(list.remove(&lists.children[child])),
                    }
                    now.remove(at);
                }
            }
        }
        if dice.below(40) == 0 {
            list.clear();
            now.clear();
        }
        if dice.below(4) == 0 {
            // The list as it is, put at once.
            now.reverse();
            list.set_all(now.iter().map(|child| lists.children[*child].clone()), 0);
        }
        assert_eq!(now, lists.frame(false).children[0], "round {round}");
    }
    list.clear();
}

/// A visual that is taken out of the tree and put in again in one change of the children, and one that goes to another visual, have composition visuals where they are now, and none that is
/// left has a parent or a root.
#[test]
fn a_visual_that_leaves_and_comes_back_has_its_composition_visual_in_the_list() {
    let s = CompositorCanvas::new();
    let layers: Vec<_> = (0..5).map(|index| TestBorder::layer(20.0 * index as f64, 10.0, 30.0, 30.0)).collect();
    let other = TestBorder::layer(200.0, 200.0, 100.0, 100.0);
    for layer in &layers {
        layer.add(&TestBorder::layer(1.0, 1.0, 5.0, 5.0));
        s.canvas.add(layer);
    }
    s.canvas.add(&other);
    s.run_jobs();
    let before: Vec<_> = layers.iter().map(|layer| own_visual(layer)).collect();

    s.canvas.visual_children().move_item(0, 3);
    s.canvas.remove(&layers[1]);
    s.canvas.visual_children().insert(0, layers[1].clone().upcast());
    s.canvas.remove(&layers[2]);
    other.add(&layers[2]);
    s.run_jobs();

    let shown = own_visual(&s.root).children().items();
    let order = [&layers[1], &layers[3], &layers[0], &layers[4], &other];
    assert_eq!(order.len(), shown.len());
    assert!(shown.iter().zip(order).all(|(one, layer)| Rc::ptr_eq(one, &own_visual(layer))));
    assert!(Rc::ptr_eq(&own_visual(&layers[2]), &own_visual(&other).children().items()[0]));
    for layer in &layers {
        assert!(own_visual(layer).root().is_some() && own_visual(layer).parent().is_some());
        assert!(own_visual(layer).children().items()[0].root().is_some());
    }
    for (one, layer) in before.iter().zip(&layers).filter(|(one, layer)| !Rc::ptr_eq(one, &own_visual(layer))) {
        assert!(one.parent().is_none() && one.root().is_none(), "{}", layer.bounds());
    }
    s.assert_hit_test_first(25.0, 15.0, None, Some(&layers[0]));
    s.assert_hit_test_first(95.0, 15.0, None, Some(&layers[4]));
    s.assert_hit_test_first(250.0, 230.0, None, Some(&layers[2]));
}
