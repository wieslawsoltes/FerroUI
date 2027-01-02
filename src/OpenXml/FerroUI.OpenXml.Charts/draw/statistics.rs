//! Histograms and box plots: what is drawn of them is not in the file, but made from its values.

use super::scale::clean;
use crate::model::{
    BinLimit, Bins, BinsBy, Categories, ChartSpace, Group, GroupKind, Grouping, Numbers, Series, SeriesLayout, Texts,
};
use ferroui_spreadsheet_core::{CellValue, DateSystem, NumberFormat};
use std::collections::HashMap;
use std::sync::Arc;

/// More intervals than this have no room.
const MOST_INTERVALS: usize = 1_000;

/// How the values of a category are spread.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Spread {
    /// The ends of the whiskers.
    pub low: f64,
    pub high: f64,
    pub first_quartile: f64,
    pub median: f64,
    pub third_quartile: f64,
    pub mean: f64,
    /// The values beyond the whiskers, and those between them.
    pub outliers: Vec<f64>,
    pub inner: Vec<f64>,
}

impl Spread {
    fn of(mut values: Vec<f64>, layout: &SeriesLayout) -> Option<Self> {
        values.sort_by(f64::total_cmp);
        let (low, high) = (*values.first()?, *values.last()?);
        let (median, count) = (quantile(&values, 0.5, true), values.len() as f64);
        let first_quartile = quantile(&values, 0.25, layout.is_inclusive);
        let third_quartile = quantile(&values, 0.75, layout.is_inclusive);
        let reach = 1.5 * (third_quartile - first_quartile);
        let is_inner = |value: &f64| *value >= first_quartile - reach && *value <= third_quartile + reach;
        let mean = values.iter().sum::<f64>() / count;
        let (inner, outliers): (Vec<f64>, Vec<f64>) = values.into_iter().partition(is_inner);
        Some(Self {
            low: inner.first().copied().unwrap_or(low),
            high: inner.last().copied().unwrap_or(high),
            first_quartile,
            median,
            third_quartile,
            mean,
            outliers,
            inner,
        })
    }

    /// From the least to the greatest value that is drawn.
    pub fn range(&self, has_outliers: bool) -> (f64, f64) {
        let outliers = self.outliers.iter().filter(|_| has_outliers);
        outliers.fold((self.low, self.high), |(low, high), value| (low.min(*value), high.max(*value)))
    }
}

/// The value below which a part of the sorted values is.
fn quantile(values: &[f64], part: f64, is_inclusive: bool) -> f64 {
    let count = values.len() as f64;
    // The place counts from zero.
    let place = if is_inclusive { part * (count - 1.0) } else { part * (count + 1.0) - 1.0 };
    let place = place.clamp(0.0, count - 1.0);
    let (below, above) = (values[place.floor() as usize], values[place.ceil() as usize]);
    below + (above - below) * place.fract()
}

/// A chart that is drawn in the place of another one.
pub(crate) struct Derived {
    pub space: ChartSpace,
    /// The boxes of a box plot by series and category.
    pub boxes: Vec<Vec<Option<Spread>>>,
    /// The second group is the line of a Pareto chart.
    pub has_sums: bool,
}

/// The chart with the columns of a histogram or the categories of a box plot.
pub(crate) fn derive(space: &ChartSpace) -> Option<Derived> {
    let group = space.chart.plot.groups.first()?;
    let dates = if space.date_1904 { DateSystem::Date1904 } else { DateSystem::Date1900 };
    let (groups, boxes) = match group.kind {
        GroupKind::Histogram => (histogram(group, dates), Vec::new()),
        GroupKind::BoxWhisker => {
            let (group, boxes) = box_plot(group, dates);
            (vec![group], boxes)
        }
        _ => return None,
    };
    let mut space = space.clone();
    let has_sums = groups.len() > 1;
    space.chart.plot.groups = groups;
    Some(Derived { space, boxes, has_sums })
}

fn names_of(series: &Series, dates: DateSystem) -> Vec<Arc<str>> {
    let texts = |level: &Vec<Option<Arc<str>>>| level.iter().map(|text| text.clone().unwrap_or_else(|| "".into())).collect();
    match &series.categories {
        Some(Categories::Texts(texts_of)) => texts_of.levels.first().map(texts).unwrap_or_default(),
        Some(Categories::Numbers(numbers)) => {
            let text = |(index, number): (usize, &Option<f64>)| -> Arc<str> {
                let Some(number) = number else { return "".into() };
                let format = NumberFormat::parse(numbers.format_of(index).map_or("General", |code| &**code));
                format.format(&CellValue::Number(*number), dates).text.trim().into()
            };
            numbers.values.iter().enumerate().map(text).collect()
        }
        None => Vec::new(),
    }
}

/// Names, each once, and the place of each among them.
#[derive(Default)]
struct Names {
    all: Vec<Arc<str>>,
    places: HashMap<Arc<str>, usize>,
}

impl Names {
    fn place(&mut self, name: &Arc<str>) -> usize {
        *self.places.entry(name.clone()).or_insert_with(|| {
            self.all.push(name.clone());
            self.all.len() - 1
        })
    }
}

fn categories_of(names: Vec<Arc<str>>) -> Option<Categories> {
    let count = names.len();
    Some(Categories::Texts(Texts { formula: None, count, levels: vec![names.into_iter().map(Some).collect()] }))
}

fn box_plot(group: &Group, dates: DateSystem) -> (Group, Vec<Vec<Option<Spread>>>) {
    let mut names = Names::default();
    let mut all: Vec<Vec<Vec<f64>>> = Vec::new();
    let has_names = group.series.iter().any(|series| series.categories.is_some());
    for series in &group.series {
        let own = names_of(series, dates);
        let mut values: Vec<Vec<f64>> = Vec::new();
        for (index, value) in series.values.values.iter().enumerate() {
            let Some(value) = value.filter(|value| value.is_finite()) else { continue };
            let place = if has_names { names.place(own.get(index).unwrap_or(&"".into())) } else { 0 };
            if values.len() <= place {
                values.resize(place + 1, Vec::new());
            }
            values[place].push(value);
        }
        all.push(values);
    }
    let count = if has_names { names.all.len() } else { 1 };
    let mut made = group.clone();
    let mut boxes = Vec::new();
    for (series, mut values) in made.series.iter_mut().zip(all) {
        values.resize(count, Vec::new());
        let layout = series.layout();
        let own: Vec<Option<Spread>> = values.into_iter().map(|values| Spread::of(values, &layout)).collect();
        series.values.values = own.iter().map(|spread| spread.as_ref().map(|spread| spread.median)).collect();
        series.categories = has_names.then(|| categories_of(names.all.clone())).flatten();
        boxes.push(own);
    }
    (made, boxes)
}

/// The ends of intervals of one width.
struct Intervals {
    low: f64,
    high: f64,
    width: f64,
    count: usize,
    has_underflow: bool,
    has_overflow: bool,
    is_left_closed: bool,
}

impl Intervals {
    fn new(bins: Bins, values: &[f64]) -> Option<Self> {
        let (least, most) = super::data::range_of(values.iter().copied())?;
        let count = values.len() as f64;
        let mean = values.iter().sum::<f64>() / count;
        let variance = values.iter().map(|value| (value - mean).powi(2)).sum::<f64>() / (count - 1.0).max(1.0);
        let deviation = variance.sqrt();
        // The automatic limits are three deviations from the mean.
        let limit = |limit: Option<BinLimit>, automatic: f64| match limit? {
            BinLimit::Automatic => Some(automatic),
            BinLimit::At(number) => Some(number),
        };
        let underflow = limit(bins.underflow, mean - 3.0 * deviation);
        let overflow = limit(bins.overflow, mean + 3.0 * deviation).filter(|over| underflow.is_none_or(|under| *over > under));
        let low = underflow.unwrap_or(least).min(overflow.unwrap_or(f64::INFINITY));
        let high = overflow.unwrap_or(most).max(low);
        let extent = high - low;
        let inner = |all: u32| f64::from(all.saturating_sub(underflow.is_some() as u32 + overflow.is_some() as u32).max(1));
        let width = match bins.by {
            BinsBy::Width(width) => width,
            BinsBy::Count(all) => extent / inner(all),
            // Scott's rule.
            _ => round_up(3.49 * deviation / count.cbrt()),
        };
        let width = if width.is_finite() && width > 0.0 { width } else { extent.max(1.0) };
        let count = ((extent / width - 1e-9).ceil().max(1.0) as usize).min(MOST_INTERVALS);
        Some(Self {
            low,
            high,
            width,
            count,
            has_underflow: underflow.is_some(),
            has_overflow: overflow.is_some(),
            is_left_closed: bins.is_left_closed,
        })
    }

    fn place(&self, value: f64) -> usize {
        let first = usize::from(self.has_underflow);
        if self.has_underflow && (value < self.low || (value == self.low && !self.is_left_closed)) {
            return 0;
        }
        if self.has_overflow && (value > self.high || (value == self.high && self.is_left_closed)) {
            return first + self.count;
        }
        let place = (value - self.low) / self.width;
        // A value at an end is not pushed over it by the error of a division.
        let nearest = place.round();
        let place = if (place - nearest).abs() < 1e-9 * nearest.abs().max(1.0) { nearest } else { place };
        let place = if self.is_left_closed { place.floor() } else { place.ceil() - 1.0 };
        first + (place.max(0.0) as usize).min(self.count - 1)
    }

    fn names(&self, code: &str, dates: DateSystem) -> Vec<Arc<str>> {
        let format = NumberFormat::parse(code);
        // As many digits as tell the intervals apart.
        let digits = (2.0 - self.width.abs().max(f64::MIN_POSITIVE).log10().floor()).clamp(0.0, 12.0) as i32;
        let scale = 10f64.powi(digits);
        let text = |number: f64| {
            let number = clean((number * scale).round() / scale);
            format.format(&CellValue::Number(number), dates).text.trim().to_owned()
        };
        let mut names: Vec<Arc<str>> = Vec::new();
        if self.has_underflow {
            names.push(format!("{} {}", if self.is_left_closed { "<" } else { "≤" }, text(self.low)).into());
        }
        for index in 0..self.count {
            let low = self.low + index as f64 * self.width;
            let (from, to) = (text(low), text(low + self.width));
            let is_first = index == 0 && !self.has_underflow;
            let is_last = index + 1 == self.count && !self.has_overflow;
            let start = if self.is_left_closed || is_first { '[' } else { '(' };
            let end = if !self.is_left_closed || is_last { ']' } else { ')' };
            names.push(format!("{start}{from}, {to}{end}").into());
        }
        if self.has_overflow {
            names.push(format!("{} {}", if self.is_left_closed { "≥" } else { ">" }, text(self.high)).into());
        }
        names
    }
}

/// A width with two digits, not smaller.
fn round_up(number: f64) -> f64 {
    if !number.is_finite() || number <= 0.0 {
        return number;
    }
    let scale = 10f64.powi(1 - number.log10().floor() as i32);
    clean((number * scale - 1e-9).ceil() / scale)
}

fn histogram(group: &Group, dates: DateSystem) -> Vec<Group> {
    let Some(first) = group.series.first() else { return vec![group.clone()] };
    let bins = first.layout().bins;
    let values = |series: &Series| -> Vec<f64> {
        series.values.values.iter().flatten().copied().filter(|value| value.is_finite()).collect()
    };
    let (mut names, mut columns): (Vec<Arc<str>>, Vec<Vec<f64>>) = if bins.by == BinsBy::Category {
        let mut names = Names::default();
        let mut columns = Vec::new();
        for series in &group.series {
            let own = names_of(series, dates);
            let mut sums: Vec<f64> = Vec::new();
            for (index, value) in series.values.values.iter().enumerate() {
                let Some(value) = value.filter(|value| value.is_finite()) else { continue };
                let name = own.get(index).cloned().unwrap_or_else(|| (index + 1).to_string().into());
                let place = names.place(&name);
                sums.resize(sums.len().max(place + 1), 0.0);
                sums[place] += value;
            }
            columns.push(sums);
        }
        (names.all, columns)
    } else {
        let all: Vec<f64> = group.series.iter().flat_map(values).collect();
        let Some(intervals) = Intervals::new(bins, &all) else { return vec![emptied(group)] };
        let code = first.values.format.as_deref().unwrap_or("General");
        let names = intervals.names(code, dates);
        let count = |series: &Series| {
            let mut counts = vec![0.0; names.len()];
            values(series).into_iter().for_each(|value| counts[intervals.place(value)] += 1.0);
            counts
        };
        let columns = group.series.iter().map(count).collect();
        (names, columns)
    };
    columns.iter_mut().for_each(|column| column.resize(names.len(), 0.0));
    if group.series_lines.is_some() {
        // A Pareto chart goes from the highest column to the lowest.
        let mut order: Vec<usize> = (0..names.len()).collect();
        order.sort_by(|a, b| columns[0][*b].total_cmp(&columns[0][*a]));
        names = order.iter().map(|index| names[*index].clone()).collect();
        for column in &mut columns {
            *column = order.iter().map(|index| column[*index]).collect();
        }
    }
    let is_by_category = bins.by == BinsBy::Category;
    let mut made = emptied(group);
    made.axes.truncate(2);
    for (series, column) in made.series.iter_mut().zip(&columns) {
        series.categories = categories_of(names.clone());
        let format = if is_by_category { series.values.format.clone() } else { None };
        series.values = Numbers { format, values: column.iter().copied().map(Some).collect(), ..Numbers::default() };
    }
    let Some(lines) = &group.series_lines else { return vec![made] };
    let all: f64 = columns[0].iter().sum();
    let mut sum = 0.0;
    let sums = columns[0].iter().map(|value| {
        sum += value;
        Some(if all == 0.0 { 0.0 } else { sum / all })
    });
    let index = group.series.iter().map(|series| series.index + 1).max().unwrap_or(1);
    let line = Series {
        index,
        order: u32::MAX,
        name: first.name.clone(),
        properties: lines.clone(),
        categories: categories_of(names),
        values: Numbers { format: Some("0%".into()), values: sums.collect(), ..Numbers::default() },
        ..Series::default()
    };
    let line = Group {
        kind: GroupKind::Line { grouping: Grouping::Standard, has_markers: false },
        series: vec![line],
        axes: group.axes.get(2).into_iter().copied().collect(),
        labels: None,
        series_lines: None,
        ..made.clone()
    };
    vec![made, line]
}

/// The columns of a histogram without values.
fn emptied(group: &Group) -> Group {
    let mut made = group.clone();
    made.kind = GroupKind::Bar { is_horizontal: false, grouping: Grouping::Clustered, shape: Default::default() };
    made.overlap = 0.0;
    made.series_lines = None;
    for series in &mut made.series {
        series.values.values.clear();
        series.categories = None;
    }
    made
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quartiles_are_those_of_excel() {
        let values = vec![-7.0, -10.0, -28.0, 47.0, 11.0, -24.0, -24.0, 36.0, 10.0];
        let spread = Spread::of(values.clone(), &SeriesLayout::default()).expect("some values");
        assert_eq!((spread.first_quartile, spread.median, spread.third_quartile), (-24.0, -7.0, 23.5));
        assert_eq!((spread.low, spread.high), (-28.0, 47.0));
        let layout = SeriesLayout { is_inclusive: true, ..SeriesLayout::default() };
        let spread = Spread::of(values, &layout).expect("some values");
        assert_eq!((spread.first_quartile, spread.third_quartile), (-24.0, 11.0));
        let spread = Spread::of(vec![-3.0, 1.0, -6.0, 10.0, 34.0, 128.0, 22.0, -12.0, -28.0], &SeriesLayout::default());
        let spread = spread.expect("some values");
        assert_eq!((spread.outliers.as_slice(), spread.high), ([128.0].as_slice(), 34.0));
        assert_eq!(Spread::of(Vec::new(), &layout), None);
        assert_eq!(Spread::of(vec![5.0], &layout).expect("a value").median, 5.0);
    }

    #[test]
    fn intervals_close_on_the_side_that_is_asked_for() {
        let values = [1.0, 2.0, 3.0, 4.0, 5.0, 9.0];
        let bins = Bins { by: BinsBy::Width(4.0), ..Bins::default() };
        let of = |bins: Bins| {
            let intervals = Intervals::new(bins, &values).expect("some values");
            let mut counts = vec![0; intervals.names("General", DateSystem::Date1900).len()];
            values.iter().for_each(|value| counts[intervals.place(*value)] += 1);
            (intervals.names("General", DateSystem::Date1900).join(" "), counts)
        };
        assert_eq!(of(bins), ("[1, 5] (5, 9]".to_owned(), vec![5, 1]));
        assert_eq!(of(Bins { is_left_closed: true, ..bins }), ("[1, 5) [5, 9]".to_owned(), vec![4, 2]));
        let limited = Bins {
            by: BinsBy::Count(3),
            underflow: Some(BinLimit::At(2.0)),
            overflow: Some(BinLimit::At(4.0)),
            ..Bins::default()
        };
        assert_eq!(of(limited), ("≤ 2 (2, 4] > 4".to_owned(), vec![2, 2, 2]));
        // Nothing to divide, and values that are all the same.
        assert!(Intervals::new(bins, &[]).is_none());
        assert_eq!(Intervals::new(Bins::default(), &[3.0, 3.0]).expect("values").count, 1);
    }

    #[test]
    fn automatic_widths_have_two_digits() {
        assert_eq!(round_up(12.34), 13.0);
        assert_eq!(round_up(0.1234), 0.13);
        assert_eq!(round_up(4_321.0), 4_400.0);
        assert_eq!(round_up(0.0), 0.0);
    }
}
