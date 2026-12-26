use std::cell::Cell;
use std::rc::Rc;

use crate::media::text_formatting::unicode::GraphemeEnumerator;
use crate::media::text_formatting::{ITextSource, SourceText, TextCharacters, TextRun, TextRunProperties};
use crate::utilities::{ReadOnlyMemory, ValueSpan};

/// The text source of a formatted text: one string with default properties
/// and optional property overrides for ranges of it.
#[derive(Clone)]
pub struct FormattedTextSource {
    text: ReadOnlyMemory<u16>,
    default_properties: Rc<dyn TextRunProperties>,
    text_modifier: Option<Rc<[ValueSpan<Rc<dyn TextRunProperties>>]>>,
    last_run: LastStyleRun,
}

/// The last style run a text source was asked for: its position and the first override that ends
/// after it. The overrides before that one end before every later position too, in whatever order
/// they are given, so a formatter that asks for the runs from the start of a text to its end goes
/// over the overrides once.
#[doc(hidden)]
#[derive(Clone, Default)]
pub struct LastStyleRun(Cell<(i32, usize)>);

impl LastStyleRun {
    /// [`FormattedTextSource::create_text_style_run`] of the source that keeps this.
    pub fn next(
        &self,
        text: &[u16],
        first_text_source_index: i32,
        default_properties: &Rc<dyn TextRunProperties>,
        text_modifier: Option<&[ValueSpan<Rc<dyn TextRunProperties>>]>,
    ) -> ValueSpan<Rc<dyn TextRunProperties>> {
        let (last_index, passed) = self.0.get();
        let passed = if first_text_source_index >= last_index { passed } else { 0 };
        let (run, passed) = FormattedTextSource::style_run(
            text,
            first_text_source_index,
            default_properties,
            text_modifier,
            passed,
        );
        self.0.set((first_text_source_index, passed));
        run
    }
}

impl FormattedTextSource {
    pub fn new(
        text: ReadOnlyMemory<u16>,
        default_properties: Rc<dyn TextRunProperties>,
        text_modifier: Option<Rc<[ValueSpan<Rc<dyn TextRunProperties>>]>>,
    ) -> Self {
        Self { text, default_properties, text_modifier, last_run: LastStyleRun::default() }
    }

    /// Creates a span of text run properties that has modifier applied.
    ///
    /// * `text` — the text to create the properties for.
    /// * `first_text_source_index` — the first text source index.
    /// * `default_properties` — the default text properties.
    /// * `text_modifier` — the text properties modifier.
    ///
    /// Returns the created text style run.
    pub fn create_text_style_run(
        text: &[u16],
        first_text_source_index: i32,
        default_properties: &Rc<dyn TextRunProperties>,
        text_modifier: Option<&[ValueSpan<Rc<dyn TextRunProperties>>]>,
    ) -> ValueSpan<Rc<dyn TextRunProperties>> {
        Self::style_run(text, first_text_source_index, default_properties, text_modifier, 0).0
    }

    /// The runs of a whole text with modifiers that are the numbers of properties; the default properties are 0.
    #[cfg(feature = "language-binding")]
    #[doc(hidden)]
    pub fn create_style_runs(text: &[u16], text_modifier: &[ValueSpan<i32>]) -> Vec<ValueSpan<i32>> {
        let mut runs = Vec::new();
        let mut first = 0usize;
        let mut passed = 0usize;
        while first < text.len() {
            let run;
            (run, passed) = Self::style_run(&text[first..], first as i32, &0, Some(text_modifier), passed);
            first += run.length().max(1) as usize;
            runs.push(run);
        }
        runs
    }

    /// The style run of `text`, which starts at `first_text_source_index`, and how many of the
    /// first overrides end at or before that index; the first `passed` ones are known to.
    fn style_run<P: Clone + PartialEq>(
        text: &[u16],
        first_text_source_index: i32,
        default_properties: &P,
        text_modifier: Option<&[ValueSpan<P>]>,
        passed: usize,
    ) -> (ValueSpan<P>, usize) {
        let text_length = text.len() as i32;

        let text_modifier = match text_modifier {
            Some(text_modifier) if !text_modifier.is_empty() => text_modifier,
            _ => return (ValueSpan::new(first_text_source_index, text_length, default_properties.clone()), 0),
        };

        let mut current_properties = default_properties;

        let mut i = passed;

        let mut length = 0i32;

        while i < text_modifier.len() {
            let properties_override = &text_modifier[i];

            let text_range = TextRange::new(properties_override.start(), properties_override.length());

            if text_range.start + text_range.length <= first_text_source_index {
                i += 1;
                continue;
            }

            if text_range.start > first_text_source_index + text_length {
                length = text_length;
                break;
            }

            if text_range.start > first_text_source_index && properties_override.value() != current_properties {
                length = (text_range.start - first_text_source_index).abs().min(text_length);

                break;
            }

            length = 0.max(text_range.start + text_range.length - first_text_source_index);
            current_properties = properties_override.value();
            break;
        }

        if length < text_length && i == text_modifier.len() && current_properties == default_properties {
            length = text_length;
        }

        if length == 0 && current_properties != default_properties {
            current_properties = default_properties;
            length = text_length;
        }

        length = Self::coerce_length(text, length);

        (ValueSpan::new(first_text_source_index, length, current_properties.clone()), i)
    }

    /// The first grapheme cluster boundary at or after `length`, and after the first cluster; or
    /// the end of the text.
    fn coerce_length(text: &[u16], length: i32) -> i32 {
        if length > 0 && length as usize >= text.len() {
            return text.len() as i32;
        }

        // The clusters are found from a boundary close before `length`, not from the start of the
        // text: a run can reach over many paragraphs, and there is a run for each of them.
        let boundary = Self::boundary_before(text, length.max(1) as usize - 1);

        let mut final_length = boundary as i32;

        let mut grapheme_enumerator = GraphemeEnumerator::new(&text[boundary..]);

        while let Some(grapheme) = grapheme_enumerator.move_next() {
            final_length += grapheme.length() as i32;

            if final_length >= length {
                return final_length;
            }
        }

        length.min(text.len() as i32)
    }

    /// The last position at or before `at` that is a grapheme cluster boundary by the two units
    /// around it alone, or the start of the text. The clusters from such a position on are those
    /// of the whole text: no rule of UAX #29 looks back across a boundary.
    fn boundary_before(text: &[u16], at: usize) -> usize {
        /// Letters, digits and signs of the class `Other` that no rule holds together.
        fn stands_alone(unit: u16) -> bool {
            matches!(
                unit,
                0x20..=0x7E | 0xC0..=0x17F | 0x410..=0x44F | 0x3041..=0x3096 | 0x30A1..=0x30FA | 0x4E00..=0x9FFF
            )
        }

        const LINE_FEED: u16 = 0x0A;
        (1..=at)
            .rev()
            .find(|&at| text[at - 1] == LINE_FEED || (stands_alone(text[at - 1]) && stands_alone(text[at])))
            .unwrap_or(0)
    }
}

impl ITextSource for FormattedTextSource {
    fn get_text_run(&self, text_source_index: i32) -> Option<Rc<dyn TextRun>> {
        if text_source_index < 0 || text_source_index as usize > self.text.len() {
            return None;
        }

        let run_text = &self.text.span()[text_source_index as usize..];

        if run_text.is_empty() {
            return None;
        }

        let text_style_run = self.last_run.next(
            run_text,
            text_source_index,
            &self.default_properties,
            self.text_modifier.as_deref(),
        );

        Some(Rc::new(TextCharacters::new(
            self.text.slice(text_source_index as usize, text_style_run.length() as usize),
            text_style_run.value().clone(),
        )))
    }

    fn source_text(&self) -> Option<SourceText> {
        Some(SourceText {
            text: self.text.clone(),
            default_properties: self.default_properties.clone(),
            overrides: self.text_modifier.clone(),
            ends_paragraph: false,
        })
    }
}

/// References a portion of a text buffer.
///
/// Upstream's `End`, `Take` and `Skip` members of this private type are
/// unused and not ported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TextRange {
    start: i32,
    length: i32,
}

impl TextRange {
    const fn new(start: i32, length: i32) -> Self {
        Self { start, length }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::text_formatting::testing::{utf16, TextTestScope};
    use crate::media::text_formatting::GenericTextRunProperties;
    use crate::media::{BaselineAlignment, Brushes, IBrush, Typeface};

    fn highlighted(typeface: &Typeface) -> Rc<dyn TextRunProperties> {
        let background: Rc<dyn IBrush> = Brushes::aqua();

        Rc::new(GenericTextRunProperties::with_all(
            typeface.clone(),
            12.0,
            None,
            None,
            Some(background),
            BaselineAlignment::Baseline,
            None,
            None,
        ))
    }

    #[test]
    fn get_text_run_with_two_text_style_overrides_should_generate_correct_first_run() {
        let _scope = TextTestScope::new();

        // Prepare a sample text: The two "He" at the beginning of each line should be displayed
        // with other text run properties
        let text = "Hello World\r\nHello";

        let typeface = Typeface::default_typeface();

        let default_text_run_properties: Rc<dyn TextRunProperties> =
            Rc::new(GenericTextRunProperties::new(typeface.clone()));

        let text_style_overrides: Rc<[ValueSpan<Rc<dyn TextRunProperties>>]> =
            Rc::from(vec![ValueSpan::new(0, 2, highlighted(&typeface)), ValueSpan::new(13, 2, highlighted(&typeface))]);

        let text_source = FormattedTextSource::new(utf16(text), default_text_run_properties, Some(text_style_overrides));

        let text_run = text_source.get_text_run(0).unwrap();

        assert_eq!(text_run.length(), 2);
        assert_eq!(text_run.text().to_string_lossy(), "He");

        // Additions: the runs after the first override.
        let text_run = text_source.get_text_run(2).unwrap();

        assert_eq!(text_run.text().to_string_lossy(), "llo World\r\n");

        let text_run = text_source.get_text_run(13).unwrap();

        assert_eq!(text_run.text().to_string_lossy(), "He");

        let text_run = text_source.get_text_run(15).unwrap();

        assert_eq!(text_run.text().to_string_lossy(), "llo");

        assert!(text_source.get_text_run(18).is_none());
        assert!(text_source.get_text_run(19).is_none());
        assert!(text_source.get_text_run(-1).is_none());
    }

    /// The length of a run is the one an enumeration of the clusters from the start of the text
    /// gives, at every length of texts of all kinds of clusters.
    #[test]
    fn a_run_ends_at_the_boundary_the_clusters_from_the_start_give() {
        let texts = [
            "",
            "plain text\r\nof two\nlines\r\rand more\n",
            "e\u{301}a\u{300}\u{301} x\u{200d}y",
            "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} and \u{1f1f5}\u{1f1f1}\u{1f1e9}\u{1f1ea}\u{1f1eb} flags",
            "\u{1100}\u{1161}\u{11a8}\u{ac00}\u{ac01} \u{4f60}\u{597d}\u{3099} \u{30ab}\u{3099}",
            "\u{915}\u{94d}\u{937} \u{e33} \u{600}1 \u{a9}\u{fe0f}",
        ];
        for text in texts {
            let text: Vec<u16> = text.encode_utf16().collect();
            for length in -1..=text.len() as i32 + 2 {
                let mut expected = None;
                let mut end = 0;
                let mut clusters = GraphemeEnumerator::new(&text);
                while let Some(cluster) = clusters.move_next() {
                    end += cluster.length() as i32;
                    if end >= length {
                        expected = Some(end);
                        break;
                    }
                }
                let expected = expected.unwrap_or(length.min(text.len() as i32));
                assert_eq!(FormattedTextSource::coerce_length(&text, length), expected, "{length} of {text:x?}");
            }
        }
    }

    /// The clusters of a run are found from a boundary beside its end: what is before it in the
    /// text is not read.
    #[test]
    fn the_end_of_a_run_is_found_beside_it() {
        let text: Vec<u16> = "words of a line\n".repeat(100).encode_utf16().collect();
        for at in [1, 15, 16, 17, 800, 1_599] {
            assert!(at - FormattedTextSource::boundary_before(&text, at) <= 2, "{at}");
        }
        // A mark belongs to its base, and the base stands beside a letter.
        let text: Vec<u16> = "ae\u{301}\u{301}".encode_utf16().collect();
        assert_eq!(FormattedTextSource::boundary_before(&text, 3), 1);
    }

    /// The runs asked for in the order of the text, in any other order and each from a source of
    /// its own are the same, for overrides that are not in order and overlap; and in the order
    /// of the text the overrides that ended are not looked at again.
    #[test]
    fn the_runs_do_not_depend_on_the_order_they_are_asked_in() {
        let _scope = TextTestScope::new();
        let typeface = Typeface::default_typeface();
        let defaults: Rc<dyn TextRunProperties> = Rc::new(GenericTextRunProperties::new(typeface.clone()));
        let highlight = highlighted(&typeface);
        let spans: Rc<[ValueSpan<Rc<dyn TextRunProperties>>]> = Rc::from(vec![
            ValueSpan::new(20, 4, highlight.clone()),
            ValueSpan::new(2, 5, highlight.clone()),
            ValueSpan::new(4, 9, defaults.clone()),
            ValueSpan::new(30, 100, highlight.clone()),
        ]);
        let text = utf16("a text of some words\nand another line of it");
        let source = || FormattedTextSource::new(text.clone(), defaults.clone(), Some(spans.clone()));
        let run = |source: &FormattedTextSource, at: i32| {
            source.get_text_run(at).map(|run| (run.length(), **run.properties().unwrap() == *highlight))
        };
        let length = text.len() as i32;
        let expected: Vec<_> = (0..=length).map(|at| run(&source(), at)).collect();
        let forward = source();
        assert_eq!((0..=length).map(|at| run(&forward, at)).collect::<Vec<_>>(), expected);
        assert_eq!(forward.last_run.0.get(), (length - 1, 3));
        let backward = source();
        let mut found: Vec<_> = (0..=length).rev().map(|at| run(&backward, at)).collect();
        found.reverse();
        assert_eq!(found, expected);
    }
}
