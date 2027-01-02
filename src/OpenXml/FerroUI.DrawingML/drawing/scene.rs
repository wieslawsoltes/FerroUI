//! A scene: commands in a tree, and the places it is drawn to.

use crate::geometry::ShapePath;
use crate::three_d::without_perspective;
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_rendering_contracts::media::effects::{EffectExtensions, IEffect};
use ferroui_rendering_contracts::media::imaging::{Bitmap, BitmapBlendingMode, BitmapInterpolationMode};
use ferroui_rendering_contracts::media::{GlyphRun, IBrush, IPen, RenderOptions};
use ferroui_rendering_contracts::platform::{
    IDrawingContextImpl, IGeometryImpl, IGlyphRunImpl, IPlatformRenderInterface,
};
use std::rc::Rc;
use std::sync::Arc;

/// A command, in the coordinates of the group it is in.
#[derive(Clone)]
pub enum DrawCommand {
    Geometry {
        geometry: Arc<dyn IGeometryImpl>,
        brush: Option<Rc<dyn IBrush>>,
        pen: Option<Rc<dyn IPen>>,
    },
    /// A part of a bitmap, in its pixels, drawn into a rectangle.
    Image {
        bitmap: Rc<Bitmap>,
        opacity: f64,
        source: Rect,
        target: Rect,
    },
    Glyphs {
        run: Arc<dyn IGlyphRunImpl>,
        brush: Rc<dyn IBrush>,
        /// What the run was made from, for what needs the outlines of its letters or its text.
        source: Option<Rc<GlyphRun>>,
    },
    Group(Rc<Group>),
}

/// An isolated layer: its content is drawn together before it is mixed with what is beneath.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    pub blend: BitmapBlendingMode,
    pub opacity: f64,
}

/// A scene under a transform, clips and effects. They apply from the outside in the order of the
/// fields.
#[derive(Clone, Default)]
pub struct Group {
    pub transform: Option<Matrix>,
    pub clip: Option<Arc<dyn IGeometryImpl>>,
    pub layer: Option<Layer>,
    /// A brush whose alpha the content is multiplied with, over the area it is for.
    pub mask: Option<(Rc<dyn IBrush>, Rect)>,
    pub effect: Option<Rc<dyn IEffect>>,
    pub content: Rc<Scene>,
}

/// Commands, drawn in order, and the area they cover.
#[derive(Clone, Default)]
pub struct Scene {
    commands: Vec<DrawCommand>,
    bounds: Option<Rect>,
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    pub fn commands(&self) -> &[DrawCommand] {
        &self.commands
    }

    /// The area that is drawn to; empty for an empty scene.
    pub fn bounds(&self) -> Rect {
        self.bounds.unwrap_or_default()
    }

    /// The number of commands, those of the groups included.
    pub fn count(&self) -> usize {
        self.commands
            .iter()
            .map(|command| match command {
                DrawCommand::Group(group) => 1 + group.content.count(),
                _ => 1,
            })
            .sum()
    }

    fn cover(&mut self, area: Rect) {
        self.bounds = Some(self.bounds.map_or(area, |bounds| bounds.union(area)));
    }

    pub fn push(&mut self, command: DrawCommand) {
        let area = match &command {
            DrawCommand::Geometry { geometry, pen, .. } => geometry.get_render_bounds(pen.as_deref()),
            DrawCommand::Image { target, .. } => *target,
            DrawCommand::Glyphs { run, .. } => run.bounds(),
            DrawCommand::Group(group) => group.bounds(),
        };
        self.cover(area);
        self.commands.push(command);
    }

    pub fn geometry(
        &mut self,
        geometry: &Arc<dyn IGeometryImpl>,
        brush: Option<Rc<dyn IBrush>>,
        pen: Option<Rc<dyn IPen>>,
    ) {
        if brush.is_some() || pen.is_some() {
            self.push(DrawCommand::Geometry { geometry: Arc::clone(geometry), brush, pen });
        }
    }

    pub fn image(&mut self, bitmap: &Rc<Bitmap>, source: Rect, target: Rect) {
        self.push(DrawCommand::Image { bitmap: Rc::clone(bitmap), opacity: 1.0, source, target });
    }

    pub fn glyphs(&mut self, run: Arc<dyn IGlyphRunImpl>, brush: Rc<dyn IBrush>) {
        self.push(DrawCommand::Glyphs { run, brush, source: None });
    }

    /// Adds letters that keep where they come from.
    pub fn glyph_run(&mut self, source: &Rc<GlyphRun>, brush: Rc<dyn IBrush>, render: &dyn IPlatformRenderInterface) {
        let run = source.platform_impl_with(render);
        self.push(DrawCommand::Glyphs { run, brush, source: Some(Rc::clone(source)) });
    }

    pub fn group(&mut self, group: Group) {
        if !group.content.is_empty() {
            self.push(DrawCommand::Group(Rc::new(group)));
        }
    }

    /// Adds a scene under a transform.
    pub fn transformed(&mut self, content: &Rc<Scene>, transform: Matrix) {
        self.group(Group { transform: Some(transform), content: Rc::clone(content), ..Group::default() });
    }

    /// Adds a scene as a matrix with a perspective shows it. No backend has to know how to draw with
    /// a perspective: the scene is drawn in stripes in which nearly nothing of it is left.
    pub(super) fn bent(&mut self, content: &Rc<Scene>, matrix: Matrix, render: &dyn IPlatformRenderInterface) {
        if !matrix.contains_perspective() {
            self.transformed(content, matrix);
            return;
        }
        let (area, slope) = (content.bounds(), f64::hypot(matrix.m13, matrix.m23));
        let center = area.center();
        if slope < 1e-12 || area.width <= 0.0 || area.height <= 0.0 {
            self.transformed(content, without_perspective(matrix, center));
            return;
        }
        // The stripes lie side by side in the direction in which things get smaller.
        let (x, y) = (matrix.m13 / slope, matrix.m23 / slope);
        let reach = (x.abs() * area.width + y.abs() * area.height) / 2.0;
        let across = f64::hypot(area.width, area.height);
        let weight = center.x * matrix.m13 + center.y * matrix.m23 + matrix.m33;
        let change = 2.0 * reach * slope / weight.abs().max(1e-3);
        let count = (change * across / 3.0).ceil().clamp(1.0, 64.0);
        let step = 2.0 * reach / count;
        for index in 0..count as u32 {
            let from = f64::from(index) * step - reach;
            let at =
                |along: f64, side: f64| Point::new(center.x + x * along - y * side, center.y + y * along + x * side);
            // Each one reaches a little under the next one, so that nothing shines through between them.
            let to = from + step + 0.7;
            let corners = [at(from, -across), at(to, -across), at(to, across), at(from, across)];
            self.group(Group {
                transform: Some(without_perspective(matrix, at(from + step / 2.0, 0.0))),
                clip: Some(ShapePath::polygon(corners).to_geometry(render)),
                content: Rc::clone(content),
                ..Group::default()
            });
        }
    }

    /// Adds the commands of another scene.
    pub fn append(&mut self, other: &Scene) {
        if let Some(bounds) = other.bounds {
            self.cover(bounds);
            self.commands.extend(other.commands.iter().cloned());
        }
    }

    /// The scene with everything in it painted with one brush: what casts a shadow or glows.
    /// `mask` gives the form of a bitmap in the color of the brush.
    pub fn silhouette(
        &self,
        brush: &Rc<dyn IBrush>,
        pen: &dyn Fn(&dyn IPen) -> Rc<dyn IPen>,
        mask: &dyn Fn(&Rc<Bitmap>) -> Rc<Bitmap>,
    ) -> Scene {
        let commands = self
            .commands
            .iter()
            .map(|command| match command {
                DrawCommand::Geometry { geometry, brush: fill, pen: stroke } => DrawCommand::Geometry {
                    geometry: Arc::clone(geometry),
                    brush: fill.as_ref().map(|_| Rc::clone(brush)),
                    pen: stroke.as_deref().map(pen),
                },
                DrawCommand::Image { bitmap, opacity, source, target } => {
                    DrawCommand::Image { bitmap: mask(bitmap), opacity: *opacity, source: *source, target: *target }
                }
                DrawCommand::Glyphs { run, source, .. } => {
                    DrawCommand::Glyphs { run: Arc::clone(run), brush: Rc::clone(brush), source: source.clone() }
                }
                DrawCommand::Group(group) => DrawCommand::Group(Rc::new(Group {
                    content: Rc::new(group.content.silhouette(brush, pen, mask)),
                    ..Group::clone(group)
                })),
            })
            .collect();
        Scene { commands, bounds: self.bounds }
    }

    pub fn draw(&self, target: &mut dyn DrawTarget) {
        for command in &self.commands {
            match command {
                DrawCommand::Geometry { geometry, brush, pen } => {
                    target.draw_geometry(brush.as_ref(), pen.as_ref(), geometry);
                }
                DrawCommand::Image { bitmap, opacity, source, target: area } => {
                    target.draw_image(bitmap, *opacity, *source, *area);
                }
                DrawCommand::Glyphs { run, brush, source: Some(source) } => target.draw_glyph_run(brush, run, source),
                DrawCommand::Glyphs { run, brush, source: None } => target.draw_glyphs(brush, run),
                DrawCommand::Group(group) => group.draw(target),
            }
        }
    }

    /// Draws the scene into a context of a render backend.
    pub fn draw_to(&self, context: &mut dyn IDrawingContextImpl) {
        with_smooth_pictures(context, |context| self.draw(&mut ImmediateTarget::new(context)));
    }
}

impl Group {
    fn content_bounds(&self) -> Rect {
        let bounds = self.content.bounds();
        match &self.effect {
            Some(effect) => bounds.inflate_thickness(EffectExtensions::get_effect_output_padding(Some(&**effect))),
            None => bounds,
        }
    }

    pub fn bounds(&self) -> Rect {
        let mut bounds = self.content_bounds();
        if let Some(clip) = &self.clip {
            bounds = bounds.intersect(clip.bounds());
        }
        self.transform.map_or(bounds, |transform| bounds.transform_to_aabb(transform))
    }

    fn draw(&self, target: &mut dyn DrawTarget) {
        let bounds = self.content_bounds();
        let mut pushed = 0;
        if let Some(transform) = self.transform {
            target.push_transform(transform);
            pushed += 1;
        }
        if let Some(clip) = &self.clip {
            target.push_clip(clip);
            pushed += 1;
        }
        if let Some(layer) = self.layer {
            if target.push_layer(layer, bounds) {
                pushed += 1;
            } else if layer.opacity < 1.0 {
                // A backend without layers draws the content unmixed rather than not at all.
                target.push_opacity(layer.opacity, bounds);
                pushed += 1;
            }
        }
        if let Some((mask, area)) = &self.mask {
            target.push_mask(mask, *area);
            pushed += 1;
        }
        if let Some(effect) = &self.effect {
            if target.push_effect(effect, bounds) {
                pushed += 1;
            }
        }
        self.content.draw(target);
        for _ in 0..pushed {
            target.pop();
        }
    }
}

/// Where a [`Scene`] is drawn. Every push has its pop, the latest first.
pub trait DrawTarget {
    fn draw_geometry(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        geometry: &Arc<dyn IGeometryImpl>,
    );
    fn draw_image(&mut self, bitmap: &Rc<Bitmap>, opacity: f64, source: Rect, target: Rect);
    fn draw_glyphs(&mut self, brush: &Rc<dyn IBrush>, run: &Arc<dyn IGlyphRunImpl>);
    /// Draws letters together with what they were made from, for a target that keeps their text.
    fn draw_glyph_run(&mut self, brush: &Rc<dyn IBrush>, run: &Arc<dyn IGlyphRunImpl>, _source: &Rc<GlyphRun>) {
        self.draw_glyphs(brush, run);
    }
    fn push_transform(&mut self, transform: Matrix);
    fn push_clip(&mut self, clip: &Arc<dyn IGeometryImpl>);
    fn push_opacity(&mut self, opacity: f64, bounds: Rect);
    fn push_mask(&mut self, mask: &Rc<dyn IBrush>, bounds: Rect);
    /// Whether the effect was pushed.
    fn push_effect(&mut self, effect: &Rc<dyn IEffect>, bounds: Rect) -> bool;
    /// Whether the layer was pushed.
    fn push_layer(&mut self, layer: Layer, bounds: Rect) -> bool;
    fn pop(&mut self);
}

enum Pushed {
    Transform(Matrix),
    Clip,
    Opacity,
    Mask,
    Effect,
    Layer,
}

/// Draws pictures without rough edges where they are smaller than they are in their file, as most
/// pictures of documents are. Contexts do not do that on their own.
pub fn with_smooth_pictures(context: &mut dyn IDrawingContextImpl, draw: impl FnOnce(&mut dyn IDrawingContextImpl)) {
    let smooth = BitmapInterpolationMode::MediumQuality;
    context.push_render_options(RenderOptions { bitmap_interpolation_mode: smooth, ..RenderOptions::default() });
    draw(context);
    context.pop_render_options();
}

/// Draws into a context of a render backend.
pub struct ImmediateTarget<'a> {
    context: &'a mut dyn IDrawingContextImpl,
    pushed: Vec<Pushed>,
}

impl<'a> ImmediateTarget<'a> {
    pub fn new(context: &'a mut dyn IDrawingContextImpl) -> Self {
        Self { context, pushed: Vec::new() }
    }
}

impl DrawTarget for ImmediateTarget<'_> {
    fn draw_geometry(
        &mut self,
        brush: Option<&Rc<dyn IBrush>>,
        pen: Option<&Rc<dyn IPen>>,
        geometry: &Arc<dyn IGeometryImpl>,
    ) {
        self.context.draw_geometry(brush.map(|brush| &**brush), pen.map(|pen| &**pen), &**geometry);
    }

    fn draw_image(&mut self, bitmap: &Rc<Bitmap>, opacity: f64, source: Rect, target: Rect) {
        let context = &mut *self.context;
        bitmap.platform_impl().ask(|bitmap| context.draw_bitmap(bitmap, opacity, source, target));
    }

    fn draw_glyphs(&mut self, brush: &Rc<dyn IBrush>, run: &Arc<dyn IGlyphRunImpl>) {
        self.context.draw_glyph_run(Some(&**brush), &**run);
    }

    fn push_transform(&mut self, transform: Matrix) {
        let current = self.context.transform();
        self.pushed.push(Pushed::Transform(current));
        self.context.set_transform(transform * current);
    }

    fn push_clip(&mut self, clip: &Arc<dyn IGeometryImpl>) {
        self.context.push_geometry_clip(&**clip);
        self.pushed.push(Pushed::Clip);
    }

    fn push_opacity(&mut self, opacity: f64, bounds: Rect) {
        self.context.push_opacity(opacity, Some(bounds));
        self.pushed.push(Pushed::Opacity);
    }

    fn push_mask(&mut self, mask: &Rc<dyn IBrush>, bounds: Rect) {
        self.context.push_opacity_mask(&**mask, bounds);
        self.pushed.push(Pushed::Mask);
    }

    fn push_effect(&mut self, effect: &Rc<dyn IEffect>, bounds: Rect) -> bool {
        let Some(context) = self.context.as_drawing_context_impl_with_effects() else { return false };
        context.push_effect(Some(bounds), &**effect);
        self.pushed.push(Pushed::Effect);
        true
    }

    fn push_layer(&mut self, layer: Layer, bounds: Rect) -> bool {
        let pushed = self.context.try_push_compositing_layer(layer.blend, layer.opacity, bounds);
        if pushed {
            self.pushed.push(Pushed::Layer);
        }
        pushed
    }

    fn pop(&mut self) {
        match self.pushed.pop() {
            Some(Pushed::Transform(previous)) => self.context.set_transform(previous),
            Some(Pushed::Clip) => self.context.pop_geometry_clip(),
            Some(Pushed::Opacity) => self.context.pop_opacity(),
            Some(Pushed::Mask) => self.context.pop_opacity_mask(),
            Some(Pushed::Effect) => {
                if let Some(context) = self.context.as_drawing_context_impl_with_effects() {
                    context.pop_effect();
                }
            }
            Some(Pushed::Layer) => self.context.pop_compositing_layer(),
            None => {}
        }
    }
}

/// The rectangle as a path of a render backend.
pub(crate) fn rectangle_path(rect: Rect) -> crate::geometry::ShapePath {
    use crate::geometry::{PathCommand, PathFill, ShapePath};
    let corners = [rect.top_right(), rect.bottom_right(), rect.bottom_left()];
    let mut commands = vec![PathCommand::MoveTo(Point::new(rect.x, rect.y))];
    commands.extend(corners.map(PathCommand::LineTo));
    commands.push(PathCommand::Close);
    ShapePath { commands, fill: PathFill::Normal, is_stroked: true, is_extrusion_allowed: true }
}
