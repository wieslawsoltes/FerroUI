//! A binding writes the values of a brush, a pen and a transform that nobody uses yet by itself (`media::used`): no handler of a class runs for them. Random
//! histories, in which the objects are given to visuals, to pens and to other brushes, animated, listened to and changed while a frame is drawn, have the same
//! frames as those in which every change is told.

use super::*;
use crate::data::BindingPriority;
use crate::language_binding::{effects_on, put_over, set_hooks, watched_by, Hears, Hooks, Marks};
use crate::media::{BoxShadows, Brush, BrushExtensions, Color, ITransform, IPen, LinearGradientBrush, Pen, RotateTransform, SolidColorBrush, Transform, TranslateTransform};
use crate::reactive::{IDisposable, Subscription};
use crate::rendering::composition::drawing::ICompositionRenderResource;
use crate::{FerroObject, StyledValue};
use std::collections::HashMap;

ferro_thread_local! {
    /// The marks of the objects by the number of their record, as a binding has them.
    static WATCHED: RefCell<HashMap<u32, Marks>> = RefCell::new(HashMap::new());
    /// How often the binding heard that a use begins.
    static BEGUN: Cell<usize> = const { Cell::new(0) };
    /// How many values were written without a handler.
    static QUIET: Cell<usize> = const { Cell::new(0) };
}

fn watch(object: &FerroObject, marks: Marks) {
    BEGUN.set(BEGUN.get() + usize::from(marks == Marks::ALL));
    WATCHED.with(|watched| {
        let mut watched = watched.borrow_mut();
        let known = watched.entry(object.record_number()).or_default();
        *known = known.and(marks);
    });
}

fn bind() {
    static HOOKS: Hooks = Hooks { watch, look: || {}, is_own: |_| false, hears: |_, _| false, hearer: |_| None, hears_on: |_, _| Hears::Yes, hears_inherited: |_, _| true, asks_inherited: |_, _| true, assets: |_, _| None, keys: |_, _| {} };
    set_hooks(&HOOKS);
}

/// What a visual of the test does while it is drawn, once.
type WhileDrawn = RefCell<Option<Box<dyn Fn()>>>;

/// A visual that fills its bounds with a brush and strokes them with a pen.
#[repr(C)]
struct Painted {
    base: Visual,
    /// Whether it draws a copy of the brush.
    copies: Cell<bool>,
    then: WhileDrawn,
}

ferro_class!(Painted: Visual);
ferro_impl_classes!(Painted: FerroObjectImpl, StyledElementImpl);

#[crate::ferro_override]
impl VisualImpl for Painted {
    fn render(this: &Self, context: &mut DrawingContext) {
        let paint = this.get_value(Painted::paint_property());
        let paint = paint.map(|paint| if this.copies.get() { BrushExtensions::to_immutable(&paint) as Rc<dyn IBrush> } else { paint });
        let stroke = this.get_value(Painted::stroke_property());
        context.draw_rectangle(paint.as_ref(), stroke.as_ref(), Rect::from_size(this.bounds().size()), 0.0, 0.0, &BoxShadows::default());
        if let Some(then) = this.then.take() {
            then();
        }
    }
}

impl Painted {
    ferro_property!(fn paint_property() -> StyledProperty<Option<Rc<dyn IBrush>>> {
        FerroProperty::register::<Painted, _>("Paint", None)
    });

    ferro_property!(fn stroke_property() -> StyledProperty<Option<Rc<dyn IPen>>> {
        FerroProperty::register::<Painted, _>("Stroke", None)
    });

    fn new(x: f64, copies: bool) -> Ref<Self> {
        ferro_thread_local! { static IS_KNOWN: Cell<bool> = const { Cell::new(false) }; }
        if !IS_KNOWN.replace(true) {
            Visual::affects_render::<Painted>(&[Painted::paint_property().as_property(), Painted::stroke_property().as_property()]);
        }
        let painted = instantiate(Painted { base: Visual::construct(), copies: Cell::new(copies), then: RefCell::new(None) });
        painted.set_bounds(Rect::new(x, 0.0, 10.0, 10.0));
        painted
    }
}

/// One history, with every change told or as a binding writes them.
struct History {
    is_bound: bool,
    dice: Xorshift,
    records: u32,
    brushes: Vec<Ref<SolidColorBrush>>,
    gradients: Vec<Ref<LinearGradientBrush>>,
    pens: Vec<Ref<Pen>>,
    turns: Vec<Ref<RotateTransform>>,
    moves: Vec<Ref<TranslateTransform>>,
    heard: Rc<Cell<usize>>,
    listeners: Vec<Subscription>,
    animations: Vec<Rc<dyn IDisposable>>,
}

const COLORS: [Color; 6] = [Colors::RED, Colors::GREEN, Colors::BLUE, Colors::YELLOW, Colors::BLACK, Colors::WHITE];

/// Writes a local value: without the handlers where the object is not used and nobody hears the property, as a binding does.
fn write<T: StyledValue>(is_bound: bool, object: &FerroObject, property: &'static StyledProperty<T>, value: T) {
    let known = WATCHED.with(|watched| watched.borrow().get(&object.record_number()).copied()).unwrap_or_default();
    let may = is_bound && !known.have(property.as_property().id()) && effects_on(object, property, |_| false).is_some();
    if may && put_over(object, property, value.clone()).is_some() {
        QUIET.set(QUIET.get() + 1);
    } else {
        object.set_value(property, value);
    }
}

impl History {
    fn new(is_bound: bool, seed: u64) -> Self {
        let heard = Rc::new(Cell::new(0));
        Self { is_bound, dice: Xorshift(seed), records: 0, brushes: vec![], gradients: vec![], pens: vec![], turns: vec![], moves: vec![], heard, listeners: vec![], animations: vec![] }
    }

    /// Gives an object that was made just now its record.
    fn known<T: ObjectType + Upcast<FerroObject>>(&mut self, object: Ref<T>) -> Ref<T> {
        self.records += 1;
        let plain: &FerroObject = (*object).upcast();
        plain.set_record_number(self.records);
        WATCHED.with(|watched| watched.borrow_mut().insert(self.records, watched_by(plain)));
        object
    }

    fn any<T: ObjectType>(dice: &mut Xorshift, all: &[Ref<T>]) -> Option<Ref<T>> {
        (!all.is_empty()).then(|| all[dice.next(all.len())].clone())
    }

    fn brush(&mut self) -> Option<Rc<dyn IBrush>> {
        if self.dice.next(4) == 0 {
            return Self::any(&mut self.dice, &self.gradients).map(|brush| (&brush).into());
        }
        Self::any(&mut self.dice, &self.brushes).map(|brush| (&brush).into())
    }

    fn transform(&mut self) -> Option<Rc<dyn ITransform>> {
        if self.dice.next(2) == 0 {
            return Self::any(&mut self.dice, &self.turns).map(|turn| turn.into());
        }
        Self::any(&mut self.dice, &self.moves).map(|one| one.into())
    }

    /// Makes an object and gives it its first values.
    fn make(&mut self) {
        let is_bound = self.is_bound;
        match self.dice.next(5) {
            0 | 1 => {
                let brush = self.known(SolidColorBrush::new());
                write(is_bound, (*brush).upcast(), SolidColorBrush::color_property(), COLORS[self.dice.next(COLORS.len())]);
                write(is_bound, (*brush).upcast(), Brush::opacity_property(), self.dice.next(3) as f64 / 2.0);
                self.brushes.push(brush);
            }
            2 => {
                let brush = self.known(LinearGradientBrush::new());
                write(is_bound, (*brush).upcast(), Brush::opacity_property(), self.dice.next(3) as f64 / 2.0);
                self.gradients.push(brush);
            }
            3 => {
                let pen = self.known(Pen::new());
                write(is_bound, (*pen).upcast(), Pen::thickness_property(), self.dice.next(5) as f64);
                let brush = self.brush();
                write(is_bound, (*pen).upcast(), Pen::brush_property(), brush);
                self.pens.push(pen);
            }
            _ => {
                let turn = self.known(RotateTransform::new());
                write(is_bound, (*turn).upcast(), RotateTransform::angle_property(), self.dice.next(4) as f64 * 90.0);
                self.turns.push(turn);
                let one = self.known(TranslateTransform::new());
                write(is_bound, (*one).upcast(), TranslateTransform::x_property(), self.dice.next(9) as f64);
                self.moves.push(one);
            }
        }
    }

    /// Gives an object another value.
    fn change(&mut self) {
        let is_bound = self.is_bound;
        let color = COLORS[self.dice.next(COLORS.len())];
        let number = self.dice.next(5) as f64;
        match self.dice.next(8) {
            0..=2 => Self::any(&mut self.dice, &self.brushes).into_iter().for_each(|brush| write(is_bound, (*brush).upcast(), SolidColorBrush::color_property(), color)),
            3 => {
                let transform = self.transform();
                Self::any(&mut self.dice, &self.brushes).into_iter().for_each(|brush| write(is_bound, (*brush).upcast(), Brush::transform_property(), transform.clone()));
            }
            4 => Self::any(&mut self.dice, &self.pens).into_iter().for_each(|pen| write(is_bound, (*pen).upcast(), Pen::thickness_property(), number)),
            5 => {
                let brush = self.brush();
                Self::any(&mut self.dice, &self.pens).into_iter().for_each(|pen| write(is_bound, (*pen).upcast(), Pen::brush_property(), brush.clone()));
            }
            6 => Self::any(&mut self.dice, &self.turns).into_iter().for_each(|turn| write(is_bound, (*turn).upcast(), RotateTransform::angle_property(), number * 90.0)),
            _ => Self::any(&mut self.dice, &self.moves).into_iter().for_each(|one| write(is_bound, (*one).upcast(), TranslateTransform::x_property(), number)),
        }
    }

    /// Animates a value, or ends that.
    fn animate(&mut self) {
        let color = COLORS[self.dice.next(COLORS.len())];
        let ends = self.dice.next(2) == 0;
        let Some(brush) = Self::any(&mut self.dice, &self.brushes) else { return };
        if ends {
            self.animations.drain(..).for_each(|animation| animation.dispose());
        } else {
            self.animations.extend(brush.set_value_with_priority(SolidColorBrush::color_property(), color, BindingPriority::Animation));
        }
    }

    /// Has somebody listen to an object, or the last one who did stop.
    fn listen(&mut self) {
        let heard = self.heard.clone();
        let hears = move || heard.set(heard.get() + 1);
        let all = self.heard.clone();
        match self.dice.next(6) {
            0 => drop(self.listeners.pop()),
            1 | 2 => {
                let Some(brush) = Self::any(&mut self.dice, &self.brushes) else { return };
                self.listeners.push(Upcast::<Brush>::upcast(&*brush).invalidated(hears));
            }
            3 => {
                let Some(brush) = Self::any(&mut self.dice, &self.brushes) else { return };
                self.listeners.push(Upcast::<FerroObject>::upcast(&*brush).property_changed(move |_| all.set(all.get() + 1)));
            }
            4 => Self::any(&mut self.dice, &self.pens).into_iter().for_each(|pen| self.listeners.push(pen.invalidated(hears.clone()))),
            _ => Self::any(&mut self.dice, &self.turns).into_iter().for_each(|turn| self.listeners.push(turn.changed(hears.clone()))),
        }
    }

    /// What was drawn in each frame, and how often a listener heard something until then.
    fn frames(mut self) -> Vec<(Vec<String>, usize)> {
        let s = CompositorCanvas::new();
        let visuals: Vec<_> = (0..4).map(|at| Painted::new(at as f64 * 20.0, at == 3)).collect();
        visuals.iter().for_each(|visual| s.canvas.add(visual));
        let mut frames = Vec::new();
        for _ in 0..120 {
            let visual = visuals[self.dice.next(visuals.len())].clone();
            match self.dice.next(16) {
                0..=3 => self.make(),
                4..=6 => self.change(),
                7 | 8 => _ = visual.set_value(Painted::paint_property(), self.brush()),
                9 => _ = visual.set_value(Painted::stroke_property(), Self::any(&mut self.dice, &self.pens).map(|pen| pen.into())),
                10 => visual.set_render_transform(self.transform()),
                11 => self.animate(),
                12 => self.listen(),
                13 => {
                    // The brush of a visual gets another color in the frame that draws it first.
                    let Some(brush) = Self::any(&mut self.dice, &self.brushes) else { continue };
                    let (is_bound, color) = (self.is_bound, COLORS[self.dice.next(COLORS.len())]);
                    visual.set_value(Painted::paint_property(), Some((&brush).into()));
                    *visual.then.borrow_mut() = Some(Box::new(move || write(is_bound, (*brush).upcast(), SolidColorBrush::color_property(), color)));
                    visual.invalidate_visual();
                }
                _ => {
                    s.render_interface.log().clear();
                    s.run_jobs();
                    frames.push((s.render_interface.log().take(), self.heard.get()));
                }
            }
        }
        frames
    }
}

#[test]
fn values_nobody_uses_yet_need_no_handler() {
    bind();
    for seed in 1..=60 {
        let run = |is_bound| {
            WATCHED.with(|watched| watched.borrow_mut().clear());
            History::new(is_bound, 0x9E37_79B9_7F4A_7C15_u64.wrapping_mul(seed)).frames()
        };
        assert_eq!(run(true), run(false), "history {seed}");
    }
    assert!(QUIET.get() > 1000, "{} values were written without a handler", QUIET.get());
}

/// What is used is told, whatever begins the use, and also where the binding makes its record after that.
#[test]
fn the_binding_hears_that_the_use_begins() {
    bind();
    let color = SolidColorBrush::color_property().as_property().id();
    let is_told = |of: &dyn Fn(&Ref<SolidColorBrush>)| {
        WATCHED.with(|watched| watched.borrow_mut().clear());
        let (brush, late) = (SolidColorBrush::new(), SolidColorBrush::new());
        Upcast::<FerroObject>::upcast(&*brush).set_record_number(7);
        of(&brush);
        of(&late);
        let told = WATCHED.with(|watched| watched.borrow().get(&7).is_some_and(|marks| marks.have(color)));
        assert_eq!(watched_by((*late).upcast()).have(color), told);
        told
    };
    let s = CompositorCanvas::new();
    assert!(!is_told(&|_| {}));
    assert!(!is_told(&|brush| brush.set_color(Colors::RED)));
    assert!(!is_told(&|brush| _ = Pen::with_brush(Some(brush.into()), 1.0)), "a pen nobody uses does not use its brush");
    assert!(is_told(&|brush| _ = Upcast::<Brush>::upcast(&**brush).invalidated(|| {}).detach()));
    assert!(is_told(&|brush| _ = BrushExtensions::to_immutable(&brush.into())));
    assert!(is_told(&|brush| Upcast::<Brush>::upcast(&**brush).add_ref_on_compositor(&s.compositor)));
    let told = |object: &FerroObject| WATCHED.with(|watched| watched.borrow().get(&object.record_number()).is_some_and(|marks| *marks == Marks::ALL));
    let (pen, turn) = (Pen::new(), RotateTransform::new());
    pen.set_record_number(8);
    turn.set_record_number(9);
    assert!(!told((*pen).upcast()) && !told((*turn).upcast()));
    let visual = Painted::new(0.0, false);
    visual.set_value(Painted::stroke_property(), Some(pen.clone().into()));
    visual.set_render_transform(Some(turn.clone().into()));
    assert!(told((*pen).upcast()));
    assert!(!told((*turn).upcast()), "a visual in no tree does not listen to its transform");
    s.canvas.add(&visual);
    assert!(told((*turn).upcast()));
}

/// The effects of a change are asked for all elements of a class at once, and a visual with a value of its own does not follow the one of the change. The
/// question begins no use; a visual that follows a pen or a transform begins it, once for each value.
#[test]
fn the_question_whether_a_value_is_followed_begins_no_use() {
    bind();
    let (pen, turn, other) = (Pen::new(), RotateTransform::new(), RotateTransform::new());
    let brush = SolidColorBrush::new();
    let objects: [&FerroObject; 4] = [(*pen).upcast(), (*turn).upcast(), (*other).upcast(), (*brush).upcast()];
    for (number, object) in objects.iter().enumerate() {
        object.set_record_number(20 + number as u32);
    }
    let pen: Option<Rc<dyn IPen>> = Some((&pen).into());
    let turn: Option<Rc<dyn ITransform>> = Some((&turn).into());
    let other: Option<Ref<Transform>> = Some(other.clone().upcast());
    let brush: Option<Rc<dyn IBrush>> = Some((&brush).into());
    let values: [(&dyn std::any::Any, usize); 4] = [(&pen, 1), (&turn, 1), (&other, 1), (&brush, 0)];
    let visual = Painted::new(0.0, false);
    for (at, (value, begins)) in values.into_iter().enumerate() {
        let begun = BEGUN.get();
        assert!(Visual::is_followed(value));
        assert_eq!(BEGUN.get(), begun, "value {at} was asked for only");
        visual.follow_value(Painted::stroke_property().as_property(), value);
        assert_eq!(BEGUN.get() - begun, begins, "value {at}");
    }
}
