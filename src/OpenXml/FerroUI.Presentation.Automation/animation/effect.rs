//! `Effect` with its `Timing`, `EffectParameters` and `EffectInformation`

use super::{behaviors, numbers, timing_of, Sequence, SequenceKey};
use crate::place::SheetPlace;
use crate::powerpoint::failed;
use crate::shapes::Shape;
use crate::transition::{self, SoundEffect, SoundOwner};
use crate::{common, count, host_object, keep, state, text::TextRange, Member, PowerPoint};
use ferroui_drawingml::color::DrawingColor;
use ferroui_openxml::xml::{Element, Node};
use ferroui_openxml::Ns;
use ferroui_presentation::edit::SoundChoice;
use ferroui_presentation::timing::{
    AfterAnimation, BehaviorKind, Effect, EffectClass, EffectOption, Preset, Repeat, Target, Trigger, Value as Aim,
};
use ferroui_presentation::transition::TransitionSound;
use ferroui_visualbasic_host::drawing::{ColorFormat, DrawnObject};
use ferroui_visualbasic_runtime::{Fault, Library, Object, Outcome, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// An effect, which is found again when others are added or removed before it.
#[derive(Clone)]
pub(super) struct EffectPlace {
    pub sheet: SheetPlace,
    key: SequenceKey,
    at: Cell<usize>,
    /// How it is known: what it is for, and its group.
    own: RefCell<(Target, u32)>,
}

impl EffectPlace {
    pub fn new(sheet: &SheetPlace, key: SequenceKey, at: usize, effect: &Effect) -> Self {
        Self { sheet: sheet.clone(), key, at: Cell::new(at), own: RefCell::new((effect.target.clone(), effect.group)) }
    }

    fn is_it(&self, effect: &Effect) -> bool {
        let own = self.own.borrow();
        effect.target == own.0 && effect.group == own.1
    }

    fn find(&self, effects: &[Effect]) -> Outcome<usize> {
        if effects.get(self.at.get()).is_some_and(|effect| self.is_it(effect)) {
            return Ok(self.at.get());
        }
        let found = effects.iter().position(|effect| self.is_it(effect));
        let found = found.ok_or_else(|| failed("Effect (unknown member) : Object does not exist."))?;
        self.at.set(found);
        Ok(found)
    }

    /// Where it is now, from 0.
    fn index(&self) -> Outcome<usize> {
        let timing = timing_of(&self.sheet)?;
        self.find(super::effects_in(&timing, &self.key).map_or(&[], |effects| effects))
    }

    pub fn get(&self) -> Outcome<Effect> {
        let timing = timing_of(&self.sheet)?;
        let effects = super::effects_in(&timing, &self.key).map_or(&[][..], |effects| effects);
        Ok(effects[self.find(effects)?].clone())
    }

    /// Changes the list that it is in. The result is the place where it is then.
    pub fn change_list(&self, change: impl FnOnce(&mut Vec<Effect>, usize) -> Outcome<usize>) -> Outcome<()> {
        let at = super::change_timing(&self.sheet, |timing| {
            let effects = super::effects_mut(timing, &self.key).ok_or_else(|| Fault::error(5))?;
            let at = self.find(effects)?;
            let at = change(effects, at)?;
            if let Some(effect) = effects.get(at) {
                self.own.replace((effect.target.clone(), effect.group));
            }
            Ok(at)
        })?;
        self.at.set(at);
        Ok(())
    }

    pub fn change(&self, change: impl FnOnce(&mut Effect)) -> Outcome<()> {
        self.change_list(|effects, at| {
            change(&mut effects[at]);
            Ok(at)
        })
    }

    pub fn shape(&self) -> Outcome<Shape> {
        let id = self.own.borrow().0.shape().ok_or_else(|| failed("Effect.Shape : This effect is for the slide."))?;
        Ok(Shape::new(&self.sheet, id))
    }

    /// The shape and the group of the effects that came together with it.
    fn family_key(&self) -> (Option<u32>, u32) {
        let own = self.own.borrow();
        (own.0.shape(), own.1)
    }

    /// The effects that came together with it.
    fn family(&self) -> Outcome<Vec<Effect>> {
        let timing = timing_of(&self.sheet)?;
        let effects = super::effects_in(&timing, &self.key).map_or(&[][..], |effects| effects);
        let (shape, group) = self.family_key();
        let is_own = |own: &&Effect| own.target.shape() == shape && own.group == group;
        Ok(effects.iter().filter(is_own).cloned().collect())
    }
}

/// `Effect`
pub(super) struct EffectObject(pub EffectPlace);
host_object!(EffectObject, "Effect", |this, other| {
    this.0.sheet.is(&other.0.sheet) && this.0.index().ok() == other.0.index().ok() && this.0.key == other.0.key
});
/// `Timing`
struct Timing(EffectPlace);
host_object!(Timing, "Timing");
/// `EffectParameters`
struct EffectParameters(EffectPlace);
host_object!(EffectParameters, "EffectParameters");
/// `EffectInformation`
struct EffectInformation(EffectPlace);
host_object!(EffectInformation, "EffectInformation");

impl EffectObject {
    pub fn object(place: EffectPlace) -> Object {
        Object::new(Self(place))
    }
}

impl Member for EffectObject {
    fn app(&self) -> &PowerPoint {
        self.0.sheet.app()
    }

    fn parent(&self) -> Object {
        Sequence::object(&self.0.sheet, self.0.key.clone())
    }
}

macro_rules! of_effect {
    ($($type:ident),*) => {
        $(impl Member for $type {
            fn app(&self) -> &PowerPoint {
                self.0.sheet.app()
            }

            fn parent(&self) -> Object {
                EffectObject::object(self.0.clone())
            }
        })*
    };
}
of_effect!(Timing, EffectParameters, EffectInformation);

pub(super) fn timing(place: &EffectPlace) -> Object {
    Object::new(Timing(place.clone()))
}

/// The number of `MsoAnimTriggerType`.
fn trigger_number(place: &EffectPlace, effect: &Effect) -> i32 {
    match (effect.trigger, &place.key) {
        (Trigger::With, _) => 2,
        (Trigger::After, _) => 3,
        (Trigger::Click, SequenceKey::Interactive(_, Some(_))) => 5,
        (Trigger::Click, SequenceKey::Interactive(..)) => 4,
        (Trigger::Click, _) => 1,
    }
}

/// Makes the effect again with another number or another variant, and keeps its time.
fn rebuild(place: &EffectPlace, preset: &Preset, option: Option<EffectOption>) -> Outcome<()> {
    place.change(|effect| {
        let mut new = preset.build(&effect.target, option, effect.trigger);
        let is_same_kind = (new.class, new.preset) == (effect.class, effect.preset);
        if is_same_kind {
            new.set_duration(effect.duration());
            (new.acceleration, new.deceleration) = (effect.acceleration, effect.deceleration);
        }
        (new.delay, new.repeat, new.group) = (effect.delay, effect.repeat, effect.group);
        (new.auto_reverse, new.rewinds) = (effect.auto_reverse, effect.rewinds);
        (new.iterate, new.sound) = (effect.iterate, effect.sound.clone());
        new.afterwards = effect.afterwards.clone();
        *effect = new;
    })
}

pub(super) fn set_reverse(place: &EffectPlace, is_backward: bool) -> Outcome<()> {
    place.change(|effect| {
        if let Some(iterate) = &mut effect.iterate {
            iterate.is_backward = is_backward;
        }
    })?;
    // The paragraphs themselves come in the other order too.
    let is_own = {
        let (shape, group) = place.family_key();
        move |own: &Effect| {
            own.target.shape() == shape && own.group == group && matches!(own.target, Target::Paragraphs(..))
        }
    };
    place.change_list(|effects, at| {
        let places: Vec<usize> = (0..effects.len()).filter(|at| is_own(&effects[*at])).collect();
        let number = |effect: &Effect| match effect.target {
            Target::Paragraphs(_, first, _) => first,
            _ => 0,
        };
        let mut own: Vec<Effect> = places.iter().map(|at| effects[*at].clone()).collect();
        let triggers: Vec<Trigger> = own.iter().map(|effect| effect.trigger).collect();
        own.sort_by_key(|effect| if is_backward { u32::MAX - number(effect) } else { number(effect) });
        for ((at, mut effect), trigger) in places.into_iter().zip(own).zip(triggers) {
            effect.trigger = trigger;
            effects[at] = effect;
        }
        Ok(at)
    })
}

pub(super) fn set_background(place: &EffectPlace, has_body: bool) -> Outcome<()> {
    let (Some(shape), group) = place.family_key() else { return Ok(()) };
    place.change_list(|effects, at| {
        let is_body = |own: &Effect| own.target == Target::Body(shape) && own.group == group;
        let is_text =
            |own: &Effect| matches!(own.target, Target::Paragraphs(id, ..) if id == shape) && own.group == group;
        let (body, text) = (effects.iter().position(is_body), effects.iter().position(is_text));
        Ok(match (body, text, has_body) {
            (None, Some(text), true) => {
                effects.insert(text, effects[text].with_target(Target::Body(shape)));
                effects[text + 1].trigger = Trigger::With;
                text
            }
            (Some(body), Some(_), false) => {
                let trigger = effects.remove(body).trigger;
                if let Some(text) = effects.iter().position(is_text) {
                    effects[text].trigger = trigger;
                }
                at.min(effects.len().saturating_sub(1))
            }
            _ => at,
        })
    })
}

impl SoundOwner for EffectInformation {
    fn place(&self) -> &SheetPlace {
        &self.0.sheet
    }

    fn parent(&self) -> Object {
        Object::new(Self(self.0.clone()))
    }

    fn sound(&self) -> Outcome<Option<TransitionSound>> {
        Ok(self.0.get()?.sound)
    }

    fn set_sound(&self, sound: &SoundChoice) -> Outcome<()> {
        let at = self.0.index()?;
        if self.0.key != SequenceKey::Main {
            return Err(failed("SoundEffect : Invalid request.  The effect is not in the main sequence."));
        }
        self.0.sheet.with_selected(&[], |editor| editor.set_effect_sound(at, sound)).map(drop)
    }
}

fn add_effect(library: &mut Library) {
    library.class::<EffectObject>("Effect", |class| {
        common(class);
        class
            .get("DisplayName As String", |_, this| {
                let shape = this.0.shape()?;
                let (name, effect) = (shape.get()?.name.to_string(), this.0.get()?);
                Ok(Value::text(match effect.target {
                    Target::Paragraphs(_, first, last) => {
                        let text = TextRange::all(&shape).paragraphs_text(first as usize, last as usize)?;
                        format!("{name}: {}", text.trim_end_matches(['\r', '\u{b}']))
                    }
                    _ => name,
                }))
            })
            .get("EffectType As MsoAnimEffect", |_, this| Ok(Value::Long(numbers::number_of(&this.0.get()?))))
            .set("EffectType(Value As MsoAnimEffect)", |call, this| {
                let number = call.long(0)?;
                let old = this.0.get()?;
                let (class, number) = numbers::preset_of(number).ok_or_else(Fault::argument)?;
                let is_out = old.class == EffectClass::Exit && class == EffectClass::Entrance;
                let preset = Preset::find(if is_out { EffectClass::Exit } else { class }, number);
                rebuild(&this.0, preset.ok_or_else(Fault::argument)?, None)
            })
            .get("Exit As MsoTriState", |_, this| Ok(state(this.0.get()?.class == EffectClass::Exit)))
            .set("Exit(Value As MsoTriState)", |call, this| {
                let (is_out, old) = (call.flag(0)?, this.0.get()?);
                let class = if is_out { EffectClass::Exit } else { EffectClass::Entrance };
                if !matches!(old.class, EffectClass::Entrance | EffectClass::Exit) {
                    return Err(failed("Effect.Exit : Invalid request.  This effect cannot be an exit effect."));
                }
                let option = numbers::option_of(&old).unwrap_or(EffectOption::None);
                let preset = Preset::find(class, old.preset).ok_or_else(Fault::argument)?;
                rebuild(&this.0, preset, Some(option).filter(|option| preset.options.contains(option)))
            })
            .get("Index As Long", |_, this| Ok(count(this.0.index()? + 1)))
            .get("Shape As Shape", |_, this| Ok(Object::new(this.0.shape()?).into()))
            .set_either(["Shape(Value As Shape)", "Shape(Value As Any)"], |call, this| {
                let id = super::shape_of(call, 0)?.id()?;
                this.0.change(|effect| *effect = effect.with_target(Target::Shape(id)))
            })
            .get("Paragraph As Long", |_, this| match this.0.get()?.target {
                Target::Paragraphs(_, first, _) => Ok(count(first as usize + 1)),
                _ => Err(failed("Effect.Paragraph : Invalid request.  This effect is not for a paragraph.")),
            })
            .set("Paragraph(Value As Long)", |call, this| {
                let at = u32::try_from(call.long(0)? - 1).map_err(|_| Fault::argument())?;
                let id = this.0.shape()?.id()?;
                this.0.change(|effect| *effect = effect.with_target(Target::Paragraphs(id, at, at)))
            })
            .get("TextRangeStart As Long", |_, this| Ok(count(text_extent(&this.0)?.0)))
            .get("TextRangeLength As Long", |_, this| Ok(count(text_extent(&this.0)?.1)))
            .get("Timing As Timing", |_, this| Ok(Object::new(Timing(this.0.clone())).into()))
            .get("EffectParameters As EffectParameters", |_, this| {
                Ok(Object::new(EffectParameters(this.0.clone())).into())
            })
            .get("EffectInformation As EffectInformation", |_, this| {
                Ok(Object::new(EffectInformation(this.0.clone())).into())
            })
            .get("Behaviors As AnimationBehaviors", |_, this| Ok(behaviors::all(&this.0).into()))
            .method("Delete", |_, this| {
                super::change_timing(&this.0.sheet, |timing| {
                    let effects = super::effects_mut(timing, &this.0.key).ok_or_else(|| Fault::error(5))?;
                    let at = this.0.find(effects)?;
                    effects.remove(at);
                    Ok(())
                })
            })
            .method("MoveTo(toPos As Long)", |call, this| {
                let to = usize::try_from(call.long(0)? - 1).map_err(|_| Fault::argument())?;
                this.0.change_list(|effects, at| {
                    if to >= effects.len() {
                        return Err(Fault::argument());
                    }
                    let own = effects.remove(at);
                    effects.insert(to, own);
                    Ok(to)
                })
            });
        for (signature, is_after) in [("MoveBefore(Effect As Effect)", false), ("MoveAfter(Effect As Effect)", true)] {
            class.member(ferroui_visualbasic_runtime::CallKind::Method, signature, move |call| {
                let other = call.object(0)?;
                let other = other.downcast::<EffectObject>().ok_or_else(Fault::mismatch)?.0.index()?;
                let this = crate::this::<EffectObject>(call)?;
                this.0.change_list(|effects, at| {
                    let own = effects.remove(at);
                    let other = if other > at { other - 1 } else { other };
                    let to = (other + usize::from(is_after)).min(effects.len());
                    effects.insert(to, own);
                    Ok(to)
                })?;
                Ok(Value::Empty)
            });
        }
    });
}

/// The first character that an effect is for, from 1, and their number.
fn text_extent(place: &EffectPlace) -> Outcome<(usize, usize)> {
    Ok(match place.get()?.target {
        Target::Paragraphs(_, first, last) => {
            TextRange::all(&place.shape()?).paragraphs_extent(first as usize, last as usize)?
        }
        Target::Characters(_, start, end) => (start as usize + 1, (end - start) as usize),
        _ => (0, 0),
    })
}

/// A time as macros have it, in seconds.
fn seconds(time: f64) -> Value {
    Value::Single((time / 1_000.0) as f32)
}

/// How much of the time a movement needs to get going, for `SmoothStart` and `SmoothEnd`.
const SMOOTH: f64 = 0.5;

fn add_timing(library: &mut Library) {
    library.class::<Timing>("Timing", |class| {
        common(class);
        class
            .get("Duration As Single", |_, this| Ok(seconds(this.0.get()?.duration())))
            .set("Duration(Value As Single)", |call, this| {
                let time = transition::time(call)?;
                this.0.change(|effect| effect.set_duration(time.max(1.0)))
            })
            .get("TriggerDelayTime As Single", |_, this| Ok(seconds(this.0.get()?.delay)))
            .set("TriggerDelayTime(Value As Single)", |call, this| {
                let time = transition::time(call)?;
                this.0.change(|effect| effect.delay = time)
            })
            .get("TriggerType As MsoAnimTriggerType", |_, this| {
                Ok(Value::Long(trigger_number(&this.0, &this.0.get()?)))
            })
            .set("TriggerType(Value As MsoAnimTriggerType)", |call, this| {
                let trigger = super::trigger_of(call.long(0)?)?;
                this.0.change(|effect| effect.trigger = trigger)
            })
            .get("TriggerShape As Shape", |_, this| match &this.0.key {
                SequenceKey::Interactive(id, _) => Ok(Object::new(Shape::new(&this.0.sheet, *id)).into()),
                _ => Ok(Value::Object(None)),
            })
            .set_either(["TriggerShape(Value As Shape)", "TriggerShape(Value As Any)"], |call, this| {
                let id = super::shape_of(call, 0)?.id()?;
                let effect = this.0.get()?;
                let sequence = super::Sequence {
                    place: this.0.sheet.clone(),
                    key: std::cell::RefCell::new(SequenceKey::Interactive(id, None)),
                };
                super::change_timing(&this.0.sheet, |timing| {
                    let old = super::effects_mut(timing, &this.0.key).ok_or_else(|| Fault::error(5))?;
                    let at = this.0.find(old)?;
                    old.remove(at);
                    let new = super::effects_mut(timing, &sequence.key.borrow()).ok_or_else(|| Fault::error(5))?;
                    new.push(effect);
                    Ok(())
                })
            })
            .get("TriggerBookmark As String", |_, this| match &this.0.key {
                SequenceKey::Interactive(_, Some(name)) => Ok(Value::text(name)),
                _ => Ok(Value::text("")),
            })
            .get("RepeatCount As Long", |_, this| {
                Ok(Value::Long(match this.0.get()?.repeat {
                    Repeat::Times(times) => times.round() as i32,
                    Repeat::Forever => 9_999,
                }))
            })
            .set("RepeatCount(Value As Long)", |call, this| {
                let times = call.long(0)?;
                let repeat = if times >= 9_999 { Repeat::Forever } else { Repeat::Times(f64::from(times.max(1))) };
                this.0.change(|effect| effect.repeat = repeat)
            })
            .get("AutoReverse As MsoTriState", |_, this| Ok(state(this.0.get()?.auto_reverse)))
            .set("AutoReverse(Value As MsoTriState)", |call, this| {
                let is_on = call.flag(0)?;
                this.0.change(|effect| effect.auto_reverse = is_on)
            })
            .get("RewindAtEnd As MsoTriState", |_, this| Ok(state(this.0.get()?.rewinds)))
            .set("RewindAtEnd(Value As MsoTriState)", |call, this| {
                let is_on = call.flag(0)?;
                this.0.change(|effect| effect.rewinds = is_on)
            });
        add_speed(class);
        keep(class, &[("RepeatDuration", "Single", 0), ("Restart", "MsoAnimEffectRestart", 3)]);
    });
}

/// A part of a duration, from 0 to 1.
fn part(call: &mut ferroui_visualbasic_runtime::Call<'_>) -> Outcome<f64> {
    let value = call.number(0)?;
    if (0.0..=1.0).contains(&value) {
        Ok(value)
    } else {
        Err(Fault::argument())
    }
}

fn add_speed(class: &mut ferroui_visualbasic_runtime::ClassBuilder<'_, Timing>) {
    class
        .get("Accelerate As Single", |_, this| Ok(Value::Single(this.0.get()?.acceleration as f32)))
        .set("Accelerate(Value As Single)", |call, this| {
            let part = part(call)?;
            this.0.change(|own| (own.acceleration, own.deceleration) = (part, own.deceleration.min(1.0 - part)))
        })
        .get("Decelerate As Single", |_, this| Ok(Value::Single(this.0.get()?.deceleration as f32)))
        .set("Decelerate(Value As Single)", |call, this| {
            let part = part(call)?;
            this.0.change(|own| (own.acceleration, own.deceleration) = (own.acceleration.min(1.0 - part), part))
        })
        .get("SmoothStart As MsoTriState", |_, this| Ok(state(this.0.get()?.acceleration > 0.0)))
        .set("SmoothStart(Value As MsoTriState)", |call, this| {
            let part = if call.flag(0)? { SMOOTH } else { 0.0 };
            this.0.change(|own| (own.acceleration, own.deceleration) = (part, own.deceleration.min(1.0 - part)))
        })
        .get("SmoothEnd As MsoTriState", |_, this| Ok(state(this.0.get()?.deceleration > 0.0)))
        .set("SmoothEnd(Value As MsoTriState)", |call, this| {
            let part = if call.flag(0)? { SMOOTH } else { 0.0 };
            this.0.change(|own| (own.acceleration, own.deceleration) = (own.acceleration.min(1.0 - part), part))
        })
        .get("BounceEnd As MsoTriState", |_, this| Ok(state(this.0.get()?.bounce() > 0.0)))
        .set("BounceEnd(Value As MsoTriState)", |call, this| {
            let is_on = call.flag(0)?;
            this.0.change(|own| own.set_bounce(if is_on { own.bounce().max(0.5) } else { 0.0 }))
        })
        .get("BounceEndIntensity As Single", |_, this| Ok(Value::Single(this.0.get()?.bounce() as f32)))
        .set("BounceEndIntensity(Value As Single)", |call, this| {
            let part = part(call)?;
            this.0.change(|own| own.set_bounce(part))
        })
        .get("Speed As Single", |_, _| Ok(Value::Single(1.0)))
        .set("Speed(Value As Single)", |call, this| {
            let speed = call.number(0)?;
            if speed <= 0.0 {
                return Err(Fault::argument());
            }
            this.0.change(|own| own.set_duration(own.duration() / speed))
        });
}

/// Changes the elements of all behaviors of an effect.
fn change_elements(effect: &mut Effect, change: impl Fn(&BehaviorKind, &mut Element)) {
    let new = effect
        .behaviors
        .iter()
        .map(|own| own.changed(|element| change(&own.kind, element)).unwrap_or_else(|| own.clone()));
    effect.behaviors = new.collect::<Vec<_>>().into();
}

/// How far something is turned in degrees, made bigger, or how much is seen of it.
fn amount(effect: &Effect) -> Option<f64> {
    effect.behaviors.iter().find_map(|own| match &own.kind {
        BehaviorKind::Rotate { by } => Some(*by),
        BehaviorKind::Scale { to, .. } => Some(to.0 * 100.0),
        BehaviorKind::Set { property, value: Aim::Number(value) } if property.ends_with("opacity") => Some(1.0 - value),
        _ => None,
    })
}

fn set_amount(effect: &mut Effect, value: f64) {
    change_elements(effect, |kind, element| match kind {
        BehaviorKind::Rotate { .. } => {
            element.set_attr(Ns::NONE, "by", ((value * 60_000.0).round() as i64).to_string())
        }
        BehaviorKind::Scale { .. } => {
            let part = ((value * 1_000.0).round() as i64).to_string();
            element.children.retain(|child| !matches!(child, Node::Element(child) if child.local == "to"));
            let is_by = element.child_local("by").is_some();
            for child in element.elements_mut().filter(|child| child.local == "by") {
                child.set_attr(Ns::NONE, "x", part.clone());
                child.set_attr(Ns::NONE, "y", part.clone());
            }
            if !is_by {
                element.push(Element::new(Ns::P, "by").with_attr("x", part.clone()).with_attr("y", part));
            }
        }
        BehaviorKind::Set { property, .. } if property.ends_with("opacity") => {
            set_aim(element, &(1.0 - value).to_string())
        }
        _ => {}
    });
}

/// Another value that something is set to.
fn set_aim(element: &mut Element, value: &str) {
    for to in element.elements_mut().filter(|child| child.local == "to") {
        for own in to.elements_mut().filter(|own| matches!(&*own.local, "strVal" | "fltVal" | "intVal" | "boolVal")) {
            own.set_attr(Ns::NONE, "val", value.to_owned());
        }
    }
}

/// The text that a property is set to.
fn text_aim(effect: &Effect, name: &str) -> Option<String> {
    effect.behaviors.iter().find_map(|own| match &own.kind {
        BehaviorKind::Set { property, value } if property == name => Some(match value {
            Aim::Number(value) => value.to_string(),
            Aim::Text(text) => text.to_string(),
            _ => return None,
        }),
        _ => None,
    })
}

fn add_parameters(library: &mut Library) {
    library.class::<EffectParameters>("EffectParameters", |class| {
        common(class);
        class
            .get("Direction As MsoAnimDirection", |_, this| {
                Ok(Value::Long(numbers::direction_of(numbers::option_of(&this.0.get()?))))
            })
            .set("Direction(Value As MsoAnimDirection)", |call, this| {
                let (number, effect) = (call.long(0)?, this.0.get()?);
                if number == numbers::direction_of(numbers::option_of(&effect)) {
                    return Ok(());
                }
                let preset = Preset::of(&effect).ok_or_else(|| Fault::error(5))?;
                let option = numbers::option_for(preset, number);
                let option = option
                    .ok_or_else(|| failed("EffectParameters.Direction : Invalid request.  Invalid direction."))?;
                rebuild(&this.0, preset, Some(option))
            })
            .get("Amount As Single", |_, this| Ok(Value::Single(amount(&this.0.get()?).unwrap_or(0.0) as f32)))
            .set("Amount(Value As Single)", |call, this| {
                let value = call.number(0)?;
                this.0.change(|effect| set_amount(effect, value))
            })
            .get("Size As Single", |_, this| {
                let effect = this.0.get()?;
                let size =
                    text_aim(&effect, "style.fontSize").and_then(|size| size.trim_end_matches("pt").parse().ok());
                Ok(Value::Single(size.or_else(|| amount(&effect)).unwrap_or(0.0) as f32))
            })
            .set("Size(Value As Single)", |call, this| {
                let value = call.number(0)?;
                this.0.change(|effect| match text_aim(effect, "style.fontSize") {
                    Some(_) => change_elements(effect, |_, element| set_aim(element, &value.to_string())),
                    None => set_amount(effect, value),
                })
            })
            .get("FontName As String", |_, this| {
                Ok(Value::text(text_aim(&this.0.get()?, "style.fontFamily").unwrap_or_default()))
            })
            .set("FontName(Value As String)", |call, this| {
                let name = call.string(0)?;
                this.0.change(|effect| change_elements(effect, |_, element| set_aim(element, &name)))
            })
            .get("Color2 As ColorFormat", |_, this| {
                let (read, write) = (this.0.clone(), this.0.clone());
                let owner: Rc<dyn DrawnObject> = Rc::new(this.0.shape()?);
                let color = ColorFormat::new(
                    &owner,
                    move |_| Ok(read.get()?.color().cloned()),
                    move |_, color: DrawingColor| write.change(|effect| effect.set_color(&color)),
                );
                Ok(Object::new(color).into())
            });
        keep(class, &[("Relative", "MsoTriState", 0)]);
    });
}

/// How the text of a shape comes, as a number of `MsoAnimateByLevel`.
pub(super) fn level(place: &EffectPlace) -> Outcome<i32> {
    use ferroui_presentation::timing::ChartStep;
    let family = place.family()?;
    let paragraphs: Vec<(u32, Trigger)> = family
        .iter()
        .filter_map(|own| match own.target {
            Target::Paragraphs(_, first, _) => Some((first, own.trigger)),
            _ => None,
        })
        .collect();
    if let Some(step) =
        family.iter().find_map(|own| if let Target::Chart(_, step) = own.target { Some(step) } else { None })
    {
        let parts =
            family.iter().filter_map(|own| if let Target::Chart(_, step) = own.target { Some(step) } else { None });
        let step = parts.into_iter().find(|step| *step != ChartStep::Background).unwrap_or(step);
        return Ok(match step {
            ChartStep::Category(_) => 8,
            ChartStep::Point { by_category: true, .. } => 9,
            ChartStep::Series(_) => 10,
            ChartStep::Point { .. } => 11,
            _ => 7,
        });
    }
    if family.iter().any(|own| matches!(own.target, Target::Diagram(..))) {
        return Ok(14);
    }
    if paragraphs.is_empty() {
        return Ok(0);
    }
    let shape = place.shape()?.get()?;
    let levels = shape.text.as_ref().map_or(&[][..], |text| &text.paragraphs[..]);
    let level = |at: u32| levels.get(at as usize).map_or(0, |own| own.properties.level());
    let first = paragraphs.iter().map(|own| own.0).min();
    let together =
        paragraphs.iter().filter(|own| own.1 == Trigger::With && Some(own.0) != first).map(|own| level(own.0)).min();
    // Each has its own click: as deep as the text goes.
    let deepest = paragraphs.iter().map(|own| level(own.0)).max().unwrap_or(0);
    Ok(together.map_or((deepest as i32 + 2).min(6), |level| level as i32 + 1))
}

/// The number of `MsoAnimAfterEffect`.
pub(super) fn after_number(after: &AfterAnimation) -> i32 {
    match after {
        AfterAnimation::Nothing => 0,
        AfterAnimation::Color(_) => 1,
        AfterAnimation::Hide => 2,
        AfterAnimation::HideAtClick => 3,
    }
}

fn add_information(library: &mut Library) {
    library.class::<EffectInformation>("EffectInformation", |class| {
        common(class);
        class
            .get("AfterEffect As MsoAnimAfterEffect", |_, this| {
                Ok(Value::Long(after_number(&this.0.get()?.after_animation())))
            })
            .get("AnimateBackground As MsoTriState", |_, this| {
                let has_body =
                    this.0.family()?.iter().any(|own| matches!(own.target, Target::Body(_) | Target::Shape(_)));
                Ok(state(has_body))
            })
            .get("AnimateTextInReverse As MsoTriState", |_, this| {
                let paragraphs = this.0.family()?.into_iter().filter_map(|own| match own.target {
                    Target::Paragraphs(_, first, _) => Some(first),
                    _ => None,
                });
                let paragraphs: Vec<u32> = paragraphs.collect();
                let is_backward = this.0.get()?.iterate.is_some_and(|own| own.is_backward);
                Ok(state(is_backward || paragraphs.first() > paragraphs.last()))
            })
            .get("BuildByLevelEffect As MsoAnimateByLevel", |_, this| Ok(Value::Long(level(&this.0)?)))
            .get("TextUnitEffect As MsoAnimTextUnitEffect", |_, this| {
                Ok(Value::Long(this.0.get()?.iterate.map_or(0, |own| if own.by_letter { 1 } else { 2 })))
            })
            .get("Dim As ColorFormat", |_, this| {
                let (read, write) = (this.0.clone(), this.0.clone());
                let owner: Rc<dyn DrawnObject> = Rc::new(this.0.shape()?);
                let color = ColorFormat::new(
                    &owner,
                    move |_| match read.get()?.after_animation() {
                        AfterAnimation::Color(color) => Ok(Some(color)),
                        _ => Ok(None),
                    },
                    move |_, color: DrawingColor| {
                        write.change(|effect| effect.set_after_animation(&AfterAnimation::Color(color.clone())))
                    },
                );
                Ok(Object::new(color).into())
            })
            .get("PlaySettings As PlaySettings", |_, this| Ok(super::settings::play_settings(&this.0.shape()?)?.into()))
            .get("SoundEffect As SoundEffect", |_, this| {
                Ok(Object::new(SoundEffect(Rc::new(EffectInformation(this.0.clone())))).into())
            });
    });
}

pub(super) fn add(library: &mut Library) {
    add_effect(library);
    add_timing(library);
    add_parameters(library);
    add_information(library);
}
