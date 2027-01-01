//! The labels of the points.

use super::format::Object;
use super::text::Block;
use super::{paths, Canvas, Part, Region};
use crate::model::{DataLabels, LabelFormat, LabelPosition, ManualLayout, PointLabel, Series};
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::properties::ShapeProperties;
use ferroui_drawingml::text::Field;
use ferroui_geometry::{Point, Rect, Size};
use std::sync::Arc;

/// What a label can say about its point.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct PointValue<'a> {
    pub value: f64,
    /// The code of the format of the value.
    pub format: Option<&'a str>,
    /// The part of the whole, for a pie.
    pub percent: Option<f64>,
    pub size: Option<f64>,
}

/// What a label is beside.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Anchor {
    /// A bar that grows to the right or upward, or the other way when it is below its base.
    Bar { area: Rect, is_horizontal: bool, is_below: bool },
    /// A point with a symbol of a size.
    Point { at: Point, radius: f64 },
    /// A part of a pie: its middle, the direction from there in radians, and its radii.
    Slice { center: Point, angle: f64, inner: f64, outer: f64 },
}

/// A label that is laid out.
pub(crate) struct PointText {
    pub block: Block,
    pub turn: f64,
    pub position: Option<LabelPosition>,
    pub layout: Option<ManualLayout>,
    properties: Option<Arc<ShapeProperties>>,
}

const INSETS: Size = Size::new(4.0, 2.0);

impl PointText {
    pub fn size(&self) -> Size {
        let size = self.block.turned(self.turn);
        Size::new(size.width + 2.0 * INSETS.width, size.height + 2.0 * INSETS.height)
    }

    /// The rectangle of the label beside its point.
    pub fn place(&self, anchor: Anchor, default: LabelPosition) -> Rect {
        self.place_at(anchor, self.position.unwrap_or(default))
    }

    pub fn place_at(&self, anchor: Anchor, position: LabelPosition) -> Rect {
        let size = self.size();
        let center = match anchor {
            Anchor::Bar { area, is_horizontal, is_below } => {
                let middle = area.center();
                let (length, extent) = if is_horizontal { (area.width, size.width) } else { (area.height, size.height) };
                // From the middle of the bar, in its direction.
                let shift = match position {
                    LabelPosition::OutsideEnd => length / 2.0 + extent / 2.0,
                    LabelPosition::InsideEnd => length / 2.0 - extent / 2.0,
                    LabelPosition::InsideBase => extent / 2.0 - length / 2.0,
                    _ => 0.0,
                };
                let shift = if is_below { -shift } else { shift };
                if is_horizontal {
                    Point::new(middle.x + shift, middle.y)
                } else {
                    Point::new(middle.x, middle.y - shift)
                }
            }
            Anchor::Point { at, radius } => {
                let (x, y) = (size.width / 2.0 + radius, size.height / 2.0 + radius);
                match position {
                    LabelPosition::Left => Point::new(at.x - x, at.y),
                    LabelPosition::Right => Point::new(at.x + x, at.y),
                    LabelPosition::Top | LabelPosition::OutsideEnd => Point::new(at.x, at.y - y),
                    LabelPosition::Bottom => Point::new(at.x, at.y + y),
                    _ => at,
                }
            }
            Anchor::Slice { center, angle, inner, outer } => {
                let (sin, cos) = angle.sin_cos();
                // How far the box reaches from its middle in the direction of the part.
                let reach = (size.width / 2.0 * cos.abs() + size.height / 2.0 * sin.abs())
                    .min(f64::hypot(size.width, size.height) / 2.0);
                let distance = match position {
                    LabelPosition::OutsideEnd => outer + reach,
                    LabelPosition::InsideEnd => outer - reach,
                    LabelPosition::InsideBase => inner + reach,
                    _ => (inner + outer) / 2.0,
                };
                Point::new(center.x + cos * distance, center.y + sin * distance)
            }
        };
        Rect::new(center.x - size.width / 2.0, center.y - size.height / 2.0, size.width, size.height)
    }
}

/// What a label says, from its own format and those it inherits.
fn merged<'a>(formats: impl Iterator<Item = &'a LabelFormat>) -> LabelFormat {
    let mut result = LabelFormat::default();
    for (index, format) in formats.enumerate() {
        macro_rules! take {
            ($($field:ident),+) => { $(if result.$field.is_none() { result.$field.clone_from(&format.$field); })+ };
        }
        if index == 0 {
            result.is_deleted = format.is_deleted;
        }
        take!(
            position, shows_key, shows_value, shows_category, shows_series, shows_percent, shows_size, shows_range,
            separator, number_format, properties, text
        );
    }
    result
}

impl Canvas<'_> {
    /// The labels of a series, from itself or from its group.
    pub fn labels_of<'s>(&'s self, group: usize, series: &'s Series) -> Option<&'s Arc<DataLabels>> {
        let labels = series.labels.as_ref().or(self.space.chart.plot.groups[group].labels.as_ref())?;
        (!labels.format.is_deleted || !labels.points.is_empty()).then_some(labels)
    }

    /// The label of a point, when it has one.
    pub fn point_text(
        &self,
        group: usize,
        series: &Series,
        point: usize,
        value: &PointValue<'_>,
        width: Option<f64>,
    ) -> Option<PointText> {
        let labels = self.labels_of(group, series)?;
        let own = labels.points.iter().find(|label| label.index as usize == point);
        let format = merged(own.map(|label| &label.format).into_iter().chain([&labels.format]));
        if format.is_deleted {
            return None;
        }
        let code = format.number_format.as_deref();
        let category = || self.category_text(series.categories.as_ref(), point, None);
        let percent = || {
            let code = code.filter(|code| code.contains('%')).unwrap_or("0%");
            value.percent.map(|percent| self.format_number(percent, Some(code), None, 0)).unwrap_or_default()
        };
        // Where a percentage is shown too, the format is the one of the percentage.
        let value_code = code.filter(|code| format.shows_percent != Some(true) || !code.contains('%'));
        let value_text = || self.format_number(value.value, value_code.or(value.format), None, 0);
        let size = || self.format_number(value.size.unwrap_or(0.0), code, series.sizes.as_ref(), point);
        let range = || labels.range.get(point).and_then(|text| text.as_deref()).unwrap_or_default().to_owned();
        let look = self.base.with(format.text.as_deref());
        let block = if let Some(PointLabel { text: Some(text), .. }) = own {
            let field = |field: &Field| {
                Some(match field.kind.as_deref()? {
                    "VALUE" | "YVALUE" => value_text(),
                    "CATEGORYNAME" | "XVALUE" => category(),
                    "SERIESNAME" => self.series_name(series),
                    "PERCENTAGE" => percent(),
                    "BUBBLESIZE" => size(),
                    "CELLRANGE" => range(),
                    _ => return None,
                })
            };
            self.rich_block(text, &look, width, &field)
        } else {
            let is_on = |flag: Option<bool>| flag == Some(true);
            let mut parts = Vec::new();
            if is_on(format.shows_range) {
                parts.push(range());
            }
            if is_on(format.shows_series) {
                parts.push(self.series_name(series));
            }
            if is_on(format.shows_category) {
                parts.push(category());
            }
            if is_on(format.shows_value) {
                parts.push(value_text());
            }
            if is_on(format.shows_percent) {
                parts.push(percent());
            }
            if is_on(format.shows_size) {
                parts.push(size());
            }
            if parts.is_empty() {
                return None;
            }
            let is_value_and_percent = parts.len() == 2 && is_on(format.shows_percent) && value.percent.is_some();
            let default = if is_value_and_percent { "\n" } else { ", " };
            self.plain_block(&parts.join(format.separator.as_deref().unwrap_or(default)), &look, width)
        };
        let typed = own.and_then(|label| label.text.as_deref());
        Some(PointText {
            block,
            turn: look.with(typed).turn.unwrap_or(0.0),
            position: format.position,
            layout: own.and_then(|label| label.layout),
            properties: format.properties,
        })
    }

    /// Draws a label into its rectangle, or to where the user has moved it from there.
    pub fn draw_label(&mut self, part: Part, text: &PointText, automatic: Rect) -> Rect {
        let area = text.layout.map_or(automatic, |layout| layout.apply(automatic, self.size));
        let mut scene = Scene::new();
        if let Some(properties) = &text.properties {
            let look = self.formats.object(properties, Object::Text);
            self.paint(&mut scene, &paths::rectangle(area), area, &look);
        }
        text.block.draw_in(&mut scene, area, text.turn);
        self.add(part, scene, Region::Rectangle(area));
        area
    }
}
