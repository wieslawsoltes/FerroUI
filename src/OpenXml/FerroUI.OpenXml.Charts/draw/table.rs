//! The table with the values under the axis of the categories.

use super::cartesian::PlotPlane;
use super::format::Object;
use super::legend::Key;
use super::scale::Scale;
use super::text::Block;
use super::{paths, Canvas, Part, Region};
use ferroui_drawingml::drawing::Scene;
use ferroui_geometry::{Point, Rect, Size};

/// The most values that are laid out.
const MOST_CELLS: usize = 2_000;

pub(crate) struct Table {
    header: Vec<Block>,
    rows: Vec<(Option<Key>, Block, Vec<Block>)>,
    header_height: f64,
    row_height: f64,
    names_width: f64,
    key_width: f64,
}

impl Table {
    /// The size under the plot area, without the names beside it.
    pub fn size(&self) -> Size {
        Size::new(0.0, self.header_height + self.row_height * self.rows.len() as f64)
    }

    pub fn names_width(&self) -> f64 {
        self.names_width
    }
}

impl Canvas<'_> {
    pub fn data_table(&self, plane: &PlotPlane<'_>, scale: &Scale, width: f64) -> Option<Table> {
        let model = self.space.chart.plot.table.as_ref()?;
        let look = self.base.with(model.text.as_deref());
        let line = self.line_height(&look);
        let count = (1.0 / scale.slot()).round().max(1.0) as usize;
        let series: Vec<_> = self.space.series().collect();
        if count * series.len().max(1) > MOST_CELLS {
            return None;
        }
        let slot = (width / count as f64 - 4.0).max(1.0);
        let source = plane.source();
        let format = plane.category.number_format.as_deref().filter(|_| !plane.category.is_format_linked);
        let header: Vec<Block> = (0..count)
            .map(|index| self.category_text(source.categories, index, format))
            .map(|text| self.plain_block(&text, &look, Some(slot)))
            .collect();
        let rows: Vec<(Option<Key>, Block, Vec<Block>)> = series
            .iter()
            .map(|(group, series)| {
                let cells = (0..count).map(|index| {
                    let text = match series.values.values.get(index) {
                        Some(Some(value)) => self.format_number(*value, None, Some(&series.values), index),
                        _ => String::new(),
                    };
                    self.plain_block(&text, &look, None)
                });
                (
                    model.has_keys.then(|| self.key(*group, series, None)),
                    self.plain_block(&self.series_name(series), &look, Some(self.size.width * 0.25)),
                    cells.collect(),
                )
            })
            .collect();
        let tallest = |blocks: &mut dyn Iterator<Item = &Block>| blocks.map(|block| block.size.height).fold(line, f64::max);
        let key_width = if model.has_keys { line * 1.6 } else { 0.0 };
        Some(Table {
            header_height: tallest(&mut header.iter()) + 4.0,
            row_height: tallest(&mut rows.iter().map(|(_, name, _)| name)) + 2.0,
            names_width: rows.iter().map(|(_, name, _)| name.size.width).fold(0.0, f64::max) + key_width + 8.0,
            header,
            rows,
            key_width,
        })
    }

    pub fn draw_table(&mut self, table: &Table, plot: Rect) {
        let Some(model) = &self.space.chart.plot.table else { return };
        let look = self.formats.object(&model.properties, Object::DataTable);
        let (left, right) = (plot.x - table.names_width, plot.right());
        let (top, height) = (plot.bottom(), table.size().height);
        let first = top + table.header_height;
        let row = |index: usize| first + index as f64 * table.row_height;
        let slot = plot.width / table.header.len().max(1) as f64;
        let mut lines = Vec::new();
        let sharp = super::axis::sharp;
        let mut horizontal = |from: f64, y: f64| lines.push((Point::new(from, sharp(y)), Point::new(right, sharp(y))));
        if model.has_horizontal_lines {
            (0..table.rows.len()).for_each(|index| horizontal(left, row(index)));
        }
        if model.has_outline {
            horizontal(plot.x, top);
            horizontal(left, first);
            horizontal(left, top + height);
        }
        let mut vertical = |x: f64, from: f64| {
            lines.push((Point::new(sharp(x), from), Point::new(sharp(x), top + height)));
        };
        if model.has_vertical_lines {
            (1..table.header.len()).for_each(|index| vertical(plot.x + index as f64 * slot, top));
            vertical(plot.x, top);
        }
        if model.has_outline {
            vertical(left, first);
            vertical(plot.x, top);
            vertical(right, top);
        }
        let area = Rect::new(left, top, right - left, height);
        let mut scene = Scene::new();
        self.paint(
            &mut scene,
            &paths::rectangle(area),
            area,
            &ferroui_drawingml::properties::Appearance { line: None, ..look.clone() },
        );
        self.line(&mut scene, &paths::segments(lines), &look);
        let center = |index: usize| plot.x + (index as f64 + 0.5) * slot;
        for (index, block) in table.header.iter().enumerate() {
            block.draw(&mut scene, Point::new(center(index), top + table.header_height / 2.0), 0.0);
        }
        for (index, (key, name, cells)) in table.rows.iter().enumerate() {
            let middle = row(index) + table.row_height / 2.0;
            if let Some(key) = key {
                let height = table.row_height * 0.4;
                let area = Rect::new(left + 4.0, middle - height / 2.0, table.key_width - 6.0, height);
                self.draw_key(&mut scene, key, area);
            }
            name.draw(&mut scene, Point::new(left + table.key_width + 4.0 + name.size.width / 2.0, middle), 0.0);
            for (column, cell) in cells.iter().enumerate() {
                cell.draw(&mut scene, Point::new(center(column), middle), 0.0);
            }
        }
        self.add(Part::DataTable, scene, Region::Rectangle(area));
    }
}
