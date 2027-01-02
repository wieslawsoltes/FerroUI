//! `AnimationSettings` and `PlaySettings`, which are older than the time line.

use super::effect::{after_number, set_background, set_reverse, EffectPlace};
use super::{after_of, change_timing, level_of, numbers, paragraphs_of, timing_of, Level, SequenceKey};
use crate::place::SheetPlace;
use crate::powerpoint::failed;
use crate::shapes::Shape;
use crate::transition::{self, SoundEffect, SoundOwner};
use crate::{common, count, host_object, keep, state, Member, PowerPoint, MIXED};
use ferroui_drawingml::color::DrawingColor;
use ferroui_presentation::edit::{MediaPlayback, MediaStart, SoundChoice};
use ferroui_presentation::timing::{AfterAnimation, Effect, EffectClass, Iterate, Preset, Target, Trigger};
use ferroui_presentation::transition::TransitionSound;
use ferroui_visualbasic_host::drawing::{ColorFormat, DrawnObject};
use ferroui_visualbasic_runtime::{Fault, Library, Object, Outcome, Value};
use std::rc::Rc;

/// `AnimationSettings`
struct AnimationSettings(Shape);
host_object!(AnimationSettings, "AnimationSettings");
/// `PlaySettings`
struct PlaySettings(Shape);
host_object!(PlaySettings, "PlaySettings");

impl Member for AnimationSettings {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        Object::new(self.0.clone())
    }
}

impl Member for PlaySettings {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        settings(&self.0)
    }
}

pub(crate) fn settings(shape: &Shape) -> Object {
    Object::new(AnimationSettings(shape.clone()))
}

pub(super) fn play_settings(shape: &Shape) -> Outcome<Object> {
    Ok(Object::new(PlaySettings(shape.clone())))
}

impl AnimationSettings {
    /// The first effect of the shape in the order of the slide.
    fn first(&self) -> Outcome<Option<EffectPlace>> {
        let (id, effects) = (self.0.id()?, timing_of(&self.0.place)?.effects);
        let found = effects.iter().enumerate().find(|(_, own)| own.target.shape() == Some(id));
        Ok(found.map(|(at, own)| EffectPlace::new(&self.0.place, SequenceKey::Main, at, own)))
    }

    fn effect(&self) -> Outcome<Option<Effect>> {
        self.first()?.map(|own| own.get()).transpose()
    }

    /// The first effect, which is made when there is none yet.
    fn made(&self) -> Outcome<EffectPlace> {
        if let Some(own) = self.first()? {
            return Ok(own);
        }
        self.animate(1, None, None)?;
        self.first()?.ok_or_else(|| Fault::error(5))
    }

    /// Gives the shape an entrance effect in the place of those that it has.
    fn animate(
        &self,
        preset: i32,
        option: Option<ferroui_presentation::timing::EffectOption>,
        together: Option<u8>,
    ) -> Outcome<()> {
        let (id, (levels, has_body)) = (self.0.id()?, paragraphs_of(&self.0)?);
        let preset = Preset::find(EffectClass::Entrance, preset).ok_or_else(Fault::argument)?;
        let option = option.filter(|option| preset.options.contains(option));
        change_timing(&self.0.place, |timing| {
            let at = timing.effects.iter().position(|own| own.target.shape() == Some(id));
            let old = at.map(|at| timing.effects[at].clone());
            timing.effects.retain(|own| own.target.shape() != Some(id));
            let trigger = old.as_ref().map_or(Trigger::Click, |own| own.trigger);
            let mut effect = preset.build(&Target::Shape(id), option, trigger);
            effect.group = timing.free_group(id);
            if let Some(old) = old {
                (effect.delay, effect.iterate, effect.sound) = (old.delay, old.iterate, old.sound.clone());
                effect.afterwards = old.afterwards.clone();
            }
            let new = match together {
                Some(together) => effect.by_paragraph(&levels, together, has_body),
                None => vec![effect],
            };
            let at = at.unwrap_or(timing.effects.len()).min(timing.effects.len());
            timing.effects.splice(at..at, new);
            Ok(())
        })
    }

    /// From which level on the paragraphs come with the one before them, when they come one by one.
    fn level(&self) -> Outcome<i32> {
        let Some(own) = self.first()? else { return Ok(0) };
        let number = super::effect::level(&own)?;
        // `PpTextLevelEffect` counts from 0 for none, 1 to 5 for the levels and 16 for all.
        Ok(match number {
            0 => {
                if own.get()?.target.shape().is_some() {
                    16
                } else {
                    0
                }
            }
            6 => 5,
            number => number,
        })
    }
}

impl SoundOwner for AnimationSettings {
    fn place(&self) -> &SheetPlace {
        &self.0.place
    }

    fn parent(&self) -> Object {
        settings(&self.0)
    }

    fn sound(&self) -> Outcome<Option<TransitionSound>> {
        Ok(self.effect()?.and_then(|effect| effect.sound))
    }

    fn set_sound(&self, sound: &SoundChoice) -> Outcome<()> {
        self.made()?;
        let id = self.0.id()?;
        let at = timing_of(&self.0.place)?.effects.iter().position(|own| own.target.shape() == Some(id));
        let at = at.ok_or_else(|| Fault::error(5))?;
        self.0.place.with_selected(&[], |editor| editor.set_effect_sound(at, sound)).map(drop)
    }
}

fn add_settings(library: &mut Library) {
    library.class::<AnimationSettings>("AnimationSettings", |class| {
        common(class);
        class
            .get("Animate As MsoTriState", |_, this| Ok(state(this.first()?.is_some())))
            .set("Animate(Value As MsoTriState)", |call, this| {
                if call.flag(0)? {
                    return this.made().map(drop);
                }
                let id = this.0.id()?;
                change_timing(&this.0.place, |timing| {
                    timing.effects.retain(|own| own.target.shape() != Some(id));
                    Ok(())
                })
            })
            .get("EntryEffect As PpEntryEffect", |_, this| {
                let Some(effect) = this.effect()? else { return Ok(Value::Long(0)) };
                let option = numbers::option_of(&effect);
                let own = numbers::OLD.iter().filter(|own| own.1 == effect.preset);
                let found = own.clone().find(|own| Some(own.2) == option).or_else(|| own.clone().next());
                Ok(Value::Long(found.map_or(MIXED, |own| own.0)))
            })
            .set("EntryEffect(Value As PpEntryEffect)", |call, this| {
                let number = call.long(0)?;
                if number == 513 {
                    return this.animate(24, None, None);
                }
                let own = numbers::OLD.iter().find(|own| own.0 == number).ok_or_else(Fault::argument)?;
                let level = this.level()?;
                let together = (1..=5).contains(&level).then_some(level as u8);
                this.animate(own.1, Some(own.2), together)
            })
            .get("AnimationOrder As Long", |_, this| {
                let id = this.0.id()?;
                let mut shapes: Vec<u32> = Vec::new();
                for shape in timing_of(&this.0.place)?.effects.iter().filter_map(|own| own.target.shape()) {
                    if !shapes.contains(&shape) {
                        shapes.push(shape);
                    }
                }
                Ok(shapes.iter().position(|own| *own == id).map_or(Value::Long(0), |at| count(at + 1)))
            })
            .set("AnimationOrder(Value As Long)", |call, this| {
                let to = usize::try_from(call.long(0)? - 1).map_err(|_| Fault::argument())?;
                let id = this.0.id()?;
                change_timing(&this.0.place, |timing| {
                    let is_own = |own: &Effect| own.target.shape() == Some(id);
                    let (own, mut others): (Vec<Effect>, Vec<Effect>) =
                        std::mem::take(&mut timing.effects).into_iter().partition(is_own);
                    let mut shapes: Vec<Option<u32>> = Vec::new();
                    let mut at = others.len();
                    for (place, other) in others.iter().enumerate() {
                        if !shapes.contains(&other.target.shape()) {
                            if shapes.len() == to {
                                at = place;
                                break;
                            }
                            shapes.push(other.target.shape());
                        }
                    }
                    others.splice(at..at, own);
                    timing.effects = others;
                    Ok(())
                })
            });
        add_start(class);
        add_text(class);
        keep(class, &[("ChartUnitEffect", "PpChartUnitEffect", 0)]);
    });
}

fn add_start(class: &mut ferroui_visualbasic_runtime::ClassBuilder<'_, AnimationSettings>) {
    class
        .get("AdvanceMode As PpAdvanceMode", |_, this| {
            Ok(Value::Long(match this.effect()?.map(|own| own.trigger) {
                None | Some(Trigger::Click) => 1,
                _ => 2,
            }))
        })
        .set("AdvanceMode(Value As PpAdvanceMode)", |call, this| {
            let trigger = match call.long(0)? {
                1 => Trigger::Click,
                2 => Trigger::After,
                _ => return Err(Fault::argument()),
            };
            this.made()?.change(|own| own.trigger = trigger)
        })
        .get("AdvanceTime As Single", |_, this| {
            Ok(Value::Single(this.effect()?.map_or(0.0, |own| own.delay / 1_000.0) as f32))
        })
        .set("AdvanceTime(Value As Single)", |call, this| {
            let time = transition::time(call)?;
            this.made()?.change(|own| own.delay = time)
        })
        .get("SoundEffect As SoundEffect", |_, this| {
            Ok(Object::new(SoundEffect(Rc::new(AnimationSettings(this.0.clone())))).into())
        })
        .get("PlaySettings As PlaySettings", |_, this| Ok(play_settings(&this.0)?.into()))
        .get("AfterEffect As PpAfterEffect", |_, this| {
            // The numbers of "dim" and "hide" are the other way around than those of the time line.
            Ok(Value::Long(match this.effect()?.map_or(0, |own| after_number(&own.after_animation())) {
                1 => 2,
                2 => 1,
                number => number,
            }))
        })
        .set("AfterEffect(Value As PpAfterEffect)", |call, this| {
            let number = match call.long(0)? {
                1 => 2,
                2 => 1,
                number => number,
            };
            let after = after_of(number, None)?;
            this.made()?.change(|own| own.set_after_animation(&after))
        })
        .get("DimColor As ColorFormat", |_, this| {
            let (read, write) = (AnimationSettings(this.0.clone()), AnimationSettings(this.0.clone()));
            let owner: Rc<dyn DrawnObject> = Rc::new(this.0.clone());
            let color = ColorFormat::new(
                &owner,
                move |_| match read.effect()?.map(|own| own.after_animation()) {
                    Some(AfterAnimation::Color(color)) => Ok(Some(color)),
                    _ => Ok(None),
                },
                move |_, color: DrawingColor| {
                    write.made()?.change(|own| own.set_after_animation(&AfterAnimation::Color(color.clone())))
                },
            );
            Ok(Object::new(color).into())
        });
}

fn add_text(class: &mut ferroui_visualbasic_runtime::ClassBuilder<'_, AnimationSettings>) {
    class
        .get("TextLevelEffect As PpTextLevelEffect", |_, this| Ok(Value::Long(this.level()?)))
        .set("TextLevelEffect(Value As PpTextLevelEffect)", |call, this| {
            let number = call.long(0)?;
            let level = match number {
                16 => 0,
                0..=5 => number,
                _ => return Err(Fault::argument()),
            };
            let own = this.made()?.get()?;
            let together = match level_of(level)? {
                Level::Text(together) => Some(together),
                _ => None,
            };
            this.animate(own.preset, numbers::option_of(&own), together)
        })
        .get("TextUnitEffect As PpTextUnitEffect", |_, this| {
            Ok(Value::Long(match this.effect()?.and_then(|own| own.iterate) {
                None => 0,
                Some(Iterate { by_letter: true, .. }) => 1,
                Some(_) => 2,
            }))
        })
        .set("TextUnitEffect(Value As PpTextUnitEffect)", |call, this| {
            let number = call.long(0)?;
            let place = this.made()?;
            let unit = super::unit_of(number, place.get()?.iterate)?;
            place.change(|own| own.iterate = unit)
        })
        .get("AnimateBackground As MsoTriState", |_, this| {
            let (id, effects) = (this.0.id()?, timing_of(&this.0.place)?.effects);
            let is_seen = |own: &Effect| own.target == Target::Body(id) || own.target == Target::Shape(id);
            Ok(state(effects.iter().any(is_seen)))
        })
        .set("AnimateBackground(Value As MsoTriState)", |call, this| {
            let is_on = call.flag(0)?;
            set_background(&this.made()?, is_on)
        })
        .get("AnimateTextInReverse As MsoTriState", |_, this| {
            Ok(state(this.effect()?.and_then(|own| own.iterate).is_some_and(|own| own.is_backward)))
        })
        .set("AnimateTextInReverse(Value As MsoTriState)", |call, this| {
            let is_backward = call.flag(0)?;
            set_reverse(&this.made()?, is_backward)
        });
}

impl PlaySettings {
    fn get(&self) -> Outcome<MediaPlayback> {
        let playback = self.0.place.with_selected(&[self.0.id()?], |editor| editor.media_playback())?;
        playback.ok_or_else(|| {
            failed("PlaySettings (unknown member) : Invalid request.  The shape is not a sound or a video.")
        })
    }

    fn change(&self, change: impl Fn(&mut MediaPlayback)) -> Outcome<()> {
        self.get()?;
        self.0.edit(|editor| editor.change_media_playback("Macro", |own| change(own))).map(drop)
    }
}

fn add_play(library: &mut Library) {
    library.class::<PlaySettings>("PlaySettings", |class| {
        common(class);
        class
            .get("PlayOnEntry As MsoTriState", |_, this| Ok(state(this.get()?.start == MediaStart::Automatically)))
            .set("PlayOnEntry(Value As MsoTriState)", |call, this| {
                let start = if call.flag(0)? { MediaStart::Automatically } else { MediaStart::WhenClicked };
                this.change(|own| own.start = start)
            })
            .get("LoopUntilStopped As MsoTriState", |_, this| Ok(state(this.get()?.is_looped)))
            .set("LoopUntilStopped(Value As MsoTriState)", |call, this| {
                let is_on = call.flag(0)?;
                this.change(|own| own.is_looped = is_on)
            })
            .get("HideWhileNotPlaying As MsoTriState", |_, this| Ok(state(this.get()?.is_hidden)))
            .set("HideWhileNotPlaying(Value As MsoTriState)", |call, this| {
                let is_on = call.flag(0)?;
                this.change(|own| own.is_hidden = is_on)
            })
            .get("RewindMovie As MsoTriState", |_, this| Ok(state(this.get()?.rewinds)))
            .set("RewindMovie(Value As MsoTriState)", |call, this| {
                let is_on = call.flag(0)?;
                this.change(|own| own.rewinds = is_on)
            })
            .get("StopAfterSlides As Long", |_, this| Ok(Value::Long(this.get()?.slides as i32)))
            .set("StopAfterSlides(Value As Long)", |call, this| {
                let slides = u32::try_from(call.long(0)?).map_err(|_| Fault::argument())?;
                this.change(|own| own.slides = slides.clamp(1, MediaPlayback::ALL_SLIDES))
            });
        keep(class, &[("PauseAnimation", "MsoTriState", 0), ("ActionVerb", "String", 0)]);
    });
}

pub(super) fn add(library: &mut Library) {
    add_settings(library);
    add_play(library);
}
