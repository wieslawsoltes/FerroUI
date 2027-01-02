//! Effects of the gallery for the selected shapes.

use super::Editor;
use crate::model::Shape;
use crate::render::LaidShape;
use crate::timing::ChartBuild as B;
use crate::timing::{ChartBuild, Effect, EffectClass, EffectOption, Interaction, Preset, Target, Timing, Trigger};
use crate::transition::TransitionSound;
use ferroui_drawingml::fill::Fill;
use ferroui_openxml::{rel, SmallStr};
use std::rc::Rc;
use std::sync::Arc;

/// In which parts a shape comes with an effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectBuild {
    /// The shape and its text together, or a whole chart or diagram.
    AsOne,
    /// The paragraphs one after the other, those of the first level with a click each.
    Paragraphs,
    /// The parts of a chart one after the other.
    Chart(ChartBuild),
    /// The shapes of a diagram one after the other, those between two nodes with the second one.
    Nodes,
    /// The shapes of a diagram that are on the same level together.
    Levels,
}

impl EffectBuild {
    pub fn name(self) -> &'static str {
        match self {
            Self::AsOne | Self::Chart(ChartBuild::AsOne) => "As One Object",
            Self::Paragraphs => "By Paragraph",
            Self::Chart(ChartBuild::BySeries) => "By Series",
            Self::Chart(ChartBuild::ByCategory) => "By Category",
            Self::Chart(ChartBuild::ByPointInSeries) => "By Element in Series",
            Self::Chart(ChartBuild::ByPointInCategory) => "By Element in Category",
            Self::Nodes => "One by One",
            Self::Levels => "Level at Once",
        }
    }
}

/// What comes after each other in a shape.
struct Animated {
    shape: Arc<Shape>,
    /// The numbers of series and of categories of a chart.
    chart: Option<(u32, u32)>,
    /// The shapes of a diagram: their points, the levels of their nodes, and whether each is the
    /// first one of a node.
    nodes: Vec<(SmallStr, usize, bool)>,
}

impl Animated {
    fn builds(&self) -> Vec<EffectBuild> {
        let mut builds = vec![EffectBuild::AsOne];
        if self.chart.is_some_and(|(series, categories)| series > 0 && categories > 0) {
            let all = [B::BySeries, B::ByCategory, B::ByPointInSeries, B::ByPointInCategory];
            builds.extend(all.map(EffectBuild::Chart));
        } else if !self.nodes.is_empty() {
            builds.extend([EffectBuild::Nodes, EffectBuild::Levels]);
        } else if !paragraphs(&self.shape).is_empty() {
            builds.push(EffectBuild::Paragraphs);
        }
        builds
    }

    /// The effects for the shape. The first one has the trigger.
    fn effects(
        &self,
        preset: &Preset,
        option: Option<EffectOption>,
        trigger: Trigger,
        build: EffectBuild,
    ) -> Vec<Effect> {
        let whole = preset.build(&Target::Shape(self.shape.id), option, trigger);
        let mut effects = match (build, self.chart) {
            (EffectBuild::Chart(build), Some((series, categories))) => {
                whole.by_chart_part(build, series, categories, true)
            }
            (EffectBuild::Paragraphs, _) => return self.paragraph_effects(preset, option, trigger),
            (EffectBuild::Nodes | EffectBuild::Levels, _) if !self.nodes.is_empty() => {
                let mut nodes = self.nodes.clone();
                if build == EffectBuild::Levels {
                    nodes.sort_by_key(|(_, level, _)| *level);
                }
                let points: Vec<SmallStr> = nodes.iter().map(|(point, ..)| point.clone()).collect();
                let mut effects = whole.by_diagram_shape(&points);
                let mut before = None;
                for (effect, (_, level, is_first)) in effects.iter_mut().zip(nodes) {
                    let is_next = if build == EffectBuild::Levels { before != Some(level) } else { is_first };
                    effect.trigger = if is_next { Trigger::Click } else { Trigger::With };
                    before = Some(level);
                }
                effects
            }
            _ => return vec![whole],
        };
        effects[0].trigger = trigger;
        effects
    }

    fn paragraph_effects(&self, preset: &Preset, option: Option<EffectOption>, trigger: Trigger) -> Vec<Effect> {
        let (shape, paragraphs) = (&self.shape, paragraphs(&self.shape));
        if paragraphs.is_empty() {
            return vec![preset.build(&Target::Shape(shape.id), option, trigger)];
        }
        let mut effects = Vec::new();
        if has_body(shape) {
            effects.push(preset.build(&Target::Body(shape.id), option, trigger));
        }
        for (index, is_first_level) in paragraphs {
            let trigger = match (effects.len(), is_first_level) {
                (0, _) => trigger,
                // The first paragraph comes with the shape around it.
                (1, _) if matches!(effects[0].target, Target::Body(_)) => Trigger::With,
                (_, true) => Trigger::Click,
                (_, false) => Trigger::With,
            };
            effects.push(preset.build(&Target::Paragraphs(shape.id, index, index), option, trigger));
        }
        effects
    }
}

/// Whether the shape shows something without its text.
fn has_body(shape: &Shape) -> bool {
    let is_seen = |fill: &Option<Fill>| fill.as_ref().is_some_and(|fill| *fill != Fill::None);
    let properties = &shape.properties;
    shape.style.is_some() || is_seen(&properties.fill) || properties.line.as_ref().is_some_and(|it| is_seen(&it.fill))
}

/// The paragraphs with a text, and whether each is of the first level.
fn paragraphs(shape: &Shape) -> Vec<(u32, bool)> {
    let Some(text) = &shape.text else { return Vec::new() };
    let all = text.paragraphs.iter().enumerate();
    all.filter(|(_, paragraph)| !paragraph.is_empty())
        .map(|(index, paragraph)| (index as u32, paragraph.properties.level() == 0))
        .collect()
}

/// Gives the effects the values that were set before by hand.
fn keep_values(effects: &mut [Effect], old: &Effect) {
    for effect in effects {
        effect.set_duration(old.duration());
        (effect.delay, effect.repeat) = (old.delay, old.repeat);
        (effect.auto_reverse, effect.rewinds) = (old.auto_reverse, old.rewinds);
        (effect.acceleration, effect.deceleration) = (old.acceleration, old.deceleration);
        effect.set_bounce(old.bounce());
        effect.iterate.clone_from(&old.iterate);
        effect.afterwards = old.afterwards.iter().map(|behavior| behavior.with_target(effect.target.clone())).collect();
        effect.sound = old.sound.clone();
    }
}

/// The effects of a shape, to give them to others.
#[derive(Clone, Debug)]
pub struct CopiedEffects(Vec<CopiedEffect>);

#[derive(Clone, Debug)]
struct CopiedEffect {
    /// The first of the effects for the parts of the shape.
    first: Effect,
    build: EffectBuild,
}

impl CopiedEffect {
    /// The effect for another shape, in the same parts if it has them.
    fn effects(&self, animated: &Animated) -> Vec<Effect> {
        let preset = Preset::of(&self.first).filter(|_| self.build != EffectBuild::AsOne);
        let Some(preset) = preset.filter(|_| animated.builds().contains(&self.build)) else {
            return vec![self.first.with_target(Target::Shape(animated.shape.id))];
        };
        let option = preset.options.iter().copied().find(|option| option.subtype() == self.first.subtype);
        let mut effects = animated.effects(preset, option, self.first.trigger, self.build);
        keep_values(&mut effects, &self.first);
        effects
    }
}

/// The parts that the effects are about.
fn build_of<'a>(effects: impl IntoIterator<Item = &'a Effect>) -> Option<EffectBuild> {
    effects.into_iter().find_map(|effect| match &effect.target {
        Target::Paragraphs(..) => Some(EffectBuild::Paragraphs),
        Target::Chart(_, step) => step.build_kind().map(EffectBuild::Chart),
        Target::Diagram(..) => Some(EffectBuild::Nodes),
        _ => None,
    })
}

/// What starts effects that do not come in the order of the slide.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EffectTrigger {
    /// The shape that is clicked, or whose sound or video plays.
    pub shape: u32,
    /// The bookmark of its sound or video; `None` for a click.
    pub bookmark: Option<String>,
}

impl Editor {
    /// The effects of the first selected shape that has some.
    pub fn copy_effects(&self) -> Option<CopiedEffects> {
        let effects = self.selected_effects();
        let source = effects.iter().find(|effect| effect.class != EffectClass::Media)?.target.shape();
        let mut copied: Vec<CopiedEffect> = Vec::new();
        let mut groups = Vec::new();
        for effect in &effects {
            if effect.class == EffectClass::Media || effect.target.shape() != source {
                continue;
            }
            // The parts of a shape have the same effect, one after the other.
            let key = (effect.group, effect.class, effect.preset);
            if groups.contains(&key) && !matches!(effect.target, Target::Shape(_)) {
                continue;
            }
            groups.push(key);
            let same = effects
                .iter()
                .filter(|other| other.target.shape() == source && (other.group, other.class, other.preset) == key);
            let build = build_of(same).unwrap_or(EffectBuild::AsOne);
            let mut first = effect.clone();
            // On another slide there is no relationship with the same name, so it is the part itself.
            if let Some(TransitionSound::Play { relationship, .. }) = &mut first.sound {
                match self.sheet().resolve(relationship) {
                    Some(part) => *relationship = part,
                    None => first.sound = None,
                }
            }
            copied.push(CopiedEffect { first, build });
        }
        Some(CopiedEffects(copied))
    }

    /// Gives the selected shapes the effects of another one in the place of theirs.
    pub fn paste_effects(&mut self, copied: &CopiedEffects) -> bool {
        let shapes = self.animated_shapes();
        if shapes.is_empty() {
            return false;
        }
        self.run("Animation Painter", None, |editor| {
            let mut copied = copied.clone();
            for effect in &mut copied.0 {
                if let Some(TransitionSound::Play { relationship, .. }) = &mut effect.first.sound {
                    let own = editor.change_sheet(|sheet| sheet.relate(rel::AUDIO, relationship).to_string());
                    own.into_iter().for_each(|own| *relationship = own);
                }
            }
            editor.paste_related_effects(&shapes, &copied)
        })
    }

    fn paste_related_effects(&mut self, shapes: &[Animated], copied: &CopiedEffects) -> bool {
        self.change_timing("Animation Painter", |timing| {
            timing.put_effects(shapes, false, |animated, _, group| {
                let mut effects = Vec::new();
                for (index, copied) in copied.0.iter().enumerate() {
                    let mut own = copied.effects(animated);
                    own.iter_mut().for_each(|effect| effect.group = group + index as u32);
                    effects.append(&mut own);
                }
                effects
            });
        })
    }

    /// Gives the selected shapes an effect of the gallery, in the place of those they have or, when
    /// it `adds`, after them. Without a preset the effects go. The content of a slide with more than
    /// one paragraph comes paragraph by paragraph.
    pub fn animate(&mut self, preset: Option<&Preset>, option: Option<EffectOption>, adds: bool) -> bool {
        let shapes = self.animated_shapes();
        if shapes.is_empty() {
            return false;
        }
        let ids: Vec<u32> = shapes.iter().map(|animated| animated.shape.id).collect();
        let Some(preset) = preset else {
            return self.change_timing("Remove Animation", |timing| {
                timing.retain_effects(&|effect| !effect.target.shape().is_some_and(|id| ids.contains(&id)));
            });
        };
        self.change_timing("Animation", |timing| {
            timing.put_effects(&shapes, adds, |animated, is_first, group| {
                let shape = &animated.shape;
                let is_content = shape.placeholder.as_ref().is_some_and(|placeholder| placeholder.kind.is_body());
                let build = match is_content && paragraphs(shape).len() > 1 {
                    true => EffectBuild::Paragraphs,
                    false => EffectBuild::AsOne,
                };
                let trigger = if is_first { Trigger::Click } else { Trigger::With };
                let mut own = animated.effects(preset, option, trigger, build);
                own.iter_mut().for_each(|effect| effect.group = group);
                own
            });
        })
    }

    /// The selected shapes, without those in a group that is selected itself. Shapes of a diagram
    /// stand for all of it.
    fn animated_shapes(&self) -> Vec<Animated> {
        let (laid, sheet) = (self.laid(), self.sheet());
        let all = self.animated_ids().into_iter().filter_map(|id| laid.shape(id));
        let animated = |laid: &Rc<LaidShape>| Animated {
            shape: Arc::clone(&laid.shape),
            chart: self.renderer().chart(laid).map(|chart| {
                let categories = chart.space.series().map(|(_, series)| series.values.values.len()).max();
                (chart.space.series().count() as u32, categories.unwrap_or(0) as u32)
            }),
            nodes: self.diagram_steps(&sheet, &laid.shape),
        };
        all.map(animated).collect()
    }

    /// The identifiers of the selected shapes that can have effects.
    fn animated_ids(&self) -> Vec<u32> {
        let sheet = self.sheet();
        let mut ids: Vec<u32> = Vec::new();
        for laid in self.selected() {
            let path = sheet.path(laid.shape.id);
            let id = path.iter().find(|shape| shape.diagram().is_some()).map_or(laid.shape.id, |frame| frame.id);
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }

    /// The effects of the selected shapes.
    pub fn selected_effects(&self) -> Vec<Effect> {
        let shapes = self.animated_ids();
        let timing = self.timing();
        timing.all().filter(|effect| effect.target.shape().is_some_and(|id| shapes.contains(&id))).cloned().collect()
    }

    /// Changes the effects of the selected shapes.
    pub fn change_effects_of_selected(&mut self, name: &'static str, change: impl Fn(&mut Effect)) -> bool {
        let shapes = self.animated_ids();
        self.change_timing(name, |timing| {
            let main = timing.effects.iter_mut();
            let all = main.chain(timing.interactions.iter_mut().flat_map(|interaction| &mut interaction.effects));
            all.filter(|effect| effect.target.shape().is_some_and(|id| shapes.contains(&id))).for_each(&change);
        })
    }

    /// Takes another variant of the effects that the selected shapes have.
    pub fn set_effect_option(&mut self, option: EffectOption) -> bool {
        self.change_effects_of_selected("Effect Options", |effect| {
            let Some(preset) = Preset::of(effect).filter(|preset| preset.options.contains(&option)) else { return };
            let mut other = preset.build(&effect.target, Some(option), effect.trigger);
            other.group = effect.group;
            keep_values(std::slice::from_mut(&mut other), effect);
            *effect = other;
        })
    }

    /// The parts that the selected shapes have in common for an effect.
    pub fn effect_builds(&self) -> Vec<EffectBuild> {
        let shapes = self.animated_shapes();
        let mut builds = shapes.first().map(Animated::builds).unwrap_or_default();
        builds.retain(|build| shapes.iter().all(|shape| shape.builds().contains(build)));
        builds
    }

    /// In which parts the selected shapes come now.
    pub fn effect_build(&self) -> Option<EffectBuild> {
        let effects = self.selected_effects();
        let build = build_of(&effects);
        if build == Some(EffectBuild::Nodes) {
            let levels = self.animated_shapes().into_iter().next()?.nodes;
            let level = |effect: &Effect| match &effect.target {
                Target::Diagram(_, point) => levels.iter().find(|(own, ..)| own == point).map(|(_, level, _)| *level),
                _ => None,
            };
            let steps: Vec<Option<usize>> =
                effects.iter().filter(|effect| effect.trigger != Trigger::With).map(level).collect();
            let nodes = levels.iter().filter(|(.., is_first)| *is_first).count();
            if steps.len() < nodes && steps.windows(2).all(|pair| pair[0] < pair[1]) {
                return Some(EffectBuild::Levels);
            }
        }
        (!effects.is_empty()).then(|| build.unwrap_or(EffectBuild::AsOne))
    }

    /// Lets the selected shapes come as one, or in parts.
    pub fn set_effect_build(&mut self, build: EffectBuild) -> bool {
        let shapes = self.animated_shapes();
        self.change_timing("Effect Options", |timing| {
            for animated in &shapes {
                let of_shape = |effect: &Effect| effect.target.shape() == Some(animated.shape.id);
                let Some(place) = timing.effects.iter().position(of_shape) else { continue };
                let first = timing.effects[place].clone();
                let Some(preset) = Preset::of(&first) else { continue };
                let option = preset.options.iter().copied().find(|option| option.subtype() == first.subtype);
                // Effects that were added later stay as they are.
                let group = first.group;
                timing.effects.retain(|effect| !of_shape(effect) || effect.group != group);
                let mut effects = animated.effects(preset, option, first.trigger, build);
                keep_values(&mut effects, &first);
                effects.iter_mut().for_each(|effect| effect.group = group);
                let place = place.min(timing.effects.len());
                timing.effects.splice(place..place, effects);
            }
        })
    }

    /// Lets the effects of the selected shapes start with a click on a shape or at a bookmark of its
    /// sound or video, or, with `None`, in the order of the slide.
    pub fn set_effect_trigger(&mut self, trigger: Option<EffectTrigger>) -> bool {
        let selected = self.animated_ids();
        self.change_timing("Trigger", |timing| {
            let is_own = |effect: &Effect| effect.target.shape().is_some_and(|id| selected.contains(&id));
            let mut moved: Vec<Effect> = timing.all().filter(|effect| is_own(effect)).cloned().collect();
            timing.retain_effects(&|effect| !is_own(effect));
            let Some(EffectTrigger { shape, bookmark }) = trigger else { return timing.effects.append(&mut moved) };
            let is_it = |known: &&mut Interaction| known.shape == shape && known.bookmark == bookmark;
            match timing.interactions.iter_mut().find(is_it) {
                Some(interaction) => interaction.effects.append(&mut moved),
                None if moved.is_empty() => {}
                None => timing.interactions.push(Interaction { shape, bookmark, effects: moved }),
            }
        })
    }

    /// What starts the effects of the selected shapes; `None` for the order of the slide.
    pub fn effect_trigger(&self) -> Option<EffectTrigger> {
        let shapes = self.animated_ids();
        let is_own = |effect: &Effect| effect.target.shape().is_some_and(|id| shapes.contains(&id));
        let timing = self.timing();
        let found = timing.interactions.iter().find(|interaction| interaction.effects.iter().any(is_own))?;
        Some(EffectTrigger { shape: found.shape, bookmark: found.bookmark.clone() })
    }
}

impl Timing {
    /// Gives shapes new effects in the place of those they have or, when it `adds`, after all.
    /// `make` gets each shape, whether it is the first one, and the number for its effects.
    fn put_effects(
        &mut self,
        shapes: &[Animated],
        adds: bool,
        mut make: impl FnMut(&Animated, bool, u32) -> Vec<Effect>,
    ) {
        // What plays a sound or a video stays.
        let is_own = |effect: &Effect| {
            let id = effect.target.shape();
            effect.class != EffectClass::Media && shapes.iter().any(|animated| id == Some(animated.shape.id))
        };
        // A new effect has the place of the one before.
        let place = self.effects.iter().position(is_own).filter(|_| !adds).unwrap_or(self.effects.len());
        if !adds {
            self.retain_effects(&|effect| !is_own(effect));
        }
        let mut effects: Vec<Effect> = Vec::new();
        for animated in shapes {
            let group = self.free_group(animated.shape.id);
            let mut own = make(animated, effects.is_empty(), group);
            effects.append(&mut own);
        }
        let place = place.min(self.effects.len());
        self.effects.splice(place..place, effects);
    }

    /// Keeps only some effects, and the interactions that still have one.
    fn retain_effects(&mut self, keep: &dyn Fn(&Effect) -> bool) {
        self.effects.retain(keep);
        self.interactions.retain_mut(|interaction| {
            interaction.effects.retain(keep);
            !interaction.effects.is_empty()
        });
    }
}
