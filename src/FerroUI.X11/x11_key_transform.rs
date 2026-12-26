//! The key tables of the X11 platform: the physical key of a scan code of the X
//! server and the key of a key symbol.

use crate::keysyms::X11Key;
use ferroui_windowing_contracts::input::{Key, PhysicalKey};

/// Translates the scan codes and the key symbols of the X server.
pub struct X11KeyTransform;

impl X11KeyTransform {
    /// The physical key of a scan code of the X server, `PhysicalKey::None` for a scan
    /// code outside of 1 to 255 and for one without a physical key.
    pub fn physical_key_from_scan_code(scan_code: i32) -> PhysicalKey {
        ferroui_linux_common::physical_key_from_scan_code(scan_code)
    }

    /// The key of a key symbol, `Key::None` for a key symbol without a key.
    pub fn key_from_x11_key(key: X11Key) -> Key {
        match key {
            X11Key::Cancel => Key::Cancel,
            X11Key::BackSpace => Key::Back,
            X11Key::Tab => Key::Tab,
            X11Key::Linefeed => Key::LineFeed,
            X11Key::Clear => Key::Clear,
            X11Key::Return => Key::Return,
            X11Key::KP_Enter => Key::Return,
            X11Key::Pause => Key::Pause,
            X11Key::Caps_Lock => Key::CapsLock,
            // X11Key::? => Key::HangulMode,
            // X11Key::? => Key::JunjaMode,
            // X11Key::? => Key::FinalMode,
            // X11Key::? => Key::KanjiMode,
            X11Key::Escape => Key::Escape,
            // X11Key::? => Key::ImeConvert,
            // X11Key::? => Key::ImeNonConvert,
            // X11Key::? => Key::ImeAccept,
            // X11Key::? => Key::ImeModeChange,
            X11Key::space => Key::Space,
            X11Key::Prior => Key::Prior,
            X11Key::KP_Prior => Key::Prior,
            X11Key::Page_Down => Key::PageDown,
            X11Key::KP_Page_Down => Key::PageDown,
            X11Key::End => Key::End,
            X11Key::KP_End => Key::End,
            X11Key::Home => Key::Home,
            X11Key::KP_Home => Key::Home,
            X11Key::Left => Key::Left,
            X11Key::KP_Left => Key::Left,
            X11Key::Up => Key::Up,
            X11Key::KP_Up => Key::Up,
            X11Key::Right => Key::Right,
            X11Key::KP_Right => Key::Right,
            X11Key::Down => Key::Down,
            X11Key::KP_Down => Key::Down,
            X11Key::Select => Key::Select,
            X11Key::Print => Key::Print,
            X11Key::Execute => Key::Execute,
            // X11Key::? => Key::Snapshot,
            X11Key::Insert => Key::Insert,
            X11Key::KP_Insert => Key::Insert,
            X11Key::Delete => Key::Delete,
            X11Key::KP_Delete => Key::Delete,
            X11Key::Help => Key::Help,
            X11Key::A => Key::A,
            X11Key::B => Key::B,
            X11Key::C => Key::C,
            X11Key::D => Key::D,
            X11Key::E => Key::E,
            X11Key::F => Key::F,
            X11Key::G => Key::G,
            X11Key::H => Key::H,
            X11Key::I => Key::I,
            X11Key::J => Key::J,
            X11Key::K => Key::K,
            X11Key::L => Key::L,
            X11Key::M => Key::M,
            X11Key::N => Key::N,
            X11Key::O => Key::O,
            X11Key::P => Key::P,
            X11Key::Q => Key::Q,
            X11Key::R => Key::R,
            X11Key::S => Key::S,
            X11Key::T => Key::T,
            X11Key::U => Key::U,
            X11Key::V => Key::V,
            X11Key::W => Key::W,
            X11Key::X => Key::X,
            X11Key::Y => Key::Y,
            X11Key::Z => Key::Z,
            X11Key::a => Key::A,
            X11Key::b => Key::B,
            X11Key::c => Key::C,
            X11Key::d => Key::D,
            X11Key::e => Key::E,
            X11Key::f => Key::F,
            X11Key::g => Key::G,
            X11Key::h => Key::H,
            X11Key::i => Key::I,
            X11Key::j => Key::J,
            X11Key::k => Key::K,
            X11Key::l => Key::L,
            X11Key::m => Key::M,
            X11Key::n => Key::N,
            X11Key::o => Key::O,
            X11Key::p => Key::P,
            X11Key::q => Key::Q,
            X11Key::r => Key::R,
            X11Key::s => Key::S,
            X11Key::t => Key::T,
            X11Key::u => Key::U,
            X11Key::v => Key::V,
            X11Key::w => Key::W,
            X11Key::x => Key::X,
            X11Key::y => Key::Y,
            X11Key::z => Key::Z,
            X11Key::Super_L => Key::LWin,
            X11Key::Super_R => Key::RWin,
            X11Key::Menu => Key::Apps,
            // X11Key::? => Key::Sleep,
            X11Key::KP_0 => Key::NumPad0,
            X11Key::KP_1 => Key::NumPad1,
            X11Key::KP_2 => Key::NumPad2,
            X11Key::KP_3 => Key::NumPad3,
            X11Key::KP_4 => Key::NumPad4,
            X11Key::KP_5 => Key::NumPad5,
            X11Key::KP_6 => Key::NumPad6,
            X11Key::KP_7 => Key::NumPad7,
            X11Key::KP_8 => Key::NumPad8,
            X11Key::KP_9 => Key::NumPad9,
            X11Key::multiply => Key::Multiply,
            X11Key::KP_Multiply => Key::Multiply,
            X11Key::KP_Add => Key::Add,
            // X11Key::? => Key::Separator,
            X11Key::KP_Subtract => Key::Subtract,
            X11Key::KP_Decimal => Key::Decimal,
            X11Key::KP_Divide => Key::Divide,
            X11Key::F1 => Key::F1,
            X11Key::F2 => Key::F2,
            X11Key::F3 => Key::F3,
            X11Key::F4 => Key::F4,
            X11Key::F5 => Key::F5,
            X11Key::F6 => Key::F6,
            X11Key::F7 => Key::F7,
            X11Key::F8 => Key::F8,
            X11Key::F9 => Key::F9,
            X11Key::F10 => Key::F10,
            X11Key::F11 => Key::F11,
            X11Key::F12 => Key::F12,
            X11Key::L3 => Key::F13,
            X11Key::F14 => Key::F14,
            X11Key::L5 => Key::F15,
            X11Key::F16 => Key::F16,
            X11Key::F17 => Key::F17,
            X11Key::L8 => Key::F18,
            X11Key::L9 => Key::F19,
            X11Key::L10 => Key::F20,
            X11Key::R1 => Key::F21,
            X11Key::R2 => Key::F22,
            X11Key::F23 => Key::F23,
            X11Key::R4 => Key::F24,
            X11Key::Num_Lock => Key::NumLock,
            X11Key::Scroll_Lock => Key::Scroll,
            X11Key::Shift_L => Key::LeftShift,
            X11Key::Shift_R => Key::RightShift,
            X11Key::Control_L => Key::LeftCtrl,
            X11Key::Control_R => Key::RightCtrl,
            X11Key::Alt_L => Key::LeftAlt,
            X11Key::Alt_R => Key::RightAlt,
            // X11Key::? => Key::BrowserBack,
            // X11Key::? => Key::BrowserForward,
            // X11Key::? => Key::BrowserRefresh,
            // X11Key::? => Key::BrowserStop,
            // X11Key::? => Key::BrowserSearch,
            // X11Key::? => Key::BrowserFavorites,
            // X11Key::? => Key::BrowserHome,
            // X11Key::? => Key::VolumeMute,
            // X11Key::? => Key::VolumeDown,
            // X11Key::? => Key::VolumeUp,
            // X11Key::? => Key::MediaNextTrack,
            // X11Key::? => Key::MediaPreviousTrack,
            // X11Key::? => Key::MediaStop,
            // X11Key::? => Key::MediaPlayPause,
            // X11Key::? => Key::LaunchMail,
            // X11Key::? => Key::SelectMedia,
            // X11Key::? => Key::LaunchApplication1,
            // X11Key::? => Key::LaunchApplication2,
            X11Key::minus => Key::OemMinus,
            X11Key::underscore => Key::OemMinus,
            X11Key::plus => Key::OemPlus,
            X11Key::equal => Key::OemPlus,
            X11Key::bracketleft => Key::OemOpenBrackets,
            X11Key::braceleft => Key::OemOpenBrackets,
            X11Key::bracketright => Key::OemCloseBrackets,
            X11Key::braceright => Key::OemCloseBrackets,
            X11Key::backslash => Key::OemPipe,
            X11Key::bar => Key::OemPipe,
            X11Key::semicolon => Key::OemSemicolon,
            X11Key::colon => Key::OemSemicolon,
            X11Key::apostrophe => Key::OemQuotes,
            X11Key::quotedbl => Key::OemQuotes,
            X11Key::comma => Key::OemComma,
            X11Key::less => Key::OemComma,
            X11Key::period => Key::OemPeriod,
            X11Key::greater => Key::OemPeriod,
            X11Key::slash => Key::Oem2,
            X11Key::question => Key::Oem2,
            X11Key::grave => Key::OemTilde,
            X11Key::asciitilde => Key::OemTilde,
            X11Key::XK_1 => Key::D1,
            X11Key::XK_2 => Key::D2,
            X11Key::XK_3 => Key::D3,
            X11Key::XK_4 => Key::D4,
            X11Key::XK_5 => Key::D5,
            X11Key::XK_6 => Key::D6,
            X11Key::XK_7 => Key::D7,
            X11Key::XK_8 => Key::D8,
            X11Key::XK_9 => Key::D9,
            X11Key::XK_0 => Key::D0,
            // X11Key::? => Key::AbntC1,
            // X11Key::? => Key::AbntC2,
            // X11Key::? => Key::Oem8,
            // X11Key::? => Key::Oem102,
            // X11Key::? => Key::ImeProcessed,
            // X11Key::? => Key::System,
            // X11Key::? => Key::OemAttn,
            // X11Key::? => Key::OemFinish,
            // X11Key::? => Key::DbeHiragana,
            // X11Key::? => Key::OemAuto,
            // X11Key::? => Key::DbeDbcsChar,
            // X11Key::? => Key::OemBackTab,
            // X11Key::? => Key::Attn,
            // X11Key::? => Key::DbeEnterWordRegisterMode,
            // X11Key::? => Key::DbeEnterImeConfigureMode,
            // X11Key::? => Key::EraseEof,
            // X11Key::? => Key::Play,
            // X11Key::? => Key::Zoom,
            // X11Key::? => Key::NoName,
            // X11Key::? => Key::DbeEnterDialogConversionMode,
            // X11Key::? => Key::OemClear,
            // X11Key::? => Key::DeadCharProcessed,

            _ => Key::None,
        }
    }
}

// These tests are not from upstream, which has none for the key tables: they hold
// a sample of every section of the two tables and what a missing entry gives.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scan_codes_of_the_writing_system_keys() {
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x26), PhysicalKey::A);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x18), PhysicalKey::Q);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x34), PhysicalKey::Z);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x13), PhysicalKey::Digit0);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x0A), PhysicalKey::Digit1);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x12), PhysicalKey::Digit9);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x31), PhysicalKey::Backquote);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x3D), PhysicalKey::Slash);
    }

    #[test]
    fn scan_codes_of_the_function_keys() {
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x09), PhysicalKey::Escape);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x43), PhysicalKey::F1);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x4C), PhysicalKey::F10);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x5F), PhysicalKey::F11);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x60), PhysicalKey::F12);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0xCA), PhysicalKey::F24);
    }

    #[test]
    fn scan_codes_of_the_numpad() {
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x4D), PhysicalKey::NumLock);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x5A), PhysicalKey::NumPad0);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x51), PhysicalKey::NumPad9);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x56), PhysicalKey::NumPadAdd);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x68), PhysicalKey::NumPadEnter);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x52), PhysicalKey::NumPadSubtract);
    }

    #[test]
    fn scan_codes_of_the_modifiers_and_the_functional_keys() {
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x32), PhysicalKey::ShiftLeft);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x3E), PhysicalKey::ShiftRight);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x25), PhysicalKey::ControlLeft);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x69), PhysicalKey::ControlRight);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x40), PhysicalKey::AltLeft);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x6C), PhysicalKey::AltRight);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x85), PhysicalKey::MetaLeft);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x86), PhysicalKey::MetaRight);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x24), PhysicalKey::Enter);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x41), PhysicalKey::Space);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x6F), PhysicalKey::ArrowUp);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x77), PhysicalKey::Delete);
    }

    #[test]
    fn a_scan_code_out_of_range_has_no_physical_key() {
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0), PhysicalKey::None);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(-1), PhysicalKey::None);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(i32::MIN), PhysicalKey::None);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(256), PhysicalKey::None);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(i32::MAX), PhysicalKey::None);
        // The low byte of these is the scan code of a key: the range is checked
        // before the scan code is narrowed.
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x126), PhysicalKey::None);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(0x26 - 256), PhysicalKey::None);
    }

    #[test]
    fn a_scan_code_without_an_entry_has_no_physical_key() {
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(1), PhysicalKey::None);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(8), PhysicalKey::None);
        assert_eq!(X11KeyTransform::physical_key_from_scan_code(255), PhysicalKey::None);
    }

    #[test]
    fn every_scan_code_with_an_entry_is_counted() {
        let count = (i32::from(u8::MIN)..=i32::from(u8::MAX))
            .filter(|scan_code| X11KeyTransform::physical_key_from_scan_code(*scan_code) != PhysicalKey::None)
            .count();
        assert_eq!(count, 162);
    }

    #[test]
    fn key_symbols_of_letters_in_both_cases() {
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::A), Key::A);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::a), Key::A);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::M), Key::M);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::m), Key::M);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Z), Key::Z);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::z), Key::Z);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key(0x41)), Key::A);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key(0x61)), Key::A);
    }

    #[test]
    fn key_symbols_of_digits_and_punctuation() {
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::XK_0), Key::D0);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::XK_1), Key::D1);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::XK_9), Key::D9);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::space), Key::Space);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::minus), Key::OemMinus);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::underscore), Key::OemMinus);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::slash), Key::OemQuestion);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::question), Key::OemQuestion);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::grave), Key::OemTilde);
    }

    #[test]
    fn key_symbols_of_function_keys() {
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::F1), Key::F1);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::F12), Key::F12);
        // The table names some function keys by their aliases (L3 is F13, R4 is F24).
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::F13), Key::F13);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::L3), Key::F13);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::F14), Key::F14);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::F20), Key::F20);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::F24), Key::F24);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Escape), Key::Escape);
    }

    #[test]
    fn key_symbols_of_the_keypad() {
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::KP_0), Key::NumPad0);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::KP_9), Key::NumPad9);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::KP_Enter), Key::Return);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::KP_Add), Key::Add);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::KP_Subtract), Key::Subtract);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::KP_Multiply), Key::Multiply);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::multiply), Key::Multiply);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::KP_Decimal), Key::Decimal);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::KP_Divide), Key::Divide);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::KP_Home), Key::Home);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::KP_Prior), Key::PageUp);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::KP_Delete), Key::Delete);
    }

    #[test]
    fn key_symbols_of_modifiers_and_navigation() {
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Shift_L), Key::LeftShift);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Shift_R), Key::RightShift);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Control_L), Key::LeftCtrl);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Control_R), Key::RightCtrl);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Alt_L), Key::LeftAlt);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Alt_R), Key::RightAlt);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Super_L), Key::LWin);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Super_R), Key::RWin);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Caps_Lock), Key::CapsLock);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Num_Lock), Key::NumLock);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Scroll_Lock), Key::Scroll);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::BackSpace), Key::Back);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Return), Key::Return);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Prior), Key::PageUp);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Page_Up), Key::PageUp);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Page_Down), Key::PageDown);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Left), Key::Left);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Menu), Key::Apps);
    }

    #[test]
    fn an_unknown_key_symbol_has_no_key() {
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::VoidSymbol), Key::None);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Henkan), Key::None);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key::Meta_L), Key::None);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key(0)), Key::None);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key(-1)), Key::None);
        assert_eq!(X11KeyTransform::key_from_x11_key(X11Key(i32::MAX)), Key::None);
    }
}
