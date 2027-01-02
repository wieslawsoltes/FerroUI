//! A running show, shared by everything that shows it: the screen of the audience and the one of
//! the speaker see the same slide at the same moment, with the same ink and the same laser point.

use super::ink::InkStroke;
use super::media::{ShowMedia, ShowMediaFile, ShowPlayer};
use crate::util::subscribe;
use ferroui_base::media::{Color, MediaContext};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{Point, Rect, Size};
use ferroui_presentation::model::Presentation;
use ferroui_presentation::render::{FieldValues, LaidShape, LaidSheet, SlideRenderer, States};
use ferroui_presentation::show::{Curtain, LinkAction, MediaRequest, ShowEvent, ShowLook, ShowSettings, SlideShow};
use std::cell::{Cell, Ref as Borrowed, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// What the pointer does during a show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShowTool {
    /// It goes on and follows links.
    #[default]
    Arrow,
    Laser,
    Pen,
    Highlighter,
    Eraser,
}

/// What is different in a show.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShowChange {
    /// Something on the slide moved, or another slide came.
    pub look: bool,
    /// Another slide came.
    pub slide: bool,
    /// The tool, the curtain, the time or another option.
    pub options: bool,
    /// The ink on the slide.
    pub ink: bool,
    /// The line that is being drawn.
    pub stroke: bool,
    /// The laser point, or what is highlighted by the keys.
    pub pointer: bool,
    /// The part of the slide that is seen.
    pub zoom: bool,
    /// The sounds and videos of the slide.
    pub media: bool,
    /// The show is over.
    pub ended: bool,
}

/// What an editor plays of a slide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowPreview {
    /// How it comes in.
    Transition,
    /// All of its effects, one after the other.
    Animations,
    Both,
    /// The sound or the video of a shape, by its identifier.
    Media(u32),
}

/// A sound or a video that was opened.
struct Playing {
    slide: usize,
    shape: u32,
    /// Where it starts.
    start: Duration,
    /// For how many slides it goes on.
    slides: u32,
    /// Whether it is a video that covers the slide while it plays.
    is_full_screen: bool,
    /// Whether nothing of it is seen: a sound, or a video that does not play and hides then.
    hides: Hides,
    /// Where it was in its file, in milliseconds, and when it was there.
    place: Cell<(f64, f64)>,
    player: Rc<dyn ShowPlayer>,
}

impl Playing {
    /// Where it is now.
    fn position(&self, now: f64) -> f64 {
        let (place, since) = self.place.get();
        let place = match self.player.position() {
            Some(position) => milliseconds(position),
            None if self.player.is_playing() => place + (now - since).max(0.0),
            None => place,
        };
        self.place.set((place, now));
        place
    }
}

fn milliseconds(time: Duration) -> f64 {
    time.as_secs_f64() * 1_000.0
}

#[derive(Clone, Copy, PartialEq)]
enum Hides {
    Never,
    WhenStopped,
    Always,
}

/// A player that is open.
pub struct OpenPlayer {
    pub player: Rc<dyn ShowPlayer>,
    /// The shape it is for, when that one is on the slide that is seen.
    pub shape: Option<Rc<LaidShape>>,
    /// Whether its video is seen now.
    pub is_seen: bool,
    /// Whether its video covers the whole slide now.
    pub is_full_screen: bool,
}

/// How long the last look of a preview stays, in milliseconds.
const REST: f64 = 700.0;

/// The largest zoom.
const MAX_ZOOM: f64 = 4.0;

/// A show that runs. It has its own clock: it asks for frames only while something moves, and
/// waits for the next thing that happens by itself otherwise.
pub struct ShowSession {
    show: RefCell<SlideShow>,
    renderer: Rc<SlideRenderer>,
    look: RefCell<ShowLook>,
    handlers: Rc<HandlerList<dyn Fn(ShowChange)>>,
    #[allow(clippy::type_complexity)]
    open_handlers: Rc<HandlerList<dyn Fn(&str)>>,
    #[allow(clippy::type_complexity)]
    macro_handlers: Rc<HandlerList<dyn Fn(&str, Option<u32>)>>,
    /// The time of the last frame by the clock of the compositor, while frames follow each other.
    last_frame: Cell<Option<f64>>,
    now: Cell<f64>,
    #[allow(clippy::type_complexity)]
    clock: RefCell<Option<Rc<dyn Fn() -> f64>>>,
    is_frame_asked: Cell<bool>,
    timer: RefCell<Option<Subscription>>,
    preview: Cell<Option<ShowPreview>>,
    rest: Cell<Option<f64>>,
    tool: Cell<ShowTool>,
    pen: Cell<Color>,
    highlighter: Cell<Color>,
    shows_ink: Cell<bool>,
    strokes: RefCell<Vec<Rc<InkStroke>>>,
    stroke: RefCell<Option<InkStroke>>,
    laser: Cell<Option<Point>>,
    focused: Cell<Option<u32>>,
    zoom: Cell<(f64, Point)>,
    /// The clock of the speaker: what it was when it was stopped, and when it went on.
    elapsed: Cell<(f64, Option<f64>)>,
    media: RefCell<Option<Rc<dyn ShowMedia>>>,
    playing: RefCell<Vec<Playing>>,
    sound: RefCell<Option<Rc<dyn ShowPlayer>>>,
    /// How long each slide was seen, while the timings are rehearsed.
    rehearsal: RefCell<Option<Vec<Option<f64>>>>,
    /// The slide whose time is measured, and since when.
    timed: Cell<(Option<usize>, f64)>,
    /// Since when the slide is seen.
    seen_since: Cell<f64>,
}

impl ShowSession {
    /// A show of a presentation with the settings that are saved in it.
    pub fn new(renderer: Rc<SlideRenderer>, presentation: Arc<Presentation>) -> Rc<Self> {
        let settings = presentation.show_properties().as_ref().map(ShowSettings::read).unwrap_or_default();
        Self::with_settings(renderer, presentation, settings)
    }

    pub fn with_settings(
        renderer: Rc<SlideRenderer>,
        presentation: Arc<Presentation>,
        settings: ShowSettings,
    ) -> Rc<Self> {
        let red = Color::from_rgb(255, 0, 0);
        let pen = settings.pen.as_ref().and_then(|color| {
            let slide = (presentation.slide_count() > 0).then(|| presentation.slide(0))?;
            let context = presentation.context(&slide);
            Some(color.resolve(&context.theme_context().colors(None)).to_color())
        });
        let mut show = SlideShow::new(presentation, settings);
        show.set_fields(FieldValues { number: None, now: Some(crate::session::now()) });
        Rc::new(Self {
            show: RefCell::new(show),
            renderer,
            look: RefCell::new(ShowLook::Nothing),
            handlers: Rc::new(HandlerList::new()),
            open_handlers: Rc::new(HandlerList::new()),
            macro_handlers: Rc::new(HandlerList::new()),
            last_frame: Cell::new(None),
            now: Cell::new(0.0),
            clock: RefCell::default(),
            is_frame_asked: Cell::new(false),
            timer: RefCell::default(),
            preview: Cell::new(None),
            rest: Cell::new(None),
            tool: Cell::default(),
            pen: Cell::new(pen.unwrap_or(red)),
            highlighter: Cell::new(Color::from_rgb(255, 255, 0)),
            shows_ink: Cell::new(true),
            strokes: RefCell::default(),
            stroke: RefCell::default(),
            laser: Cell::new(None),
            focused: Cell::new(None),
            zoom: Cell::new((1.0, Point::default())),
            elapsed: Cell::new((0.0, None)),
            media: RefCell::default(),
            playing: RefCell::default(),
            sound: RefCell::default(),
            rehearsal: RefCell::default(),
            timed: Cell::new((None, 0.0)),
            seen_since: Cell::new(0.0),
        })
    }

    /// Plays how a slide comes in, or its effects, and ends by itself.
    pub fn preview(
        renderer: Rc<SlideRenderer>,
        presentation: Arc<Presentation>,
        slide: usize,
        preview: ShowPreview,
        media: Option<Rc<dyn ShowMedia>>,
    ) -> Rc<Self> {
        let mut settings = ShowSettings::default();
        settings.has_animation = matches!(preview, ShowPreview::Animations | ShowPreview::Both);
        settings.uses_timings = false;
        let this = Self::with_settings(renderer, presentation, settings);
        this.preview.set(Some(preview));
        let now = this.time();
        {
            let mut show = this.show.borrow_mut();
            if matches!(preview, ShowPreview::Animations | ShowPreview::Media(_)) {
                show.start_without_transition(&this.renderer, slide, now);
                if let ShowPreview::Media(shape) = preview {
                    this.set_media(media);
                    show.play(shape);
                }
            } else {
                if let Some(before) = slide.checked_sub(1) {
                    show.start_without_transition(&this.renderer, before, now);
                }
                show.go_to(&this.renderer, slide);
            }
        }
        this.update(ShowChange::default());
        this
    }

    /// Starts the show at a slide.
    pub fn start(self: &Rc<Self>, slide: usize) {
        let now = self.time();
        self.elapsed.set((0.0, Some(now)));
        self.show.borrow_mut().start(&self.renderer, slide, now);
        self.update(ShowChange { options: true, ..ShowChange::default() });
    }

    /// Keeps how long each slide is seen from now on.
    pub fn begin_rehearsal(&self) {
        *self.rehearsal.borrow_mut() = Some(vec![None; self.presentation().slide_count()]);
    }

    pub fn is_rehearsing(&self) -> bool {
        self.rehearsal.borrow().is_some()
    }

    /// How long each slide was seen in the rehearsal, in milliseconds.
    pub fn rehearsed(&self) -> Option<Vec<Option<f64>>> {
        self.rehearsal.borrow().clone()
    }

    /// Takes the time of the show from somewhere else, in milliseconds, such as a recording.
    pub fn set_clock(&self, clock: Option<Rc<dyn Fn() -> f64>>) {
        *self.clock.borrow_mut() = clock;
    }

    /// The time between frames.
    fn time(&self) -> f64 {
        let clock = self.clock.borrow().clone();
        let now = clock.map_or_else(|| Dispatcher::ui_thread().now() as f64, |clock| clock());
        self.now.set(now.max(self.now.get()));
        self.now.get()
    }

    pub fn renderer(&self) -> &Rc<SlideRenderer> {
        &self.renderer
    }

    pub fn presentation(&self) -> Arc<Presentation> {
        Arc::clone(self.show.borrow().presentation())
    }

    /// Reads something of the show.
    pub fn read<T>(&self, read: impl FnOnce(&SlideShow) -> T) -> T {
        read(&self.show.borrow())
    }

    /// Does something with the show at the time it is now, and tells everything that shows it.
    pub fn act<T>(self: &Rc<Self>, act: impl FnOnce(&mut SlideShow, &SlideRenderer) -> T) -> T {
        self.act_with(ShowChange::default(), act)
    }

    /// Changes an option that nothing has to be told of.
    pub(super) fn act_quietly(&self, act: impl FnOnce(&mut SlideShow)) {
        act(&mut self.show.borrow_mut());
    }

    fn act_with<T>(self: &Rc<Self>, change: ShowChange, act: impl FnOnce(&mut SlideShow, &SlideRenderer) -> T) -> T {
        let now = self.time();
        let result = {
            let mut show = self.show.borrow_mut();
            show.advance(&self.renderer, now);
            let result = act(&mut show, &self.renderer);
            show.advance(&self.renderer, now);
            result
        };
        self.update(change);
        result
    }

    /// Lets the show go on to the time of its clock.
    pub fn tick(self: &Rc<Self>) {
        self.act(|_, _| {});
    }

    fn on_frame(self: &Rc<Self>, frame: f64) {
        self.is_frame_asked.set(false);
        // Between frames the clock of the compositor is the better one: it does not tell when this
        // is called, but for when the frame is.
        let now = match self.last_frame.get() {
            Some(last) if self.clock.borrow().is_none() => self.now.get() + (frame - last).max(0.0),
            _ => self.time(),
        };
        self.now.set(now);
        self.last_frame.set(Some(frame));
        self.show.borrow_mut().advance(&self.renderer, now);
        self.update(ShowChange::default());
    }

    /// Carries out what the show asks for, and waits for what comes next.
    fn update(self: &Rc<Self>, mut change: ShowChange) {
        self.follow_media();
        let events = self.show.borrow_mut().take_events();
        let (mut addresses, mut macros) = (Vec::new(), Vec::new());
        for event in events {
            match event {
                ShowEvent::Slide(_) => {
                    change.slide = true;
                    change.ink = true;
                    change.zoom = true;
                    self.zoom.set((1.0, Point::default()));
                    self.focused.set(None);
                    self.stroke.take();
                }
                ShowEvent::PlaySound { part, is_looped } => {
                    let file = ShowMediaFile::of_part(&self.presentation(), &part, false, is_looped);
                    let media = self.media.borrow().clone();
                    let player = media.zip(file).and_then(|(media, file)| media.open(&file));
                    if let Some(player) = &player {
                        player.play(None);
                    }
                    self.sound.replace(player);
                    change.media = true;
                }
                ShowEvent::StopSound => {
                    change.media |= self.sound.take().is_some();
                }
                ShowEvent::Media { shape, command } => change.media |= self.run_media(shape, command),
                ShowEvent::Open(address) => addresses.push(address),
                ShowEvent::Macro { name, shape } => macros.push((name, shape)),
                // A program is never run.
                ShowEvent::Program(_) => {}
                ShowEvent::Ended => change.ended = true,
            }
        }
        if change.slide || change.ended {
            self.note_time();
            change.media |= self.stop_media(change.ended);
        }
        let playing = self.shapes_that_play();
        let look = {
            let mut show = self.show.borrow_mut();
            show.set_playing(playing);
            show.look(&self.renderer)
        };
        change.look |= !is_same_look(&self.look.borrow(), &look);
        *self.look.borrow_mut() = look;
        self.go_on_with_preview(&mut change);
        if change.ended {
            self.timer.take();
        } else {
            self.wait();
        }
        if change != ShowChange::default() {
            self.raise(change);
        }
        for address in addresses {
            for (_, handler) in self.open_handlers.snapshot().iter() {
                handler(&address);
            }
        }
        for (name, shape) in macros {
            for (_, handler) in self.macro_handlers.snapshot().iter() {
                handler(&name, shape);
            }
        }
    }

    fn raise(&self, change: ShowChange) {
        for (_, handler) in self.handlers.snapshot().iter() {
            handler(change);
        }
    }

    /// Asks for the next frame, or for the time something happens by itself.
    fn wait(self: &Rc<Self>) {
        let (is_moving, next) = {
            let show = self.show.borrow();
            (show.is_moving(), show.time_to_next())
        };
        let rest = self.rest.get().map(|end| (end - self.now.get()).max(0.0));
        self.timer.take();
        if is_moving {
            if !self.is_frame_asked.replace(true) {
                let weak = Rc::downgrade(self);
                MediaContext::instance().request_animation_frame(move |time| {
                    if let Some(this) = weak.upgrade() {
                        this.on_frame(time.total_seconds() * 1_000.0);
                    }
                });
            }
            return;
        }
        self.last_frame.set(None);
        if let Some(time) = [next.or(rest), self.time_to_bookmark()].into_iter().flatten().min_by(f64::total_cmp) {
            let weak = Rc::downgrade(self);
            let action = move || {
                if let Some(this) = weak.upgrade() {
                    this.tick();
                }
            };
            // A little later than it is due: a timer may be early by a part of a millisecond.
            let interval = Duration::from_secs_f64((time + 1.0) / 1_000.0);
            *self.timer.borrow_mut() = Some(DispatcherTimer::run_once(action, interval, DispatcherPriority::INPUT));
        }
    }

    /// The next effects of a preview come by themselves, and its end does.
    fn go_on_with_preview(self: &Rc<Self>, change: &mut ShowChange) {
        let Some(preview) = self.preview.get() else { return };
        let now = self.now.get();
        if self.rest.get().is_some_and(|end| now >= end) {
            self.preview.set(None);
            self.rest.set(None);
            self.show.borrow_mut().end();
            self.show.borrow_mut().take_events();
            change.ended = true;
            return;
        }
        if matches!(preview, ShowPreview::Media(_)) {
            let is_over = !self.playing.borrow().iter().all(|playing| playing.player.is_playing());
            if is_over && self.rest.get().is_none() {
                self.rest.set(Some(now + REST));
            }
            return;
        }
        let mut show = self.show.borrow_mut();
        if show.is_busy() || self.rest.get().is_some() {
            return;
        }
        if preview != ShowPreview::Transition && show.steps_left() > 0 {
            show.next(&self.renderer);
            let look = show.look(&self.renderer);
            drop(show);
            *self.look.borrow_mut() = look;
            change.look = true;
        } else {
            self.rest.set(Some(now + REST));
        }
    }

    /// Calls a handler whenever something is different, until the subscription is dropped.
    pub fn changed(&self, handler: impl Fn(ShowChange) + 'static) -> Subscription {
        subscribe(&self.handlers, Rc::new(handler))
    }

    /// Calls a handler with the address of a link that was followed.
    pub fn link_opened(&self, handler: impl Fn(&str) + 'static) -> Subscription {
        subscribe(&self.open_handlers, Rc::new(handler))
    }

    /// Calls a handler with the name of a macro that a click starts, and with the shape that was clicked.
    /// The show does not run it itself.
    pub fn macro_asked(&self, handler: impl Fn(&str, Option<u32>) + 'static) -> Subscription {
        subscribe(&self.macro_handlers, Rc::new(handler))
    }

    /// What is seen now.
    pub fn look(&self) -> Borrowed<'_, ShowLook> {
        self.look.borrow()
    }

    /// What is seen after the next click.
    pub fn look_after_next(&self) -> Option<(Rc<LaidSheet>, States)> {
        self.show.borrow().look_after_next(&self.renderer)
    }

    /// The slide that is seen.
    pub fn slide(&self) -> Option<usize> {
        self.show.borrow().slide()
    }

    pub fn slide_size(&self) -> Size {
        self.show.borrow().size()
    }

    /// Whether the last slide is gone and the next click ends the show.
    pub fn is_over(&self) -> bool {
        self.show.borrow().is_over()
    }

    /// A click or a key that leads on.
    pub fn next(self: &Rc<Self>) {
        self.act(|show, renderer| show.next(renderer));
    }

    pub fn previous(self: &Rc<Self>) {
        self.act(|show, renderer| show.previous(renderer));
    }

    pub fn go_to(self: &Rc<Self>, slide: usize) {
        self.act(|show, renderer| show.go_to(renderer, slide));
    }

    /// Goes to the next slide even when it is hidden.
    pub fn go_to_following(self: &Rc<Self>) {
        if let Some(slide) = self.slide() {
            self.go_to(slide + 1);
        }
    }

    pub fn go_to_first(self: &Rc<Self>) {
        let first = self.read(|show| show.order().first().copied());
        if let Some(slide) = first {
            self.go_to(slide);
        }
    }

    pub fn go_to_last(self: &Rc<Self>) {
        let last = self.read(|show| show.order().last().copied());
        if let Some(slide) = last {
            self.go_to(slide);
        }
    }

    pub fn end(self: &Rc<Self>) {
        self.act(|show, _| show.end());
    }

    /// A click at a point of the slide.
    pub fn click(self: &Rc<Self>, point: Point) {
        self.act(|show, renderer| show.click(renderer, point));
    }

    /// The pointer is over a point of the slide now, or has left it.
    pub fn hover(self: &Rc<Self>, point: Option<Point>) {
        // Most moves of the pointer change nothing.
        if self.show.borrow().is_hover_new(&self.renderer, point) {
            self.act(|show, renderer| show.hover(renderer, point));
        }
    }

    /// Whether a click at a point of the slide does something of its own.
    pub fn link_at(&self, point: Point) -> Option<LinkAction> {
        self.show.borrow().link_at(&self.renderer, point)
    }

    /// Covers the slide, or uncovers it when it is covered so.
    pub fn toggle_curtain(self: &Rc<Self>, curtain: Curtain) {
        self.act_with(ShowChange { options: true, ..ShowChange::default() }, |show, _| {
            let is_same = show.curtain() == curtain;
            show.set_curtain(if is_same { Curtain::None } else { curtain });
        });
    }

    /// Stops slides from coming by themselves, or lets them again.
    pub fn toggle_paused(self: &Rc<Self>) {
        self.act_with(ShowChange { options: true, ..ShowChange::default() }, |show, _| {
            show.set_paused(!show.is_paused());
        });
    }

    fn raise_options(&self) {
        self.raise(ShowChange { options: true, ..ShowChange::default() });
    }

    // The clock of the speaker.

    /// How long the show runs, in milliseconds.
    pub fn elapsed(&self) -> f64 {
        let (before, since) = self.elapsed.get();
        before + since.map_or(0.0, |since| self.time() - since)
    }

    /// How long the slide was seen until now, in milliseconds.
    pub fn slide_time(&self) -> f64 {
        self.time() - self.seen_since.get()
    }

    pub fn restart_slide_time(&self) {
        self.seen_since.set(self.time());
    }

    pub fn is_timer_running(&self) -> bool {
        self.elapsed.get().1.is_some()
    }

    pub fn set_is_timer_running(&self, is_running: bool) {
        if is_running != self.is_timer_running() {
            let since = is_running.then(|| self.time());
            self.elapsed.set((self.elapsed(), since));
            self.raise_options();
        }
    }

    pub fn restart_timer(&self) {
        let now = self.time();
        self.elapsed.set((0.0, self.elapsed.get().1.map(|_| now)));
        self.raise_options();
    }

    fn note_time(&self) {
        let now = self.now.get();
        self.seen_since.set(now);
        let (before, since) = self.timed.replace((self.slide(), now));
        if let Some(times) = &mut *self.rehearsal.borrow_mut() {
            if let Some(time) = before.and_then(|before| times.get_mut(before)) {
                *time = Some(time.unwrap_or(0.0) + now - since);
            }
        }
    }

    // The pointer.

    pub fn tool(&self) -> ShowTool {
        self.tool.get()
    }

    pub fn set_tool(&self, tool: ShowTool) {
        if self.tool.replace(tool) != tool {
            self.end_stroke();
            self.laser.set(None);
            self.raise(ShowChange { options: true, pointer: true, ..ShowChange::default() });
        }
    }

    pub fn pen_color(&self) -> Color {
        self.pen.get()
    }

    pub fn set_pen_color(&self, color: Color) {
        self.pen.set(color);
        self.raise_options();
    }

    pub fn highlighter_color(&self) -> Color {
        self.highlighter.get()
    }

    pub fn set_highlighter_color(&self, color: Color) {
        self.highlighter.set(color);
        self.raise_options();
    }

    /// The point of the laser on the slide.
    pub fn laser(&self) -> Option<Point> {
        self.laser.get()
    }

    pub fn set_laser(&self, point: Option<Point>) {
        if self.laser.replace(point) != point {
            self.raise(ShowChange { pointer: true, ..ShowChange::default() });
        }
    }

    /// The link that the keys chose.
    pub fn focused_link(&self) -> Option<Rc<LaidShape>> {
        let id = self.focused.get()?;
        self.show.borrow().sheet()?.shape(id).cloned()
    }

    /// Goes to the next link of the slide, or to the one before.
    pub fn focus_link(&self, is_forward: bool) -> bool {
        let links = self.show.borrow().shapes_with_links(&self.renderer);
        let known = links.iter().position(|laid| Some(laid.shape.id) == self.focused.get());
        let next = match (known, is_forward) {
            (None, true) => links.first(),
            (None, false) => links.last(),
            (Some(index), true) => links.get(index + 1),
            (Some(index), false) => index.checked_sub(1).and_then(|index| links.get(index)),
        };
        self.focused.set(next.map(|laid| laid.shape.id));
        self.raise(ShowChange { pointer: true, ..ShowChange::default() });
        next.is_some()
    }

    /// Follows the link that the keys chose.
    pub fn activate_link(self: &Rc<Self>) -> bool {
        let Some(id) = self.focused.take() else { return false };
        self.act_with(ShowChange { pointer: true, ..ShowChange::default() }, |show, renderer| {
            show.activate(renderer, id);
        });
        true
    }

    // The ink.

    /// The ink of the slide that is seen.
    pub fn strokes(&self) -> Vec<Rc<InkStroke>> {
        let slide = self.slide();
        if !self.shows_ink.get() || !matches!(*self.look.borrow(), ShowLook::Slide(..)) {
            return Vec::new();
        }
        self.strokes.borrow().iter().filter(|stroke| Some(stroke.slide) == slide).cloned().collect()
    }

    /// The ink of all slides.
    pub fn all_strokes(&self) -> Vec<Rc<InkStroke>> {
        self.strokes.borrow().clone()
    }

    pub(super) fn with_current_stroke(&self, draw: impl FnOnce(&InkStroke)) {
        if let Some(stroke) = &*self.stroke.borrow() {
            draw(stroke);
        }
    }

    pub fn shows_ink(&self) -> bool {
        self.shows_ink.get()
    }

    pub fn set_shows_ink(&self, value: bool) {
        if self.shows_ink.replace(value) != value {
            self.raise(ShowChange { ink: true, options: true, ..ShowChange::default() });
        }
    }

    /// Starts a line at a point of the slide with the pen or the highlighter.
    pub fn begin_stroke(&self, point: Point) {
        let Some(slide) = self.slide() else { return };
        let stroke = match self.tool.get() {
            ShowTool::Pen => InkStroke::new(slide, point, self.pen.get(), 3.0, false),
            ShowTool::Highlighter => InkStroke::new(slide, point, self.highlighter.get(), 16.0, true),
            _ => return,
        };
        self.stroke.replace(Some(stroke));
        self.shows_ink.set(true);
        self.raise(ShowChange { stroke: true, ..ShowChange::default() });
    }

    pub fn extend_stroke(&self, point: Point) {
        let is_drawing = match &mut *self.stroke.borrow_mut() {
            Some(stroke) => {
                stroke.add(point);
                true
            }
            None => false,
        };
        if is_drawing {
            self.raise(ShowChange { stroke: true, ..ShowChange::default() });
        }
    }

    pub fn end_stroke(&self) {
        if let Some(stroke) = self.stroke.take() {
            self.strokes.borrow_mut().push(Rc::new(stroke));
            self.raise(ShowChange { stroke: true, ink: true, ..ShowChange::default() });
        }
    }

    /// Deletes the lines of the slide near a point.
    pub fn erase(&self, point: Point, radius: f64) {
        let slide = self.slide();
        self.keep_strokes(|stroke| Some(stroke.slide) != slide || !stroke.is_near(point, radius));
    }

    /// Deletes all ink of the slide.
    pub fn clear_ink(&self) {
        let slide = self.slide();
        self.keep_strokes(|stroke| Some(stroke.slide) != slide);
    }

    fn keep_strokes(&self, keeps: impl Fn(&InkStroke) -> bool) {
        let mut strokes = self.strokes.borrow_mut();
        let count = strokes.len();
        strokes.retain(|stroke| keeps(stroke));
        let is_changed = strokes.len() != count;
        drop(strokes);
        if is_changed {
            self.raise(ShowChange { ink: true, ..ShowChange::default() });
        }
    }

    // The zoom.

    /// How many times as large the slide is, and the part of it that is seen.
    pub fn zoom(&self) -> (f64, Rect) {
        let (factor, origin) = self.zoom.get();
        let size = self.slide_size();
        (factor, Rect::new(origin.x, origin.y, size.width / factor, size.height / factor))
    }

    /// Shows a part of the slide larger, with a point of the slide in the middle where that is
    /// possible.
    pub fn set_zoom(&self, factor: f64, center: Point) {
        let factor = factor.clamp(1.0, MAX_ZOOM);
        let size = self.slide_size();
        let (width, height) = (size.width / factor, size.height / factor);
        let origin = Point::new(
            (center.x - width / 2.0).clamp(0.0, size.width - width),
            (center.y - height / 2.0).clamp(0.0, size.height - height),
        );
        if self.zoom.replace((factor, origin)) != (factor, origin) {
            self.raise(ShowChange { zoom: true, ..ShowChange::default() });
        }
    }

    /// Larger or smaller around the middle of what is seen.
    pub fn zoom_by(&self, factor: f64) {
        let (known, area) = self.zoom();
        self.set_zoom(known * factor, area.center());
    }

    // The sounds and videos.

    /// What plays the sounds and the videos. Without it, a show is silent.
    pub fn set_media(&self, media: Option<Rc<dyn ShowMedia>>) {
        *self.media.borrow_mut() = media;
    }

    /// The players of the sounds and videos that are open.
    pub fn players(&self) -> Vec<OpenPlayer> {
        let show = self.show.borrow();
        let (slide, sheet) = (show.slide(), show.sheet());
        let playing = self.playing.borrow();
        let of_shapes = playing.iter().map(|playing| {
            let laid = sheet.filter(|_| slide == Some(playing.slide)).and_then(|sheet| sheet.shape(playing.shape));
            let plays = playing.player.is_playing();
            let is_hidden = match playing.hides {
                Hides::Never => false,
                Hides::WhenStopped => !plays,
                Hides::Always => true,
            };
            OpenPlayer {
                player: Rc::clone(&playing.player),
                is_seen: laid.is_some() && !is_hidden,
                is_full_screen: laid.is_some() && playing.is_full_screen && plays,
                shape: laid.cloned(),
            }
        });
        let sound = self.sound.borrow().clone();
        let sound = sound.map(|player| OpenPlayer { player, shape: None, is_seen: false, is_full_screen: false });
        of_shapes.chain(sound).collect()
    }

    /// The shapes of the slide whose sounds and videos play.
    fn shapes_that_play(&self) -> Vec<u32> {
        let slide = self.slide();
        let playing = self.playing.borrow();
        let here = playing.iter().filter(|playing| slide == Some(playing.slide) && playing.player.is_playing());
        here.map(|playing| playing.shape).collect()
    }

    /// Tells the show where its sounds and videos are, for the effects that wait for bookmarks.
    fn follow_media(&self) {
        let (slide, now) = (self.slide(), self.now.get());
        let playing = self.playing.borrow();
        for playing in playing.iter().filter(|playing| slide == Some(playing.slide)) {
            let position = playing.position(now);
            if playing.player.is_playing() {
                self.show.borrow_mut().media_is_at(playing.shape, position);
            }
        }
    }

    /// How long it takes until something that plays comes to a bookmark that effects wait for.
    fn time_to_bookmark(&self) -> Option<f64> {
        let (slide, show) = (self.slide(), self.show.borrow());
        let playing = self.playing.borrow();
        let here = playing.iter().filter(|playing| slide == Some(playing.slide) && playing.player.is_playing());
        let times = here.filter_map(|playing| show.time_to_bookmark(playing.shape, playing.place.get().0));
        // A player may be late, so the time it takes is looked at now and then.
        times.min_by(f64::total_cmp).map(|time| time.clamp(5.0, 250.0))
    }

    /// Where the sound or the video of a shape is, in milliseconds from the start of its file, when it
    /// is open.
    pub fn media_position(&self, shape: u32) -> Option<f64> {
        let slide = self.slide();
        let playing = self.playing.borrow();
        let found = playing.iter().find(|playing| slide == Some(playing.slide) && playing.shape == shape)?;
        Some(found.position(self.time()))
    }

    fn run_media(self: &Rc<Self>, shape: u32, command: MediaRequest) -> bool {
        let Some(slide) = self.slide() else { return false };
        let known = {
            let playing = self.playing.borrow();
            let known = playing.iter().find(|playing| (playing.slide, playing.shape) == (slide, shape));
            known.map(|playing| (Rc::clone(&playing.player), playing.start))
        };
        let after = |start: Duration, time: f64| start + Duration::from_secs_f64(time.max(0.0) / 1_000.0);
        let starts = |from: Duration| self.show.borrow_mut().media_starts(shape, milliseconds(from));
        if let Some((player, start)) = known {
            match command {
                MediaRequest::Play(time) => {
                    let from = after(start, time);
                    starts(from);
                    let playing = self.playing.borrow();
                    let known = playing.iter().find(|playing| (playing.slide, playing.shape) == (slide, shape));
                    if let Some(playing) = known {
                        playing.place.set((milliseconds(from), self.now.get()));
                    }
                    drop(playing);
                    player.play(Some(from));
                }
                MediaRequest::Toggle if player.is_playing() => player.pause(),
                MediaRequest::Toggle => player.play(None),
                MediaRequest::Stop => player.pause(),
            }
            return true;
        }
        if command == MediaRequest::Stop {
            return false;
        }
        let Some(media) = self.media.borrow().clone() else { return false };
        let (file, slides, is_full_screen, hides) = {
            let show = self.show.borrow();
            let Some(sheet) = show.sheet() else { return false };
            let node = show.media(shape);
            let file = ShowMediaFile::of_shape(show.presentation(), &sheet.context.sheet, shape, node);
            let Some(file) = file else { return false };
            let hides = match node {
                _ if !file.is_video => Hides::Always,
                Some(node) if !node.shows_when_stopped => Hides::WhenStopped,
                _ => Hides::Never,
            };
            let is_full_screen = file.is_video && node.is_some_and(|node| node.is_full_screen);
            (file, node.map_or(1, |node| node.slides), is_full_screen, hides)
        };
        let Some(player) = media.open(&file) else { return false };
        let weak = Rc::downgrade(self);
        player.set_on_change(Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                this.act_with(ShowChange { media: true, ..ShowChange::default() }, |_, _| {});
            }
        }));
        let start = file.start();
        let from = match command {
            MediaRequest::Play(time) => after(start, time),
            _ => start,
        };
        starts(from);
        player.play(Some(from));
        let place = Cell::new((milliseconds(from), self.now.get()));
        self.playing.borrow_mut().push(Playing { slide, shape, start, slides, is_full_screen, hides, place, player });
        true
    }

    /// Ends what does not go on when another slide comes.
    fn stop_media(&self, all: bool) -> bool {
        let slide = self.slide();
        let mut playing = self.playing.borrow_mut();
        let count = playing.len();
        playing.retain(|playing| {
            let is_near =
                |slide: usize| (playing.slide..playing.slide.saturating_add(playing.slides as usize)).contains(&slide);
            !all && slide.is_some_and(is_near)
        });
        let is_changed = playing.len() != count;
        drop(playing);
        is_changed | (all && self.sound.take().is_some())
    }

    /// Stops or goes on with the video or the sound of the slide.
    pub fn toggle_media(self: &Rc<Self>) {
        let player = self.playing.borrow().last().map(|playing| Rc::clone(&playing.player));
        if let Some(player) = player {
            match player.is_playing() {
                true => player.pause(),
                false => player.play(None),
            }
            self.act_with(ShowChange { media: true, ..ShowChange::default() }, |_, _| {});
        }
    }
}

fn is_same_look(one: &ShowLook, two: &ShowLook) -> bool {
    match (one, two) {
        (ShowLook::Nothing, ShowLook::Nothing) => true,
        (ShowLook::Slide(one, states), ShowLook::Slide(two, others)) => Rc::ptr_eq(one, two) && states == others,
        (ShowLook::Passing(one), ShowLook::Passing(two)) => Rc::ptr_eq(one, two),
        _ => false,
    }
}
