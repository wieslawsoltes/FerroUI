//! The text of a sheet as a screen reader goes through it: one shape after the other in the order in
//! which they are read, each cell of a table, and a sign for what is only seen.

use super::{bounds_of, CanvasParts, CELL};
use crate::canvas::SlideCanvas;
use crate::session::{PresentationSession, SessionChange};
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::{Point, Rect, Ref};
use ferroui_controls::automation::provider::{TextAttribute, TextAttributeRun, TextAttributeSet, TextAttributeValue};
use ferroui_controls::ScrollViewer;
use ferroui_controls_office::AutomationText;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::text::{
    StrikeKind, TextAlignment, TextBody, TextPosition, TextRange, TextSpacing, UnderlineKind,
};
use ferroui_presentation::edit::{Editor, Selection, TextLook, TextPlace, TextSelection};
use ferroui_presentation::model::ShapeContent;
use ferroui_presentation::render::{LaidShape, LaidSheet};
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

const LINE_FEED: u16 = 0x0A;
const LINE_BREAK: u16 = 0x0B;
/// The sign for a picture and everything else that has no text.
const OBJECT: u16 = 0xFFFC;

/// The text of one shape or cell, or the sign for one without text.
struct Piece {
    part: u64,
    place: Option<TextPlace>,
    /// Where its paragraphs start in the text of the sheet.
    starts: Vec<usize>,
    /// Behind the line feed at its end.
    end: usize,
}

impl Piece {
    fn start(&self) -> usize {
        self.starts[0]
    }

    fn position(&self, at: usize) -> TextPosition {
        let at = at.clamp(self.start(), self.end - 1);
        let paragraph = self.starts.partition_point(|start| *start <= at) - 1;
        TextPosition::new(paragraph, at - self.starts[paragraph])
    }

    fn offset(&self, position: TextPosition) -> usize {
        let start = self.starts.get(position.paragraph).copied().unwrap_or(self.end);
        let next = self.starts.get(position.paragraph + 1).copied().unwrap_or(self.end);
        (start + position.offset).min(next - 1)
    }
}

/// The texts of a sheet one after the other.
pub(super) struct Reading {
    sheet: Rc<LaidSheet>,
    text: Rc<[u16]>,
    pieces: Vec<Piece>,
    /// All parts with their places, each one before those that are in it.
    parts: Vec<(u64, Range<usize>)>,
}

/// The text of the sheet that was asked for last.
pub(super) type KeptReading = RefCell<Option<Rc<Reading>>>;

#[derive(Default)]
struct Writer {
    text: Vec<u16>,
    pieces: Vec<Piece>,
    parts: Vec<(u64, Range<usize>)>,
}

impl Writer {
    fn piece(&mut self, part: u64, place: TextPlace, body: Option<&TextBody>) {
        let mut starts = Vec::new();
        let paragraphs = body.into_iter().flat_map(|body| &body.paragraphs);
        for paragraph in paragraphs {
            starts.push(self.text.len());
            // A line feed is only between paragraphs.
            let text = paragraph.text();
            self.text.extend(text.encode_utf16().map(|unit| if unit == LINE_FEED { 0x20 } else { unit }));
            self.text.push(LINE_FEED);
        }
        if starts.is_empty() {
            starts.push(self.text.len());
            self.text.push(LINE_FEED);
        }
        self.pieces.push(Piece { part, place: Some(place), starts, end: self.text.len() });
    }

    fn shape(&mut self, laid: &LaidShape) {
        let shape = laid.shape.id;
        let (part, index, start) = (u64::from(shape), self.parts.len(), self.text.len());
        self.parts.push((part, 0..0));
        match (&laid.shape.content, &laid.table) {
            (ShapeContent::Table(table), Some(layout)) => {
                for (number, cell) in layout.cells.iter().enumerate() {
                    let (row, column) = (cell.range.row, cell.range.column);
                    let (part, start) = ((number as u64 + 1) << CELL | part, self.text.len());
                    let body = table.cell(row, column).and_then(|cell| cell.text.as_deref());
                    self.piece(part, TextPlace { shape, cell: Some((row, column)) }, body);
                    self.parts.push((part, start..self.text.len()));
                }
            }
            (ShapeContent::Group(_), _) => laid.children.iter().for_each(|child| self.shape(child)),
            (ShapeContent::Shape, _) => {
                self.piece(part, TextPlace { shape, cell: None }, laid.shape.text.as_deref());
            }
            _ => {
                self.text.extend([OBJECT, LINE_FEED]);
                self.pieces.push(Piece { part, place: None, starts: vec![start], end: self.text.len() });
            }
        }
        self.parts[index].1 = start..self.text.len();
    }
}

impl Reading {
    fn new(sheet: &Rc<LaidSheet>) -> Self {
        let mut writer = Writer::default();
        sheet.shapes.iter().for_each(|laid| writer.shape(laid));
        Self { sheet: Rc::clone(sheet), text: writer.text.into(), pieces: writer.pieces, parts: writer.parts }
    }

    /// The piece a place is in; behind the text that is the last one.
    fn piece(&self, at: usize) -> Option<&Piece> {
        let index = self.pieces.partition_point(|piece| piece.end <= at);
        self.pieces.get(index).or(self.pieces.last())
    }

    fn piece_of(&self, place: TextPlace) -> Option<&Piece> {
        self.pieces.iter().find(|piece| piece.place == Some(place))
    }

    fn range_of(&self, part: u64) -> Option<Range<usize>> {
        self.parts.iter().find(|(own, _)| *own == part).map(|(_, range)| range.clone())
    }

    /// A range that is in one text. The line feed at the end of the text can be in it.
    fn text_range(&self, range: &Range<usize>) -> Option<(TextPlace, TextRange)> {
        let piece = self.piece(range.start)?;
        let place = piece.place.filter(|_| range.end <= piece.end)?;
        Some((place, TextRange::new(piece.position(range.start), piece.position(range.end))))
    }

    /// The pieces that a range touches, with what of them is in it.
    fn pieces_in(&self, range: Range<usize>) -> impl Iterator<Item = (&Piece, Range<usize>)> {
        let first = self.pieces.partition_point(|piece| piece.end <= range.start);
        let pieces = self.pieces[first..].iter().take_while(move |piece| piece.start() < range.end);
        pieces.map(move |piece| (piece, range.start.max(piece.start())..range.end.min(piece.end)))
    }

    /// The outermost parts that are whole in a range.
    fn parts_in(&self, range: Range<usize>) -> Vec<u64> {
        let mut from = range.start;
        let mut parts = Vec::new();
        for (part, own) in &self.parts {
            // The line feed of the last one does not have to be in the range.
            if own.start >= from && own.end - 1 <= range.end && own.start < range.end {
                parts.push(*part);
                from = own.end;
            }
        }
        parts
    }
}

/// The places of a range of a text on the sheet.
fn lines_of(editor: &Editor, place: TextPlace, range: TextRange) -> Vec<Rect> {
    let Some(view) = editor.text_view(place) else { return Vec::new() };
    let lines = view.layout().map(|layout| layout.selection(range)).unwrap_or_default();
    lines.into_iter().map(|line| line.transform_to_aabb(view.to_sheet())).collect()
}

impl CanvasParts {
    /// What is shown and how it is read.
    fn read(&self) -> Option<(Ref<SlideCanvas>, Rc<PresentationSession>, Rc<Reading>)> {
        let canvas = self.canvas.upgrade()?;
        let (sheet, session) = (canvas.laid()?, canvas.session()?);
        let mut kept = self.reading.borrow_mut();
        let reading = match &*kept {
            Some(reading) if Rc::ptr_eq(&reading.sheet, &sheet) => Rc::clone(reading),
            _ => Rc::clone(kept.insert(Rc::new(Reading::new(&sheet)))),
        };
        Some((canvas, session, reading))
    }

    /// The selected text, and the caret. A selected shape is as if the caret was before it.
    fn selected(&self) -> Option<(Range<usize>, usize)> {
        let (_, session, reading) = self.read()?;
        session.read(|editor| {
            let selection = editor.selection();
            if let Some((place, text)) = selection.text_place().zip(selection.text) {
                let piece = reading.piece_of(place)?;
                let range = text.to_range();
                return Some((piece.offset(range.start)..piece.offset(range.end), piece.offset(text.focus)));
            }
            let shape = *selection.shapes.first()?;
            let cell = selection.cells.and_then(|cells| {
                let cell = (cells.row_range().start, cells.column_range().start);
                reading.piece_of(TextPlace { shape, cell: Some(cell) }).map(Piece::start)
            });
            let at = cell.or_else(|| Some(reading.range_of(u64::from(shape))?.start))?;
            Some((at..at, at))
        })
    }

    fn observe(&self, handler: Rc<dyn Fn()>, is_meant: fn(SessionChange) -> bool) -> Rc<dyn IDisposable> {
        let Some(canvas) = self.canvas.upgrade() else { return Disposable::create(|| ()) };
        canvas.changed(Rc::new(move |change| {
            if is_meant(change) {
                handler();
            }
        }))
    }
}

/// The part of a canvas that is on the screen.
fn seen_of(canvas: &SlideCanvas) -> Rect {
    let all = Rect::from_size(canvas.bounds().size());
    let Some(viewer) = canvas.find_ancestor_of_type::<ScrollViewer>(false) else { return all };
    let Some(corner) = viewer.translate_point(Point::default(), canvas) else { return all };
    all.intersect(Rect::new(corner.x, corner.y, viewer.viewport().width, viewer.viewport().height))
}

impl AutomationText for CanvasParts {
    fn text(&self) -> Rc<[u16]> {
        self.read().map(|(_, _, reading)| Rc::clone(&reading.text)).unwrap_or_else(|| Rc::from([]))
    }

    fn selection(&self) -> Range<usize> {
        self.selected().map_or(0..0, |(range, _)| range)
    }

    fn caret(&self) -> usize {
        self.selected().map_or(0, |(_, caret)| caret)
    }

    /// Text is selected in one shape. A range of more selects the shapes that are in it.
    fn select(&self, range: Range<usize>) -> bool {
        let Some((_, session, reading)) = self.read() else { return false };
        let selection = match reading.text_range(&range) {
            Some((place, range)) => Selection::text(place, TextSelection::range(range)),
            None => {
                let end = range.end.max(range.start + 1);
                let parts = reading.pieces_in(range.start..end).map(|(piece, _)| piece.part as u32);
                let mut shapes: Vec<u32> = parts.collect();
                shapes.dedup();
                Selection::shapes(shapes)
            }
        };
        if selection.is_empty() {
            return false;
        }
        session.edit(|editor| editor.select(selection));
        true
    }

    fn replace(&self, range: Range<usize>, text: &str) -> bool {
        let Some((canvas, session, reading)) = self.read() else { return false };
        let Some((place, range)) = reading.text_range(&range).filter(|_| !canvas.is_read_only()) else { return false };
        session.edit(|editor| {
            if editor.text_body(place).is_none() {
                return false;
            }
            editor.select(Selection::text(place, TextSelection::range(range)));
            match text.is_empty() {
                true => range.is_empty() || editor.delete_text(true, false),
                false => editor.insert_text(text),
            }
        })
    }

    fn line(&self, at: usize) -> Option<Range<usize>> {
        let (_, session, reading) = self.read()?;
        let piece = reading.piece(at)?;
        let (place, position) = (piece.place?, piece.position(at));
        let (start, end) = session.read(|editor| {
            let view = editor.text_view(place)?;
            let edge = |end| Some(view.layout()?.line_edge(position, false, end)?.0);
            Some((piece.offset(edge(false)?), piece.offset(edge(true)?)))
        })?;
        // The end of the line belongs to it.
        let has_end = matches!(reading.text.get(end), Some(&(LINE_FEED | LINE_BREAK)));
        Some(start..end + usize::from(has_end))
    }

    fn looks(&self, at: usize) -> TextAttributeRun {
        let found = self.read().and_then(|(canvas, session, reading)| {
            let piece = reading.piece(at)?;
            let (place, position) = (piece.place?, piece.position(at));
            session.read(|editor| {
                let look = editor.look_at(place, position)?;
                let (start, end) = (piece.offset(look.range.start), piece.offset(look.range.end));
                // The end of a paragraph looks like the text before it.
                let end = if reading.text.get(end) == Some(&LINE_FEED) { end + 1 } else { end };
                let attributes = attributes(editor, &look, canvas.is_read_only());
                Some(TextAttributeRun { range: start.min(at)..end.max(at + 1), attributes })
            })
        });
        found.unwrap_or(TextAttributeRun { range: at..at + 1, attributes: Vec::new() })
    }

    fn bounds(&self, range: Range<usize>) -> Vec<Rect> {
        let Some((canvas, session, reading)) = self.read() else { return Vec::new() };
        let places = session.read(|editor| {
            let places = reading.pieces_in(range).flat_map(|(piece, range)| match piece.place {
                Some(place) => {
                    let range = TextRange::new(piece.position(range.start), piece.position(range.end));
                    lines_of(editor, place, range)
                }
                None => bounds_of(&reading.sheet, piece.part).into_iter().collect(),
            });
            places.collect::<Vec<_>>()
        });
        places.into_iter().map(|place| canvas.to_canvas_rect(place)).collect()
    }

    fn place_at(&self, point: Point) -> Option<usize> {
        let (canvas, session, reading) = self.read()?;
        let point = canvas.to_sheet(point);
        let away = |piece: &Piece| {
            let bounds = bounds_of(&reading.sheet, piece.part).unwrap_or_default();
            let (x, y) = (point.x.clamp(bounds.x, bounds.right()), point.y.clamp(bounds.y, bounds.bottom()));
            f64::hypot(point.x - x, point.y - y)
        };
        // Of several under the point, the one in front.
        let piece = reading.pieces.iter().rev().min_by(|a, b| away(a).total_cmp(&away(b)))?;
        let at = piece.place.and_then(|place| {
            session.read(|editor| {
                let view = editor.text_view(place)?;
                let (position, ..) = view.layout()?.hit(point * view.to_sheet().try_invert()?)?;
                Some(piece.offset(position))
            })
        });
        Some(at.unwrap_or(piece.start()))
    }

    fn visible(&self) -> Vec<Range<usize>> {
        let Some((canvas, _, reading)) = self.read() else { return Vec::new() };
        let seen = seen_of(&canvas);
        let mut visible: Vec<Range<usize>> = Vec::new();
        for piece in &reading.pieces {
            let bounds = bounds_of(&reading.sheet, piece.part).unwrap_or_default();
            if !canvas.to_canvas_rect(bounds).intersects(seen) {
                continue;
            }
            match visible.last_mut() {
                Some(last) if last.end == piece.start() => last.end = piece.end,
                _ => visible.push(piece.start()..piece.end),
            }
        }
        visible
    }

    fn show(&self, range: Range<usize>) -> bool {
        let Some((canvas, _, reading)) = self.read() else { return false };
        let places = self.bounds(range.clone());
        // An empty text has no lines: its shape is shown.
        let shape = || Some(canvas.to_canvas_rect(bounds_of(&reading.sheet, reading.piece(range.start)?.part)?));
        let Some(place) = places.into_iter().reduce(|all, one| all.union(one)).or_else(shape) else { return false };
        canvas.bring_into_view_rect(place);
        true
    }

    fn parts_in(&self, range: Range<usize>) -> Vec<u64> {
        self.read().map(|(_, _, reading)| reading.parts_in(range)).unwrap_or_default()
    }

    fn range_of_part(&self, part: u64) -> Option<Range<usize>> {
        self.read()?.2.range_of(part)
    }

    fn text_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.observe(handler, |change| change.document || change.view || change.reset)
    }

    fn selection_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.observe(handler, |change| change.selection || change.view || change.reset)
    }
}

/// How text looks, in the words of the platforms.
fn attributes(editor: &Editor, look: &TextLook, is_read_only: bool) -> TextAttributeSet {
    use TextAttribute as A;
    use TextAttributeValue as V;
    let (characters, paragraph) = (&look.characters, &look.paragraph);
    let size = f64::from(characters.size.unwrap_or(1_800)) / 100.0;
    let on = |value: Option<bool>| value == Some(true);
    let length = |value: Option<i64>| V::Number(value.unwrap_or(0) as f64 / 12_700.0);
    let spacing = |value: Option<TextSpacing>| {
        V::Number(match value {
            Some(TextSpacing::Percent(part)) => f64::from(part) / 100_000.0 * size * 1.2,
            Some(TextSpacing::Points(points)) => f64::from(points) / 100.0,
            None => 0.0,
        })
    };
    let align = match paragraph.alignment {
        None | Some(TextAlignment::Left) => 0,
        Some(TextAlignment::Center) => 1,
        Some(TextAlignment::Right) => 2,
        Some(_) => 3,
    };
    let underline = match characters.underline {
        None | Some(UnderlineKind::None) => 0,
        Some(UnderlineKind::Words) => 2,
        Some(UnderlineKind::Double) => 3,
        Some(UnderlineKind::Dotted) => 4,
        Some(UnderlineKind::Dash) => 5,
        Some(_) => 1,
    };
    let strike = i32::from(!matches!(characters.strike, None | Some(StrikeKind::None)));
    let baseline = characters.baseline.unwrap_or(0);
    let mut set = vec![
        (A::FontName, V::String(look.font.clone())),
        (A::FontSize, V::Number(size)),
        (A::FontWeight, V::Integer(if on(characters.bold) { 700 } else { 400 })),
        (A::FontStyle, V::String(if on(characters.italic) { "italic" } else { "normal" }.to_owned())),
        (A::IsItalic, V::Bool(on(characters.italic))),
        (A::IsReadOnly, V::Bool(is_read_only)),
        (A::IsHidden, V::Bool(false)),
        (A::UnderlineStyle, V::Integer(underline)),
        (A::StrikethroughStyle, V::Integer(strike)),
        (A::IsSubscript, V::Bool(baseline < 0)),
        (A::IsSuperscript, V::Bool(baseline > 0)),
        (A::HorizontalTextAlignment, V::Integer(align)),
        (A::IndentationFirstLine, length(paragraph.indent)),
        (A::IndentationLeading, length(paragraph.margin_start)),
        (A::IndentationTrailing, length(paragraph.margin_end)),
        (A::MarginTop, spacing(paragraph.space_before)),
        (A::MarginBottom, spacing(paragraph.space_after)),
        (A::TextFlowDirections, V::Integer(i32::from(on(paragraph.right_to_left)))),
    ];
    if let Some(Fill::Solid(color)) = &characters.fill {
        set.push((A::ForegroundColor, V::Color(editor.color_of(color))));
    }
    if let Some(color) = &characters.highlight {
        set.push((A::BackgroundColor, V::Color(editor.color_of(color))));
    }
    set
}
