//! Slide shows: what the audience sees, what the speaker sees, and the state that both share.

mod host;
mod ink;
mod media;
#[cfg(feature = "media")]
mod media_player;
mod presenter;
mod session;
mod surface;
#[cfg(test)]
mod tests;
mod view;

pub(crate) use host::ShowHost;
pub use ink::{InkStroke, ShowInkLayer};
pub use media::{ShowMedia, ShowMediaFile, ShowPlayer};
#[cfg(feature = "media")]
pub use media_player::MediaElementPlayers;
pub(crate) use presenter::time_text;
pub use presenter::PresenterView;
pub use session::{OpenPlayer, ShowChange, ShowPreview, ShowSession, ShowTool};
pub use surface::ShowSurface;
pub use view::SlideShowView;
