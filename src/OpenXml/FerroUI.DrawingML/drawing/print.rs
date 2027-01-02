//! Scenes for a printer, and for files with vector graphics such as PDF.
//!
//! These know paths, letters, pictures, colors and simple gradients. What else a scene can have, such
//! as a soft shadow, becomes a picture of only that part, so the rest stays sharp at any size.

use super::images::{make_bitmap, read_pixels};
use super::scene::{DrawCommand, DrawTarget, Group, ImmediateTarget, Layer, Scene};
use ferroui_geometry::{Matrix, PixelSize, Point, Rect, Vector};
use ferroui_rendering_contracts::media::effects::IEffect;
use ferroui_rendering_contracts::media::imaging::{Bitmap, BitmapBlendingMode};
use ferroui_rendering_contracts::media::{Colors, GlyphRun, GradientSpreadMethod, IBrush, IPen};
use ferroui_rendering_contracts::platform::{IGeometryImpl, IGlyphRunImpl, IPlatformRenderInterface};
use std::rc::Rc;
use std::sync::Arc;

/// The longest side of a picture that is made, in pixels.
const LONGEST: f64 = 8_192.0;

/// Keeps what is drawn to it as a [`Scene`].
#[derive(Default)]
pub struct SceneRecorder {
    scene: Scene,
    open: Vec<(Scene, Group)>,
}

impl SceneRecorder {
    pub fn new() -> Self {
        Self::default()
    }

    /// What was drawn.
    pub fn finish(mut self) -> Scene {
        while !self.open.is_empty() {
            self.pop();
        }
        self.scene
    }

    fn begin(&mut self, group: Group) {
        self.open.push((std::mem::take(&mut self.scene), group));
    }
}

impl DrawTarget for SceneRecorder {
    fn draw_geometry(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        geometry: &Arc<dyn IGeometryImpl>,
    ) {
        self.scene.geometry(geometry, brush.cloned(), pen.cloned());
    }

    fn draw_image(&mut self, bitmap: &Rc<Bitmap>, opacity: f64, source: Rect, target: Rect) {
        self.scene.push(DrawCommand::Image { bitmap: Rc::clone(bitmap), opacity, source, target });
    }

    fn draw_glyphs(&mut self, brush: &Rc<dyn IBrush>, run: &Arc<dyn IGlyphRunImpl>) {
        self.scene.glyphs(Arc::clone(run), Rc::clone(brush));
    }

    fn draw_glyph_run(&mut self, brush: &Rc<dyn IBrush>, run: &Arc<dyn IGlyphRunImpl>, source: &Rc<GlyphRun>) {
        let (run, brush, source) = (Arc::clone(run), Rc::clone(brush), Some(Rc::clone(source)));
        self.scene.push(DrawCommand::Glyphs { run, brush, source });
    }

    fn push_transform(&mut self, transform: Matrix) {
        self.begin(Group { transform: Some(transform), ..Group::default() });
    }

    fn push_clip(&mut self, clip: &Arc<dyn IGeometryImpl>) {
        self.begin(Group { clip: Some(Arc::clone(clip)), ..Group::default() });
    }

    fn push_opacity(&mut self, opacity: f64, _bounds: Rect) {
        let layer = Layer { blend: BitmapBlendingMode::SourceOver, opacity };
        self.begin(Group { layer: Some(layer), ..Group::default() });
    }

    fn push_mask(&mut self, mask: &Rc<dyn IBrush>, bounds: Rect) {
        self.begin(Group { mask: Some((Rc::clone(mask), bounds)), ..Group::default() });
    }

    fn push_effect(&mut self, effect: &Rc<dyn IEffect>, _bounds: Rect) -> bool {
        self.begin(Group { effect: Some(Rc::clone(effect)), ..Group::default() });
        true
    }

    fn push_layer(&mut self, layer: Layer, _bounds: Rect) -> bool {
        self.begin(Group { layer: Some(layer), ..Group::default() });
        true
    }

    fn pop(&mut self) {
        let Some((outer, mut group)) = self.open.pop() else { return };
        group.content = Rc::new(std::mem::replace(&mut self.scene, outer));
        self.scene.group(group);
    }
}

/// Whether a printer can paint with a brush itself.
fn is_plain(brush: &dyn IBrush) -> bool {
    if brush.transform().is_some() {
        return false;
    }
    if brush.as_solid_color_brush().is_some() {
        return true;
    }
    let Some(gradient) = brush.as_gradient_brush() else { return false };
    let is_known = brush.as_linear_gradient_brush().is_some() || brush.as_radial_gradient_brush().is_some();
    let stops = gradient.gradient_stops();
    let mut alphas = stops.iter().map(|stop| stop.color().a);
    let first = alphas.next();
    is_known && gradient.spread_method() == GradientSpreadMethod::Pad && alphas.all(|alpha| Some(alpha) == first)
}

fn is_solid(brush: &dyn IBrush) -> bool {
    brush.transform().is_none() && brush.as_solid_color_brush().is_some()
}

/// Whether something in a scene is mixed with what is beneath it in another way than covering it.
fn blends(scene: &Scene) -> bool {
    scene.commands().iter().any(|command| match command {
        DrawCommand::Group(group) => {
            group.layer.is_some_and(|layer| layer.blend != BitmapBlendingMode::SourceOver) || blends(&group.content)
        }
        _ => false,
    })
}

/// How much longer lengths become by a transform.
fn stretch(transform: Matrix) -> f64 {
    (transform.m11 * transform.m22 - transform.m12 * transform.m21).abs().sqrt()
}

struct Flattener<'a> {
    render: &'a dyn IPlatformRenderInterface,
}

impl Scene {
    /// The scene for a printer or a file with vector graphics. Parts that these cannot have become
    /// pictures, with `scale` pixels for each unit. `area` is the page: what is outside gets none.
    pub fn for_print(&self, area: Rect, scale: f64, render: &dyn IPlatformRenderInterface) -> Scene {
        Flattener { render }.flatten(self, area, scale)
    }
}

impl Flattener<'_> {
    fn flatten(&self, scene: &Scene, area: Rect, scale: f64) -> Scene {
        // Where something is mixed with what is beneath, both are in the picture.
        if blends(scene) {
            return self.picture(scene, area, scale);
        }
        let mut out = Scene::new();
        for command in scene.commands() {
            self.add(&mut out, command, area, scale);
        }
        out
    }

    fn add(&self, out: &mut Scene, command: &DrawCommand, area: Rect, scale: f64) {
        let alone = |command: DrawCommand| {
            let mut scene = Scene::new();
            scene.push(command);
            self.picture(&scene, area, scale)
        };
        match command {
            DrawCommand::Geometry { geometry, brush, pen } => {
                if geometry.try_get_path_data().is_none() {
                    return out.append(&alone(command.clone()));
                }
                match brush {
                    Some(brush) if !is_plain(&**brush) => self.fill(out, geometry, brush, area, scale),
                    brush => out.geometry(geometry, brush.clone(), None),
                }
                let Some(pen) = pen else { return };
                if pen.brush().is_none_or(|brush| is_solid(&*brush)) {
                    out.geometry(geometry, None, Some(Rc::clone(pen)));
                } else {
                    let (geometry, pen) = (Arc::clone(geometry), Some(Rc::clone(pen)));
                    out.append(&alone(DrawCommand::Geometry { geometry, brush: None, pen }));
                }
            }
            DrawCommand::Image { bitmap, source, target, .. } => {
                // A photo with more pixels than are printed only makes the file large.
                let pixels = (source.width * source.height).abs();
                let printed = (target.width * target.height).abs() * scale * scale;
                if pixels > printed * 2.25 && bitmap.platform_impl().item().as_readable_bitmap().is_some() {
                    out.append(&alone(command.clone()));
                } else {
                    out.push(command.clone());
                }
            }
            DrawCommand::Glyphs { brush, source, .. } => {
                if source.is_some() && is_solid(&**brush) {
                    out.push(command.clone());
                } else {
                    out.append(&alone(command.clone()));
                }
            }
            DrawCommand::Group(group) => {
                let is_soft = group.effect.is_some()
                    || group.mask.as_ref().is_some_and(|(mask, _)| !is_solid(&**mask))
                    || group.clip.as_ref().is_some_and(|clip| clip.try_get_path_data().is_none());
                if is_soft {
                    return out.append(&alone(command.clone()));
                }
                let transform = group.transform.unwrap_or(Matrix::IDENTITY);
                let Some(back) = transform.try_invert() else { return };
                let inner = area.transform_to_aabb(back);
                let content = self.flatten(&group.content, inner, scale * stretch(transform));
                out.group(Group { content: Rc::new(content), ..Group::clone(group) });
            }
        }
    }

    /// Fills a path with a picture of the brush, so that its edge stays sharp.
    fn fill(&self, out: &mut Scene, geometry: &Arc<dyn IGeometryImpl>, brush: &Rc<dyn IBrush>, area: Rect, scale: f64) {
        // The brush is laid over the bounds of the path, so all of them can be painted.
        let mut scene = Scene::new();
        scene.geometry(&self.render.create_rectangle_geometry(geometry.bounds()), Some(Rc::clone(brush)), None);
        let content = Rc::new(self.picture(&scene, area, scale));
        out.group(Group { clip: Some(Arc::clone(geometry)), content, ..Group::default() });
    }

    /// A picture of a scene where it is on the page.
    fn picture(&self, scene: &Scene, area: Rect, scale: f64) -> Scene {
        let bounds = scene.bounds().intersect(area);
        let mut out = Scene::new();
        if bounds.width <= 0.0 || bounds.height <= 0.0 {
            return out;
        }
        let scale = scale.min(LONGEST / bounds.width.max(bounds.height));
        // Whole pixels, so that two pictures beside each other have no gap.
        let first = Point::new((bounds.x * scale).floor(), (bounds.y * scale).floor());
        let width = (bounds.right() * scale).ceil() - first.x;
        let height = (bounds.bottom() * scale).ceil() - first.y;
        let size = PixelSize::new(width.max(1.0) as i32, height.max(1.0) as i32);
        let bitmap = self.render.create_render_target_bitmap(size, Vector::new(96.0, 96.0));
        {
            let mut context = bitmap.create_drawing_context();
            context.clear(Colors::TRANSPARENT);
            context.set_transform(Matrix::create_scale(scale, scale) * Matrix::create_translation(-first.x, -first.y));
            scene.draw(&mut ImmediateTarget::new(&mut *context));
            context.dispose();
        }
        let drawn = Bitmap::from_impl(bitmap);
        // What a render target has is not readable everywhere once it is drawn to.
        let picture = match read_pixels(&drawn) {
            Some((size, mut pixels)) => make_bitmap(self.render, size, &mut pixels, Vector::new(96.0, 96.0)),
            None => drawn,
        };
        let source = Rect::new(0.0, 0.0, f64::from(size.width), f64::from(size.height));
        let target = Rect::new(first.x / scale, first.y / scale, source.width / scale, source.height / scale);
        out.image(&Rc::new(picture), source, target);
        out
    }
}
