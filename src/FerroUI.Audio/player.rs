//! WinUI-compatible [`ElementSoundPlayer`], spatial coordinate projection, Wwise/FMOD
//! [`IAudioFeedbackSink`], and `FerroUI.Controls` `TopLevel` routed-event attachment.

use ferroui_base::input::InputElement;
use ferroui_base::interactivity::{Interactive, RoutingStrategies};
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::{Point, Visual};
use ferroui_controls::{Button, TopLevel};
use serde::{Deserialize, Serialize};
use std::rc::Rc;
use std::sync::{Arc, RwLock};

/// Standard WinUI-compatible UI navigation and feedback sound cues.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ElementSoundKind {
    Focus = 0,
    Invoke = 1,
    Show = 2,
    Hide = 3,
    MoveNext = 4,
    MovePrevious = 5,
    GoBack = 6,
}

impl ElementSoundKind {
    pub const ALL: [Self; 7] = [
        Self::Focus,
        Self::Invoke,
        Self::Show,
        Self::Hide,
        Self::MoveNext,
        Self::MovePrevious,
        Self::GoBack,
    ];
}

/// Global playback policy for [`ElementSoundPlayer`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum ElementSoundMode {
    /// Automatically active in TV / Console / Gamepad 10-foot mode, silent on standard desktop mouse.
    #[default]
    Auto = 0,
    /// Always emit UI audio feedback.
    On = 1,
    /// Always mute UI audio feedback.
    Off = 2,
}

/// Spatial audio panning mode for [`ElementSoundPlayer`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum SpatialAudioMode {
    /// Pan sounds across stereo/spatial channels whenever screen origin coordinates are provided.
    #[default]
    Auto = 0,
    /// Always emit 3D/spatialized audio events.
    On = 1,
    /// Force centered 2D non-spatial playback.
    Off = 2,
}

/// Normalized screen-space origin of a UI control for spatial audio panning.
///
/// - `normalized_x`: `-1.0` (far left) .. `0.0` (center) .. `+1.0` (far right).
/// - `normalized_y`: `-1.0` (bottom) .. `0.0` (center) .. `+1.0` (top).
/// - `depth_z`: forward distance from listener in meters (`[0.25, 10.0]`, default `1.0`).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SpatialSoundOrigin {
    pub normalized_x: f32,
    pub normalized_y: f32,
    pub depth_z: f32,
}

impl Default for SpatialSoundOrigin {
    fn default() -> Self {
        Self::CENTER
    }
}

impl SpatialSoundOrigin {
    pub const CENTER: Self = Self {
        normalized_x: 0.0,
        normalized_y: 0.0,
        depth_z: 1.0,
    };

    /// Creates a clamped spatial origin from normalized screen coordinates.
    pub fn new(normalized_x: f32, normalized_y: f32, depth_z: f32) -> Self {
        Self {
            normalized_x: if normalized_x.is_finite() { normalized_x.clamp(-1.0, 1.0) } else { 0.0 },
            normalized_y: if normalized_y.is_finite() { normalized_y.clamp(-1.0, 1.0) } else { 0.0 },
            depth_z: if depth_z.is_finite() { depth_z.clamp(0.25, 10.0) } else { 1.0 },
        }
    }

    /// Projects a control's center point `(x + w/2, y + h/2)` inside a viewport `(vw, vh)` into
    /// normalized spatial coordinates `[-1.0, 1.0]`.
    pub fn from_bounds(
        rect_x: f64,
        rect_y: f64,
        rect_w: f64,
        rect_h: f64,
        viewport_w: f64,
        viewport_h: f64,
    ) -> Self {
        if !viewport_w.is_finite() || !viewport_h.is_finite() || viewport_w <= 0.0 || viewport_h <= 0.0 {
            return Self::CENTER;
        }
        let cx = rect_x + rect_w * 0.5;
        let cy = rect_y + rect_h * 0.5;
        let nx = ((cx / viewport_w) * 2.0 - 1.0) as f32;
        // Screen Y grows downward; spatial Y grows upward (+1 top, -1 bottom).
        let ny = (1.0 - (cy / viewport_h) * 2.0) as f32;
        Self::new(nx, ny, 1.0)
    }
}

/// Complete UI sound cue emitted to an [`IAudioFeedbackSink`] (XAudio2, CoreAudio, PipeWire,
/// WebAudio, Wwise, or FMOD).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AudioFeedbackEvent {
    pub kind: ElementSoundKind,
    /// Clamped effective volume in `[0.0, 1.0]`.
    pub volume: f32,
    pub origin: SpatialSoundOrigin,
    pub spatial_enabled: bool,
    /// Optional control name or semantic tag for Wwise/FMOD event routing.
    pub control_id: Option<String>,
}

/// Engine-replaceable UI audio feedback sink trait.
///
/// Game studios using **Wwise** or **FMOD** implement this trait and register it with
/// [`ElementSoundPlayer::set_sink`] to intercept 100% of FerroUI UI audio events with full control
/// screen coordinates and route them into the game's audio mixer and ducking buses.
pub trait IAudioFeedbackSink: Send + Sync {
    /// Plays (or intercepts) a single UI feedback sound event. Returns `true` if accepted.
    fn play_sound(&self, event: &AudioFeedbackEvent) -> bool;

    /// Updates the sink's master UI volume `[0.0, 1.0]`.
    fn set_master_volume(&self, _volume: f32) {}

    /// Human-readable sink identifier (e.g. `"XAudio2"`, `"Wwise"`, `"FMOD"`, `"CoreAudio"`).
    fn name(&self) -> &'static str;
}

struct PlayerState {
    volume: f32,
    state: ElementSoundMode,
    spatial_audio_mode: SpatialAudioMode,
    gamepad_or_console_mode: bool,
    sink: Option<Arc<dyn IAudioFeedbackSink>>,
}

impl Default for PlayerState {
    fn default() -> Self {
        Self {
            volume: 1.0,
            state: ElementSoundMode::Auto,
            spatial_audio_mode: SpatialAudioMode::Auto,
            gamepad_or_console_mode: false,
            sink: None,
        }
    }
}

/// WinUI-compatible UI sound orchestrator with spatial audio panning and Wwise/FMOD sink hooks.
#[derive(Clone)]
pub struct ElementSoundPlayer {
    inner: Arc<RwLock<PlayerState>>,
}

impl Default for ElementSoundPlayer {
    fn default() -> Self {
        Self::new()
    }
}

impl ElementSoundPlayer {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(RwLock::new(PlayerState::default())),
        }
    }

    /// Sets master UI sound volume, clamped to `[0.0, 1.0]`.
    pub fn set_volume(&self, volume: f32) {
        let clamped = if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 1.0 };
        let sink = {
            let mut guard = self.inner.write().expect("ElementSoundPlayer lock poisoned");
            guard.volume = clamped;
            guard.sink.clone()
        };
        if let Some(s) = sink {
            s.set_master_volume(clamped);
        }
    }

    pub fn volume(&self) -> f32 {
        self.inner.read().expect("ElementSoundPlayer lock poisoned").volume
    }

    pub fn set_state(&self, mode: ElementSoundMode) {
        self.inner.write().expect("ElementSoundPlayer lock poisoned").state = mode;
    }

    pub fn state(&self) -> ElementSoundMode {
        self.inner.read().expect("ElementSoundPlayer lock poisoned").state
    }

    pub fn set_spatial_audio_mode(&self, mode: SpatialAudioMode) {
        self.inner.write().expect("ElementSoundPlayer lock poisoned").spatial_audio_mode = mode;
    }

    pub fn spatial_audio_mode(&self) -> SpatialAudioMode {
        self.inner.read().expect("ElementSoundPlayer lock poisoned").spatial_audio_mode
    }

    /// Marks whether the app is currently in Gamepad / TV / 10-foot Console mode (used when
    /// `state() == ElementSoundMode::Auto`).
    pub fn set_gamepad_or_console_mode(&self, active: bool) {
        self.inner
            .write()
            .expect("ElementSoundPlayer lock poisoned")
            .gamepad_or_console_mode = active;
    }

    pub fn is_gamepad_or_console_mode(&self) -> bool {
        self.inner
            .read()
            .expect("ElementSoundPlayer lock poisoned")
            .gamepad_or_console_mode
    }

    /// Installs a platform audio backend or game-engine Wwise/FMOD [`IAudioFeedbackSink`].
    pub fn set_sink(&self, sink: Option<Arc<dyn IAudioFeedbackSink>>) {
        let vol = {
            let mut guard = self.inner.write().expect("ElementSoundPlayer lock poisoned");
            guard.sink = sink.clone();
            guard.volume
        };
        if let Some(s) = sink {
            s.set_master_volume(vol);
        }
    }

    /// Evaluates whether UI audio should emit right now based on [`ElementSoundMode`] and modality.
    pub fn is_effectively_enabled(&self) -> bool {
        let guard = self.inner.read().expect("ElementSoundPlayer lock poisoned");
        match guard.state {
            ElementSoundMode::Off => false,
            ElementSoundMode::On => true,
            ElementSoundMode::Auto => guard.gamepad_or_console_mode,
        }
    }

    /// Plays a centered UI feedback sound if enabled and a sink is installed.
    pub fn play(&self, kind: ElementSoundKind) -> bool {
        self.play_at(kind, SpatialSoundOrigin::CENTER, None)
    }

    /// Plays a UI feedback sound positioned at `origin` with optional `control_id` metadata.
    pub fn play_at(
        &self,
        kind: ElementSoundKind,
        origin: SpatialSoundOrigin,
        control_id: Option<String>,
    ) -> bool {
        let (enabled, volume, spatial_enabled, sink) = {
            let guard = self.inner.read().expect("ElementSoundPlayer lock poisoned");
            let enabled = match guard.state {
                ElementSoundMode::Off => false,
                ElementSoundMode::On => true,
                ElementSoundMode::Auto => guard.gamepad_or_console_mode,
            };
            let spatial = match guard.spatial_audio_mode {
                SpatialAudioMode::Off => false,
                SpatialAudioMode::Auto | SpatialAudioMode::On => true,
            };
            (enabled, guard.volume, spatial, guard.sink.clone())
        };
        if !enabled || volume <= 0.0 {
            return false;
        }
        let Some(sink) = sink else {
            return false;
        };
        let event = AudioFeedbackEvent {
            kind,
            volume,
            origin: SpatialSoundOrigin::new(origin.normalized_x, origin.normalized_y, origin.depth_z),
            spatial_enabled,
            control_id,
        };
        sink.play_sound(&event)
    }

    /// Attaches spatial UI sound listeners (`GotFocus` -> `Focus`, `Button::click_event` -> `Invoke`,
    /// `TopLevel::back_requested_event` -> `GoBack`) to a `FerroUI.Controls` [`TopLevel`].
    ///
    /// Disposing the returned [`IDisposable`] removes all routed-event handlers cleanly.
    pub fn attach_to_top_level(&self, top_level: &TopLevel) -> Rc<dyn IDisposable> {
        let interactive: &Interactive = top_level;
        let top_weak = top_level.to_ref().downgrade();

        let p_focus = self.clone();
        let top_focus = top_weak.clone();
        let focus_token = interactive.add_handler_with(
            InputElement::got_focus_event(),
            move |_sender, args| {
                let origin = top_focus
                    .upgrade()
                    .map(|top| origin_for_source(args.source().as_ref(), &top))
                    .unwrap_or(SpatialSoundOrigin::CENTER);
                let _ = p_focus.play_at(ElementSoundKind::Focus, origin, None);
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );

        let p_click = self.clone();
        let top_click = top_weak.clone();
        let click_token = interactive.add_handler_with(
            Button::click_event(),
            move |_sender, args| {
                let origin = top_click
                    .upgrade()
                    .map(|top| origin_for_source(args.source().as_ref(), &top))
                    .unwrap_or(SpatialSoundOrigin::CENTER);
                let _ = p_click.play_at(ElementSoundKind::Invoke, origin, None);
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );

        let p_back = self.clone();
        let back_token = interactive.add_handler_with(
            TopLevel::back_requested_event(),
            move |_sender, _args| {
                let _ = p_back.play(ElementSoundKind::GoBack);
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );

        let top_cleanup = top_weak;
        Disposable::create(move || {
            if let Some(top) = top_cleanup.upgrade() {
                let i: &Interactive = &top;
                i.remove_handler(InputElement::got_focus_event(), focus_token);
                i.remove_handler(Button::click_event(), click_token);
                i.remove_handler(TopLevel::back_requested_event(), back_token);
            }
        })
    }
}

fn origin_for_source(
    source: Option<&ferroui_base::Ref<ferroui_base::FerroObject>>,
    top_level: &ferroui_base::Ref<TopLevel>,
) -> SpatialSoundOrigin {
    let viewport = top_level.client_size();
    let Some(src) = source else {
        return SpatialSoundOrigin::CENTER;
    };
    let Some(visual) = src.cast::<Visual>() else {
        return SpatialSoundOrigin::CENTER;
    };
    let bounds = visual.bounds();
    let top_visual: &Visual = top_level;
    let local_center = Point::new(bounds.width * 0.5, bounds.height * 0.5);
    if let Some(window_center) = visual.translate_point(local_center, top_visual) {
        SpatialSoundOrigin::from_bounds(
            window_center.x,
            window_center.y,
            0.0,
            0.0,
            viewport.width,
            viewport.height,
        )
    } else {
        SpatialSoundOrigin::from_bounds(
            bounds.x,
            bounds.y,
            bounds.width,
            bounds.height,
            viewport.width,
            viewport.height,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backends::RecordingTestSink;

    #[test]
    fn sound_mode_auto_tracks_gamepad_modality_and_spatial_bounds() {
        let player = ElementSoundPlayer::new();
        let sink = Arc::new(RecordingTestSink::new("WwiseMock"));
        player.set_sink(Some(sink.clone()));

        // Auto mode starts muted on desktop mouse.
        assert!(!player.is_effectively_enabled());
        assert!(!player.play(ElementSoundKind::Focus));
        assert_eq!(sink.events().len(), 0);

        // Enabling gamepad/console mode activates Auto playback automatically.
        player.set_gamepad_or_console_mode(true);
        assert!(player.is_effectively_enabled());

        let left = SpatialSoundOrigin::from_bounds(0.0, 490.0, 200.0, 100.0, 1920.0, 1080.0);
        let right = SpatialSoundOrigin::from_bounds(1720.0, 490.0, 200.0, 100.0, 1920.0, 1080.0);
        assert!(left.normalized_x < -0.8);
        assert!(right.normalized_x > 0.8);

        assert!(player.play_at(ElementSoundKind::Focus, left, Some("SidebarItem0".into())));
        assert!(player.play_at(ElementSoundKind::Invoke, right, Some("CardConfirm".into())));

        // Off mode always mutes even in console mode.
        player.set_state(ElementSoundMode::Off);
        assert!(!player.play(ElementSoundKind::GoBack));

        let events = sink.events();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, ElementSoundKind::Focus);
        assert_eq!(events[0].control_id.as_deref(), Some("SidebarItem0"));
        assert!(events[0].spatial_enabled);
        assert_eq!(events[1].kind, ElementSoundKind::Invoke);
        assert!(events[1].origin.normalized_x > 0.8);
    }

    #[test]
    fn volume_and_origin_clamp_safely() {
        let player = ElementSoundPlayer::new();
        player.set_volume(2.5);
        assert_eq!(player.volume(), 1.0);
        player.set_volume(-0.4);
        assert_eq!(player.volume(), 0.0);
        player.set_volume(f32::NAN);
        assert_eq!(player.volume(), 1.0);

        let origin = SpatialSoundOrigin::new(99.0, -99.0, 0.0);
        assert_eq!(origin.normalized_x, 1.0);
        assert_eq!(origin.normalized_y, -1.0);
        assert_eq!(origin.depth_z, 0.25);
    }
}
