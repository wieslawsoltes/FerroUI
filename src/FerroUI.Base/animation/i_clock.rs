use crate::animation::{PlayState, SignedDuration};
use crate::reactive::IObservable;

/// A source of animation time: an observable that produces the time elapsed
/// since the clock started, once per frame.
///
/// Every timing decision in the animation system is derived from the values
/// a clock produces; nothing reads a system timer.
pub trait IClock: IObservable<SignedDuration> + 'static {
    /// The playback state of the clock.
    fn play_state(&self) -> PlayState;

    /// Sets the playback state of the clock.
    fn set_play_state(&self, value: PlayState);

    /// Whether new animations can run on this clock. A permanently frozen
    /// clock can decline them before they install any animated values.
    fn runs_animations(&self) -> bool {
        true
    }

    /// One subscriber of the clock is paused. It keeps its place and gets each tick there is, but a clock that asks for
    /// frames as long as it has subscribers asks for none on its behalf, until
    /// [`subscriber_goes_on`](Self::subscriber_goes_on). A clock that ticks by itself does nothing.
    #[doc(hidden)]
    fn subscriber_rests(&self) {}

    /// One subscriber that rested goes on, or left. The time of the last tick the clock would have had by now if it had been
    /// asked for frames meanwhile, for the subscriber to leave out what passed; `None` where the ticks went on.
    #[doc(hidden)]
    fn subscriber_goes_on(&self) -> Option<SignedDuration> {
        None
    }
}

impl PartialEq for dyn IClock {
    /// Clocks are compared by identity.
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self as *const dyn IClock, other as *const dyn IClock)
    }
}

impl std::fmt::Debug for dyn IClock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "IClock({:?})", self.play_state())
    }
}
