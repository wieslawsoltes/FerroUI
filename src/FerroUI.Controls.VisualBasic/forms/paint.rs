//! Draws the controls of forms.

use super::bar::{arrow, is_vertical, push_face, Bar, BarPart, Direction, THICKNESS};
use super::look::{
    color, color_of, draw_picture, edge, fill, inside_edge, lettering, outline, pen, pen_with, place_of_key, shrink, write,
    Lettering, Pictures, Writing, DARK, FACE, GRAY_TEXT, HIGHLIGHT, SHADOW, WHITE,
};
use crate::style::brush;
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::media::immutable::ImmutableDashStyle;
use ferroui_base::media::text_formatting::TextLayout;
use ferroui_base::media::{DrawingContext, Geometry};
use ferroui_base::{Point, Rect, Size};
use ferroui_visualbasic_forms::FormItem;
use std::rc::Rc;

/// The side of the box of a check box, in pixels.
const BOX: f64 = 13.0;
/// Between a picture or a box and the text.
const GAP: f64 = 4.0;

/// A control as it has to be drawn now.
pub(crate) struct Look<'a> {
    pub item: &'a FormItem,
    pub size: Size,
    /// Pixels of a unit of the form.
    pub scale: f64,
    pub pictures: &'a Pictures,
    pub is_hot: bool,
    pub is_pressed: bool,
    pub is_focused: bool,
    /// The button that Enter presses.
    pub is_default: bool,
    pub is_enabled: bool,
    /// The part of a scroll bar or a button below the pointer, and the one that is pressed.
    pub hot: Option<Part>,
    pub pressed: Option<Part>,
}

/// A part of the control, and whether it belongs to the scroll bar at the side.
pub(crate) type Part = (BarPart, bool);

impl Look<'_> {
    fn is_hot(&self, part: BarPart) -> bool {
        self.hot.is_some_and(|own| own.0 == part)
    }

    fn is_down(&self, part: BarPart) -> bool {
        self.pressed.is_some_and(|own| own.0 == part)
    }

    fn draw_bars(&self, context: &mut DrawingContext, bars: [Option<Bar>; 2]) {
        for bar in bars.into_iter().flatten() {
            let of = |own: Option<Part>| own.filter(|own| own.1 == bar.is_vertical).map(|own| own.0);
            bar.draw(context, of(self.hot), of(self.pressed), self.is_enabled);
        }
    }

    /// How much larger than usual things are.
    fn zoom(&self) -> f64 {
        self.scale / super::look::PIXELS
    }

    fn lettering(&self) -> Lettering {
        lettering(self.item, self.zoom())
    }

    pub(super) fn area(&self) -> Rect {
        Rect::from_size(self.size)
    }

    fn text_color(&self) -> u32 {
        if self.is_enabled {
            color(self.item, "ForeColor")
        } else {
            GRAY_TEXT
        }
    }

    /// The picture on the control as it is now, and not pressed or switched off ones of others.
    fn picture(&self, is_down: bool) -> Option<Rc<Bitmap>> {
        let other = match () {
            () if !self.item.is_classic() => None,
            // Other buttons have only a text.
            () if self.item.class().property("Style").is_some() && self.item.whole("Style") != 1 => return None,
            () if !self.is_enabled => self.pictures.of(self.item, "DisabledPicture"),
            () if is_down => self.pictures.of(self.item, "DownPicture"),
            () => None,
        };
        other.or_else(|| self.pictures.of(self.item, "Picture"))
    }

    fn back(&self) -> u32 {
        if self.item.class().property("BackStyle").is_some() && self.item.whole("BackStyle") == 0 {
            0
        } else {
            color(self.item, "BackColor")
        }
    }
}

/// A caption with its picture, laid out in an area.
struct Caption {
    picture: Option<(Rc<Bitmap>, Rect)>,
    text: Option<(TextLayout, Point)>,
    key: Option<usize>,
}

impl Caption {
    fn size_of_picture(picture: &Bitmap, zoom: f64) -> Size {
        Size::new((picture.size().width * zoom).round(), (picture.size().height * zoom).round())
    }

    /// `is_middle` puts the text into the middle from top to bottom.
    fn new(look: &Look<'_>, area: Rect, is_middle: bool) -> Self {
        Self::with(look, area, is_middle, look.picture(look.is_pressed || look.item.is_checked() == Some(true)))
    }

    fn with(look: &Look<'_>, area: Rect, is_middle: bool, picture: Option<Rc<Bitmap>>) -> Self {
        let text = look.item.text("Caption");
        let zoom = look.zoom();
        let size = picture.as_ref().map_or(Size::default(), |own| Self::size_of_picture(own, zoom));
        let position = look.item.whole("PicturePosition");
        let is_beside = position < 6;
        let mut space = area;
        if picture.is_some() && !text.is_empty() {
            match position {
                0..=5 => space.width = (area.width - size.width - GAP).max(1.0),
                6..=11 => space.height = (area.height - size.height - GAP).max(1.0),
                _ => {}
            }
        }
        let align = look.item.whole("TextAlign");
        let is_button = look.item.role() == "CommandButton" || is_toggle(look.item);
        let align = if is_button || align == 0 { 2 } else { align };
        let writing = Writing { color: look.text_color(), align, wraps: look.item.flag("WordWrap"), width: space.width };
        let layout = (!text.is_empty()).then(|| look.lettering().lay_out(&text, writing));
        let key = place_of_key(&text, &look.item.text("Accelerator"));
        let text_size = layout.as_ref().map_or(Size::default(), |own| Size::new(own.width(), own.height()));
        let middle = |outer: f64, inner: f64| ((outer - inner) / 2.0).round();
        let Some(picture) = picture else {
            let y = if is_middle { middle(area.height, text_size.height).max(0.0) } else { 0.0 };
            return Self { picture: None, text: layout.map(|own| (own, Point::new(area.x, area.y + y))), key };
        };
        if layout.is_none() {
            let x = match align {
                1 => 0.0,
                3 => area.width - size.width,
                _ => middle(area.width, size.width),
            };
            let y = if is_middle { middle(area.height, size.height) } else { 0.0 };
            let place = Rect::new(area.x + x, area.y + y, size.width, size.height);
            return Self { picture: Some((picture, place)), text: None, key };
        }
        // Beside the text, above it or below it, and the two together in the middle.
        let (mut at, mut place) = (Point::new(area.x, area.y), Rect::new(area.x, area.y, size.width, size.height));
        if is_beside {
            let height = text_size.height.max(size.height);
            let top = if is_middle { area.y + middle(area.height, height).max(0.0) } else { area.y };
            let whole = size.width + GAP + text_size.width;
            let left = if align == 2 { area.x + middle(area.width, whole).max(0.0) } else { area.x };
            let is_left = position < 3;
            place.x = if is_left { left } else { left + text_size.width + GAP };
            at.x = if is_left { left + size.width + GAP } else { left };
            let along = |own: f64| match position % 3 {
                0 => 0.0,
                1 => middle(height, own),
                _ => height - own,
            };
            (place.y, at.y) = (top + along(size.height), top + middle(height, text_size.height));
            // The text was laid out in the width that is left.
            if align == 2 {
                at.x -= middle(space.width, text_size.width);
            }
        } else if position < 12 {
            let height = size.height + GAP + text_size.height;
            let top = if is_middle { area.y + middle(area.height, height).max(0.0) } else { area.y };
            let is_above = position < 9;
            place.y = if is_above { top } else { top + text_size.height + GAP };
            at.y = if is_above { top + size.height + GAP } else { top };
            place.x = area.x
                + match position % 3 {
                    0 => 0.0,
                    1 => middle(area.width, size.width),
                    _ => area.width - size.width,
                };
        } else {
            place.x = area.x + middle(area.width, size.width);
            place.y = area.y + middle(area.height, size.height);
            at.y = area.y + middle(area.height, text_size.height);
        }
        Self { picture: Some((picture, place)), text: layout.map(|own| (own, at)), key }
    }

    fn draw(&self, context: &mut DrawingContext, color: u32) {
        if let Some((picture, place)) = &self.picture {
            context.draw_image(&**picture, *place);
        }
        if let Some((text, at)) = &self.text {
            write(context, text, *at, self.key, color);
        }
    }
}

/// The size that a control with `AutoSize` has, in pixels.
pub(crate) fn content_size(look: &Look<'_>) -> Option<Size> {
    let item = look.item;
    let edge = (look.size.width - inside_edge(item, look.area()).width).max(0.0);
    let zoom = look.zoom();
    let caption = |width: f64| {
        let text = item.text("Caption");
        let wraps = item.flag("WordWrap") && item.role() != "CommandButton";
        let writing = Writing { color: 0, align: 1, wraps, width: if wraps { width } else { 0.0 } };
        let layout = look.lettering().lay_out(&text, writing);
        let (mut size, text) = (Size::new(layout.width().ceil(), layout.height().ceil()), text);
        if let Some(picture) = look.pictures.of(item, "Picture") {
            let own = Caption::size_of_picture(&picture, zoom);
            let gap = if text.is_empty() { 0.0 } else { GAP };
            size = match item.whole("PicturePosition") {
                0..=5 => Size::new(size.width + gap + own.width, size.height.max(own.height)),
                6..=11 => Size::new(size.width.max(own.width), size.height + gap + own.height),
                _ => Size::new(size.width.max(own.width), size.height.max(own.height)),
            };
        }
        size
    };
    Some(match item.role() {
        "Label" => {
            let size = caption((look.size.width - edge).max(1.0));
            Size::new(size.width + edge + 1.0, size.height + edge)
        }
        "CheckBox" | "OptionButton" => {
            let beside = BOX * zoom + GAP + 2.0;
            let size = caption((look.size.width - beside).max(1.0));
            Size::new(size.width + beside + 2.0, size.height.max(BOX * zoom) + 4.0)
        }
        "CommandButton" | "ToggleButton" => {
            let size = caption(look.size.width - 8.0);
            Size::new(size.width + 12.0, size.height + 10.0)
        }
        "Image" => {
            let size = Caption::size_of_picture(&*look.pictures.of(item, "Picture")?, zoom);
            Size::new(size.width + edge, size.height + edge)
        }
        "TextBox" | "ComboBox" => {
            let wraps = item.role() == "TextBox" && item.flag("MultiLine") && item.flag("WordWrap");
            let width = if wraps { look.size.width - edge - 6.0 } else { 0.0 };
            let layout = look.lettering().lay_out(&item.shown_text(), Writing { color: 0, align: 1, wraps, width });
            let button = if item.role() == "ComboBox" { THICKNESS } else { 0.0 };
            let width = if wraps { look.size.width } else { layout.width().ceil() + edge + 8.0 + button };
            Size::new(width, layout.height().ceil() + edge + 4.0)
        }
        _ => return None,
    })
}

/// The dots around what has the focus.
fn focus_frame(context: &mut DrawingContext, area: Rect) {
    if area.width < 3.0 || area.height < 3.0 {
        return;
    }
    let dots = pen_with(0xFF40_4040, 1.0, Some(Rc::new(ImmutableDashStyle::new(Some(&[1.0, 1.0]), 0.0))));
    context.draw_rectangle_outline(&dots, area.deflate(0.5), 0.0);
}

/// Whether a control with a value looks like a button that stays pressed.
fn is_toggle(item: &FormItem) -> bool {
    item.role() == "ToggleButton" || (item.is_classic() && item.role() == "OptionButton" && item.whole("Style") == 1)
}

/// Draws a control without those that are in it.
pub(crate) fn paint(context: &mut DrawingContext, look: &Look<'_>) {
    if look.size.width < 1.0 || look.size.height < 1.0 {
        return;
    }
    match look.item.role() {
        "Label" => label(context, look),
        "CommandButton" => push_button(context, look),
        "ToggleButton" => toggle_button(context, look),
        "OptionButton" if is_toggle(look.item) => toggle_button(context, look),
        "CheckBox" | "OptionButton" => choice(context, look),
        "TextBox" | "ListBox" => {
            fill(context, look.back(), look.area());
            edge(context, look.item, look.area());
        }
        "ComboBox" => combo_box(context, look),
        "Image" => image(context, look),
        "ScrollBar" => {
            let bar = Bar::of_control(look.item, look.area(), look.scale);
            bar.draw(context, look.hot.map(|own| own.0), look.pressed.map(|own| own.0), look.is_enabled);
        }
        "SpinButton" => spin_button(context, look),
        "Frame" => frame(context, look),
        "UserForm" | "Page" => surface(context, look),
        "MultiPage" | "TabStrip" => tabs(context, look),
        "Line" => super::drawn::line(context, look),
        "Shape" => super::drawn::shape(context, look),
        "Timer" => super::drawn::timer(context, look),
        _ => unknown(context, look),
    }
}

fn label(context: &mut DrawingContext, look: &Look<'_>) {
    fill(context, look.back(), look.area());
    let inner = edge(context, look.item, look.area());
    let clip = context.push_clip(inner);
    Caption::new(look, inner, false).draw(context, look.text_color());
    context.pop(clip);
}

/// The face of a button, and its line.
fn face_of(look: &Look<'_>, is_down: bool) -> (u32, u32) {
    let back = look.item.whole("BackColor");
    // In Visual Basic 6 only buttons with pictures have a color of their own.
    let can_have_color = !look.item.is_classic() || look.item.whole("Style") == 1;
    let has_color = color_of(back) != color_of(FACE) && look.item.whole("BackStyle") != 0 && can_have_color;
    match () {
        () if !look.is_enabled => (if has_color { color_of(back) } else { 0xFFCC_CCCC }, 0xFFBF_BFBF),
        () if is_down => (if has_color { shade(color_of(back)) } else { 0xFFCC_E4F7 }, 0xFF00_5499),
        () if look.is_hot => (if has_color { color_of(back) } else { 0xFFE5_F1FB }, HIGHLIGHT),
        () => (
            if has_color { color_of(back) } else { 0xFFE1_E1E1 },
            if look.is_focused || look.is_default { HIGHLIGHT } else { 0xFFAD_ADAD },
        ),
    }
}

/// A color that is a little darker.
fn shade(color: u32) -> u32 {
    let part = |shift: u32| ((color >> shift & 0xFF) * 9 / 10) << shift;
    color & 0xFF00_0000 | part(16) | part(8) | part(0)
}

fn push_button(context: &mut DrawingContext, look: &Look<'_>) {
    let (face, line) = face_of(look, look.is_pressed);
    fill(context, face, look.area());
    outline(context, line, look.area());
    if (look.is_focused || look.is_default) && look.is_enabled {
        outline(context, line, shrink(look.area(), 1.0));
    }
    let inner = shrink(look.area(), 3.0);
    let clip = context.push_clip(inner);
    Caption::new(look, inner, true).draw(context, look.text_color());
    context.pop(clip);
    if look.is_focused {
        focus_frame(context, inner);
    }
}

fn toggle_button(context: &mut DrawingContext, look: &Look<'_>) {
    let is_down = look.item.is_checked() == Some(true);
    let (face, line) = face_of(look, is_down || look.is_pressed);
    let back = look.item.whole("BackColor");
    // Without a color of its own it looks like other buttons, although its color is that of fields.
    let is_usual = matches!(back as u32, 0x8000_0005 | 0x8000_000F);
    let face = match (is_usual, is_down) {
        (true, true) => 0xFFCC_E4F7,
        (true, false) if look.is_hot && look.is_enabled => 0xFFE5_F1FB,
        (true, false) => 0xFFE1_E1E1,
        _ => face,
    };
    fill(context, face, look.area());
    outline(context, line, look.area());
    let inner = shrink(look.area(), 3.0);
    let clip = context.push_clip(inner);
    Caption::new(look, inner, true).draw(context, look.text_color());
    context.pop(clip);
    if look.is_focused {
        focus_frame(context, inner);
    }
}

/// The place of the box of a check box or an option button, and that of its caption.
fn parts_of_choice(look: &Look<'_>) -> (Rect, Rect) {
    let side = (BOX * look.zoom()).round().min(look.size.height).min(look.size.width);
    let y = ((look.size.height - side) / 2.0).round();
    let is_right = look.item.whole("Alignment") == 0;
    let x = if is_right { look.size.width - side - 1.0 } else { 1.0 };
    let text = Rect::new(
        if is_right { 2.0 } else { side + 1.0 + GAP },
        1.0,
        (look.size.width - side - GAP - 3.0).max(0.0),
        (look.size.height - 2.0).max(0.0),
    );
    (Rect::new(x, y, side, side), text)
}

fn choice(context: &mut DrawingContext, look: &Look<'_>) {
    fill(context, look.back(), look.area());
    let (place, text) = parts_of_choice(look);
    draw_box(context, look, place, look.item.role() == "OptionButton", look.item.is_checked());
    let clip = context.push_clip(text);
    Caption::new(look, text, true).draw(context, look.text_color());
    context.pop(clip);
    if look.is_focused && !look.item.text("Caption").is_empty() {
        focus_frame(context, look.area());
    }
}

/// Draws the box of a check box, or the circle of an option button.
pub(crate) fn draw_box(context: &mut DrawingContext, look: &Look<'_>, place: Rect, is_round: bool, value: Option<bool>) {
    let (face, line, sign) = match () {
        () if !look.is_enabled => (0xFFFF_FFFF, 0xFFCC_CCCC, 0xFFCC_CCCC),
        () if look.is_pressed => (0xFFCC_E4F7, 0xFF00_5499, 0xFF00_5499),
        () if look.is_hot => (0xFFFF_FFFF, HIGHLIGHT, HIGHLIGHT),
        () => (0xFFFF_FFFF, 0xFF33_3333, 0xFF33_3333),
    };
    if is_round {
        context.draw_ellipse(Some(&brush(face)), Some(&pen(line, 1.0)), place.deflate(0.5));
    } else {
        fill(context, face, place);
        outline(context, line, place);
    }
    match value {
        Some(true) if is_round => {
            context.draw_ellipse(Some(&brush(sign)), None, place.deflate(place.width * 0.27));
        }
        Some(true) => {
            let at = |x: f64, y: f64| format!("{},{}", place.x + place.width * x, place.y + place.height * y);
            let path = format!("M{} L{} L{}", at(0.22, 0.52), at(0.42, 0.72), at(0.8, 0.3));
            if let Ok(path) = Geometry::parse(&path) {
                context.draw_geometry(None, Some(&pen(sign, (place.width / 9.0).max(1.4))), &path);
            }
        }
        None => fill(context, sign, place.deflate((place.width * 0.24).round())),
        Some(false) => {}
    }
}

/// The button of a field that opens its list; `None` if it is not shown.
pub(crate) fn drop_button(item: &FormItem, size: Size, scale: f64, is_focused: bool) -> Option<Rect> {
    let is_shown = match item.whole("ShowDropButtonWhen") {
        0 => false,
        1 => is_focused,
        _ => true,
    };
    let inner = inside_edge(item, Rect::from_size(size));
    let width = (THICKNESS * scale / super::look::PIXELS).round().min(inner.width);
    is_shown.then(|| Rect::new(inner.right() - width, inner.y, width, inner.height))
}

fn combo_box(context: &mut DrawingContext, look: &Look<'_>) {
    fill(context, look.back(), look.area());
    edge(context, look.item, look.area());
    let Some(button) = drop_button(look.item, look.size, look.scale, look.is_focused) else { return };
    push_face(context, button, FACE, (look.is_hot(BarPart::More), look.is_down(BarPart::More), look.is_enabled));
    let sign = if look.is_enabled { 0xFF40_4040 } else { 0xFFBF_BFBF };
    let (x, y) = ((button.x + button.width / 2.0).round(), (button.y + button.height / 2.0).round());
    match look.item.whole("DropButtonStyle") {
        0 => {}
        2 => (-1..=1).for_each(|at| fill(context, sign, Rect::new(x - 1.0 + f64::from(at) * 4.0, y + 2.0, 2.0, 2.0))),
        3 => fill(context, sign, Rect::new(x - 4.0, y + 2.0, 8.0, 2.0)),
        _ => arrow(context, Direction::Down, button, sign),
    }
}

fn image(context: &mut DrawingContext, look: &Look<'_>) {
    fill(context, look.back(), look.area());
    let inner = edge(context, look.item, look.area());
    if let Some(picture) = look.pictures.of(look.item, "Picture") {
        draw_picture(context, look.item, &picture, inner, look.zoom());
    }
}

/// The two halves of a spin button: the one that makes the value less, and the other.
pub(crate) fn halves(item: &FormItem, size: Size) -> (Rect, Rect) {
    if is_vertical(item) {
        let half = (size.height / 2.0).round();
        (Rect::new(0.0, half, size.width, size.height - half), Rect::new(0.0, 0.0, size.width, half))
    } else {
        let half = (size.width / 2.0).round();
        (Rect::new(0.0, 0.0, half, size.height), Rect::new(half, 0.0, size.width - half, size.height))
    }
}

fn spin_button(context: &mut DrawingContext, look: &Look<'_>) {
    let is_vertical = is_vertical(look.item);
    let (less, more) = halves(look.item, look.size);
    let directions = if is_vertical { (Direction::Down, Direction::Up) } else { (Direction::Left, Direction::Right) };
    for (area, part, direction) in [(less, BarPart::Less, directions.0), (more, BarPart::More, directions.1)] {
        let state = (look.is_hot(part), look.is_down(part), look.is_enabled);
        push_face(context, area, look.item.whole("BackColor"), state);
        let sign = match () {
            () if !look.is_enabled => 0xFFBF_BFBF,
            () if look.item.whole("ForeColor") as u32 == 0x8000_0012 => 0xFF40_4040,
            () => color(look.item, "ForeColor"),
        };
        arrow(context, direction, area, sign);
    }
}

/// The height that the caption of a frame takes.
fn caption_height(item: &FormItem, scale: f64) -> f64 {
    if item.role() != "Frame" || item.text("Caption").is_empty() {
        0.0
    } else {
        lettering(item, scale / super::look::PIXELS).line_height()
    }
}

/// The place for the controls of a surface in it, and its scroll bars: the one at the bottom, and the
/// one at the side.
pub(crate) fn room(item: &FormItem, size: Size, scale: f64) -> (Rect, Option<Bar>, Option<Bar>) {
    if item.is_classic() && item.class().name == "Frame" {
        // In Visual Basic 6 the places in a frame begin at its corner.
        return (Rect::from_size(size), None, None);
    }
    let mut area = inside_edge(item, Rect::from_size(size));
    let caption = caption_height(item, scale);
    if caption > 0.0 {
        let top = caption.max(area.y);
        area = Rect::new(area.x, top, area.width, (area.bottom() - top).max(0.0));
    }
    if item.class().property("ScrollBars").is_none() {
        return (area, None, None);
    }
    let (wanted, kept) = (item.whole("ScrollBars"), item.whole("KeepScrollBarsVisible"));
    let whole = Size::new(item.number("ScrollWidth") * scale, item.number("ScrollHeight") * scale);
    let thickness = (THICKNESS * scale / super::look::PIXELS).round();
    let has_bottom = wanted & 1 != 0 && (kept & 1 != 0 || whole.width > area.width);
    let has_side = wanted & 2 != 0 && (kept & 2 != 0 || whole.height > area.height);
    let side = if has_side { thickness.min(area.width) } else { 0.0 };
    let bottom = if has_bottom { thickness.min(area.height) } else { 0.0 };
    let is_left = item.whole("VerticalScrollBarSide") == 1;
    let inner = Rect::new(
        area.x + if is_left { side } else { 0.0 },
        area.y,
        (area.width - side).max(0.0),
        (area.height - bottom).max(0.0),
    );
    let bar = |is_vertical: bool, area: Rect, whole: f64, seen: f64, value: f64| Bar {
        area,
        is_vertical,
        low: 0.0,
        high: (whole - seen).max(0.0),
        value,
        page: seen,
    };
    let at_bottom = Rect::new(inner.x, area.bottom() - bottom, inner.width, bottom);
    let at_side = Rect::new(if is_left { area.x } else { area.right() - side }, area.y, side, inner.height);
    (
        inner,
        has_bottom.then(|| bar(false, at_bottom, whole.width, inner.width, item.number("ScrollLeft") * scale)),
        has_side.then(|| bar(true, at_side, whole.height, inner.height, item.number("ScrollTop") * scale)),
    )
}

/// The background of a surface with its picture.
fn surface(context: &mut DrawingContext, look: &Look<'_>) {
    if look.item.class().property("BackColor").is_some() {
        fill(context, look.back(), look.area());
    }
    edge(context, look.item, look.area());
    let (inner, bottom, side) = room(look.item, look.size, look.scale);
    if let Some(picture) = look.pictures.of(look.item, "Picture") {
        draw_picture(context, look.item, &picture, inner, look.zoom());
    }
    look.draw_bars(context, [bottom, side]);
}

fn frame(context: &mut DrawingContext, look: &Look<'_>) {
    let item = look.item;
    let caption = caption_height(item, look.scale);
    if caption == 0.0 {
        return surface(context, look);
    }
    // The line goes through the middle of the caption.
    let top = (caption / 2.0).floor();
    let area = Rect::new(0.0, top, look.size.width, (look.size.height - top).max(0.0));
    fill(context, look.back(), look.area());
    let layout = look.lettering().line(&item.text("Caption"), look.text_color(), (look.size.width - 16.0).max(0.0));
    edge(context, item, area);
    let place = Rect::new(7.0, 0.0, layout.width().ceil() + 4.0, caption);
    let back = if look.back() == 0 { color_of(FACE) } else { look.back() };
    fill(context, back, place);
    write(context, &layout, Point::new(9.0, 0.0), None, look.text_color());
    let (inner, bottom, side) = room(item, look.size, look.scale);
    if let Some(picture) = look.pictures.of(item, "Picture") {
        draw_picture(context, item, &picture, inner, look.zoom());
    }
    look.draw_bars(context, [bottom, side]);
}

/// The places of the tabs of a control and of what is beside them.
pub(crate) fn places_of_tabs(item: &FormItem, size: Size, scale: f64) -> (Vec<Rect>, Rect) {
    let whole = Rect::from_size(size);
    let children = item.children().clone();
    if item.whole("Style") == 2 {
        return (vec![Rect::default(); children.len()], whole);
    }
    let lettering = lettering(item, scale / super::look::PIXELS);
    let (fixed_width, fixed_height) = (item.number("TabFixedWidth") * scale, item.number("TabFixedHeight") * scale);
    let height = if fixed_height > 0.0 { fixed_height } else { lettering.line_height() + 7.0 }.round();
    let widths: Vec<f64> = children
        .iter()
        .map(|child| match () {
            () if !child.flag("Visible") => 0.0,
            () if fixed_width > 0.0 => fixed_width.round(),
            () => {
                let plain = Writing { color: 0, align: 1, wraps: false, width: 0.0 };
                (lettering.lay_out(&child.text("Caption"), plain).width() + 14.0).ceil().max(20.0)
            }
        })
        .collect();
    let orientation = item.whole("TabOrientation");
    let mut places = Vec::with_capacity(widths.len());
    if orientation >= 2 {
        // One below the other, as wide as the widest.
        let width = widths.iter().copied().fold(0.0, f64::max).min((size.width / 2.0).floor());
        let x = if orientation == 2 { 0.0 } else { size.width - width };
        let mut y = 2.0;
        for own in &widths {
            let height = if *own > 0.0 { height } else { 0.0 };
            places.push(Rect::new(x, y, width, height));
            y += height;
        }
        let client = Rect::new(if orientation == 2 { width } else { 0.0 }, 0.0, (size.width - width).max(0.0), size.height);
        return (places, shrink(client, 4.0));
    }
    // Rows from left to right.
    let mut rows = 1;
    let (mut x, mut row) = (2.0, 0);
    let all: f64 = widths.iter().sum();
    let is_multi = item.flag("MultiRow");
    // Without more rows they get narrower.
    let squeeze = if is_multi || all <= size.width - 4.0 || all <= 0.0 { 1.0 } else { ((size.width - 4.0) / all).max(0.0) };
    for own in &widths {
        let width = (own * squeeze).floor();
        if is_multi && x + width > size.width - 2.0 && x > 2.0 {
            (x, row) = (2.0, row + 1);
            rows = row + 1;
        }
        places.push(Rect::new(x, f64::from(row) * height, width, if *own > 0.0 { height } else { 0.0 }));
        x += width;
    }
    let strip = f64::from(rows) * height + 2.0;
    let client = Rect::new(0.0, if orientation == 1 { 0.0 } else { strip }, size.width, (size.height - strip).max(0.0));
    for place in &mut places {
        place.y = if orientation == 1 { size.height - place.y - place.height - 2.0 } else { place.y + 2.0 };
    }
    (places, shrink(client, 3.0))
}

fn tabs(context: &mut DrawingContext, look: &Look<'_>) {
    let item = look.item;
    fill(context, look.back(), look.area());
    let (places, client) = places_of_tabs(item, look.size, look.scale);
    let style = item.whole("Style");
    if style == 2 {
        return;
    }
    let orientation = item.whole("TabOrientation");
    let chosen = usize::try_from(item.whole("Value")).ok();
    let body = client.inflate(if orientation >= 2 { 4.0 } else { 3.0 }).intersect(look.area());
    if style == 0 {
        outline(context, 0xFFD0_D0D0, body);
    }
    let lettering = look.lettering();
    let children = item.children().clone();
    let order = (0..places.len()).filter(|at| Some(*at) != chosen).chain(chosen.filter(|at| *at < places.len()));
    for at in order {
        let (child, mut place) = (&children[at], places[at]);
        if place.width <= 0.0 || place.height <= 0.0 {
            continue;
        }
        let is_chosen = Some(at) == chosen;
        let is_enabled = look.is_enabled && child.flag("Enabled");
        if style == 1 {
            let place = shrink(place, 1.0);
            push_face(context, place, item.whole("BackColor"), (false, is_chosen, is_enabled));
        } else {
            // The one that is chosen is a little larger and open towards its page.
            if is_chosen {
                place = place.inflate(2.0).intersect(look.area());
            }
            fill(context, if is_chosen { look.back() } else { shade(look.back()) }, place);
            outline(context, 0xFFD0_D0D0, place);
            if is_chosen {
                let open = match orientation {
                    1 => Rect::new(place.x + 1.0, place.y - 1.0, place.width - 2.0, 4.0),
                    2 => Rect::new(place.right() - 3.0, place.y + 1.0, 4.0, place.height - 2.0),
                    3 => Rect::new(place.x - 1.0, place.y + 1.0, 4.0, place.height - 2.0),
                    _ => Rect::new(place.x + 1.0, place.bottom() - 3.0, place.width - 2.0, 4.0),
                };
                fill(context, look.back(), open);
            }
        }
        let text_color = if is_enabled { color(item, "ForeColor") } else { GRAY_TEXT };
        let text = child.text("Caption");
        let layout = lettering.line(&text, text_color, (place.width - 6.0).max(0.0));
        let x = place.x + ((place.width - layout.width()) / 2.0).round().max(3.0);
        let y = place.y + ((place.height - layout.height()) / 2.0).round();
        let clip = context.push_clip(place);
        write(context, &layout, Point::new(x, y), place_of_key(&text, &child.text("Accelerator")), text_color);
        context.pop(clip);
        if is_chosen && look.is_focused {
            focus_frame(context, shrink(place, 3.0));
        }
    }
}

/// A control whose library is not here: a box with its class.
fn unknown(context: &mut DrawingContext, look: &Look<'_>) {
    fill(context, WHITE, look.area());
    outline(context, SHADOW, look.area());
    let class = look.item.class_name();
    let layout = look.lettering().line(&class, DARK, (look.size.width - 6.0).max(0.0));
    let clip = context.push_clip(look.area());
    write(context, &layout, Point::new(3.0, 2.0), None, DARK);
    context.pop(clip);
}
