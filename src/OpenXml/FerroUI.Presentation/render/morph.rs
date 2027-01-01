//! The morph transition: what is on both slides moves from its place on the one to that on the
//! other.

use super::animated::drawing_color;
use super::lay_out::{LaidShape, LaidSheet};
use super::SlideRenderer;
use crate::model::{Shape, ShapeContent};
use crate::timing::ease;
use ferroui_drawingml::color::Rgba;
use ferroui_drawingml::drawing::{Group, Layer, Scene};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::properties::Styled;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::Matrix;
use ferroui_rendering_contracts::media::imaging::BitmapBlendingMode;
use std::rc::Rc;
use std::sync::Arc;

fn faded(scene: &mut Scene, content: &Rc<Scene>, transform: Matrix, opacity: f64) {
    if opacity > 0.0 {
        let layer = (opacity < 1.0).then_some(Layer { blend: BitmapBlendingMode::SourceOver, opacity });
        scene.group(Group { transform: Some(transform), layer, content: Rc::clone(content), ..Group::default() });
    }
}

fn is_same_kind(one: &Shape, two: &Shape) -> bool {
    std::mem::discriminant(&one.content) == std::mem::discriminant(&two.content)
        && one.is_text_box() == two.is_text_box()
}

/// The shape of the slide before that becomes a shape of the next one. Names that start with `!!`
/// belong together whatever the shapes are.
fn partner(shape: &Shape, from: &[Rc<LaidShape>], used: &[bool]) -> Option<usize> {
    let find = |is_it: &dyn Fn(&Shape) -> bool| {
        from.iter().enumerate().position(|(index, laid)| !used[index] && is_it(&laid.shape))
    };
    if shape.name.starts_with("!!") {
        return find(&|other| other.name == shape.name);
    }
    let text = |shape: &Shape| shape.text.as_ref().map(|text| text.text()).filter(|text| !text.trim().is_empty());
    let own = text(shape);
    let is_free = |other: &Shape| !other.name.starts_with("!!") && is_same_kind(shape, other);
    find(&|other| is_free(other) && other.id == shape.id && other.name == shape.name && text(other) == own)
        .or_else(|| find(&|other| is_free(other) && own.is_some() && text(other) == own))
        .or_else(|| find(&|other| is_free(other) && other.name == shape.name && text(other).is_some() == own.is_some()))
}

/// A place between two others.
fn between(from: &Transform2D, to: &Transform2D, part: f64) -> Transform2D {
    let mix = |from: i64, to: i64| from + ((to - from) as f64 * part).round() as i64;
    let (one, two) = (from.bounds, to.bounds);
    let mut turn = (to.rotation_degrees() - from.rotation_degrees()).rem_euclid(360.0);
    // The shorter way around.
    if turn > 180.0 {
        turn -= 360.0;
    }
    let mut result = Transform2D {
        bounds: EmuRect::new(
            mix(one.x, two.x),
            mix(one.y, two.y),
            mix(one.width, two.width),
            mix(one.height, two.height),
        ),
        ..*to
    };
    result.set_rotation_degrees(from.rotation_degrees() + turn * part);
    result
}

impl SlideRenderer {
    /// What is seen between two slides, at a progress from 0 to 1.
    pub fn morph(&self, from: &LaidSheet, to: &LaidSheet, progress: f64) -> Scene {
        let part = ease(progress.clamp(0.0, 1.0), 0.4, 0.4);
        let mut scene = Scene::new();
        scene.append(&from.background);
        if !Rc::ptr_eq(&from.background, &to.background) {
            faded(&mut scene, &to.background, Matrix::IDENTITY, part);
        }
        for (old, new) in from.behind.iter().zip(&to.behind) {
            let is_same = Rc::ptr_eq(old, new);
            for (shapes, opacity) in
                [(old, if is_same { 0.0 } else { 1.0 - part }), (new, if is_same { 1.0 } else { part })]
            {
                for laid in shapes.iter().filter(|laid| !laid.is_left_out) {
                    faded(&mut scene, &self.scene(laid), laid.to_sheet(), opacity);
                }
            }
        }
        let mut used = vec![false; from.shapes.len()];
        for (index, laid) in from.shapes.iter().enumerate() {
            used[index] = laid.is_left_out;
        }
        let pairs: Vec<Option<usize>> = to
            .shapes
            .iter()
            .map(|laid| {
                let found = (!laid.is_left_out).then(|| partner(&laid.shape, &from.shapes, &used)).flatten();
                if let Some(index) = found {
                    used[index] = true;
                }
                found
            })
            .collect();
        for (index, laid) in from.shapes.iter().enumerate().filter(|(index, _)| !used[*index]) {
            let _ = index;
            faded(&mut scene, &self.scene(laid), laid.to_sheet(), 1.0 - part);
        }
        for (new, old) in to.shapes.iter().zip(pairs).filter(|(new, _)| !new.is_left_out) {
            match old {
                Some(old) => self.morph_shape(&mut scene, &from.shapes[old], new, part, to),
                None => faded(&mut scene, &self.scene(new), new.to_sheet(), part),
            }
        }
        scene
    }

    fn morph_shape(&self, scene: &mut Scene, old: &Rc<LaidShape>, new: &Rc<LaidShape>, part: f64, to: &LaidSheet) {
        let place = between(&old.transform, &new.transform, part);
        let is_same_geometry = old.context.geometry(&old.shape) == new.context.geometry(&new.shape);
        let text = |laid: &LaidShape| laid.shape.text.as_ref().map(|text| text.text());
        let can_change = is_same_geometry
            && text(old) == text(new)
            && match (&old.shape.content, &new.shape.content) {
                (ShapeContent::Shape, ShapeContent::Shape) => true,
                (ShapeContent::Connector, ShapeContent::Connector) => true,
                (ShapeContent::Picture(one), ShapeContent::Picture(two)) => one == two,
                _ => false,
            };
        if can_change {
            if let Some(shape) = self.shape_between(old, new, &place, part) {
                let laid = self.lay_out_changed(new, shape, to.options);
                scene.transformed(&self.scene(&laid), laid.to_sheet());
                return;
            }
        }
        // Two different things: the one fades while the other one comes, both at the same place.
        let stretched = |laid: &LaidShape| {
            let (size, target) = (laid.size(), place.size());
            let scale = |own: f64, target: f64| if own > 0.0 { target / own } else { 1.0 };
            let place = Transform2D {
                flips_horizontally: laid.transform.flips_horizontally,
                flips_vertically: laid.transform.flips_vertically,
                ..place
            };
            Matrix::create_scale(scale(size.width, target.width), scale(size.height, target.height)) * place.matrix()
        };
        let is_same = self.is_same_picture(old, new);
        if !is_same {
            faded(scene, &self.scene(old), stretched(old), 1.0 - ((part - 0.4) / 0.6).clamp(0.0, 1.0));
        }
        let opacity = if is_same { 1.0 } else { (part / 0.6).clamp(0.0, 1.0) };
        faded(scene, &self.scene(new), stretched(new), opacity);
    }

    fn is_same_picture(&self, old: &LaidShape, new: &LaidShape) -> bool {
        old.shape.content == new.shape.content && old.shape.text == new.shape.text && old.appearance == new.appearance
    }

    /// The shape of the next slide with the place, the colors and the sizes it has on the way.
    fn shape_between(&self, old: &LaidShape, new: &LaidShape, place: &Transform2D, part: f64) -> Option<Shape> {
        let mut shape = Shape::clone(&new.shape);
        shape.set_transform(Some(*place));
        let color = |laid: &LaidShape, fill: &Styled<Fill>| match &fill.value {
            Fill::Solid(color) => Some(color.resolve(&laid.context.theme_context().colors(fill.placeholder))),
            _ => None,
        };
        let mix = |one: Rgba, two: Rgba| {
            let mix = |from: f64, to: f64| from + (to - from) * part;
            drawing_color(Rgba {
                red: mix(one.red, two.red),
                green: mix(one.green, two.green),
                blue: mix(one.blue, two.blue),
                alpha: mix(one.alpha, two.alpha),
            })
        };
        let none = Styled { value: Fill::None, placeholder: None };
        let (one, two) = (old.appearance.fill.as_ref().unwrap_or(&none), new.appearance.fill.as_ref().unwrap_or(&none));
        if one != two && matches!(new.shape.content, ShapeContent::Shape) {
            // A gradient that becomes another one is a case for fading.
            shape.properties_mut().fill = Some(Fill::Solid(mix(color(old, one)?, color(new, two)?)));
        }
        if let (Some(one), Some(two)) = (&old.appearance.line, &new.appearance.line) {
            if one != two {
                let own = |laid: &LaidShape, line: &Styled<ferroui_drawingml::line::Line>| {
                    color(laid, &Styled { value: line.value.fill.clone()?, placeholder: line.placeholder })
                };
                let mut line = two.value.clone();
                if let (Some(one), Some(two)) = (own(old, one), own(new, two)) {
                    line.fill = Some(Fill::Solid(mix(one, two)));
                }
                if let (Some(one), Some(two)) = (one.value.width, two.value.width) {
                    line.width = Some(one + ((two - one) as f64 * part).round() as i64);
                }
                shape.properties_mut().line = Some(Arc::new(line));
            }
        }
        let size = |laid: &LaidShape| {
            let paragraphs = &laid.text.as_ref()?.layout.paragraphs;
            paragraphs.iter().find_map(|paragraph| paragraph.runs.first()?.size)
        };
        if let (Some(one), Some(two), Some(text)) = (size(old), size(new), &mut shape.text) {
            if one != two {
                let text = Arc::make_mut(text);
                let scale = (f64::from(one) + f64::from(two - one) * part) / f64::from(two);
                let all = text.all();
                text.change_characters(all, |characters| {
                    characters.size = Some((f64::from(characters.size.unwrap_or(two)) * scale).round() as i32);
                });
            }
        }
        Some(shape)
    }
}
