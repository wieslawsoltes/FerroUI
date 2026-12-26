use crate::media::effects::ImmutableCustomEffect;
use crate::platform::IDrawingContextImpl;
use crate::Rect;
use std::sync::OnceLock;

type CustomEffectGraphFn = fn(&mut dyn IDrawingContextImpl, &ImmutableCustomEffect, Rect) -> bool;

static PUSH_HOOK: OnceLock<CustomEffectGraphFn> = OnceLock::new();
static POP_HOOK: OnceLock<CustomEffectGraphFn> = OnceLock::new();

/// Registers the compositor-backed custom effect graph push/pop implementation
/// (installed by `ferroui-base`).
#[doc(hidden)]
pub fn register_custom_effect_graph_painter(push: CustomEffectGraphFn, pop: CustomEffectGraphFn) {
    let _ = PUSH_HOOK.set(push);
    let _ = POP_HOOK.set(pop);
}

/// Pushes the graph of the custom effect `effect` around the content drawn
/// next on `canvas`, over `bounds`. Returns `false` when the effect has no
/// graph or no graph painter is registered.
pub fn push_custom_effect_graph(
    canvas: &mut dyn IDrawingContextImpl,
    effect: &ImmutableCustomEffect,
    bounds: Rect,
) -> bool {
    PUSH_HOOK.get().is_some_and(|push| push(canvas, effect, bounds))
}

/// Pops what [`push_custom_effect_graph`] pushed and draws what the graph
/// draws over the content. Returns `false` when the effect has no graph or no
/// graph painter is registered.
pub fn pop_custom_effect_graph(
    canvas: &mut dyn IDrawingContextImpl,
    effect: &ImmutableCustomEffect,
    bounds: Rect,
) -> bool {
    POP_HOOK.get().is_some_and(|pop| pop(canvas, effect, bounds))
}
