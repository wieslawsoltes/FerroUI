//! Studio dark-chrome visual tokens and drawing helpers for `ferroui-motion-editor`.

use ferroui_base::input::{InputElement, Key};
use ferroui_base::media::{
    FlowDirection, FontWeight, FormattedText, IBrush, IPen, Pen, SolidColorBrush, Typeface,
};
use ferroui_base::utilities::current_locale;
use ferroui_base::{CornerRadius, Ref, Thickness};
use ferroui_controls::{Border, Button, Control, TextBlock, TextBox};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub const BG_CHROME: u32 = 0xFF16_171A;
pub const BG_PANEL: u32 = 0xFF1E_2024;
pub const BG_ELEVATED: u32 = 0xFF26_2930;
pub const BG_INPUT: u32 = 0xFF22_252B;
pub const BG_HOVER: u32 = 0xFF2E_323B;
pub const BG_SELECTED: u32 = 0xFF2E_3D2F;
pub const BORDER_HAIRLINE: u32 = 0xFF30_343E;
pub const BORDER_STRONG: u32 = 0xFF42_4856;
pub const TEXT_PRIMARY: u32 = 0xFFE8_EAEE;
pub const TEXT_SECONDARY: u32 = 0xFFA2_A8B6;
pub const TEXT_MUTED: u32 = 0xFF69_707E;
pub const ACCENT_PLAYHEAD: u32 = 0xFFF2_5F5C;
pub const ACCENT_DIRTY: u32 = 0xFFE8_B949;
pub const ACCENT_ACTIVE: u32 = 0xFF7D_E068;
pub const ACCENT_CYAN: u32 = 0xFF4E_B8D4;
pub const ACCENT_VIOLET: u32 = 0xFF9D_7CE8;
pub const ACCENT_SPRING: u32 = 0xFFF5_A623;
pub const ACCENT_BLUE: u32 = 0xFF60_A5FA;
pub const ACCENT_GREEN: u32 = 0xFF4A_DE80;

ferroui_base::ferro_thread_local! {
    static BRUSH_CACHE: RefCell<HashMap<u32, Rc<dyn IBrush>>> = RefCell::new(HashMap::with_capacity(64));
    static PEN_CACHE: RefCell<HashMap<(u32, u32), Rc<dyn IPen>>> = RefCell::new(HashMap::with_capacity(64));
}

/// Returns a cached solid color brush for `argb` (zero per-frame brush allocations).
pub fn brush(argb: u32) -> Rc<dyn IBrush> {
    BRUSH_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        map.entry(argb)
            .or_insert_with(|| SolidColorBrush::from_uint32(argb).into())
            .clone()
    })
}

/// Returns a cached stroke pen for `(argb, thickness)` (zero per-frame pen allocations).
pub fn pen(argb: u32, thickness: f64) -> Rc<dyn IPen> {
    let key = (argb, (thickness.max(0.1) * 100.0).round() as u32);
    PEN_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        map.entry(key)
            .or_insert_with(|| Pen::from_uint32(argb, thickness).into())
            .clone()
    })
}

pub fn rgb_with_alpha(rgb: u32, alpha: u8) -> u32 {
    ((alpha as u32) << 24) | (rgb & 0x00FF_FFFF)
}

pub fn circle_rect(center: ferroui_base::Point, radius: f64) -> ferroui_base::Rect {
    ferroui_base::Rect::new(
        center.x - radius,
        center.y - radius,
        radius * 2.0,
        radius * 2.0,
    )
}

pub fn formatted_text(text: &str, size: f64, color: u32) -> FormattedText {
    FormattedText::new(
        text,
        current_locale(),
        FlowDirection::LeftToRight,
        Typeface::default(),
        size,
        Some(brush(color)),
    )
}

pub fn formatted_text_bold(text: &str, size: f64, color: u32) -> FormattedText {
    FormattedText::new(
        text,
        current_locale(),
        FlowDirection::LeftToRight,
        Typeface::with_style(
            ferroui_base::media::FontFamily::default(),
            ferroui_base::media::FontStyle::Normal,
            FontWeight::SemiBold,
            ferroui_base::media::FontStretch::Normal,
        ),
        size,
        Some(brush(color)),
    )
}

pub fn studio_label(text: &str, size: f64, color: u32) -> ferroui_base::Ref<TextBlock> {
    let tb = TextBlock::new();
    tb.set_text(Some(text));
    tb.set_font_size(size);
    tb.set_foreground(Some(brush(color)));
    tb.set_vertical_alignment(ferroui_base::layout::VerticalAlignment::Center);
    tb
}

pub fn studio_heading(text: &str) -> ferroui_base::Ref<TextBlock> {
    let tb = studio_label(text, 11.5, TEXT_PRIMARY);
    tb.set_font_weight(FontWeight::SemiBold);
    tb
}

pub fn studio_button(label: &str, active: bool) -> ferroui_base::Ref<Button> {
    let btn = Button::new();
    btn.set_content(Some(Rc::new(label.to_owned())));
    btn.set_font_size(11.0);
    btn.set_padding(Thickness::symmetric(8.0, 4.0));
    btn.set_min_height(24.0);
    btn.set_corner_radius(CornerRadius::uniform(4.0));
    btn.set_background(Some(brush(if active { 0xFF33_4435 } else { BG_ELEVATED })));
    btn.set_border_brush(Some(brush(if active { ACCENT_ACTIVE } else { BORDER_HAIRLINE })));
    btn.set_border_thickness(Thickness::uniform(1.0));
    btn.set_foreground(Some(brush(if active { ACCENT_ACTIVE } else { TEXT_PRIMARY })));
    btn
}

pub fn studio_icon_button(symbol: &str, active: bool) -> ferroui_base::Ref<Button> {
    let btn = studio_button(symbol, active);
    btn.set_padding(Thickness::symmetric(6.0, 3.0));
    btn.set_min_width(26.0);
    btn
}

pub fn studio_input(value: &str, width: Option<f64>) -> ferroui_base::Ref<TextBox> {
    let input = TextBox::new();
    input.set_text(Some(value));
    input.set_font_size(11.0);
    input.set_min_height(24.0);
    input.set_padding(Thickness::symmetric(6.0, 3.0));
    input.set_background(Some(brush(BG_INPUT)));
    input.set_border_brush(Some(brush(BORDER_HAIRLINE)));
    input.set_border_thickness(Thickness::uniform(1.0));
    input.set_foreground(Some(brush(TEXT_PRIMARY)));
    if let Some(w) = width {
        input.set_width(w);
    }
    input
}

pub fn studio_card(child: ferroui_base::Ref<Control>) -> ferroui_base::Ref<Border> {
    let border = Border::new();
    border.set_background(Some(brush(BG_PANEL)));
    border.set_border_brush(Some(brush(BORDER_HAIRLINE)));
    border.set_border_thickness(Thickness::uniform(1.0));
    border.set_corner_radius(CornerRadius::uniform(6.0));
    border.set_child(Some(child));
    border
}

/// Wires a `TextBox` so pressing `Enter` or losing focus commits the current text value.
pub fn bind_commit_input(input: &Ref<TextBox>, on_commit: impl Fn(String) + 'static) {
    let cb = Rc::new(on_commit);
    let cb_enter = cb.clone();
    let input_enter = input.clone();
    input.add_handler(InputElement::key_down_event(), move |_, event| {
        if event.key == Key::Enter {
            let text = input_enter.text().unwrap_or_default();
            cb_enter(text);
            event.set_handled(true);
        }
    });
    let input_blur = input.clone();
    input.add_handler(InputElement::lost_focus_event(), move |_, _| {
        let text = input_blur.text().unwrap_or_default();
        cb(text);
    });
}
