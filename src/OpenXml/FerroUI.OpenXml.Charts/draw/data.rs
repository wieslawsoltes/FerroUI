//! The values of the series as they are drawn: stacked, in percent, and with their gaps.

use super::Canvas;
use crate::model::{BlankCells, Categories, Group, GroupKind, Grouping, Numbers, Series};
use ferroui_spreadsheet_core::NumberFormat;
use std::collections::HashMap;

/// The values of a series from where they start to where they end.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SeriesSpans {
    /// The start and the end of each point; `None` where there is nothing.
    pub spans: Vec<Option<(f64, f64)>>,
}

impl Group {
    pub(crate) fn grouping(&self) -> Option<Grouping> {
        match &self.kind {
            GroupKind::Bar { grouping, .. } | GroupKind::Line { grouping, .. } | GroupKind::Area { grouping } => Some(*grouping),
            _ => None,
        }
    }

    /// Whether each of the points begins at a place of its own.
    pub(crate) fn has_starts(&self) -> bool {
        matches!(self.kind, GroupKind::Waterfall | GroupKind::Funnel | GroupKind::BoxWhisker)
    }

    /// The values of the series, stacked as the kind of the group says.
    pub(crate) fn stacks(&self, blanks: BlankCells) -> Vec<SeriesSpans> {
        match self.kind {
            GroupKind::Waterfall => return self.series.iter().map(waterfall).collect(),
            GroupKind::Funnel => {
                let half = |value: &Option<f64>| value.map(|value| (-value.max(0.0) / 2.0, value.max(0.0) / 2.0));
                let spans = |series: &Series| SeriesSpans { spans: series.values.values.iter().map(half).collect() };
                return self.series.iter().map(spans).collect();
            }
            _ => {}
        }
        let grouping = self.grouping().unwrap_or(Grouping::Standard);
        let is_area = matches!(self.kind, GroupKind::Area { .. });
        let is_bar = matches!(self.kind, GroupKind::Bar { .. });
        let read = |value: Option<f64>| match value {
            None if blanks == BlankCells::Zero || (is_area && blanks == BlankCells::Gap) => Some(0.0),
            value => value,
        };
        if !grouping.is_stacked() {
            return self
                .series
                .iter()
                .map(|series| SeriesSpans {
                    spans: series.values.values.iter().map(|value| read(*value).map(|value| (0.0, value))).collect(),
                })
                .collect();
        }
        let count = self.series.iter().map(|series| series.values.values.len()).max().unwrap_or(0);
        let value = |series: &Series, index: usize| series.values.values.get(index).copied().flatten();
        let totals: Vec<f64> = if grouping == Grouping::PercentStacked {
            (0..count).map(|index| self.series.iter().filter_map(|series| value(series, index)).map(f64::abs).sum()).collect()
        } else {
            vec![1.0; count]
        };
        // Bars below zero are a stack of their own; lines and areas add up whatever their sign is.
        let (mut above, mut below) = (vec![0.0; count], vec![0.0; count]);
        self.series
            .iter()
            .map(|series| SeriesSpans {
                spans: (0..count)
                    .map(|index| {
                        let value = value(series, index).or_else(|| (!is_bar).then_some(0.0))?;
                        let value = if totals[index] == 0.0 { 0.0 } else { value / totals[index] };
                        let sum = if is_bar && value < 0.0 { &mut below[index] } else { &mut above[index] };
                        let start = *sum;
                        *sum += value;
                        Some((start, *sum))
                    })
                    .collect(),
            })
            .collect()
    }
}

/// The columns of a waterfall: each begins where the one before it ends, and a total at zero.
fn waterfall(series: &Series) -> SeriesSpans {
    let layout = series.layout.as_deref();
    let mut sum = 0.0;
    let span = |(index, value): (usize, &Option<f64>)| {
        let value = (*value)?;
        let start = if layout.is_some_and(|layout| layout.totals.contains(&(index as u32))) { 0.0 } else { sum };
        sum = start + value;
        Some((start, sum))
    };
    SeriesSpans { spans: series.values.values.iter().enumerate().map(span).collect() }
}

/// What a column of a waterfall is: an increase, a decrease or a total.
pub(crate) fn waterfall_class(series: &Series, point: usize) -> usize {
    if series.layout.as_deref().is_some_and(|layout| layout.totals.contains(&(point as u32))) {
        return 2;
    }
    usize::from(series.values.values.get(point).copied().flatten().is_some_and(|value| value < 0.0))
}

/// The least and the greatest of some numbers.
pub(crate) fn range_of(numbers: impl IntoIterator<Item = f64>) -> Option<(f64, f64)> {
    numbers.into_iter().filter(|number| number.is_finite()).fold(None, |range, number| match range {
        None => Some((number, number)),
        Some((low, high)) => Some((f64::min(low, number), f64::max(high, number))),
    })
}

/// Formats that were read already.
#[derive(Default)]
pub(crate) struct FormatCache(HashMap<String, NumberFormat>);

impl FormatCache {
    pub fn get(&mut self, code: &str) -> &NumberFormat {
        self.0.entry(code.to_owned()).or_insert_with(|| NumberFormat::parse(code))
    }
}

impl Canvas<'_> {
    /// The name of a series, or the one Excel gives to a series without.
    pub fn series_name(&self, series: &Series) -> String {
        series.name().unwrap_or_else(|| format!("Series{}", series.order + 1))
    }

    /// The text of a category on the level next to the axis.
    pub fn category_text(&self, categories: Option<&Categories>, index: usize, format: Option<&str>) -> String {
        match categories {
            Some(Categories::Texts(texts)) => {
                texts.levels.first().and_then(|level| level.get(index)?.as_deref()).map(ToOwned::to_owned).unwrap_or_default()
            }
            Some(Categories::Numbers(numbers)) => match numbers.values.get(index) {
                Some(Some(number)) => self.format_number(*number, format, Some(numbers), index),
                _ => String::new(),
            },
            None => (index + 1).to_string(),
        }
    }

    /// A number in the format of a label, or in the one of its data.
    pub fn format_number(&self, number: f64, format: Option<&str>, data: Option<&Numbers>, index: usize) -> String {
        let code = format.or_else(|| data.and_then(|data| data.format_of(index)).map(|code| &**code));
        self.number_text(number, &NumberFormat::parse(code.unwrap_or("General")))
    }
}
