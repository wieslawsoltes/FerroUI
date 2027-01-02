//! `TimeLine` with its sequences and effects.

mod behaviors;
mod effect;
mod numbers;
mod settings;

pub(crate) use settings::settings;

use crate::links::shape_argument as shape_of;
use crate::place::SheetPlace;
use crate::powerpoint::{failed, out_of_range};
use crate::shapes::Shape;
use crate::{common, count, host_object, listed, slides, Member, PowerPoint};
use effect::{EffectObject, EffectPlace};
use ferroui_drawingml::color::DrawingColor;
use ferroui_presentation::edit::EffectBuild;
use ferroui_presentation::timing::{
    AfterAnimation, ChartBuild, Effect, Interaction, Iterate, Preset, Target, Timing, Trigger,
};
use ferroui_visualbasic_runtime::{Call, Fault, Library, Object, Outcome, Value};
use std::cell::RefCell;
use std::sync::Arc;

/// `TimeLine`
struct TimeLine(SheetPlace);
host_object!(TimeLine, "TimeLine");

impl Member for TimeLine {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        slides::sheet_object(&self.0)
    }
}

pub(crate) fn time_line(place: &SheetPlace) -> Object {
    Object::new(TimeLine(place.clone()))
}

/// Which effects belong together.
#[derive(Clone, Debug, PartialEq)]
enum SequenceKey {
    /// Those of the slide, one after the other.
    Main,
    /// Those that a click on a shape starts, or a bookmark of its sound or video.
    Interactive(u32, Option<String>),
    /// One that was added and has no effects yet, so that it is not known what starts them.
    New,
}

/// `Sequence`
struct Sequence {
    place: SheetPlace,
    key: RefCell<SequenceKey>,
}
host_object!(Sequence, "Sequence", |this, other| this.place.is(&other.place) && this.key == other.key);

impl Member for Sequence {
    fn app(&self) -> &PowerPoint {
        self.place.app()
    }

    fn parent(&self) -> Object {
        time_line(&self.place)
    }
}

/// `Sequences`: those that do not start with the slide.
struct Sequences(SheetPlace);
host_object!(Sequences, "Sequences");

impl Member for Sequences {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        time_line(&self.0)
    }
}

fn timing_of(place: &SheetPlace) -> Outcome<Timing> {
    Ok(place.get()?.timing.as_deref().map(Timing::read).unwrap_or_default())
}

fn change_timing<T>(place: &SheetPlace, change: impl FnOnce(&mut Timing) -> Outcome<T>) -> Outcome<T> {
    place.change(|sheet| {
        let mut timing = sheet.timing.as_deref().map(Timing::read).unwrap_or_default();
        let result = change(&mut timing)?;
        timing.interactions.retain(|own| !own.effects.is_empty());
        sheet.timing = timing.write(&*sheet).map(Arc::new);
        Ok(result)
    })?
}

/// The effects of a sequence; `None` where there are none yet.
fn effects_in<'a>(timing: &'a Timing, key: &SequenceKey) -> Option<&'a Vec<Effect>> {
    match key {
        SequenceKey::Main => Some(&timing.effects),
        SequenceKey::Interactive(shape, bookmark) => {
            let own = timing.interactions.iter().find(|own| own.shape == *shape && own.bookmark == *bookmark);
            own.map(|own| &own.effects)
        }
        SequenceKey::New => None,
    }
}

/// The same to change them; the sequence is made where it is not there yet.
fn effects_mut<'a>(timing: &'a mut Timing, key: &SequenceKey) -> Option<&'a mut Vec<Effect>> {
    match key {
        SequenceKey::Main => Some(&mut timing.effects),
        SequenceKey::Interactive(shape, bookmark) => {
            let at = timing.interactions.iter().position(|own| own.shape == *shape && own.bookmark == *bookmark);
            let at = at.unwrap_or_else(|| {
                timing.interactions.push(Interaction {
                    shape: *shape,
                    bookmark: bookmark.clone(),
                    effects: Vec::new(),
                });
                timing.interactions.len() - 1
            });
            Some(&mut timing.interactions[at].effects)
        }
        SequenceKey::New => None,
    }
}

/// How many clicks a slide needs to show everything.
pub(crate) fn clicks(place: &SheetPlace) -> Outcome<usize> {
    Ok(timing_of(place)?.effects.iter().filter(|effect| effect.trigger == Trigger::Click).count())
}

fn trigger_of(number: i32) -> Outcome<Trigger> {
    Ok(match number {
        2 => Trigger::With,
        3 => Trigger::After,
        0 | 1 | 4 | 5 => Trigger::Click,
        _ => return Err(Fault::argument()),
    })
}

/// How text, a chart or a diagram is built for a number of `MsoAnimateByLevel`.
enum Level {
    AsOne,
    /// Each paragraph is an effect; those from this level on come with the one before them.
    Text(u8),
    Build(EffectBuild),
}

fn level_of(number: i32) -> Outcome<Level> {
    let chart = |build| Level::Build(EffectBuild::Chart(build));
    Ok(match number {
        0 | 7 | 12 => Level::AsOne,
        1 => Level::Text(0),
        2..=6 => Level::Text((number - 1) as u8),
        8 => chart(ChartBuild::ByCategory),
        9 => chart(ChartBuild::ByPointInCategory),
        10 => chart(ChartBuild::BySeries),
        11 => chart(ChartBuild::ByPointInSeries),
        15 => Level::Build(EffectBuild::Levels),
        13..=26 => Level::Build(EffectBuild::Nodes),
        _ => return Err(Fault::argument()),
    })
}

/// The levels of the paragraphs of a shape, where an empty one has none, and whether the shape is seen
/// without its text.
fn paragraphs_of(shape: &Shape) -> Outcome<(Vec<Option<u8>>, bool)> {
    let drawing = shape.get()?;
    let text = drawing.text.as_ref();
    let paragraphs = text.map_or(&[][..], |text| &text.paragraphs[..]).iter();
    let levels = paragraphs.map(|own| (!own.is_empty()).then(|| own.properties.level() as u8)).collect();
    let (own, style) = ferroui_visualbasic_host::drawing::DrawnObject::properties(shape)?;
    let is_seen = |fill: Option<&ferroui_drawingml::fill::Fill>| {
        fill.is_some_and(|fill| *fill != ferroui_drawingml::fill::Fill::None)
    };
    let is_line = is_seen(own.line.as_ref().and_then(|line| line.fill.as_ref()));
    Ok((levels, style.is_some() || is_seen(own.fill.as_ref()) || is_line))
}

/// Makes the effect for a number of `MsoAnimEffect`.
fn effect_of(shape: &Shape, number: i32, trigger: Trigger) -> Outcome<Effect> {
    let id = shape.id()?;
    if let Some(command) = numbers::command_of(number) {
        return Ok(Effect::media(id, command, trigger));
    }
    if number == 0 {
        // `msoAnimEffectCustom`
        return Ok(Effect::custom(id, trigger));
    }
    let none = || failed("Sequence.AddEffect : Invalid request.  This effect is not available.");
    let (class, preset) = numbers::preset_of(number).ok_or_else(Fault::argument)?;
    let preset = Preset::find(class, preset).ok_or_else(none)?;
    Ok(preset.build(&Target::Shape(id), None, trigger))
}

impl Sequence {
    fn object(place: &SheetPlace, key: SequenceKey) -> Object {
        Object::new(Self { place: place.clone(), key: RefCell::new(key) })
    }

    fn effects(&self) -> Outcome<Vec<Effect>> {
        Ok(effects_in(&timing_of(&self.place)?, &self.key.borrow()).cloned().unwrap_or_default())
    }

    fn effect(&self, at: usize, effect: &Effect) -> Object {
        EffectObject::object(EffectPlace::new(&self.place, self.key.borrow().clone(), at, effect))
    }

    /// Adds the effects of a shape and gives the object of the first one.
    fn add(&self, shape: &Shape, number: i32, level: i32, trigger: i32, at: Option<usize>) -> Outcome {
        if !shape.place.is(&self.place) {
            return Err(failed("Sequence.AddEffect : Invalid request.  The shape is on another slide."));
        }
        if *self.key.borrow() == SequenceKey::New {
            // Without another shape to click on, it is the shape itself.
            self.key.replace(SequenceKey::Interactive(shape.id()?, None));
        }
        let effect = effect_of(shape, number, trigger_of(trigger)?)?;
        let level = level_of(level)?;
        let (levels, has_body) = paragraphs_of(shape)?;
        let (key, id) = (self.key.borrow().clone(), shape.id()?);
        let at = change_timing(&self.place, |timing| {
            let mut effect = effect;
            effect.group = timing.free_group(id);
            let new = match level {
                Level::Text(together) if levels.iter().any(Option::is_some) => {
                    effect.by_paragraph(&levels, together, has_body)
                }
                _ => vec![effect],
            };
            let effects = effects_mut(timing, &key).ok_or_else(|| Fault::error(5))?;
            let at = at.unwrap_or(effects.len()).min(effects.len());
            effects.splice(at..at, new);
            Ok(at)
        })?;
        if let (Level::Build(build), SequenceKey::Main) = (&level, &key) {
            shape.edit(|editor| editor.set_effect_build(*build))?;
        }
        let effects = self.effects()?;
        let first = effects.get(at).ok_or_else(|| Fault::error(5))?;
        Ok(self.effect(at, first).into())
    }

    /// The place of an argument with an index, from 0; `None` for the end.
    fn index(call: &mut Call<'_>, at: usize, count: usize) -> Outcome<Option<usize>> {
        let index = call.long_or(at, -1)?;
        if index == -1 {
            return Ok(None);
        }
        let place = usize::try_from(index - 1).ok().filter(|place| *place <= count);
        place.map(Some).ok_or_else(|| out_of_range("Sequence", index, count + 1))
    }

    /// Changes effects that came together with one, and gives the object of the first one.
    fn convert(&self, call: &mut Call<'_>, change: impl FnOnce(&mut Call<'_>, &EffectPlace) -> Outcome<()>) -> Outcome {
        let object = call.object(0)?;
        let effect = object.downcast::<EffectObject>().ok_or_else(Fault::mismatch)?;
        change(call, &effect.0)?;
        Ok(object.into())
    }
}

/// A new way in which the text or the parts of an effect come.
fn convert_level(place: &EffectPlace, number: i32) -> Outcome<()> {
    let level = level_of(number)?;
    let shape = place.shape()?;
    match level {
        Level::Build(build) => shape.edit(|editor| editor.set_effect_build(build)).map(drop),
        level => {
            let (levels, has_body) = paragraphs_of(&shape)?;
            let id = shape.id()?;
            place.change_list(|effects, at| {
                let (group, mut whole) = (effects[at].group, effects[at].with_target(Target::Shape(id)));
                whole.trigger = effects[at].trigger;
                let first = effects.iter().position(|own| own.target.shape() == Some(id) && own.group == group);
                let first = first.unwrap_or(at);
                effects.retain(|own| own.target.shape() != Some(id) || own.group != group);
                let new = match level {
                    Level::Text(together) => whole.by_paragraph(&levels, together, has_body),
                    _ => vec![whole],
                };
                effects.splice(first..first, new);
                Ok(first)
            })
        }
    }
}

/// How the words or letters of a text come, for a number of `MsoAnimTextUnitEffect`.
fn unit_of(number: i32, old: Option<Iterate>) -> Outcome<Option<Iterate>> {
    let by_letter = match number {
        0 => return Ok(None),
        1 => true,
        2 => false,
        _ => return Err(Fault::argument()),
    };
    Ok(Some(Iterate {
        by_letter,
        ..old.unwrap_or(Iterate { by_letter, interval: 0.1, is_relative: true, is_backward: false })
    }))
}

/// What happens afterwards, for a number of `MsoAnimAfterEffect`.
fn after_of(number: i32, color: Option<DrawingColor>) -> Outcome<AfterAnimation> {
    Ok(match number {
        0 => AfterAnimation::Nothing,
        1 => AfterAnimation::Color(color.unwrap_or_else(|| DrawingColor::rgb(0xC0_C0C0))),
        2 => AfterAnimation::Hide,
        3 => AfterAnimation::HideAtClick,
        _ => return Err(Fault::argument()),
    })
}

fn add_sequences(library: &mut Library) {
    library.class::<TimeLine>("TimeLine", |class| {
        common(class);
        class
            .get("MainSequence As Sequence", |_, this| Ok(Sequence::object(&this.0, SequenceKey::Main).into()))
            .get("InteractiveSequences As Sequences", |_, this| Ok(Object::new(Sequences(this.0.clone())).into()));
    });
    library.class::<Sequences>("Sequences", |class| {
        fn keys(this: &Sequences) -> Outcome<Vec<SequenceKey>> {
            let all = timing_of(&this.0)?.interactions;
            Ok(all.into_iter().map(|own| SequenceKey::Interactive(own.shape, own.bookmark)).collect())
        }
        common(class);
        class
            .function("Item(Index As Long) As Sequence", |call, this| {
                let (index, keys) = (call.long(0)?, keys(this)?);
                let key = usize::try_from(index - 1).ok().and_then(|at| keys.get(at));
                let key = key.ok_or_else(|| out_of_range("Sequences", index, keys.len()))?;
                Ok(Sequence::object(&this.0, key.clone()).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(keys(this)?.len())))
            .function("Add([Index As Long]) As Sequence", |_, this| {
                Ok(Sequence::object(&this.0, SequenceKey::New).into())
            })
            .items(|_, this| {
                let keys = keys(this)?.into_iter();
                Ok(listed(keys.map(|key| Sequence::object(&this.0, key).into()).collect()))
            });
    });
}

fn add_sequence(library: &mut Library) {
    library.class::<Sequence>("Sequence", |class| {
        common(class);
        class
            .function("Item(Index As Long) As Effect", |call, this| {
                let (index, effects) = (call.long(0)?, this.effects()?);
                let at = usize::try_from(index - 1).ok().filter(|at| *at < effects.len());
                let at = at.ok_or_else(|| out_of_range("Sequence", index, effects.len()))?;
                Ok(this.effect(at, &effects[at]).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.effects()?.len())))
            .items(|_, this| {
                let effects = this.effects()?;
                Ok(listed(effects.iter().enumerate().map(|(at, own)| this.effect(at, own).into()).collect()))
            })
            .function(
                "AddEffect(Shape As Shape, effectId As MsoAnimEffect, [Level As MsoAnimateByLevel], \
                 [trigger As MsoAnimTriggerType = msoAnimTriggerOnPageClick], [Index As Long = -1]) As Effect",
                |call, this| {
                    let (shape, number) = (shape_of(call, 0)?, call.long(1)?);
                    let (level, trigger) = (call.long_or(2, 0)?, call.long_or(3, 1)?);
                    let at = Sequence::index(call, 4, this.effects()?.len())?;
                    this.add(&shape, number, level, trigger, at)
                },
            )
            .function(
                "AddTriggerEffect(pShape As Shape, effectId As MsoAnimEffect, trigger As MsoAnimTriggerType, \
                 pTriggerShape As Shape, [bookmark As String], [Level As MsoAnimateByLevel]) As Effect",
                |call, this| {
                    let (shape, number, trigger) = (shape_of(call, 0)?, call.long(1)?, call.long(2)?);
                    let (start, level) = (shape_of(call, 3)?, call.long_or(5, 0)?);
                    let bookmark = if call.has(4) { Some(call.string(4)?) } else { None };
                    let bookmark = bookmark.filter(|name| !name.is_empty());
                    if *this.key.borrow() == SequenceKey::Main {
                        return Err(failed(
                            "Sequence.AddTriggerEffect : Invalid request.  The main sequence has no trigger.",
                        ));
                    }
                    this.key.replace(SequenceKey::Interactive(start.id()?, bookmark));
                    this.add(&shape, number, level, trigger, None)
                },
            )
            .function("Clone(Effect As Effect, [Index As Long = -1]) As Effect", |call, this| {
                let object = call.object(0)?;
                let source = object.downcast::<EffectObject>().ok_or_else(Fault::mismatch)?.0.get()?;
                let all = this.effects()?.len();
                let at = Sequence::index(call, 1, all)?.unwrap_or(all);
                let key = this.key.borrow().clone();
                change_timing(&this.place, |timing| {
                    let mut copy = source.clone();
                    copy.group = copy.target.shape().map_or(0, |shape| timing.free_group(shape));
                    effects_mut(timing, &key).ok_or_else(|| Fault::error(5))?.insert(at, copy);
                    Ok(())
                })?;
                Ok(this.effect(at, &this.effects()?[at]).into())
            })
            .function("FindFirstAnimationFor(Shape As Shape) As Effect", |call, this| {
                let (id, effects) = (shape_of(call, 0)?.id()?, this.effects()?);
                let at = effects.iter().position(|own| own.target.shape() == Some(id));
                Ok(at.map_or(Value::Object(None), |at| this.effect(at, &effects[at]).into()))
            })
            .function("FindFirstAnimationForClick(Click As Long) As Effect", |call, this| {
                let (click, effects) = (call.long(0)?, this.effects()?);
                let clicks = effects.iter().enumerate().filter(|(_, own)| own.trigger == Trigger::Click);
                let found = usize::try_from(click - 1).ok().and_then(|at| clicks.map(|(at, _)| at).nth(at));
                Ok(found.map_or(Value::Object(None), |at| this.effect(at, &effects[at]).into()))
            });
        add_conversions(class);
    });
}

fn add_conversions(class: &mut ferroui_visualbasic_runtime::ClassBuilder<'_, Sequence>) {
    class
        .function("ConvertToBuildLevel(Effect As Effect, Level As MsoAnimateByLevel) As Effect", |call, this| {
            let level = call.long(1)?;
            this.convert(call, |_, effect| convert_level(effect, level))
        })
        .function(
            "ConvertToAfterEffect(Effect As Effect, After As MsoAnimAfterEffect, [DimColor As Long], \
             [DimSchemeColor As PpColorSchemeIndex]) As Effect",
            |call, this| {
                let after = call.long(1)?;
                let color = call.long_or(2, 0xC0_C0C0)?;
                let color = DrawingColor::rgb(ferroui_visualbasic_host::drawing::rgb_of_number(color));
                let after = after_of(after, Some(color))?;
                this.convert(call, |_, effect| effect.change(|own| own.set_after_animation(&after)))
            },
        )
        .function(
            "ConvertToTextUnitEffect(Effect As Effect, unitEffect As MsoAnimTextUnitEffect) As Effect",
            |call, this| {
                let unit = call.long(1)?;
                this.convert(call, |_, effect| {
                    let new = unit_of(unit, effect.get()?.iterate)?;
                    effect.change(|own| own.iterate = new)
                })
            },
        )
        .function(
            "ConvertToAnimateInReverse(Effect As Effect, animateInReverse As MsoTriState) As Effect",
            |call, this| {
                let is_backward = call.flag(1)?;
                this.convert(call, |_, effect| effect::set_reverse(effect, is_backward))
            },
        )
        .function(
            "ConvertToAnimateBackground(Effect As Effect, AnimateBackground As MsoTriState) As Effect",
            |call, this| {
                let has_body = call.flag(1)?;
                this.convert(call, |_, effect| effect::set_background(effect, has_body))
            },
        );
}

pub(crate) fn add(library: &mut Library) {
    add_sequences(library);
    add_sequence(library);
    effect::add(library);
    behaviors::add(library);
    settings::add(library);
}
