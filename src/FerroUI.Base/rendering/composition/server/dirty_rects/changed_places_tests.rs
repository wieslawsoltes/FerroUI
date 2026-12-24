use super::super::test_mocks::{MockDrawingContext, MockRenderInterface};
use super::*;

const WIDTH: usize = 200;
const HEIGHT: usize = 137;
const BOUNDS: LtrbRect = LtrbRect::new(0.0, 0.0, WIDTH as f64, HEIGHT as f64);

fn tracker() -> ChangedPlaces {
    let tracker = ChangedPlaces::new(&MockRenderInterface::default());
    tracker.initialize(BOUNDS);
    tracker
}

fn rects(tracker: &ChangedPlaces) -> Vec<LtrbRect> {
    let mut rects = vec![LtrbRect::new(1.0, 2.0, 3.0, 4.0)];
    tracker.separate_rects(&mut rects);
    rects
}

/// The pixels the frame has to draw for `rect`, which is inside the surface: whole ones, and one more on each side. None for one of no size.
fn grown(rect: LtrbRect) -> LtrbRect {
    if rect.is_zero_size() {
        return LtrbRect::default();
    }
    LtrbRect::new(rect.left.floor() - 1.0, rect.top.floor() - 1.0, rect.right.ceil() + 1.0, rect.bottom.ceil() + 1.0)
        .intersect_or_empty(BOUNDS)
}

fn paint(picture: &mut [bool], rect: LtrbRect) {
    for y in rect.top as usize..rect.bottom as usize {
        picture[y * WIDTH..][rect.left as usize..rect.right as usize].fill(true);
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, below: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % below
    }

    /// A rectangle that may reach out of the surface, or be outside of it, with sides up to `most`.
    fn rect(&mut self, most: u64) -> LtrbRect {
        let left = self.below(4 * 240) as f64 / 4.0 - 20.0;
        let top = self.below(4 * 180) as f64 / 4.0 - 20.0;
        let (width, height) = (1 + self.below(4 * most), 1 + self.below(4 * most));
        LtrbRect::new(left, top, left + width as f64 / 4.0, top + height as f64 / 4.0)
    }
}

/// Whatever changes and whatever the limits are, what changed is in the rectangles, which are of
/// whole pixels, inside the surface and no more than there may be.
#[test]
fn the_rectangles_hold_what_changed_of_any_frame() {
    let mut random = Random(11);
    let tracker = tracker();
    for frame in 0..2000 {
        tracker.initialize(BOUNDS);
        assert!(tracker.is_empty());
        let most = 1 + random.below(40) as usize;
        let clean_for_changed = if random.below(2) == 0 { f64::INFINITY } else { random.below(5) as f64 };
        tracker.limit_rects(most, random.below(3000) as f64, clean_for_changed);
        let mut changed = vec![false; WIDTH * HEIGHT];
        let side = 1 + random.below(60);
        let count = random.below(40);
        let later = random.below(4) == 0;
        for _ in 0..count {
            let rect = random.rect(side);
            tracker.add_rect(rect);
            paint(&mut changed, grown(rect.intersect_or_empty(BOUNDS)));
        }
        tracker.finalize_frame(BOUNDS);
        if later {
            let rect = random.rect(60);
            tracker.include(rect, BOUNDS);
            paint(&mut changed, grown(rect.intersect_or_empty(BOUNDS)));
        }

        let rects = rects(&tracker);
        let mut drawn = vec![false; WIDTH * HEIGHT];
        for rect in &rects {
            assert_eq!(*rect, rect.intersect_or_empty(BOUNDS), "frame {frame}");
            assert_eq!([rect.left, rect.top, rect.right, rect.bottom].map(f64::fract), [0.0; 4], "frame {frame}");
            assert!(tracker.intersects(*rect));
            paint(&mut drawn, *rect);
        }
        assert!(rects.len() <= most, "frame {frame}: {} of {most}", rects.len());
        let left_out = (0..drawn.len()).find(|&at| changed[at] && !drawn[at]);
        assert_eq!(None, left_out.map(|at| (at % WIDTH, at / WIDTH)), "frame {frame}: {rects:?}");
        assert_eq!(changed.contains(&true), !tracker.is_empty(), "frame {frame}");
        let all = rects.iter().copied().reduce(|all, rect| all.union(rect)).unwrap_or_default();
        assert_eq!(all, tracker.combined_rect(), "frame {frame}");
    }
}

/// One change is drawn as the rectangle it is, however many cells it reaches into.
#[test]
fn one_change_is_its_own_rectangle() {
    let mut random = Random(5);
    let tracker = tracker();
    for _ in 0..2000 {
        let rect = random.rect(90);
        tracker.initialize(BOUNDS);
        tracker.limit_rects(16, 0.0, 0.0);
        tracker.add_rect(rect);
        tracker.finalize_frame(BOUNDS);
        let clipped = rect.intersect_or_empty(BOUNDS);
        let expected = if clipped.is_zero_size() { Vec::new() } else { vec![grown(clipped)] };
        assert_eq!(expected, rects(&tracker), "{rect:?}");
    }
}

/// Changes that lie across cells keep their rectangles where others are not much farther away than
/// two of them may be to become one: the parts in the cells are put together first, and not with
/// parts of the next change.
#[test]
fn changes_across_cells_keep_their_rectangles() {
    let bounds = LtrbRect::new(0.0, 0.0, 1000.0, 1000.0);
    let tracker = tracker();
    tracker.initialize(bounds);
    // 40 pixels each, 210 between them: two in a row have 8,400 between them.
    tracker.limit_rects(64, 7500.0, f64::INFINITY);
    let at = |index: usize| {
        let (left, top) = ((index % 4) as f64 * 250.0, (index / 4) as f64 * 250.0 + 100.0);
        LtrbRect::new(left, top, left + 40.0, top + 40.0)
    };
    (0..16).for_each(|index| tracker.add_rect(at(index)));
    tracker.finalize_frame(bounds);
    let expected: Vec<_> = (0..16).map(|index| at(index).inflate(Thickness::uniform(1.0)).intersect_or_empty(bounds)).collect();
    assert_eq!(expected, rects(&tracker));
}

/// Many small places are drawn without what lies between them, and as fewer rectangles where
/// there may be no more: those with the least between them become one.
#[test]
fn many_small_places_are_not_the_area_around_them() {
    let bounds = LtrbRect::new(0.0, 0.0, 2560.0, 1640.0);
    let platform = MockRenderInterface::default();
    let tracker = ChangedPlaces::new(&platform);
    // An eighth of the tiles of a wall, 10 by 8 pixels each: every eighth column, 96 pixels apart.
    let columns = |tracker: &ChangedPlaces| {
        tracker.initialize(bounds);
        for row in 0..20 {
            for column in 0..25 {
                let (left, top) = (f64::from(column) * 96.0, 48.0 + f64::from(row) * 10.0);
                tracker.add_rect(LtrbRect::new(left, top, left + 10.0, top + 8.0));
            }
        }
        tracker.finalize_frame(bounds);
        rects(tracker)
    };
    tracker.limit_rects(256, 400.0, f64::INFINITY);
    let expected: Vec<_> = (0..25)
        .map(|column| LtrbRect::new(f64::from(column) * 96.0 - 1.0, 47.0, f64::from(column) * 96.0 + 11.0, 247.0))
        .map(|rect| rect.intersect_or_empty(bounds))
        .collect();
    assert_eq!(expected, columns(&tracker));

    // No more than sixteen: no more columns are joined with the next than have to be.
    tracker.limit_rects(16, 400.0, f64::INFINITY);
    let joined = columns(&tracker);
    assert_eq!(16, joined.len(), "{joined:?}");
    assert!(joined.iter().all(|rect| (rect.top, rect.bottom) == (47.0, 247.0)), "{joined:?}");

    // Two that fill what is around them are it, and one that is all but the surface is the surface.
    tracker.initialize(bounds);
    tracker.add_rect(LtrbRect::new(0.0, 0.0, 2560.0, 800.0));
    tracker.add_rect(LtrbRect::new(0.0, 830.0, 2560.0, 1640.0));
    tracker.finalize_frame(bounds);
    assert_eq!(vec![bounds], rects(&tracker));
}

/// A rectangle with a member that is no number says nothing of what changed: all of it is drawn.
#[test]
fn a_rectangle_that_is_none_is_the_surface() {
    let tracker = tracker();
    tracker.limit_rects(16, 100.0, 3.0);
    tracker.add_rect(LtrbRect::new(1.0, 1.0, 5.0, 5.0));
    tracker.add_rect(LtrbRect::new(f64::NAN, 0.0, 10.0, 10.0));
    tracker.add_rect(LtrbRect::new(50.0, 50.0, 60.0, 60.0));
    assert!(!tracker.is_empty());
    tracker.finalize_frame(BOUNDS);
    assert_eq!(vec![BOUNDS], rects(&tracker));
    // The next frame knows nothing of it.
    tracker.initialize(BOUNDS);
    assert!(tracker.is_empty());
    tracker.add_rect(LtrbRect::new(1.0, 1.0, 5.0, 5.0));
    tracker.finalize_frame(BOUNDS);
    assert_eq!(vec![LtrbRect::new(0.0, 0.0, 6.0, 6.0)], rects(&tracker));

    // A surface of no size has nothing to draw, and one of another size begins anew.
    tracker.initialize(LtrbRect::default());
    tracker.add_rect(LtrbRect::new(1.0, 1.0, 5.0, 5.0));
    tracker.finalize_frame(LtrbRect::default());
    assert!(tracker.is_empty() && rects(&tracker).is_empty());
}

/// What the platform is told, what an older buffer is drawn from, and the clip are the rectangles.
#[test]
fn the_copies_and_the_clip_are_the_rectangles_of_the_frame() {
    let tracker = tracker();
    tracker.limit_rects(16, 0.0, 0.0);
    tracker.add_rect(LtrbRect::new(10.2, 10.7, 20.1, 20.0));
    tracker.add_rect(LtrbRect::new(100.0, 100.0, 110.0, 110.0));
    tracker.finalize_frame(BOUNDS);
    let mut pixels = vec![PixelRect::new(1, 1, 1, 1)];
    tracker.copy_rects(&mut pixels);
    assert_eq!(vec![PixelRect::new(9, 9, 13, 12), PixelRect::new(99, 99, 12, 12)], pixels);

    // Put into the next frame, they grow no second time.
    let drawn = rects(&tracker);
    let mut before = Vec::new();
    tracker.copy_uninflated_rects(&mut before);
    tracker.initialize(BOUNDS);
    before.iter().for_each(|rect| tracker.add_rect(*rect));
    tracker.finalize_frame(BOUNDS);
    assert_eq!(drawn, rects(&tracker));

    let mut context = MockDrawingContext::default();
    tracker.begin_draw(&mut context);
    tracker.end_draw(&mut context);
    assert!(context.log[0].starts_with("push_clip_region [") && context.log[0].matches("left").count() == 2, "{:?}", context.log);
    assert_eq!("pop_clip", context.log[1]);
}
