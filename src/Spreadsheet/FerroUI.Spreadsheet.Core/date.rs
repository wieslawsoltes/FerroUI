//! Dates and times as the serial numbers of a workbook.
//!
//! A serial number counts days; its fraction is the time of the day. In the 1900 system day 1 is
//! 1 January 1900 and day 60 is 29 February 1900, a day that never was: Excel keeps it for
//! compatibility with older spreadsheets, and so files depend on it.

/// The day a workbook counts its dates from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DateSystem {
    #[default]
    Date1900,
    Date1904,
}

/// A date of the calendar. In the 1900 system day 0 is 1900-01-00 and day 60 is 1900-02-29.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

/// The day after the last one a cell shows, 31 December 9999, in the 1900 system.
const END_1900: i64 = 2_958_466;
/// How many days later the 1904 system begins.
const DAYS_1904: i64 = 1462;
/// Days from 1 March 0000 to 31 December 1899, the day 0 of the 1900 system as it ought to be.
const EPOCH: i64 = 693_900;

/// Days from 1 March 0000, which puts the leap day at the end of a year.
fn days_from_date(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year
}

fn date_from_days(days: i64) -> Date {
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let month = if month_index < 10 { month_index + 3 } else { month_index - 9 };
    Date {
        year: (era * 400 + year_of_era + i64::from(month <= 2)) as i32,
        month: month as u32,
        day: (day_of_year - (153 * month_index + 2) / 5 + 1) as u32,
    }
}

impl DateSystem {
    /// The date of a day; `None` before the first day or after the year 9999.
    pub fn date(self, day: i64) -> Option<Date> {
        let day = match self {
            Self::Date1900 => day,
            Self::Date1904 if day >= 0 => day + DAYS_1904,
            Self::Date1904 => return None,
        };
        match day {
            0 => Some(Date { year: 1900, month: 1, day: 0 }),
            1..=59 => Some(date_from_days(EPOCH + day)),
            60 => Some(Date { year: 1900, month: 2, day: 29 }),
            61..END_1900 => Some(date_from_days(EPOCH + day - 1)),
            _ => None,
        }
    }

    /// The day of a date. Months and days beyond their range count on, as `DATE` counts them.
    pub fn day(self, year: i32, month: i32, day: i32) -> Option<i64> {
        let months = i64::from(year) * 12 + i64::from(month) - 1;
        let (year, month) = (months.div_euclid(12), months.rem_euclid(12) + 1);
        let first = days_from_date(year, month, 1) - EPOCH;
        // From March 1900 on, the day that never was counts.
        let first = if first >= 60 { first + 1 } else { first };
        let day = first + i64::from(day) - 1;
        let day = if self == Self::Date1904 { day - DAYS_1904 } else { day };
        self.date(day).map(|_| day)
    }

    /// The day of the week of a day: 0 is Sunday. Before March 1900 it is what Excel shows, which
    /// is one day off from the calendar.
    pub const fn weekday(self, day: i64) -> u32 {
        let day = match self {
            Self::Date1900 => day,
            Self::Date1904 => day + DAYS_1904,
        };
        (day + 6).rem_euclid(7) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_dates_round_trip() {
        for system in [DateSystem::Date1900, DateSystem::Date1904] {
            let mut days = 0;
            for day in 1..END_1900 {
                let Some(date) = system.date(day) else { break };
                if date != (Date { year: 1900, month: 2, day: 29 }) {
                    assert_eq!(system.day(date.year, date.month as i32, date.day as i32), Some(day), "{date:?}");
                }
                days += 1;
            }
            assert!(days > 2_950_000);
        }
    }

    #[test]
    fn known_days() {
        let system = DateSystem::Date1900;
        assert_eq!(system.date(1), Some(Date { year: 1900, month: 1, day: 1 }));
        assert_eq!(system.date(59), Some(Date { year: 1900, month: 2, day: 28 }));
        assert_eq!(system.date(60), Some(Date { year: 1900, month: 2, day: 29 }));
        assert_eq!(system.date(61), Some(Date { year: 1900, month: 3, day: 1 }));
        assert_eq!(system.date(44_197), Some(Date { year: 2021, month: 1, day: 1 }));
        assert_eq!(system.date(2_958_465), Some(Date { year: 9999, month: 12, day: 31 }));
        assert_eq!((system.date(-1), system.date(2_958_466)), (None, None));
        assert_eq!(DateSystem::Date1904.date(0), Some(Date { year: 1904, month: 1, day: 1 }));
        assert_eq!(DateSystem::Date1904.day(2021, 1, 1), Some(44_197 - 1462));
        assert_eq!(system.day(2024, 14, 1), system.day(2025, 2, 1));
        assert_eq!(system.day(2024, 3, 0), system.day(2024, 2, 29));
        // 1 January 2021 was a Friday.
        assert_eq!(system.weekday(44_197), 5);
        assert_eq!(DateSystem::Date1904.weekday(44_197 - 1462), 5);
    }
}
