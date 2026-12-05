//! WinUI's `AnimatedVisualPlayer` (`controls/dev/AnimatedVisualPlayer/AnimatedVisualPlayer.cpp` of
//! microsoft-ui-xaml, commit `7e4b0c2096be402f51cc8f7d203ebf67cff183d0`; MIT, Copyright (c)
//! Microsoft Corporation, see NOTICE.md): plays an animated visual source, scaled by its
//! `Stretch`; shows its `FallbackContent` when it has no visual to play.

use crate::animated_visual::{IAnimatedVisual, PROGRESS_PROPERTY};
use crate::codegen::properties;
use crate::source::{IAnimatedVisualSource, LottieVisualSource};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{Layoutable, LayoutableImpl, LayoutableImplExt};
use ferroui_base::media::{DrawingContext, MediaExtensions, Stretch, StretchDirection};
use ferroui_base::rendering::composition::{
    CompositionPropertySet, ElementComposition, ICompositionObjectAnimations,
};
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, ferro_property, instantiate,
    FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Rect, Ref,
    Size, StyledElementImpl, StyledProperty, Vector, Vector3D, VisualImpl, VisualImplExt,
    VisualTreeAttachmentEventArgs,
};
use ferroui_controls::templates::IDataTemplate;
use ferroui_controls::{ControlImpl, Decorator};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

/// A play shorter than this jumps to its end (WinUI: "don't bother trying to animate").
const MIN_PLAY: Duration = Duration::from_millis(20);

/// The state of a `PlayAsync` call, completed when its play ends, is stopped or is replaced.
#[derive(Default)]
struct Completion {
    done: Cell<bool>,
    waker: RefCell<Option<Waker>>,
}

impl Completion {
    fn complete(&self) {
        self.done.set(true);
        if let Some(waker) = self.waker.borrow_mut().take() {
            waker.wake();
        }
    }
}

/// The future of [`AnimatedVisualPlayer::play_async`] (WinUI's `IAsyncAction`): ready when the
/// play reaches its end, or when it is stopped or replaced by another play. A looped play ends
/// only when it is stopped or replaced. Pausing does not complete it.
pub struct PlayFuture(Rc<Completion>);

impl PlayFuture {
    /// Whether the play has ended.
    pub fn is_completed(&self) -> bool {
        self.0.done.get()
    }
}

impl Future for PlayFuture {
    type Output = ();
    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        if self.0.done.get() {
            Poll::Ready(())
        } else {
            *self.0.waker.borrow_mut() = Some(context.waker().clone());
            Poll::Pending
        }
    }
}

/// The play in progress, or the progress the player holds, with WinUI's rules: a play goes from
/// `from` to `to`, through the end and the start of the visual when `to` is before `from`; a
/// negative playback rate plays it from its end back to its start.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Clock {
    playing: bool,
    paused: bool,
    from: f64,
    to: f64,
    looped: bool,
    /// The time of the dispatcher, in milliseconds, at which the play was at `start_offset`.
    started_ms: f64,
    /// How far into the play (0 to its length, in progress units) it was at `started_ms`.
    start_offset: f64,
    /// The progress shown while no play runs.
    progress: f64,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            playing: false,
            paused: false,
            from: 0.0,
            to: 1.0,
            looped: false,
            started_ms: 0.0,
            start_offset: 0.0,
            progress: 0.0,
        }
    }
}

impl Clock {
    /// The length of the play in progress units: `to - from`, or through the end when `to` is
    /// before `from`.
    fn length(&self) -> f64 {
        if self.from <= self.to {
            self.to - self.from
        } else {
            (1.0 - self.from) + self.to
        }
    }

    /// The progress at `offset` into the play.
    fn progress_of(&self, offset: f64) -> f64 {
        let p = self.from + offset;
        if p > 1.0 {
            p - 1.0
        } else {
            p
        }
    }

    /// The offset into the play at `now_ms`, for a visual of `duration` played at `rate`, and
    /// whether a play that does not loop has reached its end.
    fn offset_at(&self, now_ms: f64, duration: Duration, rate: f64) -> (f64, bool) {
        let length = self.length();
        if !self.playing || self.paused {
            return (self.start_offset, false);
        }
        let duration_ms = duration.as_secs_f64() * 1000.0;
        if duration_ms <= 0.0 || !rate.is_finite() || length <= 0.0 {
            let end = if rate < 0.0 { 0.0 } else { length };
            return (end, !self.looped);
        }
        let elapsed = (now_ms - self.started_ms).max(0.0);
        let raw = self.start_offset + rate * elapsed / duration_ms;
        if self.looped {
            return (raw.rem_euclid(length), false);
        }
        if rate >= 0.0 && raw >= length {
            (length, true)
        } else if rate < 0.0 && raw <= 0.0 {
            (0.0, true)
        } else {
            (raw.clamp(0.0, length), false)
        }
    }

    /// The progress shown at `now_ms`, and whether the play has reached its end.
    fn progress_at(&self, now_ms: f64, duration: Duration, rate: f64) -> (f64, bool) {
        if !self.playing {
            return (self.progress, false);
        }
        let (offset, finished) = self.offset_at(now_ms, duration, rate);
        (self.progress_of(offset), finished)
    }

    /// The key frames of the rest of the play from `offset`, as (time 0 to 1, progress), and
    /// the progress length they cover: from `offset` to the end (or the start, playing
    /// backwards), and for a looped play on to `offset` again. A jump (the end of the visual to
    /// its start, or the end of a loop to its start) is two key frames at the same time.
    fn key_frames(&self, offset: f64, rate: f64) -> (Vec<(f32, f64)>, f64) {
        let length = self.length();
        // Pieces of offsets, each played in the direction of the rate.
        let mut pieces: Vec<(f64, f64)> = Vec::new();
        if rate >= 0.0 {
            pieces.push((offset, length));
            if self.looped && offset > 0.0 {
                pieces.push((0.0, offset));
            }
        } else {
            pieces.push((offset, 0.0));
            if self.looped && offset < length {
                pieces.push((length, offset));
            }
        }
        // Split the pieces where the progress passes the end of the visual (to > from plays
        // never do; to < from plays do at the offset 1 - from).
        let wrap = 1.0 - self.from;
        let mut split: Vec<(f64, f64)> = Vec::new();
        for (a, b) in pieces {
            let (low, high) = (a.min(b), a.max(b));
            if self.from > self.to && wrap > low && wrap < high {
                split.push((a, wrap));
                split.push((wrap, b));
            } else {
                split.push((a, b));
            }
        }
        let total: f64 = split.iter().map(|(a, b)| (b - a).abs()).sum();
        let mut frames = Vec::new();
        let mut at = 0.0;
        for (a, b) in split {
            let start = if total > 0.0 { (at / total) as f32 } else { 0.0 };
            at += (b - a).abs();
            let end = if total > 0.0 { (at / total) as f32 } else { 1.0 };
            // The progress at the ends of a piece: at the wrap offset the progress is 1 on one
            // side and 0 on the other.
            let edge = |o: f64, leaving: bool| {
                if self.from > self.to && (o - wrap).abs() < 1e-12 {
                    // Playing forwards a piece ends at 1 there and the next starts at 0;
                    // backwards the other way round.
                    if (rate >= 0.0) == leaving {
                        1.0
                    } else {
                        0.0
                    }
                } else {
                    self.progress_of(o)
                }
            };
            let first = edge(a, false);
            let last = edge(b, true);
            match frames.last() {
                Some(&(t, p)) if t == start && p == first => {}
                Some(&(t, _)) if t == start => frames.push((next_after(start), first)),
                _ => frames.push((start, first)),
            }
            frames.push((end, last));
        }
        (frames, total)
    }
}

/// The next `f32` after `t` toward 1 (WinUI's `nextafterf(t, 1)`).
fn next_after(t: f32) -> f32 {
    if t >= 1.0 {
        1.0
    } else {
        f32::from_bits(t.to_bits() + 1)
    }
}

/// The composition visual the player shows, with the property set whose `Progress` drives it.
struct Hosted {
    visual: Box<dyn IAnimatedVisual>,
    progress: Rc<CompositionPropertySet>,
}

/// Plays an animated visual (WinUI's `AnimatedVisualPlayer`).
///
/// A source that builds a composition tree (the ported visuals of WinUI, a Lottie document) is
/// shown as that tree: the player animates its `Progress` on the compositor, so a play costs no
/// work on the UI thread per frame, and the GPU path of the backend draws it. A source without
/// one draws its frames through the drawing context while it plays. Without a source that has a
/// visual (none, or a `LottieVisualSource` that failed to load), the player shows its
/// `FallbackContent`.
#[repr(C)]
pub struct AnimatedVisualPlayer {
    base: Decorator,
    clock: Cell<Clock>,
    timer: RefCell<Option<Rc<DispatcherTimer>>>,
    attached: Cell<bool>,
    completions: RefCell<Vec<Rc<Completion>>>,
    /// The source whose `AnimatedVisualInvalidated` the player handles, with the token.
    subscription: RefCell<Option<(Rc<dyn IAnimatedVisualSource>, u64)>>,
    hosted: RefCell<Option<Hosted>>,
}

ferro_class!(AnimatedVisualPlayer: Decorator);
ferroui_base::ferro_class_info!(AnimatedVisualPlayer {
    new: AnimatedVisualPlayer::new
});
ferro_impl_classes!(AnimatedVisualPlayer: StyledElementImpl, InteractiveImpl, InputElementImpl, ControlImpl);

ferro_properties! { impl AnimatedVisualPlayer {
    ferro_property!(
        /// Defines the `Source` property: the visual to play.
        pub fn source_property() -> StyledProperty<Option<Rc<dyn IAnimatedVisualSource>>> {
            FerroProperty::register::<AnimatedVisualPlayer, _>("Source", None)
        }
    );
    ferro_property!(
        /// Defines the `PlaybackRate` property: the speed of the play (1 by default; a negative
        /// rate plays backwards). A change takes effect in the play in progress.
        pub fn playback_rate_property() -> StyledProperty<f64> {
            FerroProperty::register::<AnimatedVisualPlayer, _>("PlaybackRate", 1.0)
        }
    );
    ferro_property!(
        /// Defines the `AutoPlay` property: whether a source plays in a loop when it is set.
        pub fn auto_play_property() -> StyledProperty<bool> {
            FerroProperty::register::<AnimatedVisualPlayer, _>("AutoPlay", true)
        }
    );
    ferro_property!(
        /// Defines the `Stretch` property: how the visual fills the player (`Uniform`).
        pub fn stretch_property() -> StyledProperty<Stretch> {
            FerroProperty::register::<AnimatedVisualPlayer, _>("Stretch", Stretch::Uniform)
        }
    );
    ferro_property!(
        /// Defines the `FallbackContent` property: what the player shows without a visual.
        pub fn fallback_content_property() -> StyledProperty<Option<Rc<dyn IDataTemplate>>> {
            FerroProperty::register::<AnimatedVisualPlayer, _>("FallbackContent", None)
        }
    );
} }

impl FerroObjectImpl for AnimatedVisualPlayer {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        if change.property() == Self::source_property().as_property() {
            this.source_changed();
        } else if change.property() == Self::fallback_content_property().as_property() {
            this.update_fallback();
        } else if change.property() == Self::stretch_property().as_property() {
            this.invalidate_measure();
            this.invalidate_visual();
        } else if change.property() == Self::playback_rate_property().as_property() {
            // The play goes on from where it is at the new rate.
            let now = Self::now();
            let mut clock = this.clock.get();
            if clock.playing && !clock.paused {
                let (offset, _) = clock.offset_at(
                    now,
                    this.duration(),
                    change.get_old_value::<f64>().unwrap_or(1.0),
                );
                clock.start_offset = offset;
                clock.started_ms = now;
                this.clock.set(clock);
                this.clock_changed();
            }
        }
    }
}

impl VisualImpl for AnimatedVisualPlayer {
    fn render(this: &Self, context: &mut DrawingContext) {
        Self::parent_render(this, context);
        if this.hosted.borrow().is_some() {
            return;
        }
        let Some(source) = this.source().filter(|s| has_visual(&**s)) else {
            return;
        };
        let bounds = Rect::from_size(this.bounds().size());
        let Some(destination) = placement(this.stretch(), bounds.size(), source.size()) else {
            return;
        };
        let clip = context.push_clip(bounds);
        source.draw_frame(context, this.progress(), destination);
        context.pop(clip);
    }

    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        this.attached.set(true);
        this.ensure_hosted();
        if this.clock.get().playing && !this.clock.get().paused {
            this.clock_changed();
        } else if this.auto_play() && !this.clock.get().playing {
            this.auto_start();
        }
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree(this, e);
        this.attached.set(false);
        this.stop_timer();
        this.drop_hosted();
    }
}

impl LayoutableImpl for AnimatedVisualPlayer {
    fn measure_override(this: &Self, available_size: Size) -> Size {
        let child = Self::parent_measure_override(this, available_size);
        match this.source().filter(|s| has_visual(&**s)) {
            Some(source) => {
                let size = MediaExtensions::calculate_size(
                    this.stretch(),
                    available_size,
                    source.size(),
                    StretchDirection::Both,
                );
                Size::new(size.width.max(child.width), size.height.max(child.height))
            }
            None => child,
        }
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let size = Self::parent_arrange_override(this, final_size);
        this.ensure_hosted();
        if let Some(hosted) = &*this.hosted.borrow() {
            let root = hosted.visual.root_visual();
            match placement(this.stretch(), final_size, hosted.visual.size()) {
                Some(destination) => {
                    let natural = hosted.visual.size();
                    root.set_visible(true);
                    root.set_offset(Vector3D::new(destination.x, destination.y, 0.0));
                    root.set_scale(Vector3D::new(
                        destination.width / natural.width,
                        destination.height / natural.height,
                        1.0,
                    ));
                    root.set_size(Vector::new(natural.width, natural.height));
                }
                None => root.set_visible(false),
            }
        }
        size
    }
}

/// The rectangle a visual of `natural` size takes in `bounds` with `stretch`, centred.
fn placement(stretch: Stretch, bounds: Size, natural: Size) -> Option<Rect> {
    if bounds.width <= 0.0 || bounds.height <= 0.0 || natural.width <= 0.0 || natural.height <= 0.0 {
        return None;
    }
    let scale = MediaExtensions::calculate_scaling(stretch, bounds, natural, StretchDirection::Both);
    Some(Rect::from_size(bounds).center_rect(Rect::from_size(Size::new(
        natural.width * scale.x,
        natural.height * scale.y,
    ))))
}

/// Whether a source has a visual to show (a Lottie source that failed to load has none).
fn has_visual(source: &dyn IAnimatedVisualSource) -> bool {
    match source.as_any().downcast_ref::<LottieVisualSource>() {
        Some(lottie) => lottie.is_loaded(),
        None => source.size().width > 0.0 && source.size().height > 0.0,
    }
}

impl AnimatedVisualPlayer {
    fn static_constructor() {
        Layoutable::affects_measure::<AnimatedVisualPlayer>(&[
            Self::source_property().as_property(),
            Self::stretch_property().as_property(),
        ]);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct() -> Self {
        Self {
            base: Decorator::construct(),
            clock: Cell::new(Clock::default()),
            timer: RefCell::new(None),
            attached: Cell::new(false),
            completions: RefCell::new(Vec::new()),
            subscription: RefCell::new(None),
            hosted: RefCell::new(None),
        }
    }

    /// Creates a player without a source.
    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    fn now() -> f64 {
        Dispatcher::ui_thread().now() as f64
    }

    /// The visual played.
    pub fn source(&self) -> Option<Rc<dyn IAnimatedVisualSource>> {
        self.get_value(Self::source_property())
    }
    pub fn set_source(&self, value: Option<Rc<dyn IAnimatedVisualSource>>) {
        self.set_value(Self::source_property(), value);
    }
    /// The speed of the play: 1 plays the visual in its duration, 2 twice as fast, -1 backwards.
    pub fn playback_rate(&self) -> f64 {
        self.get_value(Self::playback_rate_property())
    }
    pub fn set_playback_rate(&self, value: f64) {
        self.set_value(Self::playback_rate_property(), value);
    }
    /// Whether a source plays from its start, looped, when it is set and the player is shown.
    pub fn auto_play(&self) -> bool {
        self.get_value(Self::auto_play_property())
    }
    pub fn set_auto_play(&self, value: bool) {
        self.set_value(Self::auto_play_property(), value);
    }
    /// How the visual fills the player.
    pub fn stretch(&self) -> Stretch {
        self.get_value(Self::stretch_property())
    }
    pub fn set_stretch(&self, value: Stretch) {
        self.set_value(Self::stretch_property(), value);
    }
    /// What the player shows when it has no visual to play.
    pub fn fallback_content(&self) -> Option<Rc<dyn IDataTemplate>> {
        self.get_value(Self::fallback_content_property())
    }
    pub fn set_fallback_content(&self, value: Option<Rc<dyn IDataTemplate>>) {
        self.set_value(Self::fallback_content_property(), value);
    }

    /// The length of the visual at a playback rate of one (`Duration`).
    pub fn duration(&self) -> Duration {
        self.source().map_or(Duration::ZERO, |s| s.duration())
    }

    /// Whether a play is running or paused (`IsPlaying`).
    pub fn is_playing(&self) -> bool {
        self.clock.get().playing
    }

    /// Whether the play is paused.
    pub fn is_paused(&self) -> bool {
        let clock = self.clock.get();
        clock.playing && clock.paused
    }

    /// Whether the visual is shown as a composition tree the compositor animates (a source that
    /// builds one, on a player in a visual tree with a compositor).
    pub fn is_animated_visual_loaded(&self) -> bool {
        self.hosted.borrow().is_some()
    }

    /// The progress shown now, from 0 to 1.
    pub fn progress(&self) -> f64 {
        self.clock
            .get()
            .progress_at(Self::now(), self.duration(), self.playback_rate())
            .0
    }

    /// `PlayAsync`: plays from `from` to `to` (progress values from 0 to 1; `to` before `from`
    /// plays through the end of the visual to `to`), in a loop with `looped`, at the playback
    /// rate (backwards from `to` when it is negative). A play in progress ends, and its future
    /// is ready. The returned future is ready when this play ends.
    pub fn play_async(&self, from: f64, to: f64, looped: bool) -> PlayFuture {
        // The play in progress shows its start and ends.
        let previous = self.clock.get();
        if previous.playing {
            let mut clock = previous;
            clock.playing = false;
            clock.paused = false;
            clock.progress = previous.from;
            self.clock.set(clock);
        }
        self.complete_all();
        let mut from = if from.is_finite() { from.clamp(0.0, 1.0) } else { 0.0 };
        let mut to = if to.is_finite() { to.clamp(0.0, 1.0) } else { 1.0 };
        // [from..0] with from > 0 is [from..1], and [1..to] with to > 0 is [0..to] (WinUI).
        if to == 0.0 && from > 0.0 {
            to = 1.0;
        }
        if to > 0.0 && from == 1.0 {
            from = 0.0;
        }
        let mut clock = Clock {
            playing: true,
            paused: false,
            from,
            to,
            looped,
            started_ms: Self::now(),
            start_offset: 0.0,
            progress: from,
        };
        if self.playback_rate() < 0.0 {
            clock.start_offset = clock.length();
        }
        self.clock.set(clock);
        let completion = Rc::new(Completion::default());
        self.completions.borrow_mut().push(completion.clone());
        self.clock_changed();
        PlayFuture(completion)
    }

    /// Pauses the play where it is; its future stays pending.
    pub fn pause(&self) {
        let mut clock = self.clock.get();
        if !clock.playing || clock.paused {
            return;
        }
        let (offset, _) = clock.offset_at(Self::now(), self.duration(), self.playback_rate());
        clock.start_offset = offset;
        clock.paused = true;
        self.clock.set(clock);
        self.clock_changed();
    }

    /// Resumes a paused play from where it was paused.
    pub fn resume(&self) {
        let mut clock = self.clock.get();
        if !clock.playing || !clock.paused {
            return;
        }
        clock.paused = false;
        clock.started_ms = Self::now();
        self.clock.set(clock);
        self.clock_changed();
    }

    /// Stops the play and shows its start; its future is ready.
    pub fn stop(&self) {
        let clock = self.clock.get();
        if clock.playing {
            self.set_progress(clock.from);
        }
    }

    /// `SetProgress`: shows the frame at `progress`; a play in progress ends, and its future is
    /// ready.
    pub fn set_progress(&self, progress: f64) {
        let progress = if progress.is_finite() { progress.clamp(0.0, 1.0) } else { 0.0 };
        let mut clock = self.clock.get();
        clock.playing = false;
        clock.paused = false;
        clock.progress = progress;
        self.clock.set(clock);
        self.clock_changed();
        self.complete_all();
    }

    /// Brings the composition animation, the timer and the drawing in line with the clock.
    fn clock_changed(&self) {
        let clock = self.clock.get();
        let running = clock.playing && !clock.paused && self.attached.get();
        if !running {
            self.stop_timer();
        }
        if self.hosted.borrow().is_some() {
            self.sync_composition();
            if running && !clock.looped {
                self.arm_end_timer();
            }
        } else {
            if running {
                self.start_frame_timer();
            }
            self.invalidate_visual();
        }
    }

    /// Animates the `Progress` of the hosted visual on the compositor as the clock plays it, or
    /// sets it where the clock holds it.
    fn sync_composition(&self) {
        let hosted = self.hosted.borrow();
        let Some(hosted) = &*hosted else {
            return;
        };
        let clock = self.clock.get();
        let rate = self.playback_rate();
        let now = Self::now();
        let duration = self.duration();
        let running = clock.playing && !clock.paused && self.attached.get();
        let (offset, finished) = clock.offset_at(now, duration, rate);
        let current = if clock.playing { clock.progress_of(offset) } else { clock.progress };
        if !running || finished || rate == 0.0 {
            hosted.progress.insert_scalar(PROGRESS_PROPERTY, current as f32);
            return;
        }
        let (frames, covered) = clock.key_frames(offset, rate);
        let length = Duration::from_secs_f64(duration.as_secs_f64() * covered / rate.abs());
        if length < MIN_PLAY || frames.len() < 2 {
            hosted.progress.insert_scalar(PROGRESS_PROPERTY, current as f32);
            return;
        }
        let compositor = hosted.progress.compositor().clone();
        let animation = compositor.create_scalar_key_frame_animation();
        animation.set_duration(length);
        let linear = crate::codegen::linear_easing();
        for (t, p) in frames {
            animation.insert_key_frame_with_easing(t, p as f32, linear.clone());
        }
        if clock.looped {
            animation.set_iteration_behavior(
                ferroui_base::rendering::composition::animations::AnimationIterationBehavior::Forever,
            );
        }
        hosted.progress.start_animation(PROGRESS_PROPERTY, &*animation);
    }

    /// Ticks once at the end of the play that runs on the compositor, to end it.
    fn arm_end_timer(&self) {
        let clock = self.clock.get();
        let rate = self.playback_rate();
        let (offset, _) = clock.offset_at(Self::now(), self.duration(), rate);
        let remaining = if rate >= 0.0 { clock.length() - offset } else { offset };
        let ms = if rate == 0.0 {
            return;
        } else {
            self.duration().as_secs_f64() * 1000.0 * remaining / rate.abs()
        };
        self.start_timer(Duration::from_millis(ms.ceil().max(1.0) as u64));
    }

    fn start_frame_timer(&self) {
        self.start_timer(Duration::from_millis(16));
    }

    /// Advances the play: ends a play that reached its end, draws the frame of now when the
    /// source draws its frames, and waits again for the end otherwise.
    fn tick(&self) {
        let mut clock = self.clock.get();
        let (progress, finished) =
            clock.progress_at(Self::now(), self.duration(), self.playback_rate());
        if finished {
            clock.playing = false;
            clock.paused = false;
            clock.progress = progress;
            self.clock.set(clock);
            self.stop_timer();
            self.clock_changed();
            self.complete_all();
            return;
        }
        if self.hosted.borrow().is_some() {
            self.arm_end_timer();
        } else {
            self.invalidate_visual();
        }
    }

    fn complete_all(&self) {
        let completions = std::mem::take(&mut *self.completions.borrow_mut());
        for completion in completions {
            completion.complete();
        }
    }

    fn start_timer(&self, interval: Duration) {
        if let Some(timer) = self.timer.borrow().as_ref() {
            timer.stop();
            timer.set_interval(interval);
            timer.start();
            return;
        }
        let weak = self.to_ref().downgrade();
        let timer = DispatcherTimer::with_callback(interval, DispatcherPriority::RENDER, move |_| {
            if let Some(this) = weak.upgrade() {
                this.tick();
            }
        });
        timer.start();
        *self.timer.borrow_mut() = Some(timer);
    }

    fn stop_timer(&self) {
        if let Some(timer) = self.timer.borrow().as_ref() {
            timer.stop();
        }
    }

    /// Builds the composition tree of the source and shows it, when the source builds one and
    /// the player has a compositor.
    fn ensure_hosted(&self) {
        if self.hosted.borrow().is_some() || !self.attached.get() {
            return;
        }
        let Some(source) = self.source() else {
            return;
        };
        let Some(own) = ElementComposition::get_element_visual(self) else {
            return;
        };
        let compositor = own.compositor().clone();
        let Some(visual) = source.try_create_animated_visual(&compositor) else {
            return;
        };
        let progress = compositor.create_property_set();
        progress.insert_scalar(PROGRESS_PROPERTY, self.progress() as f32);
        // The root's Progress follows the player's (WinUI ties them with an expression).
        let root = visual.root_visual();
        let tie = compositor.create_expression_animation_with("root.Progress");
        tie.set_reference_parameter("root", progress.clone());
        properties(&*root).start_animation(PROGRESS_PROPERTY, &*tie);
        ElementComposition::set_element_child_visual(self, Some(root));
        *self.hosted.borrow_mut() = Some(Hosted { visual, progress });
        self.invalidate_arrange();
        self.invalidate_visual();
        self.clock_changed();
    }

    fn drop_hosted(&self) {
        if self.hosted.borrow_mut().take().is_some() {
            ElementComposition::set_element_child_visual(self, None);
        }
    }

    fn auto_start(&self) {
        if self.source().is_some_and(|s| has_visual(&*s)) {
            let _ = self.play_async(0.0, 1.0, true);
        }
    }

    fn source_changed(&self) {
        if let Some((old, token)) = self.subscription.borrow_mut().take() {
            if let Some(dynamic) = old.as_dynamic() {
                dynamic.remove_animated_visual_invalidated(token);
            }
        }
        if let Some(source) = self.source() {
            if let Some(dynamic) = source.as_dynamic() {
                let weak = self.to_ref().downgrade();
                let token = dynamic.animated_visual_invalidated(Rc::new(move || {
                    if let Some(this) = weak.upgrade() {
                        this.drop_hosted();
                        this.ensure_hosted();
                        this.update_fallback();
                        this.invalidate_measure();
                        this.invalidate_visual();
                        if this.auto_play() && !this.is_playing() && this.attached.get() {
                            this.auto_start();
                        }
                    }
                }));
                *self.subscription.borrow_mut() = Some((source.clone(), token));
            }
        }
        self.drop_hosted();
        self.set_progress(0.0);
        self.ensure_hosted();
        self.update_fallback();
        if self.auto_play() && self.attached.get() {
            self.auto_start();
        }
    }

    /// Shows the fallback content when there is no visual to play, and removes it when there is.
    fn update_fallback(&self) {
        let has = self.source().is_some_and(|s| has_visual(&*s));
        let content = if has {
            None
        } else {
            self.fallback_content()
                .and_then(|template| template.build(&None))
        };
        self.set_child(content);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(from: f64, to: f64, looped: bool) -> Clock {
        Clock {
            playing: true,
            paused: false,
            from,
            to,
            looped,
            started_ms: 0.0,
            start_offset: 0.0,
            progress: from,
        }
    }

    #[test]
    fn a_play_advances_with_time_and_rate_and_ends_at_its_end() {
        let second = Duration::from_secs(1);
        let c = clock(0.0, 1.0, false);
        assert_eq!(c.progress_at(250.0, second, 1.0), (0.25, false));
        assert_eq!(c.progress_at(250.0, second, 2.0), (0.5, false));
        assert_eq!(c.progress_at(1500.0, second, 1.0), (1.0, true));
    }

    #[test]
    fn a_looped_play_wraps_within_its_range() {
        let second = Duration::from_secs(1);
        let c = clock(0.2, 0.6, true);
        let (p, finished) = c.progress_at(500.0, second, 1.0);
        assert!(!finished);
        assert!((p - 0.3).abs() < 1e-9, "{p}");
    }

    #[test]
    fn a_play_to_a_progress_before_its_start_goes_through_the_end() {
        let second = Duration::from_secs(1);
        let c = clock(0.8, 0.2, false);
        assert!((c.length() - 0.4).abs() < 1e-12);
        let (p, finished) = c.progress_at(100.0, second, 1.0);
        assert!(!finished);
        assert!((p - 0.9).abs() < 1e-9, "{p}");
        let (p, _) = c.progress_at(300.0, second, 1.0);
        assert!((p - 0.1).abs() < 1e-9, "{p}");
        assert_eq!(c.progress_at(1000.0, second, 1.0).1, true);
    }

    #[test]
    fn a_negative_rate_plays_from_the_end_back_to_the_start() {
        let second = Duration::from_secs(1);
        let mut c = clock(0.0, 1.0, false);
        c.start_offset = c.length();
        assert_eq!(c.progress_at(250.0, second, -1.0), (0.75, false));
        assert_eq!(c.progress_at(2000.0, second, -1.0), (0.0, true));
    }

    #[test]
    fn a_paused_clock_holds_its_offset() {
        let mut c = clock(0.0, 1.0, false);
        c.paused = true;
        c.start_offset = 0.4;
        assert_eq!(c.progress_at(10_000.0, Duration::from_secs(1), 1.0), (0.4, false));
    }

    #[test]
    fn the_key_frames_of_a_play_cover_its_rest_and_jump_at_the_end_of_the_visual() {
        let c = clock(0.0, 1.0, false);
        let (frames, covered) = c.key_frames(0.25, 1.0);
        assert_eq!(frames, vec![(0.0, 0.25), (1.0, 1.0)]);
        assert!((covered - 0.75).abs() < 1e-12);

        // A looped play from the middle runs to the end, jumps to the start and runs on.
        let c = clock(0.0, 1.0, true);
        let (frames, covered) = c.key_frames(0.5, 1.0);
        assert!((covered - 1.0).abs() < 1e-12);
        assert_eq!(frames[0], (0.0, 0.5));
        assert_eq!(frames[1], (0.5, 1.0));
        assert_eq!(frames[2].1, 0.0);
        assert!(frames[2].0 > 0.5);
        assert_eq!(frames[3], (1.0, 0.5));

        // A play through the end of the visual jumps from 1 to 0 where it passes it.
        let c = clock(0.8, 0.2, false);
        let (frames, _) = c.key_frames(0.0, 1.0);
        assert_eq!(frames.first().map(|f| f.1), Some(0.8));
        assert!(frames.iter().any(|f| (f.1 - 1.0).abs() < 1e-9));
        assert!(frames.iter().any(|f| f.1 == 0.0));
        assert!((frames.last().unwrap().1 - 0.2).abs() < 1e-9);
    }

    #[test]
    fn a_future_is_ready_once_completed() {
        let completion = Rc::new(Completion::default());
        let future = PlayFuture(completion.clone());
        assert!(!future.is_completed());
        completion.complete();
        assert!(future.is_completed());
    }
}
