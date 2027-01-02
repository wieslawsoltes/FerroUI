//! The properties of a document as they are in its package: `BuiltinDocumentProperties` and
//! `CustomDocumentProperties` of Excel, Word and PowerPoint.

use crate::PropertyStore;
use ferroui_openxml::properties::{CoreProperties, CustomProperties, CustomValue, ExtendedProperties};
use ferroui_openxml::Package;
use ferroui_visualbasic_runtime::{Fault, Outcome, Value};

/// A document with a package.
pub trait PackageOwner {
    /// Reads something of the package.
    fn read(&self, read: &mut dyn FnMut(&Package));

    /// Changes the package, which makes the document one that has to be saved.
    fn change(&self, change: &mut dyn FnMut(&mut Package));
}

/// The properties of the package of a document.
pub struct PackageProperties<T> {
    owner: T,
    is_custom: bool,
}

/// Where a built-in property is.
enum Place {
    Core(fn(&mut CoreProperties) -> &mut Option<String>),
    /// The time is written by who saves the document.
    Time(fn(&mut CoreProperties) -> &mut Option<String>),
    Text(&'static str),
    Number(&'static str),
}

const BUILT_IN: [(&str, Place); 34] = [
    ("Title", Place::Core(|own| &mut own.title)),
    ("Subject", Place::Core(|own| &mut own.subject)),
    ("Author", Place::Core(|own| &mut own.creator)),
    ("Keywords", Place::Core(|own| &mut own.keywords)),
    ("Comments", Place::Core(|own| &mut own.description)),
    ("Template", Place::Text("Template")),
    ("Last author", Place::Core(|own| &mut own.last_modified_by)),
    ("Revision number", Place::Core(|own| &mut own.revision)),
    ("Application name", Place::Text("Application")),
    ("Last print date", Place::Time(|own| &mut own.last_printed)),
    ("Creation date", Place::Time(|own| &mut own.created)),
    ("Last save time", Place::Time(|own| &mut own.modified)),
    ("Total editing time", Place::Number("TotalTime")),
    ("Number of pages", Place::Number("Pages")),
    ("Number of words", Place::Number("Words")),
    ("Number of characters", Place::Number("Characters")),
    ("Security", Place::Number("DocSecurity")),
    ("Category", Place::Core(|own| &mut own.category)),
    ("Format", Place::Text("PresentationFormat")),
    ("Manager", Place::Text("Manager")),
    ("Company", Place::Text("Company")),
    ("Number of bytes", Place::Number("Bytes")),
    ("Number of lines", Place::Number("Lines")),
    ("Number of paragraphs", Place::Number("Paragraphs")),
    ("Number of slides", Place::Number("Slides")),
    ("Number of notes", Place::Number("Notes")),
    ("Number of hidden Slides", Place::Number("HiddenSlides")),
    ("Number of multimedia clips", Place::Number("MMClips")),
    ("Hyperlink base", Place::Text("HyperlinkBase")),
    ("Number of characters (with spaces)", Place::Number("CharactersWithSpaces")),
    ("Content type", Place::Core(|own| &mut own.content_type)),
    ("Content status", Place::Core(|own| &mut own.content_status)),
    ("Language", Place::Core(|own| &mut own.language)),
    ("Document version", Place::Core(|own| &mut own.version)),
];

/// The days from 30 December 1899 to a date of the Gregorian calendar.
fn day_of(year: i64, month: i64, day: i64) -> i64 {
    // The year begins in March, so that the day that leap years add is its last one.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    365 * year + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + (153 * month + 2) / 5 + day - 693_900
}

/// A time as `2026-03-01T12:30:00Z`, as the number of a date.
fn date_of(text: &str) -> Option<f64> {
    let (date, time) = text.trim().split_once('T').unwrap_or((text.trim(), ""));
    let mut numbers = date.splitn(3, '-').map(|part| part.parse::<i64>().ok());
    let (year, month, day) = (numbers.next()??, numbers.next().unwrap_or(Some(1))?, numbers.next().unwrap_or(Some(1))?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || !(100..=9999).contains(&year) {
        return None;
    }
    let time = time.trim_end_matches('Z');
    let mut parts = time.splitn(3, ':').map(|part| part.parse::<f64>().unwrap_or(0.0));
    let mut part = || parts.next().unwrap_or(0.0);
    let seconds = part() * 3600.0 + part() * 60.0 + part();
    Some(day_of(year, month, day) as f64 + seconds / 86_400.0)
}

/// The number of a date as a time like `2026-03-01T12:30:00Z`.
fn text_of(date: f64) -> String {
    let seconds = (date * 86_400.0).round();
    let (day, second) = ((seconds / 86_400.0).floor() as i64, seconds.rem_euclid(86_400.0) as i64);
    let mut year = 1899 + day.div_euclid(366);
    while day_of(year + 1, 1, 1) <= day {
        year += 1;
    }
    let month = (1..=12).rev().find(|month| day_of(year, *month, 1) <= day).unwrap_or(1);
    let of_month = day - day_of(year, month, 1) + 1;
    format!("{year:04}-{month:02}-{of_month:02}T{:02}:{:02}:{:02}Z", second / 3600, second / 60 % 60, second % 60)
}

fn value_of(value: &CustomValue) -> Value {
    match value {
        CustomValue::Text(text) => Value::text(text.as_str()),
        CustomValue::Integer(number) => i32::try_from(*number).map_or_else(|_| Value::Double(*number as f64), Value::Long),
        CustomValue::Number(number) => Value::Double(*number),
        CustomValue::Boolean(flag) => Value::Boolean(*flag),
        CustomValue::Date(text) => date_of(text).map_or_else(|| Value::text(text.as_str()), Value::Date),
        CustomValue::Other(element) => Value::text(element.text()),
    }
}

fn custom_value(value: &Value) -> Outcome<CustomValue> {
    Ok(match value {
        Value::Boolean(flag) => CustomValue::Boolean(*flag),
        Value::Date(date) => CustomValue::Date(text_of(*date)),
        Value::Byte(_) | Value::Integer(_) | Value::Long(_) => CustomValue::Integer(value.to_i32()?.into()),
        value if value.is_number() => CustomValue::Number(value.to_f64()?),
        value => CustomValue::Text(value.to_str()?),
    })
}

impl<T: PackageOwner> PackageProperties<T> {
    /// The properties that every document has, or the ones of the user.
    pub const fn new(owner: T, is_custom: bool) -> Self {
        Self { owner, is_custom }
    }

    fn read<V: Default>(&self, mut read: impl FnMut(&Package) -> V) -> V {
        let mut result = V::default();
        self.owner.read(&mut |package| result = read(package));
        result
    }

    fn change_custom(&self, change: impl Fn(&mut CustomProperties)) {
        self.owner.change(&mut |package| {
            let mut properties = CustomProperties::read(package).unwrap_or_default();
            change(&mut properties);
            properties.write(package);
        });
    }
}

impl<T: PackageOwner> PropertyStore for PackageProperties<T> {
    fn names(&self) -> Vec<String> {
        if !self.is_custom {
            return BUILT_IN.iter().map(|(name, _)| (*name).to_owned()).collect();
        }
        let custom = self.read(|package| CustomProperties::read(package).unwrap_or_default());
        custom.items.into_iter().map(|(name, _)| name).collect()
    }

    fn get(&self, name: &str) -> Value {
        if self.is_custom {
            let custom = self.read(|package| CustomProperties::read(package).unwrap_or_default());
            return custom.get(name).map_or(Value::Empty, value_of);
        }
        let Some((_, place)) = BUILT_IN.iter().find(|(own, _)| own.eq_ignore_ascii_case(name)) else { return Value::Empty };
        match place {
            Place::Core(field) => {
                let mut core = self.read(|package| CoreProperties::read(package).unwrap_or_default());
                Value::text(field(&mut core).take().unwrap_or_default())
            }
            Place::Time(field) => {
                let mut core = self.read(|package| CoreProperties::read(package).unwrap_or_default());
                field(&mut core).take().and_then(|text| date_of(&text)).map_or(Value::Empty, Value::Date)
            }
            Place::Text(own) => Value::text(
                self.read(|package| ExtendedProperties::read(package).unwrap_or_default().get(own)).unwrap_or_default(),
            ),
            Place::Number(own) => {
                let text = self.read(|package| ExtendedProperties::read(package).unwrap_or_default().get(own));
                text.and_then(|text| text.trim().parse().ok()).map_or(Value::Empty, Value::Long)
            }
        }
    }

    fn set(&self, name: &str, value: &Value) -> Outcome<()> {
        if self.is_custom {
            let value = custom_value(value)?;
            self.change_custom(|custom| match custom.items.iter_mut().find(|(own, _)| own.eq_ignore_ascii_case(name)) {
                Some((_, known)) => *known = value.clone(),
                None => custom.items.push((name.to_owned(), value.clone())),
            });
            return Ok(());
        }
        let place = BUILT_IN.iter().find(|(own, _)| own.eq_ignore_ascii_case(name));
        let (_, place) = place.ok_or_else(Fault::argument)?;
        let text = match (place, value) {
            (Place::Time(_), value) => text_of(value.to_f64()?),
            (Place::Number(_), value) => value.to_i32()?.to_string(),
            (_, value) => value.to_str()?,
        };
        self.owner.change(&mut |package| match place {
            Place::Core(field) | Place::Time(field) => {
                let mut core = CoreProperties::read(package).unwrap_or_default();
                *field(&mut core) = Some(text.clone()).filter(|text| !text.is_empty());
                core.write(package);
            }
            Place::Text(own) | Place::Number(own) => {
                let mut extended = ExtendedProperties::read(package).unwrap_or_default();
                extended.set(own, text.as_str());
                extended.write(package);
            }
        });
        Ok(())
    }

    fn remove(&self, name: &str) -> Outcome<()> {
        if !self.is_custom {
            return Err(Fault::error(445));
        }
        self.change_custom(|custom| custom.items.retain(|(own, _)| !own.eq_ignore_ascii_case(name)));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct Document(RefCell<Package>);

    impl PackageOwner for Document {
        fn read(&self, read: &mut dyn FnMut(&Package)) {
            read(&self.0.borrow());
        }

        fn change(&self, change: &mut dyn FnMut(&mut Package)) {
            change(&mut self.0.borrow_mut());
        }
    }

    #[test]
    fn dates_are_written_and_read() {
        for (date, text) in
            [(46_082.5, "2026-03-01T12:00:00Z"), (36_585.0, "2000-02-29T00:00:00Z"), (1.0, "1899-12-31T00:00:00Z")]
        {
            assert_eq!((text_of(date).as_str(), date_of(text)), (text, Some(date)));
        }
        assert_eq!(date_of("no date"), None);
    }

    #[test]
    fn properties_are_kept_in_the_package() -> Outcome<()> {
        let built_in = PackageProperties::new(Document(RefCell::new(Package::new())), false);
        built_in.set("title", &Value::text("Sales"))?;
        built_in.set("Company", &Value::text("Ferro"))?;
        built_in.set("Creation date", &Value::Date(46_082.5))?;
        assert_eq!(built_in.get("Title").to_str()?, "Sales");
        assert_eq!(built_in.get("company").to_str()?, "Ferro");
        assert!(matches!(built_in.get("Creation date"), Value::Date(date) if (date - 46_082.5).abs() < 1e-9));
        assert!(built_in.get("Number of slides").is_empty() && built_in.remove("Title").is_err());

        let custom = PackageProperties::new(built_in.owner, true);
        custom.set("Checked", &Value::TRUE)?;
        custom.set("Count", &Value::Long(3))?;
        custom.set("count", &Value::Long(4))?;
        assert_eq!(custom.names(), ["Checked", "Count"]);
        assert_eq!((custom.get("COUNT").to_i32()?, custom.get("Checked").to_bool()?), (4, true));
        custom.remove("checked")?;
        assert_eq!(custom.names(), ["Count"]);
        Ok(())
    }
}
