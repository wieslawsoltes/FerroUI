//! The graphs of custom effects (#455, E2; not from upstream): the
//! description of [`CustomEffect::graph`], loaded once per type into the
//! effect graph the composition effects draw, with the same loader and
//! checks as `Compositor::create_effect_factory_with_properties`, and
//! registered for the prewarm of the GPU programs.
//!
//! The cache is process-wide (the render thread loads a type it meets
//! first, the registry loads the registered types on the UI thread) and is
//! keyed by the type of the effect, as a backend finds its factory by
//! [`ImmutableCustomEffect::value_type_id`](super::ImmutableCustomEffect::value_type_id).

use super::custom_effect::CUSTOM_EFFECT_CONTENT;
use super::{CustomEffect, EffectParameterValue};
use crate::logging::{LogEventLevel, Logger};
use crate::rendering::composition::effects::{
    register_effect_graph_prewarm, CompositionEffectFactoryError, EffectGraph, EffectMemberKind, GraphicsEffect,
};
use std::any::TypeId;
use std::sync::{Arc, RwLock};

/// The graph of a custom effect type, loaded.
#[derive(Debug)]
#[doc(hidden)]
pub struct CustomEffectGraph {
    /// The loaded graph, drawn around the content.
    #[doc(hidden)]
    pub graph: Arc<EffectGraph>,
    /// For each value of [`CustomEffect::for_each_graph_value`], in order,
    /// its name and the full name of the member it sets
    /// (`EffectName.PropertyName`).
    #[doc(hidden)]
    pub members: Vec<(&'static str, String)>,
}

impl CustomEffectGraph {
    /// The name of the value that sets the member `key`
    /// (`EffectName.PropertyName`).
    #[doc(hidden)]
    pub fn value_name_of(&self, key: &str) -> Option<&'static str> {
        self.members.iter().find(|(_, member)| member == key).map(|(name, _)| *name)
    }
}

/// What loading the graph of a type gave: `None` for a type without one.
type Loaded = Option<Result<Arc<CustomEffectGraph>, CompositionEffectFactoryError>>;

/// The graphs loaded, by type.
static GRAPHS: RwLock<Vec<(TypeId, Loaded)>> = RwLock::new(Vec::new());

/// The graph of `T`, loaded on the first call for the type; the error of
/// the loader when it does not load (reported once, when it is loaded).
pub(crate) fn load_custom_effect_graph<T: CustomEffect>() -> Loaded {
    graph_of(&EffectType {
        id: TypeId::of::<T>(),
        name: T::NAME,
        graph: T::graph,
        visit_values: |f| CustomEffect::for_each_graph_value(&T::default(), f),
    })
}

/// What loading the graph of an effect needs of its type: the code that loads is compiled once
/// (docs/binary-size.md, section 4.40).
struct EffectType {
    id: TypeId,
    name: &'static str,
    /// [`CustomEffect::graph`].
    graph: fn() -> Option<GraphicsEffect>,
    /// [`CustomEffect::for_each_graph_value`] of the default value.
    visit_values: fn(&mut dyn FnMut(&'static str, EffectParameterValue)),
}

fn graph_of(effect: &EffectType) -> Loaded {
    {
        let graphs = GRAPHS.read().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((_, loaded)) = graphs.iter().find(|(id, _)| *id == effect.id) {
            return loaded.clone();
        }
    }
    // Loaded outside the lock: `graph` and `default` are code of the effect.
    let loaded = load(effect);
    {
        let mut graphs = GRAPHS.write().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((_, existing)) = graphs.iter().find(|(id, _)| *id == effect.id) {
            // Another thread loaded it meanwhile.
            return existing.clone();
        }
        graphs.push((effect.id, loaded.clone()));
    }
    match &loaded {
        Some(Ok(graph)) => register_effect_graph_prewarm(&format!("custom-effect:{}", effect.name), graph.graph.clone()),
        Some(Err(error)) => {
            if let Some(logger) = Logger::try_get(LogEventLevel::Warning, "Visual") {
                logger.log(
                    None,
                    &format!(
                        "The graph of the custom effect {} does not load ({error}); it is drawn as an effect without a graph.",
                        effect.name
                    ),
                );
            }
        }
        None => {}
    }
    loaded
}

/// The kind of member a value sets: a number a scalar, a colour a colour.
fn member_kind(value: &EffectParameterValue) -> Option<EffectMemberKind> {
    match value {
        EffectParameterValue::Float(_) | EffectParameterValue::Int(_) => Some(EffectMemberKind::Scalar),
        EffectParameterValue::Color(_) => Some(EffectMemberKind::Color),
        _ => None,
    }
}

fn load(effect: &EffectType) -> Loaded {
    let description = (effect.graph)()?;
    let mut members: Vec<(&'static str, EffectMemberKind)> = Vec::new();
    let mut invalid = None;
    (effect.visit_values)(&mut |name, value| match member_kind(&value) {
        Some(kind) => members.push((name, kind)),
        None => {
            invalid.get_or_insert(name);
        }
    });
    if let Some(name) = invalid {
        return Some(Err(CompositionEffectFactoryError::InvalidAnimatableProperty(name.to_owned())));
    }
    let (mut graph, keys) = match EffectGraph::load_with_members(&description, &members) {
        Ok(loaded) => loaded,
        Err((_, error)) => return Some(Err(error)),
    };
    // The content is the only source of the graph.
    if let Some(other) = graph.parameters.iter().find(|name| name.as_str() != CUSTOM_EFFECT_CONTENT) {
        return Some(Err(CompositionEffectFactoryError::MissingSource {
            effect: "CompositionEffectSourceParameter",
            name: other.clone(),
        }));
    }
    graph.around_content = true;
    let members = members.iter().map(|(name, _)| *name).zip(keys).collect();
    Some(Ok(Arc::new(CustomEffectGraph { graph: Arc::new(graph), members })))
}
