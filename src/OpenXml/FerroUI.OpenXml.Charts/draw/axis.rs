//! An axis: its labels, where it is, and how it is drawn.

use super::data::FormatCache;
use super::format::Object;
use super::scale::{clean, Automatic, Scale, ScaleKind};
use super::text::{Block, TextLook};
use super::{paths, Canvas, Part, Region};
use crate::model::{Axis, Categories, ChartText, Crossing, Numbers, TickLabels, TickMark, Title};
use ferroui_drawingml::drawing::Scene;
use ferroui_geometry::{Point, Rect, Size};

/// The length of a tick, and the distance of the labels from it.
const TICK: f64 = 5.0;
const MINOR_TICK: f64 = 3.0;
const LABEL_GAP: f64 = 4.0;
/// How much of the chart the labels may take in their direction.
const MOST_ROOM: f64 = 0.35;

/// A label at a number of its axis.
pub(crate) struct AxisLabel {
    pub number: f64,
    pub block: Block,
}

/// A label of an outer level, over the categories from `start` to before `end`.
pub(crate) struct LevelLabel {
    pub start: f64,
    pub end: f64,
    pub block: Block,
}

/// The labels of an axis, for one length of it.
#[derive(Default)]
pub(crate) struct AxisLabels {
    pub labels: Vec<AxisLabel>,
    pub turn: f64,
    /// The outer levels, the one next to the labels first.
    pub levels: Vec<Vec<LevelLabel>>,
}

/// An axis with its scale and its labels.
pub(crate) struct AxisView<'a> {
    pub axis: &'a Axis,
    pub scale: Scale,
    pub is_horizontal: bool,
    pub labels: AxisLabels,
    /// The place of its line and of its labels on the other axis, from 0 at the left or the bottom
    /// to 1, and whether the labels are on the side of the greater part.
    pub line_at: f64,
    pub labels_at: f64,
    pub labels_above: bool,
    /// The same for the ticks, which stay at the line when the labels are elsewhere.
    pub ticks_above: bool,
}

/// The direction on the screen from an axis to what is on one side of it.
fn direction(is_horizontal: bool, is_above: bool) -> f64 {
    if is_horizontal == is_above {
        -1.0
    } else {
        1.0
    }
}

/// The room at the four sides of the plot area.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Sides {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Sides {
    pub fn cover(&mut self, other: Sides) {
        self.left = self.left.max(other.left);
        self.top = self.top.max(other.top);
        self.right = self.right.max(other.right);
        self.bottom = self.bottom.max(other.bottom);
    }

    /// What is left of a rectangle, at least a part of it.
    pub fn within(self, area: Rect) -> Rect {
        let fit = |start: f64, end: f64, size: f64| {
            let scale = if start + end > size * 0.8 { size * 0.8 / (start + end) } else { 1.0 };
            (start * scale, size - (start + end) * scale)
        };
        let (x, width) = fit(self.left, self.right, area.width);
        let (y, height) = fit(self.top, self.bottom, area.height);
        Rect::new(area.x + x, area.y + y, width, height)
    }
}

/// What the labels of an axis are made from.
#[derive(Clone, Copy)]
pub(crate) struct LabelSource<'a> {
    /// The data of the first series, for the format that is linked to it.
    pub numbers: Option<&'a Numbers>,
    pub categories: Option<&'a Categories>,
    /// The values are parts of a whole.
    pub is_percent: bool,
}

impl AxisLabels {
    /// The size of the largest label as it is turned.
    pub fn largest(&self) -> Size {
        self.labels
            .iter()
            .map(|label| label.block.turned(self.turn))
            .fold(Size::default(), |a, b| Size::new(a.width.max(b.width), a.height.max(b.height)))
    }

    fn level_size(&self) -> f64 {
        let depth = |level: &Vec<LevelLabel>| level.iter().map(|label| label.block.size.height).fold(0.0, f64::max) + LABEL_GAP;
        self.levels.iter().map(depth).sum()
    }

    /// The room across the axis.
    fn depth(&self, is_horizontal: bool) -> f64 {
        let largest = self.largest();
        let own = if is_horizontal { largest.height } else { largest.width };
        own + self.level_size()
    }
}

impl<'a> AxisView<'a> {
    /// An axis that crosses `other`.
    pub fn new(axis: &'a Axis, scale: Scale, other: &Scale, is_horizontal: bool) -> Self {
        let is_category = matches!(other.kind, ScaleKind::Category | ScaleKind::Date { .. });
        let number = match axis.crossing {
            Crossing::Automatic if is_category => other.minimum,
            Crossing::Automatic => other.base(),
            Crossing::Minimum => other.minimum,
            Crossing::Maximum => other.maximum,
            // A category is crossed before it, unless the values are in its middle.
            Crossing::At(number) if other.kind == ScaleKind::Category && other.minimum < 1.0 => number - 0.5,
            Crossing::At(number) => other.number(number),
        };
        let number = other.clamp(number);
        let is_at_end = number >= other.maximum && axis.crossing != Crossing::Automatic;
        let (labels_at, is_high) = match axis.tick_labels {
            TickLabels::Low => (other.minimum, false),
            TickLabels::High => (other.maximum, true),
            _ => (number, is_at_end),
        };
        Self {
            axis,
            scale,
            is_horizontal,
            labels: AxisLabels::default(),
            line_at: other.part(number),
            labels_at: other.part(labels_at),
            labels_above: is_high != other.is_reversed,
            ticks_above: is_at_end != other.is_reversed,
        }
    }

    fn tick_length(mark: TickMark, length: f64) -> f64 {
        if matches!(mark, TickMark::Outside | TickMark::Cross) {
            length
        } else {
            0.0
        }
    }

    /// From the line to the labels.
    fn label_gap(&self) -> f64 {
        let is_beside_line = self.axis.tick_labels == TickLabels::NextTo;
        let tick = if is_beside_line { Self::tick_length(self.axis.major_tick, TICK) } else { 0.0 };
        tick + LABEL_GAP * self.axis.label_offset / 100.0
    }

    /// The room that the axis needs outside of a plot area of a size, without its title.
    pub fn sides(&self, plot: Size) -> Sides {
        let mut sides = Sides::default();
        if self.axis.is_deleted {
            return sides;
        }
        let across = if self.is_horizontal { plot.height } else { plot.width };
        let inside = if self.labels_above { 1.0 - self.labels_at } else { self.labels_at } * across;
        let depth = self.labels.depth(self.is_horizontal);
        let room = if depth > 0.0 { (depth + self.label_gap() - inside).max(0.0) } else { TICK };
        match (self.is_horizontal, self.labels_above) {
            (true, false) => sides.bottom = room,
            (true, true) => sides.top = room,
            (false, false) => sides.left = room,
            (false, true) => sides.right = room,
        }
        // Half of a label at an end may be beyond it.
        let length = if self.is_horizontal { plot.width } else { plot.height };
        for label in &self.labels.labels {
            let size = label.block.turned(self.labels.turn);
            let at = self.scale.part(label.number) * length;
            if self.is_horizontal {
                let (left, right) = match self.labels.turn {
                    turn if turn < 0.0 => (size.width, size.height.min(size.width) / 2.0),
                    turn if turn > 0.0 => (size.height.min(size.width) / 2.0, size.width),
                    _ => (size.width / 2.0, size.width / 2.0),
                };
                sides.left = sides.left.max(left - at);
                sides.right = sides.right.max(right - (length - at));
            } else {
                sides.bottom = sides.bottom.max(size.height / 2.0 - at);
                sides.top = sides.top.max(size.height / 2.0 - (length - at));
            }
        }
        sides
    }

    /// The place of a number along the axis in a plot area.
    pub fn along(&self, number: f64, plot: Rect) -> f64 {
        let part = self.scale.part(number);
        if self.is_horizontal {
            plot.x + part * plot.width
        } else {
            plot.bottom() - part * plot.height
        }
    }

    /// The place of a part of the other axis.
    fn across(&self, part: f64, plot: Rect) -> f64 {
        if self.is_horizontal {
            plot.bottom() - part * plot.height
        } else {
            plot.x + part * plot.width
        }
    }

    /// A point of the axis from its place along and across.
    fn point(&self, along: f64, across: f64) -> Point {
        if self.is_horizontal {
            Point::new(along, across)
        } else {
            Point::new(across, along)
        }
    }
}

impl<'a> Canvas<'a> {
    /// How the labels of an axis look.
    pub fn axis_look(&self, axis: &Axis) -> TextLook {
        self.base.with(axis.text.as_deref())
    }

    /// The scale of an axis with values for a length of it.
    pub fn value_scale(
        &self,
        axis: &Axis,
        range: Option<(f64, f64)>,
        source: &LabelSource<'_>,
        is_horizontal: bool,
        length: f64,
        is_tight: bool,
    ) -> Scale {
        let look = self.axis_look(axis);
        let line = self.line_height(&look);
        let fit = |size: f64| (length / size.max(1.0)).floor().max(1.0) as usize;
        let automatic = |most_intervals| Automatic { range, most_intervals, is_tight: is_tight || source.is_percent };
        if !is_horizontal {
            return Scale::of_values(axis, automatic(fit(line * 1.25)));
        }
        // How many labels fit depends on how wide they are, and that on which ones there are.
        let scale = Scale::of_values(axis, automatic(10));
        let ticks = scale.ticks(false);
        let texts = self.value_texts(axis, &[*ticks.first().unwrap_or(&0.0), *ticks.last().unwrap_or(&0.0)], source);
        let widest = texts.iter().map(|text| self.plain_block(text, &look, None).size.width).fold(0.0, f64::max);
        Scale::of_values(axis, automatic(fit(widest + line * 0.6)))
    }

    /// The texts of numbers on an axis.
    fn value_texts(&self, axis: &Axis, numbers: &[f64], source: &LabelSource<'_>) -> Vec<String> {
        let linked = || source.numbers.and_then(|numbers| numbers.format.as_deref());
        let code = if axis.is_format_linked && source.is_percent {
            "0%"
        } else if axis.is_format_linked {
            linked().or(axis.number_format.as_deref()).unwrap_or("General")
        } else {
            axis.number_format.as_deref().unwrap_or("General")
        };
        let divisor = axis.display_unit.as_ref().map_or(1.0, |unit| unit.divisor);
        let mut formats = FormatCache::default();
        numbers.iter().map(|number| self.number_text(clean(*number / divisor), formats.get(code))).collect()
    }

    /// The labels of an axis with values.
    pub fn value_labels(&self, axis: &Axis, scale: &Scale, source: &LabelSource<'_>) -> AxisLabels {
        if axis.is_deleted || axis.tick_labels == TickLabels::None {
            return AxisLabels::default();
        }
        let look = self.axis_look(axis);
        let ticks = scale.ticks(false);
        let texts = self.value_texts(axis, &ticks, source);
        let labels = ticks
            .iter()
            .zip(texts)
            .map(|(number, text)| AxisLabel { number: *number, block: self.plain_block(&text, &look, None) })
            .collect();
        AxisLabels { labels, turn: look.turn.unwrap_or(0.0), levels: Vec::new() }
    }

    /// The labels of an axis with categories or dates, for a length of it.
    pub fn category_labels(
        &self,
        axis: &Axis,
        scale: &Scale,
        source: &LabelSource<'_>,
        is_horizontal: bool,
        length: f64,
    ) -> AxisLabels {
        if axis.is_deleted || axis.tick_labels == TickLabels::None {
            return AxisLabels::default();
        }
        let look = self.axis_look(axis);
        let line = self.line_height(&look).max(1.0);
        let format = axis.number_format.as_deref().filter(|_| !axis.is_format_linked);
        // The labels that have room when they are turned upright, as numbers of the axis.
        let (numbers, slot): (Vec<f64>, f64) = match scale.kind {
            ScaleKind::Date { .. } => {
                let ticks = scale.ticks(false);
                let slot = length / (ticks.len().max(1)) as f64;
                (ticks, slot)
            }
            _ => {
                let count = source.categories.map_or(scale.maximum.floor() as usize, Categories::len);
                let slot = length * scale.slot();
                let skip = axis.label_skip.map_or((line / slot).ceil().max(1.0) as usize, |skip| skip as usize);
                ((0..count).step_by(skip).map(|index| (index + 1) as f64).collect(), slot * skip as f64)
            }
        };
        let text = |number: f64| match scale.kind {
            ScaleKind::Date { .. } => match source.categories {
                Some(Categories::Numbers(numbers)) => self.format_number(scale.date(number), format, Some(numbers), 0),
                _ => self.format_number(scale.date(number), format, None, 0),
            },
            _ => self.category_text(source.categories, number as usize - 1, format),
        };
        let texts: Vec<String> = numbers.iter().map(|number| text(*number)).collect();
        let (most_width, most_height) = (self.size.width * MOST_ROOM, self.size.height * MOST_ROOM);
        let levels = self.levels(axis, source, &look);
        if !is_horizontal {
            let turn = look.turn.unwrap_or(0.0);
            let width = (turn == 0.0).then_some(most_width);
            let labels = numbers.iter().zip(&texts).map(|(number, text)| AxisLabel {
                number: *number,
                block: self.fitted_block(text, &look, width.unwrap_or(most_height), slot),
            });
            return AxisLabels { labels: labels.collect(), turn, levels };
        }
        let blocks: Vec<Block> = texts.iter().map(|text| self.plain_block(text, &look, None)).collect();
        let widest = blocks.iter().map(|block| block.size.width).fold(0.0, f64::max);
        let gap = line * 0.25;
        let is_upright = look.turn.is_none_or(|turn| turn == 0.0);
        if is_upright {
            if widest + gap <= slot {
                return labelled(&numbers, blocks, 0.0, levels);
            }
            // The labels break between their words where that is enough.
            let wrapped: Vec<Block> =
                texts.iter().map(|text| self.plain_block(text, &look, Some((slot - gap).max(1.0)))).collect();
            let fits = |block: &Block| block.size.width <= slot && block.size.height <= most_height.min(line * 5.0);
            let word_fits = |word: &str| self.plain_block(word, &look, None).size.width <= slot - gap;
            let words_fit = || texts.iter().all(|text| text.split_whitespace().all(word_fits));
            if slot > line && wrapped.iter().all(fits) && words_fit() {
                return labelled(&numbers, wrapped, 0.0, levels);
            }
            if look.turn.is_some() || !levels.is_empty() {
                // They have to stay upright, so some of them are left out.
                let skip = if axis.label_skip.is_some() && levels.is_empty() {
                    1
                } else {
                    ((widest + gap) / slot).ceil().max(1.0) as usize
                };
                let kept = numbers.iter().zip(blocks).step_by(skip);
                let labels = kept.map(|(number, block)| AxisLabel { number: *number, block }).collect();
                return AxisLabels { labels, turn: 0.0, levels };
            }
        }
        let turn = match look.turn {
            Some(turn) if turn != 0.0 => turn,
            _ if slot >= line * 1.3 => -45.0,
            _ => -90.0,
        };
        let (sin, _) = turn.to_radians().sin_cos();
        let skip = match axis.label_skip {
            Some(_) => 1,
            None => (line / (slot * sin.abs().max(0.1))).ceil().max(1.0) as usize,
        };
        let longest = most_height / sin.abs().max(0.1);
        let labels = numbers
            .iter()
            .zip(texts)
            .step_by(skip)
            .map(|(number, text)| AxisLabel { number: *number, block: self.fitted_block(&text, &look, longest, 0.0) });
        AxisLabels { labels: labels.collect(), turn, levels }
    }

    /// The text in a width: wrapped where there is a height for more lines, and cut off otherwise.
    fn fitted_block(&self, text: &str, look: &TextLook, width: f64, height: f64) -> Block {
        let block = self.plain_block(text, look, None);
        if block.size.width <= width {
            return block;
        }
        let wrapped = self.plain_block(text, look, Some(width));
        if wrapped.size.height <= height && wrapped.size.width <= width {
            return wrapped;
        }
        let characters: Vec<char> = text.chars().collect();
        let mut keep = (characters.len() as f64 * width / block.size.width) as usize;
        loop {
            let cut: String = characters[..keep].iter().collect::<String>().trim_end().to_owned() + "…";
            let block = self.plain_block(&cut, look, None);
            if block.size.width <= width || keep == 0 {
                return block;
            }
            keep -= 1;
        }
    }

    fn levels(&self, axis: &Axis, source: &LabelSource<'_>, look: &TextLook) -> Vec<Vec<LevelLabel>> {
        let Some(Categories::Texts(texts)) = source.categories.filter(|_| !axis.has_one_level) else {
            return Vec::new();
        };
        let label = |level: &[Option<std::sync::Arc<str>>]| -> Vec<LevelLabel> {
            let starts: Vec<usize> = (0..level.len()).filter(|index| level[*index].is_some()).collect();
            starts
                .iter()
                .enumerate()
                .map(|(index, start)| LevelLabel {
                    start: *start as f64 + 0.5,
                    end: starts.get(index + 1).copied().unwrap_or(texts.count) as f64 + 0.5,
                    block: self.plain_block(level[*start].as_deref().unwrap_or_default(), look, None),
                })
                .collect()
        };
        // No more levels than a chart has room for.
        let most = (self.size.height.min(self.size.width) * MOST_ROOM / self.line_height(look).max(1.0)) as usize;
        texts.levels.iter().skip(1).take(most).map(|level| label(level)).collect()
    }

    /// Draws the lines over the plot area at the ticks of an axis.
    pub fn grid(&mut self, view: &AxisView<'_>, plot: Rect) {
        for (is_minor, properties) in [(true, &view.axis.minor_grid), (false, &view.axis.major_grid)] {
            let Some(properties) = properties else { continue };
            let object = if is_minor { Object::MinorGrid } else { Object::MajorGrid };
            let look = self.formats.object(properties, object);
            let (start, end) = if view.is_horizontal { (plot.y, plot.bottom()) } else { (plot.x, plot.right()) };
            let lines: Vec<(Point, Point)> = self
                .tick_numbers(view, is_minor)
                .into_iter()
                .map(|number| sharp(view.along(number, plot)))
                .map(|along| (view.point(along, start), view.point(along, end)))
                .collect();
            let mut scene = Scene::new();
            self.line(&mut scene, &paths::segments(lines.iter().copied()), &look);
            let id = view.axis.id;
            let part = if is_minor { Part::MinorGrid(id) } else { Part::MajorGrid(id) };
            self.add(part, scene, Region::None);
            for (from, to) in lines {
                self.add(part, Scene::new(), Region::Line(vec![from, to]));
            }
        }
    }

    /// The numbers with a tick.
    fn tick_numbers(&self, view: &AxisView<'_>, is_minor: bool) -> Vec<f64> {
        let mut scale = view.scale;
        if scale.kind == ScaleKind::Category {
            scale.major = f64::from(view.axis.mark_skip.unwrap_or(1));
            if is_minor {
                // Halves of the categories.
                let count = (scale.maximum - scale.minimum).round() as usize * 2;
                return (0..=count).map(|index| scale.minimum + index as f64 / 2.0).collect();
            }
        }
        let ticks = scale.ticks(is_minor);
        match scale.kind {
            // Ticks are at the ends of a unit of time, as they are between categories.
            ScaleKind::Date { .. } if scale.minimum.fract() != 0.0 => {
                ticks.into_iter().map(|tick| tick - 0.5).chain([scale.maximum]).collect()
            }
            _ => ticks,
        }
    }

    /// Draws the line of an axis and its ticks.
    pub fn axis_line(&mut self, view: &AxisView<'_>, plot: Rect) {
        if view.axis.is_deleted {
            return;
        }
        let look = self.formats.object(&view.axis.properties, Object::Axis);
        let across = sharp(view.across(view.line_at, plot));
        let outward = direction(view.is_horizontal, view.ticks_above);
        let (start, end) = if view.is_horizontal { (plot.x, plot.right()) } else { (plot.y, plot.bottom()) };
        let mut lines = vec![(view.point(start, across), view.point(end, across))];
        for (is_minor, mark, length) in [(true, view.axis.minor_tick, MINOR_TICK), (false, view.axis.major_tick, TICK)] {
            let (out, inner) = match mark {
                TickMark::None => continue,
                TickMark::Outside => (length, 0.0),
                TickMark::Inside => (0.0, length),
                TickMark::Cross => (length, length),
            };
            lines.extend(self.tick_numbers(view, is_minor).into_iter().map(|number| {
                let along = sharp(view.along(number, plot));
                (view.point(along, across + outward * out), view.point(along, across - outward * inner))
            }));
        }
        let mut scene = Scene::new();
        self.line(&mut scene, &paths::segments(lines.iter().copied()), &look);
        self.add(Part::Axis(view.axis.id), scene, Region::Line(vec![lines[0].0, lines[0].1]));
    }

    /// Draws the labels of an axis and its title.
    pub fn axis_texts(&mut self, view: &AxisView<'_>, plot: Rect) {
        if view.axis.is_deleted {
            return;
        }
        let across = view.across(view.labels_at, plot);
        let sign = direction(view.is_horizontal, view.labels_above);
        let mut scene = Scene::new();
        let mut covered: Option<Rect> = None;
        let start = across + sign * view.label_gap();
        for label in &view.labels.labels {
            let along = view.along(label.number, plot);
            let center = label_center(view, &label.block, along, start, sign);
            label.block.draw(&mut scene, center, view.labels.turn);
            let size = label.block.turned(view.labels.turn);
            let area = Rect::new(center.x - size.width / 2.0, center.y - size.height / 2.0, size.width, size.height);
            covered = Some(covered.map_or(area, |covered| covered.union(area)));
        }
        let largest = view.labels.largest();
        let mut depth = if view.is_horizontal { largest.height } else { largest.width };
        let line = self.formats.object(&view.axis.properties, Object::Axis);
        for level in &view.labels.levels {
            let height = level.iter().map(|label| label.block.size.height).fold(0.0, f64::max);
            let (near, far) = (start + sign * depth, start + sign * (depth + height + LABEL_GAP));
            // Of labels and lines that are closer than they have room, some are left out.
            let (mut last_label, mut last_line) = (None::<(f64, f64)>, None::<f64>);
            let mut lines = Vec::new();
            for label in level {
                let (from, to) = (view.along(label.start, plot), view.along(label.end, plot));
                let (middle, half) = ((from + to) / 2.0, label.block.size.width / 2.0);
                if last_label.is_none_or(|(start, end)| middle - half > end || middle + half < start) {
                    let center = view.point(middle, (near + far) / 2.0);
                    label.block.draw(&mut scene, center, if view.is_horizontal { 0.0 } else { -90.0 });
                    last_label = Some((middle - half, middle + half));
                }
                // The lines that divide the groups go down from the axis.
                for along in [from, to] {
                    if last_line.is_none_or(|last| (along - last).abs() > 3.0) {
                        lines.push((view.point(sharp(along), across), view.point(sharp(along), far)));
                        last_line = Some(along);
                    }
                }
            }
            self.line(&mut scene, &paths::segments(lines), &line);
            depth += height + LABEL_GAP;
        }
        if let Some(area) = covered {
            self.add(Part::Axis(view.axis.id), scene, Region::Rectangle(area));
        }
    }

    /// The title of an axis as it is laid out, with its turn.
    pub fn axis_title(&self, axis: &Axis, is_horizontal: bool, length: f64) -> Option<(Block, f64)> {
        let title = axis.title.as_ref().filter(|_| !axis.is_deleted)?;
        Some(self.title_block(title, "Axis Title", is_horizontal, length))
    }

    fn title_block(&self, title: &Title, default: &str, is_horizontal: bool, length: f64) -> (Block, f64) {
        let mut look = self.base.clone().with_bold();
        look.turn = None;
        let look = look.with(title.text_properties.as_deref());
        let text = title.text.clone().unwrap_or_else(|| ChartText::Cell { formula: "".into(), text: default.into() });
        let block = self.chart_text(&text, &look, Some(length.max(self.size.height * 0.5)), &|_| None);
        let own = match &text {
            ChartText::Rich(body) => look.with(Some(body)).turn,
            ChartText::Cell { .. } => look.turn,
        };
        (block, own.unwrap_or(if is_horizontal { 0.0 } else { -90.0 }))
    }

    /// The unit that the labels of an axis are in, as it is laid out.
    pub fn unit_title(&self, axis: &Axis, is_horizontal: bool, length: f64) -> Option<(Block, f64)> {
        let unit = axis.display_unit.as_ref().filter(|_| !axis.is_deleted)?;
        let label = unit.label.as_ref()?;
        Some(self.title_block(label, unit.name, is_horizontal, length))
    }

    /// Draws the title of an axis beside what its labels take (`depth`).
    pub fn draw_axis_title(&mut self, view: &AxisView<'_>, title: (Block, f64), depth: f64, plot: Rect) {
        let Some(model) = &view.axis.title else { return };
        let (block, turn) = title;
        let insets = Self::text_insets();
        let size = block.turned(turn);
        let (width, height) = (size.width + 2.0 * insets.width, size.height + 2.0 * insets.height);
        let center = plot.center();
        let automatic = match (view.is_horizontal, view.labels_above) {
            (true, false) => Rect::new(center.x - width / 2.0, plot.bottom() + depth, width, height),
            (true, true) => Rect::new(center.x - width / 2.0, plot.y - depth - height, width, height),
            (false, false) => Rect::new(plot.x - depth - width, center.y - height / 2.0, width, height),
            (false, true) => Rect::new(plot.right() + depth, center.y - height / 2.0, width, height),
        };
        let area = model.layout.map_or(automatic, |layout| layout.apply(automatic, self.size));
        self.draw_title(Part::AxisTitle(view.axis.id), model, &block, turn, area);
    }

    /// Draws the unit of an axis at the end of its labels.
    pub fn draw_unit(&mut self, view: &AxisView<'_>, unit: (Block, f64), depth: f64, plot: Rect) {
        let Some(model) = view.axis.display_unit.as_ref().and_then(|unit| unit.label.as_ref()) else { return };
        let (block, turn) = unit;
        let insets = Self::text_insets();
        let size = block.turned(turn);
        let (width, height) = (size.width + 2.0 * insets.width, size.height + 2.0 * insets.height);
        let automatic = match (view.is_horizontal, view.labels_above) {
            (true, false) => Rect::new(plot.right() - width, plot.bottom() + depth, width, height),
            (true, true) => Rect::new(plot.right() - width, plot.y - depth - height, width, height),
            (false, false) => Rect::new(plot.x - depth - width, plot.y, width, height),
            (false, true) => Rect::new(plot.right() + depth, plot.y, width, height),
        };
        let area = model.layout.map_or(automatic, |layout| layout.apply(automatic, self.size));
        self.draw_title(Part::AxisUnit(view.axis.id), model, &block, turn, area);
    }
}

fn labelled(numbers: &[f64], blocks: Vec<Block>, turn: f64, levels: Vec<Vec<LevelLabel>>) -> AxisLabels {
    let labels = numbers.iter().zip(blocks).map(|(number, block)| AxisLabel { number: *number, block }).collect();
    AxisLabels { labels, turn, levels }
}

/// The middle of a label. A turned label points to its tick with the end that is nearer to it.
fn label_center(view: &AxisView<'_>, block: &Block, along: f64, start: f64, sign: f64) -> Point {
    let turn = view.labels.turn;
    let size = block.turned(turn);
    if !view.is_horizontal {
        return Point::new(start + sign * size.width / 2.0, along);
    }
    let across = start + sign * size.height / 2.0;
    if turn == 0.0 || turn.abs() == 90.0 {
        return Point::new(along, across);
    }
    let shift = block.size.width / 2.0 * turn.to_radians().cos() * turn.signum() * sign;
    Point::new(along + shift, across)
}

/// A place in the middle of a pixel, where a thin line is sharp.
pub(crate) fn sharp(place: f64) -> f64 {
    place.floor() + 0.5
}
