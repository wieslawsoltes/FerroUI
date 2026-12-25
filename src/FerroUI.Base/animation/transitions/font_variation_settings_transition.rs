use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;
use crate::media::FontVariationSettings;

ferro_transition_class!(
    /// Transition class that handles `FontVariations` properties (upstream dfee7f224b): per-axis
    /// linear interpolation when both values set the same axes, discrete at the midpoint
    /// otherwise ([`FontVariationSettings::interpolate`]).
    FontVariationSettingsTransition: Option<FontVariationSettings>
);

transition_by_steps!(FontVariationSettingsTransition: Option<FontVariationSettings>, |_, from, to| {
    TransitionSteps::by(from, to, |progress, from, to| FontVariationSettings::interpolate(from.as_ref(), to.as_ref(), progress))
});
