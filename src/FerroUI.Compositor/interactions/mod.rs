//! `Microsoft.UI.Composition.Interactions`: interaction trackers and
//! inertia modifiers.
//!
//! An [`InteractionTracker`] holds a position and a scale. Interaction sources
//! implementing [`ICompositionInteractionSource`] (such as `VisualInteractionSource`
//! in `ferroui-base`) redirect input to it while interacting; inertia (with its
//! decay rates and inertia modifiers) carries it to rest after a release, and
//! requests (`try_update_*`) move it from code. Expression animations reference
//! the tracker to move visuals with it.

mod interaction_tracker;
mod interaction_tracker_inertia_modifier;

pub use interaction_tracker::{
    CompositionInteractionSourceCollection, ICompositionInteractionSource, IInteractionTrackerOwner, InteractionTracker,
    InteractionTrackerAnimation, InteractionTrackerClampingOption, InteractionTrackerCustomAnimationStateEnteredArgs,
    InteractionTrackerIdleStateEnteredArgs, InteractionTrackerInertiaStateEnteredArgs,
    InteractionTrackerInteractingStateEnteredArgs, InteractionTrackerRequestIgnoredArgs, InteractionTrackerState,
    InteractionTrackerValuesChangedArgs, DEFAULT_INERTIA_DECAY_RATE,
};
#[cfg(any(test, feature = "testing"))]
pub use interaction_tracker::natural_resting_value;
pub use interaction_tracker_inertia_modifier::{
    InteractionTrackerInertiaModifier, InteractionTrackerInertiaMotion, InteractionTrackerInertiaRestingValue,
};
