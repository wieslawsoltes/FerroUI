//! Keyboard, PhysicalKey, Remote/Media Keys & IME (`TextInputOptions`) showcase and live diagnostics.

use super::input_diagnostics::{
    action_button, attach_raw_input_observer, card, describe_element, inject_raw_key, metric_tile, mono_text,
    page_shell, set_badge_active, stage_box, status_badge, subtle_text, text, EventLog,
};
use ferroui_base::input::raw::{RawKeyEventArgs, RawKeyEventType, RawTextInputEventArgs};
use ferroui_base::input::text_input::{TextInputContentType, TextInputOptions, TextInputReturnKeyType};
use ferroui_base::input::{
    FocusChangedEventArgs, InputElement, InputScopeNameValue, Key, KeyDeviceType, KeyEventArgs, KeyModifiers,
    PhysicalKey, RawInputModifiers, TextInputEventArgs,
};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::FontWeight;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{ContentPage, StackPanel, TextBox, WrapPanel};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

pub(crate) fn page() -> Ref<ContentPage> {
    let body = StackPanel::new();
    body.set_spacing(14.0);
    body.set_name(Some("KeyboardInputPageRoot".to_owned()));

    // -------------------------------------------------------------------------
    // 1. Live Keyboard & Text Telemetry
    // -------------------------------------------------------------------------
    let (vkey_tile, vkey_val) = metric_tile("Virtual Key", "Waiting...");
    let (pkey_tile, pkey_val) = metric_tile("Physical Key", "None");
    let (sym_tile, sym_val) = metric_tile("Key Symbol", "None");
    let (mod_tile, mod_val) = metric_tile("Modifiers", "None");
    let (dev_tile, dev_val) = metric_tile("Device Type", "Keyboard");
    let (txt_tile, txt_val) = metric_tile("Last TextInput", "None");

    vkey_val.set_name(Some("KeyboardDiagVirtualKey".to_owned()));
    pkey_val.set_name(Some("KeyboardDiagPhysicalKey".to_owned()));
    txt_val.set_name(Some("KeyboardDiagTextInput".to_owned()));
    dev_val.set_name(Some("KeyboardDiagDeviceType".to_owned()));

    let metrics_wrap = WrapPanel::new();
    metrics_wrap.set_item_spacing(8.0);
    metrics_wrap.set_line_spacing(8.0);
    for tile in [vkey_tile, pkey_tile, sym_tile, mod_tile, dev_tile, txt_tile] {
        metrics_wrap.children().add(tile);
    }

    let (shift_b, shift_l) = status_badge("Shift");
    let (ctrl_b, ctrl_l) = status_badge("Ctrl");
    let (alt_b, alt_l) = status_badge("Alt");
    let (meta_b, meta_l) = status_badge("Meta");
    let held_keys_label = mono_text("Held keys: (none)", 12.0);
    held_keys_label.set_name(Some("KeyboardDiagHeldKeys".to_owned()));
    held_keys_label.set_vertical_alignment(VerticalAlignment::Center);

    let mod_bar = WrapPanel::new();
    mod_bar.set_item_spacing(8.0);
    mod_bar.set_line_spacing(6.0);
    for b in [&shift_b, &ctrl_b, &alt_b, &meta_b] {
        mod_bar.children().add(b.clone());
    }
    mod_bar.children().add(held_keys_label.clone());

    let diag_stack = StackPanel::new();
    diag_stack.set_spacing(10.0);
    diag_stack.children().add(metrics_wrap);
    diag_stack.children().add(mod_bar);
    body.children().add(card(
        "Live Keyboard & Text Diagnostics",
        Some("Inspect layout-dependent Key vs layout-independent PhysicalKey, KeySymbol, modifiers, and committed TextInput."),
        &diag_stack.upcast(),
    ));

    let (log_card, log) = EventLog::new(28, "Focus the capture pad or any IME field and type to inspect events.");

    // -------------------------------------------------------------------------
    // 2. Key Capture Pad & Media/Remote Key Injector
    // -------------------------------------------------------------------------
    let capture_label = text("Click here to focus the Key Capture Pad, then press any key or chord.", 13.0, FontWeight::Medium);
    capture_label.set_horizontal_alignment(HorizontalAlignment::Center);
    capture_label.set_vertical_alignment(VerticalAlignment::Center);

    let capture_pad = stage_box(&capture_label.upcast(), Thickness::new(16.0, 22.0, 16.0, 22.0));
    capture_pad.set_name(Some("KeyboardCapturePad".to_owned()));
    capture_pad.set_focusable(true);
    {
        let pad_weak = capture_pad.downgrade();
        capture_pad.add_handler(
            InputElement::pointer_pressed_event(),
            move |_, _| {
                if let Some(pad) = pad_weak.upgrade() {
                    pad.focus();
                }
            },
        );
    }

    let media_row = WrapPanel::new();
    media_row.set_item_spacing(6.0);
    media_row.set_line_spacing(6.0);
    let media_keys: &[(&str, Key, PhysicalKey, KeyDeviceType)] = &[
        ("Play/Pause", Key::MediaPlayPause, PhysicalKey::MediaPlayPause, KeyDeviceType::Remote),
        ("Next Track", Key::MediaNextTrack, PhysicalKey::MediaTrackNext, KeyDeviceType::Remote),
        ("Prev Track", Key::MediaPreviousTrack, PhysicalKey::MediaTrackPrevious, KeyDeviceType::Remote),
        ("Vol Up", Key::VolumeUp, PhysicalKey::AudioVolumeUp, KeyDeviceType::Remote),
        ("Vol Down", Key::VolumeDown, PhysicalKey::AudioVolumeDown, KeyDeviceType::Remote),
        ("Mute", Key::VolumeMute, PhysicalKey::AudioVolumeMute, KeyDeviceType::Remote),
        ("Browser Back", Key::BrowserBack, PhysicalKey::BrowserBack, KeyDeviceType::Remote),
        ("Context Menu", Key::Apps, PhysicalKey::ContextMenu, KeyDeviceType::Keyboard),
    ];
    for &(label, key, physical, dev) in media_keys {
        let btn = action_button(label);
        btn.set_focusable(false);
        btn.click(move |sender, _| {
            inject_raw_key(sender, key, physical, dev, RawInputModifiers::NONE);
        });
        media_row.children().add(btn);
    }

    let capture_stack = StackPanel::new();
    capture_stack.set_spacing(10.0);
    capture_stack.children().add(capture_pad);
    capture_stack.children().add(subtle_text("Simulate Media & Remote Keys:", 12.0));
    capture_stack.children().add(media_row);
    body.children().add(card(
        "Key Capture Pad & Media / Remote Keys",
        Some("Verifies routed KeyDown/KeyUp/TextInput and remote/media key dispatch across Desktop, Mobile, and Browser."),
        &capture_stack.upcast(),
    ));

    // -------------------------------------------------------------------------
    // 3. IME & TextInputOptions Playground
    // -------------------------------------------------------------------------
    let ime_summary = mono_text("Focus an input field below to inspect its resolved TextInputOptions.", 12.0);
    ime_summary.set_name(Some("KeyboardDiagImeOptions".to_owned()));

    let fields_wrap = WrapPanel::new();
    fields_wrap.set_item_spacing(12.0);
    fields_wrap.set_line_spacing(10.0);

    let add_field = |name: &str,
                     title: &str,
                     watermark: &str,
                     content_type: TextInputContentType,
                     return_key: TextInputReturnKeyType,
                     scope: Option<InputScopeNameValue>,
                     multiline: bool,
                     sensitive: bool,
                     auto_cap: bool| {
        let col = StackPanel::new();
        col.set_spacing(4.0);
        col.set_width(210.0);
        col.children().add(subtle_text(title, 12.0));

        let tb = TextBox::new();
        tb.set_name(Some(name.to_owned()));
        tb.set_placeholder_text(Some(watermark));
        tb.set_accepts_return(multiline);
        TextInputOptions::set_content_type(&tb, content_type);
        TextInputOptions::set_return_key_type(&tb, return_key);
        TextInputOptions::set_multiline(&tb, multiline);
        TextInputOptions::set_is_sensitive(&tb, sensitive);
        TextInputOptions::set_auto_capitalization(&tb, auto_cap);
        if let Some(scope_val) = scope {
            TextInputOptions::set_input_scope_names(&tb, Some(Rc::from([scope_val])));
        }
        if sensitive {
            tb.set_password_char('•');
        }
        col.children().add(tb);
        fields_wrap.children().add(col);
    };

    add_field(
        "ImeFieldStandard",
        "Standard + AutoCap (Done)",
        "Type or compose with IME...",
        TextInputContentType::Normal,
        TextInputReturnKeyType::Done,
        None,
        false,
        false,
        true,
    );
    add_field(
        "ImeFieldEmail",
        "Email Scope (Send)",
        "user@example.com",
        TextInputContentType::Email,
        TextInputReturnKeyType::Send,
        Some(InputScopeNameValue::EmailSmtpAddress),
        false,
        false,
        false,
    );
    add_field(
        "ImeFieldNumber",
        "Numeric (Go)",
        "12345.67",
        TextInputContentType::Number,
        TextInputReturnKeyType::Go,
        Some(InputScopeNameValue::Number),
        false,
        false,
        false,
    );
    add_field(
        "ImeFieldUrl",
        "URL / Search (Search)",
        "https://ferroui.dev",
        TextInputContentType::Url,
        TextInputReturnKeyType::Search,
        Some(InputScopeNameValue::Url),
        false,
        false,
        false,
    );
    add_field(
        "ImeFieldSensitive",
        "Sensitive Password (No Suggestions)",
        "Secret passcode",
        TextInputContentType::Password,
        TextInputReturnKeyType::Done,
        Some(InputScopeNameValue::Password),
        false,
        true,
        false,
    );
    add_field(
        "ImeFieldMultiline",
        "Multiline Composition",
        "Multi-line IME / emoji / CJK...",
        TextInputContentType::Normal,
        TextInputReturnKeyType::Default,
        None,
        true,
        false,
        true,
    );

    let ime_stack = StackPanel::new();
    ime_stack.set_spacing(10.0);
    ime_stack.children().add(stage_box(&ime_summary.clone().upcast(), Thickness::uniform(8.0)));
    ime_stack.children().add(fields_wrap);
    body.children().add(card(
        "IME & TextInputOptions Playground",
        Some("Each field configures ContentType, ReturnKeyType, InputScope, Multiline, and IsSensitive hints for native & browser virtual keyboards."),
        &ime_stack.upcast(),
    ));

    body.children().add(log_card);

    // -------------------------------------------------------------------------
    // Live Observers
    // -------------------------------------------------------------------------
    let held_keys: Rc<RefCell<BTreeSet<String>>> = Rc::new(RefCell::new(BTreeSet::new()));

    {
        let vkey_val = vkey_val.clone();
        let pkey_val = pkey_val.clone();
        let sym_val = sym_val.clone();
        let mod_val = mod_val.clone();
        let dev_val = dev_val.clone();
        let txt_val = txt_val.clone();
        let held_keys = held_keys.clone();
        let held_keys_label = held_keys_label.clone();
        let shift_b = shift_b.clone();
        let shift_l = shift_l.clone();
        let ctrl_b = ctrl_b.clone();
        let ctrl_l = ctrl_l.clone();
        let alt_b = alt_b.clone();
        let alt_l = alt_l.clone();
        let meta_b = meta_b.clone();
        let meta_l = meta_l.clone();
        let log = log.clone();

        attach_raw_input_observer(&body, move |raw| {
            if let Some(args) = raw.downcast_ref::<RawKeyEventArgs>() {
                let is_down = args.type_() == RawKeyEventType::KeyDown;
                let key = args.key();
                let phys = args.physical_key();
                let dev = args.key_device_type();
                let mods = args.modifiers().to_key_modifiers();
                let sym = args.key_symbol().unwrap_or_else(|| "None".to_owned());

                vkey_val.set_text(Some(&format!("{key:?}")));
                pkey_val.set_text(Some(&format!("{phys:?}")));
                sym_val.set_text(Some(&sym));
                mod_val.set_text(Some(&format!("{mods:?}")));
                dev_val.set_text(Some(&format!("{dev:?}")));

                set_badge_active(&shift_b, &shift_l, mods.contains(KeyModifiers::SHIFT));
                set_badge_active(&ctrl_b, &ctrl_l, mods.contains(KeyModifiers::CONTROL));
                set_badge_active(&alt_b, &alt_l, mods.contains(KeyModifiers::ALT));
                set_badge_active(&meta_b, &meta_l, mods.contains(KeyModifiers::META));

                {
                    let mut set = held_keys.borrow_mut();
                    let name = format!("{key:?}");
                    if is_down {
                        set.insert(name);
                    } else {
                        set.remove(&name);
                    }
                    let summary = if set.is_empty() {
                        "Held keys: (none)".to_owned()
                    } else {
                        format!("Held keys: {}", set.iter().cloned().collect::<Vec<_>>().join(" + "))
                    };
                    held_keys_label.set_text(Some(&summary));
                }

                log.push(format!(
                    "[{dev:?}] {} {key:?} · Phys={phys:?} · Sym={sym} · Mods={mods:?}",
                    if is_down { "Down" } else { "Up" }
                ));
            } else if let Some(text_args) = raw.downcast_ref::<RawTextInputEventArgs>() {
                let committed = text_args.text();
                txt_val.set_text(Some(&format!("{committed:?}")));
                log.push(format!("[TextInput] {committed:?}"));
            }
        });
    }

    // Also capture routed KeyDown/TextInput directly on the body (covers synthetic routed tests too).
    {
        let txt_val = txt_val.clone();
        let log = log.clone();
        body.add_handler_with(
            InputElement::text_input_event(),
            move |_, args: &TextInputEventArgs| {
                if let Some(t) = args.text.as_deref() {
                    txt_val.set_text(Some(&format!("{t:?}")));
                    log.push(format!("[Routed TextInput] {t:?}"));
                }
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    {
        let vkey_val = vkey_val.clone();
        let pkey_val = pkey_val.clone();
        body.add_handler_with(
            InputElement::key_down_event(),
            move |_, args: &KeyEventArgs| {
                vkey_val.set_text(Some(&format!("{:?}", args.key)));
                pkey_val.set_text(Some(&format!("{:?}", args.physical_key)));
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    // Inspect TextInputOptions whenever focus enters a control on this page.
    {
        let ime_summary = ime_summary.clone();
        let log = log.clone();
        body.add_handler_with(
            InputElement::got_focus_event(),
            move |_, args: &FocusChangedEventArgs| {
                let Some(el) = args.source().and_then(|s| s.cast::<InputElement>()) else {
                    return;
                };
                let opts = TextInputOptions::from_styled_element(&el);
                let scope = TextInputOptions::get_effective_input_scope(&el);
                let desc = describe_element(Some(&el));
                ime_summary.set_text(Some(&format!(
                    "{desc} -> ContentType={:?} · ReturnKey={:?} · Scope={:?} · Multiline={} · Sensitive={} · AutoCap={}",
                    opts.content_type, opts.return_key_type, scope, opts.multiline, opts.is_sensitive, opts.auto_capitalization
                )));
                log.push(format!("[Focus] {desc}"));
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    // Clear held-keys set on detach so stale keys never linger.
    body.detached_from_visual_tree(move |_| {
        held_keys.borrow_mut().clear();
    })
    .detach();

    page_shell(
        "Keyboard & IME",
        "Inspect virtual keys, physical keys, unicode key symbols, modifier states, media/remote keys, and IME TextInputOptions.",
        body,
    )
}
