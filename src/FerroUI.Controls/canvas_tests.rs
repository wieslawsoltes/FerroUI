// The reference tests use a rectangle shape as the positioned child; any
// control with a minimum size shows the same behaviour, so a plain control is
// used here.
use crate::canvas::CanvasImplExt;
use crate::{Canvas, CanvasImpl, Control, ControlImpl, PanelImpl};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutableImpl, LayoutableImplExt};
use ferroui_base::{ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Rect, Ref, Size, StyledElementImpl, VisualImpl};
use std::cell::Cell;

fn canvas_with_child() -> (Ref<Canvas>, Ref<Control>) {
    let rect = Control::new();
    rect.set_min_width(20.0);
    rect.set_min_height(25.0);

    let target = Canvas::new();
    target.set_width(400.0);
    target.set_height(400.0);
    target.children().add(&rect);

    (target, rect)
}

#[test]
fn left_property_should_work() {
    let (target, rect) = canvas_with_child();
    Canvas::set_left(&rect, 30.0);

    target.measure(Size::new(400.0, 400.0));
    target.arrange(Rect::from_size(target.desired_size()));

    assert_eq!(rect.bounds(), Rect::new(30.0, 0.0, 20.0, 25.0));
}

#[test]
fn top_property_should_work() {
    let (target, rect) = canvas_with_child();
    Canvas::set_top(&rect, 30.0);

    target.measure(Size::new(400.0, 400.0));
    target.arrange(Rect::from_size(target.desired_size()));

    assert_eq!(rect.bounds(), Rect::new(0.0, 30.0, 20.0, 25.0));
}

#[test]
fn right_property_should_work() {
    let (target, rect) = canvas_with_child();
    Canvas::set_right(&rect, 30.0);

    target.measure(Size::new(400.0, 400.0));
    target.arrange(Rect::from_size(target.desired_size()));

    assert_eq!(rect.bounds(), Rect::new(350.0, 0.0, 20.0, 25.0));
}

#[test]
fn bottom_property_should_work() {
    let (target, rect) = canvas_with_child();
    Canvas::set_bottom(&rect, 30.0);

    target.measure(Size::new(400.0, 400.0));
    target.arrange(Rect::from_size(target.desired_size()));

    assert_eq!(rect.bounds(), Rect::new(0.0, 345.0, 20.0, 25.0));
}

/// A canvas that counts the children it places.
#[repr(C)]
struct PlacingCanvas {
    base: Canvas,
    placed: Cell<i32>,
    is_measuring_at_its_size: bool,
}

ferro_class!(PlacingCanvas: Canvas);
ferro_impl_classes!(PlacingCanvas: FerroObjectImpl, StyledElementImpl, VisualImpl, InteractiveImpl, InputElementImpl, ControlImpl, PanelImpl);

#[ferroui_base::ferro_override]
impl LayoutableImpl for PlacingCanvas {
    fn measure_override(this: &Self, available_size: Size) -> Size {
        if this.is_measuring_at_its_size {
            this.children().for_each(|child| child.measure(available_size));
            return Size::default();
        }
        Self::parent_measure_override(this, available_size)
    }
}

#[ferroui_base::ferro_override]
impl CanvasImpl for PlacingCanvas {
    fn arrange_child(this: &Self, child: &Ref<Control>, final_size: Size) {
        this.placed.set(this.placed.get() + 1);
        Self::parent_arrange_child(this, child, final_size);
    }
}

impl PlacingCanvas {
    fn with_children(count: usize, is_measuring_at_its_size: bool) -> (Ref<Self>, Vec<Ref<Control>>) {
        let canvas = instantiate!(Self { base: Canvas::construct(), placed: Cell::new(0), is_measuring_at_its_size });
        let children: Vec<_> = (0..count).map(|index| child_at(index as f64)).collect();
        canvas.children().add_range(children.iter().cloned());
        canvas.lay_out(Size::new(400.0, 300.0));
        assert_eq!(canvas.placed.take(), count as i32);
        (canvas, children)
    }

    /// Lays the canvas out, and gives the number of children it placed. A child outside a tree has
    /// no layout manager that would tell the canvas of its measure.
    fn lay_out(&self, size: Size) -> i32 {
        self.placed.set(0);
        self.invalidate_measure();
        self.measure(size);
        self.arrange(Rect::from_size(size));
        self.placed.get()
    }
}

fn child_at(left: f64) -> Ref<Control> {
    let child = Control::new();
    child.set_width(10.0);
    child.set_height(5.0);
    Canvas::set_left(&child, left);
    child
}

/// The bounds of the children of a canvas laid out from nothing.
fn placed_anew(canvas: &Canvas, size: Size) -> Vec<Rect> {
    let other = Canvas::new();
    for child in canvas.children().to_vec() {
        let copy = Control::new();
        copy.set_width(child.width());
        copy.set_height(child.height());
        Canvas::set_left(&copy, Canvas::get_left(&child));
        Canvas::set_top(&copy, Canvas::get_top(&child));
        Canvas::set_right(&copy, Canvas::get_right(&child));
        Canvas::set_bottom(&copy, Canvas::get_bottom(&child));
        other.children().add(&copy);
    }
    other.measure(size);
    other.arrange(Rect::from_size(size));
    other.children().to_vec().iter().map(|child| child.bounds()).collect()
}

fn bounds_of(canvas: &Canvas) -> Vec<Rect> {
    canvas.children().to_vec().iter().map(|child| child.bounds()).collect()
}

#[test]
fn a_canvas_places_the_children_that_changed_however_many_it_has() {
    let size = Size::new(400.0, 300.0);
    for count in [100, 10_000] {
        let (canvas, children) = PlacingCanvas::with_children(count, false);

        Canvas::set_left(&children[count / 2], 77.0);
        Canvas::set_top(&children[count / 2], 7.0);
        assert_eq!(canvas.lay_out(size), 1);

        children[3].set_width(33.0);
        assert_eq!(canvas.lay_out(size), 1);

        // Out, and in again over the others.
        canvas.children().remove(&children[50]);
        canvas.children().add(&children[50]);
        assert_eq!(canvas.lay_out(size), 1);

        canvas.children().move_item(0, 9);
        assert_eq!(canvas.lay_out(size), 0);

        canvas.children().set(8, child_at(3.0));
        assert_eq!(canvas.lay_out(size), 1);

        // Another size of the canvas moves nothing that is placed from the left and the top.
        let wider = Size::new(500.0, 300.0);
        assert_eq!(canvas.lay_out(wider), 0);

        Canvas::set_left(&children[2], f64::NAN);
        Canvas::set_right(&children[2], 40.0);
        assert_eq!(canvas.lay_out(wider), 1);
        children[4].set_height(8.0);
        assert_eq!(canvas.lay_out(wider), 1);
        assert_eq!(canvas.lay_out(size), count as i32);
        assert_eq!(bounds_of(&canvas), placed_anew(&canvas, size));
    }
}

#[test]
fn a_canvas_that_is_not_arranged_keeps_no_more_than_its_children() {
    let (canvas, children) = PlacingCanvas::with_children(3, false);
    for step in 0..100 {
        Canvas::set_left(&children[step % 3], step as f64);
        Canvas::set_top(&children[(step + 1) % 3], step as f64);
        assert!(canvas.kept_moves() <= 3);
    }
    let size = Size::new(400.0, 300.0);
    assert_eq!(canvas.lay_out(size), 3);
    assert_eq!(bounds_of(&canvas), placed_anew(&canvas, size));
}

#[test]
fn a_child_measured_to_another_size_is_arranged_at_it() {
    let (canvas, children) = PlacingCanvas::with_children(2, true);
    let child = &children[1];
    child.set_width(f64::NAN);
    child.set_max_width(f64::INFINITY);
    let content = Control::new();
    content.set_width(350.0);
    content.set_height(5.0);
    child.visual_children().add(content.upcast());
    canvas.lay_out(Size::new(400.0, 300.0));
    assert_eq!(child.bounds().width, 350.0);

    canvas.lay_out(Size::new(200.0, 300.0));
    assert_eq!(child.bounds().width, 200.0);
}
