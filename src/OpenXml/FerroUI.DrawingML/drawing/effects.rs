//! The effects around and on a shape: shadows, glow, reflection, soft edges, blur and overlays.

use super::paint::{fade_brush, fill_brush, solid_brush, PaintArea};
use super::scene::{rectangle_path, DrawCommand, Group, Layer, Scene};
use super::Painter;
use crate::color::{DrawingColor, Rgba};
use crate::effect::{BlendMode, Effects, OuterShadow, Reflection};
use crate::geometry::build_geometry;
use crate::picture::Alignment;
use crate::properties::Styled;
use ferroui_geometry::{Matrix, Point, Rect};
use ferroui_openxml::units::emu_to_pixels;
use ferroui_rendering_contracts::media::effects::{IEffect, ImmutableBlurEffect};
use ferroui_rendering_contracts::media::imaging::BitmapBlendingMode;
use ferroui_rendering_contracts::media::immutable::ImmutablePen;
use ferroui_rendering_contracts::media::{IBrush, IPen, PenLineCap, PenLineJoin};
use ferroui_rendering_contracts::platform::IGeometryImpl;
use std::rc::Rc;
use std::sync::Arc;

fn blur(radius: f64) -> Option<Rc<dyn IEffect>> {
    (radius > 0.05).then(|| Rc::new(ImmutableBlurEffect::new(radius)) as Rc<dyn IEffect>)
}

fn radians(angle: i32) -> f64 {
    (f64::from(angle) / 60_000.0).to_radians()
}

/// A skew and a scale about a side or a corner of a rectangle, then a shift.
fn placement(bounds: Rect, alignment: Alignment, scale: (i32, i32), skew: (i32, i32), shift: Point) -> Matrix {
    let part = |value: i32| f64::from(value) / 100_000.0;
    let (fx, fy) = alignment.fraction();
    let (x, y) = (bounds.x + bounds.width * fx, bounds.y + bounds.height * fy);
    Matrix::create_translation(-x, -y)
        * Matrix::create_skew(radians(skew.0), radians(skew.1))
        * Matrix::create_scale(part(scale.0), part(scale.1))
        * Matrix::create_translation(x + shift.x, y + shift.y)
}

fn toward(distance: i64, direction: i32, turn: f64) -> Point {
    let (sin, cos) = (radians(direction) - turn).sin_cos();
    let distance = emu_to_pixels(distance);
    Point::new(distance * cos, distance * sin)
}

/// What an effect needs to know about the shape.
pub(crate) struct EffectInput<'a> {
    /// The rectangle of the shape.
    pub bounds: Rect,
    /// The outline that is filled, for what is drawn only inside the shape: an overlay.
    pub outline: Option<Arc<dyn IGeometryImpl>>,
    /// How far the shape is turned, in radians: shadows of most shapes do not turn with them.
    pub turn: f64,
    /// Whether the shape is three-dimensional.
    pub is_solid: bool,
    pub effects: &'a Styled<Arc<Effects>>,
}

impl Painter<'_> {
    /// Draws the inner shadow over the fill of a form. What can be seen through `alpha` of the fill is in
    /// the shadow as well.
    pub(crate) fn inner_shadow(
        &self,
        scene: &mut Scene,
        effects: &Styled<Arc<Effects>>,
        outline: &Arc<dyn IGeometryImpl>,
        alpha: f64,
        turn: f64,
    ) {
        let Some(shadow) = effects.value.inner_shadow.as_deref() else { return };
        let color = shadow.color.resolve(&self.context.colors(effects.placeholder));
        let with_alpha = |part: f64| Rgba { alpha: color.alpha * part, ..color };
        if alpha < 1.0 {
            scene.geometry(outline, Some(solid_brush(with_alpha(alpha * (1.0 - alpha)))), None);
        }
        let shift = toward(shadow.distance, shadow.direction, turn);
        scene.group(self.inside_shadow(outline, shift, emu_to_pixels(shadow.blur), with_alpha(alpha * alpha)));
    }

    /// Draws a shape with its effects, without the inner shadow.
    pub(crate) fn apply_effects(&self, body: Scene, input: &EffectInput<'_>) -> Scene {
        let effects = &*input.effects.value;
        let colors = self.context.colors(input.effects.placeholder);
        let resolve = |color: &DrawingColor| color.resolve(&colors);
        let bounds = input.bounds;
        let mut body = Rc::new(body);

        if let Some((mode, fill)) = effects.overlay.as_deref() {
            let brush = fill_brush(self, fill, &colors, &PaintArea::new(bounds));
            if let (Some(brush), Some(outline)) = (brush, &input.outline) {
                let mut overlay = Scene::new();
                overlay.geometry(outline, Some(brush), None);
                let blend = match mode {
                    BlendMode::Over => BitmapBlendingMode::SourceOver,
                    BlendMode::Multiply => BitmapBlendingMode::Multiply,
                    BlendMode::Screen => BitmapBlendingMode::Screen,
                    BlendMode::Darken => BitmapBlendingMode::Darken,
                    BlendMode::Lighten => BitmapBlendingMode::Lighten,
                };
                let mut mixed = Scene::new();
                mixed.append(&body);
                let layer = Some(Layer { blend, opacity: 1.0 });
                mixed.group(Group { layer, content: Rc::new(overlay), ..Group::default() });
                body = isolated(mixed);
            }
        }
        // PowerPoint leaves the edges of a solid hard.
        let soft_edge = effects.soft_edge.filter(|_| !input.is_solid);
        if let Some(radius) = soft_edge.map(emu_to_pixels).filter(|radius| *radius > 0.0) {
            body = self.soft_edge(&body, radius);
        }
        if let Some((radius, _)) = effects.blur {
            if let Some(effect) = blur(emu_to_pixels(radius)) {
                let mut blurred = Scene::new();
                blurred.group(Group { effect: Some(effect), content: body, ..Group::default() });
                body = Rc::new(blurred);
            }
        }

        // What is around the shape is drawn before it.
        let mut scene = Scene::new();
        if let Some(shadow) = effects.shadow() {
            self.outer_shadow(&mut scene, &body, &shadow, resolve(&shadow.color), input);
        }
        if let Some(reflection) = effects.reflection.as_deref() {
            reflect(&mut scene, &body, reflection, bounds, input.turn);
        }
        if let Some((color, radius)) = effects.glow.as_deref() {
            let radius = emu_to_pixels(*radius);
            // The glow is as far around the shape as the radius, half of it fading.
            let silhouette = self.silhouette(&body, resolve(color), radius);
            scene.group(Group {
                layer: Some(Layer { blend: BitmapBlendingMode::SourceOver, opacity: resolve(color).alpha }),
                effect: blur(radius),
                content: Rc::new(silhouette),
                ..Group::default()
            });
        }
        scene.append(&body);
        scene
    }

    /// The form of a scene in one opaque color, wider by `spread` on every side.
    fn silhouette(&self, body: &Scene, color: Rgba, spread: f64) -> Scene {
        let color = Rgba { alpha: 1.0, ..color };
        let solid = solid_brush(color);
        let brush: Rc<dyn IBrush> = Rc::clone(&solid) as Rc<dyn IBrush>;
        let widened = |pen: &dyn IPen| -> Rc<dyn IPen> {
            let dashes = pen.dash_style().map(|style| {
                Rc::new(ferroui_rendering_contracts::media::immutable::ImmutableDashStyle::new(
                    style.dashes().as_deref(),
                    style.offset(),
                ))
            });
            Rc::new(ImmutablePen::new(
                Some(Rc::clone(&solid)),
                pen.thickness() + spread,
                dashes,
                pen.line_cap(),
                pen.line_join(),
                pen.miter_limit(),
            ))
        };
        let silhouette = body.silhouette(&brush, &widened, &|bitmap| self.images.mask(bitmap, color, self.render));
        if spread <= 0.0 {
            return silhouette;
        }
        self.outlined(
            &silhouette,
            &(Rc::new(ImmutablePen::new(Some(solid), spread, None, PenLineCap::Round, PenLineJoin::Round, 10.0))
                as Rc<dyn IPen>),
        )
    }

    fn outer_shadow(
        &self,
        scene: &mut Scene,
        body: &Rc<Scene>,
        shadow: &OuterShadow,
        color: Rgba,
        input: &EffectInput<'_>,
    ) {
        if color.alpha <= 0.0 {
            return;
        }
        let turn = if shadow.rotates_with_shape { 0.0 } else { input.turn };
        let shift = toward(shadow.distance, shadow.direction, turn);
        scene.group(Group {
            transform: Some(placement(input.bounds, shadow.alignment, shadow.scale, shadow.skew, shift)),
            layer: (color.alpha < 1.0).then_some(Layer { blend: BitmapBlendingMode::SourceOver, opacity: color.alpha }),
            effect: blur(emu_to_pixels(shadow.blur)),
            // The shadow of a thing that can be seen through is as light as the thing.
            content: Rc::new(body.in_color(Rgba { alpha: 1.0, ..color }, self.render)),
            ..Group::default()
        });
    }

    /// The shadow that the edge of a hole of this form throws into it.
    pub(super) fn inside_shadow(
        &self,
        outline: &Arc<dyn IGeometryImpl>,
        shift: Point,
        radius: f64,
        color: Rgba,
    ) -> Group {
        let area = outline.bounds();
        let margin = radius * 2.0 + shift.x.abs() + shift.y.abs() + 4.0;
        let frame = build_geometry(self.render, [&rectangle_path(area.inflate(margin))], true);
        let hole = self.render.create_combined_geometry(
            ferroui_rendering_contracts::media::GeometryCombineMode::Exclude,
            frame,
            Arc::clone(outline),
        );
        let mut around = Scene::new();
        around.geometry(&hole, Some(solid_brush(Rgba { alpha: 1.0, ..color })), None);
        let mut moved = Scene::new();
        moved.group(Group {
            transform: Some(Matrix::create_translation(shift.x, shift.y)),
            effect: blur(radius),
            content: Rc::new(around),
            ..Group::default()
        });
        Group {
            clip: Some(Arc::clone(outline)),
            layer: Some(Layer { blend: BitmapBlendingMode::SourceOver, opacity: color.alpha }),
            content: Rc::new(moved),
            ..Group::default()
        }
    }

    /// The content with its edges fading to the inside.
    fn soft_edge(&self, body: &Rc<Scene>, radius: f64) -> Rc<Scene> {
        let silhouette = self.silhouette(body, Rgba::BLACK, 0.0);
        // The form without its border, blurred back to its edge.
        let mut inner = Scene::new();
        inner.append(&silhouette);
        let border: Rc<dyn IPen> = Rc::new(ImmutablePen::new(
            Some(solid_brush(Rgba::BLACK)),
            radius,
            None,
            PenLineCap::Round,
            PenLineJoin::Round,
            10.0,
        ));
        inner.group(Group {
            layer: Some(Layer { blend: BitmapBlendingMode::DestinationOut, opacity: 1.0 }),
            content: Rc::new(self.borders(&silhouette, &border)),
            ..Group::default()
        });
        let mut masked = Scene::new();
        masked.append(body);
        masked.group(Group {
            layer: Some(Layer { blend: BitmapBlendingMode::DestinationIn, opacity: 1.0 }),
            effect: blur(radius),
            content: Rc::new(inner),
            ..Group::default()
        });
        isolated(masked)
    }
}

impl Painter<'_> {
    /// The scene with a pen around everything in it that is filled.
    fn outlined(&self, scene: &Scene, pen: &Rc<dyn IPen>) -> Scene {
        let mut result = Scene::new();
        result.append(scene);
        result.append(&self.borders(scene, pen));
        result
    }

    /// The borders alone of everything in a scene, drawn with a pen.
    fn borders(&self, scene: &Scene, pen: &Rc<dyn IPen>) -> Scene {
        let mut result = Scene::new();
        for command in scene.commands() {
            match command {
                DrawCommand::Geometry { geometry, brush: Some(_), .. } => {
                    result.geometry(geometry, None, Some(Rc::clone(pen)));
                }
                DrawCommand::Image { target, .. } => {
                    let frame = rectangle_path(*target).to_geometry(self.render);
                    result.geometry(&frame, None, Some(Rc::clone(pen)));
                }
                // What a clip leaves has the clip as its border.
                DrawCommand::Group(group) => match &group.clip {
                    Some(clip) => {
                        let mut border = Scene::new();
                        border.geometry(clip, None, Some(Rc::clone(pen)));
                        let content = Rc::new(border);
                        result.group(Group { transform: group.transform, content, ..Group::default() });
                    }
                    None => {
                        let content = Rc::new(self.borders(&group.content, pen));
                        result.group(Group { content, ..Group::clone(group) });
                    }
                },
                DrawCommand::Glyphs { source: Some(source), .. } => {
                    result.geometry(&source.build_geometry_impl_with(self.render), None, Some(Rc::clone(pen)));
                }
                // A line already has its width.
                DrawCommand::Geometry { .. } | DrawCommand::Glyphs { .. } => {}
            }
        }
        result
    }
}

/// A scene in a layer of its own.
fn isolated(content: Scene) -> Rc<Scene> {
    let mut scene = Scene::new();
    scene.group(Group {
        layer: Some(Layer { blend: BitmapBlendingMode::SourceOver, opacity: 1.0 }),
        content: Rc::new(content),
        ..Group::default()
    });
    Rc::new(scene)
}

/// Draws the mirror image below a shape, fading away from it.
fn reflect(scene: &mut Scene, body: &Rc<Scene>, reflection: &Reflection, bounds: Rect, turn: f64) {
    let part = |value: i32| f64::from(value) / 100_000.0;
    let turn = if reflection.rotates_with_shape { 0.0 } else { turn };
    let shift = toward(reflection.distance, reflection.direction, turn);
    let transform = placement(bounds, reflection.alignment, reflection.scale, reflection.skew, shift);
    // The mask is in the coordinates of the shape before it is mirrored: it fades from the side
    // that is nearest to the shape.
    let area = body.bounds().union(bounds).inflate(1.0);
    let (near, far) = if reflection.scale.1 < 0 {
        (Point::new(bounds.x, bounds.bottom()), Point::new(bounds.x, bounds.y))
    } else {
        (Point::new(bounds.x, bounds.y), Point::new(bounds.x, bounds.bottom()))
    };
    let mask = fade_brush(
        near,
        far,
        &[(part(reflection.start.1), part(reflection.start.0)), (part(reflection.end.1), part(reflection.end.0))],
        area,
    );
    scene.group(Group {
        transform: Some(transform),
        mask: Some((mask, area)),
        effect: blur(emu_to_pixels(reflection.blur)),
        content: Rc::clone(body),
        ..Group::default()
    });
}
