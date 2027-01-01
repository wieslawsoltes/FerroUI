//! The values of the series as they are drawn: stacked, in percent, and with their gaps.

use super::Canvas;
use crate::model::{BlankCells, Categories, Group, GroupKind, Grouping, Numbers, Series};
use ferroui_spreadsheet_core::NumberFormat;
use std::collections::HashMap;

/// The values of a series from where they start to where they end.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Stack {
    /// The start and the end of each point; `None` where there is nothing.
    pub spans: Vec<Option<(f64, f64)>>,
}

impl Group {
    pub(crate) fn grouping(&self) -> Option<Grouping> {
        match &self.kind {
            GroupKind::Bar { grouping, .. } | GroupKind::Line { grouping, .. } | GroupKind::Area { grouping } => {
                Some(*grouping)
            }
            _ => None,
        }
    }

    /// The values of the series, stacked as the kind of the group says.
    pub(crate) fn stacks(&self, blanks: BlankCells) -> Vec<Stack> {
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
                .map(|series| Stack {
                    spans: series.values.values.iter().map(|value| read(*value).map(|value| (0.0, value))).collect(),
                })
                .collect();
        }
        let count = self.series.iter().map(|series| series.values.values.len()).max().unwrap_or(0);
        let value = |series: &Series, index: usize| series.values.values.get(index).copied().flatten();
        let totals: Vec<f64> = if grouping == Grouping::PercentStacked {
            (0..count)
                .map(|index| self.series.iter().filter_map(|series| value(series, index)).map(f64::abs).sum())
                .collect()
        } else {
            vec![1.0; count]
        };
        // Bars below zero are a stack of their own; lines and areas add up whatever their sign is.
        let (mut above, mut below) = (vec![0.0; count], vec![0.0; count]);
        self.series
            .iter()
            .map(|series| Stack {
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
            Some(Categories::Texts(texts)) => texts
                .levels
                .first()
                .and_then(|level| level.get(index)?.as_deref())
                .map(ToOwned::to_owned)
                .unwrap_or_default(),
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
