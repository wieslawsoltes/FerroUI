//! Slicers: a header, and buttons for the items of a field or a column.

use crate::cache::{run_style, Cache};
use crate::canvas::{Canvas, SceneCanvas};
use crate::shapes::Outline;
use crate::text::reads_from_right;
use ferroui_document_text::{LineOptions, ParagraphSource, Run, RunContent};
use ferroui_drawingml::drawing::Scene;
use ferroui_geometry::{Point, Rect, Size};
use ferroui_openxml::units::emu_to_pixels;
use ferroui_rendering_contracts::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_rendering_contracts::media::{IPen, PenLineCap, PenLineJoin};
use ferroui_spreadsheet_core::slicer::{Slicer, SlicerItem, SlicerSource};
use ferroui_spreadsheet_core::style::Font;
use ferroui_spreadsheet_core::{CalculationEnvironment, Color, Workbook};
use std::rc::Rc;
use std::sync::Arc;

/// The room around the buttons, between them, and for the header and the scroll bar, in pixels.
const PADDING: f64 = 6.0;
const GAP: f64 = 3.0;
const HEADER: f64 = 30.0;
const SCROLL_BAR: f64 = 14.0;
/// The side of a button in the header.
const BUTTON: f64 = 22.0;

/// A place in a slicer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlicerPart {
    /// The header, a line or the room between buttons: the slicer is moved there.
    Frame,
    /// The button that lets a click add items to the chosen ones.
    Several,
    /// The button that takes the filter away.
    Clear,
    /// A button, by the place of its item.
    Item(usize),
    /// The scroll bar: above its thumb, the thumb and below it.
    Above,
    Thumb,
    Below,
}

/// What a slicer shows that is not in the workbook.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SlicerView {
    /// The row of buttons at the top, where it was scrolled.
    pub first_row: Option<u32>,
    /// A click adds items to the chosen ones, or takes them away.
    pub adds: bool,
    /// What the pointer is over.
    pub hovered: Option<SlicerPart>,
    /// The first and the last button of those that are pressed.
    pub marked: Option<(usize, usize)>,
    /// The button that the keys are for.
    pub focused: Option<usize>,
}

/// A slicer as it was drawn. Places are in pixels at 100 %, from its upper left corner.
pub struct PaintedSlicer {
    pub slicer: Arc<Slicer>,
    pub items: Vec<SlicerItem>,
    pub view: SlicerView,
    /// The row of buttons at the top, how many there are, and how many are seen as a whole.
    pub first_row: u32,
    pub row_count: u32,
    pub shown_rows: u32,
    button_size: Size,
    buttons: Vec<(usize, Rect)>,
    several: Option<Rect>,
    clear: Option<Rect>,
    /// The track of the scroll bar, and its thumb.
    scroll_bar: Option<(Rect, Rect)>,
}

impl PaintedSlicer {
    pub fn hit(&self, at: Point) -> SlicerPart {
        let is_at = |area: &Option<Rect>| area.is_some_and(|area| area.contains(at));
        if is_at(&self.several) {
            return SlicerPart::Several;
        }
        if is_at(&self.clear) {
            return SlicerPart::Clear;
        }
        if let Some((track, thumb)) = self.scroll_bar.filter(|(track, _)| track.contains(at)) {
            return match at.y {
                y if y < thumb.y => SlicerPart::Above,
                y if y >= thumb.bottom() || !track.contains(at) => SlicerPart::Below,
                _ => SlicerPart::Thumb,
            };
        }
        self.buttons.iter().find(|(_, area)| area.contains(at)).map_or(SlicerPart::Frame, |(item, _)| SlicerPart::Item(*item))
    }

    /// The button of an item, where it is seen.
    pub fn button(&self, item: usize) -> Option<Rect> {
        self.buttons.iter().find(|(known, _)| *known == item).map(|(_, area)| *area)
    }

    /// Where a button of the header is.
    pub fn header_button(&self, part: SlicerPart) -> Option<Rect> {
        match part {
            SlicerPart::Several => self.several,
            SlicerPart::Clear => self.clear,
            _ => None,
        }
    }

    pub fn button_size(&self) -> Size {
        self.button_size
    }

    /// The width of the slicer with which its buttons are as wide as said.
    pub fn width_for(&self, button: f64) -> f64 {
        let columns = f64::from(self.slicer.columns.max(1));
        let bar = if self.scroll_bar.is_some() { SCROLL_BAR } else { 0.0 };
        2.0 * PADDING + columns * button + (columns - 1.0) * GAP + bar
    }

    pub fn is_filtered(&self) -> bool {
        self.items.iter().any(|item| !item.is_selected)
    }

    /// The last row that can be at the top.
    pub fn last_row(&self) -> u32 {
        self.row_count.saturating_sub(self.shown_rows.max(1))
    }

    /// The row at the top after the thumb moved down by some pixels.
    pub fn row_after(&self, first: u32, by: f64) -> u32 {
        let Some((track, thumb)) = self.scroll_bar else { return first };
        let room = (track.height - thumb.height).max(1.0);
        (f64::from(first) + by / room * f64::from(self.last_row())).round().clamp(0.0, f64::from(self.last_row())) as u32
    }

    /// The row at the top with which an item is seen.
    pub fn row_showing(&self, item: usize) -> u32 {
        let row = item as u32 / self.slicer.columns.max(1);
        self.first_row.clamp((row + 1).saturating_sub(self.shown_rows.max(1)).min(row), row)
    }
}

/// The colors of a button: its ground, its line and its text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlicerButtonColors {
    pub ground: u32,
    pub line: u32,
    pub text: u32,
}

/// The colors of a slicer, as ARGB.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlicerColors {
    pub ground: u32,
    pub line: u32,
    pub header: Option<u32>,
    /// The line below the header.
    pub header_line: Option<u32>,
    pub header_text: u32,
    /// Of the buttons: chosen or not, and with data or not.
    pub buttons: [[SlicerButtonColors; 2]; 2],
}

/// The names of the built-in styles, in the order of a gallery.
pub fn slicer_styles() -> impl Iterator<Item = String> {
    let names = [("Light", 6), ("Dark", 6), ("Other", 2)];
    names.into_iter().flat_map(|(kind, count)| (1..=count).map(move |number| format!("SlicerStyle{kind}{number}")))
}

impl SlicerColors {
    /// The colors of a style, in the theme of a workbook.
    pub fn of(workbook: &Workbook, style: Option<&str>) -> Self {
        Self::with(style, |color, other| workbook.palette.resolve(color).unwrap_or(other))
    }

    fn with(style: Option<&str>, resolve: impl Fn(Color, u32) -> u32) -> Self {
        let theme = |index: u8, tint: f64, other: u32| resolve(Color::Theme { index, tint: tint.into() }, other);
        let (white, black) = (theme(0, 0.0, 0xFFFF_FFFF), theme(1, 0.0, 0xFF00_0000));
        let gray = |tint: f64| theme(0, tint, 0xFF80_8080);
        let style = style.and_then(|style| style.strip_prefix("SlicerStyle")).unwrap_or("Light1");
        let number = |kind: &str| style.strip_prefix(kind).and_then(|number| number.parse::<u8>().ok());
        let plain = SlicerButtonColors { ground: white, line: gray(-0.25), text: black };
        let empty = SlicerButtonColors { ground: white, line: gray(-0.15), text: gray(-0.35) };
        let accent = |number: u8, tint: f64| theme(3 + number.clamp(1, 6), tint, 0xFF00_0000);
        if let Some(number) = number("Dark") {
            let strong = SlicerButtonColors { ground: accent(number, 0.0), line: accent(number, 0.0), text: white };
            let pale = SlicerButtonColors { ground: accent(number, 0.8), line: accent(number, 0.8), text: black };
            return Self {
                ground: white,
                line: accent(number, 0.0),
                header: Some(accent(number, 0.0)),
                header_line: None,
                header_text: white,
                buttons: [
                    [SlicerButtonColors { text: gray(-0.35), ..pale }, pale],
                    [SlicerButtonColors { text: accent(number, 0.6), ..strong }, strong],
                ],
            };
        }
        if let Some(number) = number("Other") {
            let (ground, text) = if number == 1 { (gray(-0.15), black) } else { (theme(1, 0.35, 0xFF00_0000), white) };
            let chosen = SlicerButtonColors { ground, line: ground, text };
            return Self {
                ground: white,
                line: if number == 1 { gray(-0.35) } else { white },
                header: None,
                header_line: (number == 1).then(|| gray(-0.35)),
                header_text: black,
                buttons: [[empty, plain], [SlicerButtonColors { text: gray(-0.5), ..chosen }, chosen]],
            };
        }
        let number = number("Light").unwrap_or(1);
        let chosen = SlicerButtonColors { ground: accent(number, 0.6), line: accent(number, 0.4), text: black };
        Self {
            ground: white,
            line: accent(number, 0.4),
            header: None,
            header_line: Some(accent(number, 0.0)),
            header_text: black,
            buttons: [[empty, plain], [SlicerButtonColors { ground: accent(number, 0.8), text: gray(-0.5), ..chosen }, chosen]],
        }
    }
}

const HOVERED: SlicerButtonColors = SlicerButtonColors { ground: 0xFFFC_EFB5, line: 0xFF99_9999, text: 0xFF00_0000 };

/// Draws one line of text that is cut off at the sides of an area, in its middle.
pub(crate) fn draw_text(cache: &Cache, canvas: &mut dyn Canvas, text: &str, (font, size): (&Font, f64), color: u32, area: Rect) {
    let style = cache.context.style(&run_style(font, size));
    let units: Vec<u16> = text.chars().filter(|letter| !letter.is_control()).collect::<String>().encode_utf16().collect();
    if units.is_empty() || area.width <= 0.0 {
        return;
    }
    let face = style.face(ferroui_document_text::FontSlot::Ascii).clone();
    let runs = [Run { length: units.len(), style: style.clone(), content: RunContent::Text }];
    let mut source = ParagraphSource::new(&units, &runs, style);
    source.right_to_left = reads_from_right(text);
    let from_right = source.right_to_left;
    let paragraph = cache.context.shape(&source);
    let Some(line) = paragraph.break_lines(&cache.context, &LineOptions::new(1e7)).into_iter().next() else { return };
    let own = if from_right { line.available - line.offset - line.width } else { line.offset };
    let left = if from_right { area.right() - line.width } else { area.x };
    let baseline = (area.y + (area.height - (face.ascent + face.descent) * size) / 2.0 + face.ascent * size).round();
    let brush = cache.brush(color);
    canvas.push_clip(area);
    for run in paragraph.visual_runs(&line) {
        if let Some(shaped) = run.glyph_run(0.0) {
            let glyphs: Vec<_> = shaped.glyph_list().into_iter().collect();
            let origin = Point::new(left - own + run.x, baseline);
            canvas.glyphs(&brush, shaped.glyph_typeface(), shaped.font_rendering_em_size(), origin, &glyphs);
        }
    }
    canvas.pop();
}

pub(crate) fn pen(color: u32, width: f64) -> Rc<dyn IPen> {
    let brush = Rc::new(ImmutableSolidColorBrush::from_uint32(color));
    Rc::new(ImmutablePen::new(Some(brush), width, None, PenLineCap::Flat, PenLineJoin::Miter, 10.0))
}

/// A filled rectangle with a line of one pixel inside of its edge.
pub(crate) fn draw_box(cache: &Cache, canvas: &mut dyn Canvas, area: Rect, ground: u32, line: u32) {
    canvas.fill(&cache.brush(line), area);
    canvas.fill(&cache.brush(ground), area.deflate(1.0));
}

/// The signs of the header: check marks beside lines, and a funnel with a cross.
fn draw_sign(cache: &Cache, canvas: &mut dyn Canvas, part: SlicerPart, area: Rect, color: u32, cross: Option<u32>) {
    let render = &*cache.render;
    let (x, y) = (area.x + (area.width - 14.0) / 2.0, area.y + (area.height - 14.0) / 2.0);
    let at = |points: &[(f64, f64)]| points.iter().map(|(left, top)| (x + left, y + top)).collect::<Vec<_>>();
    if part == SlicerPart::Several {
        let mut outline = Outline::new(render);
        for row in [0.0, 5.0, 10.0] {
            outline.line(&at(&[(0.5, row + 2.0), (2.0, row + 3.5), (4.5, row + 0.5)]));
            outline.line(&at(&[(7.0, row + 2.0), (14.0, row + 2.0)]));
        }
        canvas.geometry(None, Some(&pen(color, 1.2)), &outline.finish());
        return;
    }
    let funnel = at(&[(0.5, 1.0), (11.5, 1.0), (7.25, 6.0), (7.25, 11.5), (4.75, 9.5), (4.75, 6.0)]);
    let outline = Outline::new(render).polygon(&funnel).finish();
    canvas.geometry(Some(&cache.brush(color)), None, &outline);
    if let Some(cross) = cross {
        let mut outline = Outline::new(render);
        outline.line(&at(&[(8.5, 8.0), (13.5, 13.0)]));
        outline.line(&at(&[(13.5, 8.0), (8.5, 13.0)]));
        canvas.geometry(None, Some(&pen(cross, 1.8)), &outline.finish());
    }
}

/// Lays out a slicer and draws it at 100 %.
pub(crate) fn paint(
    cache: &Cache,
    workbook: &Workbook,
    environment: &CalculationEnvironment,
    slicer: &Arc<Slicer>,
    view: SlicerView,
    size: Size,
) -> (Scene, PaintedSlicer) {
    let known = workbook.slicer_cache(&slicer.cache);
    let items = known.map(|known| workbook.slicer_items(known, environment)).unwrap_or_default();
    let look = SlicerColors::with(slicer.style.as_deref(), |color, other| cache.color(color, other));
    let mut canvas = SceneCanvas::new(&*cache.render);
    let whole = Rect::new(0.0, 0.0, size.width.round(), size.height.round());
    draw_box(cache, &mut canvas, whole, look.ground, look.line);

    let font = Font { name: workbook.theme_fonts.1.clone(), ..Font::default() };
    let text_size = 11.0 * crate::layout::PIXELS_PER_POINT;
    let header = if slicer.shows_header { HEADER.min(whole.height) } else { 0.0 };
    let mut painted = PaintedSlicer {
        slicer: slicer.clone(),
        items,
        view,
        first_row: 0,
        row_count: 0,
        shown_rows: 0,
        button_size: Size::default(),
        buttons: Vec::new(),
        several: None,
        clear: None,
        scroll_bar: None,
    };
    let is_filtered = painted.is_filtered();
    if header > 0.0 {
        let area = Rect::new(1.0, 1.0, (whole.width - 2.0).max(0.0), header - 1.0);
        if let Some(ground) = look.header {
            canvas.fill(&cache.brush(ground), area);
        }
        if let Some(line) = look.header_line {
            canvas.fill(&cache.brush(line), Rect::new(PADDING, header - 1.0, (whole.width - 2.0 * PADDING).max(0.0), 1.0));
        }
        let top = ((header - BUTTON) / 2.0).round();
        let clear = Rect::new(whole.width - 4.0 - BUTTON, top, BUTTON, BUTTON);
        let several = Rect::new(clear.x - BUTTON - 2.0, top, BUTTON, BUTTON);
        // In a narrow slicer the caption goes first.
        let mut end = whole.width - PADDING;
        if clear.x > 0.0 {
            (painted.clear, end) = (Some(clear), clear.x);
        }
        if several.x > PADDING {
            (painted.several, end) = (Some(several), several.x);
        }
        let text = Rect::new(PADDING + 2.0, 0.0, (end - PADDING - 4.0).max(0.0), header);
        draw_text(cache, &mut canvas, &slicer.caption, (&Font { bold: true, ..font.clone() }, text_size), look.header_text, text);
        for (part, area) in [(SlicerPart::Several, painted.several), (SlicerPart::Clear, painted.clear)] {
            let Some(area) = area else { continue };
            let is_on = part == SlicerPart::Several && view.adds;
            let is_usable = part == SlicerPart::Several || is_filtered;
            let is_hovered = view.hovered == Some(part) && is_usable;
            if is_on || is_hovered {
                let button = if is_hovered { HOVERED } else { look.buttons[1][1] };
                draw_box(cache, &mut canvas, area, button.ground, button.line);
            }
            let color = if is_hovered {
                HOVERED.text
            } else if is_on {
                look.buttons[1][1].text
            } else {
                look.header_text
            };
            let color = if is_usable { color } else { color & 0xFF_FFFF | 0x6000_0000 };
            draw_sign(cache, &mut canvas, part, area, color, is_usable.then_some(0xFFD1_3438));
        }
    }

    let columns = slicer.columns.max(1);
    let top = header + PADDING - 1.0;
    let room = (whole.height - top - PADDING).max(0.0);
    let height = emu_to_pixels(slicer.row_height).max(4.0);
    let pitch = height + GAP;
    painted.row_count = (painted.items.len() as u32).div_ceil(columns);
    painted.shown_rows = ((room + GAP) / pitch).floor() as u32;
    let first = view.first_row.unwrap_or(slicer.first_item / columns).min(painted.last_row());
    painted.first_row = first;
    let mut width = (whole.width - 2.0 * PADDING).max(0.0);
    if painted.row_count > painted.shown_rows {
        let track = Rect::new(whole.width - SCROLL_BAR - 2.0, top, SCROLL_BAR, room);
        width = (width - SCROLL_BAR).max(0.0);
        let share = f64::from(painted.shown_rows.max(1)) / f64::from(painted.row_count);
        let length = (track.height * share).max(20.0).min(track.height);
        let at = (track.height - length) * f64::from(first) / f64::from(painted.last_row().max(1));
        let thumb = Rect::new(track.x, track.y + at, track.width, length);
        let is_hovered = matches!(view.hovered, Some(SlicerPart::Above | SlicerPart::Thumb | SlicerPart::Below));
        let narrow = |area: Rect, width: f64| Rect::new(area.x + (area.width - width) / 2.0, area.y, width, area.height);
        canvas.fill(&cache.brush(0x1800_0000), narrow(track, if is_hovered { 8.0 } else { 4.0 }));
        canvas.fill(&cache.brush(0x8000_0000), narrow(thumb, if is_hovered { 8.0 } else { 4.0 }));
        painted.scroll_bar = Some((track, thumb));
    }
    let across = ((width - GAP * f64::from(columns - 1)) / f64::from(columns)).max(0.0);
    painted.button_size = Size::new(across, height);
    canvas.push_clip(Rect::new(0.0, top, whole.width, room));
    let rows = (room / pitch).ceil() as usize + 1;
    let (columns, first) = (columns as usize, first as usize);
    for index in (first * columns..painted.items.len()).take(rows.saturating_mul(columns)) {
        let (row, column) = ((index / columns - first) as f64, (index % columns) as f64);
        let y = (top + row * pitch).round();
        let (left, right) = ((PADDING + column * (across + GAP)).round(), (PADDING + column * (across + GAP) + across).round());
        if y >= top + room || right <= left {
            continue;
        }
        let area = Rect::new(left, y, right - left, height.round().min(top + room - y));
        let item = &painted.items[index];
        let is_hovered = view.hovered == Some(SlicerPart::Item(index));
        let is_marked = view.marked.is_some_and(|(from, to)| (from.min(to)..=from.max(to)).contains(&index));
        let button = if is_marked {
            look.buttons[1][1]
        } else if is_hovered {
            HOVERED
        } else {
            look.buttons[usize::from(item.is_selected)][usize::from(item.has_data)]
        };
        draw_box(cache, &mut canvas, Rect { height: height.round(), ..area }, button.ground, button.line);
        let text = Rect::new(left + 5.0, y, (right - left - 8.0).max(0.0), height.round());
        draw_text(cache, &mut canvas, &item.text, (&font, text_size), button.text, text);
        if view.focused == Some(index) {
            let (pen, frame) = (pen(button.text, 2.0), Rect { height: height.round(), ..area }.deflate(2.0));
            canvas.line(&pen, frame.top_left(), frame.top_right());
            canvas.line(&pen, frame.top_right(), frame.bottom_right());
            canvas.line(&pen, frame.bottom_right(), frame.bottom_left());
            canvas.line(&pen, frame.bottom_left(), frame.top_left());
        }
        painted.buttons.push((index, area));
    }
    canvas.pop();
    (canvas.finish(), painted)
}

/// Whether a slicer shows the same in two states of a workbook.
pub(crate) fn is_same_slicer(old: &Workbook, new: &Workbook, slicer: &Slicer) -> bool {
    let (Some(one), Some(two)) = (old.slicer_cache(&slicer.cache), new.slicer_cache(&slicer.cache)) else { return false };
    if !Arc::ptr_eq(one, two) {
        return false;
    }
    match &two.source {
        SlicerSource::Table { table, .. } => new.sheets().any(|sheet| {
            let Some(known) = sheet.tables.iter().find(|known| known.id == *table) else { return false };
            old.is_same_sheet(new, sheet.id)
                || old
                    .sheet(sheet.id)
                    .is_some_and(|old| Arc::ptr_eq(&old.tables, &sheet.tables) && old.cells.is_same_in(&sheet.cells, known.range))
        }),
        SlicerSource::Pivot { cache, .. } => {
            let records = |workbook: &Workbook| workbook.pivot_cache(*cache).map(Arc::as_ptr);
            let is_same = |id| match (old.sheet(id), new.sheet(id)) {
                (Some(one), Some(two)) => Arc::ptr_eq(&one.pivots, &two.pivots),
                _ => false,
            };
            old.sheets().len() == new.sheets().len()
                && records(old) == records(new)
                && new.sheets().all(|sheet| is_same(sheet.id))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawings::{DrawingInput, DrawingLayer};
    use crate::testing::history::Host;
    use ferroui_platform_core::threading::Dispatcher;
    use ferroui_spreadsheet_core::drawing::{Anchor, DrawingContent};
    use ferroui_spreadsheet_core::edit::{Document, Entry, SlicerTarget};
    use ferroui_spreadsheet_core::{CellRef, RangeRef};

    #[test]
    fn a_slicer_scrolls_and_knows_its_parts() {
        let _dispatcher = Dispatcher::unit_test_scope();
        let host = Host::new();
        let mut document = Document::new(Workbook::default(), CalculationEnvironment::default());
        let sheet = document.workbook().active_sheet;
        let done = document.edit("list", |book| {
            for row in 0..41 {
                let (cell, text) = (CellRef::new(row, 0), if row == 0 { "Name".to_owned() } else { format!("Item {row:02}") });
                book.enter(sheet, &[RangeRef::cell(cell)], cell, Entry { text: &text, now: 45000.0 })?;
            }
            let table = RangeRef::new(CellRef::new(0, 0), CellRef::new(40, 0));
            book.create_table(sheet, table, true, None)?;
            let table = book.sheet(sheet).map(|sheet| sheet.tables[0].id).unwrap_or(0);
            let anchor = Anchor::Absolute { x: 0, y: 0, width: 200 * 9525, height: 161 * 9525 };
            book.insert_slicer(sheet, &SlicerTarget::Table { sheet, table, column: 0 }, anchor).map(|_| ())
        });
        done.expect("the slicer is made");
        let mut layer = DrawingLayer::default();
        let workbook = document.workbook().clone();
        let environment = CalculationEnvironment::default();
        let drawing = workbook.sheet(sheet).expect("the worksheet").drawings[0].clone();
        assert!(matches!(drawing.content, DrawingContent::Slicer(_)));
        let mut paint = |view: Option<SlicerView>| {
            if let Some(view) = view {
                layer.set_slicer_view(sheet, drawing.id, view);
            }
            let input = DrawingInput { workbook: &workbook, environment: &environment, sheet };
            let painted = layer.paint(host.cache(), input, &drawing, Size::new(200.0, 161.0));
            painted.slicer.clone().expect("a slicer")
        };
        // 25.33 pixels for a button and a gap of 3.
        let painted = paint(None);
        assert_eq!((painted.items.len(), painted.row_count, painted.shown_rows, painted.last_row()), (40, 40, 4, 36));
        let center = painted.button(1).expect("the second button").center();
        assert_eq!(painted.hit(center), SlicerPart::Item(1));
        assert_eq!((painted.hit(Point::new(20.0, 10.0)), painted.button(30)), (SlicerPart::Frame, None));
        let clear = painted.header_button(SlicerPart::Clear).expect("a button in the header").center();
        assert_eq!(painted.hit(clear), SlicerPart::Clear);
        assert_eq!(painted.hit(Point::new(190.0, 150.0)), SlicerPart::Below);
        // The thumb goes to the end, and a row is brought into view from there.
        assert_eq!((painted.row_after(0, 1_000.0), painted.row_after(5, -1_000.0)), (36, 0));
        let scrolled = paint(Some(SlicerView { first_row: Some(99), ..SlicerView::default() }));
        assert_eq!((scrolled.first_row, scrolled.hit(center)), (36, SlicerPart::Item(37)));
        assert_eq!((scrolled.row_showing(38), scrolled.row_showing(10)), (36, 10));
        assert_eq!(scrolled.hit(Point::new(190.0, 40.0)), SlicerPart::Above);
        assert!((scrolled.width_for(scrolled.button_size().width) - 200.0).abs() < 1e-9);
    }

    #[test]
    fn every_style_has_colors() {
        let workbook = Workbook::default();
        let of = |style: &str| SlicerColors::of(&workbook, Some(style));
        let all: Vec<SlicerColors> = slicer_styles().map(|style| of(&style)).collect();
        assert_eq!(all.len(), 14);
        assert!(all.iter().enumerate().all(|(at, one)| !all[at + 1..].contains(one)));
        assert_eq!(SlicerColors::of(&workbook, None), of("SlicerStyleLight1"));
        assert_eq!(of("Mine"), of("SlicerStyleLight1"));
    }
}
