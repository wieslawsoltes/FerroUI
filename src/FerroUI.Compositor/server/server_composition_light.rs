//! The server-side counterparts of the WinUI lights (`AmbientLight`,
//! `DistantLight`, `PointLight`, `SpotLight`) and of
//! `VisualUnorderedCollection`, the light math, and the lighting of the
//! content of the visuals they reach.
//!
//! # How a light is drawn
//!
//! WinUI lights flat visuals that face the viewer (+Z) with diffuse
//! (Lambert) lighting: the colour of a lit point is the colour of the content
//! times the sum, over the lights that reach the visual, of the colour of the
//! light times its intensity, its attenuation and `N.L`, the cosine of the
//! angle between the light and the normal of the visual. A visual that a
//! light reaches is dark where no light shines.
//!
//! Here the render walk asks [`LitContent::begin`] before it draws the own
//! content of a visual. When enabled lights reach the visual, the content is
//! drawn into a multiply layer of the drawing context: each channel of the
//! content is multiplied by the light, the alpha of the content is kept,
//! and a light brighter than 1 brightens the content (up to
//! [`LIGHT_MAP_MAX_SCALE`]); the result is clamped per channel, as WinUI
//! clamps its output. Each visual is lit in its own layer (its children
//! after it, each in theirs), the shadow of a sprite visual is lit with its
//! content, and a layer visual itself is not lit (its children are).
//!
//! # Where the light is evaluated
//!
//! The lights are handed to the drawing context as plain data
//! ([`LightingParameters`](crate::platform::LightingParameters): the
//! ambient and distant lights summed into one constant light, the point and
//! spot lights each with the transform into its space, and the material).
//! A drawing context that evaluates them itself (the Skia backend, with an
//! SkSL port of the math below, on the GPU and on raster surfaces) does so
//! per pixel, at the point of the visual the pixel shows:
//! `IDrawingContextImplWithLayerEffects::push_lighting_multiply_layer` for
//! lit content, `draw_lighting` for the scene lighting effect. Nothing is
//! rasterized or uploaded per frame; a moving light changes uniforms only.
//!
//! Otherwise, and with more than
//! [`LightingParameters::MAX_LIGHTS`](crate::platform::LightingParameters::MAX_LIGHTS)
//! point and spot lights, the light is evaluated here, on the CPU: the
//! factors of `push_multiply_layer` are a light map over the bounds of the
//! content, the summed light sampled every [`LIGHT_MAP_SAMPLE_SPACING`]
//! device pixels (at most [`LIGHT_MAP_MAX_SAMPLES`] per side) and
//! interpolated bilinearly between the samples. The CPU path is the
//! reference the GPU path is tested against; the GPU path is the exact light
//! (within the rounding to 8 bits), the sampled map loses up to a few levels
//! where the light bends sharply (docs/porting/winui-composition.md,
//! section 7). A light that is the same everywhere (ambient and distant
//! lights only) needs no sampling: a map of 2 by 2 samples, and a solid
//! colour for the scene lighting.
//!
//! A drawing context without layer effects keeps the approximation of
//! source-atop blending ([`LightColor::atop_pixel`]): a light map pixel is
//! black with the alpha `1 - m` plus the light `L - m` above it (`m` the
//! smallest channel of the light `L`, clamped to 1), which gives
//! `C * m + (L - m) * alpha(C)`.
//!
//! The lights of a visual are diffuse (Lambert), as WinUI's are; the scene
//! lighting effect (winui-materials.md) adds the specular (Blinn-Phong)
//! lighting of its `SpecularAmount` and `SpecularShine`
//! ([`LightingMaterial`]). A light whose `CoordinateSpace` visual moves
//! draws what it lights again ([`invalidate_lights_with_moved_spaces`]).

use super::{
    impl_server_render_resource, CompositionProperty, IAnimatedServerObject, IServerObject, IServerRenderResource,
    IServerRenderResourceObserver, ServerCompositionVisual, ServerCompositor, ServerLayerVisual, ServerRenderResource,
};
use crate::media::imaging::BitmapBlendingMode;
use crate::media::immutable::ImmutableSolidColorBrush;
use crate::media::{BoxShadows, Color, RenderOptions};
use crate::platform::{
    AlphaFormat, IDrawingContextImpl, LightingParameters, PixelFormats, SharedBitmapImpl,
};
use crate::generated::{
    ServerAmbientLightHooks, ServerAmbientLightProps, ServerCompositionLightHooks, ServerCompositionLightProps,
    ServerDistantLightHooks, ServerDistantLightProps, ServerPointLightHooks, ServerPointLightProps,
    ServerSpotLightHooks, ServerSpotLightProps, ServerVisualUnorderedCollectionHooks,
    ServerVisualUnorderedCollectionProps,
};
use crate::transport::BatchStreamReader;
use crate::{Matrix, PixelSize, Rect, RoundedRect, Vector};
use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::time::Duration;

pub use ferroui_rendering_contracts::rendering::composition::server::{
    distant_light_incidence, point_light_incidence, spot_light_cone, LightAttenuation, LightColor, LightMap,
    LightSource, LightingMaterial, LIGHT_MAP_CELL, LIGHT_MAP_MAX_CELLS, LIGHT_MAP_MAX_SAMPLES, LIGHT_MAP_MAX_SCALE,
    LIGHT_MAP_SAMPLE_SPACING,
};

/// How far up the parent chain a light is looked for: a cycle would loop
/// for ever.
const MAX_LIGHT_DEPTH: usize = 4096;

// --- the visual collection -------------------------------------------------------------

fn no_composition_property(_name: &str) -> Option<&'static CompositionProperty> {
    None
}

/// The server-side counterpart of a
/// [`VisualUnorderedCollection`](crate::VisualUnorderedCollection):
/// a render resource, so a change of the collection invalidates the light
/// that holds it.
pub struct ServerVisualUnorderedCollection {
    base: ServerRenderResource,
    props: ServerVisualUnorderedCollectionProps,
}

impl ServerVisualUnorderedCollection {
    /// Creates the collection, active.
    pub fn new(compositor: &Rc<ServerCompositor>) -> Rc<ServerVisualUnorderedCollection> {
        let collection = Rc::new_cyclic(|this: &Weak<ServerVisualUnorderedCollection>| {
            ServerVisualUnorderedCollection {
                base: ServerRenderResource::new(
                    compositor,
                    this.clone() as Weak<dyn IAnimatedServerObject>,
                    this.clone() as Weak<dyn IServerRenderResource>,
                ),
                props: ServerVisualUnorderedCollectionProps::new(),
            }
        });
        collection.base.object().activate();
        collection
    }

    /// The server-side visuals of the collection.
    pub fn visuals(&self) -> Vec<Rc<ServerCompositionVisual>> {
        self.props
            .list()
            .list()
            .into_iter()
            .filter_map(|visual| visual.into_any_rc().downcast::<ServerCompositionVisual>().ok())
            .collect()
    }

    /// The number of visuals.
    pub fn count(&self) -> usize {
        self.props.list().count()
    }

    /// Whether `visual` is in the collection.
    pub fn contains(&self, visual: &ServerCompositionVisual) -> bool {
        let target = visual as *const ServerCompositionVisual;
        self.props.list().list().iter().any(|item| std::ptr::addr_eq(Rc::as_ptr(item), target))
    }

    pub fn is_disposed(&self) -> bool {
        self.base.is_disposed()
    }

    /// The collection behind an object property, if it is one.
    pub fn of(object: &Option<Rc<dyn IServerObject>>) -> Option<&ServerVisualUnorderedCollection> {
        object.as_ref().and_then(|object| object.as_any().downcast_ref::<ServerVisualUnorderedCollection>())
    }
}

impl_server_render_resource!(ServerVisualUnorderedCollection, base, composition_property: no_composition_property);

impl ServerVisualUnorderedCollectionHooks for ServerVisualUnorderedCollection {}

impl IServerObject for ServerVisualUnorderedCollection {
    fn deserialize_changes_core(&self, reader: &mut BatchStreamReader<'_>, committed_at: Duration) {
        self.props.deserialize_changes_core(self, reader, committed_at);
    }

    fn values_invalidated(&self) {
        self.base.core().invalidated(self);
    }

    fn dispose(&self) {
        self.props.list().clear();
        self.base.core().dispose();
    }

    fn as_render_resource(self: Rc<Self>) -> Option<Rc<dyn IServerRenderResource>> {
        Some(self)
    }

    fn as_animated(self: Rc<Self>) -> Option<Rc<dyn IAnimatedServerObject>> {
        Some(self)
    }

    fn get_props(&self, type_id: TypeId) -> Option<&dyn Any> {
        self.props.find_props(type_id)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

// --- the lights ----------------------------------------------------------------------

/// What every server-side light has: the properties of `CompositionLight`,
/// where it shines from and what it lights.
pub trait IServerCompositionLight {
    /// The properties of `CompositionLight`.
    fn light_props(&self) -> &ServerCompositionLightProps;

    /// The bookkeeping of what the light lit.
    fn light_state(&self) -> &ServerLightState;

    fn is_disposed(&self) -> bool;

    /// The visual whose coordinates the light is in; `None` for the targeted
    /// visual (and for an ambient light, which has no position).
    fn coordinate_space(&self) -> Option<Rc<ServerCompositionVisual>>;

    /// The light in its coordinate space.
    fn source(&self) -> LightSource;

    /// Whether `visual` is lit by the light: in the subtree of a target and
    /// not in the subtree of an exclusion (an exclusion that is also a
    /// target is excluded). The target, if it is.
    fn target_of(&self, visual: &ServerCompositionVisual) -> Option<Rc<ServerCompositionVisual>> {
        let props = self.light_props();
        let (targets, exclusions) = (props.targets(), props.exclusions_from_targets());
        let targets = ServerVisualUnorderedCollection::of(&targets)?;
        if targets.count() == 0 {
            return None;
        }
        let exclusions = ServerVisualUnorderedCollection::of(&exclusions);
        let mut current = visual.weak().upgrade();
        let mut depth = 0;
        while let Some(candidate) = current {
            if exclusions.is_some_and(|exclusions| exclusions.contains(&candidate)) {
                return None;
            }
            if targets.contains(&candidate) {
                return Some(candidate);
            }
            depth += 1;
            if depth > MAX_LIGHT_DEPTH {
                return None;
            }
            current = candidate.parent();
        }
        None
    }
}

/// The transform from the coordinates of `visual` to those of the root of
/// its tree: its own transform and those of its ancestors.
fn to_root(visual: &ServerCompositionVisual) -> Matrix {
    let mut matrix = visual.own_transform().unwrap_or(Matrix::IDENTITY);
    let mut parent = visual.parent();
    let mut depth = 0;
    while let Some(current) = parent {
        if let Some(transform) = current.own_transform() {
            matrix = matrix * transform;
        }
        depth += 1;
        if depth > MAX_LIGHT_DEPTH {
            break;
        }
        parent = current.parent();
    }
    matrix
}

/// The lights that reach `visual`, as a light map in the coordinates of the
/// visual; `None` when no enabled light reaches it.
pub fn light_map_of(visual: &ServerCompositionVisual) -> Option<LightMap> {
    let lights: Vec<_> = visual.compositor()?.live_lights().into_iter().filter(|light| light.light_props().is_enabled()).collect();
    if lights.is_empty() {
        return None;
    }
    let mut map = LightMap::new();
    let mut visual_to_root: Option<Matrix> = None;
    for light in lights {
        let Some(target) = light.target_of(visual) else { continue };
        let space = light.coordinate_space().unwrap_or(target);
        let to_root_of_visual = *visual_to_root.get_or_insert_with(|| to_root(visual));
        // A space that cannot be inverted maps nothing: the light is left out.
        let Some(from_root_to_space) = to_root(&space).try_invert() else { continue };
        map.add(light.source(), to_root_of_visual * from_root_to_space);
    }
    (!map.is_empty()).then_some(map)
}

/// Draws again what the lights whose `CoordinateSpace` visual moved (it, or
/// an ancestor, changed its transform) since the last check light: the
/// position of such a light moved with its space. Called by the composition
/// targets after their update; returns whether a light drew something
/// again, so the target collects the dirty areas once more.
pub fn invalidate_lights_with_moved_spaces(compositor: &ServerCompositor) -> bool {
    let mut invalidated = false;
    for light in compositor.live_lights() {
        let current = light.coordinate_space().map(|space| to_root(&space));
        let state = light.light_state();
        let previous = state.space_transform.replace(current);
        if let (Some(previous), Some(current)) = (previous, current) {
            if previous != current && light.light_props().is_enabled() {
                state.invalidate_lit_visuals(&*light);
                invalidated = true;
            }
        }
    }
    invalidated
}

/// Invalidates the content of `visual` and of its subtree.
fn invalidate_subtree(visual: &Rc<ServerCompositionVisual>) {
    let mut stack = vec![visual.clone()];
    while let Some(current) = stack.pop() {
        current.invalidate_content();
        if let Some(children) = current.children() {
            stack.extend(children.list().iter().cloned());
        }
    }
}

/// Re-renders what a light lights when the light changes: observes the
/// light itself (a render resource), which is invalidated when one of its
/// members changes (an animation included) or its collections change.
struct LightObserver {
    light: Weak<dyn IServerCompositionLight>,
}

impl IServerRenderResourceObserver for LightObserver {
    fn dependency_queued_invalidate(&self, _sender: &dyn IServerRenderResource) {
        if let Some(light) = self.light.upgrade() {
            light.light_state().invalidate_lit_visuals(&*light);
        }
    }
}

/// The bookkeeping of a light: the observer of its changes and the targets
/// it lit, whose subtrees are drawn again when the light changes.
#[derive(Default)]
pub struct ServerLightState {
    observer: RefCell<Option<Rc<dyn IServerRenderResourceObserver>>>,
    lit_targets: RefCell<Vec<Weak<ServerCompositionVisual>>>,
    /// The id of the XAML light the light belongs to and the visual of the
    /// element that holds it: the light lights the XAML brushes targeted by
    /// that id in the subtree of that visual (winui-materials.md).
    xaml_binding: RefCell<Option<(String, Option<Weak<ServerCompositionVisual>>)>>,
    /// The visuals whose brushes the light was offered to by a scene
    /// lighting effect: drawn again when the light changes.
    brush_lit: RefCell<Vec<Weak<ServerCompositionVisual>>>,
    /// The transform from the coordinate space of the light to the root
    /// when it was last checked: a light whose space moved draws what it
    /// lights again ([`invalidate_lights_with_moved_spaces`]).
    space_transform: std::cell::Cell<Option<Matrix>>,
}

/// The XAML part of a light that a batch carries (see
/// `CompositionLight::set_xaml_binding`).
pub(crate) struct XamlLightChanges {
    pub(crate) id: Option<String>,
    pub(crate) scope: Option<super::ServerObjectId>,
}

struct ServerLightHooks {
    begin_lit: fn(&ServerCompositionVisual, &mut dyn IDrawingContextImpl) -> Option<LitContent>,
    end_lit: fn(LitContent, &mut dyn IDrawingContextImpl),
    invalidate_moved: fn(&ServerCompositor) -> bool,
}

static LIGHT_HOOKS: std::sync::OnceLock<ServerLightHooks> = std::sync::OnceLock::new();

#[inline]
fn install_light_hooks() {
    let _ = LIGHT_HOOKS.set(ServerLightHooks {
        begin_lit: LitContent::begin,
        end_lit: LitContent::end,
        invalidate_moved: invalidate_lights_with_moved_spaces,
    });
}

/// Calls [`invalidate_lights_with_moved_spaces`] if any composition light has been attached.
#[inline]
pub(crate) fn try_invalidate_lights_with_moved_spaces(compositor: &ServerCompositor) -> bool {
    LIGHT_HOOKS.get().is_some_and(|hooks| (hooks.invalidate_moved)(compositor))
}

impl ServerLightState {
    /// Registers a new light on this thread and observes its changes.
    fn attach(base: &ServerRenderResource, state: &ServerLightState, light: Weak<dyn IServerCompositionLight>) {
        install_light_hooks();
        let observer: Rc<dyn IServerRenderResourceObserver> = Rc::new(LightObserver { light: light.clone() });
        base.core().add_observer(&observer);
        *state.observer.borrow_mut() = Some(observer);
        if let Some(compositor) = base.object().compositor() {
            compositor.register_light(light);
        }
    }

    /// The id of the XAML light and the visual of the element that holds
    /// it, when the light belongs to a XAML light.
    pub fn xaml_binding(&self) -> Option<(String, Option<Rc<ServerCompositionVisual>>)> {
        self.xaml_binding
            .borrow()
            .as_ref()
            .map(|(id, scope)| (id.clone(), scope.as_ref().and_then(Weak::upgrade)))
    }

    fn set_xaml_binding(&self, id: Option<String>, scope: Option<Rc<ServerCompositionVisual>>) {
        *self.xaml_binding.borrow_mut() = id.map(|id| (id, scope.as_ref().map(Rc::downgrade)));
    }

    /// Records that a scene lighting effect painted in `visual` was offered
    /// the light.
    fn note_brush_lit(&self, visual: &Rc<ServerCompositionVisual>) {
        let mut brush_lit = self.brush_lit.borrow_mut();
        brush_lit.retain(|existing| existing.strong_count() > 0);
        if !brush_lit.iter().any(|existing| std::ptr::eq(existing.as_ptr(), Rc::as_ptr(visual))) {
            brush_lit.push(Rc::downgrade(visual));
        }
    }

    /// The targets the light lit when it last changed.
    pub fn lit_targets(&self) -> Vec<Rc<ServerCompositionVisual>> {
        self.lit_targets.borrow().iter().filter_map(Weak::upgrade).collect()
    }

    /// Draws again the subtrees of the targets the light lit and of those it
    /// lights now (none once it is disposed).
    fn invalidate_lit_visuals(&self, light: &dyn IServerCompositionLight) {
        let current = if light.is_disposed() {
            Vec::new()
        } else {
            let targets = light.light_props().targets();
            ServerVisualUnorderedCollection::of(&targets).map(|targets| targets.visuals()).unwrap_or_default()
        };
        let previous = std::mem::take(&mut *self.lit_targets.borrow_mut());
        for visual in previous.iter().filter_map(Weak::upgrade).chain(current.iter().cloned()) {
            invalidate_subtree(&visual);
        }
        *self.lit_targets.borrow_mut() = current.iter().map(Rc::downgrade).collect();
        // The brushes the light was offered to are drawn again, alone: their
        // visuals, not the subtrees.
        let brush_lit: Vec<_> = self.brush_lit.borrow().iter().filter_map(Weak::upgrade).collect();
        for visual in brush_lit {
            visual.invalidate_content();
        }
    }

    /// The light is disposed: what it lit is drawn without it.
    fn detach(&self) {
        let previous = std::mem::take(&mut *self.lit_targets.borrow_mut());
        for visual in previous.iter().filter_map(Weak::upgrade) {
            invalidate_subtree(&visual);
        }
        for visual in std::mem::take(&mut *self.brush_lit.borrow_mut()).iter().filter_map(Weak::upgrade) {
            visual.invalidate_content();
        }
        self.observer.borrow_mut().take();
    }
}

/// The visual of an object property, as a server visual.
fn visual_of(object: Option<Rc<dyn IServerObject>>) -> Option<Rc<ServerCompositionVisual>> {
    object.and_then(|visual| visual.into_any_rc().downcast::<ServerCompositionVisual>().ok())
}

fn attenuation_of(constant: f32, linear: f32, quadratic: f32, min_cutoff: f32, max_cutoff: f32) -> LightAttenuation {
    LightAttenuation {
        constant: constant as f64,
        linear: linear as f64,
        quadratic: quadratic as f64,
        min_cutoff: min_cutoff as f64,
        max_cutoff: max_cutoff as f64,
    }
}

/// Declares a server-side light class: the struct, its constructor, the
/// render resource contracts, `IServerObject` and
/// [`IServerCompositionLight`] over the coordinate space and the source of
/// its properties.
macro_rules! server_light {
    (
        $(#[$meta:meta])* $name:ident, $props:ident, $hooks:ident,
        coordinate_space: $coordinate_space:expr,
        source: $source:expr $(,)?
    ) => {
        $(#[$meta])*
        pub struct $name {
            base: ServerRenderResource,
            props: $props,
            state: ServerLightState,
        }

        impl $name {
            /// Creates the light, active and registered with its compositor:
            /// the UI-thread light activates its server object when it is
            /// created.
            pub fn new(compositor: &Rc<ServerCompositor>) -> Rc<$name> {
                let light = Rc::new_cyclic(|this: &Weak<$name>| $name {
                    base: ServerRenderResource::new(
                        compositor,
                        this.clone() as Weak<dyn IAnimatedServerObject>,
                        this.clone() as Weak<dyn IServerRenderResource>,
                    ),
                    props: $props::new(),
                    state: ServerLightState::default(),
                });
                light.base.object().activate();
                let weak = Rc::downgrade(&light) as Weak<dyn IServerCompositionLight>;
                ServerLightState::attach(&light.base, &light.state, weak);
                light
            }

            /// The properties of the light.
            pub fn props(&self) -> &$props {
                &self.props
            }

            pub fn is_disposed(&self) -> bool {
                self.base.is_disposed()
            }
        }

        impl_server_render_resource!($name, base, composition_property: $props::get_composition_property);

        impl ServerCompositionLightHooks for $name {}

        impl $hooks for $name {}

        impl IServerCompositionLight for $name {
            fn light_props(&self) -> &ServerCompositionLightProps {
                self.props.base()
            }

            fn light_state(&self) -> &ServerLightState {
                &self.state
            }

            fn is_disposed(&self) -> bool {
                self.base.is_disposed()
            }

            fn coordinate_space(&self) -> Option<Rc<ServerCompositionVisual>> {
                let coordinate_space: fn(&$props) -> Option<Rc<dyn IServerObject>> = $coordinate_space;
                visual_of(coordinate_space(&self.props))
            }

            fn source(&self) -> LightSource {
                let source: fn(&$props) -> LightSource = $source;
                source(&self.props)
            }
        }

        impl IServerObject for $name {
            fn deserialize_changes_core(&self, reader: &mut BatchStreamReader<'_>, committed_at: Duration) {
                self.props.deserialize_changes_core(self, reader, committed_at);
                if let Some(changes) = reader.read_value::<XamlLightChanges>() {
                    let compositor = self.base.compositor();
                    let scope = changes.scope.and_then(|id| compositor.as_ref().and_then(|compositor| compositor.get_object(id)));
                    self.state.set_xaml_binding(changes.id, visual_of(scope));
                    self.base.core().invalidated(self);
                }
            }

            fn values_invalidated(&self) {
                self.base.core().invalidated(self);
            }

            fn dispose(&self) {
                self.state.detach();
                self.base.core().dispose();
            }

            fn as_render_resource(self: Rc<Self>) -> Option<Rc<dyn IServerRenderResource>> {
                Some(self)
            }

            fn as_animated(self: Rc<Self>) -> Option<Rc<dyn IAnimatedServerObject>> {
                Some(self)
            }

            fn get_props(&self, type_id: TypeId) -> Option<&dyn Any> {
                self.props.find_props(type_id)
            }

            fn as_any(&self) -> &dyn Any {
                self
            }

            fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
                self
            }
        }
    };
}

server_light!(
    /// The server-side counterpart of an
    /// [`AmbientLight`](crate::AmbientLight).
    ServerAmbientLight,
    ServerAmbientLightProps,
    ServerAmbientLightHooks,
    coordinate_space: |_props| None,
    source: |props| LightSource::Ambient { color: LightColor::from_color(props.color(), props.intensity() as f64) },
);

server_light!(
    /// The server-side counterpart of a
    /// [`DistantLight`](crate::DistantLight).
    ServerDistantLight,
    ServerDistantLightProps,
    ServerDistantLightHooks,
    coordinate_space: |props| props.coordinate_space(),
    source: |props| LightSource::Distant {
        color: LightColor::from_color(props.color(), props.intensity() as f64),
        direction: props.direction(),
    },
);

server_light!(
    /// The server-side counterpart of a
    /// [`PointLight`](crate::PointLight).
    ServerPointLight,
    ServerPointLightProps,
    ServerPointLightHooks,
    coordinate_space: |props| props.coordinate_space(),
    source: |props| LightSource::Point {
        color: LightColor::from_color(props.color(), props.intensity() as f64),
        position: props.offset(),
        attenuation: attenuation_of(
            props.constant_attenuation(),
            props.linear_attenuation(),
            props.quadratic_attenuation(),
            props.min_attenuation_cutoff(),
            props.max_attenuation_cutoff(),
        ),
    },
);

server_light!(
    /// The server-side counterpart of a
    /// [`SpotLight`](crate::SpotLight).
    ServerSpotLight,
    ServerSpotLightProps,
    ServerSpotLightHooks,
    coordinate_space: |props| props.coordinate_space(),
    source: |props| LightSource::Spot {
        inner_color: LightColor::from_color(props.inner_cone_color(), props.inner_cone_intensity() as f64),
        outer_color: LightColor::from_color(props.outer_cone_color(), props.outer_cone_intensity() as f64),
        position: props.offset(),
        direction: props.direction(),
        inner_cone_angle: props.inner_cone_angle() as f64,
        outer_cone_angle: props.outer_cone_angle() as f64,
        attenuation: attenuation_of(
            props.constant_attenuation(),
            props.linear_attenuation(),
            props.quadratic_attenuation(),
            props.min_attenuation_cutoff(),
            props.max_attenuation_cutoff(),
        ),
    },
);

// --- the lighting of the content of a visual -----------------------------------------

/// The scale of `matrix`: the device pixels per unit along its longer axis.
fn device_scale(matrix: &Matrix) -> f64 {
    let x = (matrix.m11 * matrix.m11 + matrix.m12 * matrix.m12).sqrt();
    let y = (matrix.m21 * matrix.m21 + matrix.m22 * matrix.m22).sqrt();
    x.max(y)
}

/// The lighting of the own content of a visual in the render walk: begun
/// before the content is drawn, ended after it (before the children).
pub struct LitContent {
    kind: LitContentKind,
}

/// How the content of a lit visual is drawn.
enum LitContentKind {
    /// In a multiply layer of the light map.
    Multiplied,
    /// In a layer, under the source-atop light map (a drawing context
    /// without layer effects).
    Atop { bitmap: Arc<SharedBitmapImpl>, rect: Rect, size: PixelSize },
}

impl LitContent {
    /// When enabled lights reach `visual`, pushes the layer the content is
    /// drawn into; `None` (nothing pushed) when no light reaches the visual,
    /// it has no content bounds, the light is full everywhere, or the
    /// visual is a layer visual (whose layer stays open for its children,
    /// which are lit each by itself). Without layer effects, also `None`
    /// when the compositor has no render interface for the bitmap of the map.
    pub fn begin(visual: &ServerCompositionVisual, canvas: &mut dyn IDrawingContextImpl) -> Option<LitContent> {
        if visual.content_as::<ServerLayerVisual>().is_some() {
            return None;
        }
        let map = light_map_of(visual)?;
        let rect = visual.compute_own_content_bounds()?.to_rect();
        if rect.width <= 0.0 || rect.height <= 0.0 {
            return None;
        }
        let size = LightMap::size_for_scale(rect, device_scale(&canvas.transform()));
        if let Some(layers) = canvas.as_drawing_context_impl_with_layer_effects() {
            let lighting = LightingParameters::new(&map, LightingMaterial::VISUAL);
            if lighting.is_uniform() {
                let light = map.uniform_light(&LightingMaterial::VISUAL);
                // Full light everywhere: the layer would change nothing.
                if light.r == 1.0 && light.g == 1.0 && light.b == 1.0 {
                    return None;
                }
            }
            // The light evaluated by the drawing context (on the GPU), or the
            // light map sampled here; a light that is the same everywhere
            // needs the smallest map.
            if layers.evaluates_lighting(&lighting) && layers.push_lighting_multiply_layer(rect, &lighting) {
                return Some(LitContent { kind: LitContentKind::Multiplied });
            }
            let size = if lighting.is_uniform() { PixelSize::new(2, 2) } else { size };
            let factors = map.factors(rect, size, &LightingMaterial::VISUAL)?;
            layers.push_multiply_layer(rect, &factors);
            return Some(LitContent { kind: LitContentKind::Multiplied });
        }
        let pixels = map.pixels(rect, size)?;
        let compositor = visual.compositor()?;
        let bitmap = compositor.render_interface().with_platform_render_interface(|render_interface| {
            render_interface.load_bitmap_from_pixels(
                PixelFormats::RGBA8888,
                AlphaFormat::Premul,
                &pixels,
                size,
                Vector::new(96.0, 96.0),
                size.width * 4,
            )
        })?;
        canvas.push_layer(rect);
        Some(LitContent { kind: LitContentKind::Atop { bitmap, rect, size } })
    }

    /// Lazily calls [`begin`](Self::begin) only if at least one light has been attached.
    #[inline]
    pub(crate) fn try_begin(visual: &ServerCompositionVisual, canvas: &mut dyn IDrawingContextImpl) -> Option<LitContent> {
        LIGHT_HOOKS.get().and_then(|hooks| (hooks.begin_lit)(visual, canvas))
    }

    /// Lazily calls [`end`](Self::end) via the installed light hook.
    #[inline]
    pub(crate) fn try_end(self, canvas: &mut dyn IDrawingContextImpl) {
        if let Some(hooks) = LIGHT_HOOKS.get() {
            (hooks.end_lit)(self, canvas);
        }
    }

    /// Ends the lighting: pops the multiply layer, or draws the light map
    /// over the content and pops the layer.
    pub fn end(self, canvas: &mut dyn IDrawingContextImpl) {
        match self.kind {
            LitContentKind::Multiplied => {
                if let Some(layers) = canvas.as_drawing_context_impl_with_layer_effects() {
                    layers.pop_multiply_layer();
                }
            }
            LitContentKind::Atop { bitmap, rect, size } => {
                canvas.push_render_options(RenderOptions {
                    bitmap_blending_mode: BitmapBlendingMode::SourceAtop,
                    ..RenderOptions::default()
                });
                let source = Rect::new(0.0, 0.0, size.width as f64, size.height as f64);
                canvas.draw_bitmap(&*bitmap, 1.0, source, rect);
                canvas.pop_render_options();
                canvas.pop_layer();
            }
        }
    }
}

// --- scene lighting (winui-materials.md) -----------------------------------------------

/// The unit of the distances of the attenuation of the scene lighting
/// effect, in device independent pixels.
///
/// Deviation (winui-materials.md): WinUI does not say in which unit the
/// attenuation of a light is computed; with the constants of Reveal
/// (constant 2, linear 0.5, a light 256 above the visual) only a unit of a
/// hundred pixels gives the light WinUI shows, so the scene lighting uses
/// it. The lighting of the content of a visual keeps pixels.
pub const SCENE_LIGHTING_DISTANCE_UNIT: f64 = 100.0;

/// The lights a scene lighting effect painted in `visual` receives: the
/// composition lights that target the visual (or an ancestor), and the
/// lights of XAML lights whose id is one of `brush_light_ids` and whose
/// element holds the visual. The light map is in the coordinates of the
/// visual, with the attenuation in units of
/// [`SCENE_LIGHTING_DISTANCE_UNIT`]. Every such light, enabled or not,
/// remembers the visual, which it draws again when it changes.
pub fn scene_light_map(visual: &Rc<ServerCompositionVisual>, brush_light_ids: &[String]) -> LightMap {
    let mut map = LightMap::new();
    let mut visual_to_root: Option<Matrix> = None;
    let Some(compositor) = visual.compositor() else { return map };
    for light in compositor.live_lights() {
        let space = if let Some(target) = light.target_of(visual) {
            light.coordinate_space().unwrap_or(target)
        } else if let Some((id, Some(scope))) = light.light_state().xaml_binding() {
            if !brush_light_ids.iter().any(|existing| *existing == id) || !super::is_self_or_ancestor(&scope, visual) {
                continue;
            }
            light.light_state().note_brush_lit(visual);
            light.coordinate_space().unwrap_or(scope)
        } else {
            continue;
        };
        if !light.light_props().is_enabled() {
            continue;
        }
        let to_root_of_visual = *visual_to_root.get_or_insert_with(|| to_root(visual));
        let Some(from_root_to_space) = to_root(&space).try_invert() else { continue };
        map.add(light.source().with_distance_unit(SCENE_LIGHTING_DISTANCE_UNIT), to_root_of_visual * from_root_to_space);
    }
    map
}

/// Paints the lighting of a scene lighting effect over `rect` (in the
/// coordinates of `canvas`) for the visual being drawn and the XAML brush
/// being painted: an opaque light map, black where no light shines.
pub fn paint_scene_lighting(canvas: &mut dyn IDrawingContextImpl, rect: Rect, material: &LightingMaterial) {
    if rect.width <= 0.0 || rect.height <= 0.0 {
        return;
    }
    let Some(visual) = super::painting_visual() else { return };
    let ids = super::brush_light_ids();
    let map = scene_light_map(&visual, &ids);
    let lighting = LightingParameters::new(&map, *material);
    if lighting.is_uniform() {
        // The same light everywhere (no light, or ambient and distant lights
        // only): a solid colour, the colour of every sample of the map.
        let light = map.uniform_light(material).clamped();
        let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
        let brush = ImmutableSolidColorBrush::new(Color::from_rgb(channel(light.r), channel(light.g), channel(light.b)));
        canvas.draw_rectangle(Some(&brush), None, RoundedRect::from_rect(rect), &BoxShadows::default());
        return;
    }
    // The lights evaluated per pixel by the drawing context (on the GPU).
    if canvas
        .as_drawing_context_impl_with_layer_effects()
        .is_some_and(|layers| layers.evaluates_lighting(&lighting) && layers.draw_lighting(rect, &lighting))
    {
        return;
    }
    // The light map sampled on the CPU, drawn as a bitmap.
    let size = LightMap::size_for_scale(rect, device_scale(&canvas.transform()));
    let pixels = map.scene_pixels(rect, size, material);
    let Some(compositor) = visual.compositor() else { return };
    let bitmap = compositor.render_interface().with_platform_render_interface(|render_interface| {
        render_interface.load_bitmap_from_pixels(
            PixelFormats::RGBA8888,
            AlphaFormat::Premul,
            &pixels,
            size,
            Vector::new(96.0, 96.0),
            size.width * 4,
        )
    });
    if let Some(bitmap) = bitmap {
        let source = Rect::new(0.0, 0.0, size.width as f64, size.height as f64);
        canvas.draw_bitmap(&*bitmap, 1.0, source, rect);
    }
}
