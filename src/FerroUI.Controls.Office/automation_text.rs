//! The text of controls that draw it, as screen readers read it: by letters, words, lines and
//! pages, with the looks of each part, and with the objects that are in it.

use crate::automation::{PartAutomationPeer, PartsAutomationPeer};
use ferroui_base::media::text_formatting::unicode::{GraphemeEnumerator, WordBreakEnumerator};
use ferroui_base::reactive::IDisposable;
use ferroui_base::{Point, Rect, Ref, WeakRef};
use ferroui_controls::automation::peers::{AutomationPeer, ControlAutomationPeer};
use ferroui_controls::automation::provider::{
    text_span_ops, ITextProvider, ITextProvider2, ITextRangeProvider, ProviderError, SupportedTextSelection,
    TextAttribute, TextAttributeRun, TextAttributeSet, TextAttributeValue, TextCaretRange, TextPatternRangeEndpoint,
    TextProviderError, TextScrollPlacement, TextSpanOps, TextUnit, ViewGeometry,
};
use ferroui_controls::automation::ElementNotEnabledError;
use ferroui_controls::Control;
use std::any::Any;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

const LINE_FEED: u16 = 0x0A;

/// The text of a control, in UTF-16 units. Each paragraph ends with a line feed, also the last one,
/// so that there is always something behind the caret.
pub trait AutomationText {
    /// All of the text. It is asked for often, so it should be kept.
    fn text(&self) -> Rc<[u16]>;

    /// The text that is selected, or the place of the caret.
    fn selection(&self) -> Range<usize>;

    /// The caret, which is at one of the ends of the selection.
    fn caret(&self) -> usize {
        self.selection().end
    }

    /// Selects text. The result is whether it could be.
    fn select(&self, range: Range<usize>) -> bool;

    /// Puts other text at the place of some. The result is whether it could be.
    fn replace(&self, _range: Range<usize>, _text: &str) -> bool {
        false
    }

    /// The line a place is in, or nothing when it is not laid out.
    fn line(&self, at: usize) -> Option<Range<usize>>;

    /// The page a place is on.
    fn page(&self, _at: usize) -> Option<Range<usize>> {
        None
    }

    /// The looks at a place, and the text around it that has the same.
    fn looks(&self, at: usize) -> TextAttributeRun;

    /// The places of text in the control. Text far from what is shown can have none.
    fn bounds(&self, range: Range<usize>) -> Vec<Rect>;

    /// The place in the text that is nearest to a point of the control.
    fn place_at(&self, point: Point) -> Option<usize>;

    /// The text on the screen.
    fn visible(&self) -> Vec<Range<usize>>;

    /// Scrolls to text. The result is whether it is there to be seen.
    fn show(&self, range: Range<usize>) -> bool;

    /// The parts of the control that are objects in a range of the text. They are not in others.
    fn parts_in(&self, _range: Range<usize>) -> Vec<u64> {
        Vec::new()
    }

    /// The place of a part in the text.
    fn range_of_part(&self, _part: u64) -> Option<Range<usize>> {
        None
    }

    fn text_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable>;

    fn selection_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable>;
}

/// The units of text around a place.
struct Units<'t> {
    source: &'t dyn AutomationText,
    text: Rc<[u16]>,
    unit: TextUnit,
}

impl Units<'_> {
    fn paragraph(&self, at: usize) -> Range<usize> {
        let (before, after) = self.text.split_at(at.min(self.text.len()));
        let start = before.iter().rposition(|unit| *unit == LINE_FEED).map_or(0, |index| index + 1);
        let end = after.iter().position(|unit| *unit == LINE_FEED);
        start..end.map_or(self.text.len(), |index| before.len() + index + 1)
    }

    /// The units that are together with the one at a place: the words of a paragraph, or only one
    /// line. They are never empty, and there is nothing between them.
    fn around(&self, at: usize) -> Vec<Range<usize>> {
        let length = self.text.len();
        let at = at.min(length.saturating_sub(1));
        let fits = |range: &Range<usize>| range.contains(&at) && range.end <= length;
        let whole = |range: Option<Range<usize>>| range.filter(fits).unwrap_or_else(|| self.paragraph(at));
        match self.unit {
            TextUnit::Character | TextUnit::Word => {
                let paragraph = self.paragraph(at);
                let text = &self.text[paragraph.clone()];
                let place = |start: usize, size: usize| paragraph.start + start..paragraph.start + start + size;
                if self.unit == TextUnit::Character {
                    let letters = GraphemeEnumerator::new(text);
                    letters.map(|segment| place(segment.offset(), segment.length())).collect()
                } else {
                    let words = WordBreakEnumerator::new(text);
                    with_spaces(words.map(|segment| place(segment.offset(), segment.length())), &self.text)
                }
            }
            TextUnit::Line => vec![whole(self.source.line(at))],
            TextUnit::Paragraph => vec![self.paragraph(at)],
            TextUnit::Format => vec![whole(Some(self.source.looks(at).range))],
            TextUnit::Page => vec![self.source.page(at).filter(fits).unwrap_or(0..length)],
            TextUnit::Document => std::iter::once(0..length).collect(),
        }
    }

    fn enclosing(&self, at: usize) -> Range<usize> {
        let units = self.around(at);
        units.iter().rfind(|unit| unit.start <= at).cloned().unwrap_or(0..self.text.len())
    }

    /// Goes over borders of units, and tells where it ends and how many they were.
    fn step(&self, from: usize, count: i32) -> (usize, i32) {
        let (mut at, mut left) = (from, count.unsigned_abs() as usize);
        while left > 0 {
            let (next, taken) = if count > 0 {
                if at >= self.text.len() {
                    break;
                }
                let units = self.around(at);
                let ahead = &units[units.partition_point(|unit| unit.end <= at)..];
                let taken = left.min(ahead.len());
                (ahead[..taken].last().map(|unit| unit.end), taken)
            } else {
                if at == 0 {
                    break;
                }
                let units = self.around(at - 1);
                let behind = &units[..units.partition_point(|unit| unit.start < at)];
                let taken = left.min(behind.len());
                (behind[behind.len() - taken..].first().map(|unit| unit.start), taken)
            };
            let Some(next) = next else { break };
            at = next;
            left -= taken;
        }
        let moved = (count.unsigned_abs() as usize - left) as i32;
        (at, if count < 0 { -moved } else { moved })
    }

    /// The unit that is some units away from the one at the start of a range.
    fn moved(&self, range: Range<usize>, count: i32) -> (Range<usize>, i32) {
        if range.is_empty() {
            let (at, moved) = self.step(range.start, count);
            return (at..at, moved);
        }
        let (mut at, mut moved) = self.step(self.enclosing(range.start).start, count);
        if at >= self.text.len() && moved > 0 {
            // The end of the text is a border, but no unit begins there.
            (at, _) = self.step(at, -1);
            moved -= 1;
        }
        if moved == 0 {
            return (range, 0);
        }
        (self.enclosing(at), moved)
    }
}

/// Takes the spaces behind a word to it, as the keys do that go from word to word.
fn with_spaces(words: impl Iterator<Item = Range<usize>>, text: &[u16]) -> Vec<Range<usize>> {
    let is_space = |unit: &u16| matches!(unit, 0x20 | 0x09 | 0xA0);
    let mut units: Vec<Range<usize>> = Vec::new();
    for word in words {
        match units.last_mut() {
            Some(last) if text[word.clone()].iter().all(is_space) => last.end = word.end,
            _ => units.push(word),
        }
    }
    units
}

/// Finds text, and when case does not matter also text with other letters.
fn find(text: &[u16], wanted: &str, ignore_case: bool, backwards: bool) -> Option<Range<usize>> {
    let fold = |unit: u16| {
        let letter = char::from_u32(u32::from(unit)).filter(|_| ignore_case);
        let mut lower = letter.into_iter().flat_map(char::to_lowercase);
        match (lower.next(), lower.next()) {
            (Some(letter), None) => u16::try_from(u32::from(letter)).unwrap_or(unit),
            _ => unit,
        }
    };
    let wanted: Vec<u16> = wanted.encode_utf16().map(fold).collect();
    let is_here = |start: &usize| {
        let units = &text[*start..*start + wanted.len()];
        units.iter().zip(&wanted).all(|(unit, wanted)| fold(*unit) == *wanted)
    };
    let mut starts = 0..(text.len() + 1).saturating_sub(wanted.len());
    let start = if backwards { starts.rfind(is_here) } else { starts.find(is_here) }?;
    Some(start..start + wanted.len())
}

/// The number of letters: two units of a pair are one.
fn count_letters(units: &[u16]) -> usize {
    units.iter().filter(|unit| is_letter(unit)).count()
}

fn is_letter(unit: &u16) -> bool {
    !matches!(unit, 0xDC00..=0xDFFF)
}

/// What ranges know of the control.
#[derive(Clone)]
struct Context {
    source: Rc<dyn AutomationText>,
    peer: WeakRef<PartsAutomationPeer>,
}

impl Context {
    fn peer(&self) -> Result<Ref<PartsAutomationPeer>, ProviderError> {
        self.peer.upgrade().ok_or_else(|| TextProviderError::ElementNotAvailable.into())
    }

    fn control(&self) -> Result<Ref<Control>, ProviderError> {
        let control = ControlAutomationPeer::try_owner(&*self.peer()?);
        control.ok_or_else(|| TextProviderError::ElementNotAvailable.into())
    }

    /// The text, while the control is there.
    fn text(&self) -> Result<Rc<[u16]>, ProviderError> {
        self.control()?;
        Ok(self.source.text())
    }

    fn range(&self, range: Range<usize>) -> Rc<dyn ITextRangeProvider> {
        Rc::new(PartTextRange {
            context: self.clone(),
            start: Cell::new(range.start),
            end: Cell::new(range.end.max(range.start)),
        })
    }

    fn geometry(&self) -> Result<ViewGeometry, ProviderError> {
        let control = self.control()?;
        let root = control.visual_root();
        let geometry = root.and_then(|root| ViewGeometry::in_root(&control, &root));
        geometry.ok_or_else(|| TextProviderError::GeometryUnavailable.into())
    }

    /// The looks in a range, one after the other.
    fn looks(&self, range: Range<usize>) -> impl Iterator<Item = TextAttributeRun> + '_ {
        let mut at = range.start;
        std::iter::from_fn(move || {
            if at >= range.end {
                return None;
            }
            let run = self.source.looks(at);
            let here = at..run.range.end.clamp(at + 1, range.end);
            at = here.end;
            Some(TextAttributeRun { range: here, ..run })
        })
    }

    fn enabled(&self) -> Result<(), ProviderError> {
        match self.control()?.is_effectively_enabled() {
            true => Ok(()),
            false => Err(Box::new(ElementNotEnabledError::new())),
        }
    }
}

/// The text pattern of a control that draws its text.
pub(crate) struct PartsText(Context);

impl PartsText {
    pub(crate) fn new(peer: &Ref<PartsAutomationPeer>, source: Rc<dyn AutomationText>) -> Rc<Self> {
        Rc::new(Self(Context { source, peer: peer.downgrade() }))
    }

    fn checked(&self, offsets: Range<usize>) -> Result<Range<usize>, ProviderError> {
        if offsets.start > offsets.end || offsets.end > self.0.text()?.len() {
            return Err(TextProviderError::InvalidArgument.into());
        }
        Ok(offsets)
    }
}

impl ITextProvider for PartsText {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.peer.upgrade().expect("the peer that gave the pattern").upcast()
    }

    fn text_span_ops(&self) -> Option<&'static dyn TextSpanOps> {
        Some(text_span_ops())
    }

    fn is_multiline(&self) -> bool {
        true
    }

    fn document_range(&self) -> Result<Rc<dyn ITextRangeProvider>, ProviderError> {
        Ok(self.0.range(0..self.0.text()?.len()))
    }

    fn get_selection(&self) -> Result<Vec<Rc<dyn ITextRangeProvider>>, ProviderError> {
        self.0.control()?;
        Ok(vec![self.0.range(self.0.source.selection())])
    }

    fn get_visible_ranges(&self) -> Result<Vec<Rc<dyn ITextRangeProvider>>, ProviderError> {
        self.0.control()?;
        let mut visible = self.0.source.visible();
        // There has to be one, also when nothing is seen.
        if visible.is_empty() {
            visible.push(0..0);
        }
        Ok(visible.into_iter().map(|range| self.0.range(range)).collect())
    }

    fn range_from_child(&self, child: &Ref<AutomationPeer>) -> Result<Rc<dyn ITextRangeProvider>, ProviderError> {
        self.0.control()?;
        let part = child.clone().cast::<PartAutomationPeer>().map(|child| child.part());
        let range = part.and_then(|part| self.0.source.range_of_part(part));
        Ok(self.0.range(range.ok_or(TextProviderError::InvalidArgument)?))
    }

    fn range_from_point(&self, point: Point) -> Result<Rc<dyn ITextRangeProvider>, ProviderError> {
        if !point.x.is_finite() || !point.y.is_finite() {
            return Err(TextProviderError::InvalidArgument.into());
        }
        let control = self.0.control()?;
        let transform = control.visual_root().and_then(|root| root.transform_to_visual(&control));
        let place = transform.and_then(|transform| self.0.source.place_at(point.transform(transform)));
        let place = place.ok_or(TextProviderError::GeometryUnavailable)?;
        Ok(self.0.range(place..place))
    }

    fn range_from_offsets(&self, offsets: Range<usize>) -> Result<Option<Rc<dyn ITextRangeProvider>>, ProviderError> {
        Ok(Some(self.0.range(self.checked(offsets)?)))
    }

    fn logical_line_index(&self, offset: usize) -> Result<Option<usize>, ProviderError> {
        let text = self.0.text()?;
        let before = text.get(..offset).ok_or(TextProviderError::InvalidArgument)?;
        Ok(Some(before.iter().filter(|unit| **unit == LINE_FEED).count()))
    }

    fn logical_line_range(&self, index: usize) -> Result<Option<Range<usize>>, ProviderError> {
        let text = self.0.text()?;
        let mut start = 0;
        let mut lines = text.split_inclusive(|unit| *unit == LINE_FEED).map(|line| {
            let range = start..start + line.len();
            start = range.end;
            range
        });
        Ok(Some(lines.nth(index).ok_or(TextProviderError::InvalidArgument)?))
    }

    fn utf16_offset_from_character(&self, offset: usize) -> Result<Option<usize>, ProviderError> {
        let text = self.0.text()?;
        let mut letters = text.iter().enumerate().filter(|(_, unit)| is_letter(unit));
        Ok(Some(letters.nth(offset).map_or(text.len(), |(index, _)| index)))
    }

    fn character_offset_from_utf16(&self, offset: usize) -> Result<Option<usize>, ProviderError> {
        let text = self.0.text()?;
        Ok(Some(count_letters(&text[..offset.min(text.len())])))
    }

    fn text_character_count(&self) -> Result<Option<usize>, ProviderError> {
        Ok(Some(count_letters(&self.0.text()?)))
    }

    fn replace_text(&self, offsets: Range<usize>, text: &str) -> Result<bool, ProviderError> {
        self.0.enabled()?;
        Ok(self.0.source.replace(self.checked(offsets)?, text))
    }

    fn default_text_attributes(&self) -> Result<TextAttributeSet, ProviderError> {
        self.0.control()?;
        Ok(Vec::new())
    }

    fn text_attribute_run(&self, offset: usize) -> Result<Option<TextAttributeRun>, ProviderError> {
        Ok((offset < self.0.text()?.len()).then(|| self.0.source.looks(offset)))
    }

    fn text_style_runs(&self, span: Range<usize>) -> Result<Option<Vec<TextAttributeRun>>, ProviderError> {
        let length = self.0.text()?.len();
        Ok(Some(self.0.looks(span.start..span.end.min(length)).collect()))
    }

    fn supported_text_selection(&self) -> Result<SupportedTextSelection, ProviderError> {
        self.0.control()?;
        Ok(SupportedTextSelection::Single)
    }

    fn text_changed(&self, handler: Rc<dyn Fn()>) -> Result<Rc<dyn IDisposable>, ProviderError> {
        self.0.control()?;
        Ok(self.0.source.text_changed(handler))
    }

    fn text_selection_changed(&self, handler: Rc<dyn Fn()>) -> Result<Rc<dyn IDisposable>, ProviderError> {
        self.0.control()?;
        Ok(self.0.source.selection_changed(handler))
    }
}

impl ITextProvider2 for PartsText {
    fn range_from_annotation(&self, _: &Ref<AutomationPeer>) -> Result<Rc<dyn ITextRangeProvider>, ProviderError> {
        self.0.control()?;
        Err(TextProviderError::InvalidArgument.into())
    }

    fn get_caret_range(&self) -> Result<TextCaretRange, ProviderError> {
        let control = self.0.control()?;
        let caret = self.0.source.caret();
        Ok(TextCaretRange {
            is_active: control.is_focused() && control.is_effectively_enabled(),
            range: Some(self.0.range(caret..caret)),
        })
    }
}

/// A range of the text. Its ends stay where they are when the text changes.
struct PartTextRange {
    context: Context,
    start: Cell<usize>,
    end: Cell<usize>,
}

impl PartTextRange {
    fn range(&self) -> Result<Range<usize>, ProviderError> {
        let end = self.end.get().min(self.context.text()?.len());
        Ok(self.start.get().min(end)..end)
    }

    fn set(&self, range: Range<usize>) {
        self.start.set(range.start);
        self.end.set(range.end.max(range.start));
    }

    fn units(&self, unit: TextUnit) -> Result<Units<'_>, ProviderError> {
        Ok(Units { source: &*self.context.source, text: self.context.text()?, unit })
    }

    /// Another range of the same text.
    fn same<'r>(&self, other: &'r dyn ITextRangeProvider) -> Result<&'r Self, ProviderError> {
        let other = other.as_any().downcast_ref::<Self>().ok_or(TextProviderError::IncompatibleRange)?;
        if self.context.peer()? != other.context.peer()? {
            return Err(TextProviderError::IncompatibleRange.into());
        }
        Ok(other)
    }

    fn endpoint(&self, endpoint: TextPatternRangeEndpoint) -> Result<usize, ProviderError> {
        let range = self.range()?;
        Ok(match endpoint {
            TextPatternRangeEndpoint::Start => range.start,
            TextPatternRangeEndpoint::End => range.end,
        })
    }

    fn set_endpoint(&self, endpoint: TextPatternRangeEndpoint, at: usize) -> Result<(), ProviderError> {
        let range = self.range()?;
        self.set(match endpoint {
            TextPatternRangeEndpoint::Start => at..range.end.max(at),
            TextPatternRangeEndpoint::End => range.start.min(at)..at,
        });
        Ok(())
    }

    fn select_range(&self, range: Range<usize>) -> Result<(), ProviderError> {
        self.context.enabled()?;
        match self.context.source.select(range) {
            true => Ok(()),
            false => Err(TextProviderError::SelectionNotSupported.into()),
        }
    }
}

fn value_of(run: &TextAttributeRun, wanted: TextAttribute) -> TextAttributeValue {
    let known = run.attributes.iter().find(|(attribute, _)| *attribute == wanted);
    known.map_or(TextAttributeValue::NotSupported, |(_, value)| value.clone())
}

impl ITextRangeProvider for PartTextRange {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn peer(&self) -> Result<Ref<AutomationPeer>, ProviderError> {
        self.context.control()?;
        Ok(self.context.peer()?.upcast())
    }

    fn clone_range(&self) -> Result<Rc<dyn ITextRangeProvider>, ProviderError> {
        Ok(self.context.range(self.range()?))
    }

    fn compare(&self, range: &dyn ITextRangeProvider) -> Result<bool, ProviderError> {
        Ok(self.range()? == self.same(range)?.range()?)
    }

    fn compare_endpoints(
        &self,
        endpoint: TextPatternRangeEndpoint,
        range: &dyn ITextRangeProvider,
        target_endpoint: TextPatternRangeEndpoint,
    ) -> Result<i32, ProviderError> {
        let (left, right) = (self.endpoint(endpoint)?, self.same(range)?.endpoint(target_endpoint)?);
        let distance = i32::try_from(left.abs_diff(right)).unwrap_or(i32::MAX);
        Ok(if left < right { -distance } else { distance })
    }

    fn expand_to_enclosing_unit(&self, unit: TextUnit) -> Result<(), ProviderError> {
        self.set(self.units(unit)?.enclosing(self.range()?.start));
        Ok(())
    }

    fn find_attribute(
        &self,
        attribute: TextAttribute,
        value: &TextAttributeValue,
        backwards: bool,
    ) -> Result<Option<Rc<dyn ITextRangeProvider>>, ProviderError> {
        if matches!(value, TextAttributeValue::Mixed | TextAttributeValue::NotSupported) {
            return Err(TextProviderError::InvalidArgument.into());
        }
        let mut found: Option<Range<usize>> = None;
        for run in self.context.looks(self.range()?) {
            let is_wanted = value_of(&run, attribute) == *value;
            match &mut found {
                Some(found) if is_wanted && found.end == run.range.start => found.end = run.range.end,
                Some(_) if !backwards => break,
                _ if is_wanted => found = Some(run.range),
                _ => {}
            }
        }
        Ok(found.map(|range| self.context.range(range)))
    }

    fn find_text(
        &self,
        text: &str,
        backwards: bool,
        ignore_case: bool,
    ) -> Result<Option<Rc<dyn ITextRangeProvider>>, ProviderError> {
        if text.is_empty() {
            return Err(TextProviderError::InvalidArgument.into());
        }
        let range = self.range()?;
        let found = find(&self.context.text()?[range.clone()], text, ignore_case, backwards);
        Ok(found.map(|found| self.context.range(range.start + found.start..range.start + found.end)))
    }

    fn get_attribute_value(&self, attribute: TextAttribute) -> Result<TextAttributeValue, ProviderError> {
        let range = self.range()?;
        if range.is_empty() {
            let last = self.context.text()?.len().saturating_sub(1);
            return Ok(value_of(&self.context.source.looks(range.start.min(last)), attribute));
        }
        let mut values = self.context.looks(range).map(|run| value_of(&run, attribute));
        let first = values.next().unwrap_or(TextAttributeValue::NotSupported);
        Ok(if values.all(|value| value == first) { first } else { TextAttributeValue::Mixed })
    }

    fn get_bounding_rectangles(&self) -> Result<Vec<Rect>, ProviderError> {
        let range = self.range()?;
        let Ok(geometry) = self.context.geometry() else { return Ok(Vec::new()) };
        let bounds = self.context.source.bounds(range).into_iter().map(|bounds| geometry.visible(bounds));
        Ok(bounds.filter(|bounds| !bounds.is_empty()).collect())
    }

    fn text_offsets(&self) -> Result<Option<Range<usize>>, ProviderError> {
        self.range().map(Some)
    }

    fn get_enclosing_element(&self) -> Result<Ref<AutomationPeer>, ProviderError> {
        let (peer, range) = (self.context.peer()?, self.range()?);
        // A range that is only an object is in it.
        let part = self.context.source.parts_in(range.clone()).into_iter().next();
        let part = part.filter(|part| self.context.source.range_of_part(*part) == Some(range));
        Ok(part.map_or_else(|| peer.clone().upcast(), |part| peer.peer_of_part(part)))
    }

    fn get_text(&self, max_length: Option<usize>) -> Result<String, ProviderError> {
        let (range, text) = (self.range()?, self.context.text()?);
        let mut end = max_length.map_or(range.end, |length| range.end.min(range.start.saturating_add(length)));
        // A pair of units stays together.
        if end < range.end && end > range.start && !is_letter(&text[end]) {
            end -= 1;
        }
        Ok(String::from_utf16_lossy(&text[range.start..end]))
    }

    fn move_by(&self, unit: TextUnit, count: i32) -> Result<i32, ProviderError> {
        let (range, moved) = self.units(unit)?.moved(self.range()?, count);
        self.set(range);
        Ok(moved)
    }

    fn move_endpoint_by_unit(
        &self,
        endpoint: TextPatternRangeEndpoint,
        unit: TextUnit,
        count: i32,
    ) -> Result<i32, ProviderError> {
        let (at, moved) = self.units(unit)?.step(self.endpoint(endpoint)?, count);
        self.set_endpoint(endpoint, at)?;
        Ok(moved)
    }

    fn move_endpoint_by_range(
        &self,
        endpoint: TextPatternRangeEndpoint,
        range: &dyn ITextRangeProvider,
        target_endpoint: TextPatternRangeEndpoint,
    ) -> Result<(), ProviderError> {
        self.set_endpoint(endpoint, self.same(range)?.endpoint(target_endpoint)?)
    }

    fn select(&self) -> Result<(), ProviderError> {
        self.select_range(self.range()?)
    }

    fn add_to_selection(&self) -> Result<(), ProviderError> {
        let (range, selected) = (self.range()?, self.context.source.selection());
        if selected.is_empty() || range.is_empty() {
            return self.select_range(range);
        }
        if range.end < selected.start || selected.end < range.start {
            return Err(TextProviderError::MultipleSelectionNotSupported.into());
        }
        self.select_range(selected.start.min(range.start)..selected.end.max(range.end))
    }

    fn remove_from_selection(&self) -> Result<(), ProviderError> {
        let (range, selected) = (self.range()?, self.context.source.selection());
        if range.end <= selected.start || selected.end <= range.start {
            return self.select_range(selected);
        }
        self.select_range(match (range.start <= selected.start, range.end >= selected.end) {
            (true, true) => selected.start..selected.start,
            (true, false) => range.end..selected.end,
            (false, true) => selected.start..range.start,
            (false, false) => return Err(TextProviderError::MultipleSelectionNotSupported.into()),
        })
    }

    fn scroll_into_view(&self, _align_to_top: bool) -> Result<(), ProviderError> {
        match self.scroll_to(TextScrollPlacement::Nearest)? {
            true => Ok(()),
            false => Err(TextProviderError::GeometryUnavailable.into()),
        }
    }

    fn scroll_to(&self, _placement: TextScrollPlacement) -> Result<bool, ProviderError> {
        Ok(self.context.source.show(self.range()?))
    }

    fn get_children(&self) -> Result<Vec<Ref<AutomationPeer>>, ProviderError> {
        let (peer, range) = (self.context.peer()?, self.range()?);
        let parts = self.context.source.parts_in(range);
        Ok(parts.into_iter().map(|part| peer.peer_of_part(part)).collect())
    }
}

#[cfg(test)]
mod tests;
