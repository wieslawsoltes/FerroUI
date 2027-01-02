//! Frames as groups (#1543, `groups.rs`): the deltas between trees, and frames drawn from groups
//! against the same frames drawn whole, in the read-back pixels.

use crate::gpu::{default_gpu, Gpu, Recording};
use crate::groups::{GroupContent, GroupFrame, GroupTree, Piece};
use crate::{ProGpuDrawingContext, SceneBuilder};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{BoxShadows, Color, IBrush};
use ferroui_base::platform::{IDrawingContextImpl, IDrawingContextImplWithFragments, IDrawingFragment};
use ferroui_base::{Matrix, PixelSize, Rect, RoundedRect, Vector};
use std::cell::RefCell;
use std::rc::Rc;

const SIZE: u32 = 96;

fn segment(bytes: &[u8]) -> Piece {
    Piece::Segment(GroupContent::new(bytes.to_vec(), Vec::new(), Vec::new()))
}

fn fragment(bytes: &[u8]) -> Rc<GroupContent> {
    Rc::new(GroupContent::new(bytes.to_vec(), Vec::new(), Vec::new()))
}

fn frame(pieces: Vec<Piece>) -> GroupFrame {
    GroupFrame { pieces, ..GroupFrame::default() }
}

#[test]
fn a_delta_names_only_what_changed() {
    let mut tree = GroupTree::new();
    let (a, b) = (fragment(b"a"), fragment(b"b"));

    let (_, first) = tree.delta(&frame(vec![segment(b"top"), Piece::Fragment(a.clone()), segment(b"middle"), Piece::Fragment(b.clone())]));
    assert_eq!((4, 4, 0, 0), (first.groups, first.added, first.removed, first.moved), "the first frame adds everything");

    // The same frame again, its segments recorded anew with the same bytes.
    let (_, same) = tree.delta(&frame(vec![segment(b"top"), Piece::Fragment(a.clone()), segment(b"middle"), Piece::Fragment(b.clone())]));
    assert_eq!((0, 0, 0, 0), (same.added, same.removed, same.moved, same.content_bytes), "an unchanged frame changes nothing");

    // A segment changed: it is replaced, the rest stays.
    let (_, changed) = tree.delta(&frame(vec![segment(b"top"), Piece::Fragment(a.clone()), segment(b"other"), Piece::Fragment(b.clone())]));
    assert_eq!((1, 1, 0), (changed.added, changed.removed, changed.moved));

    // The fragments swap places.
    let (_, swapped) = tree.delta(&frame(vec![segment(b"top"), Piece::Fragment(b.clone()), segment(b"other"), Piece::Fragment(a.clone())]));
    assert_eq!((0, 0), (swapped.added, swapped.removed));
    assert!(swapped.moved >= 1, "the swap moves groups");

    // A fragment is gone, one is new, and one is drawn twice (the second time as a segment).
    let c = fragment(b"c");
    let (_, replaced) = tree.delta(&frame(vec![
        segment(b"top"),
        Piece::Fragment(c.clone()),
        Piece::Fragment(b.clone()),
        Piece::Fragment(b.clone()),
    ]));
    assert_eq!(4, replaced.groups);
    assert_eq!(2, replaced.removed, "the fragment a and the segment that changed");
    assert_eq!(2, replaced.added, "the fragment c and the second b");
}

/// The engine of the default device and a context recording a frame for it, as a window's
/// target records one (with groups or without).
struct Frames {
    gpu: Rc<Gpu>,
    tree: GroupTree,
}

impl Frames {
    fn new() -> Option<Self> {
        let gpu = default_gpu()?;
        gpu.offscreen()?;
        Some(Self { gpu, tree: GroupTree::new() })
    }

    /// The pixels of a frame of `draw` on a white target; `groups` records it as groups.
    fn draw(&mut self, groups: bool, draw: impl FnOnce(&mut ProGpuDrawingContext)) -> Vec<u8> {
        let recorded: Rc<RefCell<Option<Recording>>> = Rc::new(RefCell::new(None));
        let slot = recorded.clone();
        let context = ProGpuDrawingContext::with_gpu(
            SceneBuilder::new(),
            Some(self.gpu.clone()),
            Some(Box::new(move |recording| *slot.borrow_mut() = Some(recording))),
        )
        .with_viewport(PixelSize::new(SIZE as i32, SIZE as i32));
        let mut context = if groups { context.with_groups() } else { context };
        context.clear(Color::from_rgb(255, 255, 255));
        draw(&mut context);
        context.dispose();
        let mut recording = recorded.borrow_mut().take().expect("the recording of the frame");
        assert_eq!(groups, recording.groups.is_some());
        // One engine for every frame: the tree of groups is the engine's.
        let engine = self.gpu.offscreen().expect("the engine").clone();
        let device = engine.device();
        let (texture, view) = device.create_target(SIZE, SIZE);
        recording.render_whole(&engine, &view, Some(&texture), SIZE, SIZE, &mut self.tree).expect("the frame");
        device.read_rgba8(&texture, SIZE, SIZE)
    }
}

fn solid(r: u8, g: u8, b: u8) -> ImmutableSolidColorBrush {
    ImmutableSolidColorBrush::new(Color::from_rgb(r, g, b))
}

fn fill(context: &mut ProGpuDrawingContext, brush: &ImmutableSolidColorBrush, rect: Rect) {
    context.draw_rectangle(Some(brush as &dyn IBrush), None, RoundedRect::from(rect), &BoxShadows::default());
}

/// The content of a visual: a rectangle and a rounded one, in the visual's coordinates.
fn content(context: &mut ProGpuDrawingContext, color: &ImmutableSolidColorBrush) {
    fill(context, color, Rect::new(0.0, 0.0, 30.0, 20.0));
    context.draw_rectangle(
        Some(&solid(20, 20, 20) as &dyn IBrush),
        None,
        RoundedRect::from_uniform_radii(Rect::new(4.0, 4.0, 14.0, 10.0), Vector::new(3.0, 3.0)),
        &BoxShadows::default(),
    );
}

/// Draws `content` at `offset` as the compositor draws the content of a visual: from its
/// fragment when the context draws it, into a new fragment otherwise.
fn visual(
    context: &mut ProGpuDrawingContext,
    kept: &mut Option<Rc<dyn IDrawingFragment>>,
    offset: (f64, f64),
    color: &ImmutableSolidColorBrush,
) -> bool {
    context.set_transform(Matrix::create_translation(offset.0, offset.1));
    if kept.as_ref().is_some_and(|fragment| context.draw_fragment(fragment)) {
        return true;
    }
    context.begin_fragment();
    content(context, color);
    *kept = context.end_fragment();
    false
}

#[test]
fn a_frame_of_groups_draws_the_pixels_of_its_commands() {
    let Some(mut frames) = Frames::new() else {
        crate::skip_or_fail_gpu_test("no WebGPU device");
        return;
    };
    let (red, green, blue) = (solid(220, 30, 30), solid(30, 180, 60), solid(40, 60, 220));
    let scene = |context: &mut ProGpuDrawingContext, kept: &mut [Option<Rc<dyn IDrawingFragment>>; 3], order: [usize; 3]| {
        let mut drawn = 0;
        fill(context, &solid(240, 230, 200), Rect::new(0.0, 0.0, 96.0, 40.0));
        for index in order {
            let (offset, color) = match index {
                0 => ((6.0, 6.0), &red),
                1 => ((40.0, 30.0), &green),
                _ => ((20.0, 52.0), &blue),
            };
            if index == 1 {
                context.push_clip(Rect::new(40.0, 30.0, 24.0, 14.0));
            }
            if index == 2 {
                // A rounded clip: an analytic mask, which a fragment's scene adds again.
                context.push_clip_rounded(RoundedRect::from_uniform_radii(Rect::new(18.0, 50.0, 40.0, 30.0), Vector::new(8.0, 8.0)));
            }
            drawn += usize::from(visual(context, &mut kept[index], offset, color));
            if index == 1 || index == 2 {
                context.pop_clip();
            }
            context.set_transform(Matrix::IDENTITY);
        }
        fill(context, &solid(90, 90, 90), Rect::new(70.0, 70.0, 20.0, 20.0));
        drawn
    };

    let mut none: [Option<Rc<dyn IDrawingFragment>>; 3] = [None, None, None];
    let whole = frames.draw(false, |context| {
        scene(context, &mut none, [0, 1, 2]);
    });

    let mut kept: [Option<Rc<dyn IDrawingFragment>>; 3] = [None, None, None];
    let first = frames.draw(true, |context| assert_eq!(0, scene(context, &mut kept, [0, 1, 2])));
    assert!(kept.iter().all(Option::is_some), "the context kept the three fragments");
    assert!(first == whole, "the first frame of groups draws the pixels of the whole frame");

    let again = frames.draw(true, |context| assert_eq!(3, scene(context, &mut kept, [0, 1, 2]), "drawn from the fragments"));
    assert!(again == whole, "a frame drawn from kept groups draws the same pixels");

    // Another order: the frame drawn whole in that order is the reference.
    let reordered_whole = frames.draw(false, |context| {
        scene(context, &mut [None, None, None], [2, 0, 1]);
    });
    let reordered = frames.draw(true, |context| assert_eq!(3, scene(context, &mut kept, [2, 0, 1])));
    assert!(reordered == reordered_whole, "the groups moved draw in their new order");

    // Stage 2: a pure 2D translation (and an added target-space clip rect) reuses the fragment
    // via GROUP_PROPERTIES without re-encoding its content, while a non-axis-aligned rotation is
    // refused.
    let translated = frames.draw(true, |context| {
        context.set_transform(Matrix::create_translation(18.0, 22.0));
        context.push_clip(Rect::new(0.0, 0.0, 20.0, 14.0));
        assert!(
            context.draw_fragment(kept[0].as_ref().unwrap()),
            "Stage 2 admits pure 2D translation with outer clip rect via GROUP_PROPERTIES"
        );
        context.pop_clip();
        context.set_transform(Matrix::create_rotation(0.25));
        assert!(
            !context.draw_fragment(kept[0].as_ref().unwrap()),
            "non-axis-aligned rotation is refused"
        );
        context.set_transform(Matrix::IDENTITY);
        assert_eq!(3, scene(context, &mut kept, [1, 2, 0]), "drawn from the fragments at their own transforms");
    });
    let translated_whole = frames.draw(false, |context| {
        context.set_transform(Matrix::create_translation(18.0, 22.0));
        context.push_clip(Rect::new(0.0, 0.0, 20.0, 14.0));
        content(context, &red);
        context.pop_clip();
        context.set_transform(Matrix::IDENTITY);
        scene(context, &mut [None, None, None], [1, 2, 0]);
    });
    assert!(translated == translated_whole, "Stage 2 translated and clipped group matches whole-frame pixels");
}

#[test]
fn a_frame_with_a_clear_inside_is_drawn_as_its_pieces() {
    let Some(mut frames) = Frames::new() else {
        crate::skip_or_fail_gpu_test("no WebGPU device");
        return;
    };
    let red = solid(220, 30, 30);
    let draw = |context: &mut ProGpuDrawingContext, kept: &mut Option<Rc<dyn IDrawingFragment>>| {
        visual(context, kept, (10.0, 10.0), &red);
        context.set_transform(Matrix::IDENTITY);
        // A clear after the first draw: the engine draws no clear in a group.
        context.push_clip(Rect::new(50.0, 50.0, 30.0, 30.0));
        context.clear(Color::from_rgb(0, 0, 200));
        context.pop_clip();
    };
    let whole = frames.draw(false, |context| draw(context, &mut None));
    let mut kept = None;
    let apart = frames.draw(true, |context| draw(context, &mut kept));
    assert!(apart == whole, "drawn as its pieces");
    let again = frames.draw(true, |context| draw(context, &mut kept));
    assert!(again == whole, "and again from the fragment it kept");
}

