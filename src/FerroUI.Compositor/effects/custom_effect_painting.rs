//! The drawing of the custom effects that are effect graphs (#455, E2; not
//! from upstream): the graph of the type ([`CustomEffect::graph`]) around
//! the content, with the painter of the composition effects, the values of
//! its members read from the snapshot.
//!
//! The render walk pushes the graph of the effect of a visual before its
//! content and pops it after its children, as a layer visual pushes its
//! effect brush around its children: the content is the source parameter
//! `content`. Nothing is compiled or allocated per frame: the graph is
//! loaded once per type, and the drawing context draws each node with the
//! layers and effects it draws the composition effects with (a colour
//! filter of a save layer on Skia; the drop shadow and blur effects), whose
//! programs the backends cache. A frame only changes their parameters.
//!
//! [`CustomEffect::graph`]: crate::media::effects::CustomEffect::graph

use super::{EffectColor, EffectScalar};
use crate::media::effects::custom_effect_graph::CustomEffectGraph;
use crate::media::effects::ImmutableCustomEffect;
use crate::media::Color;
use crate::platform::IDrawingContextImpl;
use crate::brushes::{EffectGraphHost, EffectGraphPainter};
use crate::server::ServerCompositor;
use crate::{Rect, Thickness};
use std::rc::Rc;

/// The values of the members of the graph of a custom effect: those of its
/// snapshot ([`CustomEffect::for_each_graph_value`](crate::media::effects::CustomEffect::for_each_graph_value)).
struct CustomEffectGraphHost<'a> {
    effect: &'a ImmutableCustomEffect,
    graph: &'a CustomEffectGraph,
    compositor: Option<Rc<ServerCompositor>>,
}

impl CustomEffectGraphHost<'_> {
    /// The value of the snapshot for the member `key`, if the member is set
    /// by one.
    fn value(&self, key: Option<&str>) -> Option<crate::media::effects::EffectParameterValue> {
        let name = self.graph.value_name_of(key?)?;
        let mut found = None;
        self.effect.for_each_graph_value(&mut |candidate, value| {
            if found.is_none() && candidate == name {
                found = Some(value);
            }
        });
        found
    }
}

impl EffectGraphHost for CustomEffectGraphHost<'_> {
    fn scalar_value(&self, value: &EffectScalar) -> f64 {
        self.value(value.key.as_deref()).and_then(|current| current.as_float()).unwrap_or(f64::from(value.value))
    }

    fn color_value(&self, value: &EffectColor) -> Color {
        self.value(value.key.as_deref()).and_then(|current| current.as_color()).unwrap_or(value.value)
    }

    fn pixel_compositor(&self) -> Option<Rc<ServerCompositor>> {
        self.compositor.clone()
    }
}

type PushCustomEffectGraphWithFn =
    fn(&mut dyn IDrawingContextImpl, &ImmutableCustomEffect, Rect, Option<Rc<ServerCompositor>>) -> bool;
type PopCustomEffectGraphWithFn =
    fn(&mut dyn IDrawingContextImpl, &ImmutableCustomEffect, Rect, Option<Rc<ServerCompositor>>) -> bool;

struct CustomEffectGraphHooks {
    push_with: PushCustomEffectGraphWithFn,
    pop_with: PopCustomEffectGraphWithFn,
}

static CUSTOM_EFFECT_GRAPH_HOOKS: std::sync::OnceLock<CustomEffectGraphHooks> = std::sync::OnceLock::new();

#[inline]
pub(crate) fn install_custom_effect_graph_hooks() {
    let _ = CUSTOM_EFFECT_GRAPH_HOOKS.set(CustomEffectGraphHooks {
        push_with: push_custom_effect_graph_with,
        pop_with: pop_custom_effect_graph_with,
    });
}

/// Lazily pushes a custom effect graph only if custom effect graph hooks have been installed.
#[inline]
pub fn try_push_custom_effect_graph(canvas: &mut dyn IDrawingContextImpl, effect: &ImmutableCustomEffect, bounds: Rect) -> bool {
    CUSTOM_EFFECT_GRAPH_HOOKS
        .get()
        .is_some_and(|hooks| (hooks.push_with)(canvas, effect, bounds, None))
}

/// Lazily pops a custom effect graph only if custom effect graph hooks have been installed.
#[inline]
pub fn try_pop_custom_effect_graph(canvas: &mut dyn IDrawingContextImpl, effect: &ImmutableCustomEffect, bounds: Rect) -> bool {
    CUSTOM_EFFECT_GRAPH_HOOKS
        .get()
        .is_some_and(|hooks| (hooks.pop_with)(canvas, effect, bounds, None))
}

/// Lazily pushes a custom effect graph for the render walk if custom effect graph hooks have been installed.
#[inline]
pub(crate) fn try_push_custom_effect_graph_with(
    canvas: &mut dyn IDrawingContextImpl,
    effect: &ImmutableCustomEffect,
    bounds: Rect,
    compositor: Option<Rc<ServerCompositor>>,
) -> bool {
    CUSTOM_EFFECT_GRAPH_HOOKS
        .get()
        .is_some_and(|hooks| (hooks.push_with)(canvas, effect, bounds, compositor))
}

/// Lazily pops a custom effect graph for the render walk if custom effect graph hooks have been installed.
#[inline]
pub(crate) fn try_pop_custom_effect_graph_with(
    canvas: &mut dyn IDrawingContextImpl,
    effect: &ImmutableCustomEffect,
    bounds: Rect,
    compositor: Option<Rc<ServerCompositor>>,
) -> bool {
    CUSTOM_EFFECT_GRAPH_HOOKS
        .get()
        .is_some_and(|hooks| (hooks.pop_with)(canvas, effect, bounds, compositor))
}

/// Pushes the graph of the custom effect `effect` around the content drawn next on `canvas`, over `bounds`.
pub fn push_custom_effect_graph(canvas: &mut dyn IDrawingContextImpl, effect: &ImmutableCustomEffect, bounds: Rect) -> bool {
    crate::ensure_compositor_hooks();
    super::install_effect_graph_prewarm_hook();
    push_custom_effect_graph_with(canvas, effect, bounds, None)
}

/// Pops what [`push_custom_effect_graph`] pushed and draws what the graph draws over the content.
pub fn pop_custom_effect_graph(canvas: &mut dyn IDrawingContextImpl, effect: &ImmutableCustomEffect, bounds: Rect) -> bool {
    crate::ensure_compositor_hooks();
    pop_custom_effect_graph_with(canvas, effect, bounds, None)
}

/// Hook implementation registered with `ferroui_rendering_contracts::rendering::composition::effects::push_custom_effect_graph`.
pub(crate) fn push_custom_effect_graph_impl(canvas: &mut dyn IDrawingContextImpl, effect: &ImmutableCustomEffect, bounds: Rect) -> bool {
    push_custom_effect_graph_with(canvas, effect, bounds, None)
}

/// Hook implementation registered with `ferroui_rendering_contracts::rendering::composition::effects::pop_custom_effect_graph`.
pub(crate) fn pop_custom_effect_graph_impl(canvas: &mut dyn IDrawingContextImpl, effect: &ImmutableCustomEffect, bounds: Rect) -> bool {
    pop_custom_effect_graph_with(canvas, effect, bounds, None)
}

/// [`push_custom_effect_graph`] for the render walk: `compositor` draws the
/// operations on pixels a drawing context cannot do itself.
pub(crate) fn push_custom_effect_graph_with(
    canvas: &mut dyn IDrawingContextImpl,
    effect: &ImmutableCustomEffect,
    bounds: Rect,
    compositor: Option<Rc<ServerCompositor>>,
) -> bool {
    let Some(graph) = effect.graph() else { return false };
    let host = CustomEffectGraphHost { effect, graph: &graph, compositor };
    EffectGraphPainter::new(&host).push_around_layer(&graph.graph, canvas, bounds);
    true
}

/// [`pop_custom_effect_graph`] for the render walk.
pub(crate) fn pop_custom_effect_graph_with(
    canvas: &mut dyn IDrawingContextImpl,
    effect: &ImmutableCustomEffect,
    bounds: Rect,
    compositor: Option<Rc<ServerCompositor>>,
) -> bool {
    let Some(graph) = effect.graph() else { return false };
    let host = CustomEffectGraphHost { effect, graph: &graph, compositor };
    EffectGraphPainter::new(&host).pop_around_layer(&graph.graph, canvas, bounds);
    true
}

/// How far the graph of the custom effect `effect` reaches beyond its
/// content (the blurs and shadows around the content), with the values of
/// the snapshot; `None` when the type has no graph.
pub fn custom_effect_graph_padding(effect: &ImmutableCustomEffect) -> Option<Thickness> {
    let graph = effect.graph()?;
    let host = CustomEffectGraphHost { effect, graph: &graph, compositor: None };
    Some(EffectGraphPainter::new(&host).layer_padding(&graph.graph))
}
