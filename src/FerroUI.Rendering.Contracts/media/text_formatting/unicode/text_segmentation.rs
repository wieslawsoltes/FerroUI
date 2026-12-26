use super::{Codepoint, GraphemeBreakClass};

const CARRIAGE_RETURN: u32 = 0x000D;
const LINE_FEED: u32 = 0x000A;
const ZERO_WIDTH_JOINER: u16 = 0x200D;

/// Pure text segmentation over UTF-16 text, with offsets in code units.
#[doc(hidden)]
pub struct TextSegmentation;

impl TextSegmentation {
    /// Gets the offset that backspace at `offset` deletes back to.
    ///
    /// Backspace deletes less than a grapheme cluster, so a cluster such as a consonant with vowel signs or an emoji with a skin tone
    /// modifier can be corrected one piece at a time. It deletes the codepoint before the offset, widened by the first matching rule:
    ///
    /// - BS1: CR LF is deleted as one unit, and no other rule extends a line break.
    /// - BS2: A variation selector is deleted with the codepoint it modifies. A selector after a line break, a control, or a mark has
    ///   nothing to modify and is deleted alone.
    /// - BS3: A regional indicator that completes a flag is deleted with its partner.
    /// - BS4: A tag character is deleted with the tag characters before it, which leaves the base of a tag sequence such as the black
    ///   flag of a subdivision flag.
    ///
    /// Then:
    ///
    /// - BS5: A zero width joiner between two pictographs of an emoji sequence is deleted with the pictograph after it. Elsewhere the
    ///   joiner stays: in Indic scripts it selects a conjunct form, which must survive retyping the last consonant.
    ///
    /// Deleting only part of those sequences leaves text nobody typed on purpose: a text-style glyph, a lone regional indicator, or
    /// invisible tags and joiners that each take another press.
    pub fn backspace_start(offset: usize, text: &[u16]) -> usize {
        let offset = offset.min(text.len());
        if offset == 0 {
            return 0;
        }

        let (mut start, deleted) = previous_codepoint(offset, text);

        // BS1
        if deleted.value() == LINE_FEED {
            return if start > 0 && u32::from(text[start - 1]) == CARRIAGE_RETURN { start - 1 } else { start };
        }
        if deleted.value() == CARRIAGE_RETURN {
            return start;
        }

        // The first codepoint of the deletion, which decides whether BS5 applies.
        let mut first = deleted;

        if is_variation_selector(deleted) {
            // BS2
            if start > 0 {
                let (base_start, base) = previous_codepoint(start, text);
                if can_take_variation_selector(base) {
                    (start, first) = (base_start, base);
                }
            }
        } else if is_regional_indicator(deleted) && regional_indicators_before(start, text) % 2 == 1 {
            // BS3
            (start, first) = previous_codepoint(start, text);
        } else if is_tag(deleted) {
            // BS4
            while start > 0 {
                let (previous_start, previous) = previous_codepoint(start, text);
                if !is_tag(previous) {
                    break;
                }
                start = previous_start;
            }
        }

        // BS5
        if is_extended_pictographic(first)
            && start > 0
            && text[start - 1] == ZERO_WIDTH_JOINER
            && ends_with_emoji_element(start - 1, text)
        {
            start -= 1;
        }

        start
    }
}

/// Gets whether the text before `offset` is a pictograph followed by any number of extending codepoints such as variation selectors,
/// skin tone modifiers, or tags.
fn ends_with_emoji_element(mut offset: usize, text: &[u16]) -> bool {
    while offset > 0 {
        let (start, codepoint) = previous_codepoint(offset, text);
        if codepoint.grapheme_break_class() != GraphemeBreakClass::Extend {
            return is_extended_pictographic(codepoint);
        }
        offset = start;
    }
    false
}

fn can_take_variation_selector(codepoint: Codepoint) -> bool {
    !matches!(
        codepoint.grapheme_break_class(),
        GraphemeBreakClass::Control | GraphemeBreakClass::CR | GraphemeBreakClass::LF | GraphemeBreakClass::Extend | GraphemeBreakClass::ZWJ
    )
}

fn is_extended_pictographic(codepoint: Codepoint) -> bool {
    codepoint.grapheme_break_class() == GraphemeBreakClass::ExtendedPictographic
}

/// Gets the codepoint that ends at `offset`, and its start.
fn previous_codepoint(offset: usize, text: &[u16]) -> (usize, Codepoint) {
    // Reading at a low surrogate decodes the pair it closes; any other unit starts its own codepoint.
    let (codepoint, count) = Codepoint::read_at(text, offset - 1);
    let is_low_surrogate = (0xDC00..=0xDFFF).contains(&text[offset - 1]);
    (if is_low_surrogate { offset - count } else { offset - 1 }, codepoint)
}

fn regional_indicators_before(mut offset: usize, text: &[u16]) -> usize {
    let mut count = 0;
    while offset > 0 {
        let (start, codepoint) = previous_codepoint(offset, text);
        if !is_regional_indicator(codepoint) {
            break;
        }
        (offset, count) = (start, count + 1);
    }
    count
}

/// The Tags block: tag spec characters and the cancel tag.
fn is_tag(codepoint: Codepoint) -> bool {
    matches!(codepoint.value(), 0xE0020..=0xE007F)
}

fn is_regional_indicator(codepoint: Codepoint) -> bool {
    codepoint.grapheme_break_class() == GraphemeBreakClass::RegionalIndicator
}

/// The Unicode `Variation_Selector` property: Mongolian free variation selectors, the standardized and emoji presentation selectors, and
/// the ideographic variation selectors.
fn is_variation_selector(codepoint: Codepoint) -> bool {
    matches!(codepoint.value(), 0x180B..=0x180D | 0x180F | 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(cases: &[(&str, usize)]) {
        for (text, expected) in cases {
            let units: Vec<u16> = text.encode_utf16().collect();
            assert_eq!(*expected, TextSegmentation::backspace_start(units.len(), &units), "{text:?}");
        }
    }

    #[test]
    fn backspace_start_should_remove_last_codepoint() {
        check(&[
            ("", 0),
            ("ab", 1),
            ("a\u{1F600}", 1),
            ("\u{0915}\u{093F}\u{0903}", 2),
            ("e\u{0301}", 1),
            ("a\u{1F44D}\u{1F3FD}", 3),
            ("a1\u{FE0F}\u{20E3}", 3),
            ("a\u{1F1EF}\u{1F1F5}\u{1F1FA}", 5),
            ("a\u{200D}", 1),
        ]);
    }

    #[test]
    fn backspace_start_should_remove_crlf_as_a_unit() {
        check(&[("a\r\n", 1), ("a\r", 1)]);
    }

    #[test]
    fn backspace_start_should_remove_variation_selector_with_its_base() {
        check(&[
            ("a\u{1F5C2}\u{FE0F}", 1),
            ("\u{845B}\u{E0100}", 0),
            ("a\n\u{FE0F}", 2),
            ("a\r\n\u{FE0F}", 3),
            ("a\u{0301}\u{FE0F}", 2),
        ]);
    }

    #[test]
    fn backspace_start_should_remove_flag_as_a_unit() {
        check(&[("a\u{1F1EF}\u{1F1F5}", 1), ("\u{1F1EF}\u{1F1F5}\u{1F1FA}\u{1F1F8}", 4)]);
    }

    #[test]
    fn backspace_start_should_remove_tags_of_a_tag_sequence_together() {
        check(&[("a\u{1F3F4}\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}", 3), ("a\n\u{E007F}", 2)]);
    }

    #[test]
    fn backspace_start_should_remove_emoji_joiner_with_the_emoji_after_it() {
        check(&[
            ("a\u{1F468}\u{200D}\u{1F4BB}", 3),
            ("a\u{1F441}\u{FE0F}\u{200D}\u{1F5E8}\u{FE0F}", 4),
            ("a\u{1F469}\u{1F3FD}\u{200D}\u{1F4BB}", 5),
        ]);
    }

    #[test]
    fn backspace_start_should_keep_joiner_outside_of_emoji_sequences() {
        check(&[("\u{0915}\u{094D}\u{200D}\u{0937}", 3), ("a\u{200D}\u{1F4BB}", 2), ("\u{1F468}\u{200D}b", 3)]);
    }
}
