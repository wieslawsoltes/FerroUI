use super::super::test_mocks::{MockDrawingContext, MockRenderInterface};
use super::super::{MultiDirtyRectTracker, RegionDirtyRectTracker};
use super::*;

const WIDTH: usize = 200;
const HEIGHT: usize = 137;
const BOUNDS: LtrbRect = LtrbRect::new(0.0, 0.0, WIDTH as f64, HEIGHT as f64);

fn tracker() -> ChangedPlaces {
    let tracker = ChangedPlaces::new(&MockRenderInterface::default());
    tracker.initialize(BOUNDS);
    tracker
}

/// The rectangles as a target takes them that draws any number of them.
fn rects(tracker: &ChangedPlaces) -> Vec<LtrbRect> {
    let mut rects = SmallVec::new();
    tracker.collect_dirty_rects(&mut rects);
    rects.to_vec()
}

/// Has the changes of the frame of `tracker` in the cells from the first one on, as those of a frame with many places are.
fn keep_in_cells(tracker: &ChangedPlaces) {
    tracker.changes.borrow_mut().go_to_cells();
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

struct Dice(u64);

impl Dice {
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

/// As long as the area of before had room for the rectangles of a frame, they are the ones it has, in the order it has, also where they are cut
/// apart: nothing that came to rely on that order finds another one. `MultiDirtyRectTracker` is that area, with the numbers it had.
#[test]
fn up_to_as_many_rectangles_as_before_are_those_of_before() {
    let bounds = LtrbRect::new(0.0, 0.0, 1200.0, 900.0);
    let mut random = Dice(23);
    let platform = MockRenderInterface::default();
    let (before, tracker) = (MultiDirtyRectTracker::new(&platform, 24, 1000.0), ChangedPlaces::new(&platform));
    let (mut compared, mut most) = (0, 0);
    for frame in 0..4000 {
        before.initialize(bounds);
        tracker.initialize(bounds);
        tracker.limit_rects(24, 1000.0, false);
        let side = 1 + random.below(120);
        let changes: Vec<_> = (0..random.below(36))
            .map(|_| {
                let (left, top) = (random.below(4 * 1240) as f64 / 4.0 - 20.0, random.below(4 * 940) as f64 / 4.0 - 20.0);
                let (width, height) = (1 + random.below(4 * side), 1 + random.below(4 * side));
                LtrbRect::new(left, top, left + width as f64 / 4.0, top + height as f64 / 4.0)
            })
            .collect();
        for change in &changes {
            before.add_rect(*change);
            tracker.add_rect(*change);
        }
        assert_eq!(before.is_empty(), tracker.is_empty(), "frame {frame}");
        before.finalize_frame(bounds);
        tracker.finalize_frame(bounds);
        if tracker.changes.borrow().in_cells {
            continue;
        }

        let all = |tracker: &dyn IDirtyRectTracker| {
            let (mut rects, mut uninflated, mut separate) = (SmallVec::new(), Vec::new(), Vec::new());
            let mut walks = Vec::new();
            tracker.collect_dirty_rects(&mut rects);
            tracker.copy_uninflated_rects(&mut uninflated);
            tracker.separate_rects(&mut separate);
            tracker.walk_rects(&mut walks);
            (rects.to_vec(), uninflated, separate, walks, tracker.combined_rect())
        };
        assert_eq!(all(&before), all(&tracker), "frame {frame}: {changes:?}");
        compared += 1;
        most = most.max(rects(&tracker).len());
    }
    assert!(compared > 2000 && most >= 20, "{compared} frames, {most} rectangles");
}

/// Many small changes in two corners of a large surface are drawn in a few rectangles in those corners, one after the other, and what is between
/// the corners is not drawn, however many changes there are.
#[test]
fn many_changes_in_two_corners_do_not_draw_what_is_between_them() {
    let surface = LtrbRect::new(0.0, 0.0, 1920.0, 1080.0);
    for (columns, rows) in [(10, 1), (10, 4), (10, 10)] {
        let tracker = ChangedPlaces::new(&MockRenderInterface::default());
        tracker.initialize(surface);
        tracker.limit_rects(200, 1.0, false);
        let mut changes = Vec::new();
        for (left, top) in [(10.0, 10.0), (1400.0, 640.0)] {
            for place in 0..columns * rows {
                let (left, top) = (left + (place % columns) as f64 * 48.0, top + (place / columns) as f64 * 40.0);
                changes.push(LtrbRect::new(left, top, left + 16.0, top + 8.0));
            }
        }
        changes.iter().for_each(|change| tracker.add_rect(*change));
        tracker.finalize_frame(surface);
        assert!(rects(&tracker).len() > SEPARATE_RECTS);

        let mut walks = Vec::new();
        tracker.separate_rects(&mut walks);
        assert!((2..=SEPARATE_RECTS).contains(&walks.len()), "{} rectangles", walks.len());
        let holds = |one: &LtrbRect, other: &LtrbRect| {
            one.left <= other.left && one.top <= other.top && one.right >= other.right && one.bottom >= other.bottom
        };
        assert!(changes.iter().all(|change| walks.iter().any(|walk| holds(walk, change))), "{walks:?}");
        assert!(walks.iter().enumerate().all(|(at, one)| walks[at + 1..].iter().all(|other| !one.intersects(*other))), "{walks:?}");
        let drawn: f64 = walks.iter().map(|walk| walk.width() * walk.height()).sum();
        let corners = 2.0 * (columns as f64 * 48.0) * (rows as f64 * 40.0);
        assert!(drawn <= corners, "{drawn} pixels are drawn, the corners have {corners}: {walks:?}");
    }
}

/// More than sixteen rows of a list that change in one frame are one rectangle, as sixteen of them are: for each rectangle more the whole tree
/// is walked once more, and next to nothing lies between the rows.
#[test]
fn many_rows_close_to_each_other_are_drawn_as_one_rectangle() {
    let surface = LtrbRect::new(0.0, 0.0, 1200.0, 900.0);
    let row = |at: usize| LtrbRect::new(100.0, 50.0 + at as f64 * 30.0, 400.0, 60.0 + at as f64 * 30.0);
    let platform = MockRenderInterface::default();
    let (places, few) = (ChangedPlaces::new(&platform), MultiDirtyRectTracker::new(&platform, 24, 1000.0));
    let region = RegionDirtyRectTracker::new(&platform);
    for rows in [SEPARATE_RECTS, SEPARATE_RECTS + 1, 24] {
        for tracker in [&places as &dyn IDirtyRectTracker, &few, &region] {
            tracker.initialize(surface);
            tracker.limit_rects(24, 1000.0, false);
            (0..rows).for_each(|at| tracker.add_rect(row(at)));
            tracker.finalize_frame(surface);
            let mut walks = Vec::new();
            tracker.separate_rects(&mut walks);
            let all = row(0).union(row(rows - 1)).inflate(crate::Thickness::uniform(1.0));
            assert_eq!(walks, [all], "{rows} rows");
        }
    }
}

/// Two changes that do not touch each other are drawn as they were added, on a target that takes any number of rectangles as well; of two that
/// are not of one size the larger one is first, as it was before.
#[test]
fn changes_apart_from_each_other_are_drawn_in_the_order_they_came() {
    let tracker = tracker();
    let (small, large) = (LtrbRect::new(150.0, 10.0, 160.0, 20.0), LtrbRect::new(10.0, 90.0, 30.0, 110.0));
    let as_small = LtrbRect::new(40.0, 50.0, 50.0, 60.0);
    let walks = |changes: &[LtrbRect], free: bool| {
        tracker.initialize(BOUNDS);
        tracker.limit_rects(24, 100.0, free);
        changes.iter().for_each(|change| tracker.add_rect(*change));
        tracker.finalize_frame(BOUNDS);
        let mut walks = Vec::new();
        tracker.walk_rects(&mut walks);
        (rects(&tracker), walks)
    };
    for free in [false, true] {
        for changes in [[small, as_small], [as_small, small]] {
            let expected = changes.map(grown).to_vec();
            assert_eq!((expected.clone(), expected), walks(&changes, free), "free: {free}");
        }
        for changes in [[small, large], [large, small]] {
            assert_eq!((changes.map(grown).to_vec(), vec![grown(large), grown(small)]), walks(&changes, free), "free: {free}");
        }
    }
}

/// Where the changes are in cells and few rectangles hold them, those come in the order of the first changes of the frame.
#[test]
fn a_few_rectangles_of_many_changes_come_in_the_order_of_the_first_ones() {
    let bounds = LtrbRect::new(0.0, 0.0, 1000.0, 1000.0);
    let tracker = tracker();
    tracker.initialize(bounds);
    tracker.limit_rects(24, 1000.0, true);
    // Rows of 40 changes, so far apart that each one is a rectangle when it comes. The rows do not come from the top to the bottom.
    let row = |top: f64| (0..40).map(move |index| f64::from(index) * 24.0).map(move |left| LtrbRect::new(left, top, left + 4.0, top + 4.0));
    let tops = [600.0, 100.0, 850.0];
    // The first of each row before all the others.
    tops.iter().for_each(|top| tracker.add_rect(LtrbRect::new(0.0, *top, 4.0, top + 4.0)));
    tops.iter().for_each(|top| row(*top).for_each(|change| tracker.add_rect(change)));
    tracker.finalize_frame(bounds);
    assert!(tracker.changes.borrow().in_cells);
    let expected: Vec<_> = tops.iter().map(|top| LtrbRect::new(0.0, top - 1.0, 941.0, top + 5.0)).collect();
    assert_eq!(expected, rects(&tracker));
}

/// Whatever changes and whatever the limits are, what changed is in the rectangles, which are of
/// whole pixels, inside the surface and no more than there may be.
#[test]
fn the_rectangles_hold_what_changed_of_any_frame() {
    let mut random = Dice(11);
    let tracker = tracker();
    for frame in 0..2000 {
        tracker.initialize(BOUNDS);
        assert!(tracker.is_empty());
        let most = 1 + random.below(40) as usize;
        tracker.limit_rects(most, random.below(3000) as f64, random.below(2) == 0);
        if random.below(2) == 0 {
            keep_in_cells(&tracker);
        }
        let mut changed = vec![false; WIDTH * HEIGHT];
        let side = 1 + random.below(60);
        let count = random.below(60);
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
        assert!(rects.len() <= most + usize::from(later), "frame {frame}: {} of {most}", rects.len());
        let left_out = (0..drawn.len()).find(|&at| changed[at] && !drawn[at]);
        assert_eq!(None, left_out.map(|at| (at % WIDTH, at / WIDTH)), "frame {frame}: {rects:?}");
        assert!(later || changed.contains(&true) != tracker.is_empty(), "frame {frame}");
        let all = rects.iter().copied().reduce(|all, rect| all.union(rect)).unwrap_or_default();
        assert_eq!(all, tracker.combined_rect(), "frame {frame}");
    }
}

/// One change is drawn as the rectangle it is, however many cells it reaches into.
#[test]
fn one_change_is_its_own_rectangle() {
    let mut random = Dice(5);
    let tracker = tracker();
    for _ in 0..2000 {
        let rect = random.rect(90);
        tracker.initialize(BOUNDS);
        tracker.limit_rects(16, 0.0, true);
        if random.below(2) == 0 {
            keep_in_cells(&tracker);
        }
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
    // 40 pixels each, 125 between them: two in a row have 5,000 between them.
    tracker.limit_rects(64, 4500.0, true);
    let at = |index: usize| {
        let (left, top) = ((index % 6) as f64 * 165.0, (index / 6) as f64 * 165.0 + 3.0);
        LtrbRect::new(left, top, left + 40.0, top + 40.0)
    };
    (0..36).for_each(|index| tracker.add_rect(at(index)));
    assert!(tracker.changes.borrow().in_cells);
    tracker.finalize_frame(bounds);
    let expected: Vec<_> = (0..36).map(|index| at(index).inflate(Thickness::uniform(1.0)).intersect_or_empty(bounds)).collect();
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
    tracker.limit_rects(256, 400.0, true);
    let expected: Vec<_> = (0..25)
        .map(|column| LtrbRect::new(f64::from(column) * 96.0 - 1.0, 47.0, f64::from(column) * 96.0 + 11.0, 247.0))
        .map(|rect| rect.intersect_or_empty(bounds))
        .collect();
    assert_eq!(expected, columns(&tracker));

    // No more than sixteen: no more columns are joined with the next than have to be.
    tracker.limit_rects(16, 400.0, true);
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
    tracker.limit_rects(16, 100.0, true);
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
    tracker.limit_rects(16, 0.0, true);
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
