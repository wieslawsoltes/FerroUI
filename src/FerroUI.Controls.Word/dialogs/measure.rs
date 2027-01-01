//! Numbers with units as people write them: `0.5"`, `12 pt`, `2.5 cm`.

/// What the numbers of a field count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Unit {
    /// Units of the model in one unit of the field.
    pub per: f64,
    pub suffix: &'static str,
    /// What an arrow of the field adds, in units of the field.
    pub step: f64,
    /// Units of the model in an inch, for a number with the sign of another unit.
    pub inch: Option<f64>,
    /// The least and the most, in units of the model.
    pub least: f64,
    pub most: f64,
}

/// The units a length can be written in, with how many of them are an inch.
const LENGTHS: [(&str, f64); 12] = [
    ("\"", 1.0),
    ("\u{201D}", 1.0),
    ("inches", 1.0),
    ("inch", 1.0),
    ("in", 1.0),
    ("cm", 2.54),
    ("mm", 25.4),
    ("pt", 72.0),
    ("pica", 6.0),
    ("pi", 6.0),
    ("px", 96.0),
    ("lines", 6.0),
];

impl Unit {
    /// A count without a unit.
    pub const fn count(least: i32, most: i32) -> Self {
        Self {
            per: 1.0,
            suffix: "",
            step: 1.0,
            inch: None,
            least: least as f64,
            most: most as f64,
        }
    }

    pub const fn percent(least: i32, most: i32) -> Self {
        Self {
            suffix: "%",
            ..Self::count(least, most)
        }
    }

    /// Lengths in inches or centimeters, of which the model has so many in an inch.
    pub const fn length(metric: bool, inch: f64, least: f64, most: f64) -> Self {
        let (per, suffix) = if metric {
            (inch / 2.54, " cm")
        } else {
            (inch, "\"")
        };
        Self {
            per,
            suffix,
            step: 0.1,
            inch: Some(inch),
            least: least * inch,
            most: most * inch,
        }
    }

    /// Lengths in points, of which the model has parts.
    pub const fn points(parts: f64, step: f64, least: f64, most: f64) -> Self {
        Self {
            per: parts,
            suffix: " pt",
            step,
            inch: Some(parts * 72.0),
            least: least * parts,
            most: most * parts,
        }
    }

    pub fn clamp(&self, value: f64) -> f64 {
        value.clamp(self.least, self.most)
    }

    /// Reads a number, with the unit of the field or another one behind it.
    pub fn parse(&self, text: &str) -> Option<f64> {
        let text = text.trim().to_lowercase();
        let end = text
            .char_indices()
            .find(|(_, letter)| !matches!(letter, '0'..='9' | '.' | ',' | '-' | '+' | '\u{2212}'))
            .map_or(text.len(), |(at, _)| at);
        let (number, unit) = (&text[..end], text[end..].trim());
        let number = number.replace(',', ".").replace('\u{2212}', "-");
        let number: f64 = number.parse().ok()?;
        let own = self.suffix.trim();
        let per = if unit.is_empty() || unit == own {
            self.per
        } else if self.suffix == " pt" && unit == "li" {
            self.per * 12.0
        } else {
            let (_, count) = LENGTHS.iter().find(|(name, _)| *name == unit)?;
            self.inch? / count
        };
        Some(self.clamp(number * per))
    }

    /// Writes a number of the model with the unit of the field.
    pub fn format(&self, value: f64) -> String {
        let text = format!("{:.2}", value / self.per);
        let text = text.trim_end_matches('0').trim_end_matches('.');
        let text = if text == "-0" { "0" } else { text };
        format!("{text}{}", self.suffix)
    }

    /// The next number above or below on the scale of the steps.
    pub fn next(&self, value: f64, up: bool) -> f64 {
        let at = value / self.per / self.step;
        let nearest = at.round();
        let at = if (at - nearest).abs() < 0.01 {
            nearest + if up { 1.0 } else { -1.0 }
        } else if up {
            at.ceil()
        } else {
            at.floor()
        };
        self.clamp(at * self.step * self.per)
    }
}

#[cfg(test)]
mod tests {
    use super::Unit;

    #[test]
    fn lengths_are_read_in_every_unit() {
        let inches = Unit::length(false, 1440.0, -22.0, 22.0);
        assert_eq!(inches.parse("0.5\""), Some(720.0));
        assert_eq!(inches.parse(" 1,25 "), Some(1800.0));
        assert_eq!(inches.parse("2.54 cm"), Some(1440.0));
        assert_eq!(inches.parse("36pt"), Some(720.0));
        assert_eq!(inches.parse("-1in"), Some(-1440.0));
        assert_eq!(inches.parse("100"), Some(22.0 * 1440.0));
        assert_eq!(inches.parse("5 apples"), None);
        assert_eq!(inches.parse(""), None);
        assert_eq!(inches.format(1800.0), "1.25\"");
        assert_eq!(inches.format(-0.1), "0\"");
        let metric = Unit::length(true, 1440.0, 0.0, 22.0);
        assert_eq!(metric.format(1440.0), "2.54 cm");
        assert_eq!(metric.parse("1").map(f64::round), Some(567.0));
    }

    #[test]
    fn steps_go_along_the_scale() {
        let points = Unit::points(20.0, 6.0, 0.0, 1584.0);
        assert_eq!(points.next(0.0, true), 120.0);
        assert_eq!(points.next(100.0, true), 120.0);
        assert_eq!(points.next(130.0, false), 120.0);
        assert_eq!(points.next(0.0, false), 0.0);
        assert_eq!(points.parse("2 li"), Some(480.0));
    }
}
