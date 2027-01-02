//! What a show looks like, as visuals of the compositor: one for what is behind the shapes, one for
//! every shape that an animation changes, and one for every few of the others. A shape that moves,
//! turns, grows or fades is not drawn again: the compositor changes the transform and the opacity
//! of its visual. Only what an effect draws differently, such as a wipe, is recorded in each frame,
//! and nothing else of the slide with it.

use super::session::{OpenPlayer, ShowSession};
use crate::slide_view::fit;
use crate::surface::{Content, SlideLayer, CHUNK};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::ImmutableTransform;
use ferroui_base::media::{Brushes, ITransform};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Matrix, Rect, Ref, RelativePoint, Size,
    StyledElementImpl, VisualImpl,
};
use ferroui_controls::automation::peers::AutomationPeer;
use ferroui_controls::{Border, Canvas, Control, ControlImpl, Panel, PanelImpl};
use ferroui_presentation::render::{LaidSheet, ShapeLook, SlideRenderer, States};
use ferroui_presentation::show::ShowLook;
use ferroui_presentation::timing::{State, Target};
use rustc_hash::FxHashSet;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A visual with one animated shape.
struct Slot {
    layer: Ref<SlideLayer>,
    shape: usize,
    look: ShapeLook,
    /// The states the shape was recorded in; `None` when it was recorded without any.
    recorded: Option<Vec<(Target, State)>>,
}

/// Shows a slide in the middle of a show, in the size of the slide. It draws only and does not take
/// part in hit tests.
#[repr(C)]
pub struct ShowSurface {
    base: Panel,
    behind: Ref<SlideLayer>,
    /// The two slides of a transition.
    passing: Ref<SlideLayer>,
    /// The videos, over everything else, and behind them what hides the slide when one covers it.
    players: Ref<Canvas>,
    cover: Ref<Border>,
    sheet: RefCell<Option<Rc<LaidSheet>>>,
    animated: RefCell<FxHashSet<u32>>,
    slots: RefCell<Vec<Slot>>,
    size: Cell<Size>,
    is_passing: Cell<bool>,
    /// How many layers were recorded, for the tests.
    recorded: Cell<usize>,
}

ferro_class!(ShowSurface: Panel);
ferroui_base::ferro_class_info!(ShowSurface { new: ShowSurface::new });
ferro_impl_classes!(ShowSurface: StyledElementImpl, InteractiveImpl, FerroObjectImpl, PanelImpl);
ferro_impl_classes!(ShowSurface: InputElementImpl, VisualImpl);

#[ferroui_base::ferro_override]
impl ControlImpl for ShowSurface {
    fn on_create_automation_peer(this: &Self) -> Ref<AutomationPeer> {
        crate::automation::show_peer(this)
    }
}

impl LayoutableImpl for ShowSurface {
    fn measure_override(this: &Self, _available: Size) -> Size {
        let size = this.size.get();
        this.children().for_each(|child| child.measure(size));
        size
    }

    fn arrange_override(this: &Self, _final: Size) -> Size {
        let size = this.size.get();
        this.children().for_each(|child| child.arrange(Rect::from_size(size)));
        size
    }
}

impl ShowSurface {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Panel::construct(),
            behind: SlideLayer::of_show(),
            passing: SlideLayer::of_show(),
            players: Canvas::new(),
            cover: Border::new(),
            sheet: RefCell::default(),
            animated: RefCell::default(),
            slots: RefCell::default(),
            size: Cell::default(),
            is_passing: Cell::new(false),
            recorded: Cell::new(0),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this.children().add(this.behind.clone());
        this.children().add(this.passing.clone());
        this.children().add(this.players.clone());
        this.cover.set_background(Some(Brushes::black()));
        this.cover.set_z_index(1);
        this
    }

    /// The slide that is shown, if there is one.
    pub(crate) fn sheet(&self) -> Option<Rc<LaidSheet>> {
        self.sheet.borrow().clone()
    }

    /// How often a layer was recorded since the control was made.
    pub fn recorded(&self) -> usize {
        self.recorded.get()
    }

    /// Shows what is seen of a show now.
    pub fn show(&self, session: &ShowSession) {
        let look = session.look();
        let is_new = match (&*look, &*self.sheet.borrow()) {
            (ShowLook::Slide(sheet, _), Some(known)) => !Rc::ptr_eq(sheet, known),
            _ => true,
        };
        if is_new {
            *self.animated.borrow_mut() = session.read(|show| show.animated_shapes());
        }
        self.set_look(session.renderer(), &look, session.slide_size());
        if is_new {
            crate::automation::refresh(self);
        }
    }

    /// Shows a slide whose shapes are in states, such as the one that comes next.
    pub fn show_slide(&self, renderer: &Rc<SlideRenderer>, slide: Option<(Rc<LaidSheet>, States)>, size: Size) {
        let look = match slide {
            Some((sheet, states)) => {
                let animated: FxHashSet<u32> = states.keys().filter_map(Target::shape).collect();
                let is_same = self.sheet.borrow().as_ref().is_some_and(|known| Rc::ptr_eq(known, &sheet));
                if !is_same || !animated.is_subset(&self.animated.borrow()) {
                    *self.animated.borrow_mut() = animated;
                    *self.sheet.borrow_mut() = None;
                }
                ShowLook::Slide(sheet, states)
            }
            None => ShowLook::Nothing,
        };
        self.set_look(renderer, &look, size);
    }

    fn set_look(&self, renderer: &Rc<SlideRenderer>, look: &ShowLook, size: Size) {
        if self.size.replace(size) != size {
            self.invalidate_measure();
        }
        let has_slide = matches!(look, ShowLook::Slide(..));
        let is_passing = matches!(look, ShowLook::Passing(_));
        self.behind.set_opacity(f64::from(u8::from(has_slide)));
        self.passing.set_opacity(f64::from(u8::from(is_passing)));
        match look {
            ShowLook::Slide(sheet, states) => {
                let is_same = self.sheet.borrow().as_ref().is_some_and(|known| Rc::ptr_eq(known, sheet));
                if !is_same {
                    self.set_sheet(renderer, sheet);
                }
                self.set_states(renderer, sheet, states);
            }
            ShowLook::Passing(scene) => {
                self.clear();
                self.count_record();
                self.passing.set(renderer, Content::Scene(Rc::clone(scene)), false);
            }
            ShowLook::Nothing => self.clear(),
        }
        if self.is_passing.replace(is_passing) && !is_passing {
            // The pictures of the two slides are large.
            self.passing.set(renderer, Content::Nothing, false);
        }
    }

    /// Puts the videos that are open where their shapes are, and the players of sounds that need a
    /// place in the window where nobody sees them.
    pub(crate) fn show_players(&self, session: &ShowSession) {
        let children = self.players.children();
        let open: Vec<(OpenPlayer, Ref<Control>)> = session
            .players()
            .into_iter()
            .filter_map(|open| open.player.control().map(|control| (open, control)))
            .collect();
        let cover = self.cover.clone().upcast::<Control>();
        let is_covered = open.iter().any(|(open, _)| open.is_full_screen);
        for child in children.to_vec() {
            let is_cover = is_covered && Ref::ptr_eq(&cover, &child);
            if !is_cover && !open.iter().any(|(_, control)| Ref::ptr_eq(control, &child)) {
                children.remove(child);
            }
        }
        let whole = session.slide_size();
        if is_covered {
            self.cover.set_width(whole.width);
            self.cover.set_height(whole.height);
            if !children.to_vec().iter().any(|child| Ref::ptr_eq(child, &cover)) {
                children.add(cover);
            }
        }
        for (open, control) in open {
            control.set_opacity(f64::from(u8::from(open.is_seen)));
            if let Some(laid) = &open.shape {
                let size = laid.size();
                let (size, place) = match fit(size, whole).filter(|_| open.is_full_screen) {
                    Some(scale) => {
                        let size = Size::new(size.width * scale, size.height * scale);
                        let (left, top) = ((whole.width - size.width) / 2.0, (whole.height - size.height) / 2.0);
                        (size, Matrix::create_translation(left, top))
                    }
                    None => (size, laid.to_sheet()),
                };
                control.set_width(size.width);
                control.set_height(size.height);
                control.set_z_index(if open.is_full_screen { 2 } else { 0 });
                control.set_render_transform_origin(RelativePoint::TOP_LEFT);
                let transform: Rc<dyn ITransform> = Rc::new(ImmutableTransform::new(place));
                control.set_render_transform(Some(transform));
            }
            if !children.to_vec().iter().any(|child| Ref::ptr_eq(child, &control)) {
                children.add(control);
            }
        }
    }

    pub(crate) fn hide_players(&self) {
        self.players.children().clear();
    }

    fn count_record(&self) {
        self.recorded.set(self.recorded.get() + 1);
    }

    fn clear(&self) {
        *self.sheet.borrow_mut() = None;
        self.slots.borrow_mut().clear();
        let children = self.children();
        while children.count() > 3 {
            children.remove_at(children.count() - 3);
        }
    }

    /// Makes the layers of a slide.
    fn set_sheet(&self, renderer: &Rc<SlideRenderer>, sheet: &Rc<LaidSheet>) {
        self.clear();
        *self.sheet.borrow_mut() = Some(Rc::clone(sheet));
        self.count_record();
        self.behind.set(renderer, Content::Behind(Rc::clone(sheet)), false);
        let animated = self.animated.borrow();
        let children = self.children();
        let add = |layer: &Ref<SlideLayer>| children.insert(children.count() - 2, layer.clone().upcast::<Control>());
        let mut slots = Vec::new();
        let mut from = 0;
        for index in 0..=sheet.shapes.len() {
            let is_animated = sheet.shapes.get(index).is_some_and(|laid| {
                let mut is_animated = false;
                laid.shape.visit(&mut |shape| is_animated |= animated.contains(&shape.id));
                is_animated
            });
            let is_end = index == sheet.shapes.len() || is_animated;
            if from < index && (is_end || index - from == CHUNK) {
                let layer = SlideLayer::of_show();
                layer.set(renderer, Content::Shapes(Rc::clone(sheet), from..index), false);
                add(&layer);
                self.count_record();
                from = index;
            }
            if is_animated {
                let layer = SlideLayer::of_show();
                layer.set(renderer, Content::Shapes(Rc::clone(sheet), index..index + 1), false);
                add(&layer);
                self.count_record();
                slots.push(Slot { layer, shape: index, look: ShapeLook::Plain, recorded: None });
                from = index + 1;
            }
        }
        *self.slots.borrow_mut() = slots;
    }

    fn set_states(&self, renderer: &Rc<SlideRenderer>, sheet: &Rc<LaidSheet>, states: &States) {
        for slot in &mut *self.slots.borrow_mut() {
            let laid = &sheet.shapes[slot.shape];
            let look = renderer.look_of(sheet, laid, states);
            if look == slot.look {
                continue;
            }
            let (transform, opacity) = match &look {
                ShapeLook::Plain | ShapeLook::Drawn(_) => (Matrix::IDENTITY, 1.0),
                ShapeLook::Gone => (Matrix::IDENTITY, 0.0),
                ShapeLook::Posed { transform, opacity } => (*transform, *opacity),
            };
            match &look {
                ShapeLook::Drawn(states) => {
                    if slot.recorded.as_ref() != Some(states) {
                        let scene = Rc::new(renderer.drawn_look(sheet, laid, states));
                        slot.layer.set(renderer, Content::Scene(scene), false);
                        slot.recorded = Some(states.clone());
                        self.count_record();
                    }
                }
                // What is not seen stays as it was recorded.
                ShapeLook::Gone => {}
                ShapeLook::Plain | ShapeLook::Posed { .. } => {
                    if slot.recorded.take().is_some() {
                        let range = slot.shape..slot.shape + 1;
                        slot.layer.set(renderer, Content::Shapes(Rc::clone(sheet), range), false);
                        self.count_record();
                    }
                }
            }
            slot.layer.set_opacity(opacity);
            let transform: Option<Rc<dyn ITransform>> = match transform.is_identity() {
                true => None,
                false => Some(Rc::new(ImmutableTransform::new(transform))),
            };
            slot.layer.set_render_transform(transform);
            slot.look = look;
        }
    }
}
