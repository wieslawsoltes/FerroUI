//! The sounds and videos of a show. What plays them is the matter of the application, which knows
//! the players of its platform; the `media` feature has one for the media players of FerroUI.

use ferroui_base::Ref;
use ferroui_controls::Control;
use ferroui_presentation::model::{Presentation, Sheet};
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
}

impl ShowMediaFile {
    pub(super) fn of_part(presentation: &Presentation, name: &str, is_video: bool, is_looped: bool) -> Option<Self> {
        let part = presentation.package().part(name)?;
        let (content_type, data) = (part.content_type().to_owned(), part.data().ok()?);
        Some(Self { name: name.to_owned(), content_type, data, is_video, is_looped })
    }

    /// The file of a shape that plays a sound or a video. `None` when it is not in the presentation.
    pub(super) fn of_shape(
        presentation: &Presentation,
        sheet: &Sheet,
        shape: u32,
        is_looped: bool,
    ) -> Option<(Self, Duration)> {
        let media = sheet.shape(shape)?.media()?;
        let part = media.embedded.or(media.link).and_then(|id| sheet.resolve(&id))?;
        let file = Self::of_part(presentation, &part, media.is_video, is_looped)?;
        Some((file, Duration::from_secs_f64(media.trim_start.max(0.0) / 1_000.0)))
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
}
