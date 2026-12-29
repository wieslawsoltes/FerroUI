//! Tests of the bindings on every host, as those of the WinUI integration
//! (`ferroui-winui`, `interop/interop_tests.rs`).
//!
//! The identifier of an instance of a parameterized interface or delegate
//! is derived by the Windows Runtime from the signature of the instance (a
//! version 5 UUID of the namespace `11f47ad5-7b73-42c0-abae-878b1e16adee`
//! and the signature as UTF-8). The interface definition file declares each
//! instance with the identifier and, in the comment above it, the
//! signature: the test derives every identifier again from its signature.

use super::*;
use ferroui_microcom::{Guid, Interface};

/// SHA-1 (FIPS 180-4), which the derivation of the identifiers uses.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let mut message = data.to_vec();
    let bit_length = (data.len() as u64) * 8;
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bit_length.to_be_bytes());
    for chunk in message.chunks(64) {
        let mut w = [0u32; 80];
        for (i, word) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for (i, word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let temp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = temp;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut digest = [0u8; 20];
    for (i, word) in h.iter().enumerate() {
        digest[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    digest
}

/// The identifier of a parameterized instance with the signature.
fn parameterized_iid(signature: &str) -> Guid {
    let namespace = 0x11f47ad5_7b73_42c0_abae_878b1e16adee_u128.to_be_bytes();
    let mut data = namespace.to_vec();
    data.extend_from_slice(signature.as_bytes());
    let hash = sha1(&data);
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&hash[..16]);
    bytes[6] = (bytes[6] & 0x0F) | 0x50;
    bytes[8] = (bytes[8] & 0x3F) | 0x80;
    Guid::from_u128(u128::from_be_bytes(bytes))
}

#[test]
fn sha1_of_the_standard_vectors() {
    let hex = |digest: [u8; 20]| {
        digest
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    };
    assert_eq!("da39a3ee5e6b4b0d3255bfef95601890afd80709", hex(sha1(b"")));
    assert_eq!(
        "a9993e364706816aba3e25717850c26c9cd0d89d",
        hex(sha1(b"abc"))
    );
    assert_eq!(
        "84983e441c3bd26ebaae4aa1f95129e5e54670f1",
        hex(sha1(
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
        ))
    );
}

#[test]
fn the_identifier_of_a_known_instance() {
    // IVectorView<String> of the Windows SDK headers
    // (__FIVectorView_1_HSTRING).
    assert_eq!(
        Guid::parse("2f13c006-a03a-5f69-b090-75a43e33423e").unwrap(),
        parameterized_iid("pinterface({bbe1fa4c-b0e3-4583-baef-1f1b2e483e56};string)")
    );
}

#[test]
fn every_parameterized_instance_has_the_identifier_of_its_signature() {
    let idl = include_str!("uwp.idl");
    let lines: Vec<&str> = idl.lines().collect();
    let mut checked = 0;
    for (index, line) in lines.iter().enumerate() {
        let Some(comment) = line.strip_prefix("// ") else {
            continue;
        };
        let Some((_, signature)) = comment.split_once(": ") else {
            continue;
        };
        if !(signature.starts_with("pinterface(")) {
            continue;
        }
        let uuid_line = lines[index + 1];
        let uuid = uuid_line
            .trim()
            .strip_prefix("[uuid(")
            .and_then(|rest| rest.strip_suffix(")]"))
            .unwrap();
        let declared = Guid::parse(&uuid.to_lowercase()).unwrap();
        assert_eq!(
            declared,
            parameterized_iid(signature),
            "{}",
            lines[index + 2]
        );
        checked += 1;
    }
    // Every instance the host declares (11 core/window + CharacterReceived + InputPane + 9 CoreText).
    assert_eq!(22, checked);
}

#[test]
fn the_bindings_have_the_identifiers_of_the_metadata() {
    // A few that the system headers carry (windows.applicationmodel.core.h,
    // windows.ui.core.h).
    assert_eq!(
        Guid::parse("af86e2e0-b12d-4c6a-9c5a-d7aa65101e90").unwrap(),
        IInspectable::IID
    );
    assert_eq!(
        Guid::parse("94ea2b94-e9cc-49e0-c0ff-ee64ca8f5b90").unwrap(),
        IAgileObject::IID
    );
    assert_eq!(
        Guid::parse("faab5cd0-8924-45ac-ad0f-a08fae5d0324").unwrap(),
        IFrameworkView::IID
    );
    assert_eq!(
        Guid::parse("cd770614-65c4-426c-9494-34fc43554862").unwrap(),
        IFrameworkViewSource::IID
    );
    assert_eq!(
        Guid::parse("79b9d5f2-879e-4b89-b798-79e47598030c").unwrap(),
        ICoreWindow::IID
    );
    assert_eq!(
        Guid::parse("60db2fa8-b705-4fde-a7d6-ebbb1891d39e").unwrap(),
        ICoreDispatcher::IID
    );
    assert_eq!(
        Guid::parse("9ffdf7f5-b8c9-4ef0-b7d2-1de626561fc8").unwrap(),
        ICoreAcceleratorKeys::IID
    );
    assert_eq!(
        Guid::parse("ff1c4c4a-9287-470b-836e-9086e3126ade").unwrap(),
        IAcceleratorKeyEventArgs::IID
    );
    assert_eq!(
        Guid::parse("136dff0d-f7e8-5153-b31c-86390c701880").unwrap(),
        TypedEventHandlerCoreDispatcherAcceleratorKeyEventArgs::IID
    );
    assert_eq!(
        Guid::parse("d1f276c4-98d8-4636-bf49-eb79507548e9").unwrap(),
        DispatchedHandler::IID
    );
    assert_eq!(
        Guid::parse("179d65e7-4658-4cb6-aa13-41d094ea255e").unwrap(),
        IWindowActivatedEventArgs::IID
    );
    assert_eq!(
        Guid::parse("c584659f-99b2-4bcc-bd33-04e63f42902e").unwrap(),
        ICharacterReceivedEventArgs::IID
    );
    assert_eq!(
        Guid::parse("95f4af3a-ef47-424a-9741-fd2815eba2bd").unwrap(),
        IInputPaneStatics::IID
    );
    assert_eq!(
        Guid::parse("640ada70-06f3-4c87-a678-9829c9127c28").unwrap(),
        IInputPane::IID
    );
    assert_eq!(
        Guid::parse("8a6b3f26-7090-4793-944c-c3f2cde26276").unwrap(),
        IInputPane2::IID
    );
    assert_eq!(
        Guid::parse("d243e016-d907-4fcc-bb8d-f77baa5028f1").unwrap(),
        IInputPaneVisibilityEventArgs::IID
    );
    assert_eq!(
        Guid::parse("1520a388-e2cf-4d65-aeb9-b32d86fe39b9").unwrap(),
        ICoreTextServicesManagerStatics::IID
    );
    assert_eq!(
        Guid::parse("bf6608af-4041-47c3-b263-a918eb5eaef2").unwrap(),
        ICoreTextEditContext::IID
    );
}

#[test]
fn the_structures_have_the_layout_of_the_abi() {
    use std::mem::{align_of, size_of};
    assert_eq!(12, size_of::<CorePhysicalKeyStatus>());
    assert_eq!(16, size_of::<Rect>());
    assert_eq!(8, size_of::<Size>());
    assert_eq!(8, size_of::<EventRegistrationToken>());
    assert_eq!(8, size_of::<DateTime>());
    assert_eq!(32, size_of::<GamepadVibration>());
    assert_eq!(24, std::mem::offset_of!(GamepadVibration, right_trigger));
    #[cfg(target_pointer_width = "64")]
    {
        assert_eq!(64, size_of::<GamepadReading>());
        assert_eq!(8, std::mem::offset_of!(GamepadReading, buttons));
        assert_eq!(16, std::mem::offset_of!(GamepadReading, left_trigger));
        assert_eq!(56, std::mem::offset_of!(GamepadReading, right_thumbstick_y));
    }
    // The status of a key: two UINT32 and four booleans.
    assert_eq!(4, align_of::<CorePhysicalKeyStatus>());
    assert_eq!(4, size_of::<CoreWindowActivationState>());
    assert_eq!(8, size_of::<CoreTextRange>());
    assert_eq!(4, size_of::<CoreTextInputScope>());
    assert_eq!(4, size_of::<CoreTextInputPaneDisplayPolicy>());
}

#[test]
fn the_slots_of_the_methods_the_host_calls() {
    use std::mem::{offset_of, size_of};
    let slot = size_of::<usize>();
    // IUnknown (3) and IInspectable (3) come first.
    assert_eq!(6 * slot, offset_of!(IGamepadVtbl, Vibration));
    assert_eq!(7 * slot, offset_of!(IGamepadVtbl, SetVibration));
    assert_eq!(8 * slot, offset_of!(IGamepadVtbl, GetCurrentReading));
    assert_eq!(10 * slot, offset_of!(IGamepadStaticsVtbl, Gamepads));
    assert_eq!(6 * slot, offset_of!(IVectorViewGamepadVtbl, GetAt));
    assert_eq!(7 * slot, offset_of!(IVectorViewGamepadVtbl, Size));
    assert_eq!(3 * slot, offset_of!(EventHandlerGamepadVtbl, Invoke));
    assert_eq!(6 * slot, offset_of!(IInputInjectorStaticsVtbl, TryCreate));
    assert_eq!(
        6 * slot,
        offset_of!(
            IInjectedInputGamepadInfoFactoryVtbl,
            CreateInstanceFromGamepadReading
        )
    );
    assert_eq!(
        6 * slot,
        offset_of!(IInputInjector2Vtbl, InitializeGamepadInjection)
    );
    assert_eq!(
        7 * slot,
        offset_of!(IInputInjector2Vtbl, InjectGamepadInput)
    );
    assert_eq!(
        8 * slot,
        offset_of!(IInputInjector2Vtbl, UninitializeGamepadInjection)
    );
    assert_eq!(6 * slot, offset_of!(ICoreApplicationVtbl, Id));
    assert_eq!(7 * slot, offset_of!(ICoreApplicationVtbl, add_Suspending));
    assert_eq!(
        8 * slot,
        offset_of!(ICoreApplicationVtbl, remove_Suspending)
    );
    assert_eq!(9 * slot, offset_of!(ICoreApplicationVtbl, add_Resuming));
    assert_eq!(10 * slot, offset_of!(ICoreApplicationVtbl, remove_Resuming));
    assert_eq!(13 * slot, offset_of!(ICoreApplicationVtbl, Run));
    assert_eq!(7 * slot, offset_of!(ICoreApplicationExitVtbl, add_Exiting));
    assert_eq!(
        8 * slot,
        offset_of!(ICoreApplicationExitVtbl, remove_Exiting)
    );
    assert_eq!(
        7 * slot,
        offset_of!(ICoreApplicationViewVtbl, add_Activated)
    );
    assert_eq!(
        8 * slot,
        offset_of!(ICoreApplicationViewVtbl, remove_Activated)
    );
    assert_eq!(7 * slot, offset_of!(ICoreWindowVtbl, Bounds));
    assert_eq!(9 * slot, offset_of!(ICoreWindowVtbl, Dispatcher));
    assert_eq!(18 * slot, offset_of!(ICoreWindowVtbl, Activate));
    assert_eq!(21 * slot, offset_of!(ICoreWindowVtbl, GetKeyState));
    assert_eq!(24 * slot, offset_of!(ICoreWindowVtbl, add_Activated));
    assert_eq!(25 * slot, offset_of!(ICoreWindowVtbl, remove_Activated));
    assert_eq!(28 * slot, offset_of!(ICoreWindowVtbl, add_CharacterReceived));
    assert_eq!(29 * slot, offset_of!(ICoreWindowVtbl, remove_CharacterReceived));
    assert_eq!(30 * slot, offset_of!(ICoreWindowVtbl, add_Closed));
    assert_eq!(31 * slot, offset_of!(ICoreWindowVtbl, remove_Closed));
    assert_eq!(34 * slot, offset_of!(ICoreWindowVtbl, add_KeyDown));
    assert_eq!(35 * slot, offset_of!(ICoreWindowVtbl, remove_KeyDown));
    assert_eq!(36 * slot, offset_of!(ICoreWindowVtbl, add_KeyUp));
    assert_eq!(37 * slot, offset_of!(ICoreWindowVtbl, remove_KeyUp));
    assert_eq!(54 * slot, offset_of!(ICoreWindowVtbl, add_SizeChanged));
    assert_eq!(55 * slot, offset_of!(ICoreWindowVtbl, remove_SizeChanged));
    assert_eq!(
        56 * slot,
        offset_of!(ICoreWindowVtbl, add_VisibilityChanged)
    );
    assert_eq!(
        57 * slot,
        offset_of!(ICoreWindowVtbl, remove_VisibilityChanged)
    );
    assert_eq!(7 * slot, offset_of!(ICoreDispatcherVtbl, ProcessEvents));
    assert_eq!(8 * slot, offset_of!(ICoreDispatcherVtbl, RunAsync));
    assert_eq!(
        14 * slot,
        offset_of!(IDisplayInformationVtbl, add_DpiChanged)
    );
    assert_eq!(
        15 * slot,
        offset_of!(IDisplayInformationVtbl, remove_DpiChanged)
    );
    assert_eq!(
        6 * slot,
        offset_of!(ISystemNavigationManagerVtbl, add_BackRequested)
    );
    assert_eq!(
        7 * slot,
        offset_of!(ISystemNavigationManagerVtbl, remove_BackRequested)
    );
    assert_eq!(12 * slot, offset_of!(IApplicationDataVtbl, LocalFolder));
    assert_eq!(12 * slot, offset_of!(IStorageItemVtbl, Path));
    assert_eq!(
        6 * slot,
        offset_of!(ICoreAcceleratorKeysVtbl, add_AcceleratorKeyActivated)
    );
    assert_eq!(
        7 * slot,
        offset_of!(ICoreAcceleratorKeysVtbl, remove_AcceleratorKeyActivated)
    );
    assert_eq!(
        6 * slot,
        offset_of!(IAcceleratorKeyEventArgsVtbl, EventType)
    );
    assert_eq!(
        7 * slot,
        offset_of!(IAcceleratorKeyEventArgsVtbl, VirtualKey)
    );
    assert_eq!(
        8 * slot,
        offset_of!(IAcceleratorKeyEventArgsVtbl, KeyStatus)
    );
    assert_eq!(6 * slot, offset_of!(IKeyEventArgsVtbl, VirtualKey));
    assert_eq!(7 * slot, offset_of!(IKeyEventArgsVtbl, KeyStatus));
    assert_eq!(6 * slot, offset_of!(ICoreWindowEventArgsVtbl, Handled));
    assert_eq!(7 * slot, offset_of!(ICoreWindowEventArgsVtbl, SetHandled));
    assert_eq!(
        6 * slot,
        offset_of!(IWindowActivatedEventArgsVtbl, WindowActivationState)
    );
    assert_eq!(6 * slot, offset_of!(ICharacterReceivedEventArgsVtbl, KeyCode));
    assert_eq!(7 * slot, offset_of!(ICharacterReceivedEventArgsVtbl, KeyStatus));
    assert_eq!(6 * slot, offset_of!(IInputPaneStaticsVtbl, GetForCurrentView));
    assert_eq!(6 * slot, offset_of!(IInputPaneVtbl, add_Showing));
    assert_eq!(7 * slot, offset_of!(IInputPaneVtbl, remove_Showing));
    assert_eq!(8 * slot, offset_of!(IInputPaneVtbl, add_Hiding));
    assert_eq!(9 * slot, offset_of!(IInputPaneVtbl, remove_Hiding));
    assert_eq!(10 * slot, offset_of!(IInputPaneVtbl, OccludedRect));
    assert_eq!(6 * slot, offset_of!(IInputPane2Vtbl, TryShow));
    assert_eq!(7 * slot, offset_of!(IInputPane2Vtbl, TryHide));
    assert_eq!(6 * slot, offset_of!(IInputPaneVisibilityEventArgsVtbl, OccludedRect));
    assert_eq!(6 * slot, offset_of!(ICoreTextServicesManagerStaticsVtbl, GetForCurrentView));
    assert_eq!(9 * slot, offset_of!(ICoreTextServicesManagerVtbl, CreateEditContext));
    assert_eq!(32 * slot, offset_of!(ICoreTextEditContextVtbl, NotifyFocusEnter));
    assert_eq!(33 * slot, offset_of!(ICoreTextEditContextVtbl, NotifyFocusLeave));
    assert_eq!(34 * slot, offset_of!(ICoreTextEditContextVtbl, NotifyTextChanged));
    assert_eq!(35 * slot, offset_of!(ICoreTextEditContextVtbl, NotifySelectionChanged));
    assert_eq!(36 * slot, offset_of!(ICoreTextEditContextVtbl, NotifyLayoutChanged));
}
