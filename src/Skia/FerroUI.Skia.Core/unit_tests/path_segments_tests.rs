//! The segments of a path are read where they are: they are those of the library, and reading them makes no block for each.

use crate::geometry_impl::FillPath;
use crate::helpers::sk_path_helper::{create_closed_path, create_stroked_path, for_each_segment};
use crate::simple_geometry_impl::SimpleGeometryImpl;
use crate::skia_sharp_extensions::{tight_bounds, to_rect};
use ferroui_base::media::immutable::ImmutablePen;
use ferroui_base::media::{PenLineCap, PenLineJoin};
use ferroui_base::platform::IGeometryImpl;
use skia_safe::path::{Iter, Verb};
use skia_safe::{Path, PathBuilder, PathVerb, Point};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// Counts the blocks each thread asks for. It is the allocator of every test of this crate, and it only counts.
struct CountingAllocator;

ferroui_base::ferro_thread_local! {
    static BLOCKS: Cell<usize> = const { Cell::new(0) };
}

fn count_block() {
    // A thread that ends may give and take blocks after its values are gone.
    let _ = BLOCKS.try_with(|blocks| blocks.set(blocks.get() + 1));
}

// SAFETY: every member forwards to the system allocator with the arguments it was given; the counter is a cell without a destructor, which makes no block.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count_block();
        // SAFETY: the caller upholds the contract of `alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count_block();
        // SAFETY: the caller upholds the contract of `alloc_zeroed`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        count_block();
        // SAFETY: the caller upholds the contract of `realloc`.
        unsafe { System.realloc(block, layout, size) }
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        // SAFETY: the caller upholds the contract of `dealloc`.
        unsafe { System.dealloc(block, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

/// How many blocks `action` asks for on this thread.
fn blocks<T>(action: impl FnOnce() -> T) -> usize {
    let before = BLOCKS.get();
    std::hint::black_box(action());
    BLOCKS.get() - before
}

struct Random(u64);

impl Random {
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % count
    }

    fn point(&mut self) -> Point {
        Point::new(self.below(100) as f32, self.below(100) as f32)
    }

    /// Up to three contours: open ones, closed ones, ones that end where they began, and sometimes a move that nothing follows.
    fn path(&mut self, has_curves: bool) -> Path {
        let mut path = PathBuilder::new();
        for _ in 0..1 + self.below(3) {
            let start = self.point();
            path.move_to(start);
            for _ in 0..self.below(5) {
                match if has_curves { self.below(4) } else { 0 } {
                    0 => path.line_to(self.point()),
                    1 => path.quad_to(self.point(), self.point()),
                    2 => path.conic_to(self.point(), self.point(), 0.25 + self.below(8) as f32 / 4.0),
                    _ => path.cubic_to(self.point(), self.point(), self.point()),
                };
            }
            let end = self.below(4);
            if end < 2 {
                path.line_to(start);
            }
            if end % 2 == 0 {
                path.close();
            }
        }
        if self.below(3) == 0 {
            path.move_to(self.point());
        }
        path.detach()
    }
}

/// A line of `count` segments, up and down.
fn long_line(count: usize) -> Path {
    let mut path = PathBuilder::new();
    path.move_to((0.0, 0.0));
    for index in 1..=count {
        path.line_to((index as f32, (index % 2) as f32 * 10.0));
    }
    path.detach()
}

#[test]
fn the_segments_of_a_path_are_those_of_the_library() {
    let mut random = Random(1);
    for _ in 0..500 {
        let path = random.path(true);
        for force_close in [false, true] {
            let mut weights = path.conic_weights().iter();
            let wanted: Vec<_> = Iter::new(&path, force_close)
                .map(|(verb, points)| match verb {
                    Verb::Close => (format!("{verb:?}"), Vec::new(), None),
                    _ => (format!("{verb:?}"), points, (verb == Verb::Conic).then(|| *weights.next().expect("a weight for each conic"))),
                })
                .collect();
            let mut segments = Vec::new();
            for_each_segment(&path, force_close, |verb, points, weight| {
                segments.push((format!("{verb:?}"), points.to_vec(), matches!(verb, PathVerb::Conic).then_some(weight)));
            });
            assert_eq!(segments, wanted, "closed: {force_close}");
        }
    }
}

/// The outline is the one the library makes of the stroke.
#[test]
fn the_bounds_of_stroked_lines_are_those_of_their_outline() {
    let mut random = Random(2);
    for _ in 0..2000 {
        let path = random.path(false);
        let cap = [PenLineCap::Flat, PenLineCap::Round, PenLineCap::Square][random.below(3)];
        let join = [PenLineJoin::Bevel, PenLineJoin::Miter, PenLineJoin::Round][random.below(3)];
        let pen = ImmutablePen::new(None, 1.0 + random.below(8) as f64, None, cap, join, [2.0, 10.0][random.below(2)]);
        let outline = create_stroked_path(&path, &pen).expect("the pen has a thickness");
        let wanted = to_rect(tight_bounds(&outline));
        let bounds = SimpleGeometryImpl::new(path.clone(), FillPath::None, None).get_render_bounds(Some(&pen));
        let differs = |a: f64, b: f64| (a - b).abs() > 0.01;
        assert!(
            !(differs(bounds.x, wanted.x) || differs(bounds.y, wanted.y) || differs(bounds.width, wanted.width) || differs(bounds.height, wanted.height)),
            "{bounds:?}, not {wanted:?}: {:?} {:?} with {cap:?}, {join:?}, {} and {}",
            path.verbs(),
            path.points(),
            pen.thickness(),
            pen.miter_limit()
        );
    }
}

/// These bounds are asked for every line that changed in a frame.
#[test]
fn a_longer_line_makes_no_more_blocks() {
    let pen = ImmutablePen::new(None, 2.0, None, PenLineCap::Round, PenLineJoin::Round, 10.0);
    let bounds = |count: usize| {
        let line = SimpleGeometryImpl::new(long_line(count), FillPath::None, None);
        blocks(|| line.get_render_bounds(Some(&pen)))
    };
    let closed = |count: usize| {
        let line = long_line(count);
        blocks(|| create_closed_path(&line))
    };
    // What a thread makes once is made here.
    bounds(4);
    closed(4);
    assert_eq!((bounds(400), closed(400)), (bounds(4), closed(4)));
    assert!(blocks(|| vec![0_u8; 8]) == 1, "the blocks are counted");
}
