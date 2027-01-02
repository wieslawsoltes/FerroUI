//! A show as the audience sees it, with the keys, the pointer and the menu of the speaker.

use super::ink::{Overlay, ShowInkLayer};
use super::session::{ShowChange, ShowSession, ShowTool};
use super::surface::ShowSurface;
use crate::session::PresentationSession;
use crate::slide_list::SlideList;
use crate::slide_view::fit;
use crate::util::open_address;
use ferroui_base::input::{
    Cursor, InputElement, InputElementImpl, InputElementImplExt, Key, KeyEventArgs, KeyModifiers, PointerEventArgs,
    PointerPressedEventArgs, PointerReleasedEventArgs, PointerType, PointerUpdateKind, PointerWheelEventArgs,
    StandardCursorType,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{HorizontalAlignment, LayoutableImpl, Orientation, VerticalAlignment};
use ferroui_base::media::immutable::ImmutableTransform;
use ferroui_base::media::{Brushes, Color, ITransform, StreamGeometry};
use ferroui_base::reactive::Subscription;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, AnyValue, FerroObjectImpl, Matrix, Point, Rect, Ref, RelativePoint,
    Size, StyledElementImpl, Thickness, VisualImpl,
};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    Border, Button, Canvas, Control, ControlImpl, MenuFlyout, MenuItem, MenuItemToggleType, Panel, PanelImpl, PathIcon,
    Separator, StackPanel, TextBlock, ThemeVariantScope, ToolTip,
};
use ferroui_presentation::show::{Curtain, LinkAction, ShowKind, ShowLook};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// How long the pointer stays after it moved.
const IDLE: Duration = Duration::from_secs(3);

/// The colors of the pen in the menu.
const INKS: [(&str, u32); 10] = [
    ("Black", 0xFF00_0000),
    ("White", 0xFFFF_FFFF),
    ("Dark Red", 0xFFC0_0000),
    ("Red", 0xFFFF_0000),
    ("Orange", 0xFFFF_C000),
    ("Yellow", 0xFFFF_FF00),
    ("Green", 0xFF00_B050),
    ("Light Blue", 0xFF00_B0F0),
    ("Blue", 0xFF00_70C0),
    ("Purple", 0xFF70_30A0),
];

/// What the button that is held does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Press {
    #[default]
    None,
    /// A click, as long as the pointer stays near.
    Click {
        from: Point,
        is_touch: bool,
    },
    /// The part of the slide that is seen is moved.
    Pan {
        last: Point,
    },
    Draw,
    Erase,
    /// The pointer is a laser while the button is held.
    Laser,
}

/// What an entry of the menu does.
type Run = Rc<dyn Fn(&Rc<ShowSession>, &SlideShowView)>;

/// What a button does; the control is the button.
type RunButton = fn(&SlideShowView, &Rc<ShowSession>, &Control);

/// An entry of the menu.
enum Entry {
    Line,
    Item { name: String, keys: &'static str, is_on: bool, is_enabled: bool, run: Run },
    Menu(&'static str, Vec<Entry>),
}

fn item(name: &str, keys: &'static str, run: impl Fn(&Rc<ShowSession>, &SlideShowView) + 'static) -> Entry {
    Entry::Item { name: name.to_owned(), keys, is_on: false, is_enabled: true, run: Rc::new(run) }
}

impl Entry {
    fn on(mut self, value: bool) -> Self {
        if let Entry::Item { is_on, .. } = &mut self {
            *is_on = value;
        }
        self
    }

    fn enabled(mut self, value: bool) -> Self {
        if let Entry::Item { is_enabled, .. } = &mut self {
            *is_enabled = value;
        }
        self
    }
}

/// Shows a running show as large as it fits, black around it. The show goes on with a click, the
/// wheel and the keys of other programs for presentations; a menu and some buttons have the rest.
///
/// Several views can show one [`ShowSession`], such as one for the audience and one for the speaker.
#[repr(C)]
pub struct SlideShowView {
    base: Panel,
    session: RefCell<Option<Rc<ShowSession>>>,
    changes: RefCell<Vec<Subscription>>,
    /// Everything that is in the coordinates of the slide.
    stage: Ref<Panel>,
    surface: Ref<ShowSurface>,
    media: Ref<Canvas>,
    ink: Ref<ShowInkLayer>,
    stroke: Ref<ShowInkLayer>,
    pointer: Ref<ShowInkLayer>,
    message: Ref<TextBlock>,
    bar: Ref<StackPanel>,
    grid: Ref<Border>,
    list: Ref<SlideList>,
    /// The scale of the slide, and where its corner is.
    place: Cell<(f64, Point)>,
    press: Cell<Press>,
    /// The next click makes the slide larger around it.
    is_zooming: Cell<bool>,
    is_companion: Cell<bool>,
    /// Whether the pointer hides when it rests; `None` when it is always hidden.
    hides_pointer: Cell<Option<bool>>,
    is_idle: Cell<bool>,
    idle: RefCell<Option<Subscription>>,
    cursor: Cell<Option<StandardCursorType>>,
    /// The number of a slide that is typed.
    typed: Cell<usize>,
}

ferro_class!(SlideShowView: Panel);
ferroui_base::ferro_class_info!(SlideShowView {
    new: SlideShowView::new,
    markup: { namespace: "FerroUI.Controls" },
});
ferro_impl_classes!(SlideShowView: StyledElementImpl, InteractiveImpl, ControlImpl, FerroObjectImpl, PanelImpl);
ferro_impl_classes!(SlideShowView: VisualImpl);

impl LayoutableImpl for SlideShowView {
    fn measure_override(this: &Self, available: Size) -> Size {
        let slide = this.slide_size();
        this.stage.measure(slide);
        for child in [this.message.cast::<Control>(), this.bar.cast(), this.grid.cast()].into_iter().flatten() {
            child.measure(available);
        }
        let scale = fit(slide, available).unwrap_or(1.0);
        Size::new(slide.width * scale, slide.height * scale)
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let slide = this.slide_size();
        this.stage.arrange(Rect::from_size(slide));
        this.place_stage(final_size);
        let area = Rect::from_size(final_size);
        for child in [this.message.cast::<Control>(), this.bar.cast(), this.grid.cast()].into_iter().flatten() {
            child.arrange(area);
        }
        final_size
    }
}

impl InputElementImpl for SlideShowView {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        Self::parent_on_pointer_pressed(this, e);
        if e.handled() || this.has_all_slides() {
            return;
        }
        this.focus();
        this.show_pointer();
        let at = e.get_position(Some(this));
        match e.get_current_point(Some(this)).properties.pointer_update_kind {
            PointerUpdateKind::LeftButtonPressed => {
                let is_touch = e.pointer().type_() == PointerType::Touch;
                let is_laser = e.key_modifiers().contains(KeyModifiers::CONTROL);
                this.press_left(at, is_touch, is_laser);
                e.pointer().capture(Some(&this.to_ref().upcast()));
            }
            PointerUpdateKind::XButton1Pressed => this.with(|session| session.previous()),
            PointerUpdateKind::XButton2Pressed => this.with(|session| session.next()),
            _ => return,
        }
        e.set_handled(true);
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_moved(this, e);
        if !this.has_all_slides() {
            this.show_pointer();
            this.move_pointer(e.get_position(Some(this)));
        }
    }

    fn on_pointer_exited(this: &Self, e: &PointerEventArgs) {
        Self::parent_on_pointer_exited(this, e);
        this.with(|session| {
            session.set_laser(None);
            session.hover(None);
        });
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        Self::parent_on_pointer_released(this, e);
        if this.has_all_slides() {
            return;
        }
        let at = e.get_position(Some(this));
        match e.initial_press_mouse_button() {
            ferroui_base::input::MouseButton::Left => {
                this.release(at);
                e.pointer().capture(None);
                e.set_handled(true);
            }
            ferroui_base::input::MouseButton::Right => {
                this.show_menu();
                e.set_handled(true);
            }
            _ => {}
        }
    }

    fn on_pointer_wheel_changed(this: &Self, e: &PointerWheelEventArgs) {
        Self::parent_on_pointer_wheel_changed(this, e);
        if e.handled() || this.has_all_slides() {
            return;
        }
        let Some(session) = this.session() else { return };
        let by = e.delta().y;
        if e.key_modifiers().contains(KeyModifiers::CONTROL) {
            let (factor, area) = session.zoom();
            let point = this.to_slide(e.get_position(Some(this)));
            let larger = factor * 1.25_f64.powf(by);
            // The point under the pointer stays where it is.
            let center = area.center();
            let rest = factor / larger.clamp(1.0, 4.0);
            let middle = Point::new(point.x + (center.x - point.x) * rest, point.y + (center.y - point.y) * rest);
            session.set_zoom(larger, middle);
        } else if by < 0.0 {
            session.next();
        } else if by > 0.0 {
            session.previous();
        }
        e.set_handled(true);
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        if !e.handled() && this.key_down(e) {
            e.set_handled(true);
        }
        Self::parent_on_key_down(this, e);
    }
}

impl SlideShowView {
    fn static_constructor() {
        InputElement::focusable_property().override_default_value::<SlideShowView>(true);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Panel::construct(),
            session: RefCell::default(),
            changes: RefCell::default(),
            stage: Panel::new(),
            surface: ShowSurface::new(),
            media: Canvas::new(),
            ink: ShowInkLayer::of(Overlay::Ink),
            stroke: ShowInkLayer::of(Overlay::Stroke),
            pointer: ShowInkLayer::of(Overlay::Pointer),
            message: TextBlock::new(),
            bar: StackPanel::new(),
            grid: Border::new(),
            list: SlideList::new(),
            place: Cell::new((1.0, Point::default())),
            press: Cell::default(),
            is_zooming: Cell::new(false),
            is_companion: Cell::new(false),
            hides_pointer: Cell::new(Some(true)),
            is_idle: Cell::new(false),
            idle: RefCell::default(),
            cursor: Cell::new(None),
            typed: Cell::new(0),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_clip_to_bounds(true);
        this.set_background(Some(Brushes::black()));
        this.stage.set_is_hit_test_visible(false);
        this.stage.set_clip_to_bounds(true);
        this.stage.set_render_transform_origin(RelativePoint::TOP_LEFT);
        let stage = this.stage.children();
        stage.add(this.surface.clone());
        stage.add(this.media.clone());
        for layer in [&this.ink, &this.stroke, &this.pointer] {
            stage.add(layer.clone());
        }
        this.message.set_is_visible(false);
        this.message.set_is_hit_test_visible(false);
        this.message.set_text(Some("End of slide show, click to exit."));
        this.message.set_foreground(Some(Brushes::white()));
        this.message.set_horizontal_alignment(HorizontalAlignment::Center);
        this.message.set_margin(Thickness::uniform(12.0));
        this.make_bar();
        this.make_grid();
        let children = this.children();
        children.add(this.stage.clone());
        children.add(this.message.clone());
        children.add(this.bar.clone());
        children.add(this.grid.clone());
        this
    }

    pub fn session(&self) -> Option<Rc<ShowSession>> {
        self.session.borrow().clone()
    }

    fn with(&self, run: impl FnOnce(&Rc<ShowSession>)) {
        if let Some(session) = self.session() {
            run(&session);
        }
    }

    /// Shows a show, or nothing.
    pub fn set_session(&self, session: Option<&Rc<ShowSession>>) {
        self.changes.borrow_mut().clear();
        *self.session.borrow_mut() = session.cloned();
        self.media.children().clear();
        for layer in [&self.ink, &self.stroke, &self.pointer] {
            layer.set_session(session);
        }
        self.list.set_session(None);
        self.hide_all_slides();
        self.invalidate_measure();
        let Some(session) = session else { return };
        let weak = self.to_ref().downgrade();
        let changed = session.changed(move |change| {
            if let Some(this) = weak.upgrade() {
                this.on_changed(change);
            }
        });
        let weak = self.to_ref().downgrade();
        let opened = session.link_opened(move |address| {
            if let Some(this) = weak.upgrade().filter(|this| !this.is_companion.get()) {
                open_address(&this, address);
            }
        });
        self.changes.borrow_mut().extend([changed, opened]);
        self.on_changed(ShowChange { look: true, media: true, options: true, ..ShowChange::default() });
    }

    /// Makes the view one that is beside another one of the same show: it has no buttons of its
    /// own, its pointer does not hide, and the other one plays the videos and follows the links.
    pub fn set_is_companion(&self, value: bool) {
        self.is_companion.set(value);
        self.hides_pointer.set(Some(!value));
        self.set_has_buttons(!value);
    }

    /// Whether some buttons are seen while the pointer moves.
    pub fn set_has_buttons(&self, value: bool) {
        self.bar.set_is_visible(value);
    }

    /// How many visuals were recorded since the view was made, for measurements.
    pub fn recorded(&self) -> usize {
        self.surface.recorded()
    }

    fn slide_size(&self) -> Size {
        self.session.borrow().as_ref().map_or(Size::new(960.0, 540.0), |session| session.slide_size())
    }

    fn on_changed(&self, change: ShowChange) {
        let Some(session) = self.session() else { return };
        if change.look || change.slide {
            self.surface.show(&session);
            self.message.set_is_visible(session.is_over() && !change.ended);
        }
        if change.look || change.options {
            let is_white = session.read(|show| show.curtain()) == Curtain::White;
            self.set_background(Some(if is_white { Brushes::white() } else { Brushes::black() }));
        }
        if change.ink || change.slide || change.look && !matches!(*session.look(), ShowLook::Slide(..)) {
            self.ink.invalidate_visual();
        }
        if change.stroke || change.slide {
            self.stroke.invalidate_visual();
        }
        if change.pointer || change.slide {
            self.pointer.invalidate_visual();
        }
        if change.zoom {
            self.place_stage(self.bounds().size());
        }
        if change.media && !self.is_companion.get() {
            self.show_media(&session);
        }
        if change.options || change.slide {
            self.update_cursor(None);
        }
    }

    /// Puts the part of the slide that is seen in the middle.
    fn place_stage(&self, area: Size) {
        let slide = self.slide_size();
        let Some(scale) = fit(slide, area) else { return };
        let (factor, seen) = self.session.borrow().as_ref().map_or((1.0, Rect::default()), |session| session.zoom());
        let whole = scale * factor;
        // At a larger scale the slide also fills what is black beside it.
        let along = |area: f64, slide: f64, from: f64| {
            let length = slide * whole;
            let centered = (area - slide * scale) / 2.0 - from * whole;
            if length <= area {
                (area - length) / 2.0
            } else {
                centered.clamp(area - length, 0.0)
            }
        };
        // A show is as sharp as it can be when its pixels are those of the screen.
        let pixels = ferroui_controls::TopLevel::get_top_level(Some(self)).map_or(1.0, |top| top.render_scaling());
        let on_pixel = |place: f64| (place * pixels).round() / pixels;
        let origin = Point::new(
            on_pixel(along(area.width, slide.width, seen.x)),
            on_pixel(along(area.height, slide.height, seen.y)),
        );
        self.place.set((whole, origin));
        let matrix = Matrix::create_scale(whole, whole) * Matrix::create_translation(origin.x, origin.y);
        let transform: Rc<dyn ITransform> = Rc::new(ImmutableTransform::new(matrix));
        self.stage.set_render_transform(Some(transform));
        if !self.is_companion.get() {
            // The pictures of transitions are as sharp as the screen.
            self.with(|session| session.act_quietly(|show| show.set_scale(whole * pixels)));
        }
    }

    /// The point of the slide at a point of the view.
    pub fn to_slide(&self, point: Point) -> Point {
        let (scale, origin) = self.place.get();
        Point::new((point.x - origin.x) / scale, (point.y - origin.y) / scale)
    }

    /// Where the videos are, and the players of sounds that need a place.
    fn show_media(&self, session: &ShowSession) {
        let children = self.media.children();
        let players = session.players();
        let controls: Vec<(Option<_>, Ref<Control>)> =
            players.iter().filter_map(|(laid, player)| Some((laid.clone(), player.control()?))).collect();
        for child in children.to_vec() {
            if !controls.iter().any(|(_, control)| Ref::ptr_eq(control, &child)) {
                children.remove(child);
            }
        }
        for (laid, control) in controls {
            match laid {
                Some(laid) => {
                    let size = laid.size();
                    control.set_width(size.width);
                    control.set_height(size.height);
                    control.set_opacity(1.0);
                    control.set_render_transform_origin(RelativePoint::TOP_LEFT);
                    let transform: Rc<dyn ITransform> = Rc::new(ImmutableTransform::new(laid.to_sheet()));
                    control.set_render_transform(Some(transform));
                }
                None => control.set_opacity(0.0),
            }
            if !children.to_vec().iter().any(|child| Ref::ptr_eq(child, &control)) {
                children.add(control);
            }
        }
    }

    // The pointer.

    fn press_left(&self, at: Point, is_touch: bool, is_laser: bool) {
        let Some(session) = self.session() else { return };
        let point = self.to_slide(at);
        let press = match session.tool() {
            _ if is_laser => {
                session.set_laser(Some(point));
                Press::Laser
            }
            _ if self.is_zooming.get() => Press::Click { from: at, is_touch },
            ShowTool::Arrow | ShowTool::Laser => Press::Click { from: at, is_touch },
            ShowTool::Pen | ShowTool::Highlighter => {
                session.begin_stroke(point);
                Press::Draw
            }
            ShowTool::Eraser => {
                session.erase(point, 6.0);
                Press::Erase
            }
        };
        self.press.set(press);
    }

    fn move_pointer(&self, at: Point) {
        let Some(session) = self.session() else { return };
        let point = self.to_slide(at);
        match self.press.get() {
            Press::Draw => session.extend_stroke(point),
            Press::Erase => session.erase(point, 6.0),
            Press::Laser => session.set_laser(Some(point)),
            Press::Click { from, .. } => {
                let is_far = (at.x - from.x).hypot(at.y - from.y) > 6.0;
                if is_far && session.zoom().0 > 1.0 {
                    self.press.set(Press::Pan { last: from });
                    self.move_pointer(at);
                }
            }
            Press::Pan { last } => {
                let scale = self.place.get().0;
                let (factor, area) = session.zoom();
                let center = area.center();
                let center = Point::new(center.x - (at.x - last.x) / scale, center.y - (at.y - last.y) / scale);
                session.set_zoom(factor, center);
                self.press.set(Press::Pan { last: at });
            }
            Press::None if session.tool() == ShowTool::Arrow => session.hover(Some(point)),
            Press::None => {}
        }
        if session.tool() == ShowTool::Laser {
            session.set_laser(Some(point));
        }
        self.update_cursor(Some(point));
    }

    fn release(&self, at: Point) {
        let Some(session) = self.session() else { return };
        match self.press.take() {
            Press::Click { from, is_touch } => {
                let (x, y) = (at.x - from.x, at.y - from.y);
                if is_touch && x.abs() > 50.0 && x.abs() > y.abs() {
                    // A finger goes over the slides as over the pages of a book.
                    if x < 0.0 {
                        session.next();
                    } else {
                        session.previous();
                    }
                } else if self.is_zooming.take() {
                    session.set_zoom(2.0, self.to_slide(at));
                    self.update_cursor(None);
                } else if x.hypot(y) <= 12.0 {
                    session.click(self.to_slide(at));
                }
            }
            Press::Draw => session.end_stroke(),
            Press::Laser if session.tool() != ShowTool::Laser => session.set_laser(None),
            _ => {}
        }
    }

    /// The pointer is seen for a while after it moved.
    fn show_pointer(&self) {
        let is_idle = self.is_idle.replace(false);
        if self.hides_pointer.get() != Some(true) {
            return;
        }
        if is_idle {
            self.bar.set_opacity(1.0);
            self.update_cursor(None);
        } else if self.bar.opacity() != 1.0 {
            self.bar.set_opacity(1.0);
        }
        let weak = self.to_ref().downgrade();
        let hide = move || {
            if let Some(this) = weak.upgrade() {
                this.is_idle.set(true);
                this.bar.set_opacity(0.0);
                this.update_cursor(None);
            }
        };
        *self.idle.borrow_mut() = Some(DispatcherTimer::run_once(hide, IDLE, DispatcherPriority::BACKGROUND));
    }

    fn update_cursor(&self, point: Option<Point>) {
        let Some(session) = self.session() else { return };
        let is_hidden = self.hides_pointer.get().is_none() || self.is_idle.get();
        let cursor = match session.tool() {
            _ if self.is_zooming.get() => StandardCursorType::Cross,
            ShowTool::Laser => StandardCursorType::None,
            _ if matches!(self.press.get(), Press::Laser) => StandardCursorType::None,
            ShowTool::Pen | ShowTool::Highlighter | ShowTool::Eraser => StandardCursorType::Cross,
            ShowTool::Arrow if is_hidden => StandardCursorType::None,
            ShowTool::Arrow => match point {
                Some(point) if session.link_at(point).is_some() => StandardCursorType::Hand,
                None if self.cursor.get() == Some(StandardCursorType::Hand) => StandardCursorType::Hand,
                _ => StandardCursorType::Arrow,
            },
        };
        if self.cursor.replace(Some(cursor)) != Some(cursor) {
            self.set_cursor(Some(Cursor::new(cursor)));
        }
    }

    /// Lets the next click make the slide larger around it, or shows the whole slide again.
    pub fn toggle_zoom(&self) {
        let Some(session) = self.session() else { return };
        if session.zoom().0 > 1.0 {
            session.set_zoom(1.0, Point::default());
        } else {
            self.is_zooming.set(!self.is_zooming.get());
        }
        self.update_cursor(None);
    }

    // The keys.

    fn key_down(&self, e: &KeyEventArgs) -> bool {
        let Some(session) = self.session() else { return false };
        if self.has_all_slides() {
            if matches!(e.key, Key::Escape | Key::G | Key::OemMinus | Key::Subtract) {
                self.hide_all_slides();
                return true;
            }
            return false;
        }
        let is_kiosk = session.read(|show| show.settings().kind) == ShowKind::Kiosk;
        if is_kiosk && !matches!(e.key, Key::Escape | Key::Tab | Key::Enter) {
            return false;
        }
        if e.key_modifiers.contains(KeyModifiers::CONTROL) {
            return self.control_key(&session, e.key);
        }
        if e.key_modifiers.contains(KeyModifiers::ALT) {
            match e.key {
                Key::P => session.toggle_media(),
                _ => return false,
            }
            return true;
        }
        let digit = match e.key as i32 {
            key @ 34..=43 => Some(key - Key::D0 as i32),
            key @ 74..=83 => Some(key - Key::NumPad0 as i32),
            _ => None,
        };
        if let Some(digit) = digit {
            self.typed.set((self.typed.get() * 10 + digit as usize).min(100_000));
            return true;
        }
        let typed = self.typed.take();
        let shift = e.key_modifiers.contains(KeyModifiers::SHIFT);
        match e.key {
            Key::Enter if typed > 0 => {
                let count = session.presentation().slide_count();
                session.go_to(typed.min(count) - 1);
            }
            Key::Enter => {
                if !session.activate_link() && !is_kiosk {
                    session.next();
                }
            }
            Key::Space | Key::N | Key::Right | Key::Down | Key::PageDown => session.next(),
            Key::Back | Key::P | Key::Left | Key::Up | Key::PageUp => session.previous(),
            Key::Home => session.go_to_first(),
            Key::End => session.go_to_last(),
            Key::H => session.go_to_following(),
            Key::B | Key::OemPeriod | Key::Decimal => session.toggle_curtain(Curtain::Black),
            Key::W | Key::OemComma => session.toggle_curtain(Curtain::White),
            Key::S | Key::Add => session.toggle_paused(),
            Key::OemPlus if shift => session.toggle_paused(),
            Key::E => session.clear_ink(),
            Key::A | Key::OemPlus => {
                let is_hidden = self.hides_pointer.get().is_none();
                self.hides_pointer.set(is_hidden.then_some(true));
                self.update_cursor(None);
            }
            Key::Tab => {
                session.focus_link(!shift);
            }
            Key::G | Key::OemMinus | Key::Subtract => self.show_all_slides(),
            Key::F10 if shift => self.show_menu(),
            Key::Apps => self.show_menu(),
            Key::Escape => self.leave(&session),
            _ => return false,
        }
        true
    }

    fn control_key(&self, session: &Rc<ShowSession>, key: Key) -> bool {
        let toggle = |tool: ShowTool| session.set_tool(if session.tool() == tool { ShowTool::Arrow } else { tool });
        match key {
            Key::P => toggle(ShowTool::Pen),
            Key::I => toggle(ShowTool::Highlighter),
            Key::E => toggle(ShowTool::Eraser),
            Key::L => toggle(ShowTool::Laser),
            Key::A => {
                session.set_tool(ShowTool::Arrow);
                self.hides_pointer.set(Some(false));
                self.update_cursor(None);
            }
            Key::U => {
                self.hides_pointer.set(Some(true));
                self.show_pointer();
            }
            Key::H => {
                self.hides_pointer.set(None);
                self.bar.set_opacity(0.0);
                self.update_cursor(None);
            }
            Key::M => session.set_shows_ink(!session.shows_ink()),
            Key::S => self.show_all_slides(),
            Key::OemPlus | Key::Add => session.zoom_by(1.5),
            Key::OemMinus | Key::Subtract if session.zoom().0 > 1.0 => session.zoom_by(1.0 / 1.5),
            Key::OemMinus | Key::Subtract => self.show_all_slides(),
            Key::D0 | Key::NumPad0 => session.set_zoom(1.0, Point::default()),
            _ => return false,
        }
        true
    }

    /// Escape takes back one thing after the other, and ends the show when there is nothing left.
    fn leave(&self, session: &Rc<ShowSession>) {
        if self.is_zooming.take() {
            self.update_cursor(None);
        } else if session.zoom().0 > 1.0 {
            session.set_zoom(1.0, Point::default());
        } else if session.tool() != ShowTool::Arrow {
            session.set_tool(ShowTool::Arrow);
        } else {
            session.end();
        }
    }

    // All slides.

    fn make_grid(&self) {
        let scope = ThemeVariantScope::new();
        scope.set_requested_theme_variant(Some(ThemeVariant::dark()));
        scope.set_child(self.list.clone());
        self.list.set_is_sorter(true);
        self.list.set_is_chooser(true);
        let weak = self.to_ref().downgrade();
        self.list.set_open_handler(Some(Rc::new(move || {
            // The list is still at work with the key or the click.
            let weak = weak.clone();
            Dispatcher::ui_thread().post_local(
                move || {
                    if let Some(this) = weak.upgrade() {
                        this.choose_slide();
                    }
                },
                DispatcherPriority::INPUT,
            );
        })));
        self.grid.set_background(Some(crate::util::solid(Color::from_rgb(38, 38, 38))));
        self.grid.set_padding(Thickness::uniform(24.0));
        self.grid.set_child(scope);
        self.grid.set_is_visible(false);
    }

    fn choose_slide(&self) {
        let slide = self.list.session().and_then(|slides| slides.read(|editor| editor.slide()));
        self.hide_all_slides();
        if let (Some(session), Some(slide)) = (self.session(), slide) {
            session.go_to(slide);
        }
    }

    pub fn has_all_slides(&self) -> bool {
        self.grid.is_visible()
    }

    /// Shows all slides as small pictures, of which one can be chosen.
    pub fn show_all_slides(&self) {
        let Some(session) = self.session() else { return };
        let slides = self.list.session().unwrap_or_else(|| {
            let document = ferroui_presentation::model::Presentation::clone(&session.presentation());
            PresentationSession::with_renderer(Rc::clone(session.renderer()), document)
        });
        if let Some(slide) = session.slide() {
            slides.edit(|editor| editor.select_slides(&[slide], slide));
        }
        self.list.set_session(Some(&slides));
        self.list.set_item_width((self.bounds().width / 6.0).clamp(120.0, 320.0));
        self.grid.set_is_visible(true);
        self.set_cursor(None);
        self.cursor.set(None);
        let list = self.list.downgrade();
        Dispatcher::ui_thread().post_local(
            move || {
                if let Some(list) = list.upgrade() {
                    list.panel().focus();
                }
            },
            DispatcherPriority::INPUT,
        );
    }

    pub fn hide_all_slides(&self) {
        if self.grid.is_visible() {
            self.grid.set_is_visible(false);
            self.focus();
        }
    }

    // The buttons and the menu.

    fn make_bar(&self) {
        let buttons: [(&str, &str, RunButton); 6] = [
            ("Previous", "M11 2 3 8l8 6z", |_, session, _| session.previous()),
            ("Next", "M5 2l8 6-8 6z", |_, session, _| session.next()),
            ("Pen and laser pointer tools", "M2 14l1-4 8-8 3 3-8 8zM10 3l3 3", |this, _, at| {
                this.show_entries(this.tool_menu(), at, false);
            }),
            ("See all slides", "M1 2h6v5H1zM9 2h6v5H9zM1 9h6v5H1zM9 9h6v5H9z", |this, _, _| this.show_all_slides()),
            (
                "Zoom into the slide",
                "M7 1a6 6 0 1 0 3.5 10.9L14 15.400l1.400-1.400-3.500-3.500A6 6 0 0 0 7 1zm0 2a4 4 0 1 1 0 8 4 4 0 0 1 0-8z",
                |this, _, _| this.toggle_zoom(),
            ),
            ("More slide show options", "M2 6.500h3v3H2zM6.500 6.500h3v3h-3zM11 6.500h3v3h-3z", |this, _, at| {
                this.show_entries(this.menu(), at, false);
            }),
        ];
        self.bar.set_orientation(Orientation::Horizontal);
        self.bar.set_spacing(4.0);
        self.bar.set_margin(Thickness::uniform(16.0));
        self.bar.set_horizontal_alignment(HorizontalAlignment::Left);
        self.bar.set_vertical_alignment(VerticalAlignment::Bottom);
        self.bar.set_opacity(0.0);
        for (name, path, run) in buttons {
            let button = icon_button(name, path);
            let weak = self.to_ref().downgrade();
            button.click(move |button, _| {
                let this = weak.upgrade();
                if let Some((this, session)) = this.and_then(|this| this.session().map(|session| (this, session))) {
                    if let Some(at) = button.downcast_ref::<Control>() {
                        run(&this, &session, at);
                    }
                }
            });
            self.bar.children().add(button);
        }
    }

    fn tool_menu(&self) -> Vec<Entry> {
        let Some(session) = self.session() else { return Vec::new() };
        let tool = |name: &str, keys: &'static str, tool: ShowTool| {
            item(name, keys, move |session, _| session.set_tool(tool)).on(session.tool() == tool)
        };
        let is_marker = session.tool() == ShowTool::Highlighter;
        let color = if is_marker { session.highlighter_color() } else { session.pen_color() };
        let colors = INKS.iter().map(|(name, value)| {
            let value = Color::from_uint32(*value);
            item(name, "", move |session, _| match session.tool() {
                ShowTool::Highlighter => session.set_highlighter_color(value),
                tool => {
                    session.set_pen_color(value);
                    if tool != ShowTool::Pen {
                        session.set_tool(ShowTool::Pen);
                    }
                }
            })
            .on(value == color)
        });
        vec![
            tool("Arrow", "Ctrl+A", ShowTool::Arrow),
            tool("Laser Pointer", "Ctrl+L", ShowTool::Laser),
            tool("Pen", "Ctrl+P", ShowTool::Pen),
            tool("Highlighter", "Ctrl+I", ShowTool::Highlighter),
            Entry::Line,
            tool("Eraser", "Ctrl+E", ShowTool::Eraser),
            item("Erase All Ink on Slide", "E", |session, _| session.clear_ink())
                .enabled(!session.strokes().is_empty()),
            Entry::Menu("Ink Color", colors.collect()),
            item("Show Ink", "Ctrl+M", |session, _| session.set_shows_ink(!session.shows_ink()))
                .on(session.shows_ink()),
        ]
    }

    fn menu(&self) -> Vec<Entry> {
        let Some(session) = self.session() else { return Vec::new() };
        let presentation = session.presentation();
        let (curtain, is_paused, uses_timings) =
            session.read(|show| (show.curtain(), show.is_paused(), show.settings().uses_timings));
        let mut menu = vec![
            item("Next", "N", |session, _| session.next()),
            item("Previous", "P", |session, _| session.previous()),
            item("Last Viewed", "", |session, _| session.act(|show, renderer| show.go_to_last_viewed(renderer)))
                .enabled(session.read(|show| show.viewed().len() > 1)),
            item("See All Slides", "G", |_, this| this.show_all_slides()),
            item("Zoom In", "", |_, this| this.toggle_zoom()).on(session.zoom().0 > 1.0),
        ];
        let shows = presentation.custom_shows();
        if !shows.is_empty() {
            let shows = shows.into_iter().map(|show| {
                let id = show.id;
                item(&show.name, "", move |session, _| {
                    session.act(|show, renderer| show.go_to_custom_show(renderer, id, false));
                })
            });
            menu.push(Entry::Menu("Custom Show", shows.collect()));
        }
        let screen = vec![
            item("Black Screen", "B", |session, _| session.toggle_curtain(Curtain::Black))
                .on(curtain == Curtain::Black),
            item("White Screen", "W", |session, _| session.toggle_curtain(Curtain::White))
                .on(curtain == Curtain::White),
        ];
        menu.extend([Entry::Line, Entry::Menu("Screen", screen), Entry::Menu("Pointer Options", self.tool_menu())]);
        menu.push(item("Pause", "S", |session, _| session.toggle_paused()).on(is_paused).enabled(uses_timings));
        menu.extend([Entry::Line, item("End Show", "Esc", |session, _| session.end())]);
        menu
    }

    /// Shows the menu at the pointer.
    pub fn show_menu(&self) {
        let is_kiosk =
            self.session().is_some_and(|session| session.read(|show| show.settings().kind) == ShowKind::Kiosk);
        if !is_kiosk {
            self.show_entries(self.menu(), self, true);
        }
    }

    fn items(&self, entries: Vec<Entry>) -> Vec<Rc<dyn AnyValue>> {
        let mut items: Vec<Rc<dyn AnyValue>> = Vec::new();
        for entry in entries {
            let menu = MenuItem::new();
            match entry {
                Entry::Line => {
                    items.push(Rc::new(Separator::new()));
                    continue;
                }
                Entry::Menu(name, entries) => {
                    menu.set_header(Some(Rc::new(name.to_owned())));
                    for child in self.items(entries) {
                        menu.items().add(Some(child));
                    }
                }
                Entry::Item { name, keys, is_on, is_enabled, run } => {
                    menu.set_header(Some(Rc::new(name)));
                    menu.set_is_enabled(is_enabled);
                    if !keys.is_empty() {
                        menu.set_input_gesture(keys.parse().ok());
                    }
                    if is_on {
                        menu.set_toggle_type(MenuItemToggleType::CheckBox);
                        menu.set_is_checked(true);
                    }
                    let weak = self.to_ref().downgrade();
                    menu.click(move |_, _| {
                        let this = weak.upgrade();
                        if let Some((this, session)) =
                            this.and_then(|this| this.session().map(|session| (this, session)))
                        {
                            run(&session, &this);
                        }
                    });
                }
            }
            items.push(Rc::new(menu));
        }
        items
    }

    fn show_entries(&self, entries: Vec<Entry>, target: &Control, at_pointer: bool) {
        let flyout = MenuFlyout::new();
        for item in self.items(entries) {
            flyout.items().add(Some(item));
        }
        flyout.show_at_with(target, at_pointer);
    }

    /// What a click at a point of the view would follow.
    pub fn link_at(&self, point: Point) -> Option<LinkAction> {
        self.session()?.link_at(self.to_slide(point))
    }
}

/// A button with a drawing, half transparent over whatever is behind it.
pub(super) fn icon_button(name: &str, path: &str) -> Ref<Button> {
    let button = Button::new();
    let icon = PathIcon::new();
    icon.set_data(StreamGeometry::parse(path).ok().map(|geometry| geometry.upcast()));
    icon.set_foreground(Some(Brushes::white()));
    icon.set_width(16.0);
    icon.set_height(16.0);
    button.set_content(Some(Rc::new(icon)));
    button.set_padding(Thickness::uniform(8.0));
    button.set_background(Some(crate::util::solid(Color::from_argb(150, 40, 40, 40))));
    button.set_focusable(false);
    ToolTip::set_tip(&button, Some(Rc::new(name.to_owned())));
    AutomationProperties::set_name(&button, Some(name));
    button
}
