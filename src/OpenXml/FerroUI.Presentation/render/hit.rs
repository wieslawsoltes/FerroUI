//! Which shape is at a point.

use super::lay_out::{LaidShape, LaidSheet};
use super::SlideRenderer;
use crate::model::ShapeContent;
use ferroui_drawingml::color::Rgba;
use ferroui_drawingml::drawing::solid_brush;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::{build_geometry, PathFill, ShapePath};
use ferroui_geometry::{Point, Rect};
use ferroui_openxml::units::emu_to_pixels;
use ferroui_rendering_contracts::media::immutable::ImmutablePen;
use ferroui_rendering_contracts::media::{PenLineCap, PenLineJoin};
use std::rc::Rc;

/// Where in a shape a point is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitPart {
    /// On its outline or in its fill: what moves the shape.
    Body,
    /// In the text, or where it can be.
    Text,
}

/// The shape at a point.
pub struct Hit {
    /// The groups around the shape, from the outermost one, and then the shape itself.
    pub path: Vec<Rc<LaidShape>>,
    pub part: HitPart,
}

impl Hit {
    pub fn shape(&self) -> &Rc<LaidShape> {
        &self.path[self.path.len() - 1]
    }
}

impl SlideRenderer {
    /// The frontmost shape of the sheet at a point. `tolerance` is how far beside a line a point
    /// still is on it.
    pub fn hit(&self, sheet: &LaidSheet, point: Point, tolerance: f64) -> Option<Hit> {
        let (path, part) = self.hit_in(&sheet.shapes, point, tolerance)?;
        Some(Hit { path, part })
    }

    fn hit_in(&self, shapes: &[Rc<LaidShape>], point: Point, tolerance: f64) -> Option<(Vec<Rc<LaidShape>>, HitPart)> {
        shapes.iter().rev().filter(|laid| !laid.shape.is_hidden).find_map(|laid| {
            if let Some((mut path, part)) = self.hit_in(&laid.children, point, tolerance) {
                path.insert(0, Rc::clone(laid));
                return Some((path, part));
            }
            if laid.shape.is_group() {
                return None;
            }
            let part = self.hit_part(laid, point, tolerance)?;
            Some((vec![Rc::clone(laid)], part))
        })
    }

    /// Where in one shape a point of the sheet is.
    pub fn hit_part(&self, laid: &LaidShape, point: Point, tolerance: f64) -> Option<HitPart> {
        let own = point * laid.to_sheet().try_invert()?;
        let area = Rect::from_size(laid.size());
        if !matches!(laid.shape.content, ShapeContent::Shape | ShapeContent::Connector) {
            let is_inside = match &laid.table {
                Some(table) => Rect::from_size(table.size()).inflate(tolerance).contains(own),
                None => area.inflate(tolerance).contains(own),
            };
            let in_text = laid.table.is_some() && area.deflate(tolerance).contains(own);
            return is_inside.then_some(if in_text { HitPart::Text } else { HitPart::Body });
        }
        let is_text = laid.text.as_ref().is_some_and(|text| {
            let point = text.transform.try_invert().map_or(own, |back| own * back);
            let has_text = text.is_prompt || laid.shape.text.as_ref().is_some_and(|text| !text.is_empty());
            // An empty text box is found in all of its area: there is nothing else to see of it.
            has_text && text.layout.bounds().inflate(1.0).contains(point)
                || (laid.shape.is_text_box() || laid.shape.placeholder.is_some())
                    && text.area.deflate(tolerance).contains(point)
        });
        if is_text {
            return Some(HitPart::Text);
        }
        if area.inflate(tolerance + 20.0).contains(own) {
            let has_fill = laid.shape.uses_background
                || laid.shape.content == ShapeContent::Shape
                    && laid.appearance.fill.as_ref().is_some_and(|fill| fill.value != Fill::None);
            let filled: Vec<&ShapePath> =
                laid.geometry.paths.iter().filter(|path| path.fill != PathFill::None).collect();
            if has_fill && !filled.is_empty() && build_geometry(&*self.render, filled, true).fill_contains(own) {
                return Some(HitPart::Body);
            }
        }
        let width = laid.appearance.line.as_ref().and_then(|line| line.value.width).unwrap_or(0);
        let reach = emu_to_pixels(width) + 2.0 * tolerance;
        let brush = solid_brush(Rgba::BLACK);
        let pen = ImmutablePen::new(Some(brush), reach, None, PenLineCap::Round, PenLineJoin::Round, 10.0);
        let outline = build_geometry(&*self.render, &laid.geometry.paths, false);
        outline.stroke_contains(Some(&pen), own).then_some(HitPart::Body)
    }

    /// The shapes that are inside of a rectangle with all of their area, from the back to the front.
    pub fn inside(&self, sheet: &LaidSheet, area: Rect) -> Vec<u32> {
        let is_inside = |laid: &&Rc<LaidShape>| {
            let bounds = laid.bounds();
            !laid.shape.is_hidden
                && bounds.x >= area.x
                && bounds.y >= area.y
                && bounds.right() <= area.right()
                && bounds.bottom() <= area.bottom()
        };
        sheet.shapes.iter().filter(is_inside).map(|laid| laid.shape.id).collect()
    }
}
