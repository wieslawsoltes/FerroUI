//! What cells show, and where in the cell it is.

use super::marks::{filter_button, EXPAND_ROOM};
use super::{PaintOptions, SheetPainter, Slot, Tile, NONE};
use crate::cache::Appearance;
use crate::canvas::Canvas;
use crate::text::{reads_from_right, Glyphs, Side, TextOptions};
use ferroui_geometry::{Matrix, Rect};
use ferroui_spreadsheet_core::address::{CellRef, RangeRef, MAX_COLUMNS};
use ferroui_spreadsheet_core::number_format::{format_general, FormatColor};
use ferroui_spreadsheet_core::page::PrintErrors;
use ferroui_spreadsheet_core::pivot::PivotButton;
use ferroui_spreadsheet_core::style::{HorizontalAlignment as Horizontal, ReadingOrder, VerticalAlignment as Vertical};
use ferroui_spreadsheet_core::{CellView, Color, TextRun, ValueView};

/// The texts of a tile, sorted by what they are clipped to.
#[derive(Default)]
pub(super) struct Texts {
    free: Glyphs,
    cut: Vec<(Rect, Glyphs)>,
    /// Texts that are turned or made smaller, with the clip before the transform.
    turned: Vec<(Option<Rect>, Matrix, Glyphs)>,
    /// Pieces of grid lines that a text runs over.
    paper: Vec<Rect>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Text,
    Number,
    /// Logical values and errors.
    Centered,
}

/// What a cell shows.
struct Shown<'a> {
    text: String,
    runs: Option<&'a [TextRun]>,
    color: u32,
    kind: Kind,
    /// Where a character is repeated until the cell is full.
    fill: Option<(usize, char)>,
    /// The number, where the text may have fewer digits.
    general: Option<f64>,
    is_overflow: bool,
}

impl Texts {
    /// The glyphs with a clip. Cells below each other have the same one in most cases.
    fn clipped(&mut self, clip: Rect) -> &mut Glyphs {
        let at = self.cut.iter().rposition(|(known, _)| *known == clip).unwrap_or_else(|| {
            self.cut.push((clip, Glyphs::default()));
            self.cut.len() - 1
        });
        &mut self.cut[at].1
    }

    /// Hides the grid lines that texts run over.
    pub fn draw_paper(&self, tile: &Tile<'_>, canvas: &mut dyn Canvas) {
        if self.paper.is_empty() || !tile.painter.options.grid_lines {
            return;
        }
        let brush = tile.painter.cache.brush(tile.painter.cache.colors().paper);
        for area in &self.paper {
            canvas.fill(&brush, *area);
        }
    }

    pub fn draw(&self, tile: &Tile<'_>, canvas: &mut dyn Canvas) {
        let cache = tile.painter.cache;
        self.free.draw(cache, canvas);
        for (clip, glyphs) in self.cut.iter().filter(|(_, glyphs)| !glyphs.is_empty()) {
            canvas.push_clip(*clip);
            glyphs.draw(cache, canvas);
            canvas.pop();
        }
        for (clip, matrix, glyphs) in &self.turned {
            if let Some(clip) = clip {
                canvas.push_clip(*clip);
            }
            canvas.push_transform(*matrix);
            glyphs.draw(cache, canvas);
            canvas.pop();
            if clip.is_some() {
                canvas.pop();
            }
        }
    }
}

/// The distances inside of a cell, in device pixels.
#[derive(Clone, Copy)]
struct Margins {
    /// At the left of the text, and at its right beside the grid line.
    pad: i64,
    grid: i64,
    /// One step of the indent.
    step: f64,
}

impl SheetPainter<'_> {
    fn margins(&self) -> Margins {
        let scale = &self.layout.scale;
        Margins {
            pad: (2.0 * scale.pixels()).round() as i64,
            grid: self.line(),
            step: (scale.digit_width + 2.0) * scale.pixels(),
        }
    }

    fn format_color(&self, color: FormatColor) -> u32 {
        if self.cache.is_black_and_white {
            return self.cache.colors().ink;
        }
        match color {
            FormatColor::Black => 0xFF00_0000,
            FormatColor::Blue => 0xFF00_00FF,
            FormatColor::Cyan => 0xFF00_FFFF,
            FormatColor::Green => 0xFF00_FF00,
            FormatColor::Magenta => 0xFFFF_00FF,
            FormatColor::Red => 0xFFFF_0000,
            FormatColor::White => 0xFFFF_FFFF,
            FormatColor::Yellow => 0xFFFF_FF00,
            FormatColor::Indexed(index) => {
                let color = Color::Indexed { index: index.saturating_add(7), tint: Default::default() };
                self.cache.color(color, self.cache.colors().ink)
            }
        }
    }

    /// The text of a cell as long as its format makes it.
    fn shown<'v>(&self, cell: CellRef, view: &CellView<'v>, look: &Appearance) -> Option<Shown<'v>> {
        let PaintOptions { formulas, .. } = self.options;
        let plain = |text: String, kind: Kind| Shown {
            text,
            runs: None,
            color: look.color,
            kind,
            fill: None,
            general: None,
            is_overflow: false,
        };
        if let Some(formula) = view.formula.filter(|_| formulas) {
            return Some(plain(format!("={}", formula.text(cell)), Kind::Text));
        }
        let kind = match view.value {
            ValueView::Empty => return None,
            ValueView::Number(number) if number == 0.0 && !self.sheet.view.show_zeros => return None,
            ValueView::Number(_) => Kind::Number,
            ValueView::Text(_) => Kind::Text,
            ValueView::Boolean(_) | ValueView::Error(_) => Kind::Centered,
        };
        if matches!(view.value, ValueView::Error(_)) && self.options.errors != PrintErrors::Displayed {
            let text = match self.options.errors {
                PrintErrors::Dash => "--",
                PrintErrors::NotAvailable => "#N/A",
                PrintErrors::Blank | PrintErrors::Displayed => return None,
            };
            return Some(plain(text.to_owned(), kind));
        }
        let is_general = look.format.code() == "General";
        match view.value {
            ValueView::Text(text) if is_general => {
                let mut shown = plain(text.to_string(), kind);
                shown.runs = view.runs.map(|runs| &**runs);
                return Some(shown);
            }
            ValueView::Number(number) if is_general => {
                let mut shown = plain(format_general(number, 11), kind);
                shown.general = Some(number);
                return Some(shown);
            }
            _ => {}
        }
        let formatted = look.format.format(&view.value.to_value(), self.workbook.dates);
        let mut shown = plain(formatted.text, kind);
        if let Some(color) = formatted.color {
            shown.color = self.format_color(color);
        }
        // The parts of a text stay only where the format does not add to it.
        if matches!(view.value, ValueView::Text(text) if **text == *shown.text) {
            shown.runs = view.runs.map(|runs| &**runs);
        }
        shown.fill = formatted.fill;
        shown.is_overflow = formatted.is_overflow;
        Some(shown)
    }

    /// Makes the text of a number as short as its room wants: fewer digits where the format is
    /// General, and `#` where that is not enough.
    fn fit_number(&self, shown: &mut Shown<'_>, look: &Appearance, room: f64) {
        let font = &look.font;
        let width = |text: &str| match self.cache.plain_width(font, text) {
            Some(width) => width,
            None => self.cache.text(text, look, shown.color, TextOptions::default()).width(),
        };
        // A hair of a pixel more than the room is not seen.
        let room = room + self.cache.unit() * 0.5;
        if !shown.is_overflow {
            let own = width(&shown.text);
            if let Some((at, character)) = shown.fill {
                let mut buffer = [0; 4];
                let filler = character.encode_utf8(&mut buffer);
                let count = ((room - own) / width(filler).max(0.1)).floor().clamp(0.0, 1000.0) as usize;
                shown.text.insert_str(at.min(shown.text.len()), &filler.repeat(count));
            }
            if own <= room {
                return;
            }
            if let Some(number) = shown.general {
                let digit = width("0").max(0.1);
                let most = ((room / digit) as usize + 2).min(10);
                for digits in (1..=most).rev() {
                    let text = format_general(number, digits);
                    if width(&text) <= room {
                        shown.text = text;
                        return;
                    }
                }
            }
        }
        let count = (room / width("#").max(0.1)).floor().clamp(0.0, 1000.0) as usize;
        shown.text = "#".repeat(count.max(1));
        shown.fill = None;
    }

    /// The sides of a text that has no alignment of its own.
    fn side(&self, shown: &Shown<'_>, look: &Appearance) -> Side {
        let is_mirrored = self.layout.is_mirrored;
        let reads_right = |text: &str| match look.alignment.reading_order {
            ReadingOrder::Context => is_mirrored || reads_from_right(text),
            ReadingOrder::LeftToRight => false,
            ReadingOrder::RightToLeft => true,
        };
        match look.alignment.horizontal {
            Horizontal::Left | Horizontal::Fill | Horizontal::Justify => Side::Left,
            Horizontal::Right => Side::Right,
            Horizontal::Center | Horizontal::CenterAcrossSelection | Horizontal::Distributed => Side::Center,
            Horizontal::General if look.alignment.is_stacked => Side::Center,
            Horizontal::General => match shown.kind {
                Kind::Centered => Side::Center,
                Kind::Text if reads_right(&shown.text) => Side::Right,
                Kind::Text => Side::Left,
                Kind::Number if is_mirrored => Side::Left,
                Kind::Number => Side::Right,
            },
        }
    }

    /// Whether the text of a cell is broken into lines.
    pub(crate) fn wraps(look: &Appearance) -> bool {
        let alignment = &look.alignment;
        alignment.wrap
            || matches!(alignment.horizontal, Horizontal::Justify | Horizontal::Distributed)
            || matches!(alignment.vertical, Vertical::Justify | Vertical::Distributed)
    }

    fn options_of<'v>(&self, shown: &Shown<'v>, look: &Appearance, width: f64) -> TextOptions<'v> {
        let alignment = &look.alignment;
        TextOptions {
            runs: shown.runs,
            width: (Self::wraps(look) && shown.kind != Kind::Number && !alignment.is_stacked).then_some(width.max(1.0)),
            is_justified: matches!(alignment.horizontal, Horizontal::Justify | Horizontal::Distributed),
            justifies_last: alignment.horizontal == Horizontal::Distributed && alignment.justify_last_line,
            right_to_left: match alignment.reading_order {
                ReadingOrder::Context => None,
                order => Some(order == ReadingOrder::RightToLeft),
            },
            is_stacked: alignment.is_stacked,
        }
    }

    /// The room that the icon of a conditional format and the button of an item of a pivot table take
    /// at the left of a cell, in device pixels.
    pub(super) fn icon_room(&self, slot: &Slot) -> i64 {
        let has_icon = slot.conditional.as_ref().is_some_and(|look| look.icon.is_some());
        let icon = if has_icon { i64::from(slot.look.font.line) } else { 0 };
        let button = if slot.expand.is_some() { (EXPAND_ROOM * self.layout.scale.pixels()).round() as i64 } else { 0 };
        icon + button
    }

    /// The room that the button of a filter takes at the right of a cell.
    fn button_room(&self, cell: CellRef) -> i64 {
        let is_header = |range: RangeRef| range.start.row == cell.row && range.contains(cell);
        let is_pivot_button =
            |button: Option<PivotButton>| matches!(button, Some(PivotButton::Filter { .. } | PivotButton::Page(_)));
        let has_button = self.sheet.filters().any(|filter| is_header(filter.range))
            || self.sheet.pivots.iter().any(|table| table.contains(cell) && is_pivot_button(table.button_at(cell)));
        if has_button {
            let [left, _, right, _] = filter_button(self.layout, cell);
            (right - left).max((17.0 * self.layout.scale.pixels()).round() as i64)
        } else {
            0
        }
    }

    /// The room that a cell needs for its text, in device pixels: the width with the margins and
    /// the height. `width` is the one of the cell, for a text that is broken into lines. A merged
    /// cell needs nothing, as in Excel.
    fn needed(&self, cell: CellRef, view: &CellView<'_>, width: i64) -> Option<(i64, i64)> {
        if self.sheet.merge_at(cell).is_some() {
            return None;
        }
        let slot = self.slot_alone(cell);
        let look = &slot.look;
        let Some(shown) = self.shown(cell, view, look) else {
            // A large font makes a row higher before there is a text.
            return Some((0, i64::from(look.font.line)));
        };
        let margins = self.margins();
        let unit = self.cache.unit();
        let indent = f64::from(look.alignment.indent) * margins.step;
        let inner = (width - 2 * margins.pad - margins.grid) as f64 - indent;
        let text = self.cache.text(&shown.text, look, shown.color, self.options_of(&shown, look, inner * unit));
        let (mut across, mut down) = (text.width() / unit, f64::from(text.height()));
        let angle = f64::from(look.alignment.rotation).to_radians().abs();
        if angle > 0.0 && !look.alignment.is_stacked {
            (across, down) = (across * angle.cos() + down * angle.sin(), across * angle.sin() + down * angle.cos());
        }
        let rooms = self.icon_room(&slot) + self.button_room(cell);
        let across = across + indent + (2 * margins.pad + margins.grid + rooms) as f64;
        Some((across.ceil() as i64, down.ceil() as i64))
    }

    /// The height in points that a row takes from its texts. `None` keeps the default height.
    pub fn fitted_height(&self, row: u32) -> Option<f64> {
        let mut height = 0;
        self.sheet.cells.for_each_by_row(RangeRef::rows(row, row), |cell, view| {
            let width = i64::from(self.layout.columns.size(cell.column));
            if let Some((_, needed)) = self.needed(cell, &view, width) {
                height = height.max(needed);
            }
        });
        (height > 0).then(|| height as f64 / self.layout.scale.pixels() / crate::layout::PIXELS_PER_POINT)
    }

    /// The width in characters, as a file has it, that a column takes from the texts in `rows`.
    /// `None` where it has none.
    pub fn fitted_width(&self, column: u32, rows: std::ops::RangeInclusive<u32>) -> Option<f64> {
        let mut width = 0;
        let own = i64::from(self.layout.columns.size(column));
        let range = RangeRef::new(CellRef::new(*rows.start(), column), CellRef::new(*rows.end(), column));
        self.sheet.cells.for_each_by_row(range, |cell, view| {
            if let Some((needed, _)) = self.needed(cell, &view, own) {
                width = width.max(needed);
            }
        });
        (width > 0).then(|| self.layout.scale.column_width((width as f64 / self.layout.scale.pixels()).ceil()))
    }
}

/// Where a text may be: pixels of the worksheet, the margins not taken off.
#[derive(Clone, Copy)]
struct Room {
    area: [i64; 4],
    /// The text may go on over the cells beside it.
    flows: bool,
}

impl Tile<'_> {
    /// Lays out the texts that are seen in the tile.
    pub(super) fn texts(&self) -> Texts {
        let mut texts = Texts::default();
        let sheet = self.painter.sheet;
        let (first, last) = (self.range.start.column, self.range.end.column);
        let own = self.own_columns();
        for row in self.own_rows() {
            let index = self.rows[row];
            let (mut from, mut to) = (None, None);
            sheet.cells.for_each_by_row(RangeRef::new(CellRef::new(index, first), CellRef::new(index, last)), |cell, view| {
                if view.value.is_empty() && view.formula.is_none() {
                    return;
                }
                from.get_or_insert(cell.column);
                to = Some(cell.column);
                let Ok(at) = self.columns[own.clone()].binary_search(&cell.column) else { return };
                let slot = self.slot(row, at + 1);
                if slot.merge.is_none() {
                    let area = self.cell_pixels(row, at + 1);
                    self.add_text(&mut texts, cell, &view, slot, Room { area, flows: true });
                }
            });
            // The texts of the nearest cells at both sides may reach into the tile.
            let beside =
                [(CellRef::new(index, first), false, from == Some(first)), (CellRef::new(index, last), true, to == Some(last))];
            for (edge, is_to_the_right, is_closed) in beside {
                let Some(cell) = sheet.cells.next_in_row(edge, is_to_the_right) else { continue };
                let view = sheet.cells.view(cell);
                let style = self.painter.workbook.styles.get(sheet.style(cell));
                let is_turned = style.alignment.rotation != 0;
                let can_reach =
                    matches!(view.value, ValueView::Text(_)) || style.alignment.horizontal == Horizontal::CenterAcrossSelection;
                if !can_reach || (is_closed && !is_turned) || sheet.merge_at(cell).is_some() {
                    continue;
                }
                let slot = self.painter.slot_alone(cell);
                let area = self.painter.layout.pixels(RangeRef::cell(cell));
                if area[0] < area[2] {
                    self.add_text(&mut texts, cell, &view, &slot, Room { area, flows: true });
                }
            }
        }
        for index in 0..self.merges.len() {
            let (range, slot) = self.merged(index as u16);
            if range.intersects(&self.range) {
                let view = sheet.cells.view(range.start);
                let area = self.painter.layout.pixels(range);
                self.add_text(&mut texts, range.start, &view, slot, Room { area, flows: false });
            }
        }
        texts
    }

    /// The pixels up to which a text may flow from a cell, over the empty cells at one side.
    fn flow_end(&self, cell: CellRef, is_to_the_right: bool) -> i64 {
        let sheet = self.painter.sheet;
        let columns = &self.painter.layout.columns;
        let mut next = sheet.cells.next_in_row(cell, is_to_the_right).map(|cell| cell.column);
        for merge in sheet.merges.iter().filter(|merge| merge.start.row <= cell.row && cell.row <= merge.end.row) {
            if is_to_the_right && merge.start.column > cell.column {
                next = Some(next.map_or(merge.start.column, |next| next.min(merge.start.column)));
            } else if !is_to_the_right && merge.end.column < cell.column {
                next = Some(next.map_or(merge.end.column, |next| next.max(merge.end.column)));
            }
        }
        match (next, is_to_the_right) {
            (Some(column), true) => columns.start(column) - self.grid,
            (Some(column), false) => columns.end_of(column),
            (None, true) => columns.end(),
            (None, false) => 0,
        }
    }

    /// The end of the cells that a text is centered across: the empty ones with the same alignment.
    fn across_end(&self, cell: CellRef, end: i64) -> i64 {
        let (sheet, styles) = (self.painter.sheet, &self.painter.workbook.styles);
        let mut last = cell.column;
        while last + 1 < MAX_COLUMNS {
            let next = CellRef::new(cell.row, last + 1);
            let view = sheet.cells.view(next);
            let is_across = styles.get(sheet.style(next)).alignment.horizontal == Horizontal::CenterAcrossSelection;
            if !view.value.is_empty() || view.formula.is_some() || !is_across {
                break;
            }
            last += 1;
        }
        if last == cell.column {
            end
        } else {
            self.painter.layout.columns.end_of(last)
        }
    }

    fn add_text(&self, texts: &mut Texts, cell: CellRef, view: &CellView<'_>, slot: &Slot, room: Room) {
        let (painter, look) = (self.painter, &slot.look);
        if slot.conditional.as_ref().is_some_and(|look| look.hides_value) {
            return;
        }
        let Some(mut shown) = painter.shown(cell, view, look) else { return };
        if shown.text.is_empty() {
            return;
        }
        let (cache, unit, alignment) = (painter.cache, self.space.unit, &look.alignment);
        let margins = painter.margins();
        let [left, top, mut right, bottom] = room.area;
        if alignment.horizontal == Horizontal::CenterAcrossSelection && room.flows {
            right = self.across_end(cell, right);
        }
        let side = painter.side(&shown, look);
        // The edges of the cell on the canvas, without its grid line, and those of the text.
        let (cell_left, cell_right) = self.space.across(left, right - self.grid);
        let indent = f64::from(alignment.indent) * margins.step * unit;
        let (pad, icon) = (margins.pad as f64 * unit, painter.icon_room(slot) as f64 * unit);
        let (mut inner_left, mut inner_right) = (cell_left + pad + icon, cell_right - pad);
        match alignment.horizontal {
            Horizontal::Distributed => {
                inner_left += indent;
                inner_right -= indent;
            }
            _ if side == Side::Left => inner_left += indent,
            _ if side == Side::Right => inner_right -= indent,
            _ => {}
        }
        if alignment.is_stacked || alignment.rotation != 0 {
            let area = [left, top, right, bottom];
            self.add_turned(texts, &shown, slot, side, area, (inner_left, inner_right));
            return;
        }
        if shown.kind == Kind::Number && !alignment.shrink_to_fit {
            // A number may use the margin at its free side.
            let free = if side == Side::Center { 0.0 } else { pad };
            painter.fit_number(&mut shown, look, inner_right - inner_left + free);
        }
        let inner = inner_right - inner_left;
        let mut text = cache.text(&shown.text, look, shown.color, painter.options_of(&shown, look, inner));
        if alignment.horizontal == Horizontal::Fill && shown.runs.is_none() {
            let count = (inner / text.width().max(unit)).floor().clamp(1.0, 1000.0) as usize;
            if count > 1 {
                shown.text = shown.text.repeat(count);
                text = cache.text(&shown.text, look, shown.color, TextOptions::default());
            }
        }
        let width = text.width();
        let factor = if alignment.shrink_to_fit && !SheetPainter::wraps(look) && width > inner && inner > 0.0 {
            inner / width
        } else {
            1.0
        };

        // Up and down, in device pixels.
        let height = (f64::from(text.height()) * factor).round() as i64;
        let (space, lines) = (bottom - top - height, text.line_count());
        let mut y = match alignment.vertical {
            Vertical::Top | Vertical::Justify | Vertical::Distributed => top,
            Vertical::Center => top + space.div_euclid(2),
            Vertical::Bottom => top + space,
        };
        // Of lines that do not fit, the first ones are seen.
        if space < 0 && lines > 1 {
            y = top;
        }
        let is_stretched = matches!(alignment.vertical, Vertical::Justify | Vertical::Distributed);
        let stretch = if is_stretched && lines > 1 && space > 0 { space as f64 / (lines - 1) as f64 } else { 0.0 };
        let is_cut_down = y < top || y + height > bottom + self.grid;

        // Left and right, on the canvas.
        let side = if shown.kind == Kind::Number && width > inner { Side::Right } else { side };
        let start = match side {
            Side::Left => inner_left,
            Side::Center => inner_left + (inner - width * factor) / 2.0,
            Side::Right => inner_right - width * factor,
        };
        let end = start + width * factor;
        let (mut from, mut to) = (cell_left, cell_right);
        let can_flow = room.flows
            && shown.kind == Kind::Text
            && !SheetPainter::wraps(look)
            && !matches!(alignment.horizontal, Horizontal::Fill | Horizontal::CenterAcrossSelection);
        if can_flow && (start < cell_left || end > cell_right) {
            for is_to_the_right in [false, true] {
                let is_left = is_to_the_right == self.space.is_mirrored;
                if if is_left { start < cell_left } else { end > cell_right } {
                    let limit = self.flow_end(cell, is_to_the_right);
                    let edge = self.space.across(limit, limit).0;
                    if is_left {
                        from = edge
                    } else {
                        to = edge
                    }
                }
            }
        }
        let bounds = self.space.rect(self.space.bounds);
        let (clip_left, clip_right) = (from.max(bounds.x), to.min(bounds.right()));
        if clip_left >= clip_right || end <= clip_left || start >= clip_right {
            return;
        }
        if from < cell_left || to > cell_right || right != room.area[2] {
            self.hide_lines(texts, (top, bottom), start.max(from), end.min(to));
        }
        // A merged cell may have its text in another tile, or on the edge of two.
        let [_, first, _, last] = self.space.bounds;
        if y >= last || y + height <= first {
            return;
        }
        let is_cut = start < clip_left || end > clip_right || is_cut_down || y < first || y + height > last;
        if factor != 1.0 {
            let matrix = Matrix::new(factor, 0.0, 0.0, factor, start, self.space.y(y));
            let mut glyphs = Glyphs::default();
            text.place(&mut glyphs, Side::Left, (0.0, width), 0.0, 0.0, unit);
            texts.turned.push((is_cut.then_some(bounds), matrix, glyphs));
            return;
        }
        let glyphs = if is_cut {
            let (above, below) =
                if is_cut_down { (self.space.y(top), self.space.y(bottom - self.grid)) } else { (bounds.y, bounds.bottom()) };
            let (above, below) = (above.max(bounds.y), below.min(bounds.bottom()));
            texts.clipped(Rect::new(clip_left, above, clip_right - clip_left, (below - above).max(0.0)))
        } else {
            &mut texts.free
        };
        text.place(glyphs, side, (inner_left, inner), (y - self.space.origin.1) as f64, stretch, unit);
    }

    /// Covers the grid lines between two places on the canvas in a row.
    fn hide_lines(&self, texts: &mut Texts, (top, bottom): (i64, i64), from: f64, to: f64) {
        for column in 0..self.columns.len() - 1 {
            if self.columns[column] == NONE {
                continue;
            }
            let end = self.column_pixels(column).1;
            let Some(area) = self.space.cut([end - self.grid, top, end, bottom - self.grid]) else { continue };
            let line = self.space.rect(area);
            if line.x >= from && line.right() <= to {
                texts.paper.push(line);
            }
        }
    }

    /// A text that is turned, or whose letters stand one below the other.
    fn add_turned(
        &self,
        texts: &mut Texts,
        shown: &Shown<'_>,
        slot: &Slot,
        side: Side,
        [left, top, right, bottom]: [i64; 4],
        (inner_left, inner_right): (f64, f64),
    ) {
        let (painter, look, unit) = (self.painter, &slot.look, self.space.unit);
        let alignment = &look.alignment;
        let angle = -f64::from(alignment.rotation).to_radians();
        let is_upright = alignment.rotation.unsigned_abs() == 90;
        let (row_top, row_bottom) = (self.space.y(top), self.space.y(bottom - self.grid));
        let mut options = painter.options_of(shown, look, row_bottom - row_top);
        if !is_upright {
            options.width = None;
        }
        let text = painter.cache.text(&shown.text, look, shown.color, options);
        let (width, height) = (text.width(), f64::from(text.height()) * unit);
        let matrix = if alignment.is_stacked { Matrix::IDENTITY } else { Matrix::create_rotation(angle) };
        let area = Rect::new(0.0, 0.0, width, height).transform_to_aabb(matrix);
        let x = match side {
            Side::Left => inner_left,
            Side::Center => (inner_left + inner_right - area.width) / 2.0,
            Side::Right => inner_right - area.width,
        };
        let y = match alignment.vertical {
            Vertical::Top | Vertical::Justify | Vertical::Distributed => row_top,
            Vertical::Center => (row_top + row_bottom - area.height) / 2.0,
            Vertical::Bottom => row_bottom - area.height,
        };
        let whole = |length: f64| (length / unit).round() * unit;
        let matrix = matrix * Matrix::new(1.0, 0.0, 0.0, 1.0, whole(x) - area.x, whole(y) - area.y);
        let bounds = self.space.rect(self.space.bounds);
        let (cell_left, cell_right) = self.space.across(left, right - self.grid);
        // A slanted text leans over the cells beside it.
        let (from, to) = if is_upright || alignment.is_stacked { (cell_left, cell_right) } else { (bounds.x, bounds.right()) };
        let clip = Rect::from_points(
            ferroui_geometry::Point::new(from.max(bounds.x), row_top.max(bounds.y)),
            ferroui_geometry::Point::new(to.min(bounds.right()), row_bottom.min(bounds.bottom())),
        );
        let placed = Rect::new(whole(x), whole(y), area.width, area.height);
        if clip.width <= 0.0 || clip.height <= 0.0 || !placed.intersects(clip) {
            return;
        }
        let mut glyphs = Glyphs::default();
        let inner_side = if alignment.is_stacked { Side::Center } else { Side::Left };
        text.place(&mut glyphs, inner_side, (0.0, width), 0.0, 0.0, unit);
        texts.turned.push(((!clip.contains_rect(placed)).then_some(clip), matrix, glyphs));
    }
}
