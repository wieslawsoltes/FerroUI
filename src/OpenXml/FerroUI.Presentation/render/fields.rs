//! The text of fields: the number of a slide, and the date and the time.

use ferroui_drawingml::text::Field;

/// A date and a time, as the clock of the user has it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SlideTime {
    pub year: i32,
    /// From 1 to 12.
    pub month: u8,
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
const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

impl SlideTime {
    fn weekday(self) -> usize {
        // Sakamoto's method for the Gregorian calendar.
        const SHIFT: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let month = usize::from(self.month.clamp(1, 12));
        let year = self.year - i32::from(month < 3);
        (year + year / 4 - year / 100 + year / 400 + SHIFT[month - 1] + i32::from(self.day)).rem_euclid(7) as usize
    }

    /// The text of a kind of date field, from `datetime1` to `datetime13`.
    pub fn format(self, kind: &str) -> Option<String> {
        let Self { year, month, day, hour, minute, second } = self;
        let name = MONTHS[usize::from(month.clamp(1, 12)) - 1];
        let (short, two) = (&name[..3], year.rem_euclid(100));
        let (half, noon) = (if hour % 12 == 0 { 12 } else { hour % 12 }, if hour < 12 { "AM" } else { "PM" });
        Some(match kind {
            "datetime" | "datetime1" | "datetimeFigureOut" => format!("{month}/{day}/{year}"),
            "datetime2" => format!("{}, {name} {day}, {year}", DAYS[self.weekday()]),
            "datetime3" => format!("{day} {name} {year}"),
            "datetime4" => format!("{name} {day}, {year}"),
            "datetime5" => format!("{day}-{short}-{two:02}"),
            "datetime6" => format!("{name} {two:02}"),
            "datetime7" => format!("{short}-{two:02}"),
            "datetime8" => format!("{month}/{day}/{year} {half}:{minute:02} {noon}"),
            "datetime9" => format!("{month}/{day}/{year} {half}:{minute:02}:{second:02} {noon}"),
            "datetime10" => format!("{hour:02}:{minute:02}"),
            "datetime11" => format!("{hour:02}:{minute:02}:{second:02}"),
            "datetime12" => format!("{half}:{minute:02} {noon}"),
            "datetime13" => format!("{half}:{minute:02}:{second:02} {noon}"),
            _ => return None,
        })
    }
}

/// What the fields of a slide show. A field without a value shows the text it was saved with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FieldValues {
    pub number: Option<i32>,
    pub now: Option<SlideTime>,
}

impl FieldValues {
    pub fn text(&self, field: &Field) -> Option<String> {
        match field.kind.as_deref()? {
            "slidenum" => self.number.map(|number| number.to_string()),
            kind => self.now?.format(kind),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_have_the_formats_of_their_fields() {
        let date = SlideTime { year: 2024, month: 2, day: 9, hour: 15, minute: 4, second: 5 };
        let format = |number: u32| date.format(&format!("datetime{number}")).unwrap();
        assert_eq!(format(1), "2/9/2024");
        assert_eq!(format(2), "Friday, February 9, 2024");
        assert_eq!(format(5), "9-Feb-24");
        assert_eq!(format(8), "2/9/2024 3:04 PM");
        assert_eq!(format(11), "15:04:05");
        assert_eq!(SlideTime { hour: 0, ..date }.format("datetime12").unwrap(), "12:04 AM");
        assert_eq!(date.format("slidename"), None);
    }
}
