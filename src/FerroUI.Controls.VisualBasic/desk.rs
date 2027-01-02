//! Windows that float above the content of an application, in the same window of the system: they
//! look and work the same on a phone and in a browser, where there are no others.

use crate::style::{brush, frame, label, themed, Role};
use ferroui_base::input::{
    Cursor, InputElement, InputElementImpl, Key, KeyEventArgs, KeyModifiers, KeyboardNavigation, KeyboardNavigationMode,
    StandardCursorType,
};
use ferroui_base::interactivity::{Interactive, InteractiveImpl};
use ferroui_base::layout::{HorizontalAlignment, LayoutableImpl, VerticalAlignment};
use ferroui_base::media::{BoxShadows, FontWeight, Geometry, TextTrimming, TextWrapping};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, CornerRadius, FerroObjectImpl, IntoRef, Point, Ref, Size, StyledElementImpl,
    Thickness, Visual, VisualImpl, WeakRef,
};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::shapes::Path;
use ferroui_controls::{
    Border, Button, Control, ControlImpl, Dock, DockPanel, ListBoxItem, Panel, PanelImpl, TextBlock, TopLevel,
};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// How much of a window stays on the desk when it is moved to its edge.
const VISIBLE: f64 = 60.0;
/// The width of a window of which only the heading is there.
const MINIMIZED: f64 = 180.0;

/// A layer above the content of an application, in which windows float. Without windows it lets all
/// input through.
#[repr(C)]
pub struct Desk {
    base: Panel,
    windows: RefCell<Vec<Rc<DeskWindow>>>,
    /// What covers the application while it must not be used.
    shield: RefCell<Option<Shield>>,
    /// What is told when windows open and close.
    follower: RefCell<Option<Rc<dyn Fn()>>>,
}

/// Covers the application while a macro runs.
struct Shield {
    cover: Ref<Border>,
    focused: Option<WeakRef<InputElement>>,
}

ferro_class!(Desk: Panel);
ferroui_base::ferro_class_info!(Desk { new: Desk::new });
ferro_impl_classes!(
    Desk: StyledElementImpl, InteractiveImpl, InputElementImpl, ControlImpl, PanelImpl, LayoutableImpl, FerroObjectImpl, VisualImpl
);

/// What a window asks when its button for closing is pressed: `true` lets it close.
type Closing = Rc<dyn Fn() -> bool>;

/// Told the size of the content and the state, after the user or the desk changed them.
type Resized = Rc<dyn Fn(Size, WindowState)>;

/// How large a window is on its desk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WindowState {
    #[default]
    Normal,
    /// Only the heading, at the lower edge.
    Minimized,
    /// As large as the desk.
    Maximized,
}

/// How a window looks and what it does.
pub struct WindowOptions {
    pub title: String,
    /// What is below cannot be used while the window is open.
    pub is_modal: bool,
    /// Whether there is a button that closes the window; Escape does the same.
    pub can_close: bool,
    pub can_resize: bool,
    /// Whether there are buttons for the other states.
    pub can_minimize: bool,
    pub can_maximize: bool,
    /// Without a heading there are no buttons either.
    pub has_heading: bool,
    /// A window in the middle has none.
    pub position: Option<Point>,
    /// The size of the content, where it does not have one of its own.
    pub size: Option<Size>,
    /// The space around the content.
    pub padding: Thickness,
    /// The control that gets the focus.
    pub first: Option<Ref<InputElement>>,
    /// What Enter does.
    pub accept: Option<Rc<dyn Fn()>>,
    /// Asked when the user closes the window.
    pub closing: Option<Closing>,
    /// Told where the window is after the user moved it.
    pub moved: Option<Rc<dyn Fn(Point)>>,
    /// Told how large the content is after the user changed that.
    pub resized: Option<Resized>,
    /// A window of a program: the user can use it while the program runs.
    pub is_for_program: bool,
}

impl Default for WindowOptions {
    fn default() -> Self {
        Self {
            title: String::new(),
            is_modal: true,
            can_close: true,
            can_resize: false,
            can_minimize: false,
            can_maximize: false,
            has_heading: true,
            position: None,
            size: None,
            padding: Thickness::uniform(16.0),
            first: None,
            accept: None,
            closing: None,
            moved: None,
            resized: None,
            is_for_program: false,
        }
    }
}

impl WindowOptions {
    /// A window that has to be closed before the application goes on.
    pub fn new(title: &str) -> Self {
        Self { title: title.to_owned(), ..Self::default() }
    }

    /// The control that gets the focus.
    #[must_use]
    pub fn first(mut self, control: impl IntoRef<InputElement>) -> Self {
        self.first = Some(control.into_ref());
        self
    }

    /// What Enter does.
    #[must_use]
    pub fn accept(mut self, accept: impl Fn() + 'static) -> Self {
        self.accept = Some(Rc::new(accept));
        self
    }

    /// Asked when the user closes the window: `true` lets it close.
    #[must_use]
    pub fn closing(mut self, closing: impl Fn() -> bool + 'static) -> Self {
        self.closing = Some(Rc::new(closing));
        self
    }
}

/// A window on a [`Desk`].
pub struct DeskWindow {
    desk: WeakRef<Desk>,
    /// What covers the desk below a modal window.
    cover: Option<Ref<Border>>,
    frame: Ref<Border>,
    heading: Ref<Border>,
    title: Ref<TextBlock>,
    body: Ref<Border>,
    closing: Option<Closing>,
    moved: Option<Rc<dyn Fn(Point)>>,
    resized: Option<Resized>,
    state: Cell<WindowState>,
    /// The place and the size of the window while it is in another state than the usual one.
    usual: Cell<(Option<Point>, Size)>,
    /// The sign on the button that makes the window as large as the desk.
    maximize: Option<Ref<Path>>,
    is_for_program: bool,
    /// What had the focus before.
    focused: Option<WeakRef<InputElement>>,
    is_open: Cell<bool>,
}

impl Desk {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Panel::construct(), windows: RefCell::default(), shield: RefCell::default(), follower: RefCell::default() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_clip_to_bounds(true);
        let weak = this.to_ref().downgrade();
        this.size_changed(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.windows().iter().for_each(|window| window.desk_changed());
            }
        });
        this
    }

    /// The windows that are open, the one in front last.
    pub fn windows(&self) -> Vec<Rc<DeskWindow>> {
        self.windows.borrow().clone()
    }

    /// The window in front.
    pub fn front(&self) -> Option<Rc<DeskWindow>> {
        self.windows.borrow().last().cloned()
    }

    /// Whether a modal window is open.
    pub fn is_blocked(&self) -> bool {
        self.windows.borrow().iter().any(|window| window.cover.is_some())
    }

    /// Says what to do when windows open and close.
    #[cfg(feature = "editor")]
    pub(crate) fn follow(&self, changed: impl Fn() + 'static) {
        *self.follower.borrow_mut() = Some(Rc::new(changed));
    }

    fn windows_changed(&self) {
        let follower = self.follower.borrow().clone();
        if let Some(follower) = follower {
            follower();
        }
    }

    fn focused(&self) -> Option<WeakRef<InputElement>> {
        let focused = TopLevel::get_top_level(Some(self)).and_then(|top| top.focus_manager().get_focused_element());
        focused.map(|focused| focused.downgrade())
    }

    /// Covers the application and takes the keys from it, or lets it be used again. Escape and
    /// Ctrl+Break run what is given.
    pub(crate) fn set_shield(&self, interrupt: Option<Rc<dyn Fn()>>) {
        let Some(interrupt) = interrupt else {
            let shield = self.shield.take();
            if let Some(shield) = shield {
                let had_focus = shield.cover.is_focused();
                self.children().remove(&shield.cover);
                if let Some(focused) = shield.focused.and_then(|focused| focused.upgrade()).filter(|_| had_focus) {
                    focused.focus();
                }
            }
            return;
        };
        if self.shield.borrow().is_some() {
            return;
        }
        let cover = Border::new();
        cover.set_background(Some(brush(0)));
        cover.set_focusable(true);
        cover.set_focus_adorner(None);
        cover.set_cursor(Some(Cursor::new(StandardCursorType::AppStarting)));
        cover.add_handler(InputElement::key_down_event(), move |_, e: &KeyEventArgs| {
            if matches!(e.key, Key::Escape | Key::Cancel | Key::Pause) {
                interrupt();
            }
            e.set_handled(true);
        });
        let focused = self.focused();
        // The windows of the program stay above it.
        let (windows, children) = (self.windows(), self.children());
        let first = windows.iter().find(|window| window.is_for_program).and_then(|window| {
            let lowest: Ref<Control> = window.cover.as_ref().unwrap_or(&window.frame).into_ref();
            children.index_of(&lowest)
        });
        match first {
            Some(at) => children.insert(at, cover.clone()),
            None => children.add(cover.clone()),
        }
        if !windows.iter().any(|window| window.is_for_program && window.frame.is_keyboard_focus_within()) {
            cover.focus();
        }
        *self.shield.borrow_mut() = Some(Shield { cover, focused });
    }

    /// Covers the application with a control, below the windows: an editor where the system has no
    /// windows of its own.
    pub fn cover(&self, control: &Ref<Control>) {
        self.children().insert(0, control.clone());
    }

    /// Takes such a control away.
    pub fn uncover(&self, control: &Ref<Control>) {
        self.children().remove(control);
    }

    /// Opens a window with a content.
    pub fn open(&self, options: WindowOptions, content: impl IntoRef<Control>) -> Rc<DeskWindow> {
        let content: Ref<Control> = content.into_ref();
        let WindowOptions { title, is_modal, can_close, can_resize, position, size, padding, first, accept, closing, .. } =
            options;
        let WindowOptions { moved, resized, has_heading, can_minimize, can_maximize, is_for_program, .. } = options;
        let focused = self.focused();
        let this = self.to_ref().downgrade();
        let heading = frame(Role::Raised, Thickness::new(0.0, 0.0, 0.0, 1.0));
        heading.set_padding(Thickness::new(12.0, 4.0, 4.0, 4.0));
        heading.set_min_height(32.0);
        heading.set_cursor(Some(Cursor::new(StandardCursorType::SizeAll)));
        let name = label(&title);
        name.set_font_weight(FontWeight::SemiBold);
        name.set_text_wrapping(TextWrapping::NoWrap);
        name.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        themed(&name, |name| name.set_foreground(Some(Role::Text.of(name))));

        let card = frame(Role::Background, Thickness::uniform(1.0));
        card.set_corner_radius(CornerRadius::uniform(6.0));
        card.set_clip_to_bounds(false);
        card.set_box_shadow("0 6 24 0 #40000000".parse::<BoxShadows>().unwrap_or_default());
        card.set_focusable(true);
        card.set_focus_adorner(None);
        KeyboardNavigation::set_tab_navigation(&card, KeyboardNavigationMode::Cycle);
        AutomationProperties::set_name(&card, Some(&title));
        let body = Border::new();
        body.set_padding(padding);
        body.set_child(Some(content));
        if let Some(size) = size {
            body.set_width(size.width + padding.left + padding.right);
            body.set_height(size.height + padding.top + padding.bottom);
        }

        let window = Rc::new_cyclic(|own: &Weak<DeskWindow>| {
            let bar = DockPanel::new();
            let add = |name: &str, sign: &str, run: fn(&DeskWindow)| {
                let (button, sign) = heading_button(own, name, sign, run);
                bar.children().add(button);
                sign
            };
            if can_close {
                add("Close", "M0.5,0.5 L9.5,9.5 M9.5,0.5 L0.5,9.5", DeskWindow::request_close);
            }
            let maximize = can_maximize.then(|| add("Maximize", MAXIMIZE, |window| window.toggle(WindowState::Maximized)));
            if can_minimize {
                add("Minimize", "M0,5.5 L10,5.5", |window| window.toggle(WindowState::Minimized));
            }
            heading.set_is_visible(has_heading);
            bar.children().add(name.clone());
            heading.set_child(Some(bar.into_ref()));
            let parts = DockPanel::new();
            DockPanel::set_dock(&heading, Dock::Top);
            parts.children().add(heading.clone());
            if can_resize {
                let grip = Border::new();
                grip.set_width(14.0);
                grip.set_height(14.0);
                grip.set_background(Some(brush(0)));
                grip.set_horizontal_alignment(HorizontalAlignment::Right);
                grip.set_vertical_alignment(VerticalAlignment::Bottom);
                grip.set_cursor(Some(Cursor::new(StandardCursorType::BottomRightCorner)));
                let layers = Panel::new();
                layers.children().add(body.clone());
                layers.children().add(grip.clone());
                let_size(own, &grip);
                parts.children().add(layers);
            } else {
                parts.children().add(body.clone());
            }
            card.set_child(Some(parts.into_ref()));
            let_move(own, &heading);
            let cover = is_modal.then(|| {
                let cover = Border::new();
                cover.set_background(Some(brush(0x2000_0000)));
                cover
            });
            DeskWindow {
                desk: this,
                cover,
                frame: card,
                heading,
                title: name,
                body,
                closing,
                moved,
                resized,
                state: Cell::default(),
                usual: Cell::default(),
                maximize,
                is_for_program,
                focused,
                is_open: Cell::new(true),
            }
        });

        let own = Rc::downgrade(&window);
        window.frame.add_handler(InputElement::key_down_event(), move |_, e: &KeyEventArgs| {
            let Some(window) = own.upgrade() else { return };
            match e.key {
                Key::Escape if can_close => window.request_close(),
                Key::Enter if e.key_modifiers == KeyModifiers::NONE => match &accept {
                    Some(accept) => accept(),
                    None => return,
                },
                _ => return,
            }
            e.set_handled(true);
        });
        let own = Rc::downgrade(&window);
        window.frame.add_handler_with(
            InputElement::pointer_pressed_event(),
            move |_, _| {
                if let Some(window) = own.upgrade() {
                    window.bring_to_front();
                }
            },
            ferroui_base::interactivity::RoutingStrategies::TUNNEL,
            true,
        );
        // A click beside the controls leaves the keys where they were.
        let last: RefCell<Option<WeakRef<InputElement>>> = RefCell::default();
        window.frame.add_handler(InputElement::got_focus_event(), move |frame, e| {
            let source = e.source().and_then(|source| source.cast::<InputElement>());
            if source.as_ref().is_some_and(|source| !std::ptr::addr_eq(&**source, frame)) {
                *last.borrow_mut() = source.map(|source| source.downgrade());
                return;
            }
            let last = last.borrow().as_ref().and_then(WeakRef::upgrade);
            if let Some(last) = last {
                last.focus();
            }
        });
        let target = first.unwrap_or_else(|| (&window.frame).into_ref());
        let (weak, frame) = (target.downgrade(), window.frame.downgrade());
        target
            .attached_to_visual_tree(move |_| {
                if let Some(first) = weak.upgrade().filter(|first| !first.focus()) {
                    focus_inside(&first, &frame);
                }
            })
            .detach();
        match position {
            Some(position) => window.place(position),
            None => window.center(),
        }
        let own = Rc::downgrade(&window);
        window.heading.add_handler(InputElement::double_tapped_event(), move |_, e| {
            let source = e.source().and_then(|own| own.cast::<Visual>());
            let is_on_button =
                source.is_some_and(|own| own.get_self_and_visual_ancestors().any(|own| own.cast::<Button>().is_some()));
            if let Some(window) = own.upgrade().filter(|own| own.maximize.is_some() && !is_on_button) {
                window.toggle(WindowState::Maximized);
                e.set_handled(true);
            }
        });
        self.windows.borrow_mut().push(window.clone());
        self.windows_changed();
        if let Some(cover) = &window.cover {
            self.children().add(cover.clone());
        }
        self.children().add(window.frame.clone());
        window
    }
}

/// The sign of the button that makes a window as large as the desk, and that of the way back.
const MAXIMIZE: &str = "M0.5,0.5 L9.5,0.5 L9.5,9.5 L0.5,9.5 Z";
const RESTORE: &str = "M0.5,2.5 L7.5,2.5 L7.5,9.5 L0.5,9.5 Z M2.5,2.5 L2.5,0.5 L9.5,0.5 L9.5,7.5 L7.5,7.5";

/// A button of a heading with its sign.
fn heading_button(window: &Weak<DeskWindow>, name: &str, sign: &str, run: fn(&DeskWindow)) -> (Ref<Button>, Ref<Path>) {
    let shape = Path::new();
    shape.set_width(10.0);
    shape.set_height(10.0);
    shape.set_stroke_thickness(1.0);
    shape.set_data(Geometry::parse(sign).ok());
    themed(&shape, |shape| shape.set_stroke(Some(Role::Text.of(shape))));
    let button = Button::new();
    button.set_content(Some(Control::boxed(shape.clone())));
    button.set_padding(Thickness::new(9.0, 7.0, 9.0, 7.0));
    button.set_background(Some(brush(0)));
    button.set_is_tab_stop(false);
    button.set_focusable(false);
    AutomationProperties::set_name(&button, Some(name));
    let own = window.clone();
    button.click(move |_, _| {
        if let Some(window) = own.upgrade() {
            run(&window);
        }
    });
    DockPanel::set_dock(&button, Dock::Right);
    (button, shape)
}

/// Gives the focus to what is selected in a list, or to its first row, once the rows exist. The keys
/// go to the window until then.
fn focus_inside(list: &Ref<InputElement>, frame: &WeakRef<Border>) {
    let Some(shown) = frame.upgrade() else { return };
    shown.focus();
    let (list, frame) = (list.downgrade(), frame.clone());
    let enter = move || {
        let (Some(list), Some(frame)) = (list.upgrade(), frame.upgrade()) else { return };
        if !frame.is_focused() {
            return;
        }
        let rows = || list.get_visual_descendants().filter_map(|own| own.cast::<InputElement>()).filter(|own| own.focusable());
        let selected = rows().find(|row| row.to_ref().cast::<ListBoxItem>().is_some_and(|row| row.is_selected()));
        if let Some(row) = selected.or_else(|| rows().next()) {
            row.focus();
        }
    };
    Dispatcher::ui_thread().post_local(enter, DispatcherPriority::LOADED);
}

/// Lets a window be moved by its heading.
fn let_move(window: &Weak<DeskWindow>, heading: &Ref<Border>) {
    let start: Rc<Cell<Option<(Point, Point)>>> = Rc::default();
    let (begin, own) = (start.clone(), window.clone());
    heading.pointer_pressed(move |_, e| {
        let Some((window, desk)) = own.upgrade().and_then(|own| Some((own.clone(), own.desk.upgrade()?))) else { return };
        if window.state.get() == WindowState::Normal {
            begin.set(Some((e.get_position(Some(&*desk)), window.position())));
        }
        e.set_handled(true);
    });
    let (begin, own) = (start.clone(), window.clone());
    heading.pointer_moved(move |_, e| {
        let Some((window, desk)) = own.upgrade().and_then(|own| Some((own.clone(), own.desk.upgrade()?))) else { return };
        if let Some((from, place)) = begin.get() {
            window.place(place + (e.get_position(Some(&*desk)) - from));
        }
    });
    let own = window.clone();
    heading.pointer_released(move |_, _| {
        if let Some(window) = own.upgrade().filter(|_| start.take().is_some()) {
            if let Some(moved) = &window.moved {
                moved(window.position());
            }
        }
    });
}

/// Lets a window be sized by its corner.
fn let_size(window: &Weak<DeskWindow>, grip: &Ref<Border>) {
    let start: Rc<Cell<Option<(Point, Size)>>> = Rc::default();
    let (begin, own) = (start.clone(), window.clone());
    grip.pointer_pressed(move |_, e| {
        let Some((window, desk)) = own.upgrade().and_then(|own| Some((own.clone(), own.desk.upgrade()?))) else { return };
        if window.state.get() != WindowState::Normal {
            return;
        }
        window.place(window.position());
        begin.set(Some((e.get_position(Some(&*desk)), window.body.bounds().size())));
        e.set_handled(true);
    });
    let (begin, own) = (start.clone(), window.clone());
    grip.pointer_moved(move |_, e| {
        let Some((window, desk)) = own.upgrade().and_then(|own| Some((own.clone(), own.desk.upgrade()?))) else { return };
        if let Some((from, size)) = begin.get() {
            let by = e.get_position(Some(&*desk)) - from;
            window.body.set_width((size.width + by.x).max(120.0));
            window.body.set_height((size.height + by.y).max(60.0));
            window.tell_size();
        }
    });
    grip.pointer_released(move |_, _| start.set(None));
}

impl DeskWindow {
    /// The place of the window on the desk.
    pub fn position(&self) -> Point {
        if self.frame.horizontal_alignment() == HorizontalAlignment::Left {
            let margin = self.frame.margin();
            return Point::new(margin.left, margin.top);
        }
        self.frame.bounds().position()
    }

    /// Moves the window. A part of its heading stays on the desk.
    pub fn place(&self, position: Point) {
        let size = self.desk.upgrade().map_or(Size::default(), |desk| desk.bounds().size());
        let own = self.frame.bounds().width;
        let (mut left, mut top) = (position.x, position.y.max(0.0));
        if size.width > 0.0 {
            left = left.min(size.width - VISIBLE).max(if own > 0.0 { VISIBLE - own } else { 0.0 });
            top = top.min((size.height - 32.0).max(0.0));
        }
        self.frame.set_horizontal_alignment(HorizontalAlignment::Left);
        self.frame.set_vertical_alignment(VerticalAlignment::Top);
        self.frame.set_margin(Thickness::new(left, top, 0.0, 0.0));
    }

    /// Moves the window to the middle of the desk.
    pub fn center(&self) {
        self.frame.set_horizontal_alignment(HorizontalAlignment::Center);
        self.frame.set_vertical_alignment(VerticalAlignment::Center);
        self.frame.set_margin(Thickness::uniform(8.0));
    }

    /// The size of the content.
    pub fn size(&self) -> Size {
        self.body.bounds().size()
    }

    pub fn set_size(&self, size: Size) {
        self.body.set_width(size.width);
        self.body.set_height(size.height);
    }

    pub fn state(&self) -> WindowState {
        self.state.get()
    }

    /// Goes into a state, or back to the usual one.
    fn toggle(&self, state: WindowState) {
        self.set_state(if self.state.get() == state { WindowState::Normal } else { state });
    }

    /// Makes the window as large as the desk, leaves only its heading, or goes back from there.
    pub fn set_state(&self, state: WindowState) {
        let old = self.state.replace(state);
        if old == state {
            return;
        }
        let frame = &self.frame;
        if old == WindowState::Normal {
            let is_placed = frame.horizontal_alignment() == HorizontalAlignment::Left;
            self.usual.set((is_placed.then(|| self.position()), Size::new(self.body.width(), self.body.height())));
        }
        self.body.set_is_visible(state != WindowState::Minimized);
        frame.set_width(if state == WindowState::Minimized { MINIMIZED } else { f64::NAN });
        match state {
            WindowState::Normal => {
                let (position, size) = self.usual.get();
                self.set_size(size);
                match position {
                    Some(position) => self.place(position),
                    None => self.center(),
                }
            }
            WindowState::Minimized => {
                frame.set_horizontal_alignment(HorizontalAlignment::Left);
                frame.set_vertical_alignment(VerticalAlignment::Bottom);
                frame.set_margin(Thickness::uniform(4.0));
            }
            WindowState::Maximized => self.fill_desk(),
        }
        frame.set_corner_radius(CornerRadius::uniform(if state == WindowState::Maximized { 0.0 } else { 6.0 }));
        if let Some(sign) = &self.maximize {
            sign.set_data(Geometry::parse(if state == WindowState::Maximized { RESTORE } else { MAXIMIZE }).ok());
        }
        self.tell_size();
    }

    /// Takes all of the desk.
    fn fill_desk(&self) {
        let Some(size) = self.desk.upgrade().map(|desk| desk.bounds().size()).filter(|size| size.width > 0.0) else { return };
        self.frame.set_horizontal_alignment(HorizontalAlignment::Left);
        self.frame.set_vertical_alignment(VerticalAlignment::Top);
        self.frame.set_margin(Thickness::default());
        let heading = if self.heading.is_visible() { self.heading.bounds().height.max(32.0) } else { 0.0 };
        self.set_size(Size::new((size.width - 2.0).max(0.0), (size.height - heading - 2.0).max(0.0)));
    }

    /// The desk has another size.
    fn desk_changed(&self) {
        if self.state.get() == WindowState::Maximized {
            self.fill_desk();
            self.tell_size();
        }
    }

    fn tell_size(&self) {
        if let Some(resized) = &self.resized {
            resized(Size::new(self.body.width(), self.body.height()), self.state.get());
        }
    }

    pub fn title(&self) -> String {
        self.title.text().unwrap_or_default().to_string()
    }

    pub fn set_title(&self, title: &str) {
        self.title.set_text(Some(title));
        AutomationProperties::set_name(&self.frame, Some(title));
    }

    /// Shows or hides the window without closing it.
    pub fn set_visible(&self, is_visible: bool) {
        self.frame.set_is_visible(is_visible);
        if let Some(cover) = &self.cover {
            cover.set_is_visible(is_visible);
        }
    }

    /// Puts the content at the right, as for a language that is written from there.
    pub(crate) fn align_right(&self) {
        self.body.set_flow_direction(ferroui_base::media::FlowDirection::RightToLeft);
    }

    /// Lets the application be used while the window is open, to choose something in it.
    pub(crate) fn let_through(&self) {
        if let Some(cover) = &self.cover {
            cover.set_is_visible(false);
        }
    }

    /// The height of the heading, which is above the content.
    pub fn heading_height(&self) -> f64 {
        self.heading.bounds().height
    }

    pub fn is_open(&self) -> bool {
        self.is_open.get()
    }

    /// Puts the window before those that it can be before: a modal one stays in front.
    pub fn bring_to_front(&self) {
        let Some(desk) = self.desk.upgrade() else { return };
        let mut windows = desk.windows.borrow_mut();
        let Some(at) = windows.iter().position(|own| std::ptr::eq(&**own, self)) else { return };
        if at + 1 == windows.len() || windows[at + 1..].iter().any(|own| own.cover.is_some()) {
            return;
        }
        let own = windows.remove(at);
        windows.push(own);
        drop(windows);
        let children = desk.children();
        let count = children.count();
        let control: Ref<Control> = (&self.frame).into_ref();
        if let Some(at) = children.index_of(&control) {
            children.move_item(at, count - 1);
        }
    }

    /// Lets the box do something with keys that no control in it uses.
    pub(crate) fn listen_keys(&self, run: impl Fn(&Interactive, &KeyEventArgs) + 'static) {
        self.frame.add_handler(InputElement::key_down_event(), run);
    }

    /// What the button for closing does.
    pub fn request_close(&self) {
        if self.closing.as_ref().is_none_or(|closing| closing()) {
            self.close();
        }
    }

    /// Closes the window without a question. What had the focus before gets it again.
    pub fn close(&self) {
        if !self.is_open.replace(false) {
            return;
        }
        let Some(desk) = self.desk.upgrade() else { return };
        desk.windows.borrow_mut().retain(|own| !std::ptr::eq(&**own, self));
        let had_focus = self.frame.is_keyboard_focus_within();
        desk.children().remove(&self.frame);
        if let Some(cover) = &self.cover {
            desk.children().remove(cover);
        }
        desk.windows_changed();
        self.body.set_child(None::<Ref<Control>>);
        if had_focus || self.cover.is_some() {
            if let Some(focused) = self.focused.as_ref().and_then(WeakRef::upgrade) {
                focused.focus();
            }
        }
    }
}
