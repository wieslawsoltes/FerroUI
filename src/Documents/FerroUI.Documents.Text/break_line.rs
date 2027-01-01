use crate::shape::{BreakKind, Item, ItemKind, ShapedParagraph, SOFT_HYPHEN};
use crate::TextContext;
use ferroui_rendering_contracts::media::text_formatting::unicode::{
    Codepoint, GraphemeEnumerator, Script,
};
use ferroui_rendering_contracts::media::text_formatting::{GlyphInfo, TextShaperOptions};
use smallvec::SmallVec;

/// A width that is over by less than this still fits.
const TOLERANCE: f64 = 0.01;

/// How lines are placed between the edges. Start is the left side of a text that reads from left
/// to right.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Alignment {
    #[default]
    Start,
    Center,
    End,
    /// Both edges, by wider spaces.
    Justify,
    /// Both edges, by room between all characters, the last line too.
    Distribute,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum TabAlign {
    #[default]
    Left,
    Center,
    Right,
    Decimal,
    /// A vertical line at the position; text does not stop at it.
    Bar,
}

/// A tab stop, measured from the edge of the text area where lines start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabStop {
    pub position: f64,
    pub align: TabAlign,
    /// What fills the room of the tab, for the caller.
    pub leader: u8,
}

/// Finds the places to divide a word.
pub trait Hyphenator {
    /// The offsets in `word` in front of which a hyphen may go, ascending.
    fn divide(&self, word: &[u16], language: Option<&str>) -> SmallVec<[usize; 8]>;
}

/// The room for a line and how it is filled.
#[derive(Clone)]
pub struct LineOptions<'a> {
    /// The width between the edges of the line.
    pub width: f64,
    /// Where the line starts, from the edge the tab stops are measured from: the indentation.
    pub origin: f64,
    pub alignment: Alignment,
    /// The tab stops in the order of their positions.
    pub tabs: &'a [TabStop],
    /// The width of the column the line is in, from the edge the tab stops are measured from.
    pub column: f64,
    /// The distance of the stops behind the last of `tabs`.
    pub default_tab: f64,
    /// A line with a break at its end is justified as the others are.
    pub justify_breaks: bool,
    /// The part of its width a space may lose to keep one more word on a justified line.
    pub shrink: f64,
    /// Closing punctuation may stand outside the edge.
    pub hang_punctuation: bool,
    pub hyphenator: Option<&'a dyn Hyphenator>,
    /// The room at the end of a line that is left before a word is divided.
    pub hyphenation_zone: f64,
    /// Words are divided between any two letters, without a hyphen.
    pub split_words: bool,
    /// Takes a piece of a word that is wider than the line. Without it there is no line then: the
    /// caller looks for a wider place.
    pub force: bool,
}

impl LineOptions<'_> {
    pub fn new(width: f64) -> Self {
        Self {
            width,
            origin: 0.0,
            alignment: Alignment::Start,
            tabs: &[],
            column: width,
            default_tab: 48.0,
            justify_breaks: true,
            shrink: 0.0,
            hang_punctuation: false,
            hyphenator: None,
            hyphenation_zone: 0.0,
            split_words: false,
            force: true,
        }
    }

    /// Where the tab of an item goes that stands at `x`, and whether the stop was asked for.
    fn stop(&self, item: &Item, x: f64) -> (TabStop, bool) {
        let ItemKind::TabTo(tab) = item.kind else {
            let stop = self.next_tab(x);
            let custom = self
                .tabs
                .iter()
                .any(|known| known.position == stop.position);
            return (stop, custom);
        };
        let (start, end) = if tab.indents {
            (self.origin, self.origin + self.width)
        } else {
            (0.0, self.column)
        };
        let position = match tab.align {
            TabAlign::Right => end,
            TabAlign::Center => (start + end) / 2.0,
            _ => start,
        };
        let stop = TabStop {
            position: position.max(self.origin + x),
            align: tab.align,
            leader: tab.leader,
        };
        (stop, true)
    }

    /// The first stop behind a position measured from the start of the line.
    fn next_tab(&self, x: f64) -> TabStop {
        let at = self.origin + x + TOLERANCE;
        let custom = self
            .tabs
            .iter()
            .find(|tab| tab.position > at && tab.align != TabAlign::Bar);
        custom.copied().unwrap_or_else(|| {
            let step = if self.default_tab > 0.1 {
                self.default_tab
            } else {
                48.0
            };
            TabStop {
                position: ((at / step).floor() + 1.0) * step,
                align: TabAlign::Left,
                leader: 0,
            }
        })
    }
}

/// Why a line ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineEnd {
    /// The line is full.
    Wrap,
    /// A word is divided; the line shows a hyphen.
    Hyphen,
    Break(BreakKind),
    Paragraph,
}

/// A tab on a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedTab {
    /// The offset of the tab in the paragraph.
    pub at: u32,
    /// From the start of the line.
    pub x: f64,
    pub width: f64,
    pub leader: u8,
}

/// A line of a paragraph. Positions are measured from the edge where the text starts: the left
/// one, or the right one of a paragraph that reads from right to left.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub start: u32,
    /// The start of the next line.
    pub end: u32,
    /// The end of the text without the spaces at the end of the line.
    pub content_end: u32,
    pub ends: LineEnd,
    /// The width between the edges the line was made for.
    pub available: f64,
    /// Where the text starts, by the alignment.
    pub offset: f64,
    /// The width of the text, without the spaces at the end.
    pub width: f64,
    pub ascent: f32,
    pub descent: f32,
    /// The room the fonts want between this line and the one before.
    pub gap: f32,
    pub tabs: SmallVec<[PlacedTab; 2]>,
    /// The room added at each stretchable place from `stretch_from` on.
    pub(crate) stretch: f64,
    pub(crate) stretch_from: u32,
    pub(crate) distribute: bool,
    /// The glyphs of the hyphen, with its width.
    pub(crate) hyphen: f32,
}

impl Line {
    pub fn range(&self) -> std::ops::Range<usize> {
        self.start as usize..self.end as usize
    }
}

/// Whether a line can be made wider behind the character.
pub(crate) fn stretches(text: &[u16], at: usize, end: usize, distribute: bool) -> bool {
    let unit = text[at];
    if unit == 0x20 || unit == 0xA0 || unit == 0x3000 {
        return true;
    }
    if unit < 0x1100 && !distribute {
        return false;
    }
    let (codepoint, length) = Codepoint::read_at(text, at);
    let next = at + length;
    if next >= end {
        return false;
    }
    let (after, _) = Codepoint::read_at(text, next);
    let joined = |codepoint: Codepoint| {
        codepoint.script() == Script::Inherited || codepoint.is_default_ignorable()
    };
    // A surrogate pair stretches behind its second half only.
    if (0xDC00..0xE000).contains(&unit) {
        return distribute && !joined(after);
    }
    if joined(after) || length == 2 {
        return false;
    }
    let east_asian = |codepoint: Codepoint| matches!(codepoint.value(), 0x2E80..=0xA4CF | 0xF900..=0xFAFF | 0xFE30..=0xFE6F | 0xFF00..=0xFFEF);
    distribute
        || east_asian(codepoint) && !matches!(after.value(), 0x20 | 0xA0)
        || east_asian(after) && unit >= 0x80
}

fn hangs(unit: u16) -> bool {
    matches!(unit, 0x3001 | 0x3002 | 0xFF0C | 0xFF0E | 0xFF61 | 0xFF64)
}

/// The position of the first decimal point of the text, or its end.
fn decimal_point(text: &[u16]) -> usize {
    let digit = |unit: Option<&u16>| unit.is_some_and(|unit| (0x30..0x3A).contains(unit));
    let separator = |at: &usize| {
        matches!(text[*at], 0x2E | 0x2C)
            && (digit(text.get(at + 1)) || *at > 0 && digit(text.get(at - 1)))
    };
    // The last separator of a number with groups.
    let first = (0..text.len()).find(separator);
    match first {
        None => text.len(),
        Some(first) => {
            let end = text[first..]
                .iter()
                .position(|&unit| !digit(Some(&unit)) && !matches!(unit, 0x2E | 0x2C));
            let number = first..end.map_or(text.len(), |end| first + end);
            number.rev().find(separator).unwrap_or(first)
        }
    }
}

impl ShapedParagraph {
    /// The end of the text in `start..end` without the spaces there.
    fn trim(&self, start: usize, end: usize) -> usize {
        let text = self.text.span();
        let mut at = end;
        while at > start
            && (matches!(text[at - 1], 0x20 | 0x3000 | 0x0A..=0x0E | 0x2028)
                || self.is_hidden(at - 1))
        {
            at -= 1;
        }
        at
    }

    /// Whether the character at an offset takes no room and is not painted.
    pub fn is_hidden(&self, at: usize) -> bool {
        // An item is looked up only where a character takes no room.
        self.x[at + 1] == self.x[at]
            && self
                .items
                .get(self.item_at(at))
                .is_some_and(|item| item.kind == ItemKind::Hidden)
    }

    /// Makes the line that begins at `start`. An empty paragraph and the text behind a break at
    /// the end give a line without text; `None` means that the width is too small for a word and
    /// the options do not ask to divide it.
    pub fn break_line(
        &self,
        context: &TextContext,
        start: usize,
        options: &LineOptions<'_>,
    ) -> Option<Line> {
        let (end, ends) = self.line_end(context, start, options)?;
        Some(self.place_line(context, start, end, ends, options))
    }

    /// All lines of the paragraph in one width.
    pub fn break_lines(&self, context: &TextContext, options: &LineOptions<'_>) -> Vec<Line> {
        let options = LineOptions {
            force: true,
            ..options.clone()
        };
        let mut lines = Vec::new();
        let mut start = 0;
        while let Some(line) = self.break_line(context, start, &options) {
            start = line.end as usize;
            let last = line.ends == LineEnd::Paragraph;
            lines.push(line);
            if last {
                break;
            }
        }
        lines
    }

    fn line_end(
        &self,
        context: &TextContext,
        start: usize,
        options: &LineOptions<'_>,
    ) -> Option<(usize, LineEnd)> {
        let length = self.len();
        let limit = options.width + TOLERANCE;
        let mut stop = self
            .stops
            .partition_point(|&item| (self.items[item as usize].start as usize) < start);
        // The start of the text behind the last tab, and where it is on the line.
        let (mut at, mut x) = (start, 0.0);
        let mut pending: Option<TabStop> = None;
        loop {
            let next = self.stops.get(stop).map(|&item| &self.items[item as usize]);
            let end = next.map_or(length, |item| item.start as usize);
            // A tab stop outside of the edges holds its text together with it.
            let room = match pending {
                Some(tab) if tab.align != TabAlign::Left => {
                    limit.max(tab.position - options.origin)
                }
                _ => limit,
            };
            let target = self.x[at] + room - x;
            // Only the spaces at the end of the line may go beyond the edge.
            if self.x[end] > target && self.x[self.trim(at, end)] > target {
                return self.full_line(context, start, at, target, options);
            }
            let Some(item) = next else {
                return Some((length, LineEnd::Paragraph));
            };
            if let ItemKind::Break(kind) = item.kind {
                return Some((end + 1, LineEnd::Break(kind)));
            }
            x = self.after_tab(pending, x, at, end, options) + self.x[end] - self.x[at];
            let (tab, custom) = options.stop(item, x);
            let position = tab.position - options.origin;
            if position > limit && !custom && end > start {
                // The next line begins with the tab.
                return Some((end, LineEnd::Wrap));
            }
            match tab.align {
                TabAlign::Left | TabAlign::Bar => {
                    x = position.min(limit.max(x));
                    pending = None;
                }
                _ => pending = Some(tab),
            }
            at = end + 1;
            stop += 1;
        }
    }

    /// Where the text `at..end` starts behind a tab that began at `x`.
    fn after_tab(
        &self,
        tab: Option<TabStop>,
        x: f64,
        at: usize,
        end: usize,
        options: &LineOptions<'_>,
    ) -> f64 {
        let Some(tab) = tab else { return x };
        let position = tab.position - options.origin;
        let width = self.x[self.trim(at, end)] - self.x[at];
        let wanted = match tab.align {
            TabAlign::Right => position - width,
            TabAlign::Center => (position - width / 2.0).min(options.width.max(position) - width),
            TabAlign::Decimal => {
                let point = at + decimal_point(&self.text.span()[at..end]);
                (position - (self.x[point] - self.x[at])).min(options.width.max(position) - width)
            }
            TabAlign::Left | TabAlign::Bar => position,
        };
        wanted.max(x)
    }

    /// The end of a line whose text from `at` on reaches over `target`.
    fn full_line(
        &self,
        context: &TextContext,
        start: usize,
        at: usize,
        target: f64,
        options: &LineOptions<'_>,
    ) -> Option<(usize, LineEnd)> {
        // The count of characters that fit.
        let fit = at + self.x[at + 1..].partition_point(|&x| x <= target);
        let mut index = self.breaks.partition_point(|place| {
            place.measure as usize <= fit && (place.wrap as usize) <= self.len()
        });
        let text = self.text.span();
        // One more piece can fit with narrower spaces or with its punctuation outside.
        if let Some(next) = self.breaks.get(index) {
            let measure = next.measure as usize;
            let over = self.x[measure] - target;
            let hangs = options.hang_punctuation
                && measure > at
                && hangs(text[measure - 1])
                && self.x[measure - 1] <= target;
            let shrinks = options.shrink > 0.0
                && options.alignment == Alignment::Justify
                && measure > at
                && {
                    let spaces = (at..measure).filter(|&at| text[at] == 0x20);
                    let room: f64 = spaces
                        .map(|at| (self.x[at + 1] - self.x[at]) * options.shrink)
                        .sum();
                    over <= room
                };
            if hangs || shrinks {
                index += 1;
            }
        }
        let mut best = index
            .checked_sub(1)
            .map(|index| self.breaks[index])
            .filter(|place| place.wrap as usize > start);
        // A soft hyphen shows its hyphen only at the end of a line, where it has to fit.
        while let Some(place) = best {
            if text[place.wrap as usize - 1] != SOFT_HYPHEN {
                break;
            }
            if self.x[place.measure as usize] + self.hyphen_width(context, place.wrap as usize - 1)
                <= target
            {
                return Some((place.wrap as usize, LineEnd::Hyphen));
            }
            index = index.saturating_sub(1);
            best = index
                .checked_sub(1)
                .map(|index| self.breaks[index])
                .filter(|place| place.wrap as usize > start);
        }
        if let Some(hyphenator) = options.hyphenator {
            if let Some(end) = self.divide(
                context,
                hyphenator,
                best.map_or(start, |place| place.wrap as usize),
                target,
                options,
            ) {
                return Some((end, LineEnd::Hyphen));
            }
        }
        if let Some(place) = best {
            let end = if options.split_words {
                self.last_letter(place.wrap as usize, fit)
            } else {
                place.wrap as usize
            };
            return Some((end, LineEnd::Wrap));
        }
        if !options.force {
            return None;
        }
        // A word wider than the line is divided between letters; one letter is taken at least.
        let first = GraphemeEnumerator::new(&text[start..])
            .move_next()
            .map_or(1, |letter| letter.length().max(1));
        let end = self.last_letter(start + first, fit).min(self.len());
        Some((
            end,
            if end == self.len() {
                LineEnd::Paragraph
            } else {
                LineEnd::Wrap
            },
        ))
    }

    /// The last place between two letters up to `fit`, and not before `from`.
    fn last_letter(&self, from: usize, fit: usize) -> usize {
        let mut end = from;
        let mut letters = GraphemeEnumerator::new(&self.text.span()[from..]);
        while let Some(letter) = letters.move_next() {
            let next = from + letter.offset() + letter.length();
            if next > fit {
                break;
            }
            end = next;
        }
        end
    }

    /// Divides the word at `from` so that a part of it with a hyphen fits.
    fn divide(
        &self,
        context: &TextContext,
        hyphenator: &dyn Hyphenator,
        from: usize,
        target: f64,
        options: &LineOptions<'_>,
    ) -> Option<usize> {
        if target - self.x[from] <= options.hyphenation_zone {
            return None;
        }
        let text = self.text.span();
        let letter =
            |at: usize| char::from_u32(u32::from(text[at])).is_some_and(char::is_alphabetic);
        let first = (from..text.len()).find(|&at| letter(at))?;
        let end = (first..text.len())
            .find(|&at| !letter(at))
            .unwrap_or(text.len());
        if self.x[first] > target || end - first < 5 {
            return None;
        }
        let language = self.items[self.item_at(first)]
            .style
            .style()
            .language
            .as_deref();
        let hyphen = self.hyphen_width(context, first);
        let places = hyphenator.divide(&text[first..end], language);
        places
            .iter()
            .rev()
            .map(|place| first + place)
            .find(|&at| at > from && at < end && self.x[at] + hyphen <= target)
    }

    fn hyphen_glyph(&self, context: &TextContext, at: usize) -> Option<(usize, GlyphInfo)> {
        let index = self.item_at(at.min(self.len().saturating_sub(1)));
        let item = self.items.get(index)?;
        let options = TextShaperOptions::with_all(
            item.face.typeface.clone(),
            f64::from(item.size),
            0,
            None,
            0.0,
            0.0,
            None,
        );
        let glyph = context
            .shaper()
            .shape_str("-", &options)
            .glyph_infos()
            .first()
            .copied()?;
        Some((index, glyph))
    }

    fn hyphen_width(&self, context: &TextContext, at: usize) -> f64 {
        let glyph = self.hyphen_glyph(context, at);
        glyph.map_or(0.0, |(item, glyph)| {
            glyph.glyph_advance * f64::from(self.items[item].style.style().scale)
        })
    }

    /// Places the text `start..end` on a line.
    fn place_line(
        &self,
        context: &TextContext,
        start: usize,
        end: usize,
        ends: LineEnd,
        options: &LineOptions<'_>,
    ) -> Line {
        let content_end = self.trim(start, end);
        let mut tabs: SmallVec<[PlacedTab; 2]> = SmallVec::new();
        let (mut at, mut x) = (start, 0.0);
        let mut pending: Option<(TabStop, f64, bool)> = None;
        let first = self
            .stops
            .partition_point(|&item| (self.items[item as usize].start as usize) < start);
        for &item in &self.stops[first..] {
            let item = &self.items[item as usize];
            let next = item.start as usize;
            if next >= end || !matches!(item.kind, ItemKind::Tab | ItemKind::TabTo(_)) {
                break;
            }
            x = self.finish_tab(&mut tabs, pending.take(), x, at, next, options) + self.x[next]
                - self.x[at];
            let (tab, custom) = options.stop(item, x);
            tabs.push(PlacedTab {
                at: item.start,
                x,
                width: 0.0,
                leader: tab.leader,
            });
            pending = Some((tab, x, custom));
            at = next + 1;
        }
        let content_end = content_end.max(at);
        x = self.finish_tab(&mut tabs, pending, x, at, content_end, options);
        let hyphen = if ends == LineEnd::Hyphen {
            self.hyphen_width(context, end - 1)
        } else {
            0.0
        };
        let mut width = x + self.x[content_end] - self.x[at] + hyphen;

        let free = options.width - width;
        let distribute = options.alignment == Alignment::Distribute;
        let fills = match ends {
            LineEnd::Wrap | LineEnd::Hyphen => true,
            LineEnd::Break(BreakKind::Line) => options.justify_breaks || distribute,
            _ => distribute,
        };
        let mut offset = 0.0;
        let mut stretch = 0.0;
        match options.alignment {
            Alignment::Start => {}
            Alignment::Center => offset = free / 2.0,
            Alignment::End => offset = free,
            Alignment::Justify | Alignment::Distribute if !fills => {}
            Alignment::Justify | Alignment::Distribute => {
                let text = self.text.span();
                let places = (at..content_end)
                    .filter(|&at| stretches(text, at, content_end, distribute))
                    .count();
                if places > 0 && (free > 0.0 || options.shrink > 0.0) {
                    stretch = free / places as f64;
                    width = options.width;
                } else if distribute && places == 0 {
                    offset = free.max(0.0) / 2.0;
                }
            }
        }
        // A line that is too long begins at its edge.
        if options.alignment == Alignment::Center && offset < 0.0 {
            offset = 0.0;
        }

        let mut room: Option<(f32, f32, f32)> = None;
        let mut measure = |ascent: f32, descent: f32, gap: f32| {
            room = Some(match room {
                Some(known) => (known.0.max(ascent), known.1.max(descent), known.2.max(gap)),
                None => (ascent, descent, gap),
            });
            room
        };
        let mut measured = false;
        for item in &self.items[self.item_at(start)..] {
            if item.start as usize >= end {
                break;
            }
            if item.kind != ItemKind::Hidden {
                measure(item.ascent, item.descent, item.gap);
                measured = true;
            }
        }
        if ends == LineEnd::Paragraph || !measured {
            let (ascent, descent, gap) = context.line_metrics(&self.mark, self.mark.base_slot());
            measure(ascent as f32, descent as f32, gap as f32);
        }
        let (ascent, descent, gap) = room.unwrap_or_default();
        Line {
            start: start as u32,
            end: end as u32,
            content_end: content_end as u32,
            ends,
            available: options.width,
            offset,
            width,
            ascent,
            descent,
            gap,
            tabs,
            stretch,
            stretch_from: at as u32,
            distribute,
            hyphen: hyphen as f32,
        }
    }

    /// Gives the last tab its width, now that the text behind it is known, and returns where that
    /// text starts.
    fn finish_tab(
        &self,
        tabs: &mut SmallVec<[PlacedTab; 2]>,
        tab: Option<(TabStop, f64, bool)>,
        x: f64,
        at: usize,
        end: usize,
        options: &LineOptions<'_>,
    ) -> f64 {
        let Some((tab, from, custom)) = tab else {
            return x;
        };
        let mut to = self.after_tab(Some(tab), from, at, end, options);
        if !custom {
            to = to.min(options.width.max(from));
        }
        if let Some(placed) = tabs.last_mut() {
            placed.width = to - from;
        }
        to
    }

    /// The glyph of the hyphen of a line.
    pub(crate) fn line_hyphen(
        &self,
        context: &TextContext,
        line: &Line,
    ) -> Option<(usize, GlyphInfo)> {
        (line.ends == LineEnd::Hyphen)
            .then(|| self.hyphen_glyph(context, line.end as usize - 1))
            .flatten()
    }
}
