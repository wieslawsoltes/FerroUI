//! The sounds of transitions and of effects.

use super::Editor;
use crate::model::SheetRef;
use crate::show::{BuiltInSound, WAVE};
use crate::timing::{Effect, Timing};
use crate::transition::{Transition, TransitionSound};
use ferroui_openxml::rel;
use std::sync::Arc;

/// A sound that is chosen for a transition or an effect.
#[derive(Clone, Debug, PartialEq)]
pub enum SoundChoice {
    None,
    /// The sound before it stops.
    StopPrevious,
    /// One that comes with the application, by its name.
    BuiltIn(&'static str),
    File(SoundFile),
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoundFile {
    pub data: Arc<[u8]>,
    /// The name with the extension.
    pub name: String,
    pub content_type: String,
}

impl SoundChoice {
    fn file(&self) -> Option<SoundFile> {
        match self {
            SoundChoice::None | SoundChoice::StopPrevious => None,
            SoundChoice::BuiltIn(name) => BuiltInSound::find(name).map(|sound| SoundFile {
                data: sound.wave().into(),
                name: sound.file_name(),
                content_type: WAVE.to_owned(),
            }),
            SoundChoice::File(file) => Some(file.clone()),
        }
    }
}

/// What a sound is called in a list: the name without its extension.
pub fn sound_title(name: &str) -> String {
    let known = crate::show::SOUNDS.iter().find(|sound| sound.file_name().eq_ignore_ascii_case(name));
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    known.map_or(stem, |sound| sound.name).to_owned()
}

impl Editor {
    /// Takes a sound into the presentation, and returns the address of its part.
    fn sound_part(&mut self, choice: &SoundChoice) -> Option<(String, String)> {
        let file = choice.file()?;
        let extension = file.name.rsplit_once('.').map_or("wav", |(_, extension)| extension).to_ascii_lowercase();
        let uri = self.state.document.add_media(Arc::clone(&file.data), &extension, &file.content_type);
        Some((uri, file.name))
    }

    /// Gives the transition to the selected slides a sound. Whether it goes on until the next one
    /// stays as it was.
    pub fn set_transition_sound(&mut self, choice: &SoundChoice) -> bool {
        self.run("Transition Sound", None, |editor| {
            let part = editor.sound_part(choice);
            let slides = editor.chosen_slides();
            editor.run_slides("Transition Sound", |_, document| {
                for index in &slides {
                    document.change_slide(*index, |sheet| {
                        let mut transition = Transition::of_sheet(sheet);
                        let was_looped =
                            matches!(transition.sound, Some(TransitionSound::Play { is_looped: true, .. }));
                        transition.sound = match (choice, &part) {
                            (SoundChoice::StopPrevious, _) => Some(TransitionSound::Stop),
                            (_, Some((uri, name))) => Some(TransitionSound::Play {
                                relationship: sheet.relate(rel::AUDIO, uri).to_string(),
                                name: name.clone(),
                                is_looped: was_looped,
                            }),
                            _ => None,
                        };
                        transition.set_on(sheet);
                    });
                }
                Some(slides)
            })
        })
    }

    /// Gives all slides the transition of this one.
    pub fn apply_transition_to_all(&mut self) -> bool {
        let transition = self.transition();
        let own = self.slide().and_then(|slide| self.document().sheet(SheetRef::Slide(slide)));
        let part = match (&transition.sound, own) {
            (Some(TransitionSound::Play { relationship, .. }), Some(own)) => own.resolve(relationship),
            _ => None,
        };
        let slides = self.chosen_slides();
        self.run_slides("Transition", |_, document| {
            for index in 0..document.slide_count() {
                document.change_slide(index, |sheet| {
                    let mut transition = transition.clone();
                    if let Some(TransitionSound::Play { relationship, .. }) = &mut transition.sound {
                        match &part {
                            Some(part) => *relationship = sheet.relate(rel::AUDIO, part).to_string(),
                            None => transition.sound = None,
                        }
                    }
                    transition.set_on(sheet);
                });
            }
            Some(slides)
        })
    }

    /// Gives an effect of the slide a sound. Effects are counted as in [`Timing::all`].
    pub fn set_effect_sound(&mut self, index: usize, choice: &SoundChoice) -> bool {
        self.run("Effect Sound", None, |editor| {
            let sound = match (choice, editor.sound_part(choice)) {
                (SoundChoice::StopPrevious, _) => Some(TransitionSound::Stop),
                (_, Some((uri, name))) => editor.change_sheet(|sheet| TransitionSound::Play {
                    relationship: sheet.relate(rel::AUDIO, &uri).to_string(),
                    name,
                    is_looped: false,
                }),
                _ => None,
            };
            editor.change_timing("Effect Sound", |timing| {
                if let Some(effect) = timing.effect_mut(index) {
                    effect.sound = sound;
                }
            })
        })
    }
}

impl Timing {
    /// An effect by its number in [`Timing::all`].
    pub fn effect_mut(&mut self, index: usize) -> Option<&mut Effect> {
        let clicked = self.interactions.iter_mut().flat_map(|interaction| &mut interaction.effects);
        self.effects.iter_mut().chain(clicked).nth(index)
    }
}
