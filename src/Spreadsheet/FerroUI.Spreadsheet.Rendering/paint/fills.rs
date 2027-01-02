//! Grid lines and the fills of cells.

use super::Tile;
use crate::cache::Paint;
use crate::canvas::Canvas;
use ferroui_drawingml::color::{ColorMap, DrawingColor};
use ferroui_drawingml::drawing::{fill_brush, NoImages, PaintArea, Painter};
use ferroui_drawingml::fill::{
    Fill, GradientFill, GradientKind, GradientPath, GradientStop, PatternFill, PatternKind, RelativeInsets,
};
use ferroui_drawingml::properties::ThemeContext;
use ferroui_geometry::Rect;
use ferroui_rendering_contracts::media::IBrush;
use ferroui_spreadsheet_core::style::PatternType;
use std::rc::Rc;

/// A rectangle of cells with one fill.
struct Run {
    paint: Paint,
    area: [i64; 4],
}

impl Tile<'_> {
    pub(super) fn draw_grid(&self, canvas: &mut dyn Canvas) {
        if !self.painter.options.grid_lines {
            return;
        }
        let colors = self.painter.cache.colors();
        let color = self.painter.sheet.view.grid_color.map_or(colors.grid, |color| self.painter.cache.color(color, colors.grid));
        let brush = self.painter.cache.brush(color);
        let [left, top, right, bottom] = self.space.bounds;
        let (has_left, has_top) = self.painter.options.edges;
        let (left, top) = (if has_left { left } else { left.max(0) }, if has_top { top } else { top.max(0) });
        if has_top {
            canvas.fill(&brush, self.space.rect([left, top, right, top + self.grid]));
        }
        if has_left {
            canvas.fill(&brush, self.space.rect([left, top, left + self.grid, bottom]));
        }
        // So small that there would be only lines.
        let is_too_small = |(start, end): (i64, i64)| end - start < 3 * self.grid;
        for row in self.own_rows().filter(|row| !is_too_small(self.row_pixels(*row))) {
            let end = self.row_pixels(row).1;
            canvas.fill(&brush, self.space.rect([left, end - self.grid, right, end]));
        }
        for column in self.own_columns().filter(|column| !is_too_small(self.column_pixels(*column))) {
            let end = self.column_pixels(column).1;
            canvas.fill(&brush, self.space.rect([end - self.grid, top, end, bottom]));
        }
    }

    /// Fills cover the grid lines on all sides of their cells. Of two fills side by side the one at
    /// the right or below has the line between them.
    pub(super) fn draw_fills(&self, canvas: &mut dyn Canvas) {
        let paper = self.painter.cache.colors().paper;
        if self.painter.options.grid_lines {
            for index in 0..self.merges.len() {
                let (range, slot) = self.merged(index as u16);
                let [left, top, right, bottom] = self.painter.layout.pixels(range);
                if slot.paint() == Paint::None {
                    if let Some(area) = self.space.cut([left, top, right - self.grid, bottom - self.grid]) {
                        canvas.fill(&self.painter.cache.brush(paper), self.space.rect(area));
                    }
                }
            }
        }
        // The runs of the row above, which go on where the row has the same.
        let (mut open, mut row_runs): (Vec<Run>, Vec<Run>) = (Vec::new(), Vec::new());
        for row in 1..self.rows.len() {
            if self.rows[row] == super::NONE {
                break;
            }
            let (top, bottom) = self.row_pixels(row);
            let top = top - self.grid;
            for column in 1..self.columns.len() {
                if self.columns[column] == super::NONE {
                    break;
                }
                let paint = self.paint(row, column);
                if paint == Paint::None {
                    continue;
                }
                let yields = |row: usize, column: usize| {
                    row < self.rows.len() && column < self.columns.len() && {
                        let other = self.paint(row, column);
                        other != Paint::None && other != paint
                    }
                };
                let (left, right) = self.column_pixels(column);
                let (left, right) = (left - self.grid, right - if yields(row, column + 1) { self.grid } else { 0 });
                let bottom = bottom - if yields(row + 1, column) { self.grid } else { 0 };
                // A gradient belongs to its cell.
                let area = match &paint {
                    Paint::Gradient(_) => {
                        let [left, top, right, bottom] = self.cell_pixels(row, column);
                        self.fill(canvas, &paint, [left - self.grid, top - self.grid, right, bottom]);
                        continue;
                    }
                    _ => [left, top, right, bottom],
                };
                match row_runs.last_mut() {
                    Some(run) if run.paint == paint && run.area[3] == bottom && run.area[2] >= left => run.area[2] = right,
                    _ => row_runs.push(Run { paint, area }),
                }
            }
            for run in std::mem::take(&mut open) {
                let goes_on = row_runs.iter_mut().find(|next| {
                    next.paint == run.paint
                        && next.area[0] == run.area[0]
                        && next.area[2] == run.area[2]
                        && run.area[3] >= next.area[1]
                });
                match goes_on {
                    Some(next) => next.area[1] = run.area[1],
                    None => self.fill(canvas, &run.paint, run.area),
                }
            }
            open = std::mem::take(&mut row_runs);
        }
        for run in open {
            self.fill(canvas, &run.paint, run.area);
        }
    }

    fn fill(&self, canvas: &mut dyn Canvas, paint: &Paint, area: [i64; 4]) {
        let Some(visible) = self.space.cut(area) else { return };
        let target = self.space.rect(visible);
        let brush = match paint {
            Paint::None => None,
            Paint::Solid(color) => Some(self.painter.cache.brush(*color)),
            _ => self.rich_brush(paint, self.space.rect(area), target),
        };
        if let Some(brush) = brush {
            canvas.fill(&brush, target);
        }
    }

    /// The brush of a pattern or a gradient, as the drawings of Office have them too.
    fn rich_brush(&self, paint: &Paint, bounds: Rect, target: Rect) -> Option<Rc<dyn IBrush>> {
        let cache = self.painter.cache;
        let color = |value: u32| DrawingColor::rgb(value & 0xFF_FFFF);
        let fill = match paint {
            Paint::Pattern { pattern, foreground, background } => Fill::Pattern(Box::new(PatternFill {
                kind: pattern_kind(*pattern),
                foreground: color(*foreground),
                background: color(*background),
            })),
            Paint::Gradient(gradient) => {
                let part = |value: f64| (value * 100_000.0).round() as i32;
                let kind = match &gradient.path {
                    Some([left, top, right, bottom]) => GradientKind::Path {
                        path: GradientPath::Rectangle,
                        fill_to: RelativeInsets {
                            left: part(left.0),
                            top: part(top.0),
                            right: part(1.0 - right.0),
                            bottom: part(1.0 - bottom.0),
                        },
                    },
                    None => GradientKind::Linear { angle: (gradient.angle.0 * 60_000.0).round() as i32, is_scaled: true },
                };
                let stops = gradient.stops.iter().map(|(position, stop)| GradientStop {
                    position: part(position.0),
                    color: color(cache.color(*stop, cache.colors().paper)),
                });
                let mut fill = GradientFill::linear(0.0, []);
                fill.stops = stops.collect();
                fill.kind = kind;
                Fill::Gradient(fill.into())
            }
            _ => return None,
        };
        let painter = Painter {
            render: &*cache.render,
            images: &cache.images,
            source: &NoImages,
            context: ThemeContext { theme: &cache.theme, map: &ColorMap::default() },
        };
        let area = PaintArea { target, ..PaintArea::new(bounds) };
        fill_brush(&painter, &fill, &painter.context.colors(None), &area).map(|brush| brush as Rc<dyn IBrush>)
    }
}

fn pattern_kind(pattern: PatternType) -> PatternKind {
    match pattern {
        PatternType::None | PatternType::Solid | PatternType::DarkGray => PatternKind::Percent75,
        PatternType::Gray125 => PatternKind::Percent10,
        PatternType::Gray0625 => PatternKind::Percent5,
        PatternType::LightGray => PatternKind::Percent25,
        PatternType::MediumGray => PatternKind::Percent50,
        PatternType::DarkHorizontal => PatternKind::DarkHorizontal,
        PatternType::DarkVertical => PatternKind::DarkVertical,
        PatternType::DarkDown => PatternKind::DarkDownwardDiagonal,
        PatternType::DarkUp => PatternKind::DarkUpwardDiagonal,
        PatternType::DarkGrid => PatternKind::SmallCheckerboard,
        PatternType::DarkTrellis => PatternKind::Trellis,
        PatternType::LightHorizontal => PatternKind::LightHorizontal,
        PatternType::LightVertical => PatternKind::LightVertical,
        PatternType::LightDown => PatternKind::LightDownwardDiagonal,
        PatternType::LightUp => PatternKind::LightUpwardDiagonal,
        PatternType::LightGrid => PatternKind::SmallGrid,
        PatternType::LightTrellis => PatternKind::OpenDiamond,
    }
}
