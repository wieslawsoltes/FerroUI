//! The toast notifications of Windows (#1276, #1868; docs/porting/native-os-integration.md,
//! section 3.10).
//!
//! Not from upstream. `ToastNotificationManager` shows the notifications of
//! `AppNotificationManager` from their XML (`AppNotification::payload`): the texts, the images
//! Windows can load with their alternate texts, the progress bar, the inputs, the buttons (their
//! styles, tool tips and icons; a button with an invoke URI opens it, a protocol activation) and
//! the sound. The tag, the group, the suppressed display, the priority (Windows 10 version 1709
//! and later), the expiration and the expiry on reboot (version 1903 and later) are properties of
//! the toast. A notification without a tag gets one from its id, so that it can be removed.
//!
//! The service shows the toasts of the application user model id of the application, its
//! identity: the one of its package for a packaged application; for an unpackaged one, the one it
//! set with `SetCurrentProcessExplicitAppUserModelID` and registered (a Start menu shortcut with
//! the id, or the `AppUserModelId` key of the registry), or the one
//! `AppNotificationManager::register_with` gives it. Without an identity `is_supported` is
//! `false`. Nothing is written to the registry or to the disk unless the application calls
//! `register_with`.
//!
//! `register_with` (`Register(String, Uri)` of the Windows App SDK) is for an unpackaged
//! application, which calls it in every run before its first window is shown. A packaged
//! application keeps the identity of its package, and nothing is written. An unpackaged one keeps
//! the id the process set, or is given `FerroUI.<executable>.<hash of its path>`, which is set for
//! the process; then the call writes, for the current user, the values `DisplayName`, `IconUri`
//! and `CustomActivator` of `Software\Classes\AppUserModelId\<id>`, replacing those it finds, and
//! the key `Software\Classes\CLSID\{activator}` whose `LocalServer32` is the executable. The
//! activator is a class id derived from the id. `IconUri` is the file of `icon_uri` (a `file:` URI
//! or a path); without one, a PNG of the executable's icon, written to
//! `%LOCALAPPDATA%\FerroUI\Notifications\<id>.png` (no value without an icon).
//!
//! `unregister_all` removes the notifications of the application and exactly what
//! `register_with` wrote: for the id of the identity and the id `register_with` makes for the
//! executable, when the `CustomActivator` of the id is the activator derived from it, the three
//! values (and the key of the id when nothing else is left in it), the key of the activator and
//! the PNG. A registration the application made itself has an activator of its own, and is left.
//!
//! When the identity has an activator, `register` registers its class object
//! (`INotificationActivationCallback`): the `ToastActivatorCLSID` the manifest of a package
//! declares for the application, or the `CustomActivator` of the registry for an unpackaged one
//! (the one `register_with` wrote, or the application's own). The activator reports a click on the
//! notification or one of its buttons with the text typed into its inputs, by their ids; it
//! queues the activation, and the UI thread raises `AppNotificationManager::raise_notification_invoked`.
//! When COM started the process to call the activator (`-Embedding` for an unpackaged
//! application, the `-ToastActivated` a package declares by convention), `register` waits up to 5
//! seconds, dispatching the calls of COM, for that activation and keeps it for
//! `take_launch_activation`, which `AppNotificationManager::register` reads. Without an activator
//! a click raises `NotificationInvoked` while the application runs, through the `Activated`
//! event of the toast, without the values of the inputs, and an application that is not running
//! is not started.
//!
//! `setting` maps the `Setting` of the toast notifier; `request_permission` asks nothing, as
//! Windows does not ask, and resolves with whether the setting is `Enabled`. The removal by id
//! uses the tags and groups of the notifications shown in this run; the removals by tag (without
//! a group and in the groups it was shown in), by tag and group, and by group go to the history of
//! the notification center, so they also reach the notifications of an earlier run. The removals
//! return nothing.
//!
//! What is not a call into the system (the ids, the activator, the registration, the icon file,
//! the manifest, the removals, the setting and the times) builds on every system, and its tests run
//! on the development machine.

use ferroui_windowing_contracts::platform::notifications::AppNotificationSetting;
use ferroui_platform_core::utilities::{DateTime, Uri};
use ferroui_microcom::Guid;
use std::collections::BTreeMap;

/// The longest application user model id Windows takes.
const AUMID_LENGTH: usize = 128;

/// The values `register_with` writes in the key of the application user model id, which
/// `unregister_all` removes.
const REGISTRATION_VALUES: [&str; 3] = ["DisplayName", "IconUri", "CustomActivator"];

/// The ticks of `DateTime` from 0001-01-01 to 1601-01-01, the start of the times of Windows.
const TICKS_TO_1601: i64 = 504_911_232_000_000_000;

/// A notification shown in this run: its id, tag and group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    id: u32,
    tag: String,
    group: String,
}

/// What the application asks to remove.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Removal<'a> {
    Id(u32),
    Tag(&'a str),
    TagAndGroup(&'a str, &'a str),
    Group(&'a str),
    All,
}

/// A call of the toast history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HistoryRemoval {
    /// `RemoveGroupedTagWithId`.
    GroupedTag { tag: String, group: String },
    /// `RemoveGroupWithId`.
    Group(String),
    /// `ClearWithId`.
    All,
}

/// The tag Windows keeps a notification by: its own, or one made from its id.
pub(crate) fn toast_tag(id: u32, tag: &str) -> String {
    if tag.is_empty() {
        format!("ferroui.{id}")
    } else {
        tag.to_string()
    }
}

/// Records a shown notification: it replaces the one with its tag and group and the one with its
/// id.
pub(crate) fn record_shown(shown: &mut Vec<Entry>, entry: Entry) {
    shown.retain(|other| !(other.tag == entry.tag && other.group == entry.group) && other.id != entry.id);
    shown.push(entry);
}

/// The calls of the toast history for a removal, given the notifications shown in this run. A
/// tag without a group is removed without a group and in the groups it was shown in; an id not
/// shown in this run removes nothing.
pub(crate) fn history_removals(removal: Removal<'_>, shown: &[Entry]) -> Vec<HistoryRemoval> {
    let grouped = |tag: &str, group: &str| HistoryRemoval::GroupedTag { tag: tag.to_string(), group: group.to_string() };
    match removal {
        Removal::Id(id) => shown.iter().filter(|entry| entry.id == id).map(|entry| grouped(&entry.tag, &entry.group)).collect(),
        Removal::Tag(tag) => {
            let mut groups = vec![""];
            for entry in shown.iter().filter(|entry| entry.tag == tag) {
                if !groups.contains(&entry.group.as_str()) {
                    groups.push(&entry.group);
                }
            }
            groups.into_iter().map(|group| grouped(tag, group)).collect()
        }
        Removal::TagAndGroup(tag, group) => vec![grouped(tag, group)],
        Removal::Group(group) => vec![HistoryRemoval::Group(group.to_string())],
        Removal::All => vec![HistoryRemoval::All],
    }
}

/// The notifications shown in this run that remain after a removal.
pub(crate) fn retain_after_removal(removal: Removal<'_>, shown: &mut Vec<Entry>) {
    match removal {
        Removal::Id(id) => shown.retain(|entry| entry.id != id),
        Removal::Tag(tag) => shown.retain(|entry| entry.tag != tag),
        Removal::TagAndGroup(tag, group) => shown.retain(|entry| entry.tag != tag || entry.group != group),
        Removal::Group(group) => shown.retain(|entry| entry.group != group),
        Removal::All => shown.clear(),
    }
}

/// The setting of `IToastNotifier.Setting` (`NotificationSetting`).
pub(crate) fn notification_setting_from(value: i32) -> AppNotificationSetting {
    match value {
        0 => AppNotificationSetting::Enabled,
        2 => AppNotificationSetting::DisabledForUser,
        3 => AppNotificationSetting::DisabledByGroupPolicy,
        4 => AppNotificationSetting::DisabledByManifest,
        _ => AppNotificationSetting::DisabledForApplication,
    }
}

/// Whether COM started the process to call its activator: the `-Embedding` argument of a local
/// server, or the `-ToastActivated` a package declares for its activator by convention.
pub(crate) fn launched_by_com<S: AsRef<str>>(args: impl IntoIterator<Item = S>) -> bool {
    args.into_iter().skip(1).any(|arg| {
        let arg = arg.as_ref();
        ["-Embedding", "/Embedding", "-ToastActivated"].iter().any(|known| arg.eq_ignore_ascii_case(known))
    })
}

/// The user input of an activation, from the pairs of the system.
pub(crate) fn user_input_of(pairs: impl IntoIterator<Item = (String, String)>) -> BTreeMap<String, String> {
    pairs.into_iter().filter(|(key, _)| !key.is_empty()).collect()
}

/// A time as a `DateTime` of the Windows Runtime: 100-nanosecond ticks since 1601-01-01 in UTC.
pub(crate) fn win_rt_date_time(time: DateTime) -> i64 {
    time.to_universal_time().ticks() - TICKS_TO_1601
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

/// The name of the file of a Windows path without its extension (`\` and `/` separate).
fn file_stem_of(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

/// The application user model id `register_with` gives an unpackaged application without one:
/// `FerroUI.`, the name of the executable (letters, digits and `-`) and a hash of its path, which
/// keeps two copies of one application apart. At most 128 characters.
pub(crate) fn app_user_model_id_for(executable_path: &str) -> String {
    let mut name: String = file_stem_of(executable_path).chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    if name.is_empty() {
        name.push_str("Application");
    }
    let hash = fnv1a(&executable_path.to_lowercase(), 0xCBF2_9CE4_8422_2325);
    let suffix = format!(".{hash:016x}");
    name.truncate(AUMID_LENGTH - "FerroUI.".len() - suffix.len());
    format!("FerroUI.{name}{suffix}")
}

/// The activator `register_with` registers for an application user model id: a class id made
/// from the id (two FNV-1a hashes, with the bits of version 4 and of the variant), the same in
/// every run.
pub(crate) fn activator_clsid_for(app_user_model_id: &str) -> Guid {
    let high = fnv1a(app_user_model_id, 0xCBF2_9CE4_8422_2325);
    let low = fnv1a(app_user_model_id, 0x8422_2325_CBF2_9CE4) ^ high.rotate_left(17);
    let value = (u128::from(high) << 64) | u128::from(low);
    let value = (value & !(0xF000u128 << 64) | (0x4000u128 << 64)) & !(0xC000u128 << 48) | (0x8000u128 << 48);
    Guid::from_u128(value)
}

/// A class id as the registry writes it: `{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}`.
pub(crate) fn registry_guid(guid: Guid) -> String {
    format!("{{{}}}", guid.to_string().to_ascii_uppercase())
}

/// The key of the registration of an application user model id, under `HKEY_CURRENT_USER`.
pub(crate) fn app_user_model_id_key(app_user_model_id: &str) -> String {
    format!("Software\\Classes\\AppUserModelId\\{app_user_model_id}")
}

/// The key of the class of an activator, under `HKEY_CURRENT_USER`.
pub(crate) fn activator_key(activator: Guid) -> String {
    format!("Software\\Classes\\CLSID\\{}", registry_guid(activator))
}

/// Whether the registration of `app_user_model_id`, whose `CustomActivator` is
/// `custom_activator`, is the one `register_with` wrote: its activator is the one derived from the
/// id.
pub(crate) fn is_own_registration(app_user_model_id: &str, custom_activator: Option<&str>) -> bool {
    custom_activator.and_then(Guid::parse) == Some(activator_clsid_for(app_user_model_id))
}

/// What `register_with` writes in the registry for an unpackaged application.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Registration {
    pub(crate) app_user_model_id: String,
    pub(crate) display_name: String,
    /// The file of the icon.
    pub(crate) icon: Option<String>,
    pub(crate) executable: String,
}

impl Registration {
    /// The values written under `HKEY_CURRENT_USER`: the key, the name of the value (empty for
    /// the default value of the key) and the string.
    pub(crate) fn values(&self) -> Vec<(String, &'static str, String)> {
        let id_key = app_user_model_id_key(&self.app_user_model_id);
        let activator = activator_clsid_for(&self.app_user_model_id);
        let mut values = vec![(id_key.clone(), "DisplayName", self.display_name.clone())];
        if let Some(icon) = &self.icon {
            values.push((id_key.clone(), "IconUri", icon.clone()));
        }
        values.push((id_key, "CustomActivator", registry_guid(activator)));
        values.push((format!("{}\\LocalServer32", activator_key(activator)), "", format!("\"{}\"", self.executable)));
        values
    }
}

/// The name an application registers: `display_name`, or the name of its executable when it is
/// empty.
pub(crate) fn display_name_or_executable(display_name: &str, executable: &str) -> String {
    let display_name = display_name.trim();
    if display_name.is_empty() {
        file_stem_of(executable).to_string()
    } else {
        display_name.to_string()
    }
}

/// The file of the icon of a registration: the local path of a `file:` URI, or a drive or UNC
/// path; `None` for another URI, which the registration cannot point to.
pub(crate) fn icon_file_path(icon_uri: &str) -> Option<String> {
    let icon_uri = icon_uri.trim();
    match icon_uri.split_once(':').map(|(scheme, _)| scheme) {
        Some(scheme) if scheme.eq_ignore_ascii_case("file") => Uri::absolute(icon_uri).ok().map(|uri| uri.local_path()),
        Some(drive) if drive.len() == 1 && drive.bytes().all(|byte| byte.is_ascii_alphabetic()) => Some(icon_uri.to_string()),
        None if icon_uri.starts_with("\\\\") => Some(icon_uri.to_string()),
        _ => None,
    }
}

/// The file name of the icon of an application user model id: the characters a file name cannot
/// hold become `_`.
pub(crate) fn icon_file_name(app_user_model_id: &str) -> String {
    let stem: String = app_user_model_id
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' })
        .collect();
    format!("{stem}.png")
}

/// The pixels of an icon as straight RGBA, from the top-down BGRA rows of its color bitmap. An
/// icon whose alpha is zero everywhere (one made before icons had alpha) is opaque.
pub(crate) fn icon_rgba(bgra: &[u8]) -> Vec<u8> {
    let has_alpha = bgra.chunks_exact(4).any(|pixel| pixel[3] != 0);
    bgra.chunks_exact(4).flat_map(|pixel| [pixel[2], pixel[1], pixel[0], if has_alpha { pixel[3] } else { 255 }]).collect()
}

/// The CRC-32 of PNG over `parts`.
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
/// stored deflate blocks: an icon is small, and the crate links no compressor.
pub(crate) fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc32(&[kind, data]).to_be_bytes());
    }
    // Each row starts with the filter type 0 (none).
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

/// The application of a package's application user model id: the part after `!`.
pub(crate) fn application_id_of(app_user_model_id: &str) -> Option<&str> {
    app_user_model_id.split_once('!').map(|(_, application)| application)
}

/// The `ToastActivatorCLSID` the manifest of a package (`AppxManifest.xml`) declares for the
/// application `application_id`.
pub(crate) fn toast_activator_in_manifest(manifest: &str, application_id: &str) -> Option<Guid> {
    let mut rest = manifest;
    while let Some(start) = find_start_tag(rest, "Application") {
        let element = &rest[start..];
        let tag_end = element.find('>').map_or(element.len(), |end| end + 1);
        let start_tag = &element[..tag_end];
        // An element without content ends with its start tag.
        let end = if start_tag.ends_with("/>") {
            tag_end
        } else {
            element.find("</Application>").unwrap_or(element.len())
        };
        let (application, after) = element.split_at(end);
        if attribute_value(start_tag, "Id") == Some(application_id) {
            return attribute_value(application, "ToastActivatorCLSID").and_then(Guid::parse);
        }
        rest = after;
    }
    None
}

/// Where the start tag of the element `name` (without a prefix) begins in `text`.
fn find_start_tag(text: &str, name: &str) -> Option<usize> {
    let open = format!("<{name}");
    let mut from = 0;
    while let Some(found) = text[from..].find(&open) {
        let at = from + found;
        let next = text[at + open.len()..].chars().next();
        if next.is_some_and(|c| c.is_whitespace() || c == '>' || c == '/') {
            return Some(at);
        }
        from = at + open.len();
    }
    None
}

/// The value of the first attribute `name` in `text` (a name that follows white space).
fn attribute_value<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(found) = text[from..].find(name) {
        let at = from + found;
        from = at + name.len();
        let preceded = text[..at].chars().next_back().is_some_and(char::is_whitespace);
        let rest = text[from..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else { continue };
        let rest = rest.trim_start();
        let Some(quote) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') else { continue };
        if !preceded {
            continue;
        }
        let value = &rest[1..];
        return value.find(quote).map(|end| &value[..end]);
    }
    None
}

#[cfg(windows)]
pub use imp::Win32AppNotificationManager;

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::interop::unmanaged_methods::{get_module_handle, get_proc_address};
    use crate::jump_list::wide;
    use crate::win32_com::{IClassFactory, IClassFactoryImpl, INotificationActivationCallback, INotificationActivationCallbackImpl};
    use crate::win32_platform::Win32Platform;
    use crate::win_rt::{
        HStringInterop, IAgileObject, IAgileObjectImpl, IInspectable, IPropertyValueStatics, IReferenceDateTime,
        IToastActivatedEventArgs, IToastActivatedHandler, IToastActivatedHandlerImpl, IToastNotification,
        IToastNotification2, IToastNotification4, IToastNotification6, IToastNotificationFactory,
        IToastNotificationHistory, IToastNotificationManagerStatics, IToastNotificationManagerStatics2, IToastNotifier,
        IXmlDocument, IXmlDocumentIO, NativeWinRTMethods,
    };
    use ferroui_platform_core::logging::{LogArea, LogEventLevel, Logger};
    use ferroui_windowing_contracts::platform::notifications::{
        AppNotification, AppNotificationActivatedEventArgs, AppNotificationError, AppNotificationManager,
        AppNotificationPriority, IAppNotificationManagerImpl,
    };
    use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
    use ferroui_microcom::{make_com, make_com_with, ComPtr, HResult, InterfaceEntry, RawHResult};
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::ffi::{c_void, CStr};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, MutexGuard, PoisonError};
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS,
    };
    use windows_sys::Win32::System::Com::{
        CoRegisterClassObject, CoRevokeClassObject, CoTaskMemFree, CoWaitForMultipleHandles, CLSCTX_LOCAL_SERVER,
        COWAIT_DISPATCH_CALLS, REGCLS_MULTIPLEUSE,
    };
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteKeyValueW, RegDeleteKeyW, RegDeleteTreeW, RegGetValueW, RegOpenKeyExW, RegQueryInfoKeyW,
        RegSetKeyValueW, HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, KEY_READ, REG_SZ, RRF_RT_REG_SZ,
    };
    use windows_sys::Win32::UI::Shell::{
        GetCurrentProcessExplicitAppUserModelID, SHDefExtractIconW, SetCurrentProcessExplicitAppUserModelID,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};

    const TOAST_NOTIFICATION_MANAGER: &str = "Windows.UI.Notifications.ToastNotificationManager";
    /// How long `register` waits for the activation that started the process.
    const LAUNCH_ACTIVATION_TIMEOUT_MS: u32 = 5_000;
    /// `CLASS_E_NOAGGREGATION`.
    const CLASS_E_NOAGGREGATION: RawHResult = 0x8004_0110;

    #[cfg_attr(not(target_arch = "x86"), link(name = "kernel32", kind = "raw-dylib"))]
    #[cfg_attr(target_arch = "x86", link(name = "kernel32", kind = "raw-dylib", import_name_type = "undecorated"))]
    unsafe extern "system" {
        fn CreateEventW(attributes: *const c_void, manual_reset: i32, initial_state: i32, name: *const u16) -> HANDLE;
        fn SetEvent(event: HANDLE) -> i32;
    }

    /// An activation as the activator received it: the arguments and the user input.
    type Activation = (String, BTreeMap<String, String>);

    /// The activations the activator received and the UI thread has not raised yet, and the
    /// event `register` waits on for the activation that started the process. The activator may
    /// be called on any thread.
    struct Activations {
        queue: VecDeque<Activation>,
        launch_event: Option<isize>,
    }

    static ACTIVATIONS: Mutex<Activations> = Mutex::new(Activations { queue: VecDeque::new(), launch_event: None });
    /// Whether `register` waited for the activation that started the process; it waits once.
    static LAUNCH_WAITED: AtomicBool = AtomicBool::new(false);

    fn activations() -> MutexGuard<'static, Activations> {
        ACTIVATIONS.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Raises the queued activations on the UI thread; while `register` waits for the one that
    /// started the process, it takes them.
    fn deliver_activations() {
        let received: Vec<Activation> = {
            let mut activations = activations();
            if activations.launch_event.is_some() {
                return;
            }
            activations.queue.drain(..).collect()
        };
        for (argument, user_input) in received {
            AppNotificationManager::raise_notification_invoked(&AppNotificationActivatedEventArgs::new(argument, user_input));
        }
    }

    fn post_delivery() {
        Dispatcher::ui_thread().post(deliver_activations, DispatcherPriority::DEFAULT);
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

    fn log(level: LogEventLevel, message: &str) {
        if let Some(logger) = Logger::try_get(level, LogArea::WIN32_PLATFORM) {
            logger.log(None, message);
        }
    }

    fn system_guid(guid: Guid) -> windows_sys::core::GUID {
        windows_sys::core::GUID { data1: guid.data1, data2: guid.data2, data3: guid.data3, data4: guid.data4 }
    }

    /// The identity of the application for its notifications.
    #[derive(Clone, Debug)]
    struct Identity {
        app_user_model_id: String,
        packaged: bool,
        /// Whether the id is the one `register_with` makes for the executable.
        derived: bool,
    }

    impl Identity {
        /// The identity of the process: the one of its package, or the id it set.
        fn of_process() -> Option<Identity> {
            if let Some(app_user_model_id) = package_app_user_model_id() {
                return Some(Identity { app_user_model_id, packaged: true, derived: false });
            }
            current_app_user_model_id().map(|app_user_model_id| Identity { app_user_model_id, packaged: false, derived: false })
        }

        /// The activator of the identity: the one the manifest of the package declares, or the
        /// `CustomActivator` of the registry.
        fn activator(&self) -> Option<Guid> {
            if self.packaged {
                let mut path = package_path()?;
                path.push("AppxManifest.xml");
                let manifest = std::fs::read_to_string(path).ok()?;
                toast_activator_in_manifest(&manifest, application_id_of(&self.app_user_model_id)?)
            } else {
                let key = format!("AppUserModelId\\{}", self.app_user_model_id);
                registry_string(HKEY_CLASSES_ROOT, &key, "CustomActivator").as_deref().and_then(Guid::parse)
            }
        }
    }

    /// The handler of `Activated` of every toast while no activator is registered: reads the
    /// arguments on the thread Windows calls it on and raises `NotificationInvoked` on the UI
    /// thread.
    struct ActivatedHandler;

    impl IToastActivatedHandlerImpl for ActivatedHandler {
        fn invoke(&self, _sender: Option<&IToastNotification>, args: Option<&IInspectable>) -> Result<(), HResult> {
            let Some(args) = args else { return Ok(()) };
            let args = ComPtr::from_ref(args).cast::<IToastActivatedEventArgs>()?;
            let argument = HStringInterop::from_handle(args.get_arguments()?, true).value().unwrap_or_default();
            let args = AppNotificationActivatedEventArgs::new(argument, BTreeMap::new());
            Dispatcher::ui_thread().post(
                move || AppNotificationManager::raise_notification_invoked(&args),
                DispatcherPriority::DEFAULT,
            );
            Ok(())
        }
    }

    impl IAgileObjectImpl for ActivatedHandler {}

    /// The class factory of the activator.
    struct ToastActivatorFactory;

    impl IClassFactoryImpl for ToastActivatorFactory {
        fn create_instance(&self, outer: *mut c_void, riid: *const Guid, object: *mut *mut c_void) -> Result<(), HResult> {
            if object.is_null() || riid.is_null() {
                return Err(HResult::POINTER);
            }
            // SAFETY: the out parameter of the call, cleared first as COM asks.
            unsafe { object.write(std::ptr::null_mut()) };
            if !outer.is_null() {
                return Err(HResult(CLASS_E_NOAGGREGATION));
            }
            let activator = make_com::<INotificationActivationCallback, _>(ToastActivator);
            // SAFETY: the identifier and the out parameter of the call.
            HResult::check(unsafe { activator.query_interface_raw(&*riid, object) })
        }

        fn lock_server(&self, _lock: i32) -> Result<(), HResult> {
            Ok(())
        }
    }

    /// The activator: queues the activation for the UI thread.
    struct ToastActivator;

    /// `NOTIFICATION_USER_INPUT_DATA`.
    #[repr(C)]
    struct NotificationUserInputData {
        key: *const u16,
        value: *const u16,
    }

    impl INotificationActivationCallbackImpl for ToastActivator {
        fn activate(&self, _app_user_model_id: *mut u16, invoked_args: *mut u16, data: *mut c_void, count: u32) -> Result<(), HResult> {
            // SAFETY: the string of the call, which lives through it.
            let argument = unsafe { from_wide(invoked_args) };
            let pairs = if data.is_null() {
                Vec::new()
            } else {
                // SAFETY: `count` entries of the system's array, which lives through the call.
                let entries = unsafe { std::slice::from_raw_parts(data.cast::<NotificationUserInputData>(), count as usize) };
                // SAFETY: the strings of the entries.
                entries.iter().map(|entry| unsafe { (from_wide(entry.key), from_wide(entry.value)) }).collect()
            };
            let mut activations = activations();
            activations.queue.push_back((argument, user_input_of(pairs)));
            if let Some(event) = activations.launch_event {
                // SAFETY: the event `register` waits on, open while it is stored.
                unsafe { SetEvent(event as HANDLE) };
            } else {
                drop(activations);
                post_delivery();
            }
            Ok(())
        }
    }

    /// Registers the class object of the activator `activator` with COM; returns its cookie.
    fn register_class_object(activator: Guid) -> Result<u32, HResult> {
        // The class object answers on the UI thread, whose apartment OLE initialises.
        let _ = crate::ole_context::OleContext::current();
        let factory = make_com::<IClassFactory, _>(ToastActivatorFactory);
        let clsid = system_guid(activator);
        let mut cookie = 0u32;
        // SAFETY: the class and the factory live through the call; COM keeps a reference to the
        // factory until the class object is revoked.
        let result = unsafe {
            CoRegisterClassObject(&clsid, factory.as_ptr().cast(), CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE as u32, &mut cookie)
        };
        HResult::check(result as RawHResult).map(|()| cookie)
    }

    /// Waits, dispatching the calls of COM, until the activator received the activation that
    /// started the process or the timeout passed, and takes it.
    fn wait_for_launch_activation() -> Option<Activation> {
        // SAFETY: an unnamed manual-reset event, closed below.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            return None;
        }
        let waiting = {
            let mut activations = activations();
            let waiting = activations.queue.is_empty();
            if waiting {
                activations.launch_event = Some(event as isize);
            }
            waiting
        };
        if waiting {
            let mut index = 0u32;
            // SAFETY: one handle that lives through the call.
            unsafe {
                CoWaitForMultipleHandles(COWAIT_DISPATCH_CALLS as u32, LAUNCH_ACTIVATION_TIMEOUT_MS, 1, &event, &mut index)
            };
        }
        let first = {
            let mut activations = activations();
            activations.launch_event = None;
            let first = activations.queue.pop_front();
            if !activations.queue.is_empty() {
                post_delivery();
            }
            first
        };
        // SAFETY: the event of this function, which no one sets any more, closed once.
        unsafe { CloseHandle(event) };
        first
    }

    /// The notification service of Windows: the toast notifications of the application. Registered
    /// by `use_platform_app_notifications()` of the desktop platform.
    pub struct Win32AppNotificationManager {
        identity: RefCell<Option<Identity>>,
        /// The toast notifier of the identity, once asked for.
        notifier: RefCell<Option<Option<ComPtr<IToastNotifier>>>>,
        /// The handler of `Activated` of the toasts, while registered without an activator.
        activated: RefCell<Option<ComPtr<IToastActivatedHandler>>>,
        /// The cookie of the class object of the activator, while registered.
        class_object: Cell<Option<u32>>,
        launch_activation: RefCell<Option<AppNotificationActivatedEventArgs>>,
        entries: RefCell<Vec<Entry>>,
    }

    impl Win32AppNotificationManager {
        /// The service of the identity of the process: the application user model id of its
        /// package, or the one it set.
        pub fn new() -> Self {
            Self::with_identity(Identity::of_process())
        }

        /// The service of the application with `app_user_model_id`.
        pub fn with_app_user_model_id(app_user_model_id: Option<String>) -> Self {
            let package = package_app_user_model_id();
            Self::with_identity(app_user_model_id.map(|app_user_model_id| Identity {
                packaged: package.as_ref() == Some(&app_user_model_id),
                app_user_model_id,
                derived: false,
            }))
        }

        fn with_identity(identity: Option<Identity>) -> Self {
            Self {
                identity: RefCell::new(identity),
                notifier: RefCell::new(None),
                activated: RefCell::new(None),
                class_object: Cell::new(None),
                launch_activation: RefCell::new(None),
                entries: RefCell::new(Vec::new()),
            }
        }

        /// Registers the toast notifications of the process as the notification service of the
        /// application.
        pub fn register() {
            ferroui_windowing_contracts::platform::notifications::register_app_notification_manager_impl(std::rc::Rc::new(Self::new()));
        }

        fn identity(&self) -> Option<Identity> {
            self.identity.borrow().clone()
        }

        fn set_identity(&self, identity: Option<Identity>) {
            *self.identity.borrow_mut() = identity;
            self.notifier.borrow_mut().take();
        }

        fn notifier(&self) -> Option<ComPtr<IToastNotifier>> {
            if let Some(notifier) = self.notifier.borrow().as_ref() {
                return notifier.clone();
            }
            let notifier = self.create_notifier();
            *self.notifier.borrow_mut() = Some(notifier.clone());
            notifier
        }

        fn create_notifier(&self) -> Option<ComPtr<IToastNotifier>> {
            if Win32Platform::windows_version().major < 10 {
                return None;
            }
            let identity = self.identity()?;
            let statics =
                NativeWinRTMethods::create_activation_factory::<IToastNotificationManagerStatics>(TOAST_NOTIFICATION_MANAGER)
                    .ok()?;
            let id = HStringInterop::new(Some(&identity.app_user_model_id)).ok()?;
            statics.create_toast_notifier_with_id(id.handle()).ok().flatten()
        }

        fn toast(notification: &AppNotification, tag: &str) -> Result<ComPtr<IToastNotification>, HResult> {
            let document = NativeWinRTMethods::create_instance::<IXmlDocumentIO>("Windows.Data.Xml.Dom.XmlDocument")?;
            let xml = HStringInterop::new(Some(&notification.payload()))?;
            document.load_xml(xml.handle())?;
            let document = document.cast::<IXmlDocument>()?;
            let factory = NativeWinRTMethods::create_activation_factory::<IToastNotificationFactory>(
                "Windows.UI.Notifications.ToastNotification",
            )?;
            let toast = factory.create_toast_notification(Some(&document))?.ok_or(HResult::POINTER)?;
            let toast2 = toast.cast::<IToastNotification2>()?;
            toast2.set_tag(HStringInterop::new(Some(tag))?.handle())?;
            if !notification.group().is_empty() {
                toast2.set_group(HStringInterop::new(Some(notification.group()))?.handle())?;
            }
            if notification.suppress_display() {
                toast2.set_suppress_popup(1)?;
            }
            // Windows 10 version 1709 and later; an older system shows the default priority.
            if notification.priority() == AppNotificationPriority::High {
                if let Ok(toast4) = toast.cast::<IToastNotification4>() {
                    toast4.set_priority(1)?;
                }
            }
            // Windows 10 version 1903 and later.
            if notification.expires_on_reboot() {
                if let Ok(toast6) = toast.cast::<IToastNotification6>() {
                    toast6.set_expires_on_reboot(1)?;
                }
            }
            if let Some(expiration) = notification.expiration() {
                let statics =
                    NativeWinRTMethods::create_activation_factory::<IPropertyValueStatics>("Windows.Foundation.PropertyValue")?;
                let value = statics.create_date_time(win_rt_date_time(expiration))?.ok_or(HResult::POINTER)?;
                let reference = value.cast::<IReferenceDateTime>()?;
                toast.set_expiration_time(Some(&reference))?;
            }
            Ok(toast)
        }

        fn remove(&self, removal: Removal<'_>) {
            let Some(identity) = self.identity() else { return };
            let calls = history_removals(removal, &self.entries.borrow());
            retain_after_removal(removal, &mut self.entries.borrow_mut());
            let (Some(history), Ok(id)) = (history(), HStringInterop::new(Some(&identity.app_user_model_id))) else {
                return;
            };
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
                    log(LogEventLevel::Debug, &format!("a notification could not be removed: {error:?}"));
                }
            }
        }

        fn revoke_class_object(&self) {
            if let Some(cookie) = self.class_object.take() {
                // SAFETY: a cookie of `CoRegisterClassObject`, revoked once.
                unsafe { CoRevokeClassObject(cookie) };
            }
        }
    }

    impl Default for Win32AppNotificationManager {
        fn default() -> Self {
            Self::new()
        }
    }

    impl Drop for Win32AppNotificationManager {
        fn drop(&mut self) {
            self.revoke_class_object();
        }
    }

    impl IAppNotificationManagerImpl for Win32AppNotificationManager {
        fn is_supported(&self) -> bool {
            self.notifier().is_some()
        }

        fn register(&self) {
            let Some(identity) = self.identity() else { return };
            if self.class_object.get().is_none() {
                if let Some(activator) = identity.activator() {
                    match register_class_object(activator) {
                        Ok(cookie) => self.class_object.set(Some(cookie)),
                        Err(error) => log(
                            LogEventLevel::Warning,
                            &format!("the activator of the notifications could not be registered: {error:?}"),
                        ),
                    }
                }
            }
            if self.class_object.get().is_some() {
                // The activator reports the clicks, with the values of the inputs.
                self.activated.borrow_mut().take();
                let args = std::env::args_os().map(|arg| arg.to_string_lossy().into_owned());
                if launched_by_com(args) && !LAUNCH_WAITED.swap(true, Ordering::AcqRel) {
                    if let Some((argument, user_input)) = wait_for_launch_activation() {
                        *self.launch_activation.borrow_mut() = Some(AppNotificationActivatedEventArgs::new(argument, user_input));
                    }
                }
            } else {
                let mut activated = self.activated.borrow_mut();
                if activated.is_none() {
                    *activated = Some(make_com_with(ActivatedHandler, [InterfaceEntry::of::<IAgileObject>()]));
                }
            }
        }

        fn register_with(&self, display_name: &str, icon_uri: Option<&str>) -> Result<(), AppNotificationError> {
            if Win32Platform::windows_version().major < 10 {
                return Err(AppNotificationError::NotSupported);
            }
            let identity = match package_app_user_model_id() {
                // A packaged application keeps the identity of its package; nothing is written.
                Some(app_user_model_id) => Identity { app_user_model_id, packaged: true, derived: false },
                None => register_unpackaged(display_name, icon_uri)?,
            };
            self.set_identity(Some(identity));
            if !self.is_supported() {
                return Err(AppNotificationError::NotSupported);
            }
            // The activator of the registration replaces one registered before.
            self.revoke_class_object();
            self.register();
            Ok(())
        }

        fn unregister(&self) {
            self.revoke_class_object();
            self.activated.borrow_mut().take();
        }

        fn unregister_all(&self) {
            self.unregister();
            let identity = self.identity();
            if identity.is_some() {
                self.remove(Removal::All);
            }
            // The registrations `register_with` wrote: the one of the identity, and the one it
            // makes for the executable.
            let mut ids: Vec<String> =
                identity.iter().filter(|identity| !identity.packaged).map(|identity| identity.app_user_model_id.clone()).collect();
            if let Ok(executable) = std::env::current_exe() {
                let derived = app_user_model_id_for(&executable.to_string_lossy());
                if !ids.contains(&derived) {
                    ids.push(derived);
                }
            }
            for id in ids {
                if remove_registration(&id) && identity.as_ref().is_none_or(|identity| identity.app_user_model_id != id) {
                    clear_history(&id);
                }
            }
            if identity.is_some_and(|identity| identity.derived) {
                self.set_identity(None);
            }
        }

        fn show(&self, notification: &AppNotification) -> Result<(), AppNotificationError> {
            let notifier = self.notifier().ok_or(AppNotificationError::NotSupported)?;
            let failed = |error: HResult| AppNotificationError::Failed(format!("{error:?}"));
            let tag = toast_tag(notification.id(), notification.tag());
            let toast = Self::toast(notification, &tag).map_err(failed)?;
            if let Some(handler) = self.activated.borrow().as_ref() {
                toast.add_activated(Some(handler)).map_err(failed)?;
            }
            notifier.show(Some(&toast)).map_err(failed)?;
            record_shown(&mut self.entries.borrow_mut(), Entry { id: notification.id(), tag, group: notification.group().to_string() });
            Ok(())
        }

        fn remove_by_id(&self, id: u32) {
            self.remove(Removal::Id(id));
        }

        fn remove_by_tag(&self, tag: &str, group: Option<&str>) {
            self.remove(match group {
                Some(group) => Removal::TagAndGroup(tag, group),
                None => Removal::Tag(tag),
            });
        }

        fn remove_by_group(&self, group: &str) {
            self.remove(Removal::Group(group));
        }

        fn remove_all(&self) {
            self.remove(Removal::All);
        }

        fn setting(&self) -> AppNotificationSetting {
            match self.notifier().map(|notifier| notifier.get_setting()) {
                Some(Ok(value)) => notification_setting_from(value),
                _ => AppNotificationSetting::Unsupported,
            }
        }

        fn take_launch_activation(&self) -> Option<AppNotificationActivatedEventArgs> {
            self.launch_activation.borrow_mut().take()
        }
    }

    fn history() -> Option<ComPtr<IToastNotificationHistory>> {
        let statics =
            NativeWinRTMethods::create_activation_factory::<IToastNotificationManagerStatics2>(TOAST_NOTIFICATION_MANAGER).ok()?;
        statics.get_history().ok().flatten()
    }

    /// Removes the notifications of `app_user_model_id`.
    fn clear_history(app_user_model_id: &str) {
        if let (Some(history), Ok(id)) = (history(), HStringInterop::new(Some(app_user_model_id))) {
            let _ = history.clear_with_id(id.handle());
        }
    }

    /// Gives an unpackaged application its identity and writes its registration.
    fn register_unpackaged(display_name: &str, icon_uri: Option<&str>) -> Result<Identity, AppNotificationError> {
        let executable = std::env::current_exe()
            .map_err(|error| AppNotificationError::Failed(format!("the path of the executable is not known: {error}")))?;
        let executable = executable.to_string_lossy().into_owned();
        let derived_id = app_user_model_id_for(&executable);
        let app_user_model_id = match current_app_user_model_id() {
            Some(id) => id,
            None => {
                let id = wide(&derived_id);
                // SAFETY: a NUL-terminated string that lives through the call.
                HResult::check(unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) } as RawHResult).map_err(|error| {
                    AppNotificationError::Failed(format!("the application user model id could not be set: {error:?}"))
                })?;
                derived_id.clone()
            }
        };
        let icon = match icon_uri {
            Some(uri) => Some(
                icon_file_path(uri)
                    .ok_or_else(|| AppNotificationError::Failed(format!("the icon {uri} is not a file")))?,
            ),
            None => write_executable_icon(&executable, &app_user_model_id),
        };
        let registration = Registration {
            display_name: display_name_or_executable(display_name, &executable),
            icon,
            executable,
            app_user_model_id: app_user_model_id.clone(),
        };
        for (key, name, value) in registration.values() {
            set_string(&key, name, &value)?;
        }
        Ok(Identity { derived: app_user_model_id == derived_id, app_user_model_id, packaged: false })
    }

    /// Removes the registration `register_with` wrote for `app_user_model_id`, when the id has it;
    /// returns whether it had.
    fn remove_registration(app_user_model_id: &str) -> bool {
        let id_key = app_user_model_id_key(app_user_model_id);
        let custom_activator = registry_string(HKEY_CURRENT_USER, &id_key, "CustomActivator");
        if !is_own_registration(app_user_model_id, custom_activator.as_deref()) {
            return false;
        }
        let id_key_wide = wide(&id_key);
        for name in REGISTRATION_VALUES {
            let name = wide(name);
            // SAFETY: NUL-terminated names that live through the call.
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, id_key_wide.as_ptr(), name.as_ptr()) };
        }
        if is_empty_key(&id_key) {
            // SAFETY: a NUL-terminated key name that lives through the call.
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, id_key_wide.as_ptr()) };
        }
        let activator = wide(&activator_key(activator_clsid_for(app_user_model_id)));
        // SAFETY: a NUL-terminated key name that lives through the call.
        unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, activator.as_ptr()) };
        if let Some(path) = icon_path(app_user_model_id) {
            if std::fs::remove_file(&path).is_ok() {
                // The folders, when no other icon is left in them.
                let notifications = path.parent();
                if let Some(folder) = notifications.filter(|folder| std::fs::remove_dir(folder).is_ok()) {
                    let _ = folder.parent().map(std::fs::remove_dir);
                }
            }
        }
        true
    }

    /// Where the icon of the notifications of `app_user_model_id` is written: under the local
    /// application data of the user, a file per id.
    fn icon_path(app_user_model_id: &str) -> Option<PathBuf> {
        let base = std::env::var_os("LOCALAPPDATA")?;
        Some(PathBuf::from(base).join("FerroUI").join("Notifications").join(icon_file_name(app_user_model_id)))
    }

    /// Writes the icon of the executable for the registration; the path of the file, or `None`
    /// when the executable has no icon or the file cannot be written.
    fn write_executable_icon(executable: &str, app_user_model_id: &str) -> Option<String> {
        let path = icon_path(app_user_model_id)?;
        match write_icon(executable, &path) {
            Ok(true) => Some(path.to_string_lossy().into_owned()),
            Ok(false) => None,
            Err(error) => {
                log(LogEventLevel::Warning, &format!("the icon of the notifications could not be written: {error}"));
                None
            }
        }
    }

    /// Writes the first icon of `executable`, at 256 pixels where it has that size, as a PNG file
    /// at `path`; `Ok(false)` when the executable has no icon.
    fn write_icon(executable: &str, path: &Path) -> std::io::Result<bool> {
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

    /// Writes the string `value` as the value `name` (empty: the default value) of `key` under
    /// `HKEY_CURRENT_USER`, creating the key.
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
            Err(AppNotificationError::Failed(format!("the registry key {key} could not be written (error {error})")))
        }
    }

    /// The string value `name` of `key` under `root`; `None` when it is not there.
    fn registry_string(root: HKEY, key: &str, name: &str) -> Option<String> {
        let (key, name) = (wide(key), wide(name));
        let mut size = 0u32;
        // SAFETY: NUL-terminated strings; asks for the size only.
        let error = unsafe {
            RegGetValueW(root, key.as_ptr(), name.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut size)
        };
        if error != 0 || size == 0 {
            return None;
        }
        let mut buffer = vec![0u16; (size as usize).div_ceil(2)];
        // SAFETY: a buffer of the size the system asked for.
        let error = unsafe {
            RegGetValueW(
                root,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                buffer.as_mut_ptr().cast(),
                &mut size,
            )
        };
        if error != 0 {
            return None;
        }
        // SAFETY: the system writes a NUL-terminated string within the buffer.
        Some(unsafe { from_wide(buffer.as_ptr()) })
    }

    /// Whether `key` under `HKEY_CURRENT_USER` has no values and no keys.
    fn is_empty_key(key: &str) -> bool {
        let key = wide(key);
        let mut handle: HKEY = std::ptr::null_mut();
        // SAFETY: a NUL-terminated key name; the handle is closed below.
        if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, key.as_ptr(), 0, KEY_READ, &mut handle) } != 0 {
            return false;
        }
        let (mut keys, mut values) = (0u32, 0u32);
        // SAFETY: an open key; the counts are written, the other parameters are not asked for.
        let error = unsafe {
            RegQueryInfoKeyW(
                handle,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
                &mut keys,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut values,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        // SAFETY: opened above.
        unsafe { RegCloseKey(handle) };
        error == 0 && keys == 0 && values == 0
    }

    /// A string of the package of the process from `function` of `kernel32.dll`
    /// (`GetCurrentApplicationUserModelId` or `GetCurrentPackagePath`, Windows 8 and later, looked
    /// up so that the process starts on a system without them); `None` without a package.
    fn package_string(function: &CStr) -> Option<String> {
        /// `ERROR_INSUFFICIENT_BUFFER`: the process has a package, whose string does not fit in 0
        /// characters.
        const ERROR_INSUFFICIENT_BUFFER: i32 = 122;
        type PackageString = unsafe extern "system" fn(length: *mut u32, text: *mut u16) -> i32;
        let function = get_proc_address(get_module_handle(Some("kernel32.dll")), function)?;
        // SAFETY: the two exports of `kernel32.dll` have this signature.
        let function: PackageString = unsafe { std::mem::transmute(function) };
        let mut length = 0u32;
        // SAFETY: a length of 0 and no buffer: the function writes the length it needs.
        if unsafe { function(&mut length, std::ptr::null_mut()) } != ERROR_INSUFFICIENT_BUFFER || length == 0 {
            return None;
        }
        let mut buffer = vec![0u16; length as usize];
        // SAFETY: a buffer of the length the function asked for.
        if unsafe { function(&mut length, buffer.as_mut_ptr()) } != 0 {
            return None;
        }
        // SAFETY: the buffer holds a NUL-terminated string.
        Some(unsafe { from_wide(buffer.as_ptr()) }).filter(|text| !text.is_empty())
    }

    /// The application user model id of the package of the process; `None` without one.
    fn package_app_user_model_id() -> Option<String> {
        package_string(c"GetCurrentApplicationUserModelId")
    }

    /// The folder of the package of the process.
    fn package_path() -> Option<PathBuf> {
        package_string(c"GetCurrentPackagePath").map(PathBuf::from)
    }

    /// The application user model id the process set; `None` when it set none.
    fn current_app_user_model_id() -> Option<String> {
        let mut id: *mut u16 = std::ptr::null_mut();
        // SAFETY: the function writes a string it allocated with the task allocator, which is freed
        // after it was copied.
        unsafe {
            if GetCurrentProcessExplicitAppUserModelID(&mut id) < 0 || id.is_null() {
                return None;
            }
            let text = from_wide(id);
            CoTaskMemFree(id.cast());
            (!text.is_empty()).then_some(text)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_platform_core::utilities::DateTimeKind;

    fn entry(id: u32, tag: &str, group: &str) -> Entry {
        Entry { id, tag: tag.to_string(), group: group.to_string() }
    }

    #[test]
    fn a_notification_without_a_tag_is_kept_by_its_id() {
        assert_eq!(toast_tag(7, ""), "ferroui.7");
        assert_eq!(toast_tag(7, "download"), "download");
        let mut shown = vec![entry(1, "a", ""), entry(2, "b", "g")];
        // The tag and group of one that is shown, and the id of another: both are replaced.
        record_shown(&mut shown, entry(1, "b", "g"));
        assert_eq!(shown, [entry(1, "b", "g")]);
    }

    #[test]
    fn removals_name_the_tags_and_groups_that_were_shown() {
        let shown = vec![entry(1, "ferroui.1", ""), entry(2, "news", "sports"), entry(3, "news", "weather")];
        let grouped = |tag: &str, group: &str| HistoryRemoval::GroupedTag { tag: tag.to_string(), group: group.to_string() };
        assert_eq!(history_removals(Removal::Id(1), &shown), [grouped("ferroui.1", "")]);
        assert_eq!(history_removals(Removal::Id(9), &shown), []);
        assert_eq!(
            history_removals(Removal::Tag("news"), &shown),
            [grouped("news", ""), grouped("news", "sports"), grouped("news", "weather")]
        );
        // A tag and group not shown in this run is removed from the history all the same.
        assert_eq!(history_removals(Removal::TagAndGroup("old", "files"), &shown), [grouped("old", "files")]);
        assert_eq!(history_removals(Removal::Group("sports"), &shown), [HistoryRemoval::Group("sports".to_string())]);
        assert_eq!(history_removals(Removal::All, &shown), [HistoryRemoval::All]);

        let mut remaining = shown.clone();
        retain_after_removal(Removal::TagAndGroup("news", "sports"), &mut remaining);
        assert_eq!(remaining.len(), 2);
        retain_after_removal(Removal::Tag("news"), &mut remaining);
        assert_eq!(remaining, [entry(1, "ferroui.1", "")]);
        retain_after_removal(Removal::All, &mut remaining);
        assert!(remaining.is_empty());
    }

    #[test]
    fn the_identity_of_an_unpackaged_application_is_stable_and_valid() {
        let id = app_user_model_id_for(r"C:\Program Files\My App\my app.exe");
        assert!(id.starts_with("FerroUI.myapp."), "{id}");
        assert!(id.len() <= 128);
        assert!(!id.contains(' '));
        // The same path, in any case, has the same hash; another path another one.
        let hash = |id: &str| id.rsplit('.').next().unwrap().to_string();
        assert_eq!(hash(&id), hash(&app_user_model_id_for(r"c:\program files\my app\MY APP.exe")));
        assert_eq!(file_stem_of(r"C:\a.b\c.d.exe"), "c.d");
        assert_eq!(file_stem_of("/usr/bin/app"), "app");
        assert_ne!(id, app_user_model_id_for(r"D:\my app.exe"));
        let long = format!(r"C:\{}.exe", "x".repeat(300));
        assert_eq!(app_user_model_id_for(&long).len(), 128);
        assert!(app_user_model_id_for(r"C:\???.exe").starts_with("FerroUI.Application."));
    }

    #[test]
    fn the_activator_is_a_version_4_class_id_of_the_id() {
        let id = app_user_model_id_for(r"C:\Program Files\My App\my app.exe");
        let activator = activator_clsid_for(&id);
        assert_eq!(activator, activator_clsid_for(&id));
        assert_ne!(activator, activator_clsid_for("FerroUI.Other.0"));
        let text = registry_guid(activator);
        assert_eq!(text.len(), 38);
        // Version 4, variant 10.
        assert_eq!(&text[15..16], "4");
        assert!(matches!(&text[20..21], "8" | "9" | "A" | "B"), "{text}");
        assert_eq!(
            registry_guid(Guid::from_u128(0x53E31837_6600_4A81_9395_75CFFE746F94)),
            "{53E31837-6600-4A81-9395-75CFFE746F94}"
        );
        assert_eq!(
            activator_key(Guid::from_u128(0x53E31837_6600_4A81_9395_75CFFE746F94)),
            r"Software\Classes\CLSID\{53E31837-6600-4A81-9395-75CFFE746F94}"
        );
    }

    #[test]
    fn the_registration_writes_the_name_the_icon_and_the_activator() {
        let executable = r"C:\Program Files\Contoso\mail.exe".to_string();
        let id = app_user_model_id_for(&executable);
        let activator = registry_guid(activator_clsid_for(&id));
        let registration = Registration {
            app_user_model_id: id.clone(),
            display_name: display_name_or_executable("  Contoso Mail ", &executable),
            icon: Some(r"C:\Program Files\Contoso\mail.png".to_string()),
            executable: executable.clone(),
        };
        let id_key = format!(r"Software\Classes\AppUserModelId\{id}");
        assert_eq!(
            registration.values(),
            [
                (id_key.clone(), "DisplayName", "Contoso Mail".to_string()),
                (id_key.clone(), "IconUri", r"C:\Program Files\Contoso\mail.png".to_string()),
                (id_key.clone(), "CustomActivator", activator.clone()),
                (format!(r"Software\Classes\CLSID\{activator}\LocalServer32"), "", format!("\"{executable}\"")),
            ]
        );
        // The names of the values `unregister_all` removes are the ones written.
        for (_, name, _) in registration.values().iter().filter(|(key, _, _)| *key == id_key) {
            assert!(REGISTRATION_VALUES.contains(name), "{name}");
        }
        // Without an icon there is no `IconUri`; without a name, the executable's.
        let plain = Registration { icon: None, display_name: display_name_or_executable("", &executable), ..registration };
        assert_eq!(plain.values().len(), 3);
        assert_eq!(plain.values()[0].2, "mail");
    }

    #[test]
    fn only_the_registration_of_register_with_is_removed() {
        let id = "FerroUI.mail.0123456789abcdef";
        let own = registry_guid(activator_clsid_for(id));
        assert!(is_own_registration(id, Some(&own)));
        assert!(is_own_registration(id, Some(&own.to_ascii_lowercase())));
        // An activator the application registered itself, or none.
        assert!(!is_own_registration(id, Some("{53E31837-6600-4A81-9395-75CFFE746F94}")));
        assert!(!is_own_registration(id, Some("not a class id")));
        assert!(!is_own_registration(id, None));
    }

    #[test]
    fn the_icon_of_a_registration_is_a_file() {
        assert_eq!(icon_file_path("file:///C:/Contoso/My%20Mail/mail.png").as_deref(), Some(r"C:\Contoso\My Mail\mail.png"));
        assert_eq!(icon_file_path(r"C:\Contoso\mail.png").as_deref(), Some(r"C:\Contoso\mail.png"));
        assert_eq!(icon_file_path(r"\\server\share\mail.png").as_deref(), Some(r"\\server\share\mail.png"));
        assert_eq!(icon_file_path("https://example.com/mail.png"), None);
        assert_eq!(icon_file_path("ms-appx:///Assets/mail.png"), None);
        assert_eq!(icon_file_path("mail.png"), None);
        assert_eq!(icon_file_name("FerroUI.App.1A2B"), "FerroUI.App.1A2B.png");
        assert_eq!(icon_file_name(r"Contoso\Mail App"), "Contoso_Mail_App.png");
    }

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
    }

    #[test]
    fn times_are_ticks_since_1601() {
        assert_eq!(TICKS_TO_1601, DateTime::new(1601, 1, 1).ticks());
        assert_eq!(win_rt_date_time(DateTime::UNIX_EPOCH), 116_444_736_000_000_000);
        let time = DateTime::new_with_time(1970, 1, 1, 0, 0, 1).specify_kind(DateTimeKind::Utc);
        assert_eq!(win_rt_date_time(time), 116_444_736_010_000_000);
    }

    #[test]
    fn the_settings_the_launch_and_the_input_of_the_system_are_read() {
        assert_eq!(notification_setting_from(0), AppNotificationSetting::Enabled);
        assert_eq!(notification_setting_from(1), AppNotificationSetting::DisabledForApplication);
        assert_eq!(notification_setting_from(2), AppNotificationSetting::DisabledForUser);
        assert_eq!(notification_setting_from(3), AppNotificationSetting::DisabledByGroupPolicy);
        assert_eq!(notification_setting_from(4), AppNotificationSetting::DisabledByManifest);
        assert!(launched_by_com(["app.exe", "-Embedding"]));
        assert!(launched_by_com(["app.exe", "/embedding"]));
        assert!(launched_by_com(["app.exe", "-ToastActivated"]));
        assert!(!launched_by_com(["-Embedding"]));
        assert!(!launched_by_com(["app.exe", "--embedding"]));
        let input = user_input_of([("reply".to_string(), "Hi".to_string()), (String::new(), "x".to_string())]);
        assert_eq!(input.len(), 1);
        assert_eq!(input["reply"], "Hi");
    }

    #[test]
    fn the_activator_of_a_package_is_read_from_its_manifest() {
        let manifest = r#"<?xml version="1.0" encoding="utf-8"?>
<Package xmlns="http://schemas.microsoft.com/appx/manifest/foundation/windows10">
  <Applications>
    <Application Id="Viewer" Executable="Viewer.exe">
      <Extensions>
        <desktop:Extension Category="windows.toastNotificationActivation">
          <desktop:ToastNotificationActivation ToastActivatorCLSID="11111111-2222-4333-8444-555555555555"/>
        </desktop:Extension>
      </Extensions>
    </Application>
    <Application AppId="x" Id='Mail' Executable="Mail.exe">
      <Extensions>
        <com:Extension Category="windows.comServer">
          <com:ComServer>
            <com:ExeServer Executable="Mail.exe" Arguments="-ToastActivated">
              <com:Class Id="53E31837-6600-4A81-9395-75CFFE746F94"/>
            </com:ExeServer>
          </com:ComServer>
        </com:Extension>
        <desktop:Extension Category="windows.toastNotificationActivation">
          <desktop:ToastNotificationActivation ToastActivatorCLSID="{53E31837-6600-4A81-9395-75CFFE746F94}"/>
        </desktop:Extension>
      </Extensions>
    </Application>
    <Application Id="Plain" Executable="Plain.exe"/>
  </Applications>
</Package>"#;
        assert_eq!(application_id_of("Contoso.Mail_8wekyb3d8bbwe!Mail"), Some("Mail"));
        assert_eq!(application_id_of("FerroUI.mail"), None);
        assert_eq!(
            toast_activator_in_manifest(manifest, "Mail"),
            Some(Guid::from_u128(0x53E31837_6600_4A81_9395_75CFFE746F94))
        );
        assert_eq!(
            toast_activator_in_manifest(manifest, "Viewer"),
            Some(Guid::from_u128(0x11111111_2222_4333_8444_555555555555))
        );
        assert_eq!(toast_activator_in_manifest(manifest, "Plain"), None);
        assert_eq!(toast_activator_in_manifest(manifest, "Other"), None);
    }

    /// The interfaces the service implements and calls have the identifiers of the system.
    #[test]
    fn the_interfaces_have_the_identifiers_of_the_system() {
        use crate::win32_com::{IClassFactory, INotificationActivationCallback};
        use crate::win_rt::{IPropertyValueStatics, IReferenceDateTime, IToastNotification4, IToastNotification6};
        use ferroui_microcom::Interface;

        assert_eq!(IClassFactory::IID, Guid::parse("00000001-0000-0000-C000-000000000046").unwrap());
        assert_eq!(INotificationActivationCallback::IID, Guid::parse("53E31837-6600-4A81-9395-75CFFE746F94").unwrap());
        assert_eq!(IToastNotification4::IID, Guid::parse("15154935-28EA-4727-88E9-C58680E2D118").unwrap());
        assert_eq!(IToastNotification6::IID, Guid::parse("43EBFE53-89AE-5C1E-A279-3AECFE9B6F54").unwrap());
        assert_eq!(IPropertyValueStatics::IID, Guid::parse("629BDBC8-D932-4FF4-96B9-8D96C5C1E858").unwrap());
        assert_eq!(IReferenceDateTime::IID, Guid::parse("5541D8A7-497C-5AA4-86FC-7713ADBF2A2C").unwrap());
    }

    /// The XML of a notification with every part loads into the XML document of the system.
    #[cfg(windows)]
    #[test]
    fn the_toast_xml_is_well_formed_for_the_system() {
        use crate::win_rt::{HStringInterop, IXmlDocumentIO, NativeWinRTMethods};
        use ferroui_windowing_contracts::platform::notifications::{AppNotificationBuilder, AppNotificationButton, AppNotificationImageCrop};
        // The first activation of the Windows Runtime on a thread without COM asks whether it is
        // the UI thread, which creates the dispatcher of the thread. Outside of a scope of its
        // own, the test thread would become the UI thread of the process, and the tests of the
        // crate that are the UI thread on their own thread would fail.
        let _scope = ferroui_platform_core::threading::Dispatcher::unit_test_scope();
        let image = "file:///C:/Windows/Web/Screen/img100.jpg";
        let notification = AppNotificationBuilder::new()
            .add_argument("a", "1;2=3%")
            .add_text("Title & <more>\u{1}")
            .set_hero_image_with_alternate_text(image, "A \"screen\"")
            .set_app_logo_override(image, AppNotificationImageCrop::Circle)
            .add_text_box("reply", "\"quoted\"", "It's")
            .add_button(AppNotificationButton::new("Open").set_invoke_uri("https://example.com/?a=1&b=2"))
            .set_time_stamp(DateTime::new_with_time(2023, 11, 14, 22, 13, 20).specify_kind(DateTimeKind::Utc))
            .build_notification();
        let document = NativeWinRTMethods::create_instance::<IXmlDocumentIO>("Windows.Data.Xml.Dom.XmlDocument").unwrap();
        let xml = HStringInterop::new(Some(&notification.payload())).unwrap();
        document.load_xml(xml.handle()).unwrap();
    }
}
