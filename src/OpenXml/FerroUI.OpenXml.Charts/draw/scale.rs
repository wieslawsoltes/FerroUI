//! From the values of an axis to places along it, and the automatic bounds and units.

use crate::model::{Axis, TimeUnit};
use ferroui_spreadsheet_core::{Date, DateSystem};

/// The most parts an automatic axis is divided into.
const MOST_INTERVALS: usize = 10;
/// The most ticks that are drawn, whatever the units of the file say.
const MOST_TICKS: usize = 2_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ScaleKind {
    Linear,
    Logarithmic(f64),
    /// The categories are the numbers from 1.
    Category,
    /// The numbers count units of time.
    Date {
        unit: TimeUnit,
        system: DateSystem,
        major: TimeUnit,
        minor: TimeUnit,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scale {
    pub kind: ScaleKind,
    pub minimum: f64,
    pub maximum: f64,
    pub major: f64,
    pub minor: f64,
    pub is_reversed: bool,
}

/// What an automatic scale is made from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Automatic {
    /// The least and the greatest value.
    pub range: Option<(f64, f64)>,
    /// How many labels have room.
    pub most_intervals: usize,
    /// The greatest value may touch the end of the axis.
    pub is_tight: bool,
}

/// The numbers 1, 2 and 5 with zeros, from the first one that is not less than `least`.
fn nice_steps(least: f64) -> impl Iterator<Item = f64> {
    let exponent = least.max(f64::MIN_POSITIVE).log10().floor() as i32;
    (0..)
        .map(move |index: i32| {
            let digit = [1.0, 2.0, 5.0][(index % 3) as usize];
            // A power with a negative exponent is not exact; its inverse is.
            let exponent = exponent.saturating_add(index / 3);
            if exponent < 0 {
                digit / 10f64.powi(-exponent)
            } else {
                digit * 10f64.powi(exponent)
            }
        })
        .skip_while(move |step| *step < least * (1.0 - 1e-9))
}

/// The multiple of a step beside a number, without the errors of a division.
fn multiple(number: f64, step: f64, up: bool) -> f64 {
    let count = number / step;
    let nearest = count.round();
    let count = if (count - nearest).abs() < 1e-9 * count.abs().max(1.0) {
        nearest
    } else if up {
        count.ceil()
    } else {
        count.floor()
    };
    count * step
}

/// How far an automatic axis has to reach at least.
fn bounds(range: Option<(f64, f64)>, is_tight: bool) -> (f64, f64) {
    let (low, high) = range.unwrap_or((0.0, 1.0));
    let (low, high) = if low == 0.0 && high == 0.0 { (0.0, 1.0) } else { (low, high) };
    let room = if is_tight { 0.0 } else { 0.05 };
    if low >= 0.0 {
        // Zero is on the axis, unless the values are so close that nothing could be told apart.
        let spread = high - low;
        let start = if spread == 0.0 || spread > high / 6.0 { 0.0 } else { low - spread / 2.0 };
        (start, high + room * (high - if start == 0.0 { 0.0 } else { low }))
    } else if high <= 0.0 {
        let (start, end) = bounds(Some((-high, -low)), is_tight);
        (-end, -start)
    } else {
        let spread = high - low;
        (low - room * spread, high + room * spread)
    }
}

impl Scale {
    /// The scale of an axis with values.
    pub fn of_values(axis: &Axis, automatic: Automatic) -> Self {
        let most = automatic.most_intervals.clamp(1, MOST_INTERVALS) as f64;
        if let Some(base) = axis.log_base {
            return Self::logarithmic(axis, automatic.range, base, most);
        }
        let (mut low, mut high) = bounds(automatic.range, automatic.is_tight);
        if let Some(minimum) = axis.minimum {
            low = minimum;
            if axis.maximum.is_none() && high <= low {
                high = low + 1.0;
            }
        }
        if let Some(maximum) = axis.maximum {
            high = maximum;
            if high <= low {
                low = high - 1.0;
            }
        }
        let extent = |step: f64| {
            (
                axis.minimum.map_or_else(|| multiple(low, step, false), |_| low),
                axis.maximum.map_or_else(|| multiple(high, step, true), |_| high),
            )
        };
        let major = axis.major_unit.unwrap_or_else(|| {
            nice_steps((high - low) / most)
                .take(6)
                .find(|step| {
                    let (start, end) = extent(*step);
                    (end - start) / step <= most + 1e-9
                })
                .unwrap_or(high - low)
        });
        let (minimum, maximum) = extent(major);
        Self {
            kind: ScaleKind::Linear,
            minimum: clean(minimum),
            maximum: clean(maximum),
            major,
            minor: axis.minor_unit.filter(|minor| *minor <= major).unwrap_or(major / 5.0),
            is_reversed: axis.is_reversed,
        }
    }

    fn logarithmic(axis: &Axis, range: Option<(f64, f64)>, base: f64, most: f64) -> Self {
        let (low, high) = range.filter(|(_, high)| *high > 0.0).unwrap_or((1.0, base));
        let low = if low > 0.0 { low } else { high.min(1.0) };
        let exponent = |number: f64, up: bool| multiple(number.ln() / base.ln(), 1.0, up);
        let minimum = axis.minimum.filter(|minimum| *minimum > 0.0);
        let maximum = axis.maximum.filter(|maximum| *maximum > 0.0);
        let minimum = minimum.unwrap_or_else(|| base.powf(exponent(low, false).min(0.0)));
        let maximum = maximum.unwrap_or_else(|| base.powf(exponent(high, true))).max(minimum * base);
        let decades = (maximum / minimum).ln() / base.ln();
        // The unit is how many times the base one label is from the last.
        let major =
            axis.major_unit.map_or_else(|| (decades / most).ceil().max(1.0), |unit| (unit.ln() / base.ln()).round().max(1.0));
        Self { kind: ScaleKind::Logarithmic(base), minimum, maximum, major, minor: 1.0, is_reversed: axis.is_reversed }
    }

    /// The scale of an axis with `count` categories. Values are in the middle of their categories,
    /// unless the other axis crosses in one.
    pub fn of_categories(axis: Option<&Axis>, count: usize, is_between: bool) -> Self {
        let count = count.max(1) as f64;
        let (minimum, maximum) = if is_between || count < 2.0 { (0.5, count + 0.5) } else { (1.0, count) };
        Self {
            kind: ScaleKind::Category,
            minimum,
            maximum,
            major: 1.0,
            minor: 1.0,
            is_reversed: axis.is_some_and(|axis| axis.is_reversed),
        }
    }

    /// The scale of an axis with dates, which have to be sorted. `most` is how many labels have
    /// room.
    pub fn of_dates(axis: &Axis, dates: &[f64], system: DateSystem, is_between: bool, most: usize) -> Self {
        let unit = axis.base_time.unwrap_or_else(|| base_unit(dates, system));
        let count = |date: f64| count_units(date, unit, system);
        let first = axis.minimum.or(dates.first().copied()).unwrap_or(1.0);
        let last = axis.maximum.or(dates.last().copied()).unwrap_or(first);
        let (first, last) = (count(first), count(last).max(count(first)));
        let span = last - first + 1.0;
        let (major, major_unit) = match (axis.major_unit, axis.major_time) {
            (Some(number), time) => (number, time.unwrap_or(unit)),
            (None, _) => automatic_time(span, unit, most.max(1)),
        };
        let (minor, minor_unit) = match (axis.minor_unit, axis.minor_time) {
            (Some(number), time) => (number, time.unwrap_or(unit)),
            (None, _) => (1.0, if major_unit == unit || major > 1.0 { major_unit } else { unit }),
        };
        let room = if is_between || span < 2.0 { 0.5 } else { 0.0 };
        Self {
            kind: ScaleKind::Date { unit, system, major: major_unit, minor: minor_unit },
            minimum: first - room,
            maximum: last + room,
            major: major.max(1.0),
            minor: minor.max(1.0),
            is_reversed: axis.is_reversed,
        }
    }

    /// The number along the axis of a value of the data: dates count in units of time.
    pub fn number(&self, value: f64) -> f64 {
        match self.kind {
            ScaleKind::Date { unit, system, .. } => count_units(value, unit, system),
            _ => value,
        }
    }

    /// Where a number is, from 0 at the start of the axis to 1 at its end.
    pub fn part(&self, number: f64) -> f64 {
        let part = match self.kind {
            ScaleKind::Logarithmic(_) => {
                if number <= 0.0 {
                    0.0
                } else {
                    (number / self.minimum).ln() / (self.maximum / self.minimum).ln()
                }
            }
            _ => (number - self.minimum) / (self.maximum - self.minimum),
        };
        if self.is_reversed {
            1.0 - part
        } else {
            part
        }
    }

    /// The part of the axis that one category, or one unit of time, takes.
    pub fn slot(&self) -> f64 {
        1.0 / (self.maximum - self.minimum)
    }

    /// The number on the axis that is nearest to one.
    pub fn clamp(&self, number: f64) -> f64 {
        number.max(self.minimum).min(self.maximum)
    }

    /// Where bars and areas start: zero, or the end of the axis that is nearest to it.
    pub fn base(&self) -> f64 {
        match self.kind {
            ScaleKind::Logarithmic(_) => self.clamp(1.0),
            _ => self.clamp(0.0),
        }
    }

    /// The numbers with a label, or with a small tick.
    pub fn ticks(&self, is_minor: bool) -> Vec<f64> {
        let step = if is_minor { self.minor } else { self.major };
        if step.is_nan() || step <= 0.0 {
            return Vec::new();
        }
        match self.kind {
            ScaleKind::Linear => {
                let count = ((self.maximum - self.minimum) / step + 1e-9).floor();
                (0..=(count.max(0.0) as usize).min(MOST_TICKS))
                    .map(|index| self.minimum + index as f64 * step)
                    .map(|tick| if tick.abs() < step * 1e-9 { 0.0 } else { tick })
                    .collect()
            }
            ScaleKind::Logarithmic(base) => {
                let decades = (self.maximum / self.minimum).ln() / base.ln();
                let count = ((decades / self.major + 1e-9).floor().max(0.0) as usize).min(MOST_TICKS);
                let majors = (0..=count).map(|index| self.minimum * base.powf(index as f64 * self.major));
                if !is_minor {
                    return majors.collect();
                }
                let digits = (base.round() as usize).clamp(2, 20);
                majors
                    .flat_map(|start| (1..digits).map(move |digit| start * digit as f64))
                    .filter(|tick| *tick <= self.maximum * (1.0 + 1e-9))
                    .collect()
            }
            ScaleKind::Category => {
                // Ticks are between the categories.
                let count = (self.maximum - self.minimum).round() as usize;
                (0..=count).step_by((step as usize).max(1)).map(|index| self.minimum + index as f64).collect()
            }
            ScaleKind::Date { unit, system, major, minor } => {
                let time = if is_minor { minor } else { major };
                let (first, last) = (self.minimum.ceil(), self.maximum.floor());
                self.dates(first, last, step, time, unit, system)
            }
        }
    }

    fn dates(&self, first: f64, last: f64, step: f64, time: TimeUnit, unit: TimeUnit, system: DateSystem) -> Vec<f64> {
        if time == unit || unit == TimeUnit::Years {
            let count = (((last - first) / step).floor().max(0.0) as usize).min(MOST_TICKS);
            return (0..=count).map(|index| first + index as f64 * step).collect();
        }
        let months = if time == TimeUnit::Years { step * 12.0 } else { step };
        if unit == TimeUnit::Months {
            let months = if time == TimeUnit::Days { 1.0 } else { months };
            let count = (((last - first) / months).floor().max(0.0) as usize).min(MOST_TICKS);
            return (0..=count).map(|index| first + index as f64 * months).collect();
        }
        // Days with labels every few months: the same day of each of them.
        let Some(start) = system.date(first as i64) else {
            return vec![first];
        };
        (0..MOST_TICKS)
            .map_while(|index| {
                let month = i64::from(start.month) - 1 + index as i64 * months as i64;
                let (year, month) = (i64::from(start.year) + month.div_euclid(12), month.rem_euclid(12) + 1);
                let begin = system.day(year as i32, month as i32, 1)?;
                let end = system.day(year as i32, month as i32 + 1, 1)? - 1;
                let day = (begin + i64::from(start.day) - 1).min(end);
                let day = day as f64;
                (day <= last).then_some(day)
            })
            .collect()
    }

    /// The date of a number of an axis with dates.
    pub fn date(&self, number: f64) -> f64 {
        match self.kind {
            ScaleKind::Date { unit: TimeUnit::Months, system, .. } => {
                let month = number.round() as i64;
                let (year, month) = (month.div_euclid(12), month.rem_euclid(12) + 1);
                system.day(year as i32, month as i32, 1).unwrap_or_default() as f64
            }
            ScaleKind::Date { unit: TimeUnit::Years, system, .. } => {
                system.day(number.round() as i32, 1, 1).unwrap_or_default() as f64
            }
            _ => number,
        }
    }
}

fn date_of(serial: f64, system: DateSystem) -> Option<Date> {
    system.date(serial.floor() as i64)
}

/// The number of a unit of time that a date is in.
fn count_units(serial: f64, unit: TimeUnit, system: DateSystem) -> f64 {
    let date = match unit {
        TimeUnit::Days => None,
        _ => date_of(serial, system),
    };
    match (unit, date) {
        (TimeUnit::Months, Some(date)) => f64::from(date.year) * 12.0 + f64::from(date.month) - 1.0,
        (TimeUnit::Years, Some(date)) => f64::from(date.year),
        _ => serial.floor(),
    }
}

/// The greatest unit in which all dates are different ones.
fn base_unit(dates: &[f64], system: DateSystem) -> TimeUnit {
    let differ = |unit| {
        dates.windows(2).all(|pair| {
            pair[0].floor() == pair[1].floor() || count_units(pair[0], unit, system) != count_units(pair[1], unit, system)
        })
    };
    let is_first_of_month = |date: &f64| date_of(*date, system).is_some_and(|date| date.day == 1);
    if dates.len() < 2 || !differ(TimeUnit::Months) {
        return TimeUnit::Days;
    }
    let spread = |pair: &[f64]| pair[1] - pair[0];
    let least = dates.windows(2).map(spread).filter(|days| *days > 0.0).fold(f64::INFINITY, f64::min);
    if least >= 365.0 && differ(TimeUnit::Years) {
        TimeUnit::Years
    } else if least >= 28.0 || dates.iter().all(is_first_of_month) {
        TimeUnit::Months
    } else {
        TimeUnit::Days
    }
}

/// A unit for the labels of an axis over `span` base units.
fn automatic_time(span: f64, unit: TimeUnit, most: usize) -> (f64, TimeUnit) {
    const DAYS: [(f64, f64, TimeUnit); 12] = [
        (1.0, 1.0, TimeUnit::Days),
        (2.0, 2.0, TimeUnit::Days),
        (7.0, 7.0, TimeUnit::Days),
        (14.0, 14.0, TimeUnit::Days),
        (30.4, 1.0, TimeUnit::Months),
        (60.9, 2.0, TimeUnit::Months),
        (91.3, 3.0, TimeUnit::Months),
        (182.6, 6.0, TimeUnit::Months),
        (365.25, 1.0, TimeUnit::Years),
        (730.5, 2.0, TimeUnit::Years),
        (1_826.0, 5.0, TimeUnit::Years),
        (3_652.5, 10.0, TimeUnit::Years),
    ];
    let scale = match unit {
        TimeUnit::Days => 1.0,
        TimeUnit::Months => 30.4,
        TimeUnit::Years => 365.25,
    };
    let days = span * scale;
    DAYS.iter().filter(|(size, ..)| *size >= scale).find(|(size, ..)| days / size <= most as f64).map_or_else(
        || ((span * scale / 365.25 / most as f64).ceil().max(10.0), TimeUnit::Years),
        |(_, number, unit)| (*number, *unit),
    )
}

/// The number without the error of a product or a division.
pub(crate) fn clean(number: f64) -> f64 {
    format!("{number:.12e}").parse().unwrap_or(number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::read::tests::axis;

    fn automatic(low: f64, high: f64) -> Automatic {
        Automatic { range: Some((low, high)), most_intervals: 10, is_tight: false }
    }

    #[test]
    fn an_automatic_axis_ends_as_excel_does_it() {
        let axis = axis("valAx", "");
        let scale = |low, high| {
            let scale = Scale::of_values(&axis, automatic(low, high));
            (scale.minimum, scale.maximum, scale.major)
        };
        assert_eq!(scale(1.8, 5.0), (0.0, 6.0, 1.0));
        assert_eq!(scale(12.0, 32.0), (0.0, 35.0, 5.0));
        assert_eq!(scale(2.0, 4.5), (0.0, 5.0, 0.5));
        assert_eq!(scale(20.0, 170.0), (0.0, 180.0, 20.0));
        // Close together, and so far from zero.
        assert_eq!(scale(95.0, 100.0), (92.0, 101.0, 1.0));
        assert_eq!(scale(-5.0, 20.0), (-10.0, 25.0, 5.0));
        assert_eq!(scale(-170.0, -20.0), (-180.0, 0.0, 20.0));
        assert_eq!(scale(0.0, 0.0), (0.0, 1.2, 0.2));
        assert_eq!(scale(0.021, 0.3), (0.0, 0.35, 0.05));
    }

    #[test]
    fn bounds_and_units_of_the_file_stay() {
        let axis = axis(
            "valAx",
            r#"<c:scaling><c:orientation val="maxMin"/><c:max val="7"/><c:min val="-1"/></c:scaling><c:majorUnit val="3"/>"#,
        );
        let scale = Scale::of_values(&axis, automatic(0.0, 100.0));
        assert_eq!(scale.ticks(false), [-1.0, 2.0, 5.0]);
        assert_eq!((scale.part(-1.0), scale.part(7.0)), (1.0, 0.0));
    }

    #[test]
    fn a_logarithmic_axis_goes_from_power_to_power() {
        let axis = axis("valAx", r#"<c:scaling><c:logBase val="10"/></c:scaling>"#);
        let scale = Scale::of_values(&axis, automatic(3.0, 2_500.0));
        assert_eq!(scale.ticks(false), [1.0, 10.0, 100.0, 1_000.0, 10_000.0]);
        assert!((scale.part(100.0) - 0.5).abs() < 1e-12);
        assert_eq!(scale.ticks(true)[..3], [1.0, 2.0, 3.0]);
    }

    #[test]
    fn dates_count_in_the_unit_that_tells_them_apart() {
        let axis = axis("dateAx", "");
        let system = DateSystem::default();
        let day = |year, month, day| system.day(year, month, day).unwrap() as f64;
        let months: Vec<f64> = (1..=12).map(|month| day(2026, month, 1)).collect();
        let scale = Scale::of_dates(&axis, &months, system, true, 20);
        assert!(matches!(scale.kind, ScaleKind::Date { unit: TimeUnit::Months, .. }));
        assert_eq!(scale.maximum - scale.minimum, 12.0);
        assert_eq!(scale.date(scale.ticks(false)[1]), day(2026, 2, 1));

        let days: Vec<f64> = (0..100).map(|index| day(2026, 1, 31) + f64::from(index)).collect();
        let scale = Scale::of_dates(&axis, &days, system, false, 6);
        let ticks: Vec<f64> = scale.ticks(false);
        assert_eq!(ticks, [day(2026, 1, 31), day(2026, 2, 28), day(2026, 3, 31), day(2026, 4, 30)]);
    }
}
