//! Effects of the gallery for the selected shapes.

use super::Editor;
use crate::model::Shape;
use crate::timing::{Effect, EffectOption, Interaction, Preset, Target, Timing, Trigger};
use ferroui_drawingml::fill::Fill;

/// In which parts the text of a shape comes with an effect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextBuild {
    /// The shape and its text together.
    AsOne,
    /// The paragraphs one after the other, those of the first level with a click each.
    Paragraphs,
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

/// The effects for a shape. The first one has the trigger.
fn effects_for(
    shape: &Shape,
    preset: &Preset,
    option: Option<EffectOption>,
    trigger: Trigger,
    build: TextBuild,
) -> Vec<Effect> {
    let paragraphs = paragraphs(shape);
    if build == TextBuild::AsOne || paragraphs.is_empty() {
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

/// Gives the effects the values that were set before by hand.
fn keep_values(effects: &mut [Effect], old: &Effect) {
    for effect in effects {
        effect.set_duration(old.duration());
        (effect.delay, effect.repeat) = (old.delay, old.repeat);
        (effect.auto_reverse, effect.rewinds) = (old.auto_reverse, old.rewinds);
        effect.iterate.clone_from(&old.iterate);
        effect.afterwards = old.afterwards.clone();
    }
}

impl Editor {
    /// Gives the selected shapes an effect of the gallery, in the place of those they have or, when
    /// it `adds`, after them. Without a preset the effects go. The content of a slide with more than
    /// one paragraph comes paragraph by paragraph.
    pub fn animate(&mut self, preset: Option<&Preset>, option: Option<EffectOption>, adds: bool) -> bool {
        let shapes = self.animated_shapes();
        if shapes.is_empty() {
            return false;
        }
        let ids: Vec<u32> = shapes.iter().map(|shape| shape.id).collect();
        let Some(preset) = preset else {
            return self.change_timing("Remove Animation", |timing| {
                timing.retain_effects(&|effect| !effect.target.shape().is_some_and(|id| ids.contains(&id)));
            });
        };
        self.change_timing("Animation", |timing| {
            let is_own = |effect: &Effect| effect.target.shape().is_some_and(|id| ids.contains(&id));
            // A new effect has the place of the one before.
            let place = timing.effects.iter().position(is_own).filter(|_| !adds).unwrap_or(timing.effects.len());
            if !adds {
                timing.retain_effects(&|effect| !is_own(effect));
            }
            let mut effects: Vec<Effect> = Vec::new();
            for shape in &shapes {
                let is_content = shape.placeholder.as_ref().is_some_and(|placeholder| placeholder.kind.is_body());
                let build = match is_content && paragraphs(shape).len() > 1 {
                    true => TextBuild::Paragraphs,
                    false => TextBuild::AsOne,
                };
                let trigger = if effects.is_empty() { Trigger::Click } else { Trigger::With };
                let group = timing.free_group(shape.id);
                let mut own = effects_for(shape, preset, option, trigger, build);
                own.iter_mut().for_each(|effect| effect.group = group);
                effects.append(&mut own);
            }
            let place = place.min(timing.effects.len());
            timing.effects.splice(place..place, effects);
        })
    }

    /// The selected shapes, without those in a group that is selected itself.
    fn animated_shapes(&self) -> Vec<std::sync::Arc<Shape>> {
        self.selected().iter().map(|laid| std::sync::Arc::clone(&laid.shape)).collect()
    }

    /// The effects of the selected shapes.
    pub fn selected_effects(&self) -> Vec<Effect> {
        let shapes = &self.selection().shapes;
        let timing = self.timing();
        timing.all().filter(|effect| effect.target.shape().is_some_and(|id| shapes.contains(&id))).cloned().collect()
    }

    /// Changes the effects of the selected shapes.
    pub fn change_effects_of_selected(&mut self, name: &'static str, change: impl Fn(&mut Effect)) -> bool {
        let shapes = self.selection().shapes.clone();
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

    /// In which parts the text of the selected shape comes; `None` when it has no effect.
    pub fn text_build(&self) -> Option<TextBuild> {
        let effects = self.selected_effects();
        let is_part = |effect: &Effect| matches!(effect.target, Target::Paragraphs(..));
        (!effects.is_empty()).then(|| match effects.iter().any(is_part) {
            true => TextBuild::Paragraphs,
            false => TextBuild::AsOne,
        })
    }

    /// Lets the text of the selected shapes come as one, or paragraph by paragraph.
    pub fn set_text_build(&mut self, build: TextBuild) -> bool {
        let shapes = self.animated_shapes();
        self.change_timing("Effect Options", |timing| {
            for shape in &shapes {
                let of_shape = |effect: &Effect| effect.target.shape() == Some(shape.id);
                let Some(place) = timing.effects.iter().position(of_shape) else { continue };
                let first = timing.effects[place].clone();
                let Some(preset) = Preset::of(&first) else { continue };
                let option = preset.options.iter().copied().find(|option| option.subtype() == first.subtype);
                // Effects that were added later stay as they are.
                let group = first.group;
                timing.effects.retain(|effect| !of_shape(effect) || effect.group != group);
                let mut effects = effects_for(shape, preset, option, first.trigger, build);
                keep_values(&mut effects, &first);
                effects.iter_mut().for_each(|effect| effect.group = group);
                let place = place.min(timing.effects.len());
                timing.effects.splice(place..place, effects);
            }
        })
    }

    /// Lets the effects of the selected shapes start with a click on a shape, or, with `None`, in
    /// the order of the slide.
    pub fn set_effect_trigger(&mut self, shape: Option<u32>) -> bool {
        let selected = self.selection().shapes.clone();
        self.change_timing("Trigger", |timing| {
            let is_own = |effect: &Effect| effect.target.shape().is_some_and(|id| selected.contains(&id));
            let mut moved: Vec<Effect> = timing.all().filter(|effect| is_own(effect)).cloned().collect();
            timing.retain_effects(&|effect| !is_own(effect));
            let Some(shape) = shape else { return timing.effects.append(&mut moved) };
            match timing.interactions.iter_mut().find(|interaction| interaction.shape == shape) {
                Some(interaction) => interaction.effects.append(&mut moved),
                None if moved.is_empty() => {}
                None => timing.interactions.push(Interaction { shape, effects: moved }),
            }
        })
    }

    /// The shape whose click starts the effects of the selected shapes.
    pub fn effect_trigger(&self) -> Option<u32> {
        let shapes = &self.selection().shapes;
        let is_own = |effect: &Effect| effect.target.shape().is_some_and(|id| shapes.contains(&id));
        let timing = self.timing();
        timing.interactions.iter().find(|interaction| interaction.effects.iter().any(is_own)).map(|it| it.shape)
    }
}

impl Timing {
    /// Keeps only some effects, and the interactions that still have one.
    fn retain_effects(&mut self, keep: &dyn Fn(&Effect) -> bool) {
        self.effects.retain(keep);
        self.interactions.retain_mut(|interaction| {
            interaction.effects.retain(keep);
            !interaction.effects.is_empty()
        });
    }
}
