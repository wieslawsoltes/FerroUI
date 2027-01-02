//! Tests of the text pattern over a text without a control that draws it.

use super::*;
use crate::tests::{run, window_with};
use crate::{AutomationParts, PartState};
use ferroui_base::reactive::Disposable;
use ferroui_controls::automation::peers::AutomationControlType;
use ferroui_controls::Border;
use std::cell::RefCell;

/// Text with lines of ten units and pages of thirty, in which capital letters are bold.
struct Sample {
    text: RefCell<Rc<[u16]>>,
    selection: RefCell<Range<usize>>,
}

impl Sample {
    fn new(text: &str) -> Rc<Self> {
        let text = text.encode_utf16().collect();
        Rc::new(Self { text: RefCell::new(text), selection: RefCell::new(0..0) })
    }

    fn part(&self, at: usize, length: usize) -> Option<Range<usize>> {
        let start = at / length * length;
        Some(start..(start + length).min(self.text.borrow().len()))
    }

    fn is_bold(&self, at: usize) -> bool {
        (0x41..=0x5A).contains(&self.text.borrow()[at])
    }
}

impl AutomationText for Sample {
    fn text(&self) -> Rc<[u16]> {
        self.text.borrow().clone()
    }

    fn selection(&self) -> Range<usize> {
        self.selection.borrow().clone()
    }

    fn select(&self, range: Range<usize>) -> bool {
        self.selection.replace(range);
        true
    }

    fn replace(&self, range: Range<usize>, text: &str) -> bool {
        let mut units = self.text.borrow().to_vec();
        units.splice(range, text.encode_utf16());
        self.text.replace(units.into());
        true
    }

    fn line(&self, at: usize) -> Option<Range<usize>> {
        self.part(at, 10)
    }

    fn page(&self, at: usize) -> Option<Range<usize>> {
        self.part(at, 30)
    }

    fn looks(&self, at: usize) -> TextAttributeRun {
        let (is_bold, length) = (self.is_bold(at), self.text.borrow().len());
        let start = (0..at).rfind(|at| self.is_bold(*at) != is_bold).map_or(0, |at| at + 1);
        let end = (at..length).find(|at| self.is_bold(*at) != is_bold).unwrap_or(length);
        let weight = TextAttributeValue::Integer(if is_bold { 700 } else { 400 });
        TextAttributeRun { range: start..end, attributes: vec![(TextAttribute::FontWeight, weight)] }
    }

    fn bounds(&self, range: Range<usize>) -> Vec<Rect> {
        vec![Rect::new(range.start as f64, 0.0, range.len() as f64, 10.0)]
    }

    fn place_at(&self, point: Point) -> Option<usize> {
        Some((point.x as usize).min(self.text.borrow().len()))
    }

    fn visible(&self) -> Vec<Range<usize>> {
        self.part(0, 10).into_iter().collect()
    }

    fn show(&self, _: Range<usize>) -> bool {
        true
    }

    fn parts_in(&self, range: Range<usize>) -> Vec<u64> {
        Vec::from_iter(range.contains(&4).then_some(7))
    }

    fn range_of_part(&self, part: u64) -> Option<Range<usize>> {
        (part == 7).then_some(4..5)
    }

    fn text_changed(&self, _: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        Disposable::create(|| ())
    }

    fn selection_changed(&self, _: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        Disposable::create(|| ())
    }
}

/// A control with the text and one part.
struct Parts(Rc<Sample>);

impl AutomationParts for Parts {
    fn name(&self) -> Option<String> {
        None
    }

    fn parts(&self, of: Option<u64>) -> Vec<u64> {
        Vec::from_iter(of.is_none().then_some(7))
    }

    fn state(&self, _: u64) -> Option<PartState> {
        Some(PartState {
            kind: AutomationControlType::Image,
            name: "A picture".to_owned(),
            description: None,
            value: None,
            bounds: Rect::new(4.0, 0.0, 1.0, 10.0),
            is_selected: None,
        })
    }

    fn text(&self) -> Option<Rc<dyn AutomationText>> {
        Some(self.0.clone())
    }
}

/// Runs a test with the text pattern of a control on the screen, which shows a text.
fn with(text: &'static str, test: fn(&Ref<AutomationPeer>, &Rc<dyn ITextProvider>, &Rc<Sample>)) {
    run(move || {
        let control = Border::new();
        control.set_width(300.0);
        control.set_height(20.0);
        let window = window_with(control.clone());
        let sample = Sample::new(text);
        let peer = PartsAutomationPeer::new(&control, AutomationControlType::Document, Rc::new(Parts(sample.clone())));
        let peer: Ref<AutomationPeer> = peer.upcast();
        let provider = peer.get_provider::<dyn ITextProvider>().expect("a text pattern");
        test(&peer, &provider, &sample);
        window.close();
    });
}

fn read(range: &Rc<dyn ITextRangeProvider>) -> String {
    range.get_text(None).unwrap()
}

#[test]
fn ranges_go_from_unit_to_unit() {
    with("one, two\nthree 😀 four\n", |_, text, _| {
        let at = |offset: usize| text.range_from_offsets(offset..offset).unwrap().unwrap();
        for (unit, wanted) in [
            (TextUnit::Character, "h"),
            (TextUnit::Word, "three "),
            (TextUnit::Line, "hree 😀 fo"),
            (TextUnit::Paragraph, "three 😀 four\n"),
            (TextUnit::Page, "one, two\nthree 😀 four\n"),
            (TextUnit::Document, "one, two\nthree 😀 four\n"),
        ] {
            let range = at(10);
            range.expand_to_enclosing_unit(unit).unwrap();
            assert_eq!(read(&range), wanted, "{unit:?}");
        }
        let range = at(0);
        range.expand_to_enclosing_unit(TextUnit::Word).unwrap();
        let mut words = vec![read(&range)];
        while range.move_by(TextUnit::Word, 1).unwrap() == 1 {
            words.push(read(&range));
        }
        assert_eq!(words, ["one", ", ", "two", "\n", "three ", "😀 ", "four", "\n"]);
        // Nothing is behind the last one, and the way back has as many.
        assert_eq!(range.move_by(TextUnit::Word, -100).unwrap(), -7);
        assert_eq!(read(&range), "one");
        // A letter of two units is one.
        let range = at(15);
        range.expand_to_enclosing_unit(TextUnit::Character).unwrap();
        assert_eq!(read(&range), "😀");
        assert_eq!(text.character_offset_from_utf16(18).unwrap(), Some(17));
        assert_eq!(text.utf16_offset_from_character(17).unwrap(), Some(18));
        // An end moves alone and takes the other one along.
        let range = at(0);
        let end = TextPatternRangeEndpoint::End;
        assert_eq!(range.move_endpoint_by_unit(end, TextUnit::Paragraph, 1).unwrap(), 1);
        assert_eq!(read(&range), "one, two\n");
        let start = TextPatternRangeEndpoint::Start;
        assert_eq!(range.move_endpoint_by_unit(start, TextUnit::Paragraph, 5).unwrap(), 2);
        assert_eq!(read(&range), "");
        assert_eq!(range.compare_endpoints(start, &*text.document_range().unwrap(), end).unwrap(), 0);
        assert_eq!(text.logical_line_range(1).unwrap(), Some(9..23));
        assert_eq!(text.logical_line_index(10).unwrap(), Some(1));
    });
}

#[test]
fn text_and_looks_are_found() {
    with("An ANT and an ant.\n", |_, text, _| {
        let all = text.document_range().unwrap();
        let found = |wanted: &str, backwards: bool, ignore_case: bool| {
            let range = all.find_text(wanted, backwards, ignore_case).unwrap()?;
            range.text_offsets().unwrap()
        };
        assert_eq!(found("ant", false, false), Some(14..17));
        assert_eq!(found("ant", false, true), Some(3..6));
        assert_eq!(found("ANT", true, true), Some(14..17));
        assert_eq!(found("bee", false, true), None);
        let (weight, bold) = (TextAttribute::FontWeight, TextAttributeValue::Integer(700));
        let first = all.find_attribute(weight, &bold, false).unwrap().unwrap();
        let last = all.find_attribute(weight, &bold, true).unwrap().unwrap();
        assert_eq!((read(&first), read(&last)), ("A".to_owned(), "ANT".to_owned()));
        assert_eq!(last.get_attribute_value(weight).unwrap(), bold);
        assert_eq!(all.get_attribute_value(weight).unwrap(), TextAttributeValue::Mixed);
        let runs = text.text_style_runs(0..8).unwrap().unwrap();
        assert_eq!(runs.iter().map(|run| run.range.clone()).collect::<Vec<_>>(), [0..1, 1..3, 3..6, 6..8]);
    });
}

#[test]
fn text_is_selected_and_replaced() {
    with("some text\n", |_, text, sample| {
        let word = text.document_range().unwrap().find_text("text", false, false).unwrap().unwrap();
        word.select().unwrap();
        assert_eq!(*sample.selection.borrow(), 5..9);
        assert_eq!(read(&text.get_selection().unwrap()[0]), "text");
        let bounds = word.get_bounding_rectangles().unwrap();
        assert_eq!((bounds.len(), bounds[0].width), (1, 4.0));
        let place = text.range_from_point(bounds[0].center()).unwrap();
        assert_eq!(place.text_offsets().unwrap(), Some(7..7));
        assert!(text.replace_text(5..9, "more").unwrap());
        // The range is at the same place, with the text that is there now.
        assert_eq!(read(&word), "more");
        assert!(text.replace_text(4..9, "").unwrap());
        assert_eq!(read(&word), "");
        assert!(text.range_from_offsets(3..30).is_err());
    });
}

#[test]
fn parts_have_their_place_in_the_text() {
    with("see \u{FFFC} here\n", |peer, text, _| {
        let all = text.document_range().unwrap();
        let children = all.get_children().unwrap();
        assert_eq!(children.len(), 1);
        assert_eq!(children[0].get_name(), "A picture");
        assert!(children[0] == peer.get_children()[0]);
        let range = text.range_from_child(&children[0]).unwrap();
        assert_eq!(range.text_offsets().unwrap(), Some(4..5));
        assert!(range.get_enclosing_element().unwrap() == children[0]);
        assert!(all.get_enclosing_element().unwrap() == *peer);
    });
}
