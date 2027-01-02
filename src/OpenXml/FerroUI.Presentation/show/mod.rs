//! A slide show: which slide is seen, how far its animations are, and what comes next.
//!
//! A [`SlideShow`] has no clock and no window of its own. The application tells it the time and what
//! the user does, draws the [`Scene`] it gives for each frame, and carries out its [`ShowEvent`]s.

mod action;
mod film;
mod settings;
mod sounds;
mod soundtrack;
#[cfg(test)]
mod tests;

pub use action::LinkAction;
pub use film::{Film, FilmFrame, FilmOptions};
pub use settings::{ShowKind, ShowSettings, ShowSlides};
pub(crate) use sounds::WAVE;
pub use sounds::{BuiltInSound, SOUNDS};
pub use soundtrack::{Sound, SoundDecoder, SAMPLE_RATE};

use crate::model::{Presentation, Sheet, Zoom};
use crate::render::{FieldValues, LaidShape, LaidSheet, RenderOptions, SheetColors, SlideRenderer, States};
use crate::timing::{Behavior, BehaviorKind, MediaNode, Moment, State, Target, Timeline, Timing};
use crate::transition::{Frame, Transition, TransitionKind, TransitionSound, ZoomWay};
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::text::{CharacterProperties, Hyperlink};
use ferroui_geometry::{Point, Rect, Size};
use rustc_hash::{FxHashMap, FxHashSet};
use std::rc::Rc;
use std::sync::Arc;

/// Something the application has to do for the show.
#[derive(Clone, Debug, PartialEq)]
pub enum ShowEvent {
    /// Another slide is seen.
    Slide(usize),
    /// A sound of the presentation, from its part.
    PlaySound {
        part: String,
        is_looped: bool,
    },
    StopSound,
    /// Something is to be done with the sound or the video of a shape.
    Media {
        shape: u32,
        command: MediaRequest,
    },
    /// An address, a file or a program.
    Open(String),
    Program(String),
    /// A macro is to run, which a click on a shape starts.
    Macro {
        name: String,
        shape: Option<u32>,
    },
    /// The show is over.
    Ended,
}

/// What is done with a sound or a video.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaRequest {
    /// From a time in milliseconds.
    Play(f64),
    Toggle,
    Stop,
}

/// What covers the slide.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Curtain {
    #[default]
    None,
    Black,
    White,
}

/// What is seen of a show at a moment.
#[derive(Clone)]
pub enum ShowLook {
    /// Nothing: before the start, behind a curtain and after the last slide.
    Nothing,
    /// A slide whose shapes are in states. Each shape can be drawn by itself.
    Slide(Rc<LaidSheet>, States),
    /// Two slides in the middle of a transition.
    Passing(Rc<Scene>),
}

/// A timeline and when its steps were started, in the time of the show.
#[derive(Clone, Debug, Default)]
struct Track {
    timeline: Timeline,
    /// The time of the start of each step; minus infinity for one that is over.
    started: Vec<f64>,
}

impl Track {
    fn new(timeline: Timeline) -> Self {
        Self { timeline, started: Vec::new() }
    }

    fn elapsed(&self, now: f64) -> Vec<f64> {
        self.started.iter().map(|start| now - start).collect()
    }

    fn is_running(&self, now: f64) -> bool {
        self.started.iter().enumerate().any(|(step, start)| self.timeline.is_running(step, now - start))
    }

    /// Whether something runs that has an end.
    fn is_busy(&self, now: f64) -> bool {
        let busy = |(step, start): (usize, &f64)| now - start < self.timeline.steps[step].duration;
        self.started.iter().enumerate().any(busy)
    }

    /// Starts the next step, when there is one. What runs is over then.
    fn advance(&mut self, now: f64) -> bool {
        let has_next = self.started.len() < self.timeline.steps.len();
        if has_next {
            self.finish();
            self.started.push(now);
        }
        has_next
    }

    fn finish(&mut self) {
        self.started.fill(f64::NEG_INFINITY);
    }

    /// How many steps start by themselves: none or one.
    fn automatic(&self) -> usize {
        usize::from(self.timeline.steps.first().is_some_and(|step| !step.starts_with_click))
    }
}

/// A slide that is seen or was seen a moment ago.
struct Stage {
    index: usize,
    sheet: Rc<LaidSheet>,
    timing: Timing,
    main: Track,
    reactions: Vec<Reaction>,
    transition: Transition,
    /// The time the slide was whole for the first time.
    since: f64,
    /// The sounds and videos of the slide that play.
    playing: Vec<u32>,
    /// Where the sounds and videos were when they started, and when they were asked for last.
    heard: FxHashMap<u32, (f64, f64)>,
}

/// Effects that wait for a click on a shape, or for a bookmark of its sound or video.
struct Reaction {
    shape: u32,
    /// The time of the bookmark; infinite for one that is not there.
    at: Option<f64>,
    track: Track,
}

impl Stage {
    fn reacts_to_click(&self, shape: u32) -> bool {
        self.reactions.iter().any(|reaction| reaction.shape == shape && reaction.at.is_none())
    }

    fn states(&self, renderer: &SlideRenderer, now: f64) -> States {
        let base = |target: &Target| renderer.base(&self.sheet, target);
        let mut states = self.main.timeline.at(Moment { elapsed: &self.main.elapsed(now) }, &base);
        for Reaction { track, .. } in &self.reactions {
            let elapsed = track.elapsed(now);
            for (target, state) in track.timeline.at(Moment { elapsed: &elapsed }, &base) {
                // What a click starts comes over what the slide does by itself.
                if !elapsed.is_empty() || !states.contains_key(&target) {
                    states.insert(target, state);
                }
            }
        }
        hide_media(&self.timing, &self.playing, &mut states);
        states.retain(|_, state| *state != State::default());
        states
    }

    fn is_visible(&self, states: &States, shape: u32) -> bool {
        states.get(&Target::Shape(shape)).is_none_or(|state| !state.is_gone())
    }
}

/// The sounds and videos of a slide that are not seen while they do not play.
fn hidden_media(timing: &Timing) -> impl Iterator<Item = &MediaNode> {
    timing.media.iter().filter(|media| !media.shows_when_stopped)
}

/// Hides the videos that do not play, when they are not to be seen then. Of a sound, the same
/// choice hides its symbol in the whole show.
fn hide_media(timing: &Timing, playing: &[u32], states: &mut States) {
    for media in hidden_media(timing) {
        let is_seen = media.is_video && playing.contains(&media.shape);
        states.entry(Target::Shape(media.shape)).or_default().is_visible &= is_seen;
    }
}

/// The slide before, while the transition runs.
struct Passing {
    before: Option<Before>,
    kind: TransitionKind,
    /// The way into a picture of the slide, or back out of it, which takes the place of the
    /// transition.
    zoom: Option<Passage>,
    start: f64,
    duration: f64,
    frame: Option<Frame>,
    /// What was made last, and how far the transition was.
    drawn: Option<(f64, Rc<Scene>)>,
}

struct Before {
    sheet: Rc<LaidSheet>,
    frame: Frame,
}

/// The way through a zoom.
#[derive(Clone, Copy)]
enum Passage {
    In(ZoomWay),
    Out(ZoomWay),
}

/// Where a show goes on after the slides that a link or a zoom led to.
struct Back {
    order: Vec<usize>,
    position: usize,
    /// How many steps of its animations the slide had done.
    steps: usize,
    way: Option<ZoomWay>,
}

/// How a slide comes.
#[derive(Clone, Copy, PartialEq)]
enum Entry {
    /// With its transition.
    Forward,
    /// With everything that happened on it.
    Backward,
    /// As it was left, after some steps of its animations.
    Return(usize),
}

/// How the letters at a point of the sheet are formatted.
fn characters_at(laid: &LaidShape, point: Point) -> Option<&CharacterProperties> {
    let text = laid.text.as_ref()?;
    let (sheet, own) = laid.to_sheet().try_invert().zip(text.transform.try_invert())?;
    text.layout.characters_at(point * sheet * own).map(|own| &**own)
}

/// A show that runs.
pub struct SlideShow {
    presentation: Arc<Presentation>,
    settings: ShowSettings,
    order: Vec<usize>,
    /// Where the show is in its order; the length of it at the black slide at the end.
    position: usize,
    stage: Option<Stage>,
    passing: Option<Passing>,
    now: f64,
    /// When the clock of the slide was stopped.
    paused: bool,
    curtain: Curtain,
    viewed: Vec<usize>,
    /// Where custom shows and zooms lead back to.
    back: Vec<Back>,
    events: Vec<ShowEvent>,
    /// Actions of effects that wait for their time: when, which shape, and what.
    commands: Vec<(f64, ShowEvent)>,
    scale: f64,
    fields: FieldValues,
    count: u32,
    /// What is under the pointer that does something without a click.
    hovered: Option<(u32, Hyperlink)>,
}

impl SlideShow {
    /// A show of a presentation. Nothing is seen until [`start`](Self::start).
    pub fn new(presentation: Arc<Presentation>, settings: ShowSettings) -> Self {
        let order = Self::order_of(&presentation, settings.slides);
        Self {
            presentation,
            settings,
            order,
            position: 0,
            stage: None,
            passing: None,
            now: 0.0,
            paused: false,
            curtain: Curtain::None,
            viewed: Vec::new(),
            back: Vec::new(),
            events: Vec::new(),
            commands: Vec::new(),
            scale: 1.0,
            fields: FieldValues::default(),
            count: 0,
            hovered: None,
        }
    }

    fn order_of(presentation: &Presentation, slides: ShowSlides) -> Vec<usize> {
        let all = 0..presentation.slide_count();
        let custom = |id: u32| {
            let show = presentation.custom_shows().into_iter().find(|show| show.id == id)?;
            Some(show.slides.iter().filter_map(|uri| presentation.index_of_part(uri)).collect::<Vec<_>>())
        };
        let chosen = match slides {
            ShowSlides::All => all.collect(),
            ShowSlides::Range(start, end) => {
                all.filter(|index| (start as usize..=end as usize).contains(&(index + 1))).collect()
            }
            ShowSlides::Custom(id) => custom(id).unwrap_or_else(|| all.collect()),
        };
        let is_seen = |index: &usize| !presentation.slide(*index).is_hidden();
        chosen.into_iter().filter(is_seen).collect()
    }

    pub fn presentation(&self) -> &Arc<Presentation> {
        &self.presentation
    }

    pub fn settings(&self) -> &ShowSettings {
        &self.settings
    }

    /// The slides of the show in their order.
    pub fn order(&self) -> &[usize] {
        &self.order
    }

    /// Where the show is in its [`order`](Self::order); the length of it after the last slide.
    pub fn position(&self) -> usize {
        self.position
    }

    /// The slide that is seen; `None` before the start and at the end.
    pub fn slide(&self) -> Option<usize> {
        self.stage.as_ref().map(|stage| stage.index)
    }

    /// The slide that comes after this one.
    pub fn next_slide(&self) -> Option<usize> {
        let next = self.order.get(self.position + 1).copied();
        next.or_else(|| self.back.last().and_then(|back| back.order.get(back.position).copied()))
    }

    pub fn is_over(&self) -> bool {
        self.position >= self.order.len()
    }

    /// How many clicks the slide still has before the next one comes.
    pub fn steps_left(&self) -> usize {
        self.stage.as_ref().map_or(0, |stage| stage.main.timeline.steps.len() - stage.main.started.len())
    }

    /// The slide as it is laid out, for what an application draws over it.
    pub fn sheet(&self) -> Option<&Rc<LaidSheet>> {
        self.stage.as_ref().map(|stage| &stage.sheet)
    }

    pub fn transition(&self) -> Option<&Transition> {
        self.stage.as_ref().map(|stage| &stage.transition)
    }

    /// How many pixels of the screen a unit of the slide has: how sharp the pictures of transitions
    /// are.
    pub fn set_scale(&mut self, scale: f64) {
        self.scale = scale.clamp(0.05, 8.0);
    }

    /// The time for the fields with dates.
    pub fn set_fields(&mut self, fields: FieldValues) {
        self.fields = fields;
    }

    pub fn curtain(&self) -> Curtain {
        self.curtain
    }

    pub fn set_curtain(&mut self, curtain: Curtain) {
        self.curtain = curtain;
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    /// Stops slides from coming by themselves, or lets them again.
    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
        if let (false, Some(stage)) = (paused, &mut self.stage) {
            stage.since = self.now;
        }
    }

    /// What the application has to do since it asked the last time.
    pub fn take_events(&mut self) -> Vec<ShowEvent> {
        std::mem::take(&mut self.events)
    }

    /// Starts the show at a slide, or at the one that is seen after it when it is hidden.
    pub fn start(&mut self, renderer: &SlideRenderer, slide: usize, now: f64) {
        self.now = now;
        let position = match self.order.iter().position(|index| *index == slide) {
            Some(position) => position,
            // A hidden slide is shown when the show starts at it.
            None if self.settings.slides == ShowSlides::All && slide < self.presentation.slide_count() => {
                let position = self.order.partition_point(|index| *index < slide);
                self.order.insert(position, slide);
                position
            }
            None => 0,
        };
        self.show(renderer, position, Entry::Forward);
    }

    /// Starts the show at a slide that is there at once, whatever its transition is.
    pub fn start_without_transition(&mut self, renderer: &SlideRenderer, slide: usize, now: f64) {
        self.start(renderer, slide, now);
        if self.passing.take().is_some() {
            if let Some(stage) = &mut self.stage {
                stage.since = self.now;
            }
            self.begin();
        }
    }

    /// The animations of a slide. Without them there is still how its sounds and videos play.
    fn timing_of(&self, slide: &Sheet) -> Timing {
        let mut timing = slide.timing.as_deref().map(Timing::read).unwrap_or_default();
        if !self.settings.has_animation {
            timing.effects.clear();
            timing.interactions.clear();
        }
        timing
    }

    /// Goes to a place in the order.
    fn show(&mut self, renderer: &SlideRenderer, position: usize, entry: Entry) {
        self.show_through(renderer, position, entry, None);
    }

    /// Goes to a place in the order, perhaps through a zoom.
    fn show_through(&mut self, renderer: &SlideRenderer, position: usize, entry: Entry, zoom: Option<Passage>) {
        if position >= self.order.len() {
            if let Some(back) = self.back.pop() {
                self.order = back.order;
                let way = back.way.map(Passage::Out);
                return self.show_through(renderer, back.position, Entry::Return(back.steps), way);
            }
        }
        self.curtain = Curtain::None;
        self.commands.clear();
        self.hovered = None;
        let before = self.stage.take().map(|stage| {
            let states = stage.states(renderer, self.now);
            Before { frame: renderer.animated_frame(&stage.sheet, &states), sheet: stage.sheet }
        });
        self.passing = None;
        self.position = position;
        let Some(index) = self.order.get(position).copied() else {
            self.events.push(ShowEvent::StopSound);
            return;
        };
        let slide = self.presentation.slide(index);
        let sheet = self.lay_out(renderer, index);
        let timing = self.timing_of(&slide);
        let timeline = |effects: &[_]| Timeline::new(effects, Some(&*slide));
        let mut main = Track::new(timeline(&timing.effects));
        let reactions = timing
            .interactions
            .iter()
            .map(|interaction| {
                let media = interaction.bookmark.as_ref().and_then(|_| slide.shape(interaction.shape)?.media());
                let at = interaction.bookmark.as_ref().map(|name| {
                    let bookmark = media.iter().flat_map(|media| &media.bookmarks).find(|known| known.name == *name);
                    bookmark.map_or(f64::INFINITY, |bookmark| bookmark.time)
                });
                Reaction { shape: interaction.shape, at, track: Track::new(timeline(&interaction.effects)) }
            })
            .collect();
        let steps = main.timeline.steps.len();
        main.started = match entry {
            Entry::Forward => Vec::new(),
            Entry::Backward => vec![f64::NEG_INFINITY; steps],
            Entry::Return(done) => vec![f64::NEG_INFINITY; done.min(steps)],
        };
        let transition = Transition::of_sheet(&slide);
        self.count += 1;
        let kind = transition.kind.chosen(self.count);
        let duration = match zoom {
            Some(Passage::In(way) | Passage::Out(way)) => way.duration,
            None if entry == Entry::Forward && kind != TransitionKind::None => transition.duration,
            None => 0.0,
        };
        if entry == Entry::Forward {
            match &transition.sound {
                Some(TransitionSound::Stop) => self.events.push(ShowEvent::StopSound),
                Some(TransitionSound::Play { relationship, is_looped, .. }) => {
                    if let Some(part) = slide.resolve(relationship) {
                        self.events.push(ShowEvent::PlaySound { part, is_looped: *is_looped });
                    }
                }
                None => {}
            }
        }
        self.viewed.push(index);
        self.events.push(ShowEvent::Slide(index));
        let since = self.now + duration;
        self.stage = Some(Stage {
            index,
            sheet,
            timing,
            main,
            reactions,
            transition,
            since,
            playing: Vec::new(),
            heard: FxHashMap::default(),
        });
        if duration > 0.0 {
            self.passing = Some(Passing { before, kind, zoom, start: self.now, duration, frame: None, drawn: None });
        } else {
            self.begin();
        }
    }

    fn lay_out(&self, renderer: &SlideRenderer, index: usize) -> Rc<LaidSheet> {
        let slide = self.presentation.slide(index);
        let number = Some(self.presentation.first_number() + index as i32);
        let options = RenderOptions {
            fields: FieldValues { number, ..self.fields },
            shows_prompts: false,
            colors: SheetColors::Own,
        };
        let context = self.presentation.context(&slide);
        Rc::new(renderer.lay_out(context, self.presentation.slide_size(), options, None))
    }

    /// The slide is there: its first effects start when they do not wait for a click.
    fn begin(&mut self) {
        let Some(stage) = &mut self.stage else { return };
        if stage.main.started.is_empty() && stage.main.automatic() == 1 {
            let start = stage.since;
            stage.main.advance(start);
            let commands = commands(stage, &stage.main, 0);
            self.queue(commands, start);
        }
    }

    fn queue(&mut self, commands: Vec<(f64, ShowEvent)>, start: f64) {
        self.commands.extend(commands.into_iter().map(|(time, event)| (start + time, event)));
    }

    /// Lets time pass: transitions end, sounds start, and slides come that come by themselves.
    pub fn advance(&mut self, renderer: &SlideRenderer, now: f64) {
        self.now = now.max(self.now);
        if self.passing.as_ref().is_some_and(|passing| self.now >= passing.start + passing.duration) {
            self.passing = None;
            self.begin();
        }
        let now = self.now;
        let events = &mut self.events;
        self.commands.retain(|(time, event)| {
            let is_due = *time <= now;
            if is_due {
                events.push(event.clone());
            }
            !is_due
        });
        if self.passing.is_some() || self.paused || !self.settings.uses_timings {
            return;
        }
        let Some(stage) = &self.stage else { return };
        // The time of a slide goes on while its effects do, but the next one waits for their end.
        let is_due = stage.transition.after.is_some_and(|after| now >= stage.since + after);
        if is_due && !stage.main.is_busy(now) {
            // Effects that wait for a click come one after the other.
            if !self.step() {
                self.go_on(renderer);
            }
        }
    }

    /// Whether the next frame is another one than this one.
    pub fn is_moving(&self) -> bool {
        self.passing.is_some()
            || !self.commands.is_empty()
            || self.stage.as_ref().is_some_and(|stage| {
                stage.main.is_running(self.now) || stage.reactions.iter().any(|it| it.track.is_running(self.now))
            })
    }

    /// Whether one slide is passing into another one.
    pub fn is_passing(&self) -> bool {
        self.passing.is_some()
    }

    /// Whether a transition or an effect that has an end runs. Something that turns until the next
    /// slide comes does not count, as it does for [`is_moving`](Self::is_moving).
    pub fn is_busy(&self) -> bool {
        let is_busy =
            |stage: &Stage| stage.main.is_busy(self.now) || stage.reactions.iter().any(|it| it.track.is_busy(self.now));
        self.passing.is_some() || self.stage.as_ref().is_some_and(is_busy)
    }

    /// The time until something happens by itself, in milliseconds, when nothing moves before it.
    pub fn time_to_next(&self) -> Option<f64> {
        let stage = self.stage.as_ref().filter(|_| self.settings.uses_timings && !self.paused)?;
        stage.transition.after.map(|after| (stage.since + after - self.now).max(0.0))
    }

    /// Starts the next effects of the slide. `false` when it has none.
    fn step(&mut self) -> bool {
        let now = self.now;
        let Some(stage) = &mut self.stage else { return false };
        if !stage.main.advance(now) {
            return false;
        }
        let commands = commands(stage, &stage.main, stage.main.started.len() - 1);
        self.queue(commands, now);
        true
    }

    /// A click or a key: the next effects, or the next slide.
    pub fn next(&mut self, renderer: &SlideRenderer) {
        if self.curtain != Curtain::None {
            self.curtain = Curtain::None;
            return;
        }
        if self.is_over() {
            self.events.push(ShowEvent::Ended);
            return;
        }
        if self.passing.take().is_some() {
            // The transition is over at once.
            if let Some(stage) = &mut self.stage {
                stage.since = self.now;
            }
            self.begin();
            return;
        }
        if !self.step() {
            self.go_on(renderer);
        }
    }

    /// How many clicks the effects of the slide wait for, and how many of them there were.
    pub fn clicks(&self) -> (usize, usize) {
        let Some(stage) = &self.stage else { return (0, 0) };
        let (all, done, own) = (stage.main.timeline.steps.len(), stage.main.started.len(), stage.main.automatic());
        (all - own, done.saturating_sub(own))
    }

    /// Goes to a click of the slide, forward or back. What comes before it is over, and its own effects
    /// start.
    pub fn go_to_click(&mut self, click: usize) {
        self.passing = None;
        self.commands.clear();
        if let Some(stage) = &mut self.stage {
            let wanted = (stage.main.automatic() + click).min(stage.main.timeline.steps.len());
            stage.main.started = vec![f64::NEG_INFINITY; wanted.saturating_sub(usize::from(click > 0))];
            if click > 0 && wanted > 0 {
                self.step();
            }
        }
    }

    /// The next slide, whatever effects this one still has.
    pub fn go_on(&mut self, renderer: &SlideRenderer) {
        let next = self.position + 1;
        let next = if next >= self.order.len() && self.settings.is_looped && self.back.is_empty() { 0 } else { next };
        self.show(renderer, next, Entry::Forward);
    }

    /// Takes the last effects back, or goes to the slide before.
    pub fn previous(&mut self, renderer: &SlideRenderer) {
        if self.curtain != Curtain::None {
            self.curtain = Curtain::None;
            return;
        }
        self.passing = None;
        self.commands.clear();
        if let Some(stage) = &mut self.stage {
            if stage.main.started.len() > stage.main.automatic() {
                stage.main.started.pop();
                stage.main.finish();
                return;
            }
        }
        if let Some(before) = self.position.checked_sub(1) {
            self.show(renderer, before, Entry::Backward);
        } else if !self.back.is_empty() {
            // Before the first slide of a zoom there is the one with its picture.
            self.show(renderer, self.order.len(), Entry::Backward);
        }
    }

    /// Where a slide is in the order, which a hidden one gets into.
    fn place_of(&mut self, slide: usize) -> usize {
        self.order.iter().position(|index| *index == slide).unwrap_or_else(|| {
            let position = self.order.partition_point(|index| *index < slide);
            self.order.insert(position, slide);
            position
        })
    }

    /// Goes to a slide, also to a hidden one.
    pub fn go_to(&mut self, renderer: &SlideRenderer, slide: usize) {
        if slide >= self.presentation.slide_count() {
            return;
        }
        let position = self.place_of(slide);
        self.show(renderer, position, Entry::Forward);
    }

    /// Goes to a slide as it was left: one that was seen already comes with all its effects done.
    pub fn go_back_to(&mut self, renderer: &SlideRenderer, slide: usize) {
        if slide < self.presentation.slide_count() {
            let entry = if self.viewed.contains(&slide) { Entry::Backward } else { Entry::Forward };
            let position = self.place_of(slide);
            self.show(renderer, position, entry);
        }
    }

    /// Goes into a zoom of the slide.
    fn enter(&mut self, renderer: &SlideRenderer, zoom: &Zoom, picture: Rect) {
        let slides = self.presentation.slides_of_zoom(&zoom.target);
        let Some(first) = slides.first().copied() else { return };
        let way = zoom.duration.filter(|duration| *duration > 0.0 && picture.width > 0.0 && picture.height > 0.0);
        let way = way.map(|duration| ZoomWay { picture, duration, shows_background: zoom.shows_background });
        let position = if zoom.returns {
            self.leave_for(slides, way);
            0
        } else {
            self.place_of(first)
        };
        self.show_through(renderer, position, Entry::Forward, way.map(Passage::In));
    }

    /// Takes other slides for a while, and remembers where the show is.
    fn leave_for(&mut self, slides: Vec<usize>, way: Option<ZoomWay>) {
        let steps = self.stage.as_ref().map_or(0, |stage| stage.main.started.len());
        let order = std::mem::replace(&mut self.order, slides);
        self.back.push(Back { order, position: self.position, steps, way });
    }

    /// Ends the show.
    pub fn end(&mut self) {
        self.stage = None;
        self.passing = None;
        self.position = self.order.len();
        self.events.push(ShowEvent::StopSound);
        self.events.push(ShowEvent::Ended);
    }

    /// What a click at a point of the slide would do beside going on; the pointer is a hand there.
    pub fn link_at(&self, renderer: &SlideRenderer, point: Point) -> Option<LinkAction> {
        match self.target_at(renderer, point)? {
            Clicked::Link(link, _) => {
                let stage = self.stage.as_ref()?;
                Some(LinkAction::of(&link, &stage.sheet.context.sheet, &self.presentation))
            }
            Clicked::Zoom(zoom, _) => Some(match self.presentation.slides_of_zoom(&zoom.target).first() {
                Some(slide) => LinkAction::Slide(*slide),
                None => LinkAction::None,
            }),
            Clicked::Effects(_) | Clicked::Media(_) => Some(LinkAction::None),
        }
    }

    /// The text or the shape at a point that does something when the pointer comes over it.
    fn hovered_at(&self, renderer: &SlideRenderer, point: Point) -> Option<(u32, Hyperlink)> {
        let stage = self.stage.as_ref().filter(|_| self.passing.is_none() && self.curtain == Curtain::None)?;
        let hit = renderer.hit(&stage.sheet, point, 0.0)?;
        let states = stage.states(renderer, self.now);
        if !hit.path.iter().all(|laid| stage.is_visible(&states, laid.shape.id)) {
            return None;
        }
        let laid = hit.shape();
        let in_text = characters_at(laid, point).and_then(|own| own.hover.clone());
        in_text
            .map(|link| (laid.shape.id, link))
            .or_else(|| hit.path.iter().rev().find_map(|laid| Some((laid.shape.id, laid.shape.hover.clone()?))))
    }

    /// Whether [`hover`](Self::hover) at a point would change anything.
    pub fn is_hover_new(&self, renderer: &SlideRenderer, point: Option<Point>) -> bool {
        point.and_then(|point| self.hovered_at(renderer, point)) != self.hovered
    }

    /// The pointer is over a point of the slide now, or has left it. What does something when the
    /// pointer comes over it does it once, until the pointer comes again.
    pub fn hover(&mut self, renderer: &SlideRenderer, point: Option<Point>) {
        let over = point.and_then(|point| self.hovered_at(renderer, point));
        if over == self.hovered {
            return;
        }
        self.hovered.clone_from(&over);
        if let Some((shape, link)) = over {
            self.follow(renderer, &link, shape);
        }
    }

    /// The shapes with a link or an action that are seen now, in the order of the slide: what the
    /// keys go through.
    pub fn shapes_with_links(&self, renderer: &SlideRenderer) -> Vec<Rc<LaidShape>> {
        let Some(stage) = self.stage.as_ref().filter(|_| self.passing.is_none()) else { return Vec::new() };
        let states = stage.states(renderer, self.now);
        let mut found = Vec::new();
        let mut rest: Vec<&Rc<LaidShape>> = stage.sheet.shapes.iter().rev().collect();
        while let Some(laid) = rest.pop() {
            if laid.shape.is_hidden || !stage.is_visible(&states, laid.shape.id) {
                continue;
            }
            let has_effects = stage.reacts_to_click(laid.shape.id);
            let shape = &laid.shape;
            if has_effects || shape.click.is_some() || shape.zoom.is_some() || shape.media().is_some() {
                found.push(Rc::clone(laid));
            }
            rest.extend(laid.children.iter().rev());
        }
        found
    }

    /// Does what a click on a shape does: follows its link, starts its effects, or plays it.
    pub fn activate(&mut self, renderer: &SlideRenderer, shape: u32) {
        let Some(stage) = &self.stage else { return };
        if stage.reacts_to_click(shape) {
            return self.start_effects(&|reaction| reaction.shape == shape && reaction.at.is_none());
        }
        let Some(laid) = stage.sheet.shape(shape).cloned() else { return };
        if let Some(zoom) = &laid.shape.zoom {
            return self.enter(renderer, zoom, picture_of(&laid));
        }
        match &laid.shape.click {
            Some(link) if link.action() != Some("ppaction://media") => self.follow(renderer, link, shape),
            _ if laid.shape.media().is_some() => {
                self.events.push(ShowEvent::Media { shape, command: MediaRequest::Toggle });
            }
            _ => {}
        }
    }

    /// Starts the sound or the video of a shape, or stops it.
    pub fn play(&mut self, shape: u32) {
        self.events.push(ShowEvent::Media { shape, command: MediaRequest::Toggle });
    }

    /// The slides in the order they were seen.
    pub fn viewed(&self) -> &[usize] {
        &self.viewed
    }

    /// Goes to the slide that was seen before this one.
    pub fn go_to_last_viewed(&mut self, renderer: &SlideRenderer) {
        if let Some(before) = self.viewed.len().checked_sub(2) {
            let slide = self.viewed[before];
            self.viewed.truncate(before);
            self.go_to(renderer, slide);
        }
    }

    /// Goes through the slides of a custom show, and then comes back or ends.
    pub fn go_to_custom_show(&mut self, renderer: &SlideRenderer, id: u32, returns: bool) {
        let order = Self::order_of(&self.presentation, ShowSlides::Custom(id));
        if !order.is_empty() {
            if returns {
                self.leave_for(order, None);
            } else {
                self.order = order;
            }
            self.show(renderer, 0, Entry::Forward);
        }
    }

    fn target_at(&self, renderer: &SlideRenderer, point: Point) -> Option<Clicked> {
        let stage = self.stage.as_ref().filter(|_| self.passing.is_none())?;
        let states = stage.states(renderer, self.now);
        let hit = renderer.hit(&stage.sheet, point, 0.0)?;
        if !hit.path.iter().all(|laid| stage.is_visible(&states, laid.shape.id)) {
            return None;
        }
        // A link in the text comes before the one of its shape.
        let laid = hit.shape();
        if let Some(link) = characters_at(laid, point).and_then(|own| own.click.clone()) {
            return Some(Clicked::Link(link, laid.shape.id));
        }
        hit.path.iter().rev().find_map(|laid| {
            let shape = &laid.shape;
            if stage.reacts_to_click(shape.id) {
                return Some(Clicked::Effects(shape.id));
            }
            if let Some(zoom) = &shape.zoom {
                return Some(Clicked::Zoom(Arc::clone(zoom), picture_of(laid)));
            }
            let is_media = shape.media().is_some();
            match &shape.click {
                Some(link) if !is_media || link.action() != Some("ppaction://media") => {
                    Some(Clicked::Link(link.clone(), shape.id))
                }
                _ => is_media.then_some(Clicked::Media(shape.id)),
            }
        })
    }

    /// A click at a point of the slide: a link, the effects of a shape, or the next effects.
    pub fn click(&mut self, renderer: &SlideRenderer, point: Point) {
        if self.curtain != Curtain::None || self.is_over() {
            return self.next(renderer);
        }
        match self.target_at(renderer, point) {
            Some(Clicked::Link(link, shape)) => self.follow(renderer, &link, shape),
            Some(Clicked::Zoom(zoom, picture)) => self.enter(renderer, &zoom, picture),
            Some(Clicked::Media(shape)) => {
                self.events.push(ShowEvent::Media { shape, command: MediaRequest::Toggle });
            }
            Some(Clicked::Effects(shape)) => {
                self.start_effects(&|reaction| reaction.shape == shape && reaction.at.is_none());
            }
            None => {
                let goes_on = self.stage.as_ref().is_none_or(|stage| stage.transition.on_click);
                // Without a click that leads on, effects still wait for one.
                if self.settings.kind != ShowKind::Kiosk && (goes_on || self.steps_left() > 0) {
                    self.next(renderer);
                }
            }
        }
    }

    /// Starts the next effects of some reactions.
    fn start_effects(&mut self, starts: &dyn Fn(&Reaction) -> bool) {
        let now = self.now;
        let Some(stage) = &mut self.stage else { return };
        let mut started = Vec::new();
        for (index, reaction) in stage.reactions.iter_mut().enumerate().filter(|(_, reaction)| starts(reaction)) {
            let track = &mut reaction.track;
            if !track.advance(now) {
                // After the last step the first one comes again.
                track.started.clear();
                track.advance(now);
            }
            started.push((index, track.started.len().saturating_sub(1)));
        }
        let of = |(index, step): (usize, usize)| commands(stage, &stage.reactions[index].track, step);
        let queued: Vec<_> = started.into_iter().flat_map(of).collect();
        self.queue(queued, now);
    }

    /// Says from where a sound or a video of the slide plays, in milliseconds from the start of its
    /// file: it starts there, or goes to another place.
    pub fn media_starts(&mut self, shape: u32, time: f64) {
        if let Some(stage) = &mut self.stage {
            // A bookmark at this very place counts.
            stage.heard.insert(shape, (time, time - 1.0));
        }
    }

    /// Says where a sound or a video of the slide is while it plays, in milliseconds from the start of
    /// its file. The effects of the bookmarks that it has come to start.
    pub fn media_is_at(&mut self, shape: u32, time: f64) {
        let Some(stage) = &mut self.stage else { return };
        let heard = stage.heard.entry(shape).or_insert((time, time - 1.0));
        // Players are not exact: one that says a little less than before has not gone back.
        const JITTER: f64 = 250.0;
        if (heard.1 - JITTER..heard.1).contains(&time) {
            return;
        }
        // It starts again when it is over.
        let before = if time < heard.1 { heard.0 - 1.0 } else { heard.1 };
        heard.1 = time;
        let is_due =
            |reaction: &Reaction| reaction.shape == shape && reaction.at.is_some_and(|at| before < at && at <= time);
        if stage.reactions.iter().any(is_due) {
            self.start_effects(&is_due);
        }
    }

    /// How long a sound or a video that is at a time still plays until effects wait for it. `None`
    /// when none do.
    pub fn time_to_bookmark(&self, shape: u32, time: f64) -> Option<f64> {
        let reactions = self.stage.as_ref()?.reactions.iter().filter(|reaction| reaction.shape == shape);
        let times = reactions.filter_map(|reaction| reaction.at).filter(|at| at.is_finite() && *at > time);
        times.map(|at| at - time).min_by(f64::total_cmp)
    }

    /// Does what a link says. The shape is the one that it is on.
    fn follow(&mut self, renderer: &SlideRenderer, link: &Hyperlink, shape: u32) {
        let Some(stage) = &self.stage else { return };
        let sheet = Arc::clone(&stage.sheet.context.sheet);
        if let Some(part) = link.sound().and_then(|sound| sheet.resolve(&sound)) {
            self.events.push(ShowEvent::PlaySound { part, is_looped: false });
        }
        match LinkAction::of(link, &sheet, &self.presentation) {
            LinkAction::Next => self.go_on(renderer),
            LinkAction::Previous => {
                if let Some(before) = self.position.checked_sub(1) {
                    self.show(renderer, before, Entry::Backward);
                }
            }
            LinkAction::First => self.show(renderer, 0, Entry::Forward),
            LinkAction::Last => self.show(renderer, self.order.len().saturating_sub(1), Entry::Forward),
            LinkAction::LastViewed => self.go_to_last_viewed(renderer),
            LinkAction::End => self.end(),
            LinkAction::Slide(slide) => self.go_to(renderer, slide),
            LinkAction::CustomShow { id, returns } => self.go_to_custom_show(renderer, id, returns),
            LinkAction::Open(target) => self.events.push(ShowEvent::Open(target)),
            LinkAction::Program(name) => self.events.push(ShowEvent::Program(name)),
            LinkAction::Macro(name) => self.events.push(ShowEvent::Macro { name, shape: Some(shape) }),
            LinkAction::Media | LinkAction::None => {}
        }
    }

    /// How the sound or the video of a shape of the slide plays.
    pub fn media(&self, shape: u32) -> Option<&MediaNode> {
        self.stage.as_ref()?.timing.media.iter().find(|media| media.shape == shape)
    }

    /// Says which sounds and videos of the slide play now: some are not seen while they do not.
    pub fn set_playing(&mut self, shapes: Vec<u32>) {
        if let Some(stage) = &mut self.stage {
            stage.playing = shapes;
        }
    }

    /// The size of the slides.
    pub fn size(&self) -> Size {
        let (width, height) = self.presentation.slide_size();
        Size::new(ferroui_openxml::units::emu_to_pixels(width), ferroui_openxml::units::emu_to_pixels(height))
    }

    /// The shapes of the slide that an animation changes at some time, by their identifiers. What
    /// draws the slide can keep them apart from the others.
    pub fn animated_shapes(&self) -> FxHashSet<u32> {
        let Some(stage) = &self.stage else { return FxHashSet::default() };
        let hidden = hidden_media(&stage.timing).map(|media| media.shape);
        let tracks = std::iter::once(&stage.main).chain(stage.reactions.iter().map(|reaction| &reaction.track));
        let effects = tracks.flat_map(|track| &track.timeline.steps).flat_map(|step| &step.effects);
        effects.filter_map(|scheduled| scheduled.effect.target.shape()).chain(hidden).collect()
    }

    /// What is seen when the effects of the next click are over, or the next slide as it starts:
    /// what a speaker sees beside the slide. `None` at the end of the show.
    pub fn look_after_next(&self, renderer: &SlideRenderer) -> Option<(Rc<LaidSheet>, States)> {
        let stage = self.stage.as_ref()?;
        let base = |sheet: &Rc<LaidSheet>, timeline: &Timeline, steps: usize| {
            let elapsed = vec![f64::INFINITY; steps];
            timeline.at(Moment { elapsed: &elapsed }, &|target: &Target| renderer.base(sheet, target))
        };
        let started = stage.main.started.len();
        if started < stage.main.timeline.steps.len() {
            let mut states = base(&stage.sheet, &stage.main.timeline, started + 1);
            hide_media(&stage.timing, &stage.playing, &mut states);
            return Some((Rc::clone(&stage.sheet), states));
        }
        let index = self.next_slide()?;
        let (slide, sheet) = (self.presentation.slide(index), self.lay_out(renderer, index));
        let timing = self.timing_of(&slide);
        let track = Track::new(Timeline::new(&timing.effects, Some(&*slide)));
        let mut states = base(&sheet, &track.timeline, track.automatic());
        hide_media(&timing, &[], &mut states);
        Some((sheet, states))
    }

    /// What is seen now, from 0, 0 to the size of the slides.
    pub fn scene(&mut self, renderer: &SlideRenderer) -> Scene {
        match self.look(renderer) {
            ShowLook::Nothing => Scene::new(),
            ShowLook::Slide(sheet, states) => Scene::clone(&renderer.animated_frame(&sheet, &states).whole),
            ShowLook::Passing(scene) => Scene::clone(&scene),
        }
    }

    /// What is seen now, for an application that draws the shapes of the slide by themselves. In the
    /// middle of a transition it is the same scene until the time goes on.
    pub fn look(&mut self, renderer: &SlideRenderer) -> ShowLook {
        let size = self.size();
        let now = self.now;
        if self.curtain != Curtain::None {
            return ShowLook::Nothing;
        }
        let Some(stage) = &self.stage else { return ShowLook::Nothing };
        let Some(passing) = &mut self.passing else {
            return ShowLook::Slide(Rc::clone(&stage.sheet), stage.states(renderer, now));
        };
        let progress = ((now - passing.start) / passing.duration).clamp(0.0, 1.0);
        if let Some((_, scene)) = passing.drawn.as_ref().filter(|(drawn, _)| *drawn == progress) {
            return ShowLook::Passing(Rc::clone(scene));
        }
        let mut show = |scene: Scene| {
            let scene = Rc::new(scene);
            passing.drawn = Some((progress, Rc::clone(&scene)));
            ShowLook::Passing(scene)
        };
        if let (None, TransitionKind::Morph(_), Some(before)) = (passing.zoom, passing.kind, &passing.before) {
            return show(renderer.morph(&before.sheet, &stage.sheet, progress));
        }
        let scale = self.scale;
        let prepare = |frame: Frame| match passing.kind {
            // The background of the slide can come after what is on it.
            _ if let Some(Passage::In(way) | Passage::Out(way)) = passing.zoom => {
                let flat = |scene: &Rc<Scene>, is_used: bool| match is_used {
                    true => renderer.flatten(scene, size, scale),
                    false => Rc::clone(scene),
                };
                let is_split = !way.shows_background;
                Frame {
                    background: flat(&frame.background, is_split),
                    content: flat(&frame.content, is_split),
                    whole: flat(&frame.whole, true),
                }
            }
            kind if kind.is_of_pictures() => renderer.flatten_frame(&frame, kind, size, scale),
            _ => frame,
        };
        let is_first = passing.frame.is_none();
        let after = passing.frame.get_or_insert_with(|| {
            let states = stage.states(renderer, now);
            prepare(renderer.animated_frame(&stage.sheet, &states))
        });
        // Before the first slide there is nothing but black.
        let before =
            passing.before.get_or_insert_with(|| Before { sheet: Rc::clone(&stage.sheet), frame: Frame::default() });
        if is_first && !before.frame.whole.is_empty() {
            before.frame = prepare(std::mem::take(&mut before.frame));
        }
        let render = &**renderer.render_interface();
        let scene = match passing.zoom {
            Some(Passage::In(way)) => way.draw(render, size, (&before.frame, after), progress),
            Some(Passage::Out(way)) => way.draw(render, size, (after, &before.frame), 1.0 - progress),
            None => passing.kind.draw(render, size, &before.frame, after, progress),
        };
        show(scene)
    }
}

/// What is under a click.
enum Clicked {
    /// A link and the shape that it is on.
    Link(Hyperlink, u32),
    /// A zoom, and where its picture is.
    Zoom(Arc<Zoom>, Rect),
    Effects(u32),
    Media(u32),
}

/// Where a shape is on its slide.
fn picture_of(laid: &LaidShape) -> Rect {
    Rect::from_size(laid.size()).transform_to_aabb(laid.to_sheet())
}

/// The commands for sounds and videos in a step and the sounds of its effects, and when they come.
fn commands(stage: &Stage, track: &Track, step: usize) -> Vec<(f64, ShowEvent)> {
    let effects = track.timeline.steps.get(step).into_iter().flat_map(|step| &step.effects);
    let of_behavior = |start: f64, behavior: &Behavior| {
        let BehaviorKind::Command { command } = &behavior.kind else { return None };
        let request = match command.trim() {
            "stop" => MediaRequest::Stop,
            "togglePause" | "pause" | "resume" => MediaRequest::Toggle,
            command => {
                let from = command.strip_prefix("playFrom(")?.trim_end_matches(')').trim().parse::<f64>().ok()?;
                MediaRequest::Play(from * 1_000.0)
            }
        };
        Some((start + behavior.delay, ShowEvent::Media { shape: behavior.target.shape()?, command: request }))
    };
    let mut events = Vec::new();
    let mut last = None;
    for scheduled in effects {
        let effect = &scheduled.effect;
        // An effect that comes word by word is there once for each of them, but is heard once.
        let sound = effect.sound.as_ref().filter(|_| last.replace(scheduled.index) != Some(scheduled.index));
        events.extend(sound.and_then(|sound| {
            let event = match sound {
                TransitionSound::Stop => ShowEvent::StopSound,
                TransitionSound::Play { relationship, is_looped, .. } => {
                    let part = stage.sheet.context.sheet.resolve(relationship)?;
                    ShowEvent::PlaySound { part, is_looped: *is_looped }
                }
            };
            Some((scheduled.start, event))
        }));
        events.extend(effect.behaviors.iter().filter_map(|behavior| of_behavior(scheduled.start, behavior)));
    }
    events
}

/// The states of a slide at a moment of its animations, for a preview in an editor. `steps` is how
/// many steps are started, and `time` how long the last one of them runs.
pub fn preview(renderer: &SlideRenderer, sheet: &LaidSheet, timeline: &Timeline, steps: usize, time: f64) -> States {
    let mut elapsed = vec![f64::INFINITY; steps.min(timeline.steps.len())];
    if let Some(last) = elapsed.last_mut() {
        *last = time;
    }
    let base = |target: &Target| renderer.base(sheet, target);
    let states: FxHashMap<Target, State> = timeline.at(Moment { elapsed: &elapsed }, &base);
    states
}
