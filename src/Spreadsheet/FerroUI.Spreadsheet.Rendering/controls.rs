//! Form controls: check boxes, lists, scroll bars and others above the cells.

use crate::cache::{run_style, Cache};
use crate::canvas::{Canvas, SceneCanvas};
use crate::shapes::Outline;
use crate::slicers::{draw_box, pen};
use crate::text::reads_from_right;
use ferroui_document_text::{FontSlot, LineOptions, ParagraphSource, Run, RunContent};
use ferroui_drawingml::drawing::Scene;
use ferroui_geometry::{Point, Rect, Size};
use ferroui_spreadsheet_core::control::{CheckState, ControlKind, ControlValue, FormControl};
use ferroui_spreadsheet_core::style::Font;
use std::sync::Arc;

/// The side of the box of a check box, the width of a scroll bar and the height of an item, in pixels.
const BOX: f64 = 13.0;
const BAR: f64 = 17.0;
const ITEM: f64 = 16.0;
/// Where the caption of a group box begins.
const CAPTION: f64 = 9.0;

const WHITE: u32 = 0xFFFF_FFFF;
const TEXT: u32 = 0xFF00_0000;
const LINE: u32 = 0xFF7A_7A7A;
const FAINT_LINE: u32 = 0xFFDC_DCDC;
const DEEP_LINE: u32 = 0xFF69_6969;
const FACE: u32 = 0xFFF0_F0F0;
const BUTTON: u32 = 0xFFE1_E1E1;
const BUTTON_LINE: u32 = 0xFFAD_ADAD;
const PRESSED: u32 = 0xFFCC_E4F7;
const PRESSED_LINE: u32 = 0xFF00_5499;
const THUMB: u32 = 0xFFCD_CDCD;
const SIGN: u32 = 0xFF60_6060;
const PALE_SIGN: u32 = 0xFFBF_BFBF;
const CHOSEN: u32 = 0xFF00_78D7;

/// A place in a form control.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ControlPart {
    /// The control as a whole.
    Body,
    /// The buttons of a scroll bar or a spin button: for a smaller number and for a larger one.
    Less,
    More,
    /// The track of a scroll bar before its thumb, the thumb, and the track after it.
    Before,
    Thumb,
    After,
    /// An item of a list, by its place.
    Item(u32),
}

/// What a form control shows that is not in the workbook.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControlView {
    /// The item at the top of a list, where it was scrolled.
    pub first_item: Option<u32>,
    /// What the pointer holds.
    pub pressed: Option<ControlPart>,
    /// The list of a drop-down is open.
    pub is_open: bool,
}

/// The thumb of a scroll bar on its track.
#[derive(Clone, Copy, Debug)]
struct Track {
    /// The length of the track that the thumb does not take.
    room: f64,
    is_horizontal: bool,
}

/// A form control as it was drawn. Places are in pixels at 100 %, from its upper left corner.
pub struct PaintedControl {
    pub control: Arc<FormControl>,
    pub value: ControlValue,
    pub view: ControlView,
    /// The item at the top of a list, and how many are seen as a whole.
    pub first_item: u32,
    pub shown_items: u32,
    parts: Vec<(ControlPart, Rect)>,
    track: Option<Track>,
}

impl PaintedControl {
    /// What is at a point: the part in front.
    pub fn hit(&self, at: Point) -> ControlPart {
        self.parts.iter().find(|(_, area)| area.contains(at)).map_or(ControlPart::Body, |(part, _)| *part)
    }

    pub fn place_of(&self, part: ControlPart) -> Option<Rect> {
        self.parts.iter().find(|(known, _)| *known == part).map(|(_, area)| *area)
    }

    /// The last item that can be at the top of a list.
    pub fn last_first_item(&self) -> u32 {
        (self.value.items.len() as u32).saturating_sub(self.shown_items.max(1))
    }

    /// The item at the top with which another one is seen.
    pub fn first_item_showing(&self, item: u32) -> u32 {
        self.first_item.clamp((item + 1).saturating_sub(self.shown_items.max(1)), item)
    }

    /// How much the number of the scroll bar changes when its thumb is moved by some pixels: the
    /// value of a control, or the first item of a list.
    pub fn moved_by(&self, across: f64, down: f64) -> f64 {
        let Some(track) = self.track else { return 0.0 };
        let moved = if track.is_horizontal { across } else { down };
        moved / track.room.max(1.0) * self.span()
    }

    fn span(&self) -> f64 {
        if self.control.kind.has_items() {
            return f64::from(self.last_first_item());
        }
        f64::from(self.control.maximum.saturating_sub(self.control.minimum))
    }
}

/// What is drawn, and where its parts are.
struct Painting<'a> {
    cache: &'a Cache,
    canvas: SceneCanvas<'a>,
    font: Font,
    /// The size of the font in pixels, and its color.
    size: f64,
    ink: u32,
    view: ControlView,
    parts: Vec<(ControlPart, Rect)>,
    track: Option<Track>,
}

/// Lays out a form control and draws it at 100 %.
pub(crate) fn paint(
    cache: &Cache,
    control: &Arc<FormControl>,
    value: ControlValue,
    view: ControlView,
    size: Size,
) -> (Scene, PaintedControl) {
    let mut painting = Painting {
        cache,
        canvas: SceneCanvas::new(&*cache.render),
        size: control.font.size.0.clamp(1.0, 409.0) * crate::layout::PIXELS_PER_POINT,
        font: control.font.clone(),
        ink: cache.color(control.font.color, TEXT),
        view,
        parts: Vec::new(),
        track: None,
    };
    let whole = Rect::new(0.0, 0.0, size.width.round(), size.height.round());
    let (mut first_item, mut shown_items) = (0, 0);
    match control.kind {
        ControlKind::Button => painting.button(whole, &value),
        ControlKind::CheckBox | ControlKind::OptionButton => painting.choice(whole, control, &value),
        ControlKind::Label => painting.text(&value.text, whole, (0.0, 0.0)),
        ControlKind::GroupBox => painting.group(whole, control, &value),
        ControlKind::ListBox => (first_item, shown_items) = painting.list(whole, control, &value),
        ControlKind::DropDown => painting.drop_down(whole, control, &value),
        ControlKind::SpinButton => painting.spinner(whole, control),
        ControlKind::ScrollBar => {
            let span = f64::from(control.maximum.saturating_sub(control.minimum));
            let share = f64::from(control.page.max(1)) / (span + f64::from(control.page.max(1)));
            let at = f64::from(value.value.saturating_sub(control.minimum)) / span.max(1.0);
            painting.scroll_bar(whole, control.is_horizontal, (span > 0.0).then_some((at, share)));
        }
    }
    let Painting { canvas, parts, track, .. } = painting;
    let painted = PaintedControl { control: control.clone(), value, view, first_item, shown_items, parts, track };
    (canvas.finish(), painted)
}

impl Painting<'_> {
    /// Draws a text in lines that fit, at a part of the room that is left across and down.
    fn text(&mut self, text: &str, area: Rect, (across, down): (f64, f64)) {
        if area.width <= 0.0 || area.height <= 0.0 {
            return;
        }
        let size = self.size;
        let style = self.cache.context.style(&run_style(&self.font, size));
        let face = style.face(FontSlot::Ascii).clone();
        let height = ((face.ascent + face.descent) * size).ceil();
        let context = &self.cache.context;
        let mut lines = Vec::new();
        for text in text.lines() {
            let units: Vec<u16> = text.chars().filter(|letter| !letter.is_control()).collect::<String>().encode_utf16().collect();
            let runs = [Run { length: units.len(), style: style.clone(), content: RunContent::Text }];
            let mut source = ParagraphSource::new(&units, &runs, style.clone());
            source.right_to_left = reads_from_right(text);
            if units.is_empty() {
                lines.push(None);
                continue;
            }
            let paragraph = context.shape(&source);
            for line in paragraph.break_lines(context, &LineOptions::new(area.width.max(1.0))) {
                let left = line.available - line.offset - line.width;
                let own = if source.right_to_left { left } else { line.offset };
                let runs: Vec<_> =
                    paragraph.visual_runs(&line).filter_map(|run| Some((run.x - own, run.glyph_run(0.0)?))).collect();
                lines.push(Some((line.width, runs)));
            }
        }
        let brush = self.cache.brush(self.ink);
        self.canvas.push_clip(area);
        // The first line stays when there is no room for all.
        let mut y = area.y + ((area.height - height * lines.len() as f64) * down).max(0.0);
        for line in lines {
            if let Some((width, runs)) = line {
                let left = area.x + ((area.width - width) * across).max(0.0);
                let baseline = (y + face.ascent * size).round();
                for (x, shaped) in runs {
                    let glyphs: Vec<_> = shaped.glyph_list().into_iter().collect();
                    let origin = Point::new(left + x, baseline);
                    self.canvas.glyphs(&brush, shaped.glyph_typeface(), shaped.font_rendering_em_size(), origin, &glyphs);
                }
            }
            y += height;
            if y > area.bottom() {
                break;
            }
        }
        self.canvas.pop();
    }

    fn is_pressed(&self, part: ControlPart) -> bool {
        self.view.pressed == Some(part)
    }

    /// A small triangle, whose tip shows to one of the four sides.
    fn arrow(&mut self, area: Rect, (right, down): (f64, f64), is_usable: bool) {
        let center = area.center();
        let at = |along: f64, beside: f64| (center.x + right * along + down * beside, center.y + down * along + right * beside);
        let outline = Outline::new(&*self.cache.render).polygon(&[at(2.0, 0.0), at(-2.0, -3.5), at(-2.0, 3.5)]).finish();
        self.canvas.geometry(Some(&self.cache.brush(if is_usable { SIGN } else { PALE_SIGN })), None, &outline);
    }

    /// Lines at the edges of a deep area: dark above and at the left.
    fn depth(&mut self, area: Rect) {
        let (dark, light) = (self.cache.brush(DEEP_LINE), self.cache.brush(WHITE));
        self.canvas.fill(&light, Rect::new(area.x, area.bottom() - 1.0, area.width, 1.0));
        self.canvas.fill(&light, Rect::new(area.right() - 1.0, area.y, 1.0, area.height));
        self.canvas.fill(&dark, Rect::new(area.x, area.y, area.width, 1.0));
        self.canvas.fill(&dark, Rect::new(area.x, area.y, 1.0, area.height));
    }

    fn face(&mut self, part: ControlPart, area: Rect) {
        let (ground, line) = if self.is_pressed(part) { (PRESSED, PRESSED_LINE) } else { (BUTTON, BUTTON_LINE) };
        draw_box(self.cache, &mut self.canvas, area, ground, line);
    }

    fn button(&mut self, whole: Rect, value: &ControlValue) {
        self.face(ControlPart::Body, whole);
        self.text(&value.text, whole.deflate(3.0), (0.5, 0.5));
    }

    fn choice(&mut self, whole: Rect, control: &FormControl, value: &ControlValue) {
        let side = BOX.min(whole.height).min(whole.width);
        let area = Rect::new(3.0, ((whole.height - side) / 2.0).round(), side, side);
        let center = area.center();
        let ground = if self.is_pressed(ControlPart::Body) { PRESSED } else { WHITE };
        let render = &*self.cache.render;
        let line = if control.has_depth { DEEP_LINE } else { LINE };
        if control.kind == ControlKind::OptionButton {
            let circle = Outline::new(render).circle(center.x, center.y, side / 2.0 - 0.5).finish();
            self.canvas.geometry(Some(&self.cache.brush(ground)), Some(&pen(line, 1.0)), &circle);
            if value.state == CheckState::On {
                let dot = Outline::new(render).circle(center.x, center.y, side * 0.23).finish();
                self.canvas.geometry(Some(&self.cache.brush(TEXT)), None, &dot);
            }
        } else {
            draw_box(self.cache, &mut self.canvas, area, ground, line);
            if control.has_depth {
                self.depth(area);
            }
            match value.state {
                CheckState::Off => {}
                CheckState::On => {
                    let at = |x: f64, y: f64| (area.x + side * x, area.y + side * y);
                    let mark = Outline::new(render).line(&[at(0.22, 0.52), at(0.42, 0.72), at(0.8, 0.27)]).finish();
                    self.canvas.geometry(None, Some(&pen(TEXT, 1.7)), &mark);
                }
                CheckState::Mixed => self.canvas.fill(&self.cache.brush(SIGN), area.deflate(3.0)),
            }
        }
        let text = Rect::new(area.right() + 4.0, 0.0, whole.width - area.right() - 4.0, whole.height);
        self.text(&value.text, text, (0.0, 0.5));
    }

    fn group(&mut self, whole: Rect, control: &FormControl, value: &ControlValue) {
        let size = self.size;
        let units: Vec<u16> = value.text.encode_utf16().collect();
        let style = self.cache.context.style(&run_style(&self.font, size));
        let runs = [Run { length: units.len(), style: style.clone(), content: RunContent::Text }];
        let lines = self.cache.context.shape(&ParagraphSource::new(&units, &runs, style));
        let lines = lines.break_lines(&self.cache.context, &LineOptions::new(1e7));
        let width = if units.is_empty() { 0.0 } else { lines.first().map_or(0.0, |line| line.width.ceil()) };
        let width = width.min((whole.width - 2.0 * CAPTION).max(0.0));
        let top = if units.is_empty() { 0.0 } else { 7.0 };
        let brush = self.cache.brush(if control.has_depth { LINE } else { FAINT_LINE });
        let (left, right) = (CAPTION - 2.0, CAPTION + width + 2.0);
        if width > 0.0 {
            self.canvas.fill(&brush, Rect::new(0.0, top, left, 1.0));
            self.canvas.fill(&brush, Rect::new(right, top, (whole.width - right).max(0.0), 1.0));
        } else {
            self.canvas.fill(&brush, Rect::new(0.0, top, whole.width, 1.0));
        }
        let height = (whole.height - top).max(1.0);
        self.canvas.fill(&brush, Rect::new(0.0, top, 1.0, height));
        self.canvas.fill(&brush, Rect::new(whole.width - 1.0, top, 1.0, height));
        self.canvas.fill(&brush, Rect::new(0.0, whole.height - 1.0, whole.width, 1.0));
        let caption = Rect::new(CAPTION, 0.0, width + 1.0, 16.0);
        self.text(&value.text, caption, (0.0, 0.0));
    }

    fn list(&mut self, whole: Rect, control: &FormControl, value: &ControlValue) -> (u32, u32) {
        draw_box(self.cache, &mut self.canvas, whole, WHITE, LINE);
        if control.has_depth {
            self.depth(whole);
        }
        let inner = whole.deflate(1.0);
        let (count, shown) = (value.items.len() as u32, (inner.height / ITEM).floor().max(0.0) as u32);
        let last = count.saturating_sub(shown.max(1));
        let first = self.view.first_item.unwrap_or(control.first_item).min(last);
        let bar = if inner.width > 2.0 * BAR { BAR } else { 0.0 };
        let text = Rect::new(inner.x, inner.y, inner.width - bar, inner.height);
        self.canvas.push_clip(text);
        for (row, index) in (first..count).take(shown as usize + 1).enumerate() {
            let y = inner.y + row as f64 * ITEM;
            let area = Rect::new(text.x, y, text.width, ITEM.min(inner.bottom() - y));
            if area.height <= 0.0 {
                break;
            }
            let is_chosen = value.selected.contains(&index);
            if is_chosen {
                self.canvas.fill(&self.cache.brush(CHOSEN), area);
            }
            let label = Rect::new(area.x + 3.0, y, (area.width - 4.0).max(0.0), ITEM);
            self.line(&value.items[index as usize], if is_chosen { WHITE } else { self.ink }, label);
            self.parts.push((ControlPart::Item(index), area));
        }
        self.canvas.pop();
        if bar > 0.0 {
            let area = Rect::new(inner.right() - bar, inner.y, bar, inner.height);
            let share = f64::from(shown.max(1)) / f64::from(count.max(1));
            self.scroll_bar(area, false, (last > 0).then(|| (f64::from(first) / f64::from(last), share)));
        }
        (first, shown)
    }

    /// One line of text in the middle of an area.
    fn line(&mut self, text: &str, color: u32, area: Rect) {
        crate::slicers::draw_text(self.cache, &mut self.canvas, text, (&self.font, self.size), color, area);
    }

    fn drop_down(&mut self, whole: Rect, control: &FormControl, value: &ControlValue) {
        draw_box(self.cache, &mut self.canvas, whole, WHITE, LINE);
        if control.has_depth {
            self.depth(whole);
        }
        let bar = BAR.min(whole.width / 2.0);
        let button = Rect::new(whole.width - bar - 1.0, 1.0, bar, (whole.height - 2.0).max(0.0));
        let chosen = value.selected.first().and_then(|index| value.items.get(*index as usize));
        if let Some(text) = chosen {
            self.line(text, self.ink, Rect::new(4.0, 1.0, (button.x - 5.0).max(0.0), button.height));
        }
        let is_down = self.view.is_open || self.is_pressed(ControlPart::Body);
        let (ground, line) = if is_down { (PRESSED, PRESSED_LINE) } else { (BUTTON, BUTTON_LINE) };
        draw_box(self.cache, &mut self.canvas, button, ground, line);
        self.arrow(button, (0.0, 1.0), true);
    }

    fn spinner(&mut self, whole: Rect, control: &FormControl) {
        let half = (whole.height / 2.0).floor();
        let above = Rect::new(0.0, 0.0, whole.width, half);
        let below = Rect::new(0.0, half, whole.width, whole.height - half);
        let is_usable = control.maximum > control.minimum;
        for (part, area, down) in [(ControlPart::More, above, -1.0), (ControlPart::Less, below, 1.0)] {
            self.face(part, area);
            self.arrow(area, (0.0, down), is_usable);
            self.parts.push((part, area));
        }
    }

    /// A scroll bar. `thumb` is where its thumb is and how much of the track that takes; `None` where
    /// there is nothing to scroll.
    fn scroll_bar(&mut self, area: Rect, is_horizontal: bool, thumb: Option<(f64, f64)>) {
        self.canvas.fill(&self.cache.brush(FACE), area);
        let (length, width) = if is_horizontal { (area.width, area.height) } else { (area.height, area.width) };
        let button = BAR.max(width.min(BAR)).min(length / 2.0);
        let part_of = |from: f64, to: f64| {
            if is_horizontal {
                Rect::new(area.x + from, area.y, (to - from).max(0.0), area.height)
            } else {
                Rect::new(area.x, area.y + from, area.width, (to - from).max(0.0))
            }
        };
        let (right, down) = if is_horizontal { (1.0, 0.0) } else { (0.0, 1.0) };
        for (part, place, way) in
            [(ControlPart::Less, part_of(0.0, button), -1.0), (ControlPart::More, part_of(length - button, length), 1.0)]
        {
            if self.is_pressed(part) {
                self.canvas.fill(&self.cache.brush(SIGN), place);
                let center = place.center();
                let at = |along: f64, beside: f64| {
                    (center.x + right * way * along + down * beside, center.y + down * way * along + right * beside)
                };
                let outline = Outline::new(&*self.cache.render).polygon(&[at(2.0, 0.0), at(-2.0, -3.5), at(-2.0, 3.5)]).finish();
                self.canvas.geometry(Some(&self.cache.brush(WHITE)), None, &outline);
            } else {
                self.arrow(place, (right * way, down * way), thumb.is_some());
            }
            self.parts.push((part, place));
        }
        let Some((at, share)) = thumb else { return };
        let room = length - 2.0 * button;
        let size = (room * share).max(10.0).min(room);
        if room < 10.0 {
            return;
        }
        let start = (button + (room - size) * at.clamp(0.0, 1.0)).round();
        let place = part_of(start, start + size);
        let color = if self.is_pressed(ControlPart::Thumb) { SIGN } else { THUMB };
        self.canvas.fill(&self.cache.brush(color), place);
        self.parts.push((ControlPart::Thumb, place));
        self.parts.push((ControlPart::Before, part_of(button, start)));
        self.parts.push((ControlPart::After, part_of(start + size, length - button)));
        self.track = Some(Track { room: room - size, is_horizontal });
    }
}
