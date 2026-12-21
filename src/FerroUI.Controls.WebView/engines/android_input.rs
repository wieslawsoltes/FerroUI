//! What the frame modes of the Android engine (#1754) give the Java `FrameHost`: the input of
//! the control as the numbers of `MotionEvent` and `KeyEvent`, and the script that reports the
//! caret of the focused editable element. Functions of values, so that they are tested on any
//! system.

use crate::frames::{WebViewPointerEvent, WebViewPointerEventKind};
use ferroui_base::input::{Key, KeyModifiers, PointerType};
use ferroui_base::Rect;

// The kinds of a pointer event, as `FrameHost` numbers them.
pub(crate) const POINTER_ENTERED: i32 = 0;
pub(crate) const POINTER_EXITED: i32 = 1;
pub(crate) const POINTER_MOVED: i32 = 2;
pub(crate) const POINTER_PRESSED: i32 = 3;
pub(crate) const POINTER_RELEASED: i32 = 4;
pub(crate) const POINTER_WHEEL: i32 = 5;
pub(crate) const POINTER_CANCELLED: i32 = 6;

// The kinds of pointer, as `FrameHost` numbers them.
pub(crate) const DEVICE_MOUSE: i32 = 0;
pub(crate) const DEVICE_TOUCH: i32 = 1;
pub(crate) const DEVICE_PEN: i32 = 2;

/// `MotionEvent.BUTTON_PRIMARY`, `BUTTON_SECONDARY` and `BUTTON_TERTIARY`.
const BUTTON_PRIMARY: i32 = 1;
const BUTTON_SECONDARY: i32 = 2;
const BUTTON_TERTIARY: i32 = 4;

/// The kind of a pointer event for `FrameHost.pointer`.
pub(crate) fn pointer_kind(kind: WebViewPointerEventKind) -> i32 {
    match kind {
        WebViewPointerEventKind::Entered => POINTER_ENTERED,
        WebViewPointerEventKind::Exited => POINTER_EXITED,
        WebViewPointerEventKind::Moved => POINTER_MOVED,
        WebViewPointerEventKind::Pressed => POINTER_PRESSED,
        WebViewPointerEventKind::Released => POINTER_RELEASED,
        WebViewPointerEventKind::Wheel => POINTER_WHEEL,
        WebViewPointerEventKind::CaptureLost => POINTER_CANCELLED,
    }
}

/// The kind of pointer for `FrameHost.pointer`.
pub(crate) fn pointer_device(pointer_type: PointerType) -> i32 {
    match pointer_type {
        PointerType::Mouse => DEVICE_MOUSE,
        PointerType::Pen => DEVICE_PEN,
        _ => DEVICE_TOUCH,
    }
}

/// The `MotionEvent` button state of a pointer event.
pub(crate) fn button_state(event: &WebViewPointerEvent) -> i32 {
    let mut state = 0;
    if event.is_left_button_pressed {
        state |= BUTTON_PRIMARY;
    }
    if event.is_right_button_pressed {
        state |= BUTTON_SECONDARY;
    }
    if event.is_middle_button_pressed {
        state |= BUTTON_TERTIARY;
    }
    state
}

/// `KeyEvent.META_SHIFT_ON`, `META_ALT_ON`, `META_CTRL_ON` and `META_META_ON`.
pub(crate) fn meta_state(modifiers: KeyModifiers) -> i32 {
    let mut state = 0;
    for (modifier, meta) in [
        (KeyModifiers::SHIFT, 0x1),
        (KeyModifiers::ALT, 0x2),
        (KeyModifiers::CONTROL, 0x1000),
        (KeyModifiers::META, 0x10000),
    ] {
        if modifiers.contains(modifier) {
            state |= meta;
        }
    }
    state
}

/// The `KeyEvent` key code of a key, for the keys a page reads; `None` for the others.
pub(crate) fn key_code(key: Key) -> Option<i32> {
    let index = key as i32;
    if (Key::A as i32..=Key::Z as i32).contains(&index) {
        // KEYCODE_A is 29.
        return Some(29 + index - Key::A as i32);
    }
    if (Key::D0 as i32..=Key::D9 as i32).contains(&index) {
        // KEYCODE_0 is 7.
        return Some(7 + index - Key::D0 as i32);
    }
    if (Key::F1 as i32..=Key::F12 as i32).contains(&index) {
        // KEYCODE_F1 is 131.
        return Some(131 + index - Key::F1 as i32);
    }
    Some(match key {
        Key::Return => 66,
        Key::Escape => 111,
        Key::Back => 67,
        Key::Delete => 112,
        Key::Tab => 61,
        Key::Space => 62,
        Key::Up => 19,
        Key::Down => 20,
        Key::Left => 21,
        Key::Right => 22,
        Key::Home => 122,
        Key::End => 123,
        Key::PageUp => 92,
        Key::PageDown => 93,
        Key::Insert => 124,
        Key::OemPlus => 70,
        Key::OemMinus => 69,
        Key::OemComma => 55,
        Key::OemPeriod => 56,
        Key::OemQuestion => 76,
        _ => return None,
    })
}

/// The size of the page in pixels for a size in device pixels: at least one pixel each way.
pub(crate) fn page_size(width: u32, height: u32) -> (i32, i32) {
    let clamp = |value: u32| i32::try_from(value).unwrap_or(i32::MAX).max(1);
    (clamp(width), clamp(height))
}

/// The script that reports, in the frame modes, where the caret of the focused editable element
/// is (`ferrouiFrameHost.editing`, in CSS pixels of the page, which are device-independent pixels
/// at the default zoom) and when no editable element has the focus (`editingEnded`).
pub(crate) const CARET_SCRIPT: &str = "(function(){\
var h=window.ferrouiFrameHost;if(!h){return;}\
function editable(e){return !!e&&(e.isContentEditable||e.tagName==='TEXTAREA'||(e.tagName==='INPUT'&&\
!/^(button|checkbox|color|file|hidden|image|radio|range|reset|submit)$/i.test(e.type)));}\
function report(){var e=document.activeElement;if(!editable(e)){h.editingEnded();return;}\
var r=e.getBoundingClientRect();var s=window.getSelection();\
if(s&&s.rangeCount){var c=s.getRangeAt(0).getBoundingClientRect();if(c.width||c.height){r=c;}}\
h.editing(r.left,r.top,Math.max(r.width,1),Math.max(r.height,1));}\
document.addEventListener('focusin',report,true);\
document.addEventListener('focusout',function(){setTimeout(report,0);},true);\
document.addEventListener('selectionchange',report,true);})();";

/// The rectangle of `x,y,width,height`, as the frame host reports a caret; `None` for anything
/// else.
pub(crate) fn caret_rect(text: &str) -> Option<Rect> {
    let values: Vec<f64> =
        text.split(',').map(|value| value.trim().parse().ok()).collect::<Option<_>>()?;
    match values[..] {
        [x, y, width, height] if values.iter().all(|value| value.is_finite()) => {
            Some(Rect::new(x, y, width.max(0.0), height.max(0.0)))
        }
        _ => None,
    }
}

/// The script that types `text` into the focused editable element of the page.
pub(crate) fn insert_text_script(text: &str) -> String {
    format!("document.execCommand('insertText',false,{});", crate::json::quote(text))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::{Point, Vector};

    fn event(kind: WebViewPointerEventKind) -> WebViewPointerEvent {
        WebViewPointerEvent {
            kind,
            pointer_id: 1,
            pointer_type: PointerType::Mouse,
            position: Point::new(10.0, 20.0),
            button: None,
            is_left_button_pressed: false,
            is_middle_button_pressed: false,
            is_right_button_pressed: false,
            modifiers: KeyModifiers::NONE,
            click_count: 0,
            wheel_delta: Vector::default(),
            pressure: 0.5,
        }
    }

    #[test]
    fn every_pointer_event_has_a_kind_of_the_host() {
        let kinds = [
            (WebViewPointerEventKind::Entered, POINTER_ENTERED),
            (WebViewPointerEventKind::Exited, POINTER_EXITED),
            (WebViewPointerEventKind::Moved, POINTER_MOVED),
            (WebViewPointerEventKind::Pressed, POINTER_PRESSED),
            (WebViewPointerEventKind::Released, POINTER_RELEASED),
            (WebViewPointerEventKind::Wheel, POINTER_WHEEL),
            (WebViewPointerEventKind::CaptureLost, POINTER_CANCELLED),
        ];
        for (kind, expected) in kinds {
            assert_eq!(pointer_kind(kind), expected, "{kind:?}");
        }
        assert_eq!(pointer_device(PointerType::Mouse), DEVICE_MOUSE);
        assert_eq!(pointer_device(PointerType::Touch), DEVICE_TOUCH);
        assert_eq!(pointer_device(PointerType::Pen), DEVICE_PEN);
    }

    #[test]
    fn the_buttons_are_the_button_state_of_a_motion_event() {
        let mut pressed = event(WebViewPointerEventKind::Pressed);
        assert_eq!(button_state(&pressed), 0);
        pressed.is_left_button_pressed = true;
        assert_eq!(button_state(&pressed), 1);
        pressed.is_right_button_pressed = true;
        pressed.is_middle_button_pressed = true;
        assert_eq!(button_state(&pressed), 7);
    }

    #[test]
    fn keys_and_modifiers_are_those_of_a_key_event() {
        assert_eq!(key_code(Key::A), Some(29));
        assert_eq!(key_code(Key::Z), Some(54));
        assert_eq!(key_code(Key::D5), Some(12));
        assert_eq!(key_code(Key::F12), Some(142));
        assert_eq!(key_code(Key::Back), Some(67));
        assert_eq!(key_code(Key::Delete), Some(112));
        assert_eq!(key_code(Key::Return), Some(66));
        assert_eq!(key_code(Key::None), None);
        assert_eq!(meta_state(KeyModifiers::CONTROL | KeyModifiers::SHIFT), 0x1001);
        assert_eq!(meta_state(KeyModifiers::NONE), 0);
    }

    #[test]
    fn a_page_has_at_least_one_pixel() {
        assert_eq!(page_size(0, 0), (1, 1));
        assert_eq!(page_size(1080, 2000), (1080, 2000));
        assert_eq!(page_size(u32::MAX, 5), (i32::MAX, 5));
    }

    #[test]
    fn a_caret_is_four_numbers() {
        assert_eq!(caret_rect("10.5,20,1,18"), Some(Rect::new(10.5, 20.0, 1.0, 18.0)));
        assert_eq!(caret_rect(" 1 , 2 , -3 , 4 "), Some(Rect::new(1.0, 2.0, 0.0, 4.0)));
        assert_eq!(caret_rect("1,2,3"), None);
        assert_eq!(caret_rect("a,b,c,d"), None);
        assert_eq!(caret_rect("NaN,0,1,1"), None);
        assert_eq!(caret_rect(""), None);
    }

    #[test]
    fn typed_text_is_quoted_into_the_script() {
        assert_eq!(insert_text_script("a\"b"), "document.execCommand('insertText',false,\"a\\\"b\");");
        assert!(CARET_SCRIPT.contains("ferrouiFrameHost"));
        assert!(CARET_SCRIPT.contains("editingEnded"));
    }
}
