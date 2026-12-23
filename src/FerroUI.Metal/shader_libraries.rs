//! Ahead-of-time Metal shader library registry shared by all Metal-backed FerroUI renderers
//! (Skia Graphite/Ganesh, ProGPU C++, ProGPU Rust, Vello, and Metal 3D).
//!
//! Supports:
//! - `FML1`: legacy table entries `(key: u64, text_len: u32, lib_len: u32)` compiled for
//!   Metal 2.3 (`0x20003`) with default options (`flags = 0`).
//! - `FML2`: extended table entries `(key: u64, text_len: u32, language_version: u32, flags: u32,
//!   lib_len: u32)` supporting arbitrary Metal language versions (2.3, 2.4, 3.0, 3.1, 3.2, ...)
//!   and compiler flags (`FLAG_PRESERVE_INVARIANCE = 1`, required by `wgpu`/Naga MSL shaders).
//! - `FMZ1`: LZFSE-compressed wrapper around either `FML1` or `FML2`.
//!
//! Environment variables:
//! - `FERROUI_METAL_LIBRARY_RECORD=<folder>`: records every MSL text passed to Metal as
//!   `<key>.metal` alongside `<key>.meta` (`version=<u32>\nflags=<u32>\n`) for
//!   `scripts/perf/metal-libraries.py`.
//! - `FERROUI_METAL_LIBRARIES=<file>`: loads an additional `.fml`/`.fmz` table from disk, or
//!   `off` to disable table lookups for diagnostics/benchmarking.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError, RwLock};

/// Uncompressed legacy table magic (`FML1`, Metal 2.3, `flags = 0`).
pub const MAGIC_V1: &[u8; 4] = b"FML1";

/// Uncompressed extended table magic (`FML2`, per-entry `language_version` and `flags`).
pub const MAGIC_V2: &[u8; 4] = b"FML2";

/// LZFSE-compressed table magic (`FMZ1`, followed by uncompressed length `u32` LE and LZFSE bytes).
pub const PACKED: &[u8; 4] = b"FMZ1";

/// Maximum unpacked table size (64 MiB).
const LONGEST: usize = 64 << 20;

/// `MTLLanguageVersion2_3`, the implicit language version of `FML1` entries.
pub const LANGUAGE_VERSION_2_3: u32 = (2 << 16) + 3;

/// `MTLCompileOptions.preserveInvariance = true` (used by `wgpu` / Naga MSL compilation).
pub const FLAG_PRESERVE_INVARIANCE: u32 = 1;

/// Lookup key of a compiled Metal library: `(fnv1a_text_hash, language_version, flags)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LibraryKey {
    pub hash: u64,
    pub language_version: u32,
    pub flags: u32,
}

/// One parsed entry from an `FML1` or `FML2` table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LibraryEntry {
    pub key: LibraryKey,
    pub text_length: u32,
    pub bytes: &'static [u8],
}

type StoredLibrary = (u32, &'static [u8]);

static GIVEN: Mutex<Vec<&'static [u8]>> = Mutex::new(Vec::new());
static UNREAD: AtomicBool = AtomicBool::new(false);
static OFF: AtomicBool = AtomicBool::new(false);
static FOUND: AtomicU64 = AtomicU64::new(0);
static COMPILED: AtomicU64 = AtomicU64::new(0);

fn libraries() -> &'static RwLock<HashMap<LibraryKey, StoredLibrary>> {
    static LIBRARIES: OnceLock<RwLock<HashMap<LibraryKey, StoredLibrary>>> = OnceLock::new();
    LIBRARIES.get_or_init(Default::default)
}

/// The set of shader text hashes served from the AOT table in this process (diagnostics/tests).
pub fn found_keys() -> &'static Mutex<HashSet<u64>> {
    static KEYS: OnceLock<Mutex<HashSet<u64>>> = OnceLock::new();
    KEYS.get_or_init(Default::default)
}

fn read_given() {
    if !UNREAD.load(Ordering::Acquire) {
        return;
    }
    // Hold the libraries write lock while draining `GIVEN` and clear `UNREAD` while still holding
    // `GIVEN` so concurrent `register_metal_libraries()` calls can never have `UNREAD = true`
    // clobbered after `GIVEN` unlocks.
    let mut map = libraries().write().unwrap_or_else(PoisonError::into_inner);
    let mut tables = Vec::new();
    {
        let mut given = GIVEN.lock().unwrap_or_else(PoisonError::into_inner);
        tables.append(&mut given);
        UNREAD.store(false, Ordering::Release);
    }
    for table in tables {
        for entry in unpacked(table).map(parse_entries).unwrap_or_default() {
            map.insert(entry.key, (entry.text_length, entry.bytes));
        }
    }
}

fn record_folder() -> Option<&'static PathBuf> {
    static FOLDER: OnceLock<Option<PathBuf>> = OnceLock::new();
    FOLDER
        .get_or_init(|| {
            let folder = PathBuf::from(std::env::var_os("FERROUI_METAL_LIBRARY_RECORD").filter(|v| !v.is_empty())?);
            std::fs::create_dir_all(&folder).ok()?;
            Some(folder)
        })
        .as_ref()
}

/// FNV-1a 64-bit hash over the UTF-8 bytes of a Metal shader source text.
pub fn key(text: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in text {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Parses an uncompressed `FML1` or `FML2` table into its entries, stopping cleanly if truncated.
pub fn parse_entries(table: &'static [u8]) -> Vec<LibraryEntry> {
    let mut found = Vec::new();
    if let Some(mut rest) = table.strip_prefix(MAGIC_V1) {
        while rest.len() >= 16 {
            let hash = u64::from_le_bytes(rest[..8].try_into().expect("eight bytes"));
            let text_length = u32::from_le_bytes(rest[8..12].try_into().expect("four bytes"));
            let length = u32::from_le_bytes(rest[12..16].try_into().expect("four bytes")) as usize;
            rest = &rest[16..];
            if rest.len() < length {
                break;
            }
            found.push(LibraryEntry {
                key: LibraryKey { hash, language_version: LANGUAGE_VERSION_2_3, flags: 0 },
                text_length,
                bytes: &rest[..length],
            });
            rest = &rest[length..];
        }
    } else if let Some(mut rest) = table.strip_prefix(MAGIC_V2) {
        while rest.len() >= 24 {
            let hash = u64::from_le_bytes(rest[..8].try_into().expect("eight bytes"));
            let text_length = u32::from_le_bytes(rest[8..12].try_into().expect("four bytes"));
            let language_version = u32::from_le_bytes(rest[12..16].try_into().expect("four bytes"));
            let flags = u32::from_le_bytes(rest[16..20].try_into().expect("four bytes"));
            let length = u32::from_le_bytes(rest[20..24].try_into().expect("four bytes")) as usize;
            rest = &rest[24..];
            if rest.len() < length {
                break;
            }
            found.push(LibraryEntry {
                key: LibraryKey { hash, language_version, flags },
                text_length,
                bytes: &rest[..length],
            });
            rest = &rest[length..];
        }
    }
    found
}

/// Returns the uncompressed `FML1` or `FML2` bytes of `table`, unpacking `FMZ1` via system LZFSE
/// on Apple platforms. Unpacked bytes live for the lifetime of the process.
pub fn unpacked(table: &'static [u8]) -> Option<&'static [u8]> {
    if table.starts_with(MAGIC_V1) || table.starts_with(MAGIC_V2) {
        return Some(table);
    }
    let rest = table.strip_prefix(PACKED)?;
    let length = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize;
    if length > LONGEST {
        return None;
    }
    let decoded = unpack(&rest[4..], length)?;
    if !decoded.starts_with(MAGIC_V1) && !decoded.starts_with(MAGIC_V2) {
        return None;
    }
    Some(Box::leak(decoded.into_boxed_slice()))
}

#[cfg(target_vendor = "apple")]
fn unpack(packed: &[u8], length: usize) -> Option<Vec<u8>> {
    let mut table = vec![0_u8; length];
    // SAFETY: both buffers are valid for their lengths; LZFSE needs no scratch buffer.
    let written = unsafe {
        compression::compression_decode_buffer(
            table.as_mut_ptr(),
            table.len(),
            packed.as_ptr(),
            packed.len(),
            std::ptr::null_mut(),
            compression::LZFSE,
        )
    };
    (written == length).then_some(table)
}

#[cfg(not(target_vendor = "apple"))]
fn unpack(_packed: &[u8], _length: usize) -> Option<Vec<u8>> {
    None
}

#[cfg(target_vendor = "apple")]
pub(crate) mod compression {
    use std::ffi::c_void;

    /// `COMPRESSION_LZFSE`.
    pub const LZFSE: i32 = 0x801;

    #[link(name = "compression")]
    unsafe extern "C" {
        pub fn compression_decode_buffer(
            destination: *mut u8,
            destination_size: usize,
            source: *const u8,
            source_size: usize,
            scratch: *mut c_void,
            algorithm: i32,
        ) -> usize;

        #[cfg(test)]
        pub fn compression_encode_buffer(
            destination: *mut u8,
            destination_size: usize,
            source: *const u8,
            source_size: usize,
            scratch: *mut c_void,
            algorithm: i32,
        ) -> usize;
    }
}

/// Registers an `FML1`, `FML2`, or `FMZ1` table of precompiled Metal shader libraries for all
/// Metal-backed renderers in this process.
pub fn register_metal_libraries(table: &'static [u8]) {
    let mut given = GIVEN.lock().unwrap_or_else(PoisonError::into_inner);
    given.push(table);
    UNREAD.store(true, Ordering::Release);
}

/// Whether any AOT table is registered, requested via `FERROUI_METAL_LIBRARIES`, or shader
/// recording is active via `FERROUI_METAL_LIBRARY_RECORD`.
pub fn wanted() -> bool {
    static FROM_FILE: OnceLock<()> = OnceLock::new();
    FROM_FILE.get_or_init(|| {
        let Some(file) = std::env::var_os("FERROUI_METAL_LIBRARIES").filter(|v| !v.is_empty()) else {
            return;
        };
        if file == "off" {
            OFF.store(true, Ordering::Relaxed);
            return;
        }
        match std::fs::read(&file) {
            Ok(bytes) => register_metal_libraries(Box::leak(bytes.into_boxed_slice())),
            Err(error) => eprintln!("FERROUI_METAL_LIBRARIES: {}: {error}", file.to_string_lossy()),
        }
    });
    if record_folder().is_some() {
        return true;
    }
    !OFF.load(Ordering::Relaxed)
        && (UNREAD.load(Ordering::Acquire) || !libraries().read().unwrap_or_else(PoisonError::into_inner).is_empty())
}

/// Returns `(hits, misses)` for Metal shader library lookups in this process.
pub fn metal_library_counts() -> (u64, u64) {
    (FOUND.load(Ordering::Relaxed), COMPILED.load(Ordering::Relaxed))
}

/// Returns whether the shader text hash `hash` was served from the AOT table at least once.
pub fn was_key_found(hash: u64) -> bool {
    found_keys().lock().unwrap_or_else(PoisonError::into_inner).contains(&hash)
}

/// Looks up a precompiled `.metallib` matching `(text, language_version, flags)` when
/// `plain_options` is true. Records `<hash>.metal` and `<hash>.meta` when
/// `FERROUI_METAL_LIBRARY_RECORD` is set.
pub fn library_for(text: &[u8], language_version: u32, plain_options: bool, flags: u32) -> Option<&'static [u8]> {
    let hash = key(text);
    if let Some(folder) = record_folder() {
        let file = folder.join(format!("{hash:016x}.metal"));
        if !file.exists() {
            let _ = std::fs::write(&file, text);
            let meta = folder.join(format!("{hash:016x}.meta"));
            let _ = std::fs::write(meta, format!("version={language_version}\nflags={flags}\n"));
        }
    }
    let found = if plain_options && !OFF.load(Ordering::Relaxed) {
        read_given();
        let lookup = LibraryKey { hash, language_version, flags };
        let map = libraries().read().unwrap_or_else(PoisonError::into_inner);
        match map.get(&lookup) {
            Some((text_length, library)) if *text_length as usize == text.len() => Some(*library),
            _ if language_version == 0 => {
                // When the caller leaves `MTLCompileOptions.languageVersion` at OS default (0),
                // pick the highest bundled entry matching hash, length, and flags.
                let mut best: Option<(u32, &'static [u8])> = None;
                for (entry_key, (text_length, library)) in map.iter() {
                    if entry_key.hash == hash
                        && entry_key.flags == flags
                        && *text_length as usize == text.len()
                        && best.is_none_or(|(v, _)| entry_key.language_version > v)
                    {
                        best = Some((entry_key.language_version, *library));
                    }
                }
                best.map(|(_, library)| library)
            }
            _ => None,
        }
    } else {
        None
    };
    match found {
        Some(_) => {
            FOUND.fetch_add(1, Ordering::Relaxed);
            found_keys().lock().unwrap_or_else(PoisonError::into_inner).insert(hash);
        }
        None => {
            COMPILED.fetch_add(1, Ordering::Relaxed);
        }
    }
    found
}

#[cfg(target_vendor = "apple")]
unsafe extern "C" {
    fn ferroui_metal_shader_libraries_install(device: *mut c_void) -> bool;
    fn ferroui_metal_shader_libraries_install_default() -> bool;
}

/// Installs the AOT Metal shader library interceptor on the concrete Objective-C class of
/// `device` (a live `id<MTLDevice>`) when any table or recording folder is active.
///
/// # Safety
///
/// `device` must be null or a live `id<MTLDevice>`.
#[cfg(target_vendor = "apple")]
pub unsafe fn install_metal_libraries(device: *mut c_void) -> bool {
    if device.is_null() || !wanted() {
        return false;
    }
    // Unpack any registered `.fmz` tables up front before parallel shader compilation begins.
    read_given();
    // SAFETY: the caller passes a live `id<MTLDevice>`; the interceptor fronts its class method once.
    unsafe { ferroui_metal_shader_libraries_install(device) }
}

/// No-op on non-Apple platforms.
///
/// # Safety
///
/// Nothing to uphold; `unsafe` for the same signature as on Apple platforms.
#[cfg(not(target_vendor = "apple"))]
pub unsafe fn install_metal_libraries(_device: *mut c_void) -> bool {
    false
}

/// Installs the AOT Metal shader library interceptor on the system default Metal device when
/// any table or recording folder is active. Safe to call before `wgpu` or Skia initializes.
#[cfg(target_vendor = "apple")]
pub fn install_default_metal_libraries() -> bool {
    if !wanted() {
        return false;
    }
    read_given();
    // SAFETY: creates/borrows the system default `MTLDevice` and fronts its class method once.
    unsafe { ferroui_metal_shader_libraries_install_default() }
}

/// No-op on non-Apple platforms.
#[cfg(not(target_vendor = "apple"))]
pub fn install_default_metal_libraries() -> bool {
    false
}

/// C entry point called by `shader_libraries.m`.
///
/// # Safety
/// `source` must point to `length` readable bytes and `library_length` must be writable.
#[cfg(target_vendor = "apple")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ferroui_metal_shader_library_for(
    source: *const u8,
    length: usize,
    language_version: u32,
    plain_options: bool,
    flags: u32,
    library_length: *mut usize,
) -> *const u8 {
    if source.is_null() || library_length.is_null() {
        return std::ptr::null();
    }
    // SAFETY: upheld by `shader_libraries.m`.
    let text = unsafe { std::slice::from_raw_parts(source, length) };
    match library_for(text, language_version, plain_options, flags) {
        Some(library) => {
            // SAFETY: upheld by `shader_libraries.m`.
            unsafe { *library_length = library.len() };
            library.as_ptr()
        }
        None => std::ptr::null(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table_v1(entries: &[(&[u8], &[u8])]) -> Vec<u8> {
        let mut bytes = MAGIC_V1.to_vec();
        for (text, library) in entries {
            bytes.extend(key(text).to_le_bytes());
            bytes.extend((text.len() as u32).to_le_bytes());
            bytes.extend((library.len() as u32).to_le_bytes());
            bytes.extend(*library);
        }
        bytes
    }

    fn table_v2(entries: &[(&[u8], u32, u32, &[u8])]) -> Vec<u8> {
        let mut bytes = MAGIC_V2.to_vec();
        for (text, version, flags, library) in entries {
            bytes.extend(key(text).to_le_bytes());
            bytes.extend((text.len() as u32).to_le_bytes());
            bytes.extend(version.to_le_bytes());
            bytes.extend(flags.to_le_bytes());
            bytes.extend((library.len() as u32).to_le_bytes());
            bytes.extend(*library);
        }
        bytes
    }

    fn leak(bytes: Vec<u8>) -> &'static [u8] {
        Box::leak(bytes.into_boxed_slice())
    }

    #[test]
    fn fml2_matches_version_and_preserve_invariance_flags() {
        let text = b"ferroui_metal fml2 test shader 4c91";
        let msl_24 = (2 << 16) + 4;
        let tbl = leak(table_v2(&[
            (text, msl_24, FLAG_PRESERVE_INVARIANCE, b"MTLB_INV"),
            (text, msl_24, 0, b"MTLB_PLAIN"),
        ]));
        register_metal_libraries(tbl);
        assert_eq!(library_for(text, msl_24, true, FLAG_PRESERVE_INVARIANCE), Some(&b"MTLB_INV"[..]));
        assert_eq!(library_for(text, msl_24, true, 0), Some(&b"MTLB_PLAIN"[..]));
        assert_eq!(library_for(text, LANGUAGE_VERSION_2_3, true, FLAG_PRESERVE_INVARIANCE), None);
        assert_eq!(library_for(text, msl_24, false, FLAG_PRESERVE_INVARIANCE), None);
    }

    #[test]
    fn fml1_decodes_as_metal_2_3_without_flags() {
        let text = b"ferroui_metal fml1 compat shader 82e1";
        let tbl = leak(table_v1(&[(text, b"MTLB_V1")]));
        register_metal_libraries(tbl);
        assert_eq!(library_for(text, LANGUAGE_VERSION_2_3, true, 0), Some(&b"MTLB_V1"[..]));
        assert_eq!(library_for(text, LANGUAGE_VERSION_2_3, true, FLAG_PRESERVE_INVARIANCE), None);
    }

    #[cfg(target_vendor = "apple")]
    #[test]
    fn fmz1_unpacks_fml2_table() {
        let text = b"ferroui_metal fmz1 fml2 packed shader 55a7";
        let msl_30 = 3 << 16;
        let plain = table_v2(&[(text, msl_30, FLAG_PRESERVE_INVARIANCE, &[9_u8; 4096][..])]);
        let mut stream = vec![0_u8; plain.len() + 4096];
        // SAFETY: both buffers are valid for their lengths.
        let written = unsafe {
            compression::compression_encode_buffer(
                stream.as_mut_ptr(),
                stream.len(),
                plain.as_ptr(),
                plain.len(),
                std::ptr::null_mut(),
                compression::LZFSE,
            )
        };
        assert!(written > 0 && written < plain.len());
        let mut packed = PACKED.to_vec();
        packed.extend((plain.len() as u32).to_le_bytes());
        packed.extend(&stream[..written]);
        let packed = leak(packed);
        assert_eq!(unpacked(packed), Some(&plain[..]));
        register_metal_libraries(packed);
        assert_eq!(library_for(text, msl_30, true, FLAG_PRESERVE_INVARIANCE), Some(&[9_u8; 4096][..]));
    }
}
