//! The players of the sounds and the videos of a show, which are those of the system.

use ferroui_base::rendering::composition::frames::FrameBudget;
use ferroui_controls_presentation::{MediaElementPlayers, ShowMedia};
use std::rc::Rc;

#[path = "../media_desktop_video.rs"]
mod video;

pub fn players() -> Rc<dyn ShowMedia> {
    let budget = FrameBudget::new(Default::default());
    MediaElementPlayers::new(Rc::new(move |interop| video::video(interop, budget.clone())))
}
