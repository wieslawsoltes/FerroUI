//! The lines of a paragraph, in one width or around floating objects.

use crate::context::Context;
use crate::exclusion::Exclusions;
use crate::hyphens::Ladder;
use crate::node::ParagraphNode;
use crate::shape::{LabelShape, Live, Shape, Uses};
use crate::units::{half_points, twips};
use ferroui_document_text::{
    Alignment, BreakKind, ItemKind, Line, LineEnd, LineOptions, TabAlign, TabStop,
};
use ferroui_word_model::*;
use smallvec::SmallVec;
use std::rc::Rc;

/// The height of the lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Spacing {
    /// Times the height of the text.
    Times(f64),
    AtLeast(f64),
    Exact(f64),
}

/// What the properties of a paragraph say about its lines, in pixels.
#[derive(Clone, Debug)]
pub(crate) struct Metrics {
    /// The distances of the lines from the edges of the column.
    pub start: f64,
    pub end: f64,
    /// Where the first line starts, from `start`.
    pub first: f64,
    pub tabs: Vec<TabStop>,
    /// The positions of the vertical bars.
    pub bars: Vec<f64>,
    pub spacing: Spacing,
    pub alignment: Alignment,
    pub label_align: Justification,
    pub label_suffix: LevelSuffix,
    /// The distances to the paragraphs around it; `auto` ones do not add up.
    pub before: f64,
    pub before_auto: bool,
    pub after: f64,
    pub after_auto: bool,
    auto: f64,
    pub right_to_left: bool,
    pub snap: bool,
    pub hang: bool,
    pub split_words: bool,
}

/// The distance of paragraphs that leave it to the program, in twips, and the one where they do
/// not follow the rules of web pages.
const AUTO_SPACE: (f64, f64) = (280.0, 100.0);

impl Metrics {
    fn new(context: &Context, node: &ParagraphNode) -> Self {
        let props = node.props();
        let mark = context.look(&node.paragraph().mark, &node.format);
        // Indentations in characters count the size of the font.
        let chars = |chars: Option<i32>| {
            chars
                .filter(|chars| *chars != 0)
                .map(|chars| f64::from(chars) / 100.0 * mark.size)
        };
        let line = |lines: Option<i32>| {
            lines
                .filter(|lines| *lines != 0)
                .map(|lines| f64::from(lines) / 100.0 * 16.0)
        };
        let length = |value: Option<i32>| twips(value.unwrap_or(0));
        let start = chars(props.indent_start_chars).unwrap_or_else(|| length(props.indent_start));
        let end = chars(props.indent_end_chars).unwrap_or_else(|| length(props.indent_end));
        let first = chars(props.first_line_chars).unwrap_or_else(|| length(props.first_line));
        let list = props.tabs.as_deref().unwrap_or_default();
        let mut tabs: Vec<TabStop> = list
            .iter()
            .filter_map(|tab| {
                let align = match tab.kind {
                    TabKind::Start | TabKind::Number => TabAlign::Left,
                    TabKind::Center => TabAlign::Center,
                    TabKind::End => TabAlign::Right,
                    TabKind::Decimal => TabAlign::Decimal,
                    TabKind::Clear | TabKind::Bar => return None,
                };
                Some(TabStop {
                    position: twips(tab.position),
                    align,
                    leader: tab.leader as u8,
                })
            })
            .collect();
        if first < 0.0 {
            // The text of a hanging first line goes on where the other lines start.
            let at = tabs.partition_point(|tab| tab.position < start);
            if tabs
                .get(at)
                .is_none_or(|tab| (tab.position - start).abs() > 0.01)
            {
                tabs.insert(
                    at,
                    TabStop {
                        position: start,
                        align: TabAlign::Left,
                        leader: 0,
                    },
                );
            }
        }
        let spacing = match (props.line, props.line_rule.unwrap_or(LineRule::Auto)) {
            (None | Some(0), _) => Spacing::Times(1.0),
            (Some(line), LineRule::Auto) => Spacing::Times(f64::from(line.unsigned_abs()) / 240.0),
            (Some(line), LineRule::AtLeast) => Spacing::AtLeast(twips(line.abs())),
            (Some(line), LineRule::Exact) => Spacing::Exact(twips(line.abs())),
        };
        let level = node.label.as_ref().and_then(|label| {
            context
                .resolver
                .numbering()
                .level(label.list, label.level, context.resolver.styles())
        });
        Self {
            start,
            end,
            first,
            tabs,
            bars: list
                .iter()
                .filter(|tab| tab.kind == TabKind::Bar)
                .map(|tab| twips(tab.position))
                .collect(),
            spacing,
            alignment: match props.justification.unwrap_or(Justification::Start) {
                Justification::Start | Justification::NumTab => Alignment::Start,
                Justification::Center => Alignment::Center,
                Justification::End => Alignment::End,
                Justification::Distribute | Justification::ThaiDistribute => Alignment::Distribute,
                _ => Alignment::Justify,
            },
            label_align: level.map_or(Justification::Start, |(level, _)| level.justification),
            label_suffix: level.map_or(LevelSuffix::Tab, |(level, _)| level.suffix),
            before: line(props.before_lines).unwrap_or_else(|| length(props.before)),
            before_auto: props.before_auto == Some(true),
            after: line(props.after_lines).unwrap_or_else(|| length(props.after)),
            after_auto: props.after_auto == Some(true),
            auto: if context.adds_spaces {
                AUTO_SPACE.1
            } else {
                AUTO_SPACE.0
            } / 15.0,
            right_to_left: props.right_to_left == Some(true),
            snap: props.snap_to_grid != Some(false),
            hang: props.overflow_punctuation != Some(false),
            split_words: props.word_wrap == Some(false),
        }
    }

    pub fn space_before(&self) -> f64 {
        if self.before_auto {
            self.auto
        } else {
            self.before
        }
    }

    pub fn space_after(&self) -> f64 {
        if self.after_auto {
            self.auto
        } else {
            self.after
        }
    }
}

impl ParagraphNode {
    pub fn metrics(&self, context: &Context) -> &Metrics {
        self.metrics.get_or_init(|| Metrics::new(context, self))
    }
}

/// A line with its place in the paragraph. Lengths count from the left edge of the column and
/// from the top of the first line.
#[derive(Clone, Debug)]
pub(crate) struct LineBox {
    pub line: Line,
    /// The left edge of the room of the line.
    pub left: f64,
    pub top: f64,
    /// With the room that the line spacing adds.
    pub height: f64,
    /// From the top of the line.
    pub baseline: f64,
    /// The room the spacing adds below the text, which may reach over the end of a page.
    pub below: f64,
    /// The line stands beside the one before it, on the other side of a floating object.
    pub beside: bool,
}

impl LineBox {
    pub fn bottom(&self) -> f64 {
        self.top + self.height
    }
}

/// What the lines of a paragraph depend on beside the paragraph.
#[derive(Clone, Debug, PartialEq)]
struct LinesFor {
    width: f64,
    /// Where the text of the lines starts.
    from: usize,
    /// The distance of the lines of the grid of the page, or 0.
    pitch: f64,
    /// The values of the fields, when the paragraph has some.
    live: Option<Live>,
    /// The height of the shapes that are as high as their text.
    fitted: f64,
}

/// The lines of a paragraph, or of the rest of it.
pub(crate) struct Lines {
    made_for: LinesFor,
    pub uses: Uses,
    pub lines: Vec<LineBox>,
    /// Where the number of a list starts on the first line, from the left edge of the column.
    pub label: f64,
    /// How the lines were painted last.
    pub scenes: std::cell::RefCell<Vec<crate::paint::LinesScene>>,
}

impl Lines {
    /// The width of the column the lines were made for.
    pub fn width(&self) -> f64 {
        self.made_for.width
    }
}

/// The place of a paragraph that gets lines.
pub(crate) struct Room<'a> {
    /// The column.
    pub left: f64,
    pub width: f64,
    /// The top of the first line.
    pub top: f64,
    pub pitch: f64,
    pub exclusions: &'a Exclusions,
    pub live: &'a Live,
}

/// The lines of a paragraph from an offset of its shown text on.
pub(crate) fn lines(
    context: &Context,
    node: &Rc<ParagraphNode>,
    from: usize,
    room: &Room<'_>,
) -> Rc<Lines> {
    let free = !room
        .exclusions
        .reach_below(room.top, room.left, room.left + room.width);
    let fitted = node.fitted_height(context);
    let known = node.lines.borrow();
    let uses = known.first().map(|lines| lines.uses);
    let made_for = |uses: Uses| LinesFor {
        width: room.width,
        from,
        pitch: room.pitch,
        live: uses.any().then(|| room.live.clone()),
        fitted,
    };
    if let Some(uses) = uses.filter(|_| free) {
        let wanted = made_for(uses);
        let fits = |lines: &&Rc<Lines>| {
            let made = &lines.made_for;
            (made.width, made.from, made.pitch) == (wanted.width, wanted.from, wanted.pitch)
                && made.fitted == wanted.fitted
                && match (&made.live, &wanted.live) {
                    (Some(one), Some(other)) => uses.same(one, other),
                    _ => true,
                }
        };
        if let Some(lines) = known.iter().find(fits) {
            return lines.clone();
        }
    }
    drop(known);
    node.set_column(context, Some(room.width));
    let shape = node.shape(context, room.live);
    let breaker = Breaker {
        context,
        node,
        shape: &shape,
        metrics: node.metrics(context),
        room,
        free,
    };
    let (boxes, label) = breaker.lines(from);
    let made = Rc::new(Lines {
        made_for: made_for(shape.uses),
        uses: shape.uses,
        lines: boxes,
        label,
        scenes: Default::default(),
    });
    if free {
        let mut known = node.lines.borrow_mut();
        // A change of the width makes the old lines useless; a paragraph over two pages needs two.
        if known.len() >= 3 {
            known.remove(0);
        }
        known.push(made.clone());
    }
    made
}

struct Breaker<'a> {
    context: &'a Context,
    node: &'a Rc<ParagraphNode>,
    shape: &'a Rc<Shape>,
    metrics: &'a Metrics,
    room: &'a Room<'a>,
    /// No floating object is in the way.
    free: bool,
}

/// The heights of a line: of its text, and with the spacing.
struct Heights {
    baseline: f64,
    height: f64,
    below: f64,
}

impl Breaker<'_> {
    fn lines(&self, from: usize) -> (Vec<LineBox>, f64) {
        let metrics = self.metrics;
        let context = self.context;
        let mut boxes: Vec<LineBox> = Vec::new();
        let (label_at, text_at) = match &self.shape.label {
            Some(label) if from == 0 => self.label(label),
            _ => (0.0, metrics.start + metrics.first),
        };
        let mut options = LineOptions {
            alignment: metrics.alignment,
            tabs: &metrics.tabs,
            column: self.room.width,
            default_tab: twips(context.resolver.settings().default_tab()).max(1.0),
            justify_breaks: !context
                .resolver
                .settings()
                .compatibility_flag("doNotExpandShiftReturn"),
            hang_punctuation: metrics.hang,
            split_words: metrics.split_words,
            shrink: 0.0,
            ..LineOptions::new(0.0)
        };
        let hyphens = context.hyphens.as_ref();
        let hyphens = hyphens.filter(|_| self.node.props().suppress_hyphens != Some(true));
        let mut ladder = Ladder::default();
        let first_line_only = self.node.has_one_line(context);
        let end = self.room.width - metrics.end;
        let mut at = from;
        let mut top = 0.0;
        loop {
            if let Some(hyphens) = hyphens {
                hyphens.apply(&mut options, &ladder);
            }
            let start = if at == 0 { text_at } else { metrics.start };
            let (next, last) = if self.free {
                options.origin = start;
                // A column narrower than the indentation still gets one letter to a line.
                options.width = (end - start).max(1.0);
                let Some(line) = self.shape.text.break_line(&context.text, at, &options) else {
                    break;
                };
                let heights = self.heights(&[&line], at == 0);
                let next = line.end as usize;
                let last = self.is_last(&line);
                boxes.push(self.line_box(line, top, &heights, false));
                top += heights.height;
                (next, last)
            } else {
                let (next, last, bottom) =
                    self.around(&mut boxes, &mut options, at, top, (start, end));
                top = bottom;
                (next, last)
            };
            if last || next <= at && next != 0 || first_line_only {
                break;
            }
            if let Some(made) = boxes.last() {
                ladder.add(&made.line);
            }
            at = next;
        }
        // The label goes with its line: into the middle, or past a floating object.
        let label = match boxes.first() {
            Some(first) if metrics.right_to_left => {
                let line = &first.line;
                let moved = match metrics.alignment {
                    Alignment::Center | Alignment::End => line.available - line.offset - line.width,
                    _ => 0.0,
                };
                self.room.width - label_at - moved.max(0.0)
            }
            Some(first) => label_at + (first.left - text_at).max(0.0) + first.line.offset.max(0.0),
            None => label_at,
        };
        (boxes, label)
    }

    fn is_last(&self, line: &Line) -> bool {
        let text = self.shape.text.len();
        match line.ends {
            LineEnd::Paragraph => true,
            // The mark of a paragraph that ends with a page break stays in front of the break.
            LineEnd::Break(BreakKind::Page | BreakKind::Column) => {
                line.end as usize == text
                    && !self
                        .context
                        .resolver
                        .settings()
                        .compatibility_flag("splitPgBreakAndParaMark")
            }
            _ => false,
        }
    }

    /// Where the number starts and where the text behind it does, from the edge of the column.
    fn label(&self, label: &LabelShape) -> (f64, f64) {
        let metrics = self.metrics;
        let width = match label.picture {
            Some(_) => label.look.size,
            None => label.line.width,
        };
        let at = metrics.start + metrics.first;
        let (start, end) = match metrics.label_align {
            Justification::End => (at - width, at),
            Justification::Center => (at - width / 2.0, at + width / 2.0),
            _ => (at, at + width),
        };
        let text = match metrics.label_suffix {
            LevelSuffix::Nothing => end,
            LevelSuffix::Space => end + label.look.size * 0.25,
            LevelSuffix::Tab => {
                let stop = metrics
                    .tabs
                    .iter()
                    .find(|tab| tab.position > end + 0.01)
                    .map(|tab| tab.position);
                // Without a hanging indentation the text may still start at the one of the others.
                let indent = (metrics.start > end + 0.01).then_some(metrics.start);
                let nearest = match (stop, indent) {
                    (Some(stop), Some(indent)) => Some(stop.min(indent)),
                    (stop, indent) => stop.or(indent),
                };
                nearest.unwrap_or_else(|| {
                    let step = twips(self.context.resolver.settings().default_tab()).max(1.0);
                    ((end + 0.01) / step).floor() * step + step
                })
            }
        };
        (start, text)
    }

    /// The heights of pieces that share a line.
    fn heights(&self, pieces: &[&Line], first: bool) -> Heights {
        let (mut ascent, mut descent) = (0f64, 0f64);
        for piece in pieces {
            ascent = ascent.max(f64::from(piece.ascent + piece.gap));
            descent = descent.max(f64::from(piece.descent));
        }
        if let (true, Some(label)) = (first, &self.shape.label) {
            ascent = ascent.max(f64::from(label.line.ascent + label.line.gap));
            descent = descent.max(f64::from(label.line.descent));
        }
        let natural = ascent + descent;
        // The spacing is one of the text: a picture does not get more room.
        let text = if self.shape.has_objects {
            pieces
                .iter()
                .map(|piece| self.text_height(piece))
                .fold(0.0, f64::max)
        } else {
            natural
        };
        let pitch = if self.metrics.snap {
            self.room.pitch
        } else {
            0.0
        };
        let snapped = |height: f64| {
            if pitch > 0.0 {
                ((height - 0.01) / pitch).ceil().max(1.0) * pitch
            } else {
                height
            }
        };
        match self.metrics.spacing {
            Spacing::Times(times) if pitch > 0.0 => {
                let height = snapped(natural);
                let all = height * times.max(0.1);
                let above = (height - natural) / 2.0;
                Heights {
                    baseline: above + ascent,
                    height: all,
                    below: (all - height).max(0.0),
                }
            }
            Spacing::Times(times) if times < 1.0 => {
                let height = natural - text * (1.0 - times);
                Heights {
                    baseline: ascent - (natural - height),
                    height,
                    below: 0.0,
                }
            }
            Spacing::Times(times) => {
                let below = text * (times - 1.0);
                Heights {
                    baseline: ascent,
                    height: natural + below,
                    below,
                }
            }
            Spacing::AtLeast(least) => {
                // The grid is one for the text, and not for the height that is asked for.
                let height = snapped(natural).max(least);
                Heights {
                    baseline: height - descent,
                    height,
                    below: 0.0,
                }
            }
            Spacing::Exact(height) => Heights {
                baseline: height * 0.8,
                height,
                below: 0.0,
            },
        }
    }

    /// The height of the text of a line without the objects in it.
    fn text_height(&self, line: &Line) -> f64 {
        let (mut ascent, mut descent) = (0f32, 0f32);
        let items = self.shape.text.items();
        let from = items.partition_point(|item| item.end <= line.start);
        for item in items[from..]
            .iter()
            .take_while(|item| item.start < line.end)
        {
            if !matches!(item.kind, ItemKind::Object(_) | ItemKind::Hidden) {
                ascent = ascent.max(item.ascent + item.gap);
                descent = descent.max(item.descent);
            }
        }
        if ascent + descent == 0.0 {
            let mark = &self.shape.mark.style;
            let face = mark.face(mark.base_slot());
            return (face.ascent + face.gap + face.descent) * self.shape.mark.size;
        }
        f64::from(ascent + descent)
    }

    fn line_box(&self, line: Line, top: f64, heights: &Heights, beside: bool) -> LineBox {
        let left = if self.metrics.right_to_left {
            self.metrics.end
        } else {
            // The line knows its width; its start follows from the one of the paragraph.
            let first = line.start == 0;
            match &self.shape.label {
                Some(label) if first => self.label(label).1,
                _ if first => self.metrics.start + self.metrics.first,
                _ => self.metrics.start,
            }
        };
        LineBox {
            line,
            left,
            top,
            height: heights.height,
            baseline: heights.baseline,
            below: heights.below,
            beside,
        }
    }

    /// Makes the pieces of one line between floating objects, and returns where the next line
    /// begins, whether there is none, and the bottom.
    fn around(
        &self,
        boxes: &mut Vec<LineBox>,
        options: &mut LineOptions<'_>,
        from: usize,
        mut top: f64,
        (start, end): (f64, f64),
    ) -> (usize, bool, f64) {
        let room = self.room;
        let (left, right) = if self.metrics.right_to_left {
            (room.left + room.width - end, room.left + room.width - start)
        } else {
            (room.left + start, room.left + end)
        };
        let mut height = half_points(20);
        let mut tries = 0;
        loop {
            tries += 1;
            let y = room.top + top;
            let mut gaps = room.exclusions.gaps(y, y + height, left, right);
            if self.metrics.right_to_left {
                gaps.reverse();
            }
            let whole = gaps.len() == 1 && (gaps[0].1 - gaps[0].0) >= right - left - 0.01;
            let mut pieces: SmallVec<[(Line, f64); 2]> = SmallVec::new();
            let mut at = from;
            let mut last = false;
            for &(gap_left, gap_right) in &gaps {
                options.width = (gap_right - gap_left).max(1.0);
                options.origin = if self.metrics.right_to_left {
                    room.left + room.width - gap_right
                } else {
                    gap_left - room.left
                };
                options.force = whole || tries > 200;
                let Some(line) = self.shape.text.break_line(&self.context.text, at, options) else {
                    continue;
                };
                at = line.end as usize;
                last = self.is_last(&line);
                let ends = line.ends;
                pieces.push((line, gap_left - room.left));
                if last || matches!(ends, LineEnd::Break(_)) {
                    break;
                }
            }
            options.force = true;
            if pieces.is_empty() {
                // No word fits beside the objects: go on below the one that ends first.
                let next = room
                    .exclusions
                    .next_bottom(y, left, right)
                    .filter(|_| tries < 200);
                top = next.map_or(top + height, |next| (next - room.top).max(top + 0.5));
                continue;
            }
            let heights = {
                let lines: SmallVec<[&Line; 2]> = pieces.iter().map(|(line, _)| line).collect();
                self.heights(&lines, from == 0)
            };
            if heights.height > height + 0.01 && tries < 200 {
                // A higher line can meet more objects.
                let before = gaps;
                height = heights.height;
                let mut now = room.exclusions.gaps(y, y + height, left, right);
                if self.metrics.right_to_left {
                    now.reverse();
                }
                if now != before {
                    continue;
                }
            }
            let ends = pieces.last().map(|(line, _)| line.ends);
            for (index, (line, left)) in pieces.into_iter().enumerate() {
                let mut piece = self.line_box(line, top, &heights, index > 0);
                piece.left = left;
                boxes.push(piece);
            }
            let mut bottom = top + heights.height;
            if let Some(clear) = ends.and_then(|ends| self.clears(ends, at)) {
                let sides = match clear {
                    BreakClear::None => None,
                    clear => Some(clear),
                };
                if let Some(below) = sides.and_then(|_| room.exclusions.last_bottom(y, left, right))
                {
                    bottom = bottom.max(below - room.top);
                }
            }
            return (at, last, bottom);
        }
    }

    /// Whether the line break in front of an offset goes below the floating objects.
    fn clears(&self, ends: LineEnd, next: usize) -> Option<BreakClear> {
        if ends != LineEnd::Break(BreakKind::Line) {
            return None;
        }
        let offset = self.shape.offset(next - 1);
        match self
            .node
            .paragraph()
            .object_at(offset)
            .map(|object| &**object)
        {
            Some(Object::Break(clear)) => Some(*clear),
            _ => None,
        }
    }
}

/// The widths of the widest word and of the whole text of a paragraph, with its indentations.
pub(crate) fn widths(context: &Context, node: &Rc<ParagraphNode>, live: &Live) -> (f64, f64) {
    if let Some((least, most)) = node.widths.get() {
        return (f64::from(least), f64::from(most));
    }
    node.set_column(context, None);
    let shape = node.shape(context, live);
    let metrics = node.metrics(context);
    let sides = metrics.start.max(0.0) + metrics.end.max(0.0);
    let least = shape.text.min_width() + sides;
    let wide = LineOptions {
        tabs: &metrics.tabs,
        ..LineOptions::new(1e6)
    };
    let most = shape
        .text
        .break_lines(&context.text, &wide)
        .iter()
        .map(|line| line.width)
        .fold(0.0, f64::max);
    let breaker = Breaker {
        context,
        node,
        shape: &shape,
        metrics,
        room: &Room {
            left: 0.0,
            width: 1e6,
            top: 0.0,
            pitch: 0.0,
            exclusions: &Exclusions::default(),
            live,
        },
        free: true,
    };
    let first = match &shape.label {
        Some(label) => breaker.label(label).1 - metrics.start,
        None => metrics.first,
    };
    let most = most + sides + first.max(0.0);
    node.widths.set(Some((least as f32, most as f32)));
    (least, most)
}
