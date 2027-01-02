//! Dates as fields show them, in a picture such as `dddd, MMMM d, yyyy`.

/// A date and a time of the day where the user is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
    pub year: i32,
    /// From 1.
    pub month: u8,
    /// From 1.
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// The names a picture uses, in a language such as `de-DE` where one is known. Without an
/// implementation of its own they are the English ones.
pub trait DateNames {
    /// The name of a month from 1, in full or short. Some languages have another form of it beside
    /// the number of a day.
    fn month(&self, _language: Option<&str>, month: u8, full: bool, _beside_day: bool) -> String {
        let name = MONTHS[usize::from(month.clamp(1, 12)) - 1];
        if full { name } else { &name[..3] }.into()
    }

    /// The name of a day of the week, from 0 for Sunday.
    fn day(&self, _language: Option<&str>, day: u8, full: bool) -> String {
        let name = DAYS[usize::from(day % 7)];
        if full { name } else { &name[..3] }.into()
    }

    fn half_day(&self, _language: Option<&str>, after_noon: bool) -> String {
        if after_noon { "PM" } else { "AM" }.into()
    }
}

/// The English names.
#[derive(Clone, Copy, Debug, Default)]
pub struct English;

impl DateNames for English {}

/// Whether a picture has the number of the day.
fn has_day(picture: &[char]) -> bool {
    let mut is_quoted = false;
    picture
        .chunk_by(|one, two| one == two)
        .any(|part| match part[0] {
            '\'' => {
                is_quoted ^= part.len() % 2 == 1;
                false
            }
            'd' | 'D' => !is_quoted && part.len() < 3,
            _ => false,
        })
}

/// The days from the first of January 1970.
fn day_number(year: i32, month: u8, day: u8) -> i64 {
    let year = i64::from(year) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let month = i64::from(month);
    let shifted = (month + 9) % 12;
    let day_of_year = (153 * shifted + 2) / 5 + i64::from(day) - 1;
    era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468
}

impl DateTime {
    /// The date a number of seconds after the first of January 1970.
    pub fn from_seconds(seconds: i64) -> Self {
        let days = seconds.div_euclid(86_400) + 719_468;
        let rest = seconds.rem_euclid(86_400);
        let era = days.div_euclid(146_097);
        let day_of_era = days.rem_euclid(146_097);
        let year_of_era =
            (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let shifted = (5 * day_of_year + 2) / 153;
        let day = (day_of_year - (153 * shifted + 2) / 5 + 1) as u8;
        let month = if shifted < 10 {
            shifted + 3
        } else {
            shifted - 9
        } as u8;
        Self {
            year: (year_of_era + era * 400) as i32 + i32::from(month <= 2),
            month,
            day,
            hour: (rest / 3600) as u8,
            minute: (rest / 60 % 60) as u8,
            second: (rest % 60) as u8,
        }
    }

    pub fn seconds(&self) -> i64 {
        day_number(self.year, self.month.clamp(1, 12), self.day.max(1)) * 86_400
            + i64::from(self.hour) * 3600
            + i64::from(self.minute) * 60
            + i64::from(self.second)
    }

    /// Reads `2024-05-06T07:08:09Z`. An offset behind the time is applied, so the result is in
    /// universal time where the text says one.
    pub fn parse(text: &str) -> Option<Self> {
        let (date, time) = text.trim().split_once(['T', ' ']).unwrap_or((text, ""));
        let negative = date.starts_with('-');
        let mut parts = date.trim_start_matches('-').split('-');
        let mut number = || parts.next()?.parse::<i32>().ok();
        let year = number()?;
        let (month, day) = (number().unwrap_or(1), number().unwrap_or(1));
        if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
            return None;
        }
        let end = time.find(['Z', '+', '-']).unwrap_or(time.len());
        let (time, zone) = time.split_at(end);
        let mut parts = time.split(':');
        let mut number = |limit: u8| {
            parts
                .next()
                .and_then(|text| text.split('.').next()?.parse::<u8>().ok())
                .map_or(0, |value| value.min(limit))
        };
        let moment = Self {
            year: if negative { -year } else { year },
            month: month as u8,
            day: day as u8,
            hour: number(23),
            minute: number(59),
            second: number(59),
        };
        let offset = zone.get(1..).and_then(|zone| {
            let (hours, minutes) = zone.split_once(':')?;
            let minutes = hours.parse::<i64>().ok()? * 60 + minutes.parse::<i64>().ok()?;
            Some(if zone.is_empty() { 0 } else { minutes })
        });
        Some(match offset {
            Some(minutes) if minutes != 0 => {
                let minutes = if zone.starts_with('-') {
                    -minutes
                } else {
                    minutes
                };
                Self::from_seconds(moment.seconds() - minutes * 60)
            }
            _ => moment,
        })
    }

    /// The day of the week, from 0 for Sunday.
    pub fn weekday(&self) -> u8 {
        (day_number(self.year, self.month.clamp(1, 12), self.day.max(1)) + 4).rem_euclid(7) as u8
    }

    /// The date in a picture, with the names of a language.
    pub fn format(&self, picture: &str, language: Option<&str>, names: &dyn DateNames) -> String {
        let mut text = String::new();
        let chars: Vec<char> = picture.chars().collect();
        let has_day = has_day(&chars);
        let lower = picture.to_ascii_lowercase();
        let half = lower.contains("am/pm");
        let mut at = 0;
        while at < chars.len() {
            let char = chars[at];
            let rest: String = chars[at..].iter().take(5).collect();
            if rest.eq_ignore_ascii_case("am/pm") {
                text.push_str(&names.half_day(language, self.hour >= 12));
                at += 5;
                continue;
            }
            if char == '\'' {
                at += 1;
                while at < chars.len() && chars[at] != '\'' {
                    text.push(chars[at]);
                    at += 1;
                }
                at += 1;
                continue;
            }
            let count = chars[at..].iter().take_while(|next| **next == char).count();
            at += count;
            let number = |value: u8| {
                if count == 1 {
                    value.to_string()
                } else {
                    format!("{value:02}")
                }
            };
            match char {
                'M' if count > 2 => {
                    text.push_str(&names.month(language, self.month, count > 3, has_day));
                }
                'M' => text.push_str(&number(self.month)),
                'd' | 'D' if count > 2 => {
                    text.push_str(&names.day(language, self.weekday(), count > 3));
                }
                'd' | 'D' => text.push_str(&number(self.day)),
                'y' | 'Y' if count > 2 => text.push_str(&format!("{:04}", self.year)),
                'y' | 'Y' => text.push_str(&format!("{:02}", self.year.rem_euclid(100))),
                'h' if half => text.push_str(&number((self.hour + 11) % 12 + 1)),
                'h' | 'H' => text.push_str(&number(if half && char == 'h' {
                    self.hour % 12
                } else {
                    self.hour
                })),
                'm' => text.push_str(&number(self.minute)),
                's' | 'S' => text.push_str(&number(self.second)),
                char => text.extend(std::iter::repeat_n(char, count)),
            }
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_in_pictures() {
        let date = DateTime::parse("2024-02-29T15:04:05Z").unwrap();
        assert_eq!(date.weekday(), 4);
        assert_eq!(
            date.format("dddd, MMMM d, yyyy", None, &English),
            "Thursday, February 29, 2024"
        );
        assert_eq!(
            date.format("dd.MM.yy HH:mm", None, &English),
            "29.02.24 15:04"
        );
        assert_eq!(date.format("h:mm:ss am/pm", None, &English), "3:04:05 PM");
        assert_eq!(date.format("ddd 'd' MMM", None, &English), "Thu d Feb");
        assert_eq!(DateTime::from_seconds(date.seconds()), date);
        let early = DateTime::from_seconds(-1);
        assert_eq!((early.year, early.month, early.second), (1969, 12, 59));
        let east = DateTime::parse("2024-01-01T00:30:00+02:00").unwrap();
        assert_eq!((east.year, east.day, east.hour), (2023, 31, 22));
        assert_eq!(DateTime::parse("no date"), None);
    }

    #[test]
    fn the_names_of_a_language() {
        struct Names;
        impl DateNames for Names {
            fn month(&self, language: Option<&str>, month: u8, full: bool, by_day: bool) -> String {
                format!("{}{month}{full}{by_day}", language.unwrap_or("-"))
            }
        }
        let date = DateTime::parse("2024-02-29").unwrap();
        let shown = |picture: &str| date.format(picture, Some("pl"), &Names);
        assert_eq!(shown("d MMMM"), "29 pl2truetrue");
        assert_eq!(shown("MMMM yyyy"), "pl2truefalse 2024");
        assert_eq!(shown("dddd MMM 'd'"), "Thursday pl2falsefalse d");
    }
}
