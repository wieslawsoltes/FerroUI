//! The tables of a font that mathematics needs: `MATH` and a part of `GSUB`.
//!
//! The tables are read where they are asked, and nothing is trusted: an offset that leads out of
//! the table, or a count that is too large, gives no value.

use std::ops::Range;

/// The bytes of a table, or of a part of one that begins at an offset.
#[derive(Clone, Copy)]
struct Bytes<'a>(&'a [u8]);

impl<'a> Bytes<'a> {
    fn u16(self, at: usize) -> Option<u16> {
        let bytes = self.0.get(at..at.checked_add(2)?)?;
        Some(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn i16(self, at: usize) -> Option<i16> {
        self.u16(at).map(|value| value as i16)
    }

    fn u32(self, at: usize) -> Option<usize> {
        Some((usize::from(self.u16(at)?) << 16) | usize::from(self.u16(at + 2)?))
    }

    fn from(self, offset: usize) -> Option<Self> {
        self.0.get(offset..).map(Self)
    }

    /// The table that the offset at a place leads to. An offset of zero leads nowhere.
    fn link(self, at: usize) -> Option<Self> {
        match self.u16(at)? {
            0 => None,
            offset => self.from(usize::from(offset)),
        }
    }

    /// The number of a glyph in a coverage table.
    fn coverage(self, glyph: u16) -> Option<usize> {
        let count = usize::from(self.u16(2)?);
        match self.u16(0)? {
            1 => {
                let index = partition(count, |index| {
                    self.u16(4 + index * 2).is_some_and(|other| other < glyph)
                });
                (self.u16(4 + index * 2)? == glyph && index < count).then_some(index)
            }
            2 => {
                let index = partition(count, |index| {
                    self.u16(6 + index * 6).is_some_and(|end| end < glyph)
                });
                let record = self.from(4 + index * 6).filter(|_| index < count)?;
                let start = record.u16(0)?;
                let first = usize::from(record.u16(4)?);
                glyph
                    .checked_sub(start)
                    .map(|distance| first + usize::from(distance))
            }
            _ => None,
        }
    }
}

/// The first index of a sorted list that is not before what is looked for.
fn partition(count: usize, is_before: impl Fn(usize) -> bool) -> usize {
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = (low + high) / 2;
        if is_before(middle) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

/// The constants of a `MATH` table that are lengths, in the order of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Constant {
    MathLeading,
    AxisHeight,
    AccentBaseHeight,
    FlattenedAccentBaseHeight,
    SubscriptShiftDown,
    SubscriptTopMax,
    SubscriptBaselineDropMin,
    SuperscriptShiftUp,
    SuperscriptShiftUpCramped,
    SuperscriptBottomMin,
    SuperscriptBaselineDropMax,
    SubSuperscriptGapMin,
    SuperscriptBottomMaxWithSubscript,
    SpaceAfterScript,
    UpperLimitGapMin,
    UpperLimitBaselineRiseMin,
    LowerLimitGapMin,
    LowerLimitBaselineDropMin,
    StackTopShiftUp,
    StackTopDisplayStyleShiftUp,
    StackBottomShiftDown,
    StackBottomDisplayStyleShiftDown,
    StackGapMin,
    StackDisplayStyleGapMin,
    StretchStackTopShiftUp,
    StretchStackBottomShiftDown,
    StretchStackGapAboveMin,
    StretchStackGapBelowMin,
    FractionNumeratorShiftUp,
    FractionNumeratorDisplayStyleShiftUp,
    FractionDenominatorShiftDown,
    FractionDenominatorDisplayStyleShiftDown,
    FractionNumeratorGapMin,
    FractionNumDisplayStyleGapMin,
    FractionRuleThickness,
    FractionDenominatorGapMin,
    FractionDenomDisplayStyleGapMin,
    SkewedFractionHorizontalGap,
    SkewedFractionVerticalGap,
    OverbarVerticalGap,
    OverbarRuleThickness,
    OverbarExtraAscender,
    UnderbarVerticalGap,
    UnderbarRuleThickness,
    UnderbarExtraDescender,
    RadicalVerticalGap,
    RadicalDisplayStyleVerticalGap,
    RadicalRuleThickness,
    RadicalExtraAscender,
    RadicalKernBeforeDegree,
    RadicalKernAfterDegree,
}

/// The count of the lengths.
pub(crate) const CONSTANTS: usize = Constant::RadicalKernAfterDegree as usize + 1;

/// A corner of a glyph that a script is moved closer to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Corner {
    TopRight = 0,
    TopLeft = 1,
    BottomRight = 2,
    BottomLeft = 3,
}

/// A piece of a stretched glyph. Lengths are in units of the font.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Part {
    pub glyph: u16,
    /// How far the next piece may begin before the end of this one, and the one before after its
    /// start.
    pub start_overlap: u16,
    pub end_overlap: u16,
    pub length: u16,
    pub is_repeated: bool,
}

/// The `MATH` table of a font.
pub(crate) struct MathTable {
    data: Vec<u8>,
}

impl MathTable {
    pub fn new(data: &[u8]) -> Option<Self> {
        let table = Self {
            data: data.to_vec(),
        };
        (table.bytes().u16(0)? == 1 && table.bytes().link(4).is_some()).then_some(table)
    }

    fn bytes(&self) -> Bytes<'_> {
        Bytes(&self.data)
    }

    /// The sizes of scripts and of scripts of scripts in percent.
    pub fn script_percents(&self) -> Option<(i16, i16)> {
        let constants = self.bytes().link(4)?;
        Some((constants.i16(0)?, constants.i16(2)?))
    }

    /// The least height of an operator of a displayed equation.
    pub fn display_operator_height(&self) -> Option<u16> {
        self.bytes().link(4)?.u16(6)
    }

    pub fn constant(&self, constant: Constant) -> Option<i16> {
        self.bytes().link(4)?.i16(8 + constant as usize * 4)
    }

    pub fn degree_raise_percent(&self) -> Option<i16> {
        self.bytes().link(4)?.i16(8 + CONSTANTS * 4)
    }

    /// The value of a glyph in one of the lists of the glyph information.
    fn glyph_value(&self, list: usize, glyph: u16) -> Option<i16> {
        let list = self.bytes().link(6)?.link(list)?;
        let index = list.link(0)?.coverage(glyph)?;
        (index < usize::from(list.u16(2)?)).then(|| list.i16(4 + index * 4))?
    }

    pub fn italics_correction(&self, glyph: u16) -> Option<i16> {
        self.glyph_value(0, glyph)
    }

    /// Where the middle of an accent over the glyph goes, from its left edge.
    pub fn accent_attachment(&self, glyph: u16) -> Option<i16> {
        self.glyph_value(2, glyph)
    }

    /// Whether the glyph is a taller form of another one.
    pub fn is_extended_shape(&self, glyph: u16) -> bool {
        let coverage = self.bytes().link(6).and_then(|info| info.link(4));
        coverage.is_some_and(|coverage| coverage.coverage(glyph).is_some())
    }

    /// The kerning of a glyph at a height over its baseline.
    pub fn kern(&self, glyph: u16, corner: Corner, height: f64) -> Option<i16> {
        let list = self.bytes().link(6)?.link(6)?;
        let index = list.link(0)?.coverage(glyph)?;
        let kern = list
            .link(4 + index * 8 + corner as usize * 2)
            .filter(|_| index < usize::from(list.u16(2).unwrap_or(0)))?;
        let count = usize::from(kern.u16(0)?);
        let level = partition(count, |index| {
            kern.i16(2 + index * 4)
                .is_some_and(|other| f64::from(other) < height)
        });
        kern.i16(2 + (count + level) * 4)
    }

    /// How far two pieces of a stretched glyph are over each other at least.
    pub fn least_overlap(&self) -> u16 {
        self.bytes()
            .link(8)
            .and_then(|variants| variants.u16(0))
            .unwrap_or(0)
    }

    fn construction(&self, glyph: u16, is_vertical: bool) -> Option<Bytes<'_>> {
        let variants = self.bytes().link(8)?;
        let vertical = usize::from(variants.u16(6)?);
        let (coverage, first, count) = if is_vertical {
            (2, 0, vertical)
        } else {
            (4, vertical, usize::from(variants.u16(8)?))
        };
        let index = variants
            .link(coverage)?
            .coverage(glyph)
            .filter(|index| *index < count)?;
        variants.link(10 + (first + index) * 2)
    }

    /// The larger forms of a glyph with their heights or widths, the smallest first.
    pub fn variants(&self, glyph: u16, is_vertical: bool) -> Vec<(u16, u16)> {
        let Some(construction) = self.construction(glyph, is_vertical) else {
            return Vec::new();
        };
        let count = construction.u16(2).unwrap_or(0);
        (0..usize::from(count))
            .map_while(|index| {
                Some((
                    construction.u16(4 + index * 4)?,
                    construction.u16(6 + index * 4)?,
                ))
            })
            .collect()
    }

    /// The pieces a glyph is put together of, from the bottom or the left, and the italics
    /// correction of the whole.
    pub fn assembly(&self, glyph: u16, is_vertical: bool) -> Option<(Vec<Part>, i16)> {
        let assembly = self.construction(glyph, is_vertical)?.link(0)?;
        let count = usize::from(assembly.u16(4)?);
        let parts: Vec<Part> = (0..count)
            .map_while(|index| {
                let part = assembly.from(6 + index * 10)?;
                Some(Part {
                    glyph: part.u16(0)?,
                    start_overlap: part.u16(2)?,
                    end_overlap: part.u16(4)?,
                    length: part.u16(6)?,
                    is_repeated: part.u16(8)? & 1 != 0,
                })
            })
            .collect();
        (!parts.is_empty()).then_some((parts, assembly.i16(0)?))
    }
}

/// The glyphs that a feature of `GSUB` gives for single glyphs.
pub(crate) struct Substitutes {
    data: Vec<u8>,
    /// Where the subtables of the lookups of each asked feature begin, with the type of the
    /// lookup.
    features: Vec<Vec<(u16, usize)>>,
}

impl Substitutes {
    pub fn new(data: &[u8], tags: &[&[u8; 4]]) -> Self {
        let bytes = Bytes(data);
        let features = tags
            .iter()
            .map(|tag| subtables(bytes, tag).unwrap_or_default())
            .collect::<Vec<_>>();
        let is_used = features.iter().any(|feature| !feature.is_empty());
        Self {
            data: if is_used { data.to_vec() } else { Vec::new() },
            features,
        }
    }

    /// What the feature of that number makes of a glyph. `alternate` chooses among several.
    pub fn get(&self, feature: usize, glyph: u16, alternate: usize) -> Option<u16> {
        let bytes = Bytes(&self.data);
        self.features
            .get(feature)?
            .iter()
            .find_map(|(kind, offset)| {
                let table = bytes.from(*offset)?;
                let index = table.link(2)?.coverage(glyph)?;
                match (kind, table.u16(0)?) {
                    (1, 1) => Some(glyph.wrapping_add(table.u16(4)?)),
                    (1, 2) => {
                        (index < usize::from(table.u16(4)?)).then(|| table.u16(6 + index * 2))?
                    }
                    (3, 1) => {
                        let set = table
                            .link(6 + index * 2)
                            .filter(|_| index < usize::from(table.u16(4).unwrap_or(0)))?;
                        let count = usize::from(set.u16(0)?);
                        set.u16(2 + alternate.min(count.checked_sub(1)?) * 2)
                    }
                    _ => None,
                }
            })
    }
}

/// A list of numbers that begins with its count.
fn numbers(table: Bytes<'_>, at: usize) -> impl Iterator<Item = usize> + '_ {
    let range: Range<usize> = 0..usize::from(table.u16(at).unwrap_or(0));
    range.map_while(move |index| table.u16(at + 2 + index * 2).map(usize::from))
}

fn subtables(gsub: Bytes<'_>, tag: &[u8; 4]) -> Option<Vec<(u16, usize)>> {
    let features = gsub.link(6)?;
    let lookups_at = usize::from(gsub.u16(8)?);
    let lookups = gsub.from(lookups_at)?;
    let mut numbers_of_lookups: Vec<usize> = Vec::new();
    for index in 0..usize::from(features.u16(0)?) {
        let record = 2 + index * 6;
        if features.0.get(record..record + 4) == Some(tag) {
            if let Some(feature) = features.link(record + 4) {
                numbers_of_lookups.extend(numbers(feature, 2));
            }
        }
    }
    numbers_of_lookups.sort_unstable();
    numbers_of_lookups.dedup();
    let mut found = Vec::new();
    for number in numbers_of_lookups {
        let Some(offset) = lookups.u16(2 + number * 2).map(usize::from) else {
            continue;
        };
        let Some(lookup) = lookups.from(offset) else {
            continue;
        };
        let kind = lookup.u16(0)?;
        for subtable in numbers(lookup, 4) {
            let at = lookups_at + offset + subtable;
            // The seventh kind only says where a subtable of another kind is.
            match (kind, gsub.from(at)) {
                (1 | 3, Some(_)) => found.push((kind, at)),
                (7, Some(extension)) => {
                    if let (Some(kind), Some(distance)) = (extension.u16(2), extension.u32(4)) {
                        found.push((kind, at + distance));
                    }
                }
                _ => {}
            }
        }
    }
    Some(found)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn words(words: &[i32]) -> Vec<u8> {
        words
            .iter()
            .flat_map(|word| (*word as u16).to_be_bytes())
            .collect()
    }

    /// A table in which glyph 5 is in each list, as the specification describes it.
    pub fn small_table() -> Vec<u8> {
        const COVERAGE: [i32; 3] = [1, 1, 5];
        // The percents, two heights, and lengths of 100 more than their number.
        let mut constants = vec![70, 50, 1000, 1500];
        constants.extend((0..CONSTANTS as i32).flat_map(|index| [100 + index, 0]));
        constants.push(60);
        let mut info = vec![8, 22, 36, 42];
        info.extend([8, 1, 77, 0]);
        info.extend(COVERAGE);
        info.extend([8, 1, 333, 0]);
        info.extend(COVERAGE);
        info.extend(COVERAGE);
        // The kerning of the top right corner: 10 up to a height of 200, and -20 above it.
        info.extend([12, 1, 18, 0, 0, 0]);
        info.extend(COVERAGE);
        info.extend([1, 200, 0, 10, 0, -20, 0]);
        let mut variants = vec![20, 12, 0, 1, 0, 18];
        variants.extend(COVERAGE);
        variants.extend([12, 2, 10, 1200, 11, 1800]);
        variants.extend([
            30, 0, 3, 20, 0, 50, 500, 0, 21, 50, 50, 400, 1, 22, 50, 0, 500, 0,
        ]);
        let info_at = 10 + constants.len() as i32 * 2;
        let mut all = vec![1, 0, 10, info_at, info_at + info.len() as i32 * 2];
        all.extend(constants);
        all.extend(info);
        all.extend(variants);
        words(&all)
    }

    #[test]
    fn the_lists_of_glyphs_are_read() {
        let table = MathTable::new(&small_table()).unwrap();
        assert_eq!(
            (table.italics_correction(5), table.italics_correction(6)),
            (Some(77), None)
        );
        assert_eq!(table.accent_attachment(5), Some(333));
        assert!(table.is_extended_shape(5) && !table.is_extended_shape(4));
        assert_eq!(
            [100.0, 200.0, 201.0].map(|height| table.kern(5, Corner::TopRight, height)),
            [Some(10), Some(10), Some(-20)]
        );
        assert_eq!(table.kern(5, Corner::TopLeft, 0.0), None);
        assert_eq!(table.least_overlap(), 20);
        assert_eq!(table.variants(5, true), [(10, 1200), (11, 1800)]);
        assert!(table.variants(5, false).is_empty());
        let (parts, correction) = table.assembly(5, true).unwrap();
        assert_eq!(
            (
                parts.len(),
                correction,
                parts[1].is_repeated,
                parts[2].length
            ),
            (3, 30, true, 500)
        );
    }

    #[test]
    fn a_feature_gives_other_glyphs() {
        // One script, one feature with two lookups: a list of glyphs, and alternates.
        let mut data = vec![1, 0, 0, 10, 24];
        data.extend([1, 0x7373, 0x7479, 8, 0, 2, 0]);
        *data.last_mut().unwrap() = 0;
        data.push(1);
        let lookups = data.len() as i32 * 2;
        data[4] = lookups;
        data.extend([2, 6, 28]);
        data.extend([1, 0, 1, 8]);
        data.extend([2, 8, 1, 40]);
        data.extend([1, 1, 5]);
        data.extend([3, 0, 1, 8]);
        data.extend([1, 8, 1, 14]);
        data.extend([1, 1, 7]);
        data.extend([2, 50, 51]);
        let substitutes = Substitutes::new(&words(&data), &[b"ssty", b"dtls"]);
        assert_eq!(substitutes.get(0, 5, 0), Some(40));
        assert_eq!(
            [0, 1, 9].map(|level| substitutes.get(0, 7, level)),
            [Some(50), Some(51), Some(51)]
        );
        assert_eq!(
            (substitutes.get(0, 6, 0), substitutes.get(1, 5, 0)),
            (None, None)
        );
    }

    #[test]
    fn constants_are_where_the_specification_has_them() {
        let table = MathTable::new(&small_table()).unwrap();
        assert_eq!(table.script_percents(), Some((70, 50)));
        assert_eq!(table.display_operator_height(), Some(1500));
        assert_eq!(table.constant(Constant::AxisHeight), Some(101));
        assert_eq!(table.constant(Constant::FractionRuleThickness), Some(134));
        assert_eq!(table.constant(Constant::RadicalKernAfterDegree), Some(150));
        assert_eq!(table.degree_raise_percent(), Some(60));
    }

    #[test]
    fn coverage_finds_glyphs_in_lists_and_ranges() {
        let list = words(&[1, 3, 4, 9, 20]);
        let ranges = words(&[2, 2, 4, 6, 0, 10, 12, 3]);
        let find = |data: &[u8], glyph| Bytes(data).coverage(glyph);
        assert_eq!(
            [4, 9, 20, 5, 30].map(|glyph| find(&list, glyph)),
            [Some(0), Some(1), Some(2), None, None]
        );
        assert_eq!(
            [4, 6, 7, 11, 13].map(|glyph| find(&ranges, glyph)),
            [Some(0), Some(2), None, Some(4), None]
        );
    }

    #[test]
    fn a_broken_table_gives_nothing() {
        let data = small_table();
        for end in 0..data.len() {
            if let Some(table) = MathTable::new(&data[..end]) {
                table.constant(Constant::RadicalKernAfterDegree);
                table.italics_correction(5);
                table.kern(5, Corner::TopLeft, 10.0);
                table.variants(5, true);
                table.assembly(5, false);
            }
        }
        // Every word once as an offset or a count that leads out of the table.
        for at in (4..data.len()).step_by(2) {
            let mut data = data.clone();
            data[at..at + 2].copy_from_slice(&[0xFF, 0xFF]);
            if let Some(table) = MathTable::new(&data) {
                table.constant(Constant::AxisHeight);
                table.italics_correction(5);
                table.accent_attachment(5);
                table.kern(5, Corner::TopRight, 0.0);
                table.variants(5, true);
                table.assembly(5, true);
            }
            Substitutes::new(&data, &[b"ssty"]).get(0, 5, 0);
        }
    }
}
