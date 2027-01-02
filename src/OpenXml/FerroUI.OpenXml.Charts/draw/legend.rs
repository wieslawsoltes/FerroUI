//! The legend: what each series, or each point, looks like.

use super::data::waterfall_class;
use super::format::{Object, Variation};
use super::paths::{self, SYMBOLS};
use super::text::Block;
use super::{Canvas, Part, Region};
use crate::model::{GroupKind, LegendPosition, Marker, MarkerSymbol, RadarStyle, Series};
use ferroui_drawingml::drawing::Scene;
use ferroui_drawingml::properties::Appearance;
use ferroui_drawingml::text::TextAlignment;
use ferroui_geometry::{Point, Rect, Size};

/// What stands for a series in the legend and in the data table.
#[derive(Clone, Default)]
pub(crate) struct Key {
    /// The form of bars and areas.
    fill: Option<Appearance>,
    line: Option<Appearance>,
    marker: Option<(MarkerSymbol, f64, Appearance)>,
}

pub(crate) struct Entry {
    index: u32,
    key: Key,
    block: Block,
}

/// A legend with the places of its entries.
pub(crate) struct LaidLegend {
    area: Rect,
    entries: Vec<(Entry, Rect)>,
    key: Size,
}

impl LaidLegend {
    pub fn area(&self) -> Rect {
        self.area
    }
}

/// The size of the symbols that say none, in points: of a series without a marker of its own, and
/// of a marker without a size.
const AUTOMATIC_MARKER: f64 = 7.0;
const DEFAULT_MARKER: f64 = 5.0;

impl Canvas<'_> {
    /// The symbol on the points of a series.
    pub fn marker(
        &self,
        series: &Series,
        point: Option<usize>,
        variation: Variation,
        is_shown: bool,
    ) -> Option<(MarkerSymbol, f64, Appearance)> {
        let own = point.and_then(|point| series.point(point)).and_then(|point| point.marker.as_ref());
        let base = series.marker.as_ref();
        let pick = |get: fn(&Marker) -> Option<MarkerSymbol>| own.and_then(get).or_else(|| base.and_then(get));
        let symbol = match pick(|marker| marker.symbol) {
            Some(MarkerSymbol::None) => return None,
            Some(MarkerSymbol::Automatic) | None if !is_shown => return None,
            Some(MarkerSymbol::Automatic) | None => SYMBOLS[variation.index % SYMBOLS.len()],
            Some(symbol) => symbol,
        };
        let size = own.and_then(|marker| marker.size).or_else(|| base?.size);
        let size = size.unwrap_or(if base.is_some() { DEFAULT_MARKER } else { AUTOMATIC_MARKER });
        let properties = match (own, base) {
            (Some(own), Some(base)) => super::inherited(&own.properties, &base.properties),
            (Some(marker), None) | (None, Some(marker)) => marker.properties.clone(),
            (None, None) => Default::default(),
        };
        Some((symbol, size * 96.0 / 72.0, self.formats.marker(&properties, variation)))
    }

    /// What stands for a series, or for one of its points.
    pub fn key(&self, group: usize, series: &Series, point: Option<(usize, usize)>) -> Key {
        let group = &self.space.chart.plot.groups[group];
        let variation = match point {
            Some((index, count)) => Variation { index, count },
            None => self.variation(series),
        };
        let point = point.map(|(index, _)| index);
        let lines = |has_markers: bool| Key {
            line: Some(self.line_look(series, point, variation)),
            marker: self.marker(series, point, variation, has_markers),
            fill: None,
        };
        match &group.kind {
            GroupKind::Line { has_markers, .. } if !group.has_depth => lines(*has_markers),
            GroupKind::Scatter | GroupKind::Stock => lines(true),
            GroupKind::Radar { style: RadarStyle::Marker } => lines(true),
            GroupKind::Radar { style: RadarStyle::Standard } => lines(false),
            _ => Key { fill: Some(self.filled_look(series, point, variation)), ..Key::default() },
        }
    }

    /// Draws what stands for a series into a rectangle.
    pub fn draw_key(&self, scene: &mut Scene, key: &Key, area: Rect) {
        let center = area.center();
        if let Some(look) = &key.fill {
            let size = area.height.min(area.width);
            let square = Rect::new((center.x - size / 2.0).round(), (center.y - size / 2.0).round(), size, size);
            // The shadow of a bar would be larger than the symbol.
            let look = Appearance { effects: None, shape: None, scene: None, ..look.clone() };
            self.paint(scene, &paths::rectangle(square), square, &look);
        }
        if let Some(look) = &key.line {
            let y = super::axis::sharp(center.y);
            let line = paths::segments([(Point::new(area.x, y), Point::new(area.right(), y))]);
            self.stroke(scene, &line, area, look);
        }
        if let Some((symbol, size, look)) = &key.marker {
            self.draw_symbol(scene, *symbol, center, size.min(area.height * 1.4), look);
        }
    }

    pub fn draw_symbol(&self, scene: &mut Scene, symbol: MarkerSymbol, center: Point, size: f64, look: &Appearance) {
        let Some(path) = paths::symbol(symbol, center, size) else { return };
        let bounds = Rect::new(center.x - size / 2.0, center.y - size / 2.0, size, size);
        if path.fill == ferroui_drawingml::geometry::PathFill::None {
            self.stroke(scene, &path, bounds, look);
        } else {
            self.paint(scene, &path, bounds, look);
        }
    }

    /// Whether the points of the only series of a group have colors of their own.
    pub fn varies(&self, group: usize) -> bool {
        let group = &self.space.chart.plot.groups[group];
        let is_pie = matches!(group.kind, GroupKind::Pie { .. } | GroupKind::Doughnut { .. } | GroupKind::PieOfPie { .. });
        let can_vary = !matches!(group.kind, GroupKind::Area { .. } | GroupKind::Stock | GroupKind::Surface { .. });
        group.varies_colors && can_vary && (is_pie || self.space.series().count() == 1)
    }

    /// The number of points of a series, those of its categories included.
    pub fn point_count(&self, series: &Series) -> usize {
        series.values.values.len().max(series.categories.as_ref().map_or(0, |categories| categories.len()))
    }

    fn legend_entries(&self, width: f64) -> Vec<Entry> {
        let Some(legend) = &self.space.chart.legend else { return Vec::new() };
        let mut look = self.base.with(legend.text.as_deref());
        look.alignment = Some(TextAlignment::Left);
        let line = self.line_height(&look);
        let mut entries = Vec::new();
        let mut add = |index: u32, text: String, key: Key| {
            let own = legend.entries.iter().find(|entry| entry.index == index);
            if own.is_some_and(|entry| entry.is_deleted) {
                return;
            }
            let look = look.with(own.and_then(|entry| entry.text.as_deref()));
            let width = width - line * if key.line.is_some() { 2.2 } else { 0.75 };
            let mut block = self.plain_block(&text, &look, None);
            if block.size.width > width + line * 0.5 {
                block = self.plain_block(&text, &look, Some(width.max(line)));
            }
            entries.push(Entry { index, key, block });
        };
        let groups = &self.space.chart.plot.groups;
        if let Some(scale) = groups.first().and_then(|group| self.surface_scale(group)) {
            let ticks = scale.ticks(false);
            let bands = ticks.len().saturating_sub(1);
            for band in 0..bands {
                let text = format!("{}-{}", self.band_text(ticks[band]), self.band_text(ticks[band + 1]));
                add(band as u32, text, Key { fill: Some(self.band_look(&groups[0], band, bands)), ..Key::default() });
            }
            return entries;
        }
        if let [group] = groups.as_slice() {
            if self.varies(0) {
                // The points have the entries, and those of all rings of a doughnut are the same.
                let Some(series) = group.series.first() else { return entries };
                let count = group.series.iter().map(|series| self.point_count(series)).max().unwrap_or(0);
                for point in 0..count.min(1000) {
                    let text = self.category_text(series.categories.as_ref(), point, None);
                    add(point as u32, text, self.key(0, series, Some((point, count))));
                }
                return entries;
            }
        }
        if let Some((group, series)) = groups.first().and_then(|group| Some((group, group.series.first()?))) {
            let key = |look: Appearance| Key { fill: Some(look), ..Key::default() };
            match group.kind {
                GroupKind::Waterfall => {
                    for (class, name) in ["Increase", "Decrease", "Total"].into_iter().enumerate() {
                        let all = 0..series.values.values.len();
                        // The columns of a class have their look from their points.
                        let point = all.into_iter().find(|point| waterfall_class(series, *point) == class);
                        add(
                            class as u32,
                            name.to_owned(),
                            key(self.filled_look(series, point, Variation { index: class, count: 3 })),
                        );
                    }
                    return entries;
                }
                GroupKind::Treemap | GroupKind::Sunburst => {
                    let branches = self.branches_of(series);
                    let count = branches.len();
                    for (index, (name, row)) in branches.into_iter().enumerate().take(1000) {
                        let look = self.branch_look(series, row, Variation { index, count });
                        let look = Appearance { line: None, ..look };
                        add(index as u32, name.to_string(), key(look));
                    }
                    return entries;
                }
                _ => {}
            }
        }
        // The line of a Pareto chart is part of the first series.
        let is_shown = |(group, _): &(usize, &Series)| !self.has_sums || *group == 0;
        let mut series: Vec<(usize, &Series)> = self.space.series().filter(is_shown).collect();
        series.sort_by_key(|(_, series)| series.order);
        let count = series.len() as u32;
        for (index, (group, series)) in series.iter().enumerate() {
            add(index as u32, self.series_name(series), self.key(*group, series, None));
        }
        // The trendlines come after the series.
        let lines = series.iter().flat_map(|(_, series)| series.trendlines.iter().map(move |line| (*series, line)));
        for (index, (series, line)) in lines.enumerate() {
            let look = self.formats.object(&line.properties, Object::Line);
            add(count + index as u32, self.trendline_name(series, line), Key { line: Some(look), ..Key::default() });
        }
        entries
    }

    /// Whether the entries go from the last series to the first, as the parts of a column are
    /// above each other.
    fn is_legend_reversed(&self, position: LegendPosition) -> bool {
        let is_beside = !matches!(position, LegendPosition::Top | LegendPosition::Bottom);
        let is_stack = |kind: &GroupKind| match kind {
            GroupKind::Bar { grouping, is_horizontal, .. } => grouping.is_stacked() && !is_horizontal,
            GroupKind::Area { grouping } => grouping.is_stacked(),
            GroupKind::Surface { .. } => true,
            _ => false,
        };
        is_beside && self.space.chart.plot.groups.iter().any(|group| is_stack(&group.kind))
    }

    /// Places the legend, and takes its room from `room`.
    pub fn legend(&mut self, room: &mut Rect) -> Option<LaidLegend> {
        let legend = self.space.chart.legend.as_ref()?;
        let position = legend.position;
        if self.is_extended && position == LegendPosition::Top && room.y > 10.0 {
            // There is more air below the title.
            (room.y, room.height) = (room.y + 7.0, (room.height - 7.0).max(1.0));
        }
        let is_row = matches!(position, LegendPosition::Top | LegendPosition::Bottom);
        let most = if is_row { room.width * 0.9 } else { self.size.width * 0.4 };
        let manual = legend.layout.filter(|layout| layout.width.is_some() && layout.height.is_some());
        let manual = manual.map(|layout| layout.apply(*room, self.size));
        let mut entries = self.legend_entries(manual.map_or(most, |area| area.width - 4.0));
        if self.is_legend_reversed(position) {
            entries.reverse();
        }
        if entries.is_empty() {
            return None;
        }
        let line = self.line_height(&self.base.with(legend.text.as_deref()));
        let has_lines = entries.iter().any(|entry| entry.key.line.is_some());
        let symbol = if self.is_extended { line * 0.55 } else { line * 0.45 };
        let key = Size::new(if has_lines { line * 1.9 } else { symbol }, symbol);
        let gap = line * 0.3;
        let cell = entries.iter().fold(Size::default(), |cell, entry| {
            Size::new(cell.width.max(key.width + gap + entry.block.size.width), cell.height.max(entry.block.size.height))
        });
        let between = Size::new(if self.is_extended { line * 0.55 } else { line * 0.8 }, line * 0.25);
        let count = entries.len();
        let insets = Self::text_insets();
        let insets = Size::new(insets.width.min(3.0), insets.height.min(2.0));
        let columns_in = |width: f64| {
            (((width - 2.0 * insets.width + between.width) / (cell.width + between.width)).floor().max(1.0) as usize).min(count)
        };
        let columns = match manual {
            Some(area) => columns_in(area.width),
            None if is_row => columns_in(most),
            None => {
                let rows = ((room.height - 2.0 * insets.height + between.height) / (cell.height + between.height))
                    .floor()
                    .max(1.0) as usize;
                count.div_ceil(rows).min(columns_in(most))
            }
        };
        if manual.is_none() {
            // A legend that is larger than the chart has no more entries than it has room for.
            let rows = ((room.height - 2.0 * insets.height) / (cell.height + between.height)).max(1.0) as usize;
            entries.truncate(rows * columns);
        }
        let count = entries.len();
        let rows = count.div_ceil(columns);
        // In one row, every entry takes the room it needs.
        let widths: Vec<f64> = if rows == 1 {
            entries.iter().map(|entry| key.width + gap + entry.block.size.width).collect()
        } else {
            vec![cell.width; columns]
        };
        let heights: Vec<f64> =
            entries.chunks(columns).map(|row| row.iter().map(|entry| entry.block.size.height).fold(line, f64::max)).collect();
        let all: f64 = heights.iter().sum();
        // A legend with a size of its own may have less room between its rows.
        let between = Size::new(
            between.width,
            match manual {
                Some(area) if rows > 1 => {
                    ((area.height - 2.0 * insets.height - all) / (rows - 1) as f64).clamp(0.0, between.height)
                }
                _ => between.height,
            },
        );
        let content = Size::new(
            widths.iter().sum::<f64>() + between.width * (widths.len().saturating_sub(1)) as f64,
            all + between.height * (rows - 1) as f64,
        );
        let size = Size::new(content.width + 2.0 * insets.width, content.height + 2.0 * insets.height);
        let center = room.center();
        let x = match position {
            LegendPosition::Top | LegendPosition::Bottom => center.x - size.width / 2.0,
            LegendPosition::Left => room.x,
            _ => room.right() - size.width,
        };
        let y = match position {
            LegendPosition::Top | LegendPosition::TopRight => room.y,
            LegendPosition::Bottom => room.bottom() - size.height,
            _ => center.y - size.height / 2.0,
        };
        let automatic = Rect::new(x, y, size.width, size.height);
        let area = legend.layout.map_or(automatic, |layout| layout.apply(automatic, self.size));
        if !legend.is_overlay {
            let margin = self.margin();
            match position {
                LegendPosition::Top => {
                    room.y += size.height + margin;
                    room.height -= size.height + margin;
                }
                LegendPosition::Bottom => room.height -= size.height + margin,
                LegendPosition::Left => {
                    room.x += size.width + margin;
                    room.width -= size.width + margin;
                }
                _ => room.width -= size.width + margin,
            }
            room.width = room.width.max(1.0);
            room.height = room.height.max(1.0);
        }
        // The entries are spread over a legend that is larger than they are.
        let spread = Size::new(
            ((area.width - 2.0 * insets.width - content.width) / columns as f64).max(0.0),
            ((area.height - 2.0 * insets.height - content.height) / rows as f64).max(0.0),
        );
        let mut entries: Vec<(Entry, Rect)> = entries.into_iter().map(|entry| (entry, Rect::default())).collect();
        let mut y = area.y + insets.height + spread.height / 2.0;
        for (row, height) in entries.chunks_mut(columns).zip(&heights) {
            let mut x = area.x + insets.width + spread.width / 2.0;
            for ((_, place), width) in row.iter_mut().zip(&widths) {
                *place = Rect::new(x, y, *width, *height);
                x += width + between.width + spread.width;
            }
            y += height + between.height + spread.height;
        }
        // What does not fit into a legend with a size of its own is not in it.
        entries.retain(|(_, place)| manual.is_none() || place.center().y < area.bottom());
        Some(LaidLegend { area, entries, key })
    }

    pub fn draw_legend(&mut self, legend: LaidLegend) {
        let Some(model) = &self.space.chart.legend else { return };
        let look = self.formats.object(&model.properties, Object::Text);
        let mut scene = Scene::new();
        self.paint(&mut scene, &paths::rectangle(legend.area), legend.area, &look);
        self.add(Part::Legend, scene, Region::Rectangle(legend.area));
        for (entry, area) in &legend.entries {
            let mut scene = Scene::new();
            let key = Rect::new(area.x, area.center().y - legend.key.height / 2.0, legend.key.width, legend.key.height);
            self.draw_key(&mut scene, &entry.key, key);
            let start = area.right() - (area.width - legend.key.width) + legend.key.height * 0.66;
            let center = Point::new(start + entry.block.size.width / 2.0, area.center().y);
            entry.block.draw(&mut scene, center, 0.0);
            self.add(Part::LegendEntry(entry.index), scene, Region::Rectangle(*area));
        }
    }
}
