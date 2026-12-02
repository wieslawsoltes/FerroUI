//! WinUI's `AnimatedVisualPlayer`: plays an animated visual source, scaled by its `Stretch`, on
//! the clock of the dispatcher; shows its `FallbackContent` when it has no visual to play.

use crate::source::{IAnimatedVisualSource, LottieVisualSource};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{Layoutable, LayoutableImpl, LayoutableImplExt};
use ferroui_base::media::{DrawingContext, MediaExtensions, Stretch, StretchDirection};
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, ferro_property, instantiate,
    FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Rect, Ref,
    Size, StyledElementImpl, StyledProperty, VisualImpl, VisualImplExt,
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
/// only when it is stopped or replaced.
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

/// The play in progress, or the progress the player holds.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Clock {
    playing: bool,
    paused: bool,
    from: f64,
    to: f64,
    looped: bool,
    /// The time of the dispatcher, in milliseconds, at which `start_progress` was the progress.
    started_ms: f64,
    start_progress: f64,
    /// The progress shown while the player is not running.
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
            start_progress: 0.0,
            progress: 0.0,
        }
    }
}

impl Clock {
    /// The progress at `now_ms` for a visual of `duration` played at `rate`, and whether a play
    /// that does not loop has reached its end.
    fn progress_at(&self, now_ms: f64, duration: Duration, rate: f64) -> (f64, bool) {
        if !self.playing || self.paused {
            return (self.progress, false);
        }
        let duration_ms = duration.as_secs_f64() * 1000.0;
        if duration_ms <= 0.0 || !rate.is_finite() {
            return (self.to, !self.looped);
        }
        let direction = if self.to >= self.from { 1.0 } else { -1.0 };
        let elapsed = (now_ms - self.started_ms).max(0.0);
        let raw = self.start_progress + direction * rate * elapsed / duration_ms;
        let (low, high) = (self.from.min(self.to), self.from.max(self.to));
        if self.looped {
            let span = high - low;
            if span <= 0.0 {
                return (low, false);
            }
            let wrapped = if direction > 0.0 {
                low + (raw - low).rem_euclid(span)
            } else {
                high - (high - raw).rem_euclid(span)
            };
            return (wrapped, false);
        }
        let finished = if direction > 0.0 {
            raw >= self.to
        } else {
            raw <= self.to
        };
        if finished {
            (self.to, true)
        } else {
            (raw.clamp(low, high), false)
        }
    }
}

/// Plays an animated visual (WinUI's `AnimatedVisualPlayer`).
///
/// The visual is drawn through the drawing context on the GPU path of every backend; the player
/// draws a frame on the render priority of the dispatcher while it plays, and nothing while it
/// is paused, stopped or detached. Without a source that has a visual (none, or a
/// `LottieVisualSource` that failed to load), it shows its `FallbackContent`.
#[repr(C)]
pub struct AnimatedVisualPlayer {
    base: Decorator,
    clock: Cell<Clock>,
    timer: RefCell<Option<Rc<DispatcherTimer>>>,
    attached: Cell<bool>,
    completions: RefCell<Vec<Rc<Completion>>>,
    /// The source whose `AnimatedVisualInvalidated` the player handles, with the token.
    subscription: RefCell<Option<(Rc<dyn IAnimatedVisualSource>, u64)>>,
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
        /// Defines the `PlaybackRate` property: the speed of the play (1 by default).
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
                let (progress, _) = clock.progress_at(
                    now,
                    this.duration(),
                    change.get_old_value::<f64>().unwrap_or(1.0),
                );
                clock.start_progress = progress;
                clock.started_ms = now;
                this.clock.set(clock);
            }
        }
    }
}

impl VisualImpl for AnimatedVisualPlayer {
    fn render(this: &Self, context: &mut DrawingContext) {
        Self::parent_render(this, context);
        let Some(source) = this.source().filter(|s| has_visual(&**s)) else {
            return;
        };
        let bounds = Rect::from_size(this.bounds().size());
        let size = source.size();
        if bounds.width <= 0.0 || bounds.height <= 0.0 || size.width <= 0.0 || size.height <= 0.0 {
            return;
        }
        let scale = MediaExtensions::calculate_scaling(
            this.stretch(),
            bounds.size(),
            size,
            StretchDirection::Both,
        );
        let destination = bounds.center_rect(Rect::from_size(Size::new(
            size.width * scale.x,
            size.height * scale.y,
        )));
        let clip = context.push_clip(bounds);
        source.draw_frame(context, this.progress(), destination);
        context.pop(clip);
    }

    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        this.attached.set(true);
        if this.clock.get().playing && !this.clock.get().paused {
            this.start_timer();
        } else if this.auto_play() && !this.clock.get().playing {
            this.auto_start();
        }
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree(this, e);
        this.attached.set(false);
        this.stop_timer();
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
}

/// Whether a source has a visual to draw (a Lottie source that failed to load has none).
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
    /// The speed of the play: 1 plays the visual in its duration, 2 twice as fast.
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

    /// The progress shown now, from 0 to 1.
    pub fn progress(&self) -> f64 {
        self.clock
            .get()
            .progress_at(Self::now(), self.duration(), self.playback_rate())
            .0
    }

    /// `PlayAsync`: plays from `from` to `to` (progress values from 0 to 1; `to` before `from`
    /// plays backwards), in a loop with `looped`. A play in progress ends, and its future is
    /// ready. The returned future is ready when this play ends.
    pub fn play_async(&self, from: f64, to: f64, looped: bool) -> PlayFuture {
        self.complete_all();
        let from = if from.is_finite() {
            from.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let to = if to.is_finite() {
            to.clamp(0.0, 1.0)
        } else {
            1.0
        };
        self.clock.set(Clock {
            playing: true,
            paused: false,
            from,
            to,
            looped,
            started_ms: Self::now(),
            start_progress: from,
            progress: from,
        });
        let completion = Rc::new(Completion::default());
        self.completions.borrow_mut().push(completion.clone());
        if self.attached.get() {
            self.start_timer();
        }
        self.invalidate_visual();
        PlayFuture(completion)
    }

    /// Pauses the play where it is.
    pub fn pause(&self) {
        let mut clock = self.clock.get();
        if !clock.playing || clock.paused {
            return;
        }
        clock.progress = clock
            .progress_at(Self::now(), self.duration(), self.playback_rate())
            .0;
        clock.paused = true;
        self.clock.set(clock);
        self.stop_timer();
    }

    /// Resumes a paused play from where it was paused.
    pub fn resume(&self) {
        let mut clock = self.clock.get();
        if !clock.playing || !clock.paused {
            return;
        }
        clock.paused = false;
        clock.start_progress = clock.progress;
        clock.started_ms = Self::now();
        self.clock.set(clock);
        if self.attached.get() {
            self.start_timer();
        }
    }

    /// Stops the play and shows its start; its future is ready.
    pub fn stop(&self) {
        let mut clock = self.clock.get();
        clock.playing = false;
        clock.paused = false;
        clock.progress = clock.from;
        self.clock.set(clock);
        self.stop_timer();
        self.complete_all();
        self.invalidate_visual();
    }

    /// `SetProgress`: shows the frame at `progress`; a play in progress is paused there.
    pub fn set_progress(&self, progress: f64) {
        let progress = if progress.is_finite() {
            progress.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut clock = self.clock.get();
        if clock.playing {
            clock.paused = true;
        }
        clock.progress = progress;
        clock.start_progress = progress;
        self.clock.set(clock);
        self.stop_timer();
        self.invalidate_visual();
    }

    /// Advances the play: draws the frame of now, and ends a play that reached its end.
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
            self.complete_all();
        }
        self.invalidate_visual();
    }

    fn complete_all(&self) {
        let completions = std::mem::take(&mut *self.completions.borrow_mut());
        for completion in completions {
            completion.complete();
        }
    }

    fn start_timer(&self) {
        if let Some(timer) = self.timer.borrow().as_ref() {
            timer.start();
            return;
        }
        let weak = self.to_ref().downgrade();
        let timer = DispatcherTimer::with_callback(
            Duration::from_millis(16),
            DispatcherPriority::RENDER,
            move |_| {
                if let Some(this) = weak.upgrade() {
                    this.tick();
                }
            },
        );
        timer.start();
        *self.timer.borrow_mut() = Some(timer);
    }

    fn stop_timer(&self) {
        if let Some(timer) = self.timer.borrow().as_ref() {
            timer.stop();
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
        self.stop();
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
            start_progress: from,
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
    fn a_reversed_play_runs_backwards() {
        let second = Duration::from_secs(1);
        let c = clock(1.0, 0.0, false);
        assert_eq!(c.progress_at(250.0, second, 1.0), (0.75, false));
        assert_eq!(c.progress_at(2000.0, second, 1.0), (0.0, true));
    }

    #[test]
    fn a_paused_clock_holds_its_progress() {
        let mut c = clock(0.0, 1.0, false);
        c.paused = true;
        c.progress = 0.4;
        assert_eq!(
            c.progress_at(10_000.0, Duration::from_secs(1), 1.0),
            (0.4, false)
        );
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
