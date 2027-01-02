//! The sounds and videos of a show. What plays them is the matter of the application, which knows
//! the players of its platform; the `media` feature has one for the media players of FerroUI.

use ferroui_base::Ref;
use ferroui_controls::Control;
use ferroui_presentation::model::{MediaCut, Presentation, Sheet};
use ferroui_presentation::timing::{MediaNode, Repeat};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// A sound or a video of a presentation.
#[derive(Clone)]
pub struct ShowMediaFile {
    /// The name of its part, such as `/ppt/media/media1.mp4`.
    pub name: String,
    pub content_type: String,
    pub data: Arc<[u8]>,
    pub is_video: bool,
    pub is_looped: bool,
    /// From 0 to 1; 0 for one without its sound.
    pub volume: f64,
    /// What is not played of it, and how long it takes to become as loud as it is.
    pub cut: MediaCut,
    /// Whether it goes back to its start when it is over, and waits there.
    pub rewinds: bool,
}

impl ShowMediaFile {
    pub(super) fn of_part(presentation: &Presentation, name: &str, is_video: bool, is_looped: bool) -> Option<Self> {
        let part = presentation.package().part(name)?;
        let (content_type, data) = (part.content_type().to_owned(), part.data().ok()?);
        let (volume, cut, rewinds) = (1.0, MediaCut::default(), false);
        Some(Self { name: name.to_owned(), content_type, data, is_video, is_looped, volume, cut, rewinds })
    }

    /// The file of a shape that plays a sound or a video, which plays as the animations of the slide
    /// say. `None` when it is not in the presentation.
    pub(super) fn of_shape(
        presentation: &Presentation,
        sheet: &Sheet,
        shape: u32,
        node: Option<&MediaNode>,
    ) -> Option<Self> {
        let media = sheet.shape(shape)?.media()?;
        let part = media.embedded.or(media.link).and_then(|id| sheet.resolve(&id))?;
        let mut file = Self::of_part(presentation, &part, media.is_video, false)?;
        file.cut = media.cut;
        if let Some(node) = node {
            file.is_looped = node.repeat == Repeat::Forever;
            file.volume = if node.is_mute { 0.0 } else { node.volume };
            file.rewinds = node.rewinds;
        }
        Some(file)
    }

    /// Where it starts.
    pub fn start(&self) -> Duration {
        Duration::from_secs_f64(self.cut.start.max(0.0) / 1_000.0)
    }

    /// Where it ends, when it is as long as `duration`.
    pub fn end(&self, duration: Duration) -> Duration {
        duration.saturating_sub(Duration::from_secs_f64(self.cut.end.max(0.0) / 1_000.0)).max(self.start())
    }

    /// How loud it is at a time, from 0 to 1: it becomes louder at its start and less loud at its
    /// end when it is to fade. `duration` is the length of the file, once it is known.
    pub fn volume_at(&self, time: Duration, duration: Option<Duration>) -> f64 {
        let part = |since: Duration, fade: f64| {
            if fade > 0.0 {
                (since.as_secs_f64() * 1_000.0 / fade).clamp(0.0, 1.0)
            } else {
                1.0
            }
        };
        let fade_in = part(time.saturating_sub(self.start()), self.cut.fade_in);
        let left = duration.map(|duration| self.end(duration).saturating_sub(time));
        self.volume.clamp(0.0, 1.0) * fade_in * left.map_or(1.0, |left| part(left, self.cut.fade_out))
    }
}

/// Opens the sounds and videos of a show.
pub trait ShowMedia {
    fn open(&self, file: &ShowMediaFile) -> Option<Rc<dyn ShowPlayer>>;
}

/// Plays one sound or video. It stops when it is dropped.
pub trait ShowPlayer {
    /// What shows the video. It is put over the shape on the slide. A player that needs a place in
    /// the window for a sound has one as well, which is not seen.
    fn control(&self) -> Option<Ref<Control>>;
    /// Goes on, or starts at a time.
    fn play(&self, from: Option<Duration>);
    fn pause(&self);
    fn is_playing(&self) -> bool;
    /// Gives it something to call when it starts, or ends by itself. A player that does not tell
    /// is taken to play until it is paused.
    fn set_on_change(&self, _changed: Rc<dyn Fn()>) {}
}
