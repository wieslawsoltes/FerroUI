//! The app notifications of Windows for a desktop application (#1868,
//! docs/porting/native-os-integration.md, section 3.10): `INotificationImpl` over the toast
//! notifications of the system (`Windows.UI.Notifications`), as the Windows App SDK shows them for
//! an unpackaged application, without its runtime.
//!
//! An unpackaged application has no identity of its own, so the backend gives it one on first use:
//! an application user model ID (the explicit one of the process when it has one, else one made
//! from the path of the executable, set with `SetCurrentProcessExplicitAppUserModelID`), registered
//! under `HKEY_CURRENT_USER\Software\Classes\AppUserModelId` with its display name and the class of
//! its activator (`CustomActivator`), and the activator registered as a local server of the
//! executable. `register` registers the class object of the activator
//! (`INotificationActivationCallback`) with COM; the system calls it when the user activates a toast,
//! and starts the executable with `-Embedding` to call it when the application is not running.
//! A packaged application keeps the identity and the activator its manifest declares.
//!
//! The content of a notification becomes toast XML (`toast_xml`); its arguments are the `launch`
//! and `arguments` attributes, which the activator gets back.

use ferroui_controls::app_notifications::{
    AppNotification, AppNotificationButtonStyle, AppNotificationImage, AppNotificationImageCrop, AppNotificationScenario,
    AppNotificationSetting,
};
use ferroui_controls::platform::AppNotificationRemoval;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::time::{SystemTime, UNIX_EPOCH};

/// The message the activator posts to the message window of the platform when the user activated a
/// notification (`WM_APP + 2`): the activations wait in a queue of the process.
pub(crate) const WM_NOTIFICATION_ACTIVATED: u32 = 0x8000 + 2;

/// The group of a toast whose notification has none: removing by tag then has a group to name.
pub(crate) const DEFAULT_GROUP: &str = "FerroUI";

/// The longest application user model ID Windows takes.
const AUMID_LENGTH: usize = 128;

/// The text of `text` for XML, in an element or an attribute.
pub(crate) fn xml_escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            // Characters XML 1.0 does not allow are left out.
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => {}
            c => escaped.push(c),
        }
    }
    escaped
}

/// A time as ISO 8601 in UTC, to the second (`displayTimestamp`).
pub(crate) fn iso8601_utc(time: SystemTime) -> String {
    let seconds = time.duration_since(UNIX_EPOCH).map_or(0, |duration| duration.as_secs()) as i64;
    let (days, of_day) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Days to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        of_day / 3_600,
        of_day % 3_600 / 60,
        of_day % 60
    )
}

/// A time as a `DateTime` of the Windows Runtime: 100-nanosecond ticks since 1601-01-01 UTC.
pub(crate) fn date_time_ticks(time: SystemTime) -> i64 {
    const SECONDS_FROM_1601_TO_1970: i64 = 11_644_473_600;
    let (seconds, nanos) = match time.duration_since(UNIX_EPOCH) {
        Ok(duration) => (duration.as_secs() as i64, i64::from(duration.subsec_nanos())),
        Err(before) => {
            let duration = before.duration();
            (-(duration.as_secs() as i64), -i64::from(duration.subsec_nanos()))
        }
    };
    (seconds + SECONDS_FROM_1601_TO_1970) * 10_000_000 + nanos / 100
}

fn scenario_name(scenario: AppNotificationScenario) -> Option<&'static str> {
    match scenario {
        AppNotificationScenario::Default => None,
        AppNotificationScenario::Reminder => Some("reminder"),
        AppNotificationScenario::Alarm => Some("alarm"),
        AppNotificationScenario::IncomingCall => Some("incomingCall"),
        AppNotificationScenario::Urgent => Some("urgent"),
    }
}

fn write_image(xml: &mut String, placement: Option<&str>, image: &AppNotificationImage) {
    xml.push_str("<image");
    if let Some(placement) = placement {
        let _ = write!(xml, " placement=\"{placement}\"");
    }
    let _ = write!(xml, " src=\"{}\"", xml_escape(&image.uri().to_string()));
    if image.crop() == AppNotificationImageCrop::Circle {
        xml.push_str(" hint-crop=\"circle\"");
    }
    if let Some(alternate_text) = image.alternate_text() {
        let _ = write!(xml, " alt=\"{}\"", xml_escape(alternate_text));
    }
    xml.push_str("/>");
}

/// The toast XML of a notification (the schema of `ToastGeneric`): the lines of text, the
/// attribution, the images, the text boxes and buttons, the scenario, the time stamp and the audio.
/// The arguments of the notification are the `launch` attribute, those of a button its `arguments`
/// (a button with an invoke URI opens it: `activationType="protocol"`).
pub(crate) fn toast_xml(notification: &AppNotification) -> String {
    let mut xml = String::from("<toast");
    let argument = notification.argument();
    if !argument.is_empty() {
        let _ = write!(xml, " launch=\"{}\"", xml_escape(&argument));
    }
    if let Some(scenario) = scenario_name(notification.scenario()) {
        let _ = write!(xml, " scenario=\"{scenario}\"");
    }
    if let Some(time_stamp) = notification.time_stamp() {
        let _ = write!(xml, " displayTimestamp=\"{}\"", iso8601_utc(time_stamp));
    }
    if notification.buttons().iter().any(|button| button.button_style() != AppNotificationButtonStyle::Default) {
        xml.push_str(" useButtonStyle=\"true\"");
    }
    xml.push_str("><visual><binding template=\"ToastGeneric\">");
    for line in notification.text() {
        let _ = write!(xml, "<text>{}</text>", xml_escape(line));
    }
    if let Some(attribution) = notification.attribution_text() {
        let _ = write!(xml, "<text placement=\"attribution\">{}</text>", xml_escape(attribution));
    }
    if let Some(image) = notification.app_logo_override() {
        write_image(&mut xml, Some("appLogoOverride"), image);
    }
    if let Some(image) = notification.hero_image() {
        write_image(&mut xml, Some("hero"), image);
    }
    if let Some(image) = notification.inline_image() {
        write_image(&mut xml, None, image);
    }
    xml.push_str("</binding></visual>");
    if !notification.text_boxes().is_empty() || !notification.buttons().is_empty() {
        xml.push_str("<actions>");
        // The inputs come before the actions.
        for text_box in notification.text_boxes() {
            let _ = write!(xml, "<input id=\"{}\" type=\"text\"", xml_escape(&text_box.id));
            if let Some(place_holder) = &text_box.place_holder_text {
                let _ = write!(xml, " placeHolderContent=\"{}\"", xml_escape(place_holder));
            }
            if let Some(title) = &text_box.title {
                let _ = write!(xml, " title=\"{}\"", xml_escape(title));
            }
            xml.push_str("/>");
        }
        for button in notification.buttons() {
            let _ = write!(xml, "<action content=\"{}\"", xml_escape(button.content()));
            match button.invoke_uri() {
                Some(uri) => {
                    let _ = write!(xml, " arguments=\"{}\" activationType=\"protocol\"", xml_escape(&uri.to_string()));
                }
                None => {
                    let _ = write!(xml, " arguments=\"{}\" activationType=\"foreground\"", xml_escape(&button.argument()));
                }
            }
            if let Some(icon) = button.icon() {
                let _ = write!(xml, " imageUri=\"{}\"", xml_escape(&icon.to_string()));
            }
            match button.button_style() {
                AppNotificationButtonStyle::Default => {}
                AppNotificationButtonStyle::Success => xml.push_str(" hint-buttonStyle=\"Success\""),
                AppNotificationButtonStyle::Critical => xml.push_str(" hint-buttonStyle=\"Critical\""),
            }
            if let Some(tool_tip) = button.tool_tip() {
                let _ = write!(xml, " hint-toolTip=\"{}\"", xml_escape(tool_tip));
            }
            if let Some(input_id) = button.input_id() {
                let _ = write!(xml, " hint-inputId=\"{}\"", xml_escape(input_id));
            }
            xml.push_str("/>");
        }
        xml.push_str("</actions>");
    }
    if notification.is_audio_muted() {
        xml.push_str("<audio silent=\"true\"/>");
    }
    xml.push_str("</toast>");
    xml
}

/// The tag and the group a shown notification gets: its own, else its identifier and
/// [`DEFAULT_GROUP`], so that every toast can be removed by its identifier.
pub(crate) fn toast_tag_and_group(id: u32, tag: Option<&str>, group: Option<&str>) -> (String, String) {
    let tag = tag.filter(|tag| !tag.is_empty()).map_or_else(|| id.to_string(), str::to_owned);
    let group = group.filter(|group| !group.is_empty()).unwrap_or(DEFAULT_GROUP).to_owned();
    (tag, group)
}

/// What the toast history is asked to remove.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HistoryRemoval {
    /// `RemoveGroupedTagWithId`.
    GroupedTag { tag: String, group: String },
    /// `RemoveGroupWithId`.
    Group(String),
    /// `ClearWithId`.
    All,
}

/// The calls of the toast history for a removal, given the tags and groups of the notifications
/// shown in this run (`shown`: identifier, tag, group). A tag without a group is removed in the
/// groups it was shown in and in [`DEFAULT_GROUP`]; an identifier not shown in this run removes
/// nothing.
pub(crate) fn history_removals(removal: &AppNotificationRemoval, shown: &[(u32, String, String)]) -> Vec<HistoryRemoval> {
    match removal {
        AppNotificationRemoval::Id(id) => shown
            .iter()
            .filter(|(shown_id, _, _)| shown_id == id)
            .map(|(_, tag, group)| HistoryRemoval::GroupedTag { tag: tag.clone(), group: group.clone() })
            .collect(),
        AppNotificationRemoval::Tag(tag) => {
            let mut groups: Vec<&str> = vec![DEFAULT_GROUP];
            for (_, shown_tag, group) in shown {
                if shown_tag == tag && !groups.contains(&group.as_str()) {
                    groups.push(group);
                }
            }
            groups
                .into_iter()
                .map(|group| HistoryRemoval::GroupedTag { tag: tag.clone(), group: group.to_owned() })
                .collect()
        }
        AppNotificationRemoval::TagAndGroup { tag, group } => {
            vec![HistoryRemoval::GroupedTag { tag: tag.clone(), group: group.clone() }]
        }
        AppNotificationRemoval::Group(group) => vec![HistoryRemoval::Group(group.clone())],
        AppNotificationRemoval::All => vec![HistoryRemoval::All],
    }
}

/// The notifications that remain known after a removal.
pub(crate) fn retain_after_removal(removal: &AppNotificationRemoval, shown: &mut Vec<(u32, String, String)>) {
    match removal {
        AppNotificationRemoval::Id(id) => shown.retain(|(shown_id, _, _)| shown_id != id),
        AppNotificationRemoval::Tag(tag) => shown.retain(|(_, shown_tag, _)| shown_tag != tag),
        AppNotificationRemoval::TagAndGroup { tag, group } => {
            shown.retain(|(_, shown_tag, shown_group)| shown_tag != tag || shown_group != group)
        }
        AppNotificationRemoval::Group(group) => shown.retain(|(_, _, shown_group)| shown_group != group),
        AppNotificationRemoval::All => shown.clear(),
    }
}

/// The setting of `IToastNotifier.Setting` (`NotificationSetting`).
pub(crate) fn notification_setting_from(value: i32) -> AppNotificationSetting {
    match value {
        0 => AppNotificationSetting::Enabled,
        1 => AppNotificationSetting::DisabledForApplication,
        2 => AppNotificationSetting::DisabledForUser,
        3 => AppNotificationSetting::DisabledByGroupPolicy,
        4 => AppNotificationSetting::DisabledByManifest,
        _ => AppNotificationSetting::DisabledForApplication,
    }
}

/// Whether COM started the process to call its activator (the `-Embedding` argument of a local
/// server).
pub(crate) fn launched_by_com<S: AsRef<str>>(args: impl IntoIterator<Item = S>) -> bool {
    args.into_iter().skip(1).any(|arg| {
        let arg = arg.as_ref();
        arg.eq_ignore_ascii_case("-Embedding") || arg.eq_ignore_ascii_case("/Embedding")
    })
}

/// FNV-1a over the UTF-8 of `text`, from `basis`.
fn fnv1a(text: &str, basis: u64) -> u64 {
    let mut hash = basis;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

/// The name of a file of a Windows path without its extension (`\\` and `/` separate).
fn file_stem_of(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

/// The application user model ID of an unpackaged application without one: `FerroUI.` and the
/// name of the executable (letters, digits and `-`), and a hash of the path, which keeps two
/// copies of one application apart. At most 128 characters.
pub(crate) fn app_user_model_id_for(executable_path: &str) -> String {
    let stem = file_stem_of(executable_path);
    let mut name: String = stem.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    if name.is_empty() {
        name.push_str("Application");
    }
    let hash = fnv1a(&executable_path.to_lowercase(), 0xCBF2_9CE4_8422_2325);
    let suffix = format!(".{hash:016x}");
    name.truncate(AUMID_LENGTH - "FerroUI.".len() - suffix.len());
    format!("FerroUI.{name}{suffix}")
}

/// The class of the activator of an application user model ID: a GUID made from the ID (two
/// FNV-1a hashes, with the version 4 and variant bits set), the same in every run.
pub(crate) fn activator_clsid_for(app_user_model_id: &str) -> u128 {
    let high = fnv1a(app_user_model_id, 0xCBF2_9CE4_8422_2325);
    let low = fnv1a(app_user_model_id, 0x8422_2325_CBF2_9CE4) ^ high.rotate_left(17);
    let value = (u128::from(high) << 64) | u128::from(low);
    (value & !(0xF000u128 << 64) | (0x4000u128 << 64)) & !(0xC000u128 << 48) | (0x8000u128 << 48)
}

/// A GUID as the registry writes it: `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`.
pub(crate) fn guid_string(value: u128) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:04X}-{:012X}}}",
        (value >> 96) as u32,
        (value >> 80) as u16,
        (value >> 64) as u16,
        (value >> 48) as u16,
        value & 0xFFFF_FFFF_FFFF
    )
}

/// The user input of an activation, from the pairs of the system.
pub(crate) fn user_input_of(pairs: impl IntoIterator<Item = (String, String)>) -> HashMap<String, String> {
    pairs.into_iter().filter(|(key, _)| !key.is_empty()).collect()
}

/// The pixels of an icon as straight RGBA, from the top-down BGRA rows of its color bitmap. An
/// icon whose alpha is zero everywhere (one made before icons had alpha) is opaque.
pub(crate) fn icon_rgba(bgra: &[u8]) -> Vec<u8> {
    let has_alpha = bgra.chunks_exact(4).any(|pixel| pixel[3] != 0);
    bgra.chunks_exact(4).flat_map(|pixel| [pixel[2], pixel[1], pixel[0], if has_alpha { pixel[3] } else { 255 }]).collect()
}

/// The CRC-32 of PNG (and zip) over `parts`.
fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for part in parts {
        for &byte in *part {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
    }
    !crc
}

/// The Adler-32 of zlib.
fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        a %= 65_521;
        b %= 65_521;
    }
    (b << 16) | a
}

/// A PNG file of `width` x `height` straight RGBA pixels. The image data is a zlib stream of
/// stored deflate blocks: an icon is small, and the crate has no compressor.
pub(crate) fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc32(&[kind, data]).to_be_bytes());
    }
    // Each row starts with filter type 0 (none).
    let row = width as usize * 4;
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for line in rgba.chunks_exact(row.max(1)).take(height as usize) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    let mut zlib = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = if raw.is_empty() { vec![&raw[..]] } else { raw.chunks(65_535).collect() };
    for (index, block) in blocks.iter().enumerate() {
        zlib.push(u8::from(index + 1 == blocks.len()));
        let length = block.len() as u16;
        zlib.extend_from_slice(&length.to_le_bytes());
        zlib.extend_from_slice(&(!length).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut header = Vec::with_capacity(13);
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    // 8 bits a channel, RGBA, deflate, adaptive filtering, no interlace.
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &zlib);
    chunk(&mut png, b"IEND", &[]);
    png
}

/// The file name of the icon of an application user model ID: the characters a file name cannot
/// hold become `_`.
pub(crate) fn icon_file_name(app_user_model_id: &str) -> String {
    let stem: String = app_user_model_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    format!("{stem}.png")
}

#[cfg(windows)]
pub(crate) use imp::{deliver_pending_activations, Win32Notifications};

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::win32_com::{IClassFactory, IClassFactoryImpl, INotificationActivationCallback, INotificationActivationCallbackImpl};
    use crate::win_rt::{
        HStringInterop, IPropertyValueStatics, IReferenceDateTime, IToastNotification, IToastNotification2,
        IToastNotification4, IToastNotification6, IToastNotificationFactory, IToastNotificationHistory,
        IToastNotificationManagerStatics, IToastNotificationManagerStatics2, IToastNotifier, IXmlDocument, IXmlDocumentIO,
        NativeWinRTMethods,
    };
    use crate::interop::unmanaged_methods::post_message;
    use ferroui_base::logging::{LogArea, LogEventLevel, Logger};
    use ferroui_controls::app_notifications::{AppNotificationActivatedEventArgs, AppNotificationError, AppNotificationPriority};
    use ferroui_controls::platform::INotificationImpl;
    use ferroui_microcom::{make_com, ComPtr, Guid, HResult, RawHResult};
    use std::cell::{Cell, OnceCell, RefCell};
    use std::collections::VecDeque;
    use std::ffi::c_void;
    use std::future::Future;
    use std::pin::Pin;
    use std::rc::{Rc, Weak};
    use std::sync::atomic::{AtomicIsize, Ordering};
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Com::{
        CoRegisterClassObject, CoRevokeClassObject, CoWaitForMultipleHandles, CLSCTX_LOCAL_SERVER, COWAIT_DISPATCH_CALLS,
        REGCLS_MULTIPLEUSE,
    };
    use windows_sys::Win32::System::Registry::{RegDeleteTreeW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS,
    };
    use windows_sys::Win32::UI::Shell::{
        GetCurrentProcessExplicitAppUserModelID, SHDefExtractIconW, SetCurrentProcessExplicitAppUserModelID,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

    /// How long `register` waits for the activation that started the process (`-Embedding`).
    const LAUNCH_ACTIVATION_TIMEOUT_MS: u32 = 5_000;
    /// `APPMODEL_ERROR_NO_APPLICATION`: the process has no package identity.
    const APPMODEL_ERROR_NO_APPLICATION: i32 = 15_703;
    const TOAST_NOTIFICATION_MANAGER: &str = "Windows.UI.Notifications.ToastNotificationManager";

    #[link(name = "kernel32", kind = "raw-dylib")]
    extern "system" {
        fn GetCurrentApplicationUserModelId(length: *mut u32, id: *mut u16) -> i32;
        fn CreateEventW(attributes: *const c_void, manual_reset: i32, initial_state: i32, name: *const u16) -> HANDLE;
        fn SetEvent(event: HANDLE) -> i32;
    }

    #[link(name = "ole32", kind = "raw-dylib")]
    extern "system" {
        fn CoTaskMemFree(pv: *const c_void);
    }

    /// An activation as the activator received it: the arguments and the user input.
    type Activation = (String, HashMap<String, String>);

    /// The activations the activator received and the UI thread has not taken yet; the activator
    /// may be called on any thread.
    static ACTIVATIONS: Mutex<VecDeque<Activation>> = Mutex::new(VecDeque::new());
    /// The event `register` waits on for the activation that started the process; 0 otherwise.
    static LAUNCH_EVENT: AtomicIsize = AtomicIsize::new(0);
    /// The message window the activator posts to.
    static MESSAGE_WINDOW: AtomicIsize = AtomicIsize::new(0);

    ferroui_base::ferro_thread_local! {
        static CURRENT: RefCell<Weak<Win32Notifications>> = const { RefCell::new(Weak::new()) };
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// The text of a NUL-terminated UTF-16 string of the system; empty for null.
    ///
    /// # Safety
    /// `text` is null or a NUL-terminated string that lives through the call.
    unsafe fn from_wide(text: *const u16) -> String {
        if text.is_null() {
            return String::new();
        }
        let mut length = 0;
        // SAFETY: the string is NUL-terminated by the contract of this function.
        while unsafe { *text.add(length) } != 0 {
            length += 1;
        }
        // SAFETY: `length` units were read above.
        String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(text, length) })
    }

    fn platform_error(what: &str, error: impl std::fmt::Display) -> AppNotificationError {
        AppNotificationError::Platform(format!("{what}: {error}"))
    }

    /// The identity of the application for its notifications.
    #[derive(Clone)]
    struct Identity {
        app_user_model_id: String,
        activator: u128,
        packaged: bool,
    }

    impl Identity {
        /// The identity of the process: the one of its package, the explicit one it set, or one
        /// made from the path of the executable, which is then set and registered.
        fn of_process() -> Result<Identity, AppNotificationError> {
            if let Some(app_user_model_id) = package_app_user_model_id() {
                let activator = activator_clsid_for(&app_user_model_id);
                return Ok(Identity { app_user_model_id, activator, packaged: true });
            }
            let executable = std::env::current_exe().map_err(|error| platform_error("the executable is not known", error))?;
            let executable = executable.to_string_lossy().into_owned();
            let app_user_model_id = match explicit_app_user_model_id() {
                Some(id) => id,
                None => {
                    let id = app_user_model_id_for(&executable);
                    let id_wide = wide(&id);
                    // SAFETY: a NUL-terminated string that lives through the call.
                    HResult::check(unsafe { SetCurrentProcessExplicitAppUserModelID(id_wide.as_ptr()) } as RawHResult)
                        .map_err(|error| platform_error("the application user model ID could not be set", error))?;
                    id
                }
            };
            let identity = Identity { activator: activator_clsid_for(&app_user_model_id), app_user_model_id, packaged: false };
            identity.write_registration(&executable)?;
            Ok(identity)
        }

        fn app_user_model_id_key(&self) -> String {
            format!("Software\\Classes\\AppUserModelId\\{}", self.app_user_model_id)
        }

        fn activator_key(&self) -> String {
            format!("Software\\Classes\\CLSID\\{}", guid_string(self.activator))
        }

        /// Registers the display name and the activator of the application user model ID, and
        /// the executable as the local server of the activator, for the current user.
        fn write_registration(&self, executable: &str) -> Result<(), AppNotificationError> {
            let display_name = ferroui_controls::Application::current()
                .and_then(|application| application.name())
                .filter(|name| !name.trim().is_empty())
                .or_else(|| Some(file_stem_of(executable).to_owned()).filter(|stem| !stem.is_empty()))
                .unwrap_or_else(|| self.app_user_model_id.clone());
            let id_key = self.app_user_model_id_key();
            set_string(&id_key, "DisplayName", &display_name)?;
            set_string(&id_key, "CustomActivator", &guid_string(self.activator))?;
            set_string(&format!("{}\\LocalServer32", self.activator_key()), "", &format!("\"{executable}\""))?;
            // The icon the notifications show for the application: the executable's own, as a PNG
            // file the registration points to. Without one the system shows a generic icon.
            if let Some(path) = self.icon_path() {
                match write_icon(executable, &path) {
                    Ok(true) => set_string(&id_key, "IconUri", &path.to_string_lossy())?,
                    Ok(false) => {}
                    Err(error) => log_warning(&format!("the icon of the notifications could not be written: {error}")),
                }
            }
            Ok(())
        }

        /// Where the icon of the notifications is written: under the local application data of
        /// the user, a file per application user model ID.
        fn icon_path(&self) -> Option<std::path::PathBuf> {
            let base = std::env::var_os("LOCALAPPDATA")?;
            Some(
                std::path::PathBuf::from(base)
                    .join("FerroUI")
                    .join("Notifications")
                    .join(icon_file_name(&self.app_user_model_id)),
            )
        }

        fn delete_registration(&self) {
            if self.packaged {
                return;
            }
            for key in [self.app_user_model_id_key(), self.activator_key()] {
                let key = wide(&key);
                // SAFETY: a NUL-terminated key name that lives through the call.
                unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key.as_ptr()) };
            }
            if let Some(path) = self.icon_path() {
                let _ = std::fs::remove_file(path);
            }
        }

        fn clsid(&self) -> windows_sys::core::GUID {
            windows_sys::core::GUID::from_u128(self.activator)
        }
    }

    fn set_string(key: &str, name: &str, value: &str) -> Result<(), AppNotificationError> {
        let (key_wide, name_wide, value_wide) = (wide(key), wide(name), wide(value));
        let name_ptr = if name.is_empty() { std::ptr::null() } else { name_wide.as_ptr() };
        // SAFETY: NUL-terminated strings that live through the call; the size is that of the value
        // with its NUL, in bytes.
        let error = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key_wide.as_ptr(),
                name_ptr,
                REG_SZ,
                value_wide.as_ptr().cast(),
                (value_wide.len() * 2) as u32,
            )
        };
        if error == 0 {
            Ok(())
        } else {
            Err(AppNotificationError::Platform(format!("the registry key {key} could not be written (error {error})")))
        }
    }

    fn log_warning(message: &str) {
        if let Some(log) = Logger::try_get(LogEventLevel::Warning, LogArea::WIN32_PLATFORM) {
            log.log(None, message);
        }
    }

    /// The pixels of an icon: its width, height and straight RGBA rows; `None` for a monochrome
    /// icon or one whose bitmap cannot be read.
    fn icon_pixels(icon: HICON) -> Option<(u32, u32, Vec<u8>)> {
        // SAFETY: a plain structure the call fills.
        let mut info: ICONINFO = unsafe { std::mem::zeroed() };
        // SAFETY: a live icon; the bitmaps the call makes are deleted below.
        if unsafe { GetIconInfo(icon, &mut info) } == 0 {
            return None;
        }
        let pixels = (|| {
            if info.hbmColor.is_null() {
                return None;
            }
            // SAFETY: a plain structure the call fills.
            let mut bitmap: BITMAP = unsafe { std::mem::zeroed() };
            // SAFETY: the color bitmap of the icon and a buffer of the size given.
            let read = unsafe {
                GetObjectW(info.hbmColor, std::mem::size_of::<BITMAP>() as i32, (&mut bitmap as *mut BITMAP).cast())
            };
            let (width, height) = (bitmap.bmWidth, bitmap.bmHeight.abs());
            if read == 0 || width <= 0 || height <= 0 || width > 1024 || height > 1024 {
                return None;
            }
            // SAFETY: a plain structure, filled below.
            let mut header: BITMAPINFO = unsafe { std::mem::zeroed() };
            header.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            header.bmiHeader.biWidth = width;
            // Negative: the rows go from the top.
            header.bmiHeader.biHeight = -height;
            header.bmiHeader.biPlanes = 1;
            header.bmiHeader.biBitCount = 32;
            header.bmiHeader.biCompression = BI_RGB;
            let mut bgra = vec![0u8; width as usize * height as usize * 4];
            // SAFETY: a memory device context, deleted below.
            let context = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
            // SAFETY: the buffer holds `height` rows of 32-bit pixels of the bitmap's width.
            let lines = unsafe {
                GetDIBits(context, info.hbmColor, 0, height as u32, bgra.as_mut_ptr().cast(), &mut header, DIB_RGB_COLORS)
            };
            // SAFETY: made above.
            unsafe { DeleteDC(context) };
            (lines == height).then(|| (width as u32, height as u32, icon_rgba(&bgra)))
        })();
        // SAFETY: the bitmaps `GetIconInfo` made for the caller.
        unsafe {
            if !info.hbmColor.is_null() {
                DeleteObject(info.hbmColor);
            }
            if !info.hbmMask.is_null() {
                DeleteObject(info.hbmMask);
            }
        }
        pixels
    }

    /// Writes the first icon of `executable`, at 256 pixels where it has that size, as a PNG file
    /// at `path`; `Ok(false)` when the executable has no icon.
    fn write_icon(executable: &str, path: &std::path::Path) -> std::io::Result<bool> {
        let executable = wide(executable);
        let mut icon: HICON = std::ptr::null_mut();
        // SAFETY: a NUL-terminated path; the large icon only (`MAKELONG(256, 0)`); the icon is
        // destroyed below.
        let result = unsafe { SHDefExtractIconW(executable.as_ptr(), 0, 0, &mut icon, std::ptr::null_mut(), 256) };
        if result != 0 || icon.is_null() {
            return Ok(false);
        }
        let pixels = icon_pixels(icon);
        // SAFETY: the icon of the call above.
        unsafe { DestroyIcon(icon) };
        let Some((width, height, rgba)) = pixels else {
            return Ok(false);
        };
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(path, encode_png(width, height, &rgba))?;
        Ok(true)
    }

    fn package_app_user_model_id() -> Option<String> {
        let mut length = 0u32;
        // SAFETY: asks for the length only.
        let error = unsafe { GetCurrentApplicationUserModelId(&mut length, std::ptr::null_mut()) };
        if error == APPMODEL_ERROR_NO_APPLICATION || length == 0 {
            return None;
        }
        let mut buffer = vec![0u16; length as usize];
        // SAFETY: a buffer of the length the system asked for.
        let error = unsafe { GetCurrentApplicationUserModelId(&mut length, buffer.as_mut_ptr()) };
        if error != 0 {
            return None;
        }
        // SAFETY: the buffer holds a NUL-terminated string.
        Some(unsafe { from_wide(buffer.as_ptr()) }).filter(|id| !id.is_empty())
    }

    fn explicit_app_user_model_id() -> Option<String> {
        let mut id: *mut u16 = std::ptr::null_mut();
        // SAFETY: the system writes a string of the COM allocator, which is freed below.
        let result = unsafe { GetCurrentProcessExplicitAppUserModelID(&mut id) };
        if result != 0 || id.is_null() {
            return None;
        }
        // SAFETY: a NUL-terminated string of the system.
        let value = unsafe { from_wide(id) };
        // SAFETY: the string of the call, freed once.
        unsafe { CoTaskMemFree(id.cast()) };
        Some(value).filter(|id| !id.is_empty())
    }

    /// The app notifications of the application, bound with the service locator.
    pub(crate) struct Win32Notifications {
        identity: OnceCell<Result<Identity, AppNotificationError>>,
        /// The cookie of the class object of the activator, while registered.
        class_object: Cell<Option<u32>>,
        invoked: RefCell<Option<Rc<dyn Fn(AppNotificationActivatedEventArgs)>>>,
        launch_activation: RefCell<Option<AppNotificationActivatedEventArgs>>,
        /// Activations received before `register`.
        pending: RefCell<VecDeque<Activation>>,
        /// The notifications shown in this run: identifier, tag and group.
        shown: RefCell<Vec<(u32, String, String)>>,
    }

    impl Win32Notifications {
        pub(crate) fn new(message_window: isize) -> Rc<Win32Notifications> {
            MESSAGE_WINDOW.store(message_window, Ordering::Release);
            let this = Rc::new(Win32Notifications {
                identity: OnceCell::new(),
                class_object: Cell::new(None),
                invoked: RefCell::new(None),
                launch_activation: RefCell::new(None),
                pending: RefCell::new(VecDeque::new()),
                shown: RefCell::new(Vec::new()),
            });
            CURRENT.with(|current| *current.borrow_mut() = Rc::downgrade(&this));
            this
        }

        fn identity(&self) -> Result<Identity, AppNotificationError> {
            self.identity.get_or_init(Identity::of_process).clone()
        }

        fn notifier(&self, identity: &Identity) -> Result<ComPtr<IToastNotifier>, HResult> {
            let statics = NativeWinRTMethods::create_activation_factory::<IToastNotificationManagerStatics>(TOAST_NOTIFICATION_MANAGER)?;
            let notifier = if identity.packaged {
                statics.create_toast_notifier()?
            } else {
                let id = HStringInterop::new(Some(&identity.app_user_model_id))?;
                statics.create_toast_notifier_with_id(id.handle())?
            };
            notifier.ok_or(HResult::POINTER)
        }

        fn history() -> Result<ComPtr<IToastNotificationHistory>, HResult> {
            let statics =
                NativeWinRTMethods::create_activation_factory::<IToastNotificationManagerStatics2>(TOAST_NOTIFICATION_MANAGER)?;
            statics.history()?.ok_or(HResult::POINTER)
        }

        fn create_toast(&self, notification: &AppNotification, tag: &str, group: &str) -> Result<ComPtr<IToastNotification>, HResult> {
            let document = NativeWinRTMethods::create_instance::<IXmlDocumentIO>("Windows.Data.Xml.Dom.XmlDocument")?;
            let xml = HStringInterop::new(Some(&toast_xml(notification)))?;
            document.load_xml(xml.handle())?;
            let document = document.cast::<IXmlDocument>()?;
            let factory =
                NativeWinRTMethods::create_activation_factory::<IToastNotificationFactory>("Windows.UI.Notifications.ToastNotification")?;
            let toast = factory.create_toast_notification(Some(&document))?.ok_or(HResult::POINTER)?;

            let toast2 = toast.cast::<IToastNotification2>()?;
            let tag = HStringInterop::new(Some(tag))?;
            toast2.set_tag(tag.handle())?;
            let group = HStringInterop::new(Some(group))?;
            toast2.set_group(group.handle())?;
            if notification.suppress_display() {
                toast2.set_suppress_popup(1)?;
            }
            if notification.priority() == AppNotificationPriority::High {
                // Windows 10 version 1709 and later; older systems show it with the default priority.
                if let Ok(toast4) = toast.cast::<IToastNotification4>() {
                    toast4.set_priority(1)?;
                }
            }
            if notification.expires_on_reboot() {
                if let Ok(toast6) = toast.cast::<IToastNotification6>() {
                    toast6.set_expires_on_reboot(1)?;
                }
            }
            if let Some(expiration) = notification.expiration() {
                let statics = NativeWinRTMethods::create_activation_factory::<IPropertyValueStatics>("Windows.Foundation.PropertyValue")?;
                let value = statics.create_date_time(date_time_ticks(expiration))?.ok_or(HResult::POINTER)?;
                let reference = value.cast::<IReferenceDateTime>()?;
                toast.set_expiration_time(Some(&reference))?;
            }
            Ok(toast)
        }

        /// Takes the activations the activator received, and delivers them where `register` was
        /// called; keeps them for `register` otherwise.
        fn deliver(&self) {
            let received: Vec<Activation> = {
                let mut queue = ACTIVATIONS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                queue.drain(..).collect()
            };
            self.pending.borrow_mut().extend(received);
            let invoked = self.invoked.borrow().clone();
            let Some(invoked) = invoked else { return };
            loop {
                let next = self.pending.borrow_mut().pop_front();
                let Some((argument, user_input)) = next else { break };
                invoked(AppNotificationActivatedEventArgs::new(argument, user_input));
            }
        }

        fn revoke_class_object(&self) {
            if let Some(cookie) = self.class_object.take() {
                // SAFETY: a cookie of `CoRegisterClassObject`, revoked once.
                unsafe { CoRevokeClassObject(cookie) };
            }
        }

        /// Waits, dispatching calls of COM, until the activator received the activation that
        /// started the process, or the timeout.
        fn wait_for_launch_activation() {
            // SAFETY: an unnamed manual-reset event, closed below.
            let event: HANDLE = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
            if event.is_null() {
                return;
            }
            LAUNCH_EVENT.store(event as isize, Ordering::Release);
            let already = !ACTIVATIONS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).is_empty();
            if !already {
                let mut index = 0u32;
                // SAFETY: one handle that lives through the call.
                unsafe { CoWaitForMultipleHandles(COWAIT_DISPATCH_CALLS as u32, LAUNCH_ACTIVATION_TIMEOUT_MS, 1, &event, &mut index) };
            }
            LAUNCH_EVENT.store(0, Ordering::Release);
            // SAFETY: the event of this function, closed once.
            unsafe { CloseHandle(event) };
        }
    }

    impl INotificationImpl for Win32Notifications {
        fn register(&self, invoked: Rc<dyn Fn(AppNotificationActivatedEventArgs)>) -> Result<(), AppNotificationError> {
            let identity = self.identity()?;
            *self.invoked.borrow_mut() = Some(invoked);
            if self.class_object.get().is_none() {
                let factory = make_com::<IClassFactory, _>(ActivatorFactory);
                let mut cookie = 0u32;
                let clsid = identity.clsid();
                // SAFETY: the class and the factory live through the call; COM keeps a reference
                // to the factory until the class object is revoked.
                let result = unsafe {
                    CoRegisterClassObject(&clsid, factory.as_ptr().cast(), CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE, &mut cookie)
                };
                if let Err(error) = HResult::check(result as RawHResult) {
                    *self.invoked.borrow_mut() = None;
                    return Err(platform_error("the activator could not be registered", error));
                }
                self.class_object.set(Some(cookie));
            }
            if launched_by_com(std::env::args()) && self.launch_activation.borrow().is_none() {
                Self::wait_for_launch_activation();
                let received: Vec<Activation> =
                    ACTIVATIONS.lock().unwrap_or_else(std::sync::PoisonError::into_inner).drain(..).collect();
                self.pending.borrow_mut().extend(received);
                if let Some((argument, user_input)) = self.pending.borrow_mut().pop_front() {
                    *self.launch_activation.borrow_mut() = Some(AppNotificationActivatedEventArgs::new(argument, user_input));
                }
            }
            // Activations received before `register`, after the one that started the process,
            // arrive once `register` returned.
            if !self.pending.borrow().is_empty() {
                post_message(MESSAGE_WINDOW.load(Ordering::Acquire), WM_NOTIFICATION_ACTIVATED, 0, 0);
            }
            Ok(())
        }

        fn unregister(&self) {
            self.revoke_class_object();
            *self.invoked.borrow_mut() = None;
        }

        fn unregister_all(&self) {
            self.unregister();
            if let Ok(identity) = self.identity() {
                if let Ok(history) = Self::history() {
                    if let Ok(id) = HStringInterop::new(Some(&identity.app_user_model_id)) {
                        let _ = history.clear_with_id(id.handle());
                    }
                }
                identity.delete_registration();
            }
        }

        fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
            self.launch_activation.borrow_mut().take()
        }

        fn setting(&self) -> AppNotificationSetting {
            let Ok(identity) = self.identity() else {
                return AppNotificationSetting::Unsupported;
            };
            match self.notifier(&identity).and_then(|notifier| notifier.setting()) {
                Ok(value) => notification_setting_from(value),
                Err(_) => AppNotificationSetting::Unsupported,
            }
        }

        fn request_permission(&self) -> Pin<Box<dyn Future<Output = bool>>> {
            // Windows asks nothing: the user turns notifications off in the settings.
            Box::pin(std::future::ready(self.setting() == AppNotificationSetting::Enabled))
        }

        fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
            let identity = self.identity()?;
            let (tag, group) = toast_tag_and_group(notification.id(), notification.tag(), notification.group());
            let toast = self
                .create_toast(notification, &tag, &group)
                .map_err(|error| platform_error("the notification could not be made", error))?;
            self.notifier(&identity)
                .and_then(|notifier| notifier.show(Some(&toast)))
                .map_err(|error| platform_error("the notification could not be shown", error))?;
            let mut shown = self.shown.borrow_mut();
            // A notification with the tag and group of one that is shown replaces it.
            shown.retain(|(_, shown_tag, shown_group)| *shown_tag != tag || *shown_group != group);
            shown.push((notification.id(), tag, group));
            Ok(())
        }

        fn remove(&self, removal: AppNotificationRemoval) -> Result<(), AppNotificationError> {
            let identity = self.identity()?;
            let calls = history_removals(&removal, &self.shown.borrow());
            let history = Self::history().map_err(|error| platform_error("the notifications could not be removed", error))?;
            let id = HStringInterop::new(Some(&identity.app_user_model_id)).map_err(|error| platform_error("the notifications could not be removed", error))?;
            for call in calls {
                let result = match &call {
                    HistoryRemoval::GroupedTag { tag, group } => HStringInterop::new(Some(tag)).and_then(|tag| {
                        let group = HStringInterop::new(Some(group))?;
                        history.remove_grouped_tag_with_id(tag.handle(), group.handle(), id.handle())
                    }),
                    HistoryRemoval::Group(group) => HStringInterop::new(Some(group))
                        .and_then(|group| history.remove_group_with_id(group.handle(), id.handle())),
                    HistoryRemoval::All => history.clear_with_id(id.handle()),
                };
                // A toast that is not there any more is not an error of the removal.
                if let Err(error) = result {
                    if let Some(logger) = Logger::try_get(LogEventLevel::Debug, LogArea::WIN32_PLATFORM) {
                        logger.log_with_values(None, "A notification could not be removed: {0}", &[&error]);
                    }
                }
            }
            retain_after_removal(&removal, &mut self.shown.borrow_mut());
            Ok(())
        }
    }

    impl Drop for Win32Notifications {
        fn drop(&mut self) {
            self.revoke_class_object();
        }
    }

    /// Delivers the activations the activator posted ([`WM_NOTIFICATION_ACTIVATED`]), on the UI
    /// thread.
    pub(crate) fn deliver_pending_activations() {
        if let Some(notifications) = CURRENT.with(|current| current.borrow().upgrade()) {
            notifications.deliver();
        }
    }

    /// The class factory of the activator.
    struct ActivatorFactory;

    impl IClassFactoryImpl for ActivatorFactory {
        fn create_instance(&self, outer: *mut c_void, riid: *const Guid, object: *mut *mut c_void) -> Result<(), HResult> {
            if object.is_null() || riid.is_null() {
                return Err(HResult::POINTER);
            }
            // SAFETY: the out parameter of the call, cleared first as COM asks.
            unsafe { object.write(std::ptr::null_mut()) };
            if !outer.is_null() {
                // CLASS_E_NOAGGREGATION
                return Err(HResult(0x8004_0110));
            }
            let activator = make_com::<INotificationActivationCallback, _>(Activator);
            // SAFETY: the identifier and the out parameter of the call.
            HResult::check(unsafe { activator.query_interface_raw(&*riid, object) })
        }

        fn lock_server(&self, _lock: i32) -> Result<(), HResult> {
            Ok(())
        }
    }

    /// The activator: queues the activation for the UI thread and wakes it.
    struct Activator;

    /// `NOTIFICATION_USER_INPUT_DATA`.
    #[repr(C)]
    struct NotificationUserInputData {
        key: *const u16,
        value: *const u16,
    }

    impl INotificationActivationCallbackImpl for Activator {
        fn activate(&self, _app_user_model_id: *mut u16, invoked_args: *mut u16, data: *mut c_void, count: u32) -> Result<(), HResult> {
            // SAFETY: the strings and the array of the call, which live through it.
            let argument = unsafe { from_wide(invoked_args) };
            let pairs = if data.is_null() {
                Vec::new()
            } else {
                // SAFETY: `count` entries of the system's array.
                let entries = unsafe { std::slice::from_raw_parts(data.cast::<NotificationUserInputData>(), count as usize) };
                // SAFETY: the strings of the entries.
                entries.iter().map(|entry| unsafe { (from_wide(entry.key), from_wide(entry.value)) }).collect()
            };
            ACTIVATIONS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push_back((argument, user_input_of(pairs)));
            let event = LAUNCH_EVENT.load(Ordering::Acquire);
            if event != 0 {
                // SAFETY: the event `register` waits on, open while it is stored.
                unsafe { SetEvent(event as HANDLE) };
            }
            post_message(MESSAGE_WINDOW.load(Ordering::Acquire), WM_NOTIFICATION_ACTIVATED, 0, 0);
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_controls::app_notifications::{AppNotificationBuilder, AppNotificationButton};
    use std::time::Duration;

    #[test]
    fn icons_become_png_files() {
        // Two pixels: blue opaque and red half transparent, as BGRA.
        assert_eq!(icon_rgba(&[255, 0, 0, 255, 0, 0, 255, 128]), [0, 0, 255, 255, 255, 0, 0, 128]);
        // An icon without alpha is opaque.
        assert_eq!(icon_rgba(&[1, 2, 3, 0]), [3, 2, 1, 255]);

        assert_eq!(crc32(&[b"IEND"]), 0xAE42_6082);
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
        let png = encode_png(2, 1, &[0, 0, 255, 255, 255, 0, 0, 128]);
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(&png[16..24], &[0, 0, 0, 2, 0, 0, 0, 1]);
        assert!(png.ends_with(&[0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82]));
        // The stored block holds the filter byte and the row, and the zlib stream ends with their
        // Adler-32.
        let idat = png.windows(4).position(|window| window == b"IDAT").unwrap();
        let data = &png[idat + 4..];
        assert_eq!(&data[..2], &[0x78, 0x01]);
        assert_eq!(&data[2..7], &[1, 9, 0, 0xF6, 0xFF]);
        assert_eq!(&data[7..16], &[0, 0, 0, 255, 255, 255, 0, 0, 128]);
        assert_eq!(&data[16..20], &adler32(&[0, 0, 0, 255, 255, 255, 0, 0, 128]).to_be_bytes());

        assert_eq!(icon_file_name("FerroUI.App.1A2B"), "FerroUI.App.1A2B.png");
        assert_eq!(icon_file_name("Contoso\\Mail App"), "Contoso_Mail_App.png");
    }

    #[test]
    fn xml_text_is_escaped() {
        assert_eq!(xml_escape(r#"a<b>&"c"'"#), "a&lt;b&gt;&amp;&quot;c&quot;&apos;");
        assert_eq!(xml_escape("line\nnext\u{1}"), "line\nnext");
    }

    #[test]
    fn times_are_written_as_utc() {
        assert_eq!(iso8601_utc(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        let time = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        assert_eq!(iso8601_utc(time), "2023-11-14T22:13:20Z");
        // A leap day.
        assert_eq!(iso8601_utc(UNIX_EPOCH + Duration::from_secs(951_782_400)), "2000-02-29T00:00:00Z");
        // DateTime ticks count from 1601.
        assert_eq!(date_time_ticks(UNIX_EPOCH), 116_444_736_000_000_000);
        assert_eq!(date_time_ticks(UNIX_EPOCH + Duration::from_millis(1)), 116_444_736_000_010_000);
    }

    #[test]
    fn a_notification_becomes_toast_xml() {
        let notification = AppNotificationBuilder::new()
            .add_argument("conversation", "9")
            .add_text("Ada <Lovelace>")
            .add_text("Sent you a picture")
            .set_attribution_text("via Mail")
            .add_text_box("reply", Some("Type a reply".to_owned()), None)
            .add_button(
                AppNotificationButton::new("Send")
                    .add_argument("action", "reply")
                    .set_input_id("reply")
                    .set_button_style(AppNotificationButtonStyle::Success),
            )
            .set_scenario(AppNotificationScenario::Reminder)
            .mute_audio()
            .build_notification()
            .unwrap();
        let xml = toast_xml(&notification);
        assert!(xml.starts_with("<toast launch=\"conversation=9\" scenario=\"reminder\" useButtonStyle=\"true\">"), "{xml}");
        assert!(xml.contains("<binding template=\"ToastGeneric\"><text>Ada &lt;Lovelace&gt;</text><text>Sent you a picture</text>"));
        assert!(xml.contains("<text placement=\"attribution\">via Mail</text>"));
        assert!(xml.contains("<actions><input id=\"reply\" type=\"text\" placeHolderContent=\"Type a reply\"/>"));
        assert!(xml.contains(
            "<action content=\"Send\" arguments=\"action=reply\" activationType=\"foreground\" hint-buttonStyle=\"Success\" hint-inputId=\"reply\"/>"
        ));
        assert!(xml.ends_with("</actions><audio silent=\"true\"/></toast>"));
    }

    /// The XML of a notification with every part loads into the XML document of the system.
    #[cfg(windows)]
    #[test]
    fn the_toast_xml_is_well_formed_for_the_system() {
        use crate::win_rt::{HStringInterop, IXmlDocumentIO, NativeWinRTMethods};
        use ferroui_base::utilities::Uri;
        let image = Uri::absolute("file:///C:/Windows/Web/Screen/img100.jpg").unwrap();
        let notification = AppNotificationBuilder::new()
            .add_argument("a", "1;2=3%")
            .add_text("Title & <more>")
            .set_hero_image(image.clone())
            .set_app_logo_override(image, ferroui_controls::app_notifications::AppNotificationImageCrop::Circle)
            .add_text_box("reply", Some("\"quoted\"".to_owned()), Some("It's".to_owned()))
            .add_button(AppNotificationButton::new("Open").set_invoke_uri(Uri::absolute("https://example.com/?a=1&b=2").unwrap()))
            .set_time_stamp(UNIX_EPOCH + Duration::from_secs(1_700_000_000))
            .build_notification()
            .unwrap();
        let document = NativeWinRTMethods::create_instance::<IXmlDocumentIO>("Windows.Data.Xml.Dom.XmlDocument").unwrap();
        let xml = HStringInterop::new(Some(&toast_xml(&notification))).unwrap();
        document.load_xml(xml.handle()).unwrap();
    }

    #[test]
    fn a_plain_notification_has_no_actions_and_no_launch() {
        let notification = AppNotificationBuilder::new().add_text("Hello").build_notification().unwrap();
        assert_eq!(
            toast_xml(&notification),
            "<toast><visual><binding template=\"ToastGeneric\"><text>Hello</text></binding></visual></toast>"
        );
    }

    #[test]
    fn every_toast_has_a_tag_and_a_group() {
        assert_eq!(toast_tag_and_group(7, None, None), ("7".to_owned(), DEFAULT_GROUP.to_owned()));
        assert_eq!(toast_tag_and_group(7, Some("t"), None), ("t".to_owned(), DEFAULT_GROUP.to_owned()));
        assert_eq!(toast_tag_and_group(7, Some(""), Some("g")), ("7".to_owned(), "g".to_owned()));
        assert_eq!(toast_tag_and_group(7, Some("t"), Some("g")), ("t".to_owned(), "g".to_owned()));
    }

    #[test]
    fn removals_name_the_tags_and_groups_that_were_shown() {
        let shown = vec![
            (1, "1".to_owned(), DEFAULT_GROUP.to_owned()),
            (2, "news".to_owned(), "sports".to_owned()),
            (3, "news".to_owned(), "weather".to_owned()),
        ];
        let grouped = |tag: &str, group: &str| HistoryRemoval::GroupedTag { tag: tag.to_owned(), group: group.to_owned() };
        assert_eq!(history_removals(&AppNotificationRemoval::Id(1), &shown), [grouped("1", DEFAULT_GROUP)]);
        assert_eq!(history_removals(&AppNotificationRemoval::Id(9), &shown), []);
        assert_eq!(
            history_removals(&AppNotificationRemoval::Tag("news".to_owned()), &shown),
            [grouped("news", DEFAULT_GROUP), grouped("news", "sports"), grouped("news", "weather")]
        );
        assert_eq!(
            history_removals(&AppNotificationRemoval::Group("sports".to_owned()), &shown),
            [HistoryRemoval::Group("sports".to_owned())]
        );
        assert_eq!(history_removals(&AppNotificationRemoval::All, &shown), [HistoryRemoval::All]);

        let mut remaining = shown.clone();
        retain_after_removal(&AppNotificationRemoval::Tag("news".to_owned()), &mut remaining);
        assert_eq!(remaining.len(), 1);
        retain_after_removal(&AppNotificationRemoval::All, &mut remaining);
        assert!(remaining.is_empty());
    }

    #[test]
    fn the_identity_of_an_unpackaged_application_is_stable_and_valid() {
        let id = app_user_model_id_for(r"C:\Program Files\My App\my app.exe");
        assert!(id.starts_with("FerroUI.myapp."), "{id}");
        assert!(id.len() <= 128);
        assert!(!id.contains(' '));
        // The same path, in any case, has the same hash; another path another one.
        let hash = |id: &str| id.rsplit('.').next().unwrap().to_owned();
        assert_eq!(hash(&id), hash(&app_user_model_id_for(r"c:\program files\my app\MY APP.exe")));
        assert_eq!(file_stem_of(r"C:\a.b\c.d.exe"), "c.d");
        assert_eq!(file_stem_of("/usr/bin/app"), "app");
        assert_ne!(id, app_user_model_id_for(r"D:\my app.exe"));
        let long = format!(r"C:\{}.exe", "x".repeat(300));
        assert_eq!(app_user_model_id_for(&long).len(), 128);

        let clsid = activator_clsid_for(&id);
        assert_eq!(clsid, activator_clsid_for(&id));
        assert_ne!(clsid, activator_clsid_for("FerroUI.Other.0"));
        let text = guid_string(clsid);
        assert_eq!(text.len(), 38);
        // Version 4, variant 10.
        assert_eq!(&text[15..16], "4");
        assert!(matches!(&text[20..21], "8" | "9" | "A" | "B"), "{text}");
        assert_eq!(guid_string(0x53E31837_6600_4A81_9395_75CFFE746F94), "{53E31837-6600-4A81-9395-75CFFE746F94}");
    }

    #[test]
    fn the_settings_and_the_launch_of_the_system_are_read() {
        assert_eq!(notification_setting_from(0), AppNotificationSetting::Enabled);
        assert_eq!(notification_setting_from(2), AppNotificationSetting::DisabledForUser);
        assert_eq!(notification_setting_from(4), AppNotificationSetting::DisabledByManifest);
        assert!(launched_by_com(["app.exe", "-Embedding"]));
        assert!(launched_by_com(["app.exe", "/embedding"]));
        assert!(!launched_by_com(["-Embedding"]));
        assert!(!launched_by_com(["app.exe", "--embedding"]));
        let input = user_input_of([("reply".to_owned(), "Hi".to_owned()), (String::new(), "x".to_owned())]);
        assert_eq!(input.len(), 1);
        assert_eq!(input["reply"], "Hi");
    }
}
