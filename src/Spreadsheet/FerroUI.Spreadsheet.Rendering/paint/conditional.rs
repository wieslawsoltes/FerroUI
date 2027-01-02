//! Data bars and icons.

use super::icons::draw_icon;
use super::Tile;
use crate::cache::{Cache, Line};
use crate::canvas::Canvas;
use ferroui_geometry::{Point, Rect, RelativePoint, RelativeUnit};
use ferroui_graphics_contracts::color::Color;
use ferroui_rendering_contracts::media::immutable::{ImmutableGradientStop, ImmutableLinearGradientBrush};
use ferroui_rendering_contracts::media::{GradientSpreadMethod, IBrush};
use ferroui_spreadsheet_core::conditional::Bar;
use ferroui_spreadsheet_core::style::{BorderStyle, HorizontalAlignment, VerticalAlignment};
use std::rc::Rc;

/// Bars fade from their color to this share of it.
const FADED: f64 = 0.1;

fn faded(color: u32) -> u32 {
    let mix = |shift: u32| {
        let channel = f64::from(color >> shift & 0xFF);
        ((channel * FADED + 255.0 * (1.0 - FADED)).round() as u32) << shift
    };
    0xFF00_0000 | mix(16) | mix(8) | mix(0)
}

fn bar_brush(cache: &Cache, color: u32, is_gradient: bool, is_from_right: bool) -> Rc<dyn IBrush> {
    if !is_gradient {
        return cache.brush(color);
    }
    let stops = [(0.0, color), (1.0, faded(color))].map(|(at, color)| ImmutableGradientStop::new(at, Color::from_uint32(color)));
    let (start, end) = if is_from_right { (1.0, 0.0) } else { (0.0, 1.0) };
    let point = |x: f64| Some(RelativePoint::new(x, 0.0, RelativeUnit::Relative));
    Rc::new(ImmutableLinearGradientBrush::new(&stops, 1.0, None, None, GradientSpreadMethod::Pad, point(start), point(end), None))
}

impl Tile<'_> {
    pub(super) fn draw_bars(&self, canvas: &mut dyn Canvas) {
        self.each_cell(|_, slot, area| {
            if let Some(bar) = slot.conditional.as_ref().and_then(|look| look.bar.as_ref()) {
                self.draw_bar(canvas, bar, area);
            }
        });
    }

    fn draw_bar(&self, canvas: &mut dyn Canvas, bar: &Bar, [left, top, right, bottom]: [i64; 4]) {
        let (cache, grid, unit) = (self.painter.cache, self.grid, self.space.unit);
        let inner = [left + grid, top + grid, right - 2 * grid, bottom - 2 * grid];
        let Some(visible) = self.space.cut(inner) else { return };
        let area = self.space.rect(inner);
        let whole = |length: f64| (length / unit).round() * unit;
        let (start, end) = (whole(area.x + area.width * bar.start), whole(area.x + area.width * bar.end));
        let format = &bar.format;
        let paper = cache.colors().paper;
        let (fill, border) = match bar.is_negative {
            true => (format.negative_color.unwrap_or(format.color), format.negative_border_color.or(format.border_color)),
            false => (format.color, format.border_color),
        };
        let is_cut = visible != inner;
        if is_cut {
            canvas.push_clip(self.space.rect(visible));
        }
        if end > start {
            let brush = bar_brush(cache, cache.color(fill, paper), format.is_gradient, bar.is_from_right);
            let target = Rect::new(start, area.y, end - start, area.height);
            canvas.fill(&brush, target);
            if let Some(color) = border {
                let brush = cache.brush(cache.color(color, cache.colors().ink));
                let line = grid as f64 * unit;
                canvas.fill(&brush, Rect::new(target.x, target.y, target.width, line));
                canvas.fill(&brush, Rect::new(target.x, target.bottom() - line, target.width, line));
                canvas.fill(&brush, Rect::new(target.x, target.y, line, target.height));
                canvas.fill(&brush, Rect::new(target.right() - line, target.y, line, target.height));
            }
        }
        // The axis is only drawn where bars go to both sides of it.
        if let Some(axis) = bar.axis.filter(|axis| *axis > 0.0 && *axis < 1.0) {
            let color = format.axis_color.map_or(cache.colors().ink, |color| cache.color(color, cache.colors().ink));
            let pen = cache.pen(Line { style: BorderStyle::Dashed, color }, grid as i32, &[3 * grid as i32, 2 * grid as i32], 0, unit);
            let x = whole(area.x + area.width * axis) + grid as f64 * unit / 2.0;
            canvas.line(&pen, Point::new(x, area.y - grid as f64 * unit), Point::new(x, area.bottom() + grid as f64 * unit));
        }
        if is_cut {
            canvas.pop();
        }
    }

    pub(super) fn draw_icons(&self, canvas: &mut dyn Canvas) {
        self.each_cell(|_, slot, [left, top, right, bottom]| {
            let Some(look) = &slot.conditional else { return };
            let Some(icon) = look.icon else { return };
            let alignment = &slot.look.alignment;
            let pad = (2.0 * self.painter.layout.scale.pixels()).round() as i64;
            let (width, height) = (right - left - self.grid, bottom - top - self.grid);
            let side = (i64::from(slot.look.font.ascent + slot.look.font.descent) * 9 / 10).min(width).min(height).max(1);
            // An icon alone stands where the value would be.
            let from = match alignment.horizontal {
                HorizontalAlignment::Center if look.hides_value => left + (width - side) / 2,
                HorizontalAlignment::Right if look.hides_value => left + width - side - pad,
                _ => left + pad.min((width - side).max(0)),
            };
            let over = match alignment.vertical {
                VerticalAlignment::Top => top + (pad / 2).min((height - side).max(0)),
                VerticalAlignment::Center => top + (height - side) / 2,
                _ => bottom - self.grid - side - (pad / 2).min((height - side).max(0)),
            };
            let area = [from, over, from + side, over + side];
            let Some(visible) = self.space.cut(area) else { return };
            let is_cut = visible != area;
            if is_cut {
                canvas.push_clip(self.space.rect(visible));
            }
            draw_icon(self.painter.cache, canvas, icon, self.space.rect(area));
            if is_cut {
                canvas.pop();
            }
        });
    }
}
