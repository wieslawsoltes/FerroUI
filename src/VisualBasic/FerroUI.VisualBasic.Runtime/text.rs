//! The strings of Visual Basic.

use std::borrow::Cow;
use std::fmt;
use std::rc::Rc;

/// A string of UTF-16 units, as the functions of Visual Basic count and cut them. A clone shares
/// the units.
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Text(Option<Rc<Vec<u16>>>);

impl Text {
    pub fn new(units: Vec<u16>) -> Self {
        Self((!units.is_empty()).then(|| Rc::new(units)))
    }

    /// The UTF-16 units.
    pub fn units(&self) -> &[u16] {
        self.0.as_deref().map_or(&[], |units| units.as_slice())
    }

    pub fn len(&self) -> usize {
        self.units().len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    /// Puts units behind the string. This is fast where no other value shares it.
    pub fn push(&mut self, units: &[u16]) {
        if units.is_empty() {
            return;
        }
        match &mut self.0 {
            Some(own) => Rc::make_mut(own).extend_from_slice(units),
            None => self.0 = Some(Rc::new(units.to_vec())),
        }
    }

    /// The units from `start` on, as many as there are of `count`.
    pub fn part(&self, start: usize, count: usize) -> Self {
        let units = self.units();
        let start = start.min(units.len());
        let end = start.saturating_add(count).min(units.len());
        if start == 0 && end == units.len() {
            return self.clone();
        }
        Self::new(units[start..end].to_vec())
    }

    /// The text for Rust. Halves of pairs become the replacement character.
    pub fn to_str(&self) -> String {
        String::from_utf16_lossy(self.units())
    }

    /// The bytes of the ANSI code page 1252; what it does not have is a question mark.
    pub fn to_ansi(&self) -> Vec<u8> {
        self.units().iter().map(|unit| ansi_of(*unit).unwrap_or(b'?')).collect()
    }

    pub fn from_ansi(bytes: &[u8]) -> Self {
        Self::new(bytes.iter().map(|byte| unit_of_ansi(*byte)).collect())
    }
}

/// What the code page 1252 has between 0x80 and 0x9F.
const WINDOWS: [u16; 32] = [
    0x20AC, 0x81, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0x8D, 0x017D, 0x8F,
    0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0x9D, 0x017E, 0x0178,
];

/// The UTF-16 unit of a byte in the code page 1252.
pub fn unit_of_ansi(byte: u8) -> u16 {
    if (0x80..0xA0).contains(&byte) {
        WINDOWS[usize::from(byte - 0x80)]
    } else {
        u16::from(byte)
    }
}

/// The byte of a UTF-16 unit in the code page 1252.
pub fn ansi_of(unit: u16) -> Option<u8> {
    match unit {
        0..=0x7F | 0xA0..=0xFF => Some(unit as u8),
        _ => WINDOWS.iter().position(|known| *known == unit).map(|at| at as u8 + 0x80),
    }
}

/// A unit in lower case, where its character is one unit in both cases.
pub(crate) fn lower(unit: u16) -> u16 {
    if unit < 0x80 {
        return if (0x41..=0x5A).contains(&unit) { unit + 32 } else { unit };
    }
    let Some(character) = char::from_u32(u32::from(unit)) else { return unit };
    let mut lower = character.to_lowercase();
    match (lower.next().map(|one| u16::try_from(u32::from(one))), lower.next()) {
        (Some(Ok(one)), None) => one,
        _ => unit,
    }
}

/// A unit in upper case, where its character is one unit in both cases.
pub(crate) fn upper(unit: u16) -> u16 {
    if unit < 0x80 {
        return if (0x61..=0x7A).contains(&unit) { unit - 32 } else { unit };
    }
    let Some(character) = char::from_u32(u32::from(unit)) else { return unit };
    let mut upper = character.to_uppercase();
    match (upper.next().map(|one| u16::try_from(u32::from(one))), upper.next()) {
        (Some(Ok(one)), None) => one,
        _ => unit,
    }
}

impl From<&str> for Text {
    fn from(text: &str) -> Self {
        Self::new(text.encode_utf16().collect())
    }
}

impl From<String> for Text {
    fn from(text: String) -> Self {
        text.as_str().into()
    }
}

impl From<&String> for Text {
    fn from(text: &String) -> Self {
        text.as_str().into()
    }
}

impl From<Rc<str>> for Text {
    fn from(text: Rc<str>) -> Self {
        (&*text).into()
    }
}

impl From<Cow<'_, str>> for Text {
    fn from(text: Cow<'_, str>) -> Self {
        (&*text).into()
    }
}

impl From<&Text> for String {
    fn from(text: &Text) -> Self {
        text.to_str()
    }
}

impl PartialEq<str> for Text {
    fn eq(&self, other: &str) -> bool {
        self.units().iter().copied().eq(other.encode_utf16())
    }
}

impl PartialEq<&str> for Text {
    fn eq(&self, other: &&str) -> bool {
        *self == **other
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_str())
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.to_str(), f)
    }
}
