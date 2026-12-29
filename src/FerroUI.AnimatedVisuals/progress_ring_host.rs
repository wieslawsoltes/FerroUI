//! `ProgressRing` on the animated-visual runtime: the host that shows WinUI's
//! `ProgressRingIndeterminate` and `ProgressRingDeterminate` in a ring and plays them as the
//! ring's `AnimatedVisualPlayer` plays them in WinUI (`controls/dev/ProgressRing/ProgressRing.cpp`
//! of microsoft-ui-xaml, commit `7e4b0c2096be402f51cc8f7d203ebf67cff183d0`; MIT, Copyright (c)
//! Microsoft Corporation, see NOTICE.md): the indeterminate visual loops (`PlayAsync(0, 1, true)`),
//! the determinate one plays from the old to the new progress when it grows
//! (`PlayAsync(from, to, false)`) and shows a smaller progress at once (`SetProgress`). The
//! compositor plays them; the ring hides the arc of its template while the host shows it.

use crate::animated_visual::{IAnimatedVisual, PROGRESS_PROPERTY};
use crate::codegen::{linear_easing, properties};
use crate::source::IAnimatedVisualSource;
use crate::visuals::{ProgressRingDeterminate, ProgressRingIndeterminate};
use ferroui_base::media::{Color, IBrush};
use ferroui_base::rendering::composition::animations::AnimationIterationBehavior;
use ferroui_base::rendering::composition::{CompositionPropertySet, ElementComposition, ICompositionObjectAnimations};
use ferroui_base::{Vector, Vector3D};
use ferroui_controls::{IProgressRingVisualHost, ProgressRing};
use std::rc::Rc;

/// The host the crate installs (`register_types`).
pub(crate) struct ProgressRingVisualHost;

/// The host of the process.
pub(crate) static HOST: ProgressRingVisualHost = ProgressRingVisualHost;

/// What the host keeps for a ring.
struct RingVisual {
    indeterminate: bool,
    source: Rc<dyn IAnimatedVisualSource>,
    visual: Box<dyn IAnimatedVisual>,
    progress: Rc<CompositionPropertySet>,
    /// The determinate progress shown (or played to).
    shown: f64,
    /// Whether the indeterminate loop runs.
    looping: bool,
}

fn solid(brush: Option<Rc<dyn IBrush>>) -> Option<Color> {
    let brush = brush?;
    let solid = brush.as_solid_color_brush()?;
    let color = solid.color();
    let opacity = brush.opacity().clamp(0.0, 1.0);
    if opacity < 1.0 {
        let a = ((color.a as f64) * opacity).round().clamp(0.0, 255.0) as u8;
        Some(Color::from_argb(a, color.r, color.g, color.b))
    } else {
        Some(color)
    }
}

impl IProgressRingVisualHost for ProgressRingVisualHost {
    fn update(&self, ring: &ProgressRing) -> bool {
        let Some(own) = ElementComposition::get_element_visual(ring) else {
            return false;
        };
        let compositor = own.compositor().clone();
        let indeterminate = ring.is_indeterminate();
        let mut slot = ring.visual_host_state().borrow_mut();
        let rebuild = match slot.as_ref().and_then(|state| state.downcast_ref::<RingVisual>()) {
            Some(state) => state.indeterminate != indeterminate || !Rc::ptr_eq(state.progress.compositor(), &compositor),
            None => true,
        };
        if rebuild {
            // ProgressRing::SetAnimatedVisualPlayerSource.
            let source: Rc<dyn IAnimatedVisualSource> = if indeterminate {
                ProgressRingIndeterminate::new()
            } else {
                ProgressRingDeterminate::new()
            };
            let Some(visual) = source.try_create_animated_visual(&compositor) else {
                return false;
            };
            let progress = compositor.create_property_set();
            let shown = if indeterminate { 0.0 } else { ring.normalized_value() };
            progress.insert_scalar(PROGRESS_PROPERTY, shown as f32);
            let root = visual.root_visual();
            let tie = compositor.create_expression_animation_with("root.Progress");
            tie.set_reference_parameter("root", progress.clone());
            properties(&*root).start_animation(PROGRESS_PROPERTY, &*tie);
            ElementComposition::set_element_child_visual(ring, Some(root));
            *slot = Some(Box::new(RingVisual { indeterminate, source, visual, progress, shown, looping: false }));
        }
        let Some(state) = slot.as_mut().and_then(|state| state.downcast_mut::<RingVisual>()) else {
            return false;
        };

        // SetLottieForegroundColor and SetLottieBackgroundColor: the brushes of the ring when they
        // are solid, transparent when Background is absent, and the visual's colours otherwise.
        if let Some(markers) = state.source.as_markers() {
            if let Some(color) = solid(ring.foreground()) {
                markers.set_color_property("Foreground", color);
            }
            match ring.background() {
                Some(brush) => {
                    if let Some(color) = solid(Some(brush)) {
                        markers.set_color_property("Background", color);
                    }
                }
                None => {
                    markers.set_color_property("Background", Color::from_argb(0, 0, 0, 0));
                }
            }
        }

        // The template's player stretches the visual over the ring (`Stretch="Fill"`).
        let root = state.visual.root_visual();
        let natural = state.visual.size();
        let bounds = ring.bounds();
        if natural.width > 0.0 && natural.height > 0.0 {
            root.set_offset(Vector3D::new(0.0, 0.0, 0.0));
            root.set_size(Vector::new(natural.width, natural.height));
            root.set_scale(Vector3D::new(bounds.width / natural.width, bounds.height / natural.height, 1.0));
        }
        // The Inactive state (or a hidden ring) hides the ring and stops its loop.
        let active = ring.is_active() && ring.is_effectively_visible();
        root.set_visible(active);

        // ProgressRing::UpdateLottieProgress.
        let duration = state.visual.duration();
        if indeterminate {
            if active && !state.looping {
                let animation = compositor.create_scalar_key_frame_animation();
                animation.set_duration(duration);
                animation.insert_key_frame(0.0, 0.0);
                animation.insert_key_frame_with_easing(1.0, 1.0, linear_easing());
                animation.set_iteration_behavior(AnimationIterationBehavior::Forever);
                state.progress.start_animation(PROGRESS_PROPERTY, &*animation);
                state.looping = true;
            } else if !active && state.looping {
                state.progress.stop_animation(PROGRESS_PROPERTY);
                state.progress.insert_scalar(PROGRESS_PROPERTY, 0.0);
                state.looping = false;
            }
        } else {
            let target = ring.normalized_value();
            if (target - state.shown).abs() > f64::EPSILON {
                let length = duration.mul_f64((target - state.shown).abs());
                if target > state.shown && active && length.as_millis() >= 20 {
                    let animation = compositor.create_scalar_key_frame_animation();
                    animation.set_duration(length);
                    animation.insert_key_frame(0.0, state.shown as f32);
                    animation.insert_key_frame_with_easing(1.0, target as f32, linear_easing());
                    state.progress.start_animation(PROGRESS_PROPERTY, &*animation);
                } else {
                    state.progress.stop_animation(PROGRESS_PROPERTY);
                    state.progress.insert_scalar(PROGRESS_PROPERTY, target as f32);
                }
                state.shown = target;
            }
        }
        true
    }

    fn detach(&self, ring: &ProgressRing) {
        let had = ring.visual_host_state().borrow_mut().take().is_some();
        if had {
            ElementComposition::set_element_child_visual(ring, None);
        }
    }
}
