//! The strokes of a pen.

use super::{PagePainter, Sheet};
use crate::units::emu;
use ferroui_drawingml::color::Rgba;
use ferroui_drawingml::drawing::{solid_brush, Group, Layer, Scene};
use ferroui_drawingml::transform::Transform2D;
use ferroui_geometry::Point;
use ferroui_openxml::ink::{Ink, InkPoint, InkShape, InkStroke, EMU_PER_INK_UNIT};
use ferroui_openxml::Element;
use ferroui_rendering_contracts::media::imaging::BitmapBlendingMode;
use ferroui_rendering_contracts::media::immutable::ImmutablePen;
use ferroui_rendering_contracts::media::{FillRule, PenLineCap, PenLineJoin};
use ferroui_rendering_contracts::platform::{IGeometryImpl, IPlatformRenderInterface};
use ferroui_word_model::{Document, Object};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;

/// The number of drawings whose strokes are kept.
const MOST_KNOWN: usize = 64;

/// The strokes of the drawings that were asked for last, as the pointer asks again and again.
#[derive(Default)]
pub(super) struct Known(RefCell<VecDeque<(Arc<Object>, Rc<Ink>)>>);

impl PagePainter {
    /// The strokes of a drawing of ink as they are seen, with places from the corner of its frame.
    pub fn ink(&self, document: &Document, object: &Arc<Object>) -> Option<Rc<Ink>> {
        let Object::Drawing(drawing) = &**object else {
            return None;
        };
        if !drawing.is_ink() {
            return None;
        }
        let mut known = self.strokes.0.borrow_mut();
        let found = known.iter().find(|(known, _)| Arc::ptr_eq(known, object));
        if let Some((_, ink)) = found {
            return Some(ink.clone());
        }
        let ink = Rc::new(document.ink_in(drawing)?);
        known.truncate(MOST_KNOWN - 1);
        known.push_front((object.clone(), ink.clone()));
        Some(ink)
    }
}

/// Draws a stroke in pixels, with the place of its first unit at the corner of the scene. Over other
/// visuals a text marker cannot mix its color with what is below, and is pale instead.
pub fn draw_stroke(
    scene: &mut Scene,
    stroke: &InkStroke,
    render: &dyn IPlatformRenderInterface,
    mixes: bool,
) {
    let unit = emu(EMU_PER_INK_UNIT);
    let point = |(x, y): (f64, f64)| Point::new(x * unit, y * unit);
    let brush = &*stroke.brush;
    let [red, green, blue] = brush.color;
    let alpha = match brush.is_highlighter && !mixes {
        true => brush.opacity * 0.5,
        false => brush.opacity,
    };
    let color = Rgba::from_rgb(u32::from_be_bytes([0, red, green, blue]));
    let is_mixed = brush.is_highlighter && mixes;
    let paint = solid_brush(Rgba {
        alpha: if is_mixed { 1.0 } else { alpha },
        ..color
    });
    let mut builder = render.create_stream_geometry_builder(None);
    let mut drawn = Scene::new();
    let target = if is_mixed { &mut drawn } else { &mut *scene };
    match stroke.shape() {
        InkShape::Line { points, width } => {
            let Some((first, curves)) = points.split_first() else {
                return;
            };
            builder.begin_figure(point(*first), false);
            for pair in curves.as_chunks::<2>().0 {
                builder.quadratic_bezier_to(point(pair[0]), point(pair[1]), true);
            }
            builder.end_figure(false);
            let pen = ImmutablePen::new(
                Some(paint),
                width * unit,
                None,
                PenLineCap::Round,
                PenLineJoin::Round,
                10.0,
            );
            target.geometry(&finished(builder), None, Some(Rc::new(pen)));
        }
        InkShape::Areas(areas) => {
            builder.set_fill_rule(FillRule::NonZero);
            for area in &areas {
                let Some((first, others)) = area.split_first() else {
                    continue;
                };
                builder.begin_figure(point(*first), true);
                others
                    .iter()
                    .for_each(|&corner| builder.line_to(point(corner), true));
                builder.end_figure(true);
            }
            target.geometry(&finished(builder), Some(paint), None);
        }
    }
    if is_mixed {
        scene.group(Group {
            layer: Some(Layer {
                blend: BitmapBlendingMode::Multiply,
                opacity: alpha,
            }),
            content: Rc::new(drawn),
            ..Group::default()
        });
    }
}

fn finished(
    mut builder: Box<dyn ferroui_rendering_contracts::platform::IStreamGeometryBuilder>,
) -> Arc<dyn IGeometryImpl> {
    let geometry = builder.to_geometry();
    builder.dispose();
    geometry
}

impl Sheet<'_> {
    /// Draws the ink a `w14:contentPart` leads to in a frame. The frame has the places of the pen;
    /// the lines keep their width when it is made larger.
    pub(super) fn content_part(&self, scene: &mut Scene, item: &Element, frame: &Transform2D) {
        let document = &self.context.document;
        let Some(ink) = document.ink_of(item) else {
            return;
        };
        scene.transformed(&Rc::new(self.ink_scene(&ink, frame)), frame.matrix());
    }

    fn ink_scene(&self, ink: &Ink, frame: &Transform2D) -> Scene {
        let mut scene = Scene::new();
        let Some(([left, top, ..], own)) = ink.bounds().zip(ink.size()) else {
            return scene;
        };
        let size = frame.size();
        let scale = (size.width / emu(own.0), size.height / emu(own.1));
        let place =
            |from: i32, start: i32, scale: f64| (f64::from(from - start) * scale).round() as i32;
        for stroke in &ink.strokes {
            let point = |point: &InkPoint| InkPoint {
                x: place(point.x, left, scale.0),
                y: place(point.y, top, scale.1),
                ..*point
            };
            let stroke = InkStroke {
                brush: stroke.brush.clone(),
                points: stroke.points.iter().map(point).collect(),
            };
            draw_stroke(&mut scene, &stroke, &*self.ink.render, true);
        }
        scene
    }
}
