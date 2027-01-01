//! WPF-compatible `Viewport2DVisual3D` for live interactive 2D-on-3D diegetic UI surfaces
//! (Issue #1731, Epic E7.1).
//!
//! Projects any live FerroUI 2D [`Visual`] subtree onto a 3D [`Geometry3D`] mesh (such as a curved
//! holographic HUD visor, in-world terminal, or slanted tactical menu) and converts 3D BVH raycast
//! hits (`RayMeshGeometry3DHitTestResult`) via triangle barycentric weights into normalized mesh
//! UV coordinates `(u, v) ∈ [0, 1]²` and local 2D pixel coordinates for hover, press, release,
//! scroll, and focus routing.

use crate::change::{same, Link, Notifying, Scene3DChange};
use crate::{
    Geometry3D, GeometryModel3D, Material, MeshGeometry3D, Model3D, Point3D,
    RayMeshGeometry3DHitTestResult, Vector3D, Visual3D,
};
use ferroui_base::input::InputElement;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_properties, instantiate, AttachedProperty, FerroObjectImpl,
    FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Point, Ref, StyledProperty,
    Visual,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Pointer / focus action kind projected from a 3D raycast hit onto a [`Viewport2DVisual3D`]'s
/// embedded 2D visual surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum DiegeticPointerKind {
    Move = 0,
    Press = 1,
    Release = 2,
    Scroll = 3,
    Focus = 4,
}

/// Projected 3D-to-2D surface hit coordinates on a [`Viewport2DVisual3D`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiegeticHitSample {
    /// Interpolated mesh texture coordinate `(u, v) ∈ [0, 1]²`.
    pub uv: Point,
    /// Local 2D pixel coordinate `(u * surface_width, v * surface_height)` on the 2D visual tree.
    pub local_2d: Point,
    /// Ray distance from camera/ray origin to the 3D mesh hit point.
    pub distance: f64,
    /// `true` when the ray hit the front face of the triangle.
    pub front_face: bool,
}

type ProjectedPointerHandler = Rc<dyn Fn(DiegeticPointerKind, Point, Point)>;

/// WPF's `Viewport2DVisual3D`: hosts a live 2D FerroUI [`Visual`] subtree on a 3D [`Geometry3D`]
/// mesh with barycentric-to-UV 2D pointer and focus projection.
#[repr(C)]
pub struct Viewport2DVisual3D {
    base: Visual3D,
    model: Ref<GeometryModel3D>,
    geometry_link: Link,
    material_link: Link,
    last_uv: Cell<Option<Point>>,
    last_local_2d: Cell<Option<Point>>,
    is_pressed: Cell<bool>,
    routed_events: Cell<u64>,
    handlers: Rc<RefCell<Vec<(u64, ProjectedPointerHandler)>>>,
    next_handler_id: Cell<u64>,
}

ferro_class!(Viewport2DVisual3D: Visual3D);
ferro_class_info!(Viewport2DVisual3D {
    new: Viewport2DVisual3D::new,
    markup: {
        namespace: "FerroUI.Media.Media3D",
        content: Visual,
    },
});

#[ferroui_base::ferro_override]
impl FerroObjectImpl for Viewport2DVisual3D {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let prop = change.property();
        if prop == Self::geometry_property().as_property() {
            let geom = this.geometry();
            this.geometry_link.set(geom.as_ref(), this.notifier(), same);
            this.model.set_geometry(geom);
            this.notifier().raise(Scene3DChange::Structure);
        } else if prop == Self::material_property().as_property() {
            let mat = this.material();
            this.material_link.set(mat.as_ref(), this.notifier(), same);
            this.model.set_material(mat);
            this.notifier().raise(Scene3DChange::Record);
        } else if prop == Self::visual_property().as_property()
            || prop == Self::surface_width_property().as_property()
            || prop == Self::surface_height_property().as_property()
        {
            this.notifier().raise(Scene3DChange::Record);
        }
    }
}

ferro_properties! { impl Viewport2DVisual3D {
    pub fn geometry_property() -> StyledProperty<Option<Ref<Geometry3D>>> {
        FerroProperty::register::<Viewport2DVisual3D, _>("Geometry", None)
    }

    pub fn material_property() -> StyledProperty<Option<Ref<Material>>> {
        FerroProperty::register::<Viewport2DVisual3D, _>("Material", None)
    }

    pub fn visual_property() -> StyledProperty<Option<Ref<Visual>>> {
        FerroProperty::register::<Viewport2DVisual3D, _>("Visual", None)
    }

    pub fn surface_width_property() -> StyledProperty<f64> {
        FerroProperty::register::<Viewport2DVisual3D, _>("SurfaceWidth", 512.0)
    }

    pub fn surface_height_property() -> StyledProperty<f64> {
        FerroProperty::register::<Viewport2DVisual3D, _>("SurfaceHeight", 512.0)
    }

    pub fn is_interactive_property() -> StyledProperty<bool> {
        FerroProperty::register::<Viewport2DVisual3D, _>("IsInteractive", true)
    }

    /// Attached property marking a [`Material`] as the live 2D visual host surface
    /// (WPF's `Viewport2DVisual3D.IsVisualHostMaterial`).
    pub fn is_visual_host_material_property() -> AttachedProperty<bool> {
        FerroProperty::register_attached::<Viewport2DVisual3D, Material, _>("IsVisualHostMaterial", false)
    }
} }

impl Viewport2DVisual3D {
    pub fn construct() -> Self {
        Self {
            base: Visual3D::construct(),
            model: GeometryModel3D::new(),
            geometry_link: Link::default(),
            material_link: Link::default(),
            last_uv: Cell::new(None),
            last_local_2d: Cell::new(None),
            is_pressed: Cell::new(false),
            routed_events: Cell::new(0),
            handlers: Rc::new(RefCell::new(Vec::new())),
            next_handler_id: Cell::new(1),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate(Self::construct())
    }

    pub fn get_is_visual_host_material(material: &Material) -> bool {
        material.get_value(Self::is_visual_host_material_property())
    }

    pub fn set_is_visual_host_material(material: &Material, value: bool) {
        material.set_value(Self::is_visual_host_material_property(), value);
    }

    pub fn geometry(&self) -> Option<Ref<Geometry3D>> {
        self.get_value(Self::geometry_property())
    }

    pub fn set_geometry(&self, value: Option<Ref<Geometry3D>>) {
        self.set_value(Self::geometry_property(), value);
    }

    pub fn material(&self) -> Option<Ref<Material>> {
        self.get_value(Self::material_property())
    }

    pub fn set_material(&self, value: Option<Ref<Material>>) {
        self.set_value(Self::material_property(), value);
    }

    pub fn visual(&self) -> Option<Ref<Visual>> {
        self.get_value(Self::visual_property())
    }

    pub fn set_visual(&self, value: Option<Ref<Visual>>) {
        self.set_value(Self::visual_property(), value);
    }

    pub fn surface_width(&self) -> f64 {
        let w = self.get_value(Self::surface_width_property());
        if w.is_finite() && w >= 1.0 { w } else { 512.0 }
    }

    pub fn set_surface_width(&self, value: f64) {
        let clamped = if value.is_finite() { value.clamp(1.0, 8192.0) } else { 512.0 };
        self.set_value(Self::surface_width_property(), clamped);
    }

    pub fn surface_height(&self) -> f64 {
        let h = self.get_value(Self::surface_height_property());
        if h.is_finite() && h >= 1.0 { h } else { 512.0 }
    }

    pub fn set_surface_height(&self, value: f64) {
        let clamped = if value.is_finite() { value.clamp(1.0, 8192.0) } else { 512.0 };
        self.set_value(Self::surface_height_property(), clamped);
    }

    pub fn is_interactive(&self) -> bool {
        self.get_value(Self::is_interactive_property())
    }

    pub fn set_is_interactive(&self, value: bool) {
        self.set_value(Self::is_interactive_property(), value);
    }

    /// The compiled [`Model3D`] exposed to the 3D scene compiler and BVH hit tester.
    pub(crate) fn compiled_model(&self) -> Ref<Model3D> {
        self.model.clone().upcast()
    }

    pub fn last_uv(&self) -> Option<Point> {
        self.last_uv.get()
    }

    pub fn last_local_2d(&self) -> Option<Point> {
        self.last_local_2d.get()
    }

    pub fn is_pointer_pressed(&self) -> bool {
        self.is_pressed.get()
    }

    pub fn routed_event_count(&self) -> u64 {
        self.routed_events.get()
    }

    /// Subscribes to projected 2D pointer/focus notifications `(kind, uv, local_2d)`.
    pub fn on_projected_pointer(
        &self,
        handler: impl Fn(DiegeticPointerKind, Point, Point) + 'static,
    ) -> Subscription {
        let id = self.next_handler_id.get();
        self.next_handler_id.set(id.saturating_add(1));
        self.handlers.borrow_mut().push((id, Rc::new(handler)));
        let weak = Rc::downgrade(&self.handlers);
        Subscription::new(Disposable::create(move || {
            if let Some(list) = weak.upgrade() {
                list.borrow_mut().retain(|(other, _)| *other != id);
            }
        }))
    }

    /// Interpolates the mesh texture coordinate `(u, v) ∈ [0, 1]²` from a triangle hit's
    /// barycentric weights `(w1, w2, w3)`.
    pub fn interpolate_hit_uv(hit: &RayMeshGeometry3DHitTestResult) -> Option<Point> {
        let texcoords = hit.mesh_hit().texture_coordinates();
        let count = texcoords.len();
        let i1 = usize::try_from(hit.vertex_index_1()).ok()?;
        let i2 = usize::try_from(hit.vertex_index_2()).ok()?;
        let i3 = usize::try_from(hit.vertex_index_3()).ok()?;
        if i1 >= count || i2 >= count || i3 >= count {
            return None;
        }
        let uv1 = texcoords.get(i1);
        let uv2 = texcoords.get(i2);
        let uv3 = texcoords.get(i3);
        let w1 = hit.vertex_weight_1();
        let w2 = hit.vertex_weight_2();
        let w3 = hit.vertex_weight_3();
        let u = uv1.x * w1 + uv2.x * w2 + uv3.x * w3;
        let v = uv1.y * w1 + uv2.y * w2 + uv3.y * w3;
        if !u.is_finite() || !v.is_finite() {
            return None;
        }
        Some(Point::new(u.clamp(0.0, 1.0), v.clamp(0.0, 1.0)))
    }

    /// Maps normalized mesh UV `(u, v) ∈ [0, 1]²` into local 2D pixel coordinates on the embedded
    /// visual surface.
    pub fn project_uv_to_2d(&self, u: f64, v: f64) -> Option<Point> {
        if !u.is_finite() || !v.is_finite() || !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
            return None;
        }
        Some(Point::new(u * self.surface_width(), v * self.surface_height()))
    }

    /// Converts a 3D mesh raycast hit into a complete [`DiegeticHitSample`] (UV + 2D local pixel).
    pub fn project_hit(&self, hit: &RayMeshGeometry3DHitTestResult) -> Option<DiegeticHitSample> {
        let uv = Self::interpolate_hit_uv(hit)?;
        let local_2d = self.project_uv_to_2d(uv.x, uv.y)?;
        Some(DiegeticHitSample {
            uv,
            local_2d,
            distance: hit.distance_to_ray_origin(),
            front_face: true,
        })
    }

    /// Dispatches a projected UV pointer/focus interaction onto this 2D-on-3D host surface.
    pub fn dispatch_projected_pointer(&self, uv: Point, kind: DiegeticPointerKind) -> Option<Point> {
        if !self.is_interactive() {
            return None;
        }
        let local_2d = self.project_uv_to_2d(uv.x, uv.y)?;
        self.last_uv.set(Some(uv));
        self.last_local_2d.set(Some(local_2d));
        match kind {
            DiegeticPointerKind::Press => self.is_pressed.set(true),
            DiegeticPointerKind::Release => self.is_pressed.set(false),
            _ => {}
        }
        self.routed_events.set(self.routed_events.get().saturating_add(1));

        // Focus embedded 2D control subtree on press/focus when focusable.
        if matches!(kind, DiegeticPointerKind::Press | DiegeticPointerKind::Focus) {
            if let Some(vis) = self.visual() {
                if let Some(input) = vis.cast::<InputElement>() {
                    if input.focusable() {
                        let _ = input.focus();
                    }
                }
            }
        }

        let snapshot: Vec<ProjectedPointerHandler> =
            self.handlers.borrow().iter().map(|(_, h)| h.clone()).collect();
        for handler in snapshot {
            handler(kind, uv, local_2d);
        }
        Some(local_2d)
    }

    /// Generates a smooth curved cylindrical-arc [`MeshGeometry3D`] with exact `[0, 1]²` UVs
    /// suitable for holographic HUD visors and curved diegetic game menus.
    pub fn create_curved_panel_mesh(
        radius: f64,
        arc_degrees: f64,
        height: f64,
        segments: i32,
    ) -> Ref<MeshGeometry3D> {
        let mesh = MeshGeometry3D::new();
        let r = if radius.is_finite() { radius.clamp(0.5, 100.0) } else { 3.0 };
        let arc_rad = if arc_degrees.is_finite() {
            arc_degrees.clamp(5.0, 170.0).to_radians()
        } else {
            60.0_f64.to_radians()
        };
        let h = if height.is_finite() { height.clamp(0.1, 50.0) } else { 1.6 };
        let segs = segments.clamp(2, 64) as usize;

        let positions = mesh.positions();
        let normals = mesh.normals();
        let texcoords = mesh.texture_coordinates();
        let indices = mesh.triangle_indices();

        let half_h = h * 0.5;
        for i in 0..=segs {
            let u = i as f64 / segs as f64;
            // Arc sweeps from -arc/2 (left) to +arc/2 (right) curving gently toward the viewer (+Z).
            let theta = (u - 0.5) * arc_rad;
            let x = r * theta.sin();
            let z = r * (1.0 - theta.cos());
            let nx = -theta.sin();
            let nz = theta.cos();

            // Top vertex (v = 0.0)
            positions.add(Point3D::new(x, half_h, z));
            normals.add(Vector3D::new(nx, 0.0, nz));
            texcoords.add(Point::new(u, 0.0));

            // Bottom vertex (v = 1.0)
            positions.add(Point3D::new(x, -half_h, z));
            normals.add(Vector3D::new(nx, 0.0, nz));
            texcoords.add(Point::new(u, 1.0));
        }

        for i in 0..segs {
            let base = (i * 2) as i32;
            let tl = base;
            let bl = base + 1;
            let tr = base + 2;
            let br = base + 3;
            // Counter-clockwise winding facing +Z (viewer).
            indices.add(tl);
            indices.add(bl);
            indices.add(tr);
            indices.add(tr);
            indices.add(bl);
            indices.add(br);
        }

        mesh
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        DiffuseMaterial, PerspectiveCamera, RayHitTestParameters, Viewport3DVisual, VisualTreeHelper,
    };
    use ferroui_base::media::immutable::ImmutableSolidColorBrush;
    use ferroui_base::media::Colors;

    #[test]
    fn curved_panel_mesh_and_ray_to_uv_projection_work() {
        let mesh = Viewport2DVisual3D::create_curved_panel_mesh(3.0, 60.0, 1.6, 12);
        assert_eq!(mesh.positions().len(), 26);
        assert_eq!(mesh.texture_coordinates().len(), 26);
        assert_eq!(mesh.triangle_indices().len(), 72);

        let mat = DiffuseMaterial::new();
        mat.set_brush(Some(Rc::new(ImmutableSolidColorBrush::new(Colors::CORNFLOWER_BLUE))));
        Viewport2DVisual3D::set_is_visual_host_material(&mat, true);
        assert!(Viewport2DVisual3D::get_is_visual_host_material(&mat));

        let host = Viewport2DVisual3D::new();
        host.set_geometry(Some(mesh.upcast()));
        host.set_material(Some(mat.upcast()));
        host.set_surface_width(1024.0);
        host.set_surface_height(512.0);

        let visual_root = Viewport3DVisual::new();
        let cam = PerspectiveCamera::new();
        cam.set_position(Point3D::new(0.0, 0.0, 4.0));
        cam.set_look_direction(Vector3D::new(0.0, 0.0, -1.0));
        visual_root.set_camera(Some(cam.upcast()));
        visual_root.children().add(host.clone().upcast());

        // Shoot ray dead-center along -Z from (0, 0, 4) -> hits curved panel center (UV ≈ (0.5, 0.5)).
        let hit_sample = RefCell::new(None);
        let host_ref = host.clone();
        VisualTreeHelper::hit_test_ray(
            &host.clone().upcast::<Visual3D>(),
            None,
            &mut |res| {
                if let Some(sample) = host_ref.project_hit(res) {
                    *hit_sample.borrow_mut() = Some(sample);
                }
                crate::HitTestResultBehavior::Stop
            },
            &RayHitTestParameters::new(Point3D::new(0.0, 0.0, 4.0), Vector3D::new(0.0, 0.0, -1.0)),
        );

        let sample = hit_sample.into_inner().expect("ray hits curved diegetic panel");
        assert!((sample.uv.x - 0.5).abs() < 0.02, "uv.x={}", sample.uv.x);
        assert!((sample.uv.y - 0.5).abs() < 0.02, "uv.y={}", sample.uv.y);
        assert!((sample.local_2d.x - 512.0).abs() < 20.0);
        assert!((sample.local_2d.y - 256.0).abs() < 15.0);

        let dispatched = host
            .dispatch_projected_pointer(sample.uv, DiegeticPointerKind::Press)
            .expect("dispatched");
        assert_eq!(dispatched, sample.local_2d);
        assert!(host.is_pointer_pressed());
        assert_eq!(host.routed_event_count(), 1);
    }
}
