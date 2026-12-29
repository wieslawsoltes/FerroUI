//! The function table of the ABI and feature discovery (#2111, docs/c-abi.md, section 28).
//!
//! [`ferro_get_api`] hands a binding that opens the library at run time (Swift with `dlopen`,
//! Python `ctypes`, Dart, a plugin host) one table of function pointers ([`FerroApi`],
//! `api_table.rs`) in place of a lookup of every symbol: one symbol to resolve, and a call through
//! an entry is an indirect call as a call through a resolved symbol is. The table is append-only
//! and states its size, so a binding reads a newer library's table as far as it knows it, and an
//! older library's as far as it goes.
//!
//! **Feature discovery.** The head of the table (and [`ferro_api_features`]) says what the loaded
//! library has: its optional parts (`FERRO_FEATURE_*`), the groups of calls it has
//! (`FERRO_GROUP_*`), its platform (`FERRO_PLATFORM_*`), and the version and fingerprints of the
//! ABI. An entry the library does not have is null.
//!
//! **What it roots.** The table names only the calls the library selects: every call of the full
//! library, and in a library for one application (`scripts/capi/app_library.py`) the calls of its
//! manifest, listed at build time in `FERROUI_CAPI_TABLE` (`build.rs`); the other entries are null
//! and the linker keeps none of their code. The calls are behind the feature `api-table` and the
//! optional group `api` of a manifest.

#[cfg(feature = "api-table")]
use crate::error::{guard, Error};
#[cfg(feature = "api-table")]
use crate::{api_table, FerroApi, FerroStatus, FERRO_NULL_POINTER, FERRO_OK};

/// [`FerroApi::features`]: every class can be found by name (the tables of types).
pub const FERRO_FEATURE_TYPE_TABLES: u64 = 1;
/// [`FerroApi::features`]: the platform of the operating system with Skia and the Fluent theme
/// (`ferro_app_run`, the host-driven mode and its views).
pub const FERRO_FEATURE_DESKTOP: u64 = 2;
/// [`FerroApi::features`]: markup loaded at run time (`ferro_markup_load`).
pub const FERRO_FEATURE_MARKUP: u64 = 4;
/// [`FerroApi::features`]: the native library of an Android application.
pub const FERRO_FEATURE_ANDROID: u64 = 8;
/// [`FerroApi::features`]: tagged values and batches (`ferro_set_values`).
pub const FERRO_FEATURE_VALUES: u64 = 16;
/// [`FerroApi::features`]: the function table (`ferro_get_api`).
pub const FERRO_FEATURE_API_TABLE: u64 = 32;
/// [`FerroApi::features`]: handle lifetimes for garbage-collected languages (`ferro_release_any`).
pub const FERRO_FEATURE_LIFETIMES: u64 = 64;
/// [`FerroApi::features`]: assets served by the host (`ferro_asset_scheme`).
pub const FERRO_FEATURE_ASSETS: u64 = 128;
/// [`FerroApi::features`]: frames paced by the host and its clock (`ferro_app_frame`).
pub const FERRO_FEATURE_HOST_FRAMES: u64 = 256;
/// [`FerroApi::features`]: the host-driven mode on iOS.
pub const FERRO_FEATURE_IOS: u64 = 512;
/// [`FerroApi::features`]: the host-driven mode in the browser.
pub const FERRO_FEATURE_BROWSER: u64 = 1024;
/// [`FerroApi::features`]: compiled markup (`ferro_compiled_load`).
pub const FERRO_FEATURE_COMPILED_MARKUP: u64 = 2048;

/// [`FerroApi::groups`]: frames (`ferro_frame_*`).
pub const FERRO_GROUP_FRAMES: u64 = 1;
/// [`FerroApi::groups`]: signals shared through memory (`ferro_signal_*`).
pub const FERRO_GROUP_SIGNALS: u64 = 2;
/// [`FerroApi::groups`]: controls written in another language (`ferro_class_*`, drawing, layout).
pub const FERRO_GROUP_CONTROLS: u64 = 4;
/// [`FerroApi::groups`]: tagged values and batches.
pub const FERRO_GROUP_VALUES: u64 = 8;
/// [`FerroApi::groups`]: the function table and feature discovery.
pub const FERRO_GROUP_API: u64 = 16;
/// [`FerroApi::groups`]: handle lifetimes for garbage-collected languages.
pub const FERRO_GROUP_LIFETIMES: u64 = 32;
/// [`FerroApi::groups`]: assets served by the host.
pub const FERRO_GROUP_ASSETS: u64 = 64;
/// [`FerroApi::groups`]: frames paced by the host and its clock.
pub const FERRO_GROUP_HOST: u64 = 128;
/// [`FerroApi::groups`]: compiled markup.
pub const FERRO_GROUP_COMPILED: u64 = 256;

/// [`FerroApi::platform`]: none of the others (a build without a platform of its own).
pub const FERRO_PLATFORM_OTHER: i32 = 0;
/// [`FerroApi::platform`]: macOS.
pub const FERRO_PLATFORM_MACOS: i32 = 1;
/// [`FerroApi::platform`]: Windows.
pub const FERRO_PLATFORM_WINDOWS: i32 = 2;
/// [`FerroApi::platform`]: Linux.
pub const FERRO_PLATFORM_LINUX: i32 = 3;
/// [`FerroApi::platform`]: Android.
pub const FERRO_PLATFORM_ANDROID: i32 = 4;
/// [`FerroApi::platform`]: iOS.
pub const FERRO_PLATFORM_IOS: i32 = 5;
/// [`FerroApi::platform`]: the browser (WebAssembly).
pub const FERRO_PLATFORM_BROWSER: i32 = 6;

/// The optional parts this library was built with.
#[cfg(feature = "api-table")]
const fn features() -> u64 {
    let mut features = FERRO_FEATURE_API_TABLE;
    if cfg!(feature = "type-tables") {
        features |= FERRO_FEATURE_TYPE_TABLES;
    }
    if cfg!(any(feature = "desktop", feature = "desktop-quartz")) {
        features |= FERRO_FEATURE_DESKTOP;
    }
    if cfg!(feature = "markup") {
        features |= FERRO_FEATURE_MARKUP;
    }
    if cfg!(feature = "android") {
        features |= FERRO_FEATURE_ANDROID;
    }
    if cfg!(feature = "values") {
        features |= FERRO_FEATURE_VALUES;
    }
    if cfg!(feature = "lifetimes") {
        features |= FERRO_FEATURE_LIFETIMES;
    }
    if cfg!(feature = "assets") {
        features |= FERRO_FEATURE_ASSETS;
    }
    if cfg!(feature = "host-frames") {
        features |= FERRO_FEATURE_HOST_FRAMES;
    }
    if cfg!(feature = "ios") {
        features |= FERRO_FEATURE_IOS;
    }
    if cfg!(feature = "browser") {
        features |= FERRO_FEATURE_BROWSER;
    }
    if cfg!(feature = "compiled-markup") {
        features |= FERRO_FEATURE_COMPILED_MARKUP;
    }
    features
}

/// The platform this library was built for.
#[cfg(feature = "api-table")]
const fn platform() -> i32 {
    if cfg!(target_os = "macos") {
        FERRO_PLATFORM_MACOS
    } else if cfg!(windows) {
        FERRO_PLATFORM_WINDOWS
    } else if cfg!(target_os = "android") {
        FERRO_PLATFORM_ANDROID
    } else if cfg!(target_os = "linux") {
        FERRO_PLATFORM_LINUX
    } else if cfg!(target_os = "ios") {
        FERRO_PLATFORM_IOS
    } else if cfg!(target_family = "wasm") {
        FERRO_PLATFORM_BROWSER
    } else {
        FERRO_PLATFORM_OTHER
    }
}

/// The groups of calls this library has: the ones a library for one application was built with,
/// else every group the features compile.
#[cfg(feature = "api-table")]
const fn groups() -> u64 {
    const fn bit(name: &str) -> u64 {
        match name.as_bytes() {
            b"frames" => FERRO_GROUP_FRAMES,
            b"signals" => FERRO_GROUP_SIGNALS,
            b"controls" => FERRO_GROUP_CONTROLS,
            b"values" => FERRO_GROUP_VALUES,
            b"api" => FERRO_GROUP_API,
            b"lifetimes" => FERRO_GROUP_LIFETIMES,
            b"assets" => FERRO_GROUP_ASSETS,
            b"host" => FERRO_GROUP_HOST,
            b"compiled" => FERRO_GROUP_COMPILED,
            _ => 0,
        }
    }
    match crate::api_table_selection::GROUPS {
        Some(names) => {
            let mut groups = 0;
            let mut index = 0;
            while index < names.len() {
                groups |= bit(names[index]);
                index += 1;
            }
            groups
        }
        None => {
            let mut groups = FERRO_GROUP_FRAMES | FERRO_GROUP_SIGNALS | FERRO_GROUP_CONTROLS | FERRO_GROUP_API;
            if cfg!(feature = "values") {
                groups |= FERRO_GROUP_VALUES;
            }
            if cfg!(feature = "lifetimes") {
                groups |= FERRO_GROUP_LIFETIMES;
            }
            if cfg!(feature = "assets") {
                groups |= FERRO_GROUP_ASSETS;
            }
            if cfg!(feature = "host-frames") {
                groups |= FERRO_GROUP_HOST;
            }
            if cfg!(feature = "compiled-markup") {
                groups |= FERRO_GROUP_COMPILED;
            }
            groups
        }
    }
}

/// The table of this library, filled on first use.
#[cfg(feature = "api-table")]
static TABLE: std::sync::OnceLock<FerroApi> = std::sync::OnceLock::new();

#[cfg(feature = "api-table")]
fn table() -> &'static FerroApi {
    TABLE.get_or_init(|| {
        let mut table = FerroApi {
            size: std::mem::size_of::<FerroApi>() as u32,
            version: crate::FERRO_ABI_VERSION,
            fingerprint: crate::ferro_api_fingerprint(),
            selection: crate::ferro_selection_fingerprint(),
            features: features(),
            groups: groups(),
            platform: platform(),
            count: api_table::ENTRIES,
            ..FerroApi::default()
        };
        api_table::fill(&mut table);
        table
    })
}

/// Writes the address of the function table of the library to `*table` ([`FerroApi`]): one
/// pointer per call of the ABI, null for a call the library does not have, and at its head what
/// the library has (its features, groups of calls, platform, version and fingerprints). The table
/// belongs to the library and stays valid until the library is unloaded.
///
/// `abi_version` is the [`FERRO_ABI_VERSION`](crate::FERRO_ABI_VERSION) the binding was written
/// for: a version the library does not implement is [`FERRO_NOT_SUPPORTED`](crate::FERRO_NOT_SUPPORTED)
/// and nothing is written. The table only grows: a binding reads the entries below `size` bytes.
/// Any thread.
#[cfg(feature = "api-table")]
#[no_mangle]
pub unsafe extern "C" fn ferro_get_api(abi_version: i32, table: *mut *const FerroApi) -> FerroStatus {
    guard(crate::FERRO_PANIC, || {
        if table.is_null() {
            return Error::new(FERRO_NULL_POINTER, "the pointer for the table is NULL").record();
        }
        if abi_version != crate::FERRO_ABI_VERSION {
            return Error::new(
                crate::FERRO_NOT_SUPPORTED,
                format!("the library implements version {} of the ABI, not {abi_version}", crate::FERRO_ABI_VERSION),
            )
            .record();
        }
        // SAFETY: checked for NULL; the caller passes a pointer to a pointer.
        unsafe { table.write(self::table()) };
        FERRO_OK
    })
}

/// The optional parts the library was built with (`FERRO_FEATURE_*`), as the head of the table of
/// [`ferro_get_api`] states them, for a binding that does not read the table. Never fails. Any
/// thread.
#[cfg(feature = "api-table")]
#[no_mangle]
pub extern "C" fn ferro_api_features() -> u64 {
    features()
}
