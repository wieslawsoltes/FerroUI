//! Animations of PowerPoint 97 and 2000: each shape has at most one effect that brings it in, with a
//! number for the effect and one for its place in the order.

use super::art::{property, ArtShape, Drawing};
use super::look::text_color;
use super::record::{kind, u16_at, u32_at, u8_at};
use super::source::SheetWriter;
use crate::model::Shape;
use crate::reveal::{Axis, Side};
use crate::timing::{
    AfterAnimation, Effect, EffectClass, EffectOption, Interaction, Iterate, MediaCommand, MediaNode, Preset, Target,
    Timing, Trigger,
};
use crate::transition::TransitionSound;
use ferroui_openxml::{rel, Element};
use std::sync::Arc;

/// The effects are those of a placeholder of the master.
const AS_THE_MASTER: u8 = 0xFE;

/// What a shape says about its effect.
#[derive(Clone, Copy, Debug)]
struct OldEffect {
    id: u32,
    order: i16,
    flags: u32,
    /// In milliseconds.
    delay: u32,
    sound: u32,
    color: u32,
    slides: u16,
    /// Whether the shape comes as one, or the levels whose paragraphs come one by one.
    build: u8,
    effect: u8,
    direction: u8,
    after: u8,
    /// Whether the text comes word by word or letter by letter.
    parts: u8,
}

/// Each of them has two bits.
mod flag {
    pub const IS_REVERSE: u32 = 3;
    pub const IS_AUTOMATIC: u32 = 3 << 2;
    pub const HAS_SOUND: u32 = 3 << 4;
    pub const STOPS_SOUND: u32 = 3 << 6;
    pub const IS_HIDDEN: u32 = 3 << 12;
    pub const HAS_BODY: u32 = 3 << 14;
}

impl OldEffect {
    fn of(art: &ArtShape<'_>) -> Option<Self> {
        let atom = art.client.child(kind::ANIMATION)?.child(kind::ANIMATION_ATOM)?.data;
        Some(Self {
            id: art.id,
            color: u32_at(atom, 0),
            flags: u32_at(atom, 4),
            sound: u32_at(atom, 8),
            delay: u32_at(atom, 12).min(3_600_000),
            order: u16_at(atom, 16) as i16,
            slides: u16_at(atom, 18),
            build: u8_at(atom, 20),
            effect: u8_at(atom, 21),
            direction: u8_at(atom, 22),
            after: u8_at(atom, 23),
            parts: u8_at(atom, 24),
        })
    }

    fn has(&self, flag: u32) -> bool {
        self.flags & flag != 0
    }

    fn trigger(&self) -> Trigger {
        if self.has(flag::IS_AUTOMATIC) {
            Trigger::After
        } else {
            Trigger::Click
        }
    }

    /// The effect of the gallery that is the same.
    fn preset(&self) -> (i32, EffectOption) {
        let direction = self.direction;
        let from = |sides: [Side; 4]| EffectOption::From(sides[usize::from(direction % 4)]);
        let axis =
            |is_horizontal: bool| EffectOption::Axis(if is_horizontal { Axis::Horizontal } else { Axis::Vertical });
        let corner = |from_left, from_top| EffectOption::FromCorner { from_left, from_top };
        // Effects that move say where to, and those of flying where from.
        let origins = [Side::Right, Side::Bottom, Side::Left, Side::Top];
        let places = [Side::Left, Side::Top, Side::Right, Side::Bottom];
        match self.effect {
            // A random one is always the same here.
            1 | 5 => (9, EffectOption::None),
            2 => (3, axis(direction == 1)),
            3 => (5, axis(direction == 0)),
            4 | 7 if direction < 4 => (2, from(origins)),
            4 | 7 => (2, corner(direction % 2 == 1, direction >= 6)),
            6 => (10, EffectOption::None),
            8 => (14, axis(direction == 0)),
            9 => (18, corner(direction % 2 == 1, direction >= 6)),
            10 => (22, from(origins)),
            11 => (4, if direction == 0 { EffectOption::Out } else { EffectOption::In }),
            12 => match direction {
                0..4 => (2, from(places)),
                4..8 => (2, corner(direction % 2 == 0, direction < 6)),
                8..12 => (12, from([Side::Left, Side::Bottom, Side::Right, Side::Top])),
                12..16 => (7, from(places)),
                16 => (23, EffectOption::In),
                17 => (23, EffectOption::InSlightly),
                18 => (23, EffectOption::Out),
                19 => (23, EffectOption::OutSlightly),
                20 => (23, EffectOption::InFromCenter),
                21 => (23, EffectOption::OutFromBottom),
                22 => (17, EffectOption::Axis(Axis::Horizontal)),
                23 => (17, EffectOption::From(Side::Left)),
                24 => (17, EffectOption::From(Side::Top)),
                25 => (17, EffectOption::From(Side::Right)),
                26 => (17, EffectOption::From(Side::Bottom)),
                27 => (19, EffectOption::Axis(Axis::Horizontal)),
                _ => (15, EffectOption::None),
            },
            13 => {
                let line = if direction < 2 { Axis::Horizontal } else { Axis::Vertical };
                (16, EffectOption::Split { line, is_out: direction % 2 == 0 })
            }
            14 => (11, EffectOption::None),
            17 => (8, EffectOption::Out),
            18 => (13, EffectOption::Out),
            19 => (20, EffectOption::None),
            26 => (21, EffectOption::Spokes(direction.clamp(1, 8))),
            27 => (6, EffectOption::Out),
            _ => (1, EffectOption::None),
        }
    }

    /// The effects for the shape and its paragraphs.
    fn effects(&self, shape: &Shape, sound: Option<TransitionSound>) -> Vec<Effect> {
        let (number, option) = self.preset();
        let Some(preset) = Preset::find(EffectClass::Entrance, number) else { return Vec::new() };
        let mut whole = preset.build(&Target::Shape(self.id), Some(option), self.trigger());
        if number == 11 {
            whole.set_duration([500.0, 2_000.0, 5_000.0][usize::from(self.direction.min(2))]);
        }
        whole.delay = f64::from(if self.has(flag::IS_AUTOMATIC) { self.delay } else { 0 });
        if matches!(self.parts, 1 | 2) && shape.text.is_some() {
            let by_letter = self.parts == 2;
            whole.iterate = Some(Iterate { by_letter, interval: 0.1, is_relative: true, is_backward: false });
        }
        whole.set_after_animation(&match self.after {
            1 => text_color(self.color).map_or(AfterAnimation::Nothing, AfterAnimation::Color),
            2 => AfterAnimation::HideAtClick,
            3 => AfterAnimation::Hide,
            _ => AfterAnimation::Nothing,
        });
        whole.sound = sound;
        let text = shape.text.as_ref().filter(|text| !text.is_empty());
        let (2..=6, Some(text)) = (self.build, text) else { return vec![whole] };
        let level = |paragraph: &Arc<ferroui_drawingml::text::Paragraph>| {
            (!paragraph.is_empty()).then(|| paragraph.properties.level() as u8)
        };
        let levels: Vec<Option<u8>> = text.paragraphs.iter().map(level).collect();
        let mut effects = whole.by_paragraph(&levels, self.build - 1, self.has(flag::HAS_BODY) && has_body(shape));
        if self.has(flag::IS_REVERSE) {
            // Each paragraph stays in front of those that come with it.
            let starts = |effect: &Effect| effect.trigger != Trigger::With;
            let first = effects.iter().position(|effect| matches!(effect.target, Target::Paragraphs(..))).unwrap_or(0);
            let paragraphs = effects.split_off(first);
            let groups: Vec<&[Effect]> = paragraphs.chunk_by(|_, next| !starts(next)).collect();
            effects.extend(groups.into_iter().rev().flatten().cloned());
        }
        effects
    }
}

/// Whether the shape shows something without its text.
fn has_body(shape: &Shape) -> bool {
    use ferroui_drawingml::fill::Fill;
    let is_seen = |fill: &Option<Fill>| fill.as_ref().is_some_and(|fill| *fill != Fill::None);
    is_seen(&shape.properties.fill) || shape.properties.line.as_ref().is_some_and(|line| is_seen(&line.fill))
}

/// The animations of a slide from a time when there was no tree of them.
pub(super) fn timing(
    drawing: &Drawing<'_>,
    master: Option<&Drawing<'_>>,
    writer: &mut SheetWriter<'_, '_>,
) -> Option<Element> {
    let mut all = Vec::new();
    collect(&drawing.shapes, master, &mut all);
    all.sort_by_key(|effect: &OldEffect| effect.order);
    let mut timing = Timing::default();
    for old in &all {
        let Some(shape) = writer.sheet.shape(old.id).cloned().filter(|shape| shape.media().is_none()) else { continue };
        if old.build == 0 {
            continue;
        }
        let sound = if old.has(flag::STOPS_SOUND) {
            Some(TransitionSound::Stop)
        } else if old.has(flag::HAS_SOUND) {
            writer.sound(old.sound, rel::AUDIO).map(|(relationship, name)| TransitionSound::Play {
                relationship: relationship.to_string(),
                name,
                is_looped: false,
            })
        } else {
            None
        };
        timing.effects.extend(old.effects(&shape, sound));
    }
    // Sounds and videos play on a click, and some of them before that.
    let mut media = Vec::new();
    writer.sheet.visit(&mut |shape| {
        if let Some(file) = shape.media() {
            media.push((shape.id, file.is_video));
        }
    });
    for (id, is_video) in media {
        let mut node = MediaNode::new(id, is_video);
        if let Some(old) = all.iter().find(|old| old.id == id) {
            node.slides = u32::from(old.slides).clamp(1, 999);
            node.shows_when_stopped = !old.has(flag::IS_HIDDEN);
            if old.has(flag::IS_AUTOMATIC) {
                let place = all.iter().filter(|other| other.order < old.order).map(|other| other.id);
                let before: Vec<u32> = place.collect();
                let after = |effect: &Effect| effect.target.shape().is_some_and(|id| before.contains(&id));
                let at = timing.effects.iter().rposition(after).map_or(0, |at| at + 1);
                let mut play = Effect::media(id, MediaCommand::Play, Trigger::After);
                play.delay = f64::from(old.delay);
                timing.effects.insert(at, play);
            }
        }
        timing.media.push(node);
        let pause = Effect::media(id, MediaCommand::Pause, Trigger::Click);
        timing.interactions.push(Interaction { shape: id, effects: vec![pause] });
    }
    timing.write(&writer.sheet)
}

fn collect(shapes: &[ArtShape<'_>], master: Option<&Drawing<'_>>, all: &mut Vec<OldEffect>) {
    for art in shapes {
        let own = OldEffect::of(art);
        let of_master = || {
            let model = art.properties.get(property::MASTER_SHAPE).and_then(|id| master?.find(id))?;
            Some(OldEffect { id: art.id, ..OldEffect::of(model)? })
        };
        let effect = match own {
            Some(own) if own.build == AS_THE_MASTER => of_master().map(|of_master| OldEffect {
                order: if own.order >= 0 { own.order } else { of_master.order },
                ..of_master
            }),
            own => own,
        };
        all.extend(effect.filter(|effect| effect.build != AS_THE_MASTER));
        collect(&art.children, master, all);
    }
}
