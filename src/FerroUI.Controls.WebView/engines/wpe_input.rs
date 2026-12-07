//! What the WPE WebKit engine (#1753, `linux_wpe.rs`) gives the view backend of libwpe for the
//! input of the control, and what it reads from the DMA-BUF frames of WPEBackend-fdo: the pure
//! mappings, tested on any Linux host without the libraries.

#![cfg_attr(not(feature = "wpe"), allow(dead_code))]

use crate::frames::{WebViewPointerEvent, WebViewPointerEventKind};
use ferroui_base::input::{Key, KeyModifiers, MouseButton, PhysicalKey};
use ferroui_base::platform::PlatformGraphicsExternalImageFormat;
use ferroui_base::rendering::composition::frames::{FrameAlpha, FrameFormat};
use ferroui_x11::keysyms::X11Key;
use ferroui_x11::x11_key_transform::X11KeyTransform;

/// `wpe_input_keyboard_modifier_*` of libwpe.
pub(crate) const WPE_MODIFIER_CONTROL: u32 = 1 << 0;
pub(crate) const WPE_MODIFIER_SHIFT: u32 = 1 << 1;
pub(crate) const WPE_MODIFIER_ALT: u32 = 1 << 2;
pub(crate) const WPE_MODIFIER_META: u32 = 1 << 3;
/// `wpe_input_pointer_modifier_button1..3`: the left, right and middle buttons that are down.
pub(crate) const WPE_MODIFIER_BUTTON_LEFT: u32 = 1 << 20;
pub(crate) const WPE_MODIFIER_BUTTON_RIGHT: u32 = 1 << 21;
pub(crate) const WPE_MODIFIER_BUTTON_MIDDLE: u32 = 1 << 22;

/// `wpe_input_pointer_event_type`.
pub(crate) const WPE_POINTER_MOTION: u32 = 1;
pub(crate) const WPE_POINTER_BUTTON: u32 = 2;
/// `wpe_input_axis_event_type_motion_smooth | wpe_input_axis_event_type_mask_2d`.
pub(crate) const WPE_AXIS_SMOOTH_2D: u32 = 2 | (1 << 16);

/// The pixels of one line of the wheel, as WebKit scrolls a line (`Scrollbar::pixelsPerLineStep`).
pub(crate) const PIXELS_PER_LINE: f64 = 40.0;

/// `DRM_FORMAT_ARGB8888`, `XRGB8888`, `ABGR8888`, `XBGR8888`: the formats WebKit renders the page
/// in.
pub(crate) const DRM_AR24: u32 = 0x3432_5241;
pub(crate) const DRM_XR24: u32 = 0x3432_5258;
pub(crate) const DRM_AB24: u32 = 0x3432_4241;
pub(crate) const DRM_XB24: u32 = 0x3432_4258;

/// The modifiers of libwpe for the modifier keys of FerroUI.
pub(crate) fn key_modifiers(modifiers: KeyModifiers) -> u32 {
    let mut wpe = 0;
    if modifiers.contains(KeyModifiers::CONTROL) {
        wpe |= WPE_MODIFIER_CONTROL;
    }
    if modifiers.contains(KeyModifiers::SHIFT) {
        wpe |= WPE_MODIFIER_SHIFT;
    }
    if modifiers.contains(KeyModifiers::ALT) {
        wpe |= WPE_MODIFIER_ALT;
    }
    if modifiers.contains(KeyModifiers::META) {
        wpe |= WPE_MODIFIER_META;
    }
    wpe
}

/// The modifiers of a pointer event: the keys, and the buttons that are down.
pub(crate) fn pointer_modifiers(event: &WebViewPointerEvent) -> u32 {
    let mut wpe = key_modifiers(event.modifiers);
    if event.is_left_button_pressed {
        wpe |= WPE_MODIFIER_BUTTON_LEFT;
    }
    if event.is_right_button_pressed {
        wpe |= WPE_MODIFIER_BUTTON_RIGHT;
    }
    if event.is_middle_button_pressed {
        wpe |= WPE_MODIFIER_BUTTON_MIDDLE;
    }
    wpe
}

/// The button of libwpe: 1 left, 2 right, 3 middle (as WebKit's event factory of libwpe reads
/// them); `None` for the other buttons, which the page does not take.
pub(crate) fn pointer_button(button: Option<MouseButton>) -> Option<u32> {
    match button? {
        MouseButton::Left => Some(1),
        MouseButton::Right => Some(2),
        MouseButton::Middle => Some(3),
        _ => None,
    }
}

/// What a pointer event of the control is for libwpe.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum WpePointer {
    /// `wpe_input_pointer_event` of `type`, with `button` and `state` (1 down, 0 up).
    Pointer { kind: u32, button: u32, state: u32 },
    /// `wpe_input_axis_2d_event`: the distances in pixels, positive up and left, as WebKit reads
    /// the axes of libwpe.
    Axis { x: f64, y: f64 },
    /// Nothing for the page (the pointer entered or left, or the capture was lost).
    None,
}

/// What a pointer event of the control is for libwpe.
pub(crate) fn wpe_pointer(event: &WebViewPointerEvent) -> WpePointer {
    match event.kind {
        WebViewPointerEventKind::Moved => WpePointer::Pointer { kind: WPE_POINTER_MOTION, button: 0, state: 0 },
        WebViewPointerEventKind::Pressed | WebViewPointerEventKind::Released => match pointer_button(event.button) {
            Some(button) => WpePointer::Pointer {
                kind: WPE_POINTER_BUTTON,
                button,
                state: u32::from(event.kind == WebViewPointerEventKind::Pressed),
            },
            None => WpePointer::None,
        },
        WebViewPointerEventKind::Wheel => {
            WpePointer::Axis { x: event.wheel_delta.x * PIXELS_PER_LINE, y: event.wheel_delta.y * PIXELS_PER_LINE }
        }
        WebViewPointerEventKind::Entered | WebViewPointerEventKind::Exited | WebViewPointerEventKind::CaptureLost => {
            WpePointer::None
        }
    }
}

/// The key symbol of a key that types no text; `None` for a key the page gets as its text.
pub(crate) fn keysym_of_key(key: Key) -> Option<u32> {
    let symbol = match key {
        Key::Back => X11Key::BackSpace,
        Key::Tab => X11Key::Tab,
        Key::Return => X11Key::Return,
        Key::Escape => X11Key::Escape,
        Key::Delete => X11Key::Delete,
        Key::Insert => X11Key::Insert,
        Key::Home => X11Key::Home,
        Key::End => X11Key::End,
        Key::Left => X11Key::Left,
        Key::Up => X11Key::Up,
        Key::Right => X11Key::Right,
        Key::Down => X11Key::Down,
        Key::PageUp => X11Key::Page_Up,
        Key::PageDown => X11Key::Page_Down,
        Key::Apps => X11Key::Menu,
        Key::CapsLock => X11Key::Caps_Lock,
        Key::LeftShift | Key::RightShift => X11Key::Shift_L,
        Key::LeftCtrl | Key::RightCtrl => X11Key::Control_L,
        Key::LeftAlt | Key::RightAlt => X11Key::Alt_L,
        Key::LWin | Key::RWin => X11Key::Super_L,
        Key::Space => X11Key::space,
        key if (Key::F1..=Key::F24).contains(&key) => {
            // F1 to F24 follow each other in both tables.
            return Some(X11Key::F1.0 as u32 + (key as i32 - Key::F1 as i32) as u32);
        }
        _ => return None,
    };
    Some(symbol.0 as u32)
}

/// The key symbol of the text of a key: Latin-1 is its own key symbol, any other character is
/// its code point with `0x0100_0000` added (the Unicode key symbols of X).
pub(crate) fn keysym_of_char(c: char) -> u32 {
    let code = u32::from(c);
    if (0x20..=0x7e).contains(&code) || (0xa0..=0xff).contains(&code) {
        code
    } else {
        0x0100_0000 + code
    }
}

/// The key symbol of a key event: a key that types no text by its key, else the first character
/// of its text; 0 when there is neither.
pub(crate) fn keysym_of(key: Key, key_symbol: Option<&str>) -> u32 {
    keysym_of_key(key)
        .or_else(|| key_symbol.and_then(|text| text.chars().next()).map(keysym_of_char))
        .unwrap_or(0)
}

/// The key code of the X server (an evdev code plus 8) of a physical key, the hardware key code
/// of libwpe; 0 for a key the X tables do not have.
pub(crate) fn hardware_key_code(physical_key: PhysicalKey) -> u32 {
    if physical_key == PhysicalKey::None {
        return 0;
    }
    (1..=255).find(|code| X11KeyTransform::physical_key_from_scan_code(*code) == physical_key).map_or(0, |code| code as u32)
}

/// The format of a frame of WebKit: its format and alpha for the frame contracts and its format
/// for the import; `None` for a format the import does not take.
pub(crate) fn frame_format(drm_format: u32) -> Option<(FrameFormat, FrameAlpha, PlatformGraphicsExternalImageFormat)> {
    match drm_format {
        DRM_AR24 => Some((FrameFormat::Bgra8, FrameAlpha::Premultiplied, PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm)),
        DRM_XR24 => Some((FrameFormat::Bgra8, FrameAlpha::Opaque, PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm)),
        DRM_AB24 => Some((FrameFormat::Rgba8, FrameAlpha::Premultiplied, PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm)),
        DRM_XB24 => Some((FrameFormat::Rgba8, FrameAlpha::Opaque, PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm)),
        _ => None,
    }
}

/// The size of the view of libwpe for a viewport: its size in device-independent pixels (the
/// device scale factor is set beside it), at least 1 by 1.
pub(crate) fn logical_size(width: u32, height: u32, scale: f64) -> (u32, u32) {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let side = |pixels: u32| ((f64::from(pixels) / scale).round() as u32).max(1);
    (side(width), side(height))
}

/// The script of the top document that reports the caret of the focused editable element (a text
/// field, a text area, an element with `contenteditable`) to the `ferrouiCaret` handler, once a
/// frame at most and only when it changed: `[left, top, width, height]` in CSS pixels of the
/// viewport, or `null` without one. In a contenteditable element the rectangle is the caret's own
/// (the collapsed selection); in a field, whose selection has no geometry, the left edge of the
/// field with its height.
pub(crate) const CARET_SCRIPT: &str = "(function(){\
if(window.__ferrouiCaret||!(window.webkit&&window.webkit.messageHandlers&&window.webkit.messageHandlers.ferrouiCaret))return;\
window.__ferrouiCaret=true;\
var handler=window.webkit.messageHandlers.ferrouiCaret,last='',pending=false;\
var editable=function(e){return !!e&&(e.isContentEditable||e.tagName==='TEXTAREA'||\
(e.tagName==='INPUT'&&/^(text|search|url|tel|email|password|number|)$/i.test(e.type||'')));};\
var measure=function(){pending=false;var e=document.activeElement,text='null';\
if(editable(e)){var r=null,s=window.getSelection();\
if(e.isContentEditable&&s&&s.rangeCount){var range=s.getRangeAt(0).cloneRange();range.collapse(true);\
var rects=range.getClientRects();r=rects.length?rects[0]:range.getBoundingClientRect();}\
if(!r||(r.width===0&&r.height===0)){var b=e.getBoundingClientRect();r={left:b.left,top:b.top,width:1,height:b.height};}\
text=JSON.stringify([r.left,r.top,Math.max(r.width,1),r.height]);}\
if(text!==last){last=text;handler.postMessage(text);}};\
var schedule=function(){if(!pending){pending=true;requestAnimationFrame(measure);}};\
['selectionchange','focusin','focusout','input','keyup','mouseup','scroll'].forEach(function(t){document.addEventListener(t,schedule,true);});\
window.addEventListener('resize',schedule);\
})();";

/// The caret rectangle of a report of `CARET_SCRIPT`, in device-independent pixels of the view;
/// `None` for `null` and for anything that is not four finite numbers with a height.
pub(crate) fn caret_rect(report: &str) -> Option<ferroui_base::Rect> {
    let inner = report.trim().strip_prefix('[')?.strip_suffix(']')?;
    let values: Vec<f64> = inner.split(',').map(|value| value.trim().parse::<f64>()).collect::<Result<_, _>>().ok()?;
    let [left, top, width, height] = values[..] else { return None };
    if !(left.is_finite() && top.is_finite() && width.is_finite() && height.is_finite()) || height <= 0.0 {
        return None;
    }
    Some(ferroui_base::Rect::new(left, top, width.max(1.0), height))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::input::PointerType;
    use ferroui_base::{Point, Vector};

    fn pointer(kind: WebViewPointerEventKind, button: Option<MouseButton>) -> WebViewPointerEvent {
        WebViewPointerEvent {
            kind,
            pointer_id: 0,
            pointer_type: PointerType::Mouse,
            position: Point::new(10.0, 20.0),
            button,
            is_left_button_pressed: button == Some(MouseButton::Left),
            is_middle_button_pressed: false,
            is_right_button_pressed: false,
            modifiers: KeyModifiers::CONTROL | KeyModifiers::SHIFT,
            click_count: 1,
            wheel_delta: Vector::new(0.0, -1.5),
            pressure: 0.5,
        }
    }

    #[test]
    fn pointer_events_become_events_of_libwpe() {
        let pressed = pointer(WebViewPointerEventKind::Pressed, Some(MouseButton::Left));
        assert_eq!(wpe_pointer(&pressed), WpePointer::Pointer { kind: WPE_POINTER_BUTTON, button: 1, state: 1 });
        assert_eq!(
            pointer_modifiers(&pressed),
            WPE_MODIFIER_CONTROL | WPE_MODIFIER_SHIFT | WPE_MODIFIER_BUTTON_LEFT
        );
        let released = pointer(WebViewPointerEventKind::Released, Some(MouseButton::Right));
        assert_eq!(wpe_pointer(&released), WpePointer::Pointer { kind: WPE_POINTER_BUTTON, button: 2, state: 0 });
        assert_eq!(
            wpe_pointer(&pointer(WebViewPointerEventKind::Pressed, Some(MouseButton::Middle))),
            WpePointer::Pointer { kind: WPE_POINTER_BUTTON, button: 3, state: 1 }
        );
        // The side buttons, entering, leaving and the end of a capture give the page nothing.
        assert_eq!(wpe_pointer(&pointer(WebViewPointerEventKind::Pressed, Some(MouseButton::XButton1))), WpePointer::None);
        assert_eq!(wpe_pointer(&pointer(WebViewPointerEventKind::Exited, None)), WpePointer::None);
        assert_eq!(
            wpe_pointer(&pointer(WebViewPointerEventKind::Moved, None)),
            WpePointer::Pointer { kind: WPE_POINTER_MOTION, button: 0, state: 0 }
        );
        // A line of the wheel is 40 pixels, down stays negative.
        assert_eq!(wpe_pointer(&pointer(WebViewPointerEventKind::Wheel, None)), WpePointer::Axis { x: 0.0, y: -60.0 });
    }

    #[test]
    fn keys_become_key_symbols() {
        assert_eq!(keysym_of(Key::Return, None), 0xff0d);
        assert_eq!(keysym_of(Key::Back, Some("\u{8}")), 0xff08);
        assert_eq!(keysym_of(Key::F1, None), 0xffbe);
        assert_eq!(keysym_of(Key::F12, None), 0xffc9);
        assert_eq!(keysym_of(Key::LeftCtrl, None), 0xffe3);
        // Text: Latin-1 is itself, the rest is Unicode.
        assert_eq!(keysym_of(Key::A, Some("a")), u32::from('a'));
        assert_eq!(keysym_of(Key::None, Some("é")), 0xe9);
        assert_eq!(keysym_of(Key::None, Some("€")), 0x0100_20ac);
        assert_eq!(keysym_of(Key::A, None), 0);
        assert_eq!(key_modifiers(KeyModifiers::ALT | KeyModifiers::META), WPE_MODIFIER_ALT | WPE_MODIFIER_META);
    }

    #[test]
    fn physical_keys_become_key_codes_of_the_x_server() {
        // The key codes of the X server are the evdev codes plus 8: Escape is 9, A is 38.
        assert_eq!(hardware_key_code(PhysicalKey::Escape), 9);
        assert_eq!(hardware_key_code(PhysicalKey::A), 38);
        assert_eq!(hardware_key_code(PhysicalKey::None), 0);
    }

    #[test]
    fn the_formats_of_webkit_are_imported_and_others_refused() {
        assert_eq!(
            frame_format(DRM_AR24),
            Some((FrameFormat::Bgra8, FrameAlpha::Premultiplied, PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm))
        );
        assert_eq!(frame_format(DRM_XB24).map(|format| format.1), Some(FrameAlpha::Opaque));
        // NV12 is a video format: no page is rendered in it.
        assert_eq!(frame_format(0x3231_564e), None);
    }

    #[test]
    fn the_view_has_the_size_of_the_page_in_device_independent_pixels() {
        assert_eq!(logical_size(1600, 1200, 2.0), (800, 600));
        assert_eq!(logical_size(1001, 1, 1.5), (667, 1));
        assert_eq!(logical_size(0, 0, 1.0), (1, 1));
        assert_eq!(logical_size(100, 100, f64::NAN), (100, 100));
    }

    #[test]
    fn caret_reports() {
        assert_eq!(caret_rect("[10,20.5,1,16]"), Some(ferroui_base::Rect::new(10.0, 20.5, 1.0, 16.0)));
        assert_eq!(caret_rect(" [ -3 , 4 , 0 , 12 ] "), Some(ferroui_base::Rect::new(-3.0, 4.0, 1.0, 12.0)));
        assert_eq!(caret_rect("null"), None);
        assert_eq!(caret_rect("[1,2,3]"), None);
        assert_eq!(caret_rect("[1,2,3,0]"), None);
        assert_eq!(caret_rect("[1,x,3,4]"), None);
        assert!(CARET_SCRIPT.contains("messageHandlers.ferrouiCaret"));
        assert!(!CARET_SCRIPT.contains('\n'));
    }
}
