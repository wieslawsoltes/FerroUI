//! A brush that changes where another language has the classes of the program (docs/porting/desktop-performance.md, section 9.254): the visuals
//! that paint with it are not told, and each frame shows the brush as it is. A visual that draws a copy is told, as ever. That the picture is the right
//! one whatever else happens to a visual is what the random histories show, whose tiles are never told (`tree_history_tests.rs`).

use super::*;
use crate::data::BindingPriority;
use crate::language_binding::{set_hooks, Hears, Hooks};
use crate::media::{Brush, BrushExtensions, Color, GradientStop, LinearGradientBrush, SolidColorBrush};

/// A visual that fills its bounds with a brush of the property system.
#[repr(C)]
struct Filled {
    base: Visual,
    /// Whether it draws a copy of the brush.
    copies: bool,
    /// How many times it was drawn.
    drawn: Cell<u32>,
}

ferro_class!(Filled: Visual);
ferro_impl_classes!(Filled: FerroObjectImpl, StyledElementImpl);

#[crate::ferro_override]
impl VisualImpl for Filled {
    fn render(this: &Self, context: &mut DrawingContext) {
        this.drawn.set(this.drawn.get() + 1);
        let Some(paint) = this.get_value(Filled::paint_property()) else { return };
        let paint: Rc<dyn IBrush> = if this.copies { BrushExtensions::to_immutable(&paint) } else { paint };
        context.fill_rectangle(&paint, Rect::from_size(this.bounds().size()), 0.0);
    }
}

impl Filled {
    ferro_property!(fn paint_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
        FerroProperty::register::<Filled, _>("Paint", None)
    });

    fn new(copies: bool, x: f64, paint: Rc<dyn IBrush>) -> Ref<Self> {
        ferro_thread_local! { static IS_KNOWN: Cell<bool> = const { Cell::new(false) }; }
        if !IS_KNOWN.replace(true) {
            Visual::affects_render::<Filled>(&[Filled::paint_property().as_property()]);
        }
        let filled = instantiate(Filled { base: Visual::construct(), copies, drawn: Cell::new(0) });
        filled.set_bounds(Rect::new(x, 0.0, 10.0, 10.0));
        filled.set_value(Filled::paint_property(), Some(paint));
        filled
    }
}

/// The hooks of a binding nobody of which hears anything.
fn bind() {
    static NOBODY: Hooks = Hooks { watch: |_, _| {}, look: || {}, is_own: |_| false, hears: |_, _| false, hearer: |_| None, hears_on: |_, _| Hears::Yes, hears_inherited: |_, _| true, asks_inherited: |_, _| true, assets: |_, _| None, keys: |_, _| {} };
    set_hooks(&NOBODY);
}

/// The rectangles the next frame draws, and how many times `visual` recorded its drawing for it.
fn frame(s: &CompositorCanvas, visual: &Ref<Filled>) -> (Vec<String>, u32) {
    let before = visual.drawn.get();
    s.render_interface.log().clear();
    s.run_jobs();
    let drawn: Vec<_> = s.render_interface.log().take().into_iter().filter(|entry| entry.starts_with("DrawRectangle ")).collect();
    (drawn, visual.drawn.get() - before)
}

/// How the frame writes down that a visual has the color `color`: where it is follows from the transform.
fn drawing(color: &str) -> String {
    format!("DrawRectangle {color} none 0, 0, 10, 10 shadows=0")
}

fn listeners(brush: &Ref<SolidColorBrush>) -> usize {
    Upcast::<Brush>::upcast(&**brush).visuals().len()
}

/// Two visuals with one brush, made before the binding is there. Afterwards none is drawn again for a color, in this window or another one, and of two
/// colors between two frames the second is shown.
#[test]
fn a_brush_of_another_color_is_shown_and_no_visual_is_told() {
    let s = CompositorCanvas::new();
    let brush = SolidColorBrush::with_color(Colors::RED);
    let visual = Filled::new(false, 0.0, (&brush).into());
    let other = Filled::new(false, 50.0, (&brush).into());
    s.canvas.add(&visual);
    s.canvas.add(&other);
    let both = |color: &str| vec![drawing(color); 2];
    assert_eq!(frame(&s, &visual), (both("Red"), 1));
    // The classes of the program are those of Rust: both are drawn again.
    brush.set_color(Colors::GREEN);
    assert_eq!(frame(&s, &visual), (both("Green"), 1));
    assert_eq!(listeners(&brush), 2);
    bind();
    for (color, name) in [(Colors::BLUE, "Blue"), (Colors::RED, "Red"), (Colors::GREEN, "Green")] {
        brush.set_color(Colors::BLACK);
        brush.set_color(color);
        assert_eq!(frame(&s, &visual), (both(name), 0));
    }
    // An animation of the color is a value like any other.
    brush.set_value_with_priority(SolidColorBrush::color_property(), Colors::BLUE, BindingPriority::Animation);
    assert_eq!(frame(&s, &visual), (both("Blue"), 0));
    // Hidden while the color changes, and shown again.
    visual.set_is_visible(false);
    frame(&s, &visual);
    brush.set_value_with_priority(SolidColorBrush::color_property(), Colors::RED, BindingPriority::Animation);
    frame(&s, &visual);
    visual.set_is_visible(true);
    let (drawn, _) = frame(&s, &visual);
    assert!(drawn.contains(&drawing("Red")), "{drawn:?}");
}

/// A visual that draws a copy of the brush is told of each change after it took one, and with it all others with that brush.
#[test]
fn a_visual_that_draws_a_copy_of_its_brush_is_told() {
    let s = CompositorCanvas::new();
    bind();
    let brush = SolidColorBrush::with_color(Colors::RED);
    let copies = Filled::new(true, 0.0, (&brush).into());
    s.canvas.add(&copies);
    assert_eq!(frame(&s, &copies), (vec![drawing("Red")], 1));
    for (color, name) in [(Colors::BLUE, "Blue"), (Colors::RED, "Red"), (Colors::GREEN, "Green")] {
        brush.set_color(Colors::BLACK);
        brush.set_color(color);
        assert_eq!(frame(&s, &copies), (vec![drawing(name)], 1));
    }
    // One that is hidden is not drawn, and takes no copy: it is told of the first change after the last copy, and is drawn once when it is shown.
    copies.set_is_visible(false);
    frame(&s, &copies);
    brush.set_color(Colors::BLUE);
    brush.set_color(Colors::RED);
    assert_eq!(frame(&s, &copies).1, 0);
    copies.set_is_visible(true);
    let (drawn, _) = frame(&s, &copies);
    assert_eq!(drawn, [drawing("Red")]);
    // A visual with another brush, and one that is gone, hear nothing of this one.
    copies.set_value(Filled::paint_property(), None);
    assert_eq!(listeners(&brush), 0);
    let gone = Filled::new(true, 0.0, (&brush).into());
    let weak = gone.downgrade();
    drop(gone);
    assert!(weak.upgrade().is_none());
}

/// Who takes a copy while the brush tells the others of a change has the new look, and hears of the change after that.
#[test]
fn a_copy_that_is_taken_during_a_change_counts_for_the_next_one() {
    bind();
    let brush = SolidColorBrush::with_color(Colors::RED);
    let base = Upcast::<Brush>::upcast(&*brush);
    let seen: Rc<RefCell<Vec<Color>>> = Rc::default();
    let told = Rc::new(Cell::new(0));
    base.visuals().add({
        let told = told.clone();
        Rc::new(move || told.set(told.get() + 1))
    });
    base.invalidated.add({
        let (brush, seen) = (brush.downgrade(), seen.clone());
        Rc::new(move || {
            let brush: Rc<dyn IBrush> = brush.upgrade().expect("it changes").into();
            seen.borrow_mut().push(BrushExtensions::to_immutable(&brush).as_solid_color_brush().expect("a color").color());
        })
    });
    // Nobody had a copy before the first change, and somebody has one before each other one.
    for (index, color) in [Colors::BLUE, Colors::GREEN, Colors::BLACK].into_iter().enumerate() {
        brush.set_color(color);
        assert_eq!((seen.borrow().last().copied(), told.get()), (Some(color), index));
    }
}

/// A stop of a gradient that changes, and one more stop, are seen like another color.
#[test]
fn a_stop_of_a_gradient_that_changes_makes_the_drawing_new() {
    let s = CompositorCanvas::new();
    bind();
    let (stop, gradient) = (GradientStop::with_color_and_offset(Colors::RED, 1.0), LinearGradientBrush::new());
    gradient.gradient_stops().add(GradientStop::with_color_and_offset(Colors::RED, 0.0));
    gradient.gradient_stops().add(stop.clone());
    let visual = Filled::new(false, 0.0, (&gradient).into());
    s.canvas.add(&visual);
    assert_eq!(frame(&s, &visual).1, 1);
    let changes: [&dyn Fn(); 3] = [
        &|| stop.set_color(Colors::BLUE),
        &|| _ = stop.set_value_with_priority(GradientStop::color_property(), Colors::GREEN, BindingPriority::Animation),
        &|| gradient.gradient_stops().add(GradientStop::with_color_and_offset(Colors::GREEN, 0.5)),
    ];
    for change in changes {
        change();
        // The frame draws the visual again, from the recording it has.
        let (drawn, again) = frame(&s, &visual);
        assert_eq!((drawn.len(), again), (1, 0));
    }
}
