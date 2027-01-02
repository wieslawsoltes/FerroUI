//! Scroll bars: those of lists and surfaces, and the control of its own.

use super::look::{fill, outline, FACE};
use crate::style::brush;
use ferroui_base::media::{DrawingContext, Geometry};
use ferroui_base::{Point, Rect, Vector};
use ferroui_visualbasic_forms::FormItem;

/// How wide a scroll bar is, in pixels.
pub(crate) const THICKNESS: f64 = 17.0;
/// How small the thumb can get.
const LEAST_THUMB: f64 = 8.0;

/// A part of a scroll bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BarPart {
    Less,
    LessPage,
    Thumb,
    MorePage,
    More,
}

/// A scroll bar at a place.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bar {
    pub area: Rect,
    pub is_vertical: bool,
    pub low: f64,
    pub high: f64,
    pub value: f64,
    /// How much is seen at once; 0 for a thumb that always has the same size.
    pub page: f64,
}

impl Bar {
    /// The scroll bar that a control is. Its values can go from a high one to a low one.
    pub fn of_control(item: &FormItem, area: Rect, scale: f64) -> Self {
        let is_vertical = is_vertical(item);
        let (min, max) = (f64::from(item.whole("Min")), f64::from(item.whole("Max")));
        let page = f64::from(item.whole("LargeChange")).abs().max(0.0);
        let page = if item.flag("ProportionalThumb") && scale > 0.0 { page } else { 0.0 };
        // The place of the thumb goes from the first value to the last one.
        let turn = if min > max { -1.0 } else { 1.0 };
        Self { area, is_vertical, low: min * turn, high: max * turn, value: f64::from(item.whole("Value")) * turn, page }
    }

    fn length(&self) -> f64 {
        if self.is_vertical {
            self.area.height
        } else {
            self.area.width
        }
    }

    fn at(&self, from: f64, to: f64) -> Rect {
        if self.is_vertical {
            Rect::new(self.area.x, self.area.y + from, self.area.width, (to - from).max(0.0))
        } else {
            Rect::new(self.area.x + from, self.area.y, (to - from).max(0.0), self.area.height)
        }
    }

    /// Where the buttons end, and where the thumb begins and ends.
    fn stops(&self) -> [f64; 4] {
        let length = self.length();
        let thickness = if self.is_vertical { self.area.width } else { self.area.height };
        let button = thickness.min(length / 2.0).round();
        let track = length - 2.0 * button;
        let span = self.high - self.low;
        let thumb = match () {
            () if span <= 0.0 || track < LEAST_THUMB => 0.0,
            () if self.page > 0.0 => (track * self.page / (span + self.page)).max(LEAST_THUMB).min(track),
            () => thickness.min(track),
        };
        let share = if span > 0.0 { ((self.value - self.low) / span).clamp(0.0, 1.0) } else { 0.0 };
        let begin = (button + (track - thumb) * share).round();
        [button, begin, begin + thumb.round(), length - button]
    }

    pub fn place_of(&self, part: BarPart) -> Rect {
        let [button, begin, end, last] = self.stops();
        match part {
            BarPart::Less => self.at(0.0, button),
            BarPart::LessPage => self.at(button, begin),
            BarPart::Thumb => self.at(begin, end),
            BarPart::MorePage => self.at(end, last),
            BarPart::More => self.at(last, self.length()),
        }
    }

    pub fn part_at(&self, point: Point) -> Option<BarPart> {
        const ALL: [BarPart; 5] = [BarPart::Thumb, BarPart::Less, BarPart::More, BarPart::LessPage, BarPart::MorePage];
        ALL.into_iter().find(|part| self.place_of(*part).contains(point))
    }

    /// The value after the thumb was dragged by some pixels.
    pub fn dragged(&self, by: Vector) -> f64 {
        let [button, begin, end, last] = self.stops();
        let way = (last - button) - (end - begin);
        if way <= 0.0 {
            return self.value;
        }
        let by = if self.is_vertical { by.y } else { by.x };
        (self.value + by / way * (self.high - self.low)).clamp(self.low, self.high)
    }

    pub fn draw(&self, context: &mut DrawingContext, hot: Option<BarPart>, pressed: Option<BarPart>, is_enabled: bool) {
        fill(context, 0xFFF0_F0F0, self.area);
        let can_move = is_enabled && self.high > self.low;
        for part in [BarPart::Less, BarPart::More] {
            let (face, sign) = match () {
                () if !can_move => (0, 0xFFBF_BFBF),
                () if pressed == Some(part) => (0xFF60_6060, 0xFFFF_FFFF),
                () if hot == Some(part) => (0xFFDA_DADA, 0xFF00_0000),
                () => (0, 0xFF60_6060),
            };
            let place = self.place_of(part);
            fill(context, face, place);
            let direction = match (self.is_vertical, part) {
                (true, BarPart::Less) => Direction::Up,
                (true, _) => Direction::Down,
                (false, BarPart::Less) => Direction::Left,
                (false, _) => Direction::Right,
            };
            arrow(context, direction, place, sign);
        }
        if can_move {
            let face = match () {
                () if pressed == Some(BarPart::Thumb) => 0xFF60_6060,
                () if hot == Some(BarPart::Thumb) => 0xFFA6_A6A6,
                () => 0xFFCD_CDCD,
            };
            let thumb = self.place_of(BarPart::Thumb);
            fill(context, face, thumb);
        }
    }
}

/// Whether a scroll bar or a spin button goes up and down: by its property, or by its longer side.
pub(crate) fn is_vertical(item: &FormItem) -> bool {
    match item.whole("Orientation") {
        0 => true,
        1 => false,
        _ => item.number("Height") >= item.number("Width"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// A filled triangle in the middle of an area.
pub(crate) fn arrow(context: &mut DrawingContext, direction: Direction, area: Rect, color: u32) {
    let size = (area.width.min(area.height) * 0.28).clamp(2.0, 12.0).round();
    let (x, y) = ((area.x + area.width / 2.0).round(), (area.y + area.height / 2.0).round());
    let half = (size / 2.0).round();
    let points = match direction {
        Direction::Up => [(x - size, y + half), (x + size, y + half), (x, y - half)],
        Direction::Down => [(x - size, y - half), (x + size, y - half), (x, y + half)],
        Direction::Left => [(x + half, y - size), (x + half, y + size), (x - half, y)],
        Direction::Right => [(x - half, y - size), (x - half, y + size), (x + half, y)],
    };
    let [a, b, c] = points;
    let path = format!("M{},{} L{},{} L{},{} Z", a.0, a.1, b.0, b.1, c.0, c.1);
    if let Ok(path) = Geometry::parse(&path) {
        context.draw_geometry(Some(&brush(color)), None, &path);
    }
}

/// Draws a button of a spin button or the one that opens a list.
pub(crate) fn push_face(context: &mut DrawingContext, area: Rect, back: i32, state: (bool, bool, bool)) {
    let (is_hot, is_pressed, is_enabled) = state;
    let (face, line) = match () {
        () if !is_enabled => (0xFFEE_EEEE, 0xFFCC_CCCC),
        () if is_pressed => (0xFFCC_E4F7, 0xFF00_5499),
        () if is_hot => (0xFFE5_F1FB, 0xFF00_78D7),
        () if back != FACE => (super::look::color_of(back), 0xFF8C_8C8C),
        () => (0xFFE1_E1E1, 0xFFAD_ADAD),
    };
    fill(context, face, area);
    outline(context, line, area);
}
