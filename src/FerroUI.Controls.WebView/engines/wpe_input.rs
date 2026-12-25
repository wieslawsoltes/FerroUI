//! What the WPE WebKit engine (#1753, `linux_wpe.rs`) gives the view backend of libwpe for the
//! input of the control, and what it reads from the DMA-BUF frames of WPEBackend-fdo: the pure
//! mappings, tested on any Linux host without the libraries. Also the composition its input
//! method context shows in the page ([`Preedit`]), the class layout that context is registered
//! against, the proxy and profile of a view of its own, and the PNG of a snapshot.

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

/// `WPEModifiers` pointer button flags of WPE Platform 2.0 (`WPEEvent.h`).
pub(crate) const WPE_PLATFORM_MODIFIER_BUTTON1: u32 = 1 << 8;
pub(crate) const WPE_PLATFORM_MODIFIER_BUTTON2: u32 = 1 << 9;
pub(crate) const WPE_PLATFORM_MODIFIER_BUTTON3: u32 = 1 << 10;

/// `WPEEventType` values of WPE Platform 2.0 (`WPEEvent.h`).
pub(crate) const WPE_PLATFORM_EVENT_POINTER_DOWN: i32 = 1;
pub(crate) const WPE_PLATFORM_EVENT_POINTER_UP: i32 = 2;
pub(crate) const WPE_PLATFORM_EVENT_POINTER_MOVE: i32 = 3;
pub(crate) const WPE_PLATFORM_EVENT_KEYBOARD_KEY_DOWN: i32 = 7;
pub(crate) const WPE_PLATFORM_EVENT_KEYBOARD_KEY_UP: i32 = 8;

/// `WPEInputSource` values of WPE Platform 2.0 (`WPEEvent.h`).
pub(crate) const WPE_PLATFORM_INPUT_SOURCE_MOUSE: i32 = 0;
pub(crate) const WPE_PLATFORM_INPUT_SOURCE_KEYBOARD: i32 = 2;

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

/// The modifiers of a pointer event in WPE Platform 2.0 (`WPEModifiers`): keyboard bits `0..3`
/// match libwpe, while pointer buttons 1/2/3 (left/middle/right) live at bits `8..10`.
pub(crate) fn platform_pointer_modifiers(event: &WebViewPointerEvent) -> u32 {
    let mut wpe = key_modifiers(event.modifiers);
    if event.is_left_button_pressed {
        wpe |= WPE_PLATFORM_MODIFIER_BUTTON1;
    }
    if event.is_middle_button_pressed {
        wpe |= WPE_PLATFORM_MODIFIER_BUTTON2;
    }
    if event.is_right_button_pressed {
        wpe |= WPE_PLATFORM_MODIFIER_BUTTON3;
    }
    wpe
}

/// The button number of WPE Platform 2.0 (`WPE_BUTTON_PRIMARY = 1`, `WPE_BUTTON_MIDDLE = 2`,
/// `WPE_BUTTON_SECONDARY = 3`).
pub(crate) fn platform_pointer_button(button: Option<MouseButton>) -> Option<u32> {
    match button? {
        MouseButton::Left => Some(1),
        MouseButton::Middle => Some(2),
        MouseButton::Right => Some(3),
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

// --- The composition of the input method (`WebKitInputMethodContext`) ---------------------------

/// The signals of `WebKitInputMethodContext` the engine emits for a composition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PreeditSignal {
    /// `preedit-started`: a composition begins.
    Started,
    /// `preedit-changed`: WebKit reads the composition again (`get_preedit`).
    Changed,
    /// `preedit-finished`: the composition ended without a commit (WebKit removes it).
    Finished,
}

/// The composition the input method context of a view shows in the page: what `get_preedit`
/// answers, and the signals each change needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Preedit {
    text: String,
    /// The cursor in the composition, in characters (what `get_preedit` gives).
    cursor: u32,
    /// A composition is shown (`preedit-started` was emitted and nothing ended it).
    active: bool,
    /// WebKit takes compositions (`set_enable_preedit`); `true` until it says otherwise.
    enabled: bool,
}

impl Default for Preedit {
    fn default() -> Self {
        Self { text: String::new(), cursor: 0, active: false, enabled: true }
    }
}

impl Preedit {
    /// The composition WebKit reads.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// The cursor in the composition, in characters.
    pub(crate) fn cursor(&self) -> u32 {
        self.cursor
    }

    /// The input method composes `text` with the cursor at `cursor` (UTF-16 units; `None` at the
    /// end), or ends the composition (`None` or empty text). The signals to emit, in order.
    pub(crate) fn set(&mut self, text: Option<&str>, cursor: Option<i32>) -> Vec<PreeditSignal> {
        match text.filter(|text| !text.is_empty()) {
            Some(text) if self.enabled => {
                let mut signals = Vec::new();
                if !self.active {
                    self.active = true;
                    signals.push(PreeditSignal::Started);
                }
                self.text = text.to_owned();
                self.cursor = preedit_cursor(text, cursor);
                signals.push(PreeditSignal::Changed);
                signals
            }
            _ => self.finish(),
        }
    }

    /// Ends a shown composition: emptied, then finished.
    fn finish(&mut self) -> Vec<PreeditSignal> {
        self.text.clear();
        self.cursor = 0;
        if std::mem::replace(&mut self.active, false) {
            vec![PreeditSignal::Changed, PreeditSignal::Finished]
        } else {
            Vec::new()
        }
    }

    /// The input method commits text. `true` when a composition is shown: the text goes through
    /// the `committed` signal, which replaces it; otherwise the engine inserts the text itself.
    pub(crate) fn commit(&mut self) -> bool {
        self.text.clear();
        self.cursor = 0;
        std::mem::replace(&mut self.active, false)
    }

    /// WebKit took or refused compositions (`set_enable_preedit`); a shown one ends when it
    /// refuses them.
    pub(crate) fn set_enabled(&mut self, enabled: bool) -> Vec<PreeditSignal> {
        self.enabled = enabled;
        if enabled {
            Vec::new()
        } else {
            self.finish()
        }
    }

    /// WebKit reset the context (`reset`): it dropped the composition itself.
    pub(crate) fn reset(&mut self) {
        self.text.clear();
        self.cursor = 0;
        self.active = false;
    }
}

/// The cursor of a composition in characters, from UTF-16 units (`None`, or past the end, is
/// the end; inside a surrogate pair, after it).
pub(crate) fn preedit_cursor(text: &str, cursor: Option<i32>) -> u32 {
    let characters = text.chars().count() as u32;
    let Some(cursor) = cursor.and_then(|cursor| usize::try_from(cursor).ok()) else {
        return characters;
    };
    let mut units = 0;
    for (index, character) in text.chars().enumerate() {
        if units >= cursor {
            return index as u32;
        }
        units += character.len_utf16();
    }
    characters
}

/// The virtual functions of `WebKitInputMethodContextClass` after the five signal handlers that
/// follow `GObjectClass`: their slot numbers.
pub(crate) const IM_SET_ENABLE_PREEDIT: usize = 5;
pub(crate) const IM_GET_PREEDIT: usize = 6;
pub(crate) const IM_FILTER_KEY_EVENT: usize = 7;
pub(crate) const IM_NOTIFY_FOCUS_IN: usize = 8;
pub(crate) const IM_NOTIFY_FOCUS_OUT: usize = 9;
pub(crate) const IM_NOTIFY_CURSOR_AREA: usize = 10;
pub(crate) const IM_NOTIFY_SURROUNDING: usize = 11;
pub(crate) const IM_RESET: usize = 12;
/// The function slots of `WebKitInputMethodContextClass`: 5 signal handlers and 8 virtual
/// functions, then 8 reserved slots (the 1.x APIs) or 16 (the 2.0 API).
const IM_SLOTS: usize = 13;

/// The offset of each slot of `WebKitInputMethodContextClass` in bytes, when the class size the
/// type system reports for it is that of `GObjectClass` (`gobject_class_size`) and the slots of
/// the WebKit versions this engine knows; `None` for any other layout, and the context is not
/// used.
pub(crate) fn input_method_class_slots(
    gobject_class_size: usize,
    class_size: usize,
    word: usize,
) -> Option<[usize; IM_SLOTS]> {
    let known = [8, 16].iter().any(|reserved| class_size == gobject_class_size + (IM_SLOTS + reserved) * word);
    if !known || gobject_class_size % word != 0 {
        return None;
    }
    Some(std::array::from_fn(|slot| gobject_class_size + slot * word))
}

// --- A web view of its own: proxy and profile ------------------------------------------------------

/// The proxy of a view as libsoup takes it: the address `scheme://host:port` (`socks` is
/// `socks5`, an IPv6 host in brackets) and the hosts that do not go through it (trimmed, empty
/// ones left out); `None` when the server is not a proxy address.
pub(crate) fn proxy_settings(server: &str, bypass_list: &[String]) -> Option<(String, Vec<String>)> {
    let (scheme, host, port) = super::proxy_parts(server)?;
    let scheme = if scheme == "socks" { "socks5".to_owned() } else { scheme };
    let host = if host.contains(':') { format!("[{host}]") } else { host };
    let ignore =
        bypass_list.iter().map(|host| host.trim()).filter(|host| !host.is_empty()).map(str::to_owned).collect();
    Some((format!("{scheme}://{host}:{port}"), ignore))
}

/// The data and cache folders of a profile folder: the folder itself and its `cache` folder, as
/// the WebKitGTK engine has them.
pub(crate) fn profile_folders(folder: &std::path::Path) -> (String, String) {
    (folder.to_string_lossy().into_owned(), folder.join("cache").to_string_lossy().into_owned())
}

// --- Snapshots ---------------------------------------------------------------------------------

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in bytes.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

/// A zlib stream of stored deflate blocks: valid for every decoder, without compression.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let blocks = data.len().div_ceil(0xffff).max(1);
    let mut out = Vec::with_capacity(data.len() + blocks * 5 + 6);
    out.extend_from_slice(&[0x78, 0x01]);
    let mut chunks = data.chunks(0xffff).peekable();
    if chunks.peek().is_none() {
        out.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
    }
    while let Some(chunk) = chunks.next() {
        let last = chunks.peek().is_none();
        let length = chunk.len() as u16;
        out.push(u8::from(last));
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(&(!length).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

fn png_chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

/// The PNG of a snapshot of WebKit (`WebKitImage`: BGRA8888 with premultiplied alpha, `stride`
/// bytes a row), 8-bit RGBA with straight alpha; `None` when the pixels are fewer than the size
/// says.
pub(crate) fn png_of_bgra(width: u32, height: u32, stride: usize, pixels: &[u8]) -> Option<Vec<u8>> {
    let (columns, rows) = (width as usize, height as usize);
    if columns == 0 || rows == 0 || stride < columns * 4 || pixels.len() < stride * (rows - 1) + columns * 4 {
        return None;
    }
    let mut raw = Vec::with_capacity(rows * (columns * 4 + 1));
    for row in pixels.chunks(stride).take(rows) {
        raw.push(0); // the filter of the row: none
        for pixel in row[..columns * 4].chunks_exact(4) {
            let (blue, green, red, alpha) = (pixel[0], pixel[1], pixel[2], pixel[3]);
            let straight = |value: u8| match alpha {
                0 => 0,
                255 => value,
                _ => ((u32::from(value) * 255 + u32::from(alpha) / 2) / u32::from(alpha)).min(255) as u8,
            };
            raw.extend_from_slice(&[straight(red), straight(green), straight(blue), alpha]);
        }
    }
    let mut out = Vec::with_capacity(raw.len() + 128);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]); // 8 bits, RGBA, deflate, adaptive filters, no interlace
    png_chunk(&mut out, b"IHDR", &header);
    png_chunk(&mut out, b"IDAT", &zlib_stored(&raw));
    png_chunk(&mut out, b"IEND", &[]);
    Some(out)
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

    #[test]
    fn a_composition_starts_changes_and_finishes() {
        let mut preedit = Preedit::default();
        assert_eq!(preedit.set(Some("ka"), Some(2)), [PreeditSignal::Started, PreeditSignal::Changed]);
        assert_eq!((preedit.text(), preedit.cursor()), ("ka", 2));
        assert_eq!(preedit.set(Some("かな"), Some(1)), [PreeditSignal::Changed]);
        assert_eq!((preedit.text(), preedit.cursor()), ("かな", 1));
        // Emptied or ended: WebKit removes it.
        assert_eq!(preedit.set(Some(""), None), [PreeditSignal::Changed, PreeditSignal::Finished]);
        assert_eq!(preedit.text(), "");
        assert_eq!(preedit.set(None, None), Vec::<PreeditSignal>::new());
    }

    #[test]
    fn a_commit_replaces_a_shown_composition_and_otherwise_is_inserted() {
        let mut preedit = Preedit::default();
        assert!(!preedit.commit(), "no composition: the engine inserts the text");
        preedit.set(Some("ni"), None);
        assert!(preedit.commit(), "the committed signal replaces the composition");
        assert_eq!(preedit.text(), "");
        // The end of the composition that follows the commit emits nothing more.
        assert_eq!(preedit.set(None, None), Vec::<PreeditSignal>::new());
    }

    #[test]
    fn webkit_can_refuse_compositions_and_reset_them() {
        let mut preedit = Preedit::default();
        preedit.set(Some("a"), None);
        assert_eq!(preedit.set_enabled(false), [PreeditSignal::Changed, PreeditSignal::Finished]);
        assert_eq!(preedit.set(Some("b"), None), Vec::<PreeditSignal>::new(), "refused: nothing is shown");
        assert_eq!(preedit.set_enabled(true), Vec::<PreeditSignal>::new());
        assert_eq!(preedit.set(Some("c"), None), [PreeditSignal::Started, PreeditSignal::Changed]);
        preedit.reset();
        assert_eq!(preedit.text(), "");
        assert_eq!(preedit.set(Some("d"), None), [PreeditSignal::Started, PreeditSignal::Changed]);
    }

    #[test]
    fn the_cursor_of_a_composition_is_counted_in_characters() {
        assert_eq!(preedit_cursor("abc", Some(1)), 1);
        assert_eq!(preedit_cursor("abc", None), 3);
        assert_eq!(preedit_cursor("abc", Some(9)), 3);
        assert_eq!(preedit_cursor("abc", Some(-1)), 3);
        // A character outside the BMP is two UTF-16 units and one character.
        assert_eq!(preedit_cursor("a😀b", Some(3)), 2);
        assert_eq!(preedit_cursor("a😀b", Some(2)), 2, "inside the pair: after it");
        assert_eq!(preedit_cursor("かな", Some(1)), 1);
    }

    #[test]
    fn the_input_method_class_is_used_only_in_a_known_layout() {
        // 64-bit: GObjectClass is 136 bytes; 13 slots and 8 or 16 reserved ones follow.
        let slots = input_method_class_slots(136, 136 + 21 * 8, 8).expect("the 1.x layout");
        assert_eq!(slots[IM_SET_ENABLE_PREEDIT], 136 + 5 * 8);
        assert_eq!(slots[IM_GET_PREEDIT], 184);
        assert_eq!(slots[IM_RESET], 232);
        assert!(input_method_class_slots(136, 136 + 29 * 8, 8).is_some(), "the 2.0 layout");
        assert_eq!(input_method_class_slots(136, 136 + 22 * 8, 8), None);
        // 32-bit: 68 bytes, 4-byte slots.
        assert_eq!(input_method_class_slots(68, 68 + 21 * 4, 4).map(|slots| slots[IM_GET_PREEDIT]), Some(92));
    }

    #[test]
    fn proxies_and_profiles_of_a_view() {
        assert_eq!(
            proxy_settings("socks://[::1]:9050", &[" localhost ".to_owned(), String::new()]),
            Some(("socks5://[::1]:9050".to_owned(), vec!["localhost".to_owned()]))
        );
        assert_eq!(proxy_settings("proxy.example:3128", &[]), Some(("http://proxy.example:3128".to_owned(), vec![])));
        assert_eq!(proxy_settings("ftp://proxy.example", &[]), None);
        let (data, cache) = profile_folders(std::path::Path::new("/tmp/profile"));
        assert_eq!((data.as_str(), cache.as_str()), ("/tmp/profile", "/tmp/profile/cache"));
    }

    /// The bytes of a zlib stream of stored blocks.
    fn inflate_stored(stream: &[u8]) -> Vec<u8> {
        assert_eq!(&stream[..2], &[0x78, 0x01]);
        let (mut at, mut out) = (2, Vec::new());
        loop {
            let last = stream[at] & 1 == 1;
            assert_eq!(stream[at] & 6, 0, "a stored block");
            let length = u16::from_le_bytes([stream[at + 1], stream[at + 2]]);
            assert_eq!(!length, u16::from_le_bytes([stream[at + 3], stream[at + 4]]));
            out.extend_from_slice(&stream[at + 5..at + 5 + usize::from(length)]);
            at += 5 + usize::from(length);
            if last {
                break;
            }
        }
        assert_eq!(u32::from_be_bytes(stream[at..at + 4].try_into().unwrap()), adler32(&out));
        out
    }

    /// The chunks of a PNG, their CRCs checked.
    fn chunks(png: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        let (mut at, mut out) = (8, Vec::new());
        while at < png.len() {
            let length = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
            let kind: [u8; 4] = png[at + 4..at + 8].try_into().unwrap();
            let data = png[at + 8..at + 8 + length].to_vec();
            let crc = u32::from_be_bytes(png[at + 8 + length..at + 12 + length].try_into().unwrap());
            assert_eq!(crc, crc32(&png[at + 4..at + 8 + length]));
            out.push((kind, data));
            at += 12 + length;
        }
        out
    }

    #[test]
    fn a_snapshot_is_a_png_with_straight_alpha() {
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
        // 2 by 2, rows of 12 bytes (4 of padding): opaque red, half-transparent premultiplied
        // green, transparent, opaque white.
        let pixels = [
            0, 0, 255, 255, 0, 128, 0, 128, 9, 9, 9, 9, //
            0, 0, 0, 0, 255, 255, 255, 255, 9, 9, 9, 9,
        ];
        let png = png_of_bgra(2, 2, 12, &pixels).expect("a PNG");
        let chunks = chunks(&png);
        let kinds: Vec<&[u8; 4]> = chunks.iter().map(|(kind, _)| kind).collect();
        assert_eq!(kinds, [b"IHDR", b"IDAT", b"IEND"]);
        assert_eq!(chunks[0].1, [0, 0, 0, 2, 0, 0, 0, 2, 8, 6, 0, 0, 0]);
        assert_eq!(
            inflate_stored(&chunks[1].1),
            [0, 255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 0, 0, 0, 255, 255, 255, 255]
        );
        // Fewer pixels than the size says, or no size.
        assert_eq!(png_of_bgra(2, 2, 12, &pixels[..19]), None);
        assert_eq!(png_of_bgra(0, 2, 12, &pixels), None);
        assert_eq!(png_of_bgra(2, 2, 4, &pixels), None);
    }

    #[test]
    fn large_snapshots_take_several_stored_blocks() {
        let data: Vec<u8> = (0..200_000u32).map(|value| value as u8).collect();
        assert_eq!(inflate_stored(&zlib_stored(&data)), data);
        assert_eq!(inflate_stored(&zlib_stored(&[])), Vec::<u8>::new());
    }

    #[test]
    fn platform_pointer_buttons_and_modifiers_follow_wpe_platform_2_0_abi() {
        assert_eq!(platform_pointer_button(Some(MouseButton::Left)), Some(1));
        assert_eq!(platform_pointer_button(Some(MouseButton::Middle)), Some(2));
        assert_eq!(platform_pointer_button(Some(MouseButton::Right)), Some(3));
        assert_eq!(platform_pointer_button(None), None);
        let event = WebViewPointerEvent {
            kind: WebViewPointerEventKind::Moved,
            pointer_id: 1,
            pointer_type: ferroui_base::input::PointerType::Mouse,
            position: ferroui_base::Point::new(10.0, 20.0),
            button: None,
            wheel_delta: ferroui_base::Vector::ZERO,
            modifiers: KeyModifiers::CONTROL | KeyModifiers::SHIFT,
            is_left_button_pressed: true,
            is_right_button_pressed: true,
            is_middle_button_pressed: false,
            click_count: 0,
            pressure: 0.0,
        };
        let mods = platform_pointer_modifiers(&event);
        assert_eq!(
            mods,
            WPE_MODIFIER_CONTROL | WPE_MODIFIER_SHIFT | WPE_PLATFORM_MODIFIER_BUTTON1 | WPE_PLATFORM_MODIFIER_BUTTON3
        );
    }
}
