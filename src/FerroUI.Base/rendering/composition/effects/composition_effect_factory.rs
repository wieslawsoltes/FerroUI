//! `CompositionEffectFactory` and the factories of the effect and backdrop
//! brushes (`Compositor.CreateEffectFactory`, `CreateBackdropBrush` of
//! `Microsoft.UI.Composition`, phase 6).

use super::{CompositionEffectFactoryError, CompositionEffectFactoryLoadStatus, EffectGraph, GraphicsEffect};
use crate::rendering::composition::{
    CompositionBackdropBrush, CompositionEffectBrush, CompositionHostBackdropBrush, Compositor,
};
use std::rc::Rc;
use std::sync::Arc;

/// Creates the brushes of one effect graph (WinUI
/// `Microsoft.UI.Composition.CompositionEffectFactory`), made by
/// [`Compositor::create_effect_factory`].
///
/// The graph is checked when the factory is made: [`load_status`](Self::load_status)
/// is `Success` when the brushes can draw it. A factory whose effect cannot
/// be loaded still makes brushes, which draw nothing.
///
/// Deviation (winui-composition.md): WinUI throws from `CreateEffectFactory`
/// for an effect it cannot load; here the factory is made and reports the
/// failure through its load status and extended error. The factory is not a
/// composition object (no `Properties`, no animations).
pub struct CompositionEffectFactory {
    compositor: Rc<Compositor>,
    graph: Arc<EffectGraph>,
    load_status: CompositionEffectFactoryLoadStatus,
    extended_error: Option<CompositionEffectFactoryError>,
}

impl CompositionEffectFactory {
    fn new(compositor: Rc<Compositor>, effect: &GraphicsEffect, animatable_properties: &[&str]) -> Rc<Self> {
        let (graph, load_status, extended_error) = match EffectGraph::load(effect, animatable_properties) {
            Ok(graph) => (graph, CompositionEffectFactoryLoadStatus::Success, None),
            Err((status, error)) => (EffectGraph::failed(), status, Some(error)),
        };
        Rc::new(Self { compositor, graph: Arc::new(graph), load_status, extended_error })
    }

    /// The compositor of the factory.
    pub fn compositor(&self) -> &Rc<Compositor> {
        &self.compositor
    }

    /// `CreateBrush`: a brush that draws the effect. Its source parameters
    /// are bound with
    /// [`set_source_parameter`](CompositionEffectBrush::set_source_parameter);
    /// its animatable properties are entries of its `Properties`, set to the
    /// values of the description.
    pub fn create_brush(&self) -> CompositionEffectBrush {
        CompositionEffectBrush::new(&self.compositor, self.graph.clone())
    }

    /// `LoadStatus`: whether the effect was loaded.
    pub fn load_status(&self) -> CompositionEffectFactoryLoadStatus {
        self.load_status
    }

    /// `ExtendedError`: why the effect was not loaded; `None` when it was.
    pub fn extended_error(&self) -> Option<&CompositionEffectFactoryError> {
        self.extended_error.as_ref()
    }
}

impl Compositor {
    /// `CreateEffectFactory(graphicsEffect)`: a factory of brushes that draw
    /// `effect`, without animatable properties.
    pub fn create_effect_factory(&self, effect: impl Into<GraphicsEffect>) -> Rc<CompositionEffectFactory> {
        self.create_effect_factory_with_properties(effect, &[])
    }

    /// `CreateEffectFactory(graphicsEffect, animatableProperties)`: a factory
    /// of brushes that draw `effect`, whose properties named in
    /// `animatable_properties` (`EffectName.PropertyName`, as
    /// `Blur.BlurAmount`) can be changed and animated on the brushes.
    pub fn create_effect_factory_with_properties(
        &self,
        effect: impl Into<GraphicsEffect>,
        animatable_properties: &[&str],
    ) -> Rc<CompositionEffectFactory> {
        CompositionEffectFactory::new(self.this_handle(), &effect.into(), animatable_properties)
    }

    /// `CreateBackdropBrush`: a brush that shows what is behind the visual
    /// that paints it: the compositor draws again what was drawn under the
    /// visual (winui-materials.md, the backdrop).
    pub fn create_backdrop_brush(&self) -> CompositionBackdropBrush {
        CompositionBackdropBrush::new(&self.this_handle())
    }

    /// `CreateHostBackdropBrush`: a brush that shows what is behind the
    /// window (see [`CompositionHostBackdropBrush`]).
    pub fn create_host_backdrop_brush(&self) -> CompositionHostBackdropBrush {
        CompositionHostBackdropBrush::new(&self.this_handle())
    }
}
