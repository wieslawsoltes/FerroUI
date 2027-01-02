//! The numbers and the switches of the ribbon, which are no commands of the editor.

use ferroui_controls_presentation::EditorStatus;
use ferroui_presentation::edit::Editor;
use ferroui_presentation::model::ShapeLock;

const EMU_PER_INCH: f64 = 914_400.0;

/// A number that is read from what is selected, and set for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Number {
    TransitionDuration,
    AdvanceAfter,
    EffectDuration,
    EffectDelay,
    FadeIn,
    FadeOut,
    ZoomDuration,
    Width,
    Height,
}

impl Number {
    pub fn label(self) -> &'static str {
        match self {
            Self::TransitionDuration | Self::EffectDuration | Self::ZoomDuration => "Duration",
            Self::AdvanceAfter => "Seconds",
            Self::EffectDelay => "Delay",
            Self::FadeIn => "Fade In",
            Self::FadeOut => "Fade Out",
            Self::Width => "Width",
            Self::Height => "Height",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Width => "DistributeHorizontally",
            Self::Height => "DistributeVertically",
            _ => "RehearseTimings",
        }
    }

    pub fn unit(self) -> &'static str {
        if matches!(self, Self::Width | Self::Height) {
            "\""
        } else {
            "s"
        }
    }

    pub fn step(self) -> f64 {
        match self {
            Self::AdvanceAfter => 1.0,
            Self::Width | Self::Height => 0.1,
            _ => 0.25,
        }
    }

    pub fn maximum(self) -> f64 {
        match self {
            Self::Width | Self::Height => 500.0,
            Self::AdvanceAfter => 86_399.0,
            _ => 59.0,
        }
    }

    /// The number of what is selected; `None` when it has none.
    pub fn read(self, editor: &Editor) -> Option<f64> {
        let first = || editor.selected().first().cloned();
        match self {
            Self::TransitionDuration => Some(editor.transition().duration / 1_000.0),
            Self::AdvanceAfter => Some(editor.transition().after.unwrap_or(0.0) / 1_000.0),
            Self::EffectDuration => Some(editor.selected_effects().first()?.duration() / 1_000.0),
            Self::EffectDelay => Some(editor.selected_effects().first()?.delay / 1_000.0),
            Self::FadeIn => Some(editor.media_playback()?.cut.fade_in / 1_000.0),
            Self::FadeOut => Some(editor.media_playback()?.cut.fade_out / 1_000.0),
            Self::ZoomDuration => Some(editor.zoom()?.duration? / 1_000.0),
            Self::Width => Some(first()?.transform.bounds.width as f64 / EMU_PER_INCH),
            Self::Height => Some(first()?.transform.bounds.height as f64 / EMU_PER_INCH),
        }
    }

    pub fn write(self, editor: &mut Editor, value: f64) {
        let time = value.max(0.0) * 1_000.0;
        let length = Some((value * EMU_PER_INCH).round() as i64);
        let keeps_ratio = |editor: &Editor| {
            editor.selected().first().is_some_and(|laid| laid.shape.is_locked(ShapeLock::ChangeAspect))
        };
        match self {
            Self::TransitionDuration => editor.change_transition(false, |transition| transition.duration = time),
            Self::AdvanceAfter => editor.change_transition(false, |transition| transition.after = Some(time)),
            Self::EffectDuration => {
                editor.change_effects_of_selected("Duration", |effect| effect.set_duration(time.max(10.0)))
            }
            Self::EffectDelay => editor.change_effects_of_selected("Delay", |effect| effect.delay = time),
            Self::FadeIn => editor.change_media_playback("Fade", |playback| playback.cut.fade_in = time),
            Self::FadeOut => editor.change_media_playback("Fade", |playback| playback.cut.fade_out = time),
            Self::ZoomDuration => editor.change_zooms("Duration", |zoom| zoom.duration = Some(time)),
            Self::Width => editor.set_size(length, None, keeps_ratio(editor)),
            Self::Height => editor.set_size(None, length, keeps_ratio(editor)),
        };
    }

    pub fn is_enabled(self, status: &EditorStatus) -> bool {
        let is_open = !status.is_read_only;
        match self {
            Self::TransitionDuration | Self::AdvanceAfter => is_open && status.slide.is_some(),
            Self::EffectDuration | Self::EffectDelay => is_open && status.effects.1 > 0,
            Self::FadeIn | Self::FadeOut => is_open && status.media.is_some(),
            Self::ZoomDuration => is_open && status.slide_zoom.as_ref().is_some_and(|zoom| zoom.duration.is_some()),
            Self::Width | Self::Height => is_open && !status.shapes.is_empty(),
        }
    }
}

/// Something of the slide that is on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Switch {
    AdvanceOnClick,
    AdvanceAfter,
}

impl Switch {
    pub fn label(self) -> &'static str {
        match self {
            Self::AdvanceOnClick => "On Mouse Click",
            Self::AdvanceAfter => "After",
        }
    }

    pub fn is_on(self, status: &EditorStatus) -> bool {
        match self {
            Self::AdvanceOnClick => status.transition.on_click,
            Self::AdvanceAfter => status.transition.after.is_some(),
        }
    }

    pub fn is_enabled(self, status: &EditorStatus) -> bool {
        Number::AdvanceAfter.is_enabled(status)
    }

    pub fn set(self, editor: &mut Editor, is_on: bool) {
        editor.change_transition(false, |transition| match self {
            Self::AdvanceOnClick => transition.on_click = is_on,
            Self::AdvanceAfter if is_on => transition.after = Some(transition.after.unwrap_or(0.0)),
            Self::AdvanceAfter => transition.after = None,
        });
    }
}
