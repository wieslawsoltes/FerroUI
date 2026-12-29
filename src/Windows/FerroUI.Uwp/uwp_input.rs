//! The input of the window (docs/porting/uwp-xbox.md, section 3.6).
//!
//! On an Xbox every button of the controller arrives as a key of the window:
//! `CoreWindow.KeyDown` and `KeyUp` with the gamepad's virtual keys
//! (`GamepadA`, `GamepadDPad*`, `GamepadLeftThumbstick*`, `GamepadView`, and
//! the others). The analog source in `uwp_gamepad.rs` is separate from this path.
//!
//! * **Keys into FerroUI**: each mapped key becomes a `RawKeyEventArgs` with
//!   `KeyDeviceType::Gamepad`, sent to the input callback of the top-level
//!   (`SwapChainTopLevelImpl::input`) with its input root and the registered
//!   `KeyboardDevice`. XY focus navigation acts on gamepad keys by default
//!   (`XYFocus::navigation_modes_property`), so the D-pad and left thumbstick
//!   move focus through the UI, and A (`Key::Enter`) clicks the focused button.
//!   Handled keys are marked `Handled` on the `CoreWindow` event args. The
//!   system's auto-repeat moves the focus on while a direction is held; a
//!   repeated key-down of A (`CorePhysicalKeyStatus.WasKeyDown`) is dropped,
//!   so holding A clicks once.
//! * **View button**: `GamepadView` is handled by the host to shut down the
//!   application cleanly through its lifetime.
//! * **Every key to the application**: after the framework has had it, each
//!   key event is raised as a [`KeyInput`] by the lifetime
//!   (`UwpLifetime::key_input`), including keys the framework does not use.
//!
//! | Gamepad | Virtual key | Framework key |
//! | --- | --- | --- |
//! | D-pad / Left stick | `GamepadDPad*` (203..=206), `GamepadLeftThumbstick*` (211..=214) | `Key::Up`, `Down`, `Left`, `Right` |
//! | A | `GamepadA` (195) | `Key::Enter` (clicks the focused button; repeats dropped) |
//! | B | `GamepadB` (196) | `Key::Escape` |
//! | X | `GamepadX` (197) | `Key::Space` |
//! | Y | `GamepadY` (198) | `Key::Apps` (the browser's `ContextMenu`) |
//! | LB / RB | `GamepadLeftShoulder` (200), `GamepadRightShoulder` (199) | `Key::PageUp`, `Key::PageDown` |
//! | Menu | `GamepadMenu` (207) | `Key::MediaPlayPause` |
//! | View | `GamepadView` (208) | none: the host closes the application (the browser sends `Key::BrowserBack`) |
//! | Triggers, right stick, stick clicks | 201, 202, 209, 210, 215..=218 | none, as in the browser |
//!
//! The keys are those of the browser backend's gamepad (`gamepad.ts`), so an
//! application sees one controller on both. The differences: View closes the
//! application here; the physical key is `PhysicalKey::None` (the browser sends
//! the codes of the keys); and the system's auto-repeat repeats every held
//! button but A, where the browser repeats only the directions, LB and RB.
//!
//! Keyboard keys go through the tables of the Windows backend without calling
//! user32's `MapVirtualKey` or `ToUnicodeEx`, with the modifiers the window
//! reports (`CoreWindow.GetKeyState`). A key pressed with Alt, Alt itself and
//! F10 are system keys: the window does not raise `KeyDown` for them, so the
//! host takes them from `CoreDispatcher.AcceleratorKeyActivated`
//! ([`system_key_is_down`]).

use crate::interop::CoreAcceleratorKeyEventType;
use ferroui_base::input::raw::{IRawInputEventArgs, RawKeyEventArgs, RawKeyEventType};
use ferroui_base::input::{
    IInputDevice, IInputRoot, IKeyboardDevice, Key, KeyDeviceType, PhysicalKey, RawInputModifiers,
};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

/// The virtual keys of the gamepad (`Windows.System.VirtualKey`).
pub mod virtual_keys {
    pub const GAMEPAD_A: i32 = 195;
    pub const GAMEPAD_B: i32 = 196;
    pub const GAMEPAD_X: i32 = 197;
    pub const GAMEPAD_Y: i32 = 198;
    pub const GAMEPAD_RIGHT_SHOULDER: i32 = 199;
    pub const GAMEPAD_LEFT_SHOULDER: i32 = 200;
    pub const GAMEPAD_DPAD_UP: i32 = 203;
    pub const GAMEPAD_DPAD_DOWN: i32 = 204;
    pub const GAMEPAD_DPAD_LEFT: i32 = 205;
    pub const GAMEPAD_DPAD_RIGHT: i32 = 206;
    pub const GAMEPAD_MENU: i32 = 207;
    pub const GAMEPAD_VIEW: i32 = 208;
    pub const GAMEPAD_LEFT_THUMBSTICK_UP: i32 = 211;
    pub const GAMEPAD_LEFT_THUMBSTICK_DOWN: i32 = 212;
    pub const GAMEPAD_LEFT_THUMBSTICK_RIGHT: i32 = 213;
    pub const GAMEPAD_LEFT_THUMBSTICK_LEFT: i32 = 214;

    /// The modifier keys of the keyboard, whose state `CoreWindow.GetKeyState` reports.
    pub const SHIFT: i32 = 0x10;
    pub const CONTROL: i32 = 0x11;
    pub const MENU: i32 = 0x12;
    pub const LEFT_WINDOWS: i32 = 0x5B;
    pub const RIGHT_WINDOWS: i32 = 0x5C;
}

/// What the host does with a `CoreWindow` key event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAction {
    /// Forward to FerroUI's input system.
    Framework {
        key: Key,
        physical_key: PhysicalKey,
        device_type: KeyDeviceType,
    },
    /// The View button: shut the application down cleanly.
    Shutdown,
    /// A repeated key-down of A: marked handled and not forwarded, so that
    /// holding A neither clicks again nor clicks the next focused button.
    DropRepeat,
    /// Not forwarded to FerroUI (e.g. the triggers and the right stick).
    Ignore,
}

/// A key event of the window, as the lifetime raises it to the application
/// once the framework has had it (`UwpLifetime::key_input`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyInput {
    /// The `Windows.System.VirtualKey` of the event.
    pub virtual_key: i32,
    /// `KeyDown` (true) or `KeyUp` (false).
    pub down: bool,
    /// A key-down of the system's auto-repeat (`WasKeyDown`).
    pub repeat: bool,
    /// Whether the framework (or the host) handled it.
    pub handled: bool,
}

/// The key of the framework a virtual key of the gamepad becomes (the
/// table of the module); `None` for the keys the framework does not get
/// (the View button closes the application) and for every other key.
pub fn gamepad_key(virtual_key: i32) -> Option<Key> {
    use virtual_keys::*;
    Some(match virtual_key {
        GAMEPAD_DPAD_UP | GAMEPAD_LEFT_THUMBSTICK_UP => Key::Up,
        GAMEPAD_DPAD_DOWN | GAMEPAD_LEFT_THUMBSTICK_DOWN => Key::Down,
        GAMEPAD_DPAD_LEFT | GAMEPAD_LEFT_THUMBSTICK_LEFT => Key::Left,
        GAMEPAD_DPAD_RIGHT | GAMEPAD_LEFT_THUMBSTICK_RIGHT => Key::Right,
        GAMEPAD_A => Key::Enter,
        GAMEPAD_B => Key::Escape,
        GAMEPAD_X => Key::Space,
        GAMEPAD_Y => Key::Apps,
        GAMEPAD_LEFT_SHOULDER => Key::PageUp,
        GAMEPAD_RIGHT_SHOULDER => Key::PageDown,
        GAMEPAD_MENU => Key::MediaPlayPause,
        _ => return None,
    })
}

/// Whether the virtual key is one of the gamepad's (`GamepadA` to
/// `GamepadRightThumbstickLeft`).
pub fn is_gamepad_virtual_key(virtual_key: i32) -> bool {
    (195..=218).contains(&virtual_key)
}

/// The `lParam` of a key message the tables of the Windows backend read:
/// the scan code in bits 16 to 23 and the extended flag in bit 24, as the
/// WinUI panel packs the status of a key (`WinUIKeyInterop`).
pub(crate) fn encode_key_data(scan_code: u32, extended: bool) -> i32 {
    let mut data = ((scan_code & 0xFF) << 16) as i32;
    if extended {
        data |= 1 << 24;
    }
    data
}

/// The key of the framework of a virtual key of the keyboard, through the
/// tables of the Windows backend, without the mapping of user32: the scan
/// code alone does not make another virtual key.
pub(crate) fn keyboard_key(virtual_key: i32, scan_code: u32, extended: bool) -> Key {
    ferroui_win32::input::KeyInterop::key_from_virtual_key_with(
        virtual_key,
        encode_key_data(scan_code, extended),
        &|_, _| 0,
    )
}

/// The physical key of a virtual key of the keyboard, without calling user32's
/// `MapVirtualKey`.
pub(crate) fn keyboard_physical_key(
    virtual_key: i32,
    scan_code: u32,
    extended: bool,
) -> PhysicalKey {
    ferroui_win32::input::KeyInterop::physical_key_from_virtual_key_with(
        virtual_key,
        encode_key_data(scan_code, extended),
        &|_, _| 0,
    )
}

/// Resolves a `CoreWindow` key event into the action the host should take.
/// `repeat` is a key-down of the system's auto-repeat (`WasKeyDown`).
pub fn resolve_key_event(
    virtual_key: i32,
    scan_code: u32,
    extended: bool,
    repeat: bool,
) -> KeyAction {
    if virtual_key == virtual_keys::GAMEPAD_VIEW {
        return KeyAction::Shutdown;
    }
    if is_gamepad_virtual_key(virtual_key) {
        // A clicks on every key-down it gets (`Button::on_key_down`): only the
        // first of a press goes to the framework. Directions keep repeating.
        if repeat && virtual_key == virtual_keys::GAMEPAD_A {
            return KeyAction::DropRepeat;
        }
        return match gamepad_key(virtual_key) {
            Some(key) => KeyAction::Framework {
                key,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            None => KeyAction::Ignore,
        };
    }
    let key = keyboard_key(virtual_key, scan_code, extended);
    let physical_key = keyboard_physical_key(virtual_key, scan_code, extended);
    if key == Key::None && physical_key == PhysicalKey::None {
        return KeyAction::Ignore;
    }
    KeyAction::Framework {
        key,
        physical_key,
        device_type: KeyDeviceType::Keyboard,
    }
}

/// The modifiers of a keyboard event from the state of the modifier keys:
/// `is_down` answers for a virtual key of [`virtual_keys`] (`SHIFT`,
/// `CONTROL`, `MENU`, `LEFT_WINDOWS`, `RIGHT_WINDOWS`).
pub fn keyboard_modifiers(is_down: impl Fn(i32) -> bool) -> RawInputModifiers {
    use virtual_keys::*;
    let mut modifiers = RawInputModifiers::NONE;
    if is_down(SHIFT) {
        modifiers |= RawInputModifiers::SHIFT;
    }
    if is_down(CONTROL) {
        modifiers |= RawInputModifiers::CONTROL;
    }
    if is_down(MENU) {
        modifiers |= RawInputModifiers::ALT;
    }
    if is_down(LEFT_WINDOWS) || is_down(RIGHT_WINDOWS) {
        modifiers |= RawInputModifiers::META;
    }
    modifiers
}

/// Whether an event of `CoreDispatcher.AcceleratorKeyActivated` is a system
/// key going down (true) or up (false); `None` for the events the host does
/// not take from there. The dispatcher raises it for every key: the plain keys
/// already come from `CoreWindow.KeyDown` and `KeyUp`.
pub(crate) fn system_key_is_down(event_type: CoreAcceleratorKeyEventType) -> Option<bool> {
    match event_type {
        CoreAcceleratorKeyEventType::SystemKeyDown => Some(true),
        CoreAcceleratorKeyEventType::SystemKeyUp => Some(false),
        _ => None,
    }
}

/// The time of an input event: milliseconds since the first one.
pub(crate) fn timestamp_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

/// Sends the key of a [`KeyAction::Framework`] to the input callback of a
/// top-level with its input root, through `keyboard`, as the host does with
/// a key of the window. Returns whether the framework handled it; any other
/// action sends nothing.
pub fn send_framework_key(
    input: &dyn Fn(Rc<dyn IRawInputEventArgs>),
    input_root: Rc<dyn IInputRoot>,
    keyboard: Rc<dyn IKeyboardDevice>,
    down: bool,
    action: KeyAction,
    modifiers: RawInputModifiers,
) -> bool {
    let KeyAction::Framework {
        key,
        physical_key,
        device_type,
    } = action
    else {
        return false;
    };
    let device: Rc<dyn IInputDevice> = keyboard;
    let event_type = if down {
        RawKeyEventType::KeyDown
    } else {
        RawKeyEventType::KeyUp
    };
    let args = Rc::new(RawKeyEventArgs::new(
        device,
        timestamp_ms(),
        input_root,
        event_type,
        key,
        modifiers,
        physical_key,
        None,
        device_type,
    ));
    input(args.clone());
    args.handled()
}

/// What a key event of the window asks of the host.
#[cfg(windows)]
pub(crate) enum KeyOutcome {
    /// The View button was pressed: shut the application down.
    Shutdown,
    /// The event, for the application (`UwpLifetime::key_input`).
    Input(KeyInput),
}

#[cfg(windows)]
pub(crate) use imp::{dispatch_character, dispatch_key, WindowKey};

#[cfg(windows)]
mod imp {
    use super::{
        keyboard_modifiers, resolve_key_event, send_framework_key, KeyAction, KeyInput, KeyOutcome,
    };
    use crate::interop::win_rt::to_abi;
    use crate::interop::{
        CorePhysicalKeyStatus, IAcceleratorKeyEventArgs, ICharacterReceivedEventArgs, ICoreWindow,
        ICoreWindowEventArgs, IKeyEventArgs, VirtualKey,
    };
    use crate::uwp_log;
    use crate::uwp_text_input::received_text;
    use ferroui_base::input::raw::{
        dispatch_legacy_raw_input_event, IRawInputEventArgs, RawTextInputEventArgs,
    };
    use ferroui_base::input::{IInputDevice, IInputRoot, IKeyboardDevice, KeyDeviceType, RawInputModifiers};
    use ferroui_base::{FerroLocator, LocatorExtensions};
    use ferroui_controls::platform::ITopLevelImpl;
    use ferroui_microcom::{ComPtr, HResult};
    use ferroui_win32::SwapChainTopLevelImpl;
    use std::rc::Rc;

    /// `CoreVirtualKeyStates.Down`.
    const KEY_STATE_DOWN: i32 = 1;

    /// A key event of the window or a system key of its dispatcher.
    pub(crate) struct WindowKey {
        pub(crate) virtual_key: i32,
        status: Option<CorePhysicalKeyStatus>,
        event_args: Option<ComPtr<ICoreWindowEventArgs>>,
    }

    impl WindowKey {
        /// The key of `CoreWindow.KeyDown` or `KeyUp`.
        pub(crate) fn from_key_event(args: &IKeyEventArgs) -> Result<Self, HResult> {
            Ok(Self {
                virtual_key: args.virtual_key()?.0,
                status: args.key_status().ok(),
                event_args: ComPtr::from_ref(args).cast().ok(),
            })
        }

        /// The key of `CoreDispatcher.AcceleratorKeyActivated`.
        pub(crate) fn from_accelerator_key(
            args: &IAcceleratorKeyEventArgs,
        ) -> Result<Self, HResult> {
            Ok(Self {
                virtual_key: args.virtual_key()?.0,
                status: args.key_status().ok(),
                event_args: ComPtr::from_ref(args).cast().ok(),
            })
        }

        /// Whether the key was down before the event: a key-down with it is
        /// one of the system's auto-repeat.
        pub(crate) fn was_down(&self) -> bool {
            self.status.is_some_and(|status| status.was_key_down != 0)
        }

        pub(crate) fn mark_handled(&self) {
            if let Some(event_args) = &self.event_args {
                let _ = event_args.set_handled(to_abi(true));
            }
        }
    }

    /// The modifiers of a keyboard event, from the state of the modifier
    /// keys the window reports.
    fn window_modifiers(window: Option<&ICoreWindow>) -> RawInputModifiers {
        let Some(window) = window else {
            return RawInputModifiers::NONE;
        };
        keyboard_modifiers(|virtual_key| {
            window
                .get_key_state(VirtualKey(virtual_key))
                .is_ok_and(|state| state & KEY_STATE_DOWN != 0)
        })
    }

    /// Dispatches a key going down or up into FerroUI,
    /// and says what the host does next.
    pub(crate) fn dispatch_key(
        down: bool,
        window: Option<&ICoreWindow>,
        key: &WindowKey,
        top_level_impl: Option<&SwapChainTopLevelImpl>,
        input_root: Option<Rc<dyn IInputRoot>>,
    ) -> KeyOutcome {
        let virtual_key = key.virtual_key;
        let (scan_code, extended) = key.status.map_or((0, false), |status| {
            (status.scan_code, status.is_extended_key != 0)
        });
        let repeat = down && key.was_down();

        let handled = match resolve_key_event(virtual_key, scan_code, extended, repeat) {
            KeyAction::Shutdown => {
                key.mark_handled();
                if down {
                    uwp_log::info("GamepadView pressed: shutting down");
                    return KeyOutcome::Shutdown;
                }
                true
            }
            KeyAction::DropRepeat => {
                key.mark_handled();
                true
            }
            KeyAction::Ignore => false,
            action @ KeyAction::Framework { device_type, .. } => {
                let target = top_level_impl.and_then(|top_level_impl| {
                    Some((
                        top_level_impl.input()?,
                        top_level_impl.window_id(),
                        input_root.clone()?,
                    ))
                });
                let keyboard: Option<Rc<dyn IKeyboardDevice>> =
                    FerroLocator::current().get_service::<dyn IKeyboardDevice>();
                match (target, keyboard) {
                    (Some((input, window_id, input_root)), Some(keyboard)) => {
                        let modifiers = if device_type == KeyDeviceType::Keyboard {
                            window_modifiers(window)
                        } else {
                            RawInputModifiers::NONE
                        };
                        let dispatch = move |args: Rc<dyn IRawInputEventArgs>| {
                            dispatch_legacy_raw_input_event(&*input, window_id, &args);
                        };
                        let handled = send_framework_key(
                            &dispatch, input_root, keyboard, down, action, modifiers,
                        );
                        if handled {
                            key.mark_handled();
                        }
                        handled
                    }
                    _ => false,
                }
            }
        };
        KeyOutcome::Input(KeyInput {
            virtual_key,
            down,
            repeat,
            handled,
        })
    }

    /// Dispatches a `CoreWindow.CharacterReceived` event into FerroUI's text input
    /// pipeline when `CoreTextEditContext` is not actively mediating the edit.
    pub(crate) fn dispatch_character(
        args: &ICharacterReceivedEventArgs,
        pending_high_surrogate: &mut Option<u16>,
        top_level_impl: Option<&SwapChainTopLevelImpl>,
        input_root: Option<Rc<dyn IInputRoot>>,
    ) {
        let Ok(key_code) = args.key_code() else { return };
        let Ok(unit) = u16::try_from(key_code) else { return };
        let Some(text) = received_text(pending_high_surrogate, unit) else { return };
        let target = top_level_impl.and_then(|tl| Some((tl.input()?, tl.window_id(), input_root?)));
        let keyboard: Option<Rc<dyn IKeyboardDevice>> =
            FerroLocator::current().get_service::<dyn IKeyboardDevice>();
        if let (Some((input, window_id, input_root)), Some(keyboard)) = (target, keyboard) {
            let device: Rc<dyn IInputDevice> = keyboard;
            let raw: Rc<dyn IRawInputEventArgs> = Rc::new(RawTextInputEventArgs::new(
                device,
                super::timestamp_ms(),
                input_root,
                text,
            ));
            dispatch_legacy_raw_input_event(&*input, window_id, &raw);
            if raw.handled() {
                if let Ok(event_args) = ComPtr::from_ref(args).cast::<ICoreWindowEventArgs>() {
                    let _ = event_args.set_handled(to_abi(true));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::virtual_keys::*;
    use super::*;

    #[test]
    fn the_buttons_become_the_keys_of_the_browser_gamepad() {
        assert_eq!(Some(Key::Up), gamepad_key(GAMEPAD_DPAD_UP));
        assert_eq!(Some(Key::Down), gamepad_key(GAMEPAD_DPAD_DOWN));
        assert_eq!(Some(Key::Left), gamepad_key(GAMEPAD_DPAD_LEFT));
        assert_eq!(Some(Key::Right), gamepad_key(GAMEPAD_DPAD_RIGHT));
        assert_eq!(Some(Key::Up), gamepad_key(GAMEPAD_LEFT_THUMBSTICK_UP));
        assert_eq!(Some(Key::Down), gamepad_key(GAMEPAD_LEFT_THUMBSTICK_DOWN));
        assert_eq!(Some(Key::Left), gamepad_key(GAMEPAD_LEFT_THUMBSTICK_LEFT));
        assert_eq!(Some(Key::Right), gamepad_key(GAMEPAD_LEFT_THUMBSTICK_RIGHT));
        assert_eq!(Some(Key::Enter), gamepad_key(GAMEPAD_A));
        assert_eq!(Some(Key::Escape), gamepad_key(GAMEPAD_B));
        // X, Y, LB, RB and Menu as the browser backend maps them (`gamepad.ts`).
        assert_eq!(Some(Key::Space), gamepad_key(GAMEPAD_X));
        assert_eq!(Some(Key::Apps), gamepad_key(GAMEPAD_Y));
        assert_eq!(Some(Key::PageUp), gamepad_key(GAMEPAD_LEFT_SHOULDER));
        assert_eq!(Some(Key::PageDown), gamepad_key(GAMEPAD_RIGHT_SHOULDER));
        assert_eq!(Some(Key::MediaPlayPause), gamepad_key(GAMEPAD_MENU));
        // The View button closes the application; the triggers (201, 202) and
        // the right stick (215..=218) are not mapped, as in the browser.
        assert_eq!(None, gamepad_key(GAMEPAD_VIEW));
        for virtual_key in [201, 202, 215, 216, 217, 218] {
            assert_eq!(None, gamepad_key(virtual_key));
        }
        assert_eq!(None, gamepad_key(0x41));
    }

    #[test]
    fn resolve_key_event_classifies_gamepad_view_and_keyboard_keys() {
        assert_eq!(
            KeyAction::Shutdown,
            resolve_key_event(GAMEPAD_VIEW, 0, false, false)
        );
        assert_eq!(
            KeyAction::Framework {
                key: Key::Up,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            resolve_key_event(GAMEPAD_DPAD_UP, 0, false, false)
        );
        assert_eq!(
            KeyAction::Framework {
                key: Key::Right,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            resolve_key_event(GAMEPAD_LEFT_THUMBSTICK_RIGHT, 0, false, false)
        );
        assert_eq!(
            KeyAction::Framework {
                key: Key::Enter,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            resolve_key_event(GAMEPAD_A, 0, false, false)
        );
        assert_eq!(
            KeyAction::Framework {
                key: Key::Escape,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            resolve_key_event(GAMEPAD_B, 0, false, false)
        );
        assert_eq!(
            KeyAction::Framework {
                key: Key::Space,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            resolve_key_event(GAMEPAD_X, 0, false, false)
        );
        // A held RB repeats (PageDown), as a held direction does.
        assert_eq!(
            KeyAction::Framework {
                key: Key::PageDown,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            resolve_key_event(GAMEPAD_RIGHT_SHOULDER, 0, false, true)
        );
        // The left trigger (201) is not mapped.
        assert_eq!(KeyAction::Ignore, resolve_key_event(201, 0, false, false));
        assert_eq!(KeyAction::Ignore, resolve_key_event(0, 0, false, false));

        match resolve_key_event(0x0D, 0x1C, false, false) {
            KeyAction::Framework {
                key, device_type, ..
            } => {
                assert_eq!(Key::Enter, key);
                assert_eq!(KeyDeviceType::Keyboard, device_type);
            }
            other => panic!("expected Framework for keyboard Enter, got {other:?}"),
        }
    }

    #[test]
    fn the_virtual_keys_of_the_gamepad() {
        assert!(is_gamepad_virtual_key(GAMEPAD_A));
        assert!(is_gamepad_virtual_key(GAMEPAD_LEFT_THUMBSTICK_UP));
        assert!(is_gamepad_virtual_key(218));
        assert!(!is_gamepad_virtual_key(194));
        assert!(!is_gamepad_virtual_key(0x0D));
    }

    #[test]
    fn the_key_data_is_the_l_param_of_a_key_message() {
        assert_eq!(0x001E_0000, encode_key_data(0x1E, false));
        assert_eq!(0x011C_0000, encode_key_data(0x1C, true));
        assert_eq!(0x0034_0000, encode_key_data(0xE034, false));
    }

    #[test]
    fn the_keys_of_the_keyboard_go_through_the_tables_of_the_windows_backend() {
        assert_eq!(Key::Enter, keyboard_key(0x0D, 0x1C, false));
        assert_eq!(Key::Escape, keyboard_key(0x1B, 0x01, false));
        assert_eq!(Key::Up, keyboard_key(0x26, 0x48, true));
        assert_eq!(Key::A, keyboard_key(0x41, 0x1E, false));
    }

    #[test]
    fn a_repeated_key_down_of_a_is_dropped_and_directions_repeat() {
        assert_eq!(
            KeyAction::DropRepeat,
            resolve_key_event(GAMEPAD_A, 0, false, true)
        );
        assert_eq!(
            KeyAction::Framework {
                key: Key::Right,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            resolve_key_event(GAMEPAD_DPAD_RIGHT, 0, false, true)
        );
        assert_eq!(
            KeyAction::Framework {
                key: Key::Down,
                physical_key: PhysicalKey::None,
                device_type: KeyDeviceType::Gamepad,
            },
            resolve_key_event(GAMEPAD_LEFT_THUMBSTICK_DOWN, 0, false, true)
        );
        // The View button still shuts down; a held B still reaches the framework.
        assert_eq!(
            KeyAction::Shutdown,
            resolve_key_event(GAMEPAD_VIEW, 0, false, true)
        );
        assert!(matches!(
            resolve_key_event(GAMEPAD_B, 0, false, true),
            KeyAction::Framework {
                key: Key::Escape,
                ..
            }
        ));
    }

    #[test]
    fn only_the_system_keys_come_from_the_dispatcher() {
        use CoreAcceleratorKeyEventType as Event;
        assert_eq!(Some(true), system_key_is_down(Event::SystemKeyDown));
        assert_eq!(Some(false), system_key_is_down(Event::SystemKeyUp));
        // The window raises these itself: taking them here would send every key twice.
        assert_eq!(None, system_key_is_down(Event::KeyDown));
        assert_eq!(None, system_key_is_down(Event::KeyUp));
        for event in [
            Event::Character,
            Event::DeadCharacter,
            Event::SystemCharacter,
            Event::SystemDeadCharacter,
            Event::UnicodeCharacter,
        ] {
            assert_eq!(None, system_key_is_down(event));
        }
    }

    #[test]
    fn the_modifiers_of_the_keyboard_come_from_the_state_of_its_modifier_keys() {
        assert_eq!(RawInputModifiers::NONE, keyboard_modifiers(|_| false));
        assert_eq!(
            RawInputModifiers::SHIFT,
            keyboard_modifiers(|key| key == SHIFT)
        );
        assert_eq!(
            RawInputModifiers::CONTROL | RawInputModifiers::ALT,
            keyboard_modifiers(|key| key == CONTROL || key == MENU)
        );
        assert_eq!(
            RawInputModifiers::META,
            keyboard_modifiers(|key| key == RIGHT_WINDOWS)
        );
        assert_eq!(
            RawInputModifiers::META,
            keyboard_modifiers(|key| key == LEFT_WINDOWS)
        );
    }

    /// A top-level of the tests over a mock window, with `content`, and what
    /// the host needs to send it keys.
    struct Host {
        platform_impl: Rc<ferroui_controls::testing::MockWindowImpl>,
        _top_level: ferroui_base::Ref<ferroui_controls::embedding::EmbeddableControlRoot>,
    }

    impl Host {
        fn new(content: &ferroui_base::Ref<ferroui_controls::Control>) -> Host {
            use ferroui_base::input::InputElement;
            use ferroui_controls::platform::ITopLevelImpl;
            let platform_impl = ferroui_controls::testing::MockWindowImpl::window(800.0, 600.0);
            let top_level_impl: Rc<dyn ITopLevelImpl> = platform_impl.clone();
            let top_level =
                ferroui_controls::embedding::EmbeddableControlRoot::with_impl(top_level_impl);
            top_level.prepare();
            let scope: ferroui_base::Ref<InputElement> = top_level.clone().upcast();
            top_level.focus_manager().set_focus_scope(&scope);
            top_level.set_content(Some(ferroui_controls::Control::boxed(content)));
            top_level.update_layout();
            Host {
                platform_impl,
                _top_level: top_level,
            }
        }

        /// A key event of the window as the host handles it: `was_key_down`
        /// is the `WasKeyDown` of its status.
        fn key(&self, virtual_key: i32, down: bool, was_key_down: bool) {
            use ferroui_base::input::raw::dispatch_legacy_raw_input_event;
            use ferroui_base::{FerroLocator, LocatorExtensions};
            use ferroui_controls::platform::ITopLevelImpl;
            let action = resolve_key_event(virtual_key, 0, false, down && was_key_down);
            let input = self.platform_impl.input().expect("the input callback");
            let window_id = self.platform_impl.window_id();
            let input_root = self._top_level.input_root();
            let keyboard = FerroLocator::current()
                .get_service::<dyn IKeyboardDevice>()
                .expect("the keyboard device");
            let dispatch = move |args: Rc<dyn IRawInputEventArgs>| {
                dispatch_legacy_raw_input_event(&*input, window_id, &args);
            };
            send_framework_key(
                &dispatch,
                input_root,
                keyboard,
                down,
                action,
                RawInputModifiers::NONE,
            );
        }
    }

    fn start() -> ferroui_controls::testing::UnitTestApplicationScope {
        use ferroui_controls::testing::{TestServices, UnitTestApplication};
        UnitTestApplication::start(
            TestServices::focusable_window()
                .with_render_interface(
                    ferroui_base::rendering::testing::MockPlatformRenderInterface::new(
                        Default::default(),
                    ),
                )
                .with_font_manager_impl(
                    ferroui_base::media::fonts::testing::TestFontManagerImpl::headless(),
                )
                .with_text_shaper_impl(Rc::new(
                    ferroui_base::media::text_formatting::testing::TestTextShaperImpl::new(),
                )),
        )
    }

    #[test]
    fn holding_a_clicks_the_focused_button_once() {
        use ferroui_base::input::{KeyModifiers, NavigationMethod};
        use ferroui_controls::{Button, Control, StackPanel};
        use std::cell::Cell;

        let _app = start();
        let first = Button::new();
        let second = Button::new();
        for button in [&first, &second] {
            button.set_width(100.0);
            button.set_height(40.0);
        }
        let clicks = Rc::new(Cell::new((0, 0)));
        {
            let first_clicks = clicks.clone();
            first.click(move |_, _| {
                first_clicks.set((first_clicks.get().0 + 1, first_clicks.get().1))
            });
            let second_clicks = clicks.clone();
            second.click(move |_, _| {
                second_clicks.set((second_clicks.get().0, second_clicks.get().1 + 1))
            });
        }
        let panel = StackPanel::new();
        panel.children().add(first.clone().upcast::<Control>());
        panel.children().add(second.clone().upcast::<Control>());
        let panel: ferroui_base::Ref<Control> = panel.upcast();
        let host = Host::new(&panel);
        assert!(first.focus_with(NavigationMethod::Directional, KeyModifiers::NONE));

        // Down, the system's repeats while A is held, up: one click.
        host.key(GAMEPAD_A, true, false);
        host.key(GAMEPAD_A, true, true);
        host.key(GAMEPAD_A, true, true);
        assert_eq!((1, 0), clicks.get());
        // Focus moving on while A is still held clicks nothing else.
        host.key(GAMEPAD_DPAD_DOWN, true, false);
        assert!(
            second.is_focused(),
            "the D-pad moves the focus while A is held"
        );
        host.key(GAMEPAD_A, true, true);
        host.key(GAMEPAD_DPAD_DOWN, false, true);
        host.key(GAMEPAD_A, false, true);
        assert_eq!((1, 0), clicks.get());

        // A new press clicks again.
        host.key(GAMEPAD_A, true, false);
        host.key(GAMEPAD_A, false, true);
        assert_eq!((1, 1), clicks.get());
    }

    #[test]
    fn a_held_direction_keeps_moving_the_focus() {
        use ferroui_base::input::{KeyModifiers, NavigationMethod};
        use ferroui_controls::{Button, Control, StackPanel};

        let _app = start();
        let buttons: Vec<_> = (0..3)
            .map(|_| {
                let button = Button::new();
                button.set_width(100.0);
                button.set_height(40.0);
                button
            })
            .collect();
        let panel = StackPanel::new();
        for button in &buttons {
            panel.children().add(button.clone().upcast::<Control>());
        }
        let panel: ferroui_base::Ref<Control> = panel.upcast();
        let host = Host::new(&panel);
        assert!(buttons[0].focus_with(NavigationMethod::Directional, KeyModifiers::NONE));

        host.key(GAMEPAD_DPAD_DOWN, true, false);
        host.key(GAMEPAD_DPAD_DOWN, true, true);
        assert!(buttons[2].is_focused(), "the repeat of the D-pad moves on");
        host.key(GAMEPAD_DPAD_DOWN, false, true);
    }
}
