use crate::animation::animators::ISolidColorBrushAnimator;
use crate::animation::{TransitionBase, TransitionSteps};
use crate::ferro_transition_class;
use crate::media::immutable::ImmutableSolidColorBrush;
use crate::media::{Color, IBrush};
use std::rc::Rc;

ferro_transition_class!(
    /// Transition class of brush properties with the rules of WinUI's `BrushTransition`
    /// (`Microsoft.UI.Xaml.BrushTransition`, the `BackgroundTransition` of `Border`, `Panel`,
    /// `ContentPresenter` and `Grid`; `WUCBrushManager::SetUpBrushTransitionIfAllowedHelper` of
    /// microsoft-ui-xaml): a change to a solid colour brush from no brush (transparent) or from
    /// another solid colour brush is interpolated; any other change (to or from an acrylic,
    /// gradient or image brush, or to no brush) is applied at once, when the delay of the
    /// transition has passed.
    ///
    /// [`BrushTransition`](crate::animation::BrushTransition) also interpolates gradient brushes
    /// and switches a brush it cannot interpolate half-way through its duration, which shows the
    /// old brush (a transparent background, say) for half of the duration.
    SolidColorBrushTransition: Option<Rc<dyn IBrush>>
);

type Brush = Option<Rc<dyn IBrush>>;

transition_by_steps!(SolidColorBrushTransition: Brush, |delay, from, to| {
    let old_is_none_or_solid = from.as_ref().is_none_or(|brush| brush.as_solid_color_brush().is_some());
    let new_is_solid = to.as_ref().is_some_and(|brush| brush.as_solid_color_brush().is_some());
    if !old_is_none_or_solid || !new_is_solid {
        return TransitionSteps::after(delay, from, to);
    }
    // No brush fades in from transparent: the transparent colour of the new brush.
    let from = from.or_else(|| {
        let brush = to.as_ref()?;
        let color = brush.as_solid_color_brush()?.color();
        let transparent: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::with_opacity(Color { a: 0, ..color }, brush.opacity()));
        Some(transparent)
    });
    TransitionSteps::by(from, to, ISolidColorBrushAnimator::interpolate_core)
});
