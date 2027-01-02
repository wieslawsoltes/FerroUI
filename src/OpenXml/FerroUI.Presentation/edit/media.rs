//! How sounds and videos play in a show.

use super::Editor;
use crate::model::{MediaBookmark, MediaCut, Sheet};
use crate::timing::{Effect, EffectClass, Interaction, MediaCommand, MediaNode, Repeat, Target, Timing, Trigger};

/// What starts a sound or a video.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MediaStart {
    /// The next click, in its place among the animations of the slide.
    InClickSequence,
    /// The slide, once what is animated before it is over.
    Automatically,
    /// A click on it.
    #[default]
    WhenClicked,
}

impl MediaStart {
    pub const ALL: [Self; 3] = [Self::InClickSequence, Self::Automatically, Self::WhenClicked];

    pub fn name(self) -> &'static str {
        match self {
            Self::InClickSequence => "In Click Sequence",
            Self::Automatically => "Automatically",
            Self::WhenClicked => "When Clicked On",
        }
    }
}

/// How a sound or a video plays in a show.
#[derive(Clone, Debug, PartialEq)]
pub struct MediaPlayback {
    pub start: MediaStart,
    /// From 0 to 1.
    pub volume: f64,
    pub is_mute: bool,
    /// Whether it starts again when it is over, until the slide is left.
    pub is_looped: bool,
    /// Whether its first picture is seen again when it is over, and not its last one.
    pub rewinds: bool,
    /// Whether a video covers the whole slide while it plays.
    pub is_full_screen: bool,
    /// Whether nothing of it is seen while it does not play. A sound is never seen then.
    pub is_hidden: bool,
    /// For how many slides it plays.
    pub slides: u32,
    pub cut: MediaCut,
}

impl MediaPlayback {
    /// The number of slides that stands for all that follow.
    pub const ALL_SLIDES: u32 = 999;

    fn of(node: &MediaNode, cut: MediaCut, timing: &Timing) -> Self {
        let start = timing.effects.iter().find(|effect| plays(effect, node.shape)).map(|effect| effect.trigger);
        Self {
            start: match start {
                Some(Trigger::Click) => MediaStart::InClickSequence,
                Some(_) => MediaStart::Automatically,
                None => MediaStart::WhenClicked,
            },
            volume: node.volume,
            is_mute: node.is_mute,
            is_looped: node.repeat == Repeat::Forever,
            rewinds: node.rewinds,
            is_full_screen: node.is_full_screen,
            is_hidden: !node.shows_when_stopped,
            slides: node.slides,
            cut,
        }
    }

    fn set_on(&self, node: &mut MediaNode) {
        (node.volume, node.is_mute) = (self.volume.clamp(0.0, 1.0), self.is_mute);
        (node.rewinds, node.is_full_screen) = (self.rewinds, self.is_full_screen && node.is_video);
        (node.shows_when_stopped, node.slides) = (!self.is_hidden, self.slides.max(1));
        if self.is_looped != (node.repeat == Repeat::Forever) {
            node.repeat = if self.is_looped { Repeat::Forever } else { Repeat::Times(1.0) };
        }
    }
}

/// Whether an effect of the slide starts the sound or the video of a shape.
fn plays(effect: &Effect, shape: u32) -> bool {
    effect.class == EffectClass::Media
        && effect.target == Target::Shape(shape)
        && effect.media_command() == Some(MediaCommand::Play)
}

/// Sets what starts the sound or the video of a shape.
fn set_start(timing: &mut Timing, shape: u32, start: MediaStart) {
    let trigger = match start {
        MediaStart::InClickSequence => Trigger::Click,
        MediaStart::Automatically => Trigger::After,
        MediaStart::WhenClicked => {
            timing.effects.retain(|effect| !plays(effect, shape));
            return add_toggle(timing, shape);
        }
    };
    match timing.effects.iter_mut().find(|effect| plays(effect, shape)) {
        Some(effect) => effect.trigger = trigger,
        None => timing.effects.push(Effect::media(shape, MediaCommand::Play, trigger)),
    }
    add_toggle(timing, shape);
}

/// A click on a sound or a video starts it and stops it, whatever else starts it.
fn add_toggle(timing: &mut Timing, shape: u32) {
    if !timing.interactions.iter().any(|it| it.shape == shape && it.bookmark.is_none()) {
        let effects = vec![Effect::media(shape, MediaCommand::Pause, Trigger::Click)];
        timing.interactions.push(Interaction::click(shape, effects));
    }
}

impl Editor {
    /// The selected shapes with a sound or a video, and whether each has a video.
    pub fn selected_media(&self) -> Vec<(u32, bool)> {
        let sheet = self.sheet();
        let media = |id: u32| Some((id, sheet.shape(id)?.media()?.is_video));
        self.leaves().into_iter().filter_map(media).collect()
    }

    /// How the first one of the selected sounds and videos plays.
    pub fn media_playback(&self) -> Option<MediaPlayback> {
        let (id, is_video) = *self.selected_media().first()?;
        let (sheet, timing) = (self.sheet(), self.timing());
        let cut = sheet.shape(id)?.media()?.cut;
        let node = timing.media.iter().find(|node| node.shape == id).cloned();
        Some(MediaPlayback::of(&node.unwrap_or_else(|| MediaNode::new(id, is_video)), cut, &timing))
    }

    /// Changes how the selected sounds and videos play.
    pub fn change_media_playback(&mut self, name: &'static str, change: impl Fn(&mut MediaPlayback)) -> bool {
        let chosen = self.selected_media();
        self.run(name, None, |editor| {
            let mut cuts = Vec::new();
            let sheet = editor.sheet();
            let is_timed = editor.change_timing(name, |timing| {
                for (id, is_video) in chosen {
                    let Some(media) = sheet.shape(id).and_then(|shape| shape.media()) else { continue };
                    let index = timing.media.iter().position(|node| node.shape == id);
                    let mut node =
                        index.map_or_else(|| MediaNode::new(id, is_video), |index| timing.media[index].clone());
                    let before = MediaPlayback::of(&node, media.cut, timing);
                    let mut after = before.clone();
                    change(&mut after);
                    if after == before {
                        continue;
                    }
                    if after.cut != before.cut {
                        cuts.push((id, after.cut));
                    }
                    if after.start != before.start {
                        set_start(timing, id, after.start);
                    }
                    after.set_on(&mut node);
                    match index {
                        Some(index) => timing.media[index] = node,
                        None => timing.media.push(node),
                    }
                }
            });
            let is_cut = !cuts.is_empty()
                && editor
                    .change_sheet(|sheet| {
                        let cut = |(id, cut): (u32, MediaCut)| sheet.change_shape(id, |shape| shape.set_media_cut(cut));
                        cuts.into_iter().filter_map(cut).filter(|is_cut| *is_cut).count()
                    })
                    .is_some_and(|count| count > 0);
            is_timed || is_cut
        })
    }

    /// The bookmarks of the first one of the selected sounds and videos.
    pub fn media_bookmarks(&self) -> Vec<MediaBookmark> {
        let first = self.selected_media().first().copied();
        let media = first.and_then(|(id, _)| self.sheet().shape(id)?.media());
        media.map(|media| media.bookmarks).unwrap_or_default()
    }

    /// Adds a bookmark to the first one of the selected sounds and videos, at a time in milliseconds
    /// from its start. Without a name it gets a number. Nothing happens when there is one already at
    /// that time or with that name.
    pub fn add_bookmark(&mut self, name: &str, time: f64) -> bool {
        let Some((shape, _)) = self.selected_media().first().copied() else { return false };
        let mut bookmarks = self.media_bookmarks();
        let time = (time.max(0.0) * 10.0).round() / 10.0;
        let is_known = |name: &str| bookmarks.iter().any(|known| known.name == name);
        let name = match name.trim() {
            "" => (1..).map(|number| format!("Bookmark {number}")).find(|name| !is_known(name)).unwrap_or_default(),
            name => name.to_owned(),
        };
        if is_known(&name) || bookmarks.iter().any(|known| known.time == time) {
            return false;
        }
        bookmarks.push(MediaBookmark { name, time });
        bookmarks.sort_by(|one, other| one.time.total_cmp(&other.time));
        self.set_bookmarks("Add Bookmark", shape, &bookmarks)
    }

    /// Removes a bookmark of the first one of the selected sounds and videos. The effects that it
    /// started come in the order of the slide then.
    pub fn remove_bookmark(&mut self, name: &str) -> bool {
        let Some((shape, _)) = self.selected_media().first().copied() else { return false };
        let mut bookmarks = self.media_bookmarks();
        let count = bookmarks.len();
        bookmarks.retain(|known| known.name != name);
        bookmarks.len() != count
            && self.run("Remove Bookmark", None, |editor| {
                editor.change_timing("Remove Bookmark", |timing| {
                    let is_it = |it: &mut Interaction| it.shape == shape && it.bookmark.as_deref() == Some(name);
                    let started = timing.interactions.extract_if(.., is_it);
                    timing.effects.extend(started.flat_map(|interaction| interaction.effects));
                });
                editor.set_bookmarks("Remove Bookmark", shape, &bookmarks)
            })
    }

    fn set_bookmarks(&mut self, step: &'static str, shape: u32, bookmarks: &[MediaBookmark]) -> bool {
        self.run(step, None, |editor| {
            let set = |sheet: &mut Sheet| sheet.change_shape(shape, |shape| shape.set_media_bookmarks(bookmarks));
            editor.change_sheet(set).flatten() == Some(true)
        })
    }

    /// Lets a click play, pause or stop the selected sounds and videos, in the place of their other
    /// effects or, when it `adds`, after them.
    pub fn animate_media(&mut self, command: MediaCommand, adds: bool) -> bool {
        let chosen = self.selected_media();
        self.change_timing("Animation", |timing| {
            if !adds {
                let is_own = |effect: &Effect| chosen.iter().any(|(id, _)| effect.target.shape() == Some(*id));
                timing.effects.retain(|effect| !is_own(effect));
            }
            for (index, (id, _)) in chosen.iter().enumerate() {
                let trigger = if index == 0 { Trigger::Click } else { Trigger::With };
                timing.effects.push(Effect::media(*id, command, trigger));
            }
        })
    }

    /// Lets the selected sounds play behind everything: they start with the slide, go on over the
    /// slides that follow, start again when they are over, and are not seen.
    pub fn play_in_background(&mut self, is_on: bool) -> bool {
        self.change_media_playback("Play in Background", |playback| {
            playback.start = if is_on { MediaStart::Automatically } else { MediaStart::InClickSequence };
            playback.slides = if is_on { MediaPlayback::ALL_SLIDES } else { 1 };
            (playback.is_looped, playback.is_hidden) = (is_on, is_on);
        })
    }

    /// Whether the selected sound plays behind everything.
    pub fn plays_in_background(&self) -> bool {
        self.media_playback().is_some_and(|playback| {
            playback.start == MediaStart::Automatically
                && playback.slides > 1
                && playback.is_looped
                && playback.is_hidden
        })
    }
}
