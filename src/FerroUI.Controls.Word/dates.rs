//! Dates in the language of a text: the names of months and days, and the forms that are usual.

use ferroui_protranslate_core::{Culture, LocalizedDateTime};
use ferroui_word_model::{DateNames, DateTime, English};

/// Names of months and days in the languages the culture services know. What they do not know is
/// English.
pub(crate) struct Names;

/// The culture of a language. Files count the years as most of the world does, also where the
/// language has a calendar of its own.
fn culture(language: Option<&str>) -> Option<Culture> {
    let language = language.filter(|language| !language.is_empty())?;
    Culture::parse(&format!("{language}-u-ca-gregory-nu-latn")).ok()
}

/// A date in a format of the culture services.
fn shown(date: &DateTime, format: &str, language: Option<&str>) -> Option<String> {
    let instant = LocalizedDateTime::from_unix_timestamp(date.seconds(), 0).ok()?;
    instant.format(format, &culture(language)?).ok()
}

impl DateNames for Names {
    fn month(&self, language: Option<&str>, month: u8, full: bool, beside_day: bool) -> String {
        let date = DateTime {
            year: 2000,
            month,
            day: 1,
            ..DateTime::default()
        };
        // A day in the format gives the form that the name has beside one.
        let format = match (full, beside_day) {
            (true, true) => "dd|MMMM",
            (true, false) => "|MMMM",
            (false, true) => "dd|MMM",
            (false, false) => "|MMM",
        };
        let text = shown(&date, format, language);
        let name = text.and_then(|text| Some(text.split_once('|')?.1.to_owned()));
        name.unwrap_or_else(|| English.month(language, month, full, beside_day))
    }

    fn day(&self, language: Option<&str>, day: u8, full: bool) -> String {
        // The second of January 2000 was a Sunday.
        let date = DateTime {
            year: 2000,
            month: 1,
            day: day % 7 + 2,
            ..DateTime::default()
        };
        let format = if full { "dddd" } else { "ddd" };
        shown(&date, format, language).unwrap_or_else(|| English.day(language, day, full))
    }

    fn half_day(&self, language: Option<&str>, after_noon: bool) -> String {
        let date = DateTime {
            year: 2000,
            month: 1,
            day: 1,
            hour: if after_noon { 13 } else { 1 },
            ..DateTime::default()
        };
        shown(&date, "tt", language).unwrap_or_else(|| English.half_day(language, after_noon))
    }
}

/// A date whose numbers all differ, so that each of them can be found in its text. It is a Tuesday:
/// the short names of Sunday and Monday are also the signs for day and month in East Asia.
const SAMPLE: DateTime = DateTime {
    year: 2019,
    month: 3,
    day: 5,
    hour: 15,
    minute: 6,
    second: 7,
};

/// The picture that gives a text for the sample: its parts are found in the text, the longer ones
/// first and then those that are earlier in the list, and other letters are quoted.
fn picture_of(text: &str, parts: &[(&str, &str)]) -> String {
    let mut picture = String::new();
    let mut is_quoted = false;
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        let found = parts
            .iter()
            .rev()
            .filter(|(part, _)| !part.is_empty() && rest.starts_with(part))
            .max_by_key(|(part, _)| part.len());
        if is_quoted != (found.is_none() && next.is_ascii_alphabetic()) {
            picture.push('\'');
            is_quoted = !is_quoted;
        }
        match found {
            Some((part, code)) => {
                picture.push_str(code);
                rest = &rest[part.len()..];
            }
            None => {
                // Fields are typed with usual spaces.
                picture.push(if next == '\u{202F}' { ' ' } else { next });
                rest = &rest[next.len_utf8()..];
            }
        }
    }
    if is_quoted {
        picture.push('\'');
    }
    picture
}

/// The pictures of a short and a long date, and of the time without and with the seconds.
fn usual(language: Option<&str>) -> Option<[String; 4]> {
    let month = |full| Some(Names.month(language, 3, full, true));
    // Where months only have numbers, the numbers are meant.
    let named = |name: Option<String>| {
        name.filter(|name| !name.starts_with('3'))
            .unwrap_or_default()
    };
    let (long_month, short_month) = (named(month(true)), named(month(false)));
    let (long_day, short_day) = (Names.day(language, 2, true), Names.day(language, 2, false));
    let date = [
        (&*long_day, "dddd"),
        (&*short_day, "ddd"),
        (&*long_month, "MMMM"),
        (&*short_month, "MMM"),
        ("2019", "yyyy"),
        ("19", "yy"),
        ("05", "dd"),
        ("5", "d"),
        ("03", "MM"),
        ("3", "M"),
    ];
    let afternoon = Names.half_day(language, true);
    let time = [
        (&*afternoon, "am/pm"),
        ("15", "HH"),
        ("03", "hh"),
        ("3", "h"),
        ("06", "mm"),
        ("07", "ss"),
    ];
    let of = |format, parts| Some(picture_of(&shown(&SAMPLE, format, language)?, parts));
    Some([
        of("d", &date[..])?,
        of("D", &date)?,
        of("t", &time)?,
        of("T", &time)?,
    ])
}

/// A long date without the day of the week and what parts it from the rest.
fn without_weekday(picture: &str) -> String {
    let is_between = |char: char| char.is_whitespace() || matches!(char, ',' | '،' | '.' | '፣');
    let Some((before, behind)) = picture.split_once("dddd") else {
        return picture.to_owned();
    };
    match before.is_empty() {
        true => behind.trim_start_matches(is_between).to_owned(),
        false => format!("{}{behind}", before.trim_end_matches([' ', ','])),
    }
}

/// The forms of a date, and of the time, that are offered for a language, as pictures of fields.
pub(crate) fn pictures(language: Option<&str>, with_time: bool) -> Vec<String> {
    let usual = usual(language).or_else(|| usual(Some("en-US")));
    let [short, long, time, exact] = usual.unwrap_or_default();
    let full = match short.contains("yyyy") {
        true => short.clone(),
        false => short.replace("yy", "yyyy"),
    };
    let day = without_weekday(&long);
    let mut all = vec![
        full.clone(),
        long,
        day.clone(),
        full.replace("yyyy", "yy"),
        "yyyy-MM-dd".to_owned(),
        "d-MMM-yy".to_owned(),
        day.replace("MMMM", "MMM"),
        "MMMM yyyy".to_owned(),
        "MMM yy".to_owned(),
    ];
    if with_time {
        all.extend([
            format!("{full} {time}"),
            format!("{full} {exact}"),
            time,
            exact,
            "h:mm am/pm".to_owned(),
            "HH:mm:ss".to_owned(),
        ]);
    }
    let mut kept: Vec<String> = Vec::new();
    for picture in all {
        if !picture.is_empty() && !kept.contains(&picture) {
            kept.push(picture);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(picture: &str, language: &str) -> String {
        SAMPLE.format(picture, Some(language), &Names)
    }

    #[test]
    fn months_and_days_have_the_names_of_a_language() {
        assert_eq!(
            text("dddd, d. MMMM yyyy", "de-DE"),
            "Dienstag, 5. März 2019"
        );
        assert_eq!(text("d MMMM yyyy", "pl-PL"), "5 marca 2019");
        assert_eq!(text("MMMM yyyy", "pl-PL"), "marzec 2019");
        assert_eq!(text("h:mm am/pm", "ja-JP"), "3:06 午後");
        assert_eq!(text("dddd", "ja-JP"), "火曜日");
        // The years are the same where another calendar is usual.
        assert_eq!(text("d MMMM yyyy", "th-TH"), "5 มีนาคม 2019");
        assert_eq!(text("MMMM", "no language"), "March");
        assert_eq!(SAMPLE.format("ddd", None, &Names), "Tue");
    }

    #[test]
    fn a_language_has_its_own_forms_of_dates() {
        let first = |language| pictures(Some(language), true)[..4].to_vec();
        assert_eq!(
            first("en-US"),
            ["M/d/yyyy", "dddd, MMMM d, yyyy", "MMMM d, yyyy", "M/d/yy"]
        );
        assert_eq!(
            first("de-DE"),
            [
                "dd.MM.yyyy",
                "dddd, d. MMMM yyyy",
                "d. MMMM yyyy",
                "dd.MM.yy"
            ]
        );
        let spanish = first("es-ES");
        assert_eq!(spanish[1], "dddd, d 'de' MMMM 'de' yyyy");
        assert_eq!(text(&spanish[2], "es-ES"), "5 de marzo de 2019");
        assert_eq!(first("ja-JP")[2], "yyyy年M月d日");
        for (tag, _) in ferroui_controls_office::LANGUAGES {
            for picture in pictures(Some(tag), true) {
                let text = text(&picture, tag);
                assert!(!text.contains('\''), "{tag}: {picture} is {text}");
            }
            let [short, long, time, exact] = usual(Some(tag)).unwrap();
            for (format, picture) in [("d", short), ("D", long), ("t", time), ("T", exact)] {
                let wanted = shown(&SAMPLE, format, Some(tag)).unwrap();
                let wanted = wanted.replace('\u{202F}', " ");
                assert_eq!(text(&picture, tag), wanted, "{tag}: {picture}");
            }
        }
    }
}
