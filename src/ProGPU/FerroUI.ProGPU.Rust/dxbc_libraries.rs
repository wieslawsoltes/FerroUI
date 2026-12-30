//! Ahead-of-time Direct3D 12 Shader Model 5.1 DXBC shader library tables for the ProGPU (Rust)
//! backend (`.fdz` zlib-compressed tables, paralleling `metal_libraries.rs` `.fmz`).
//!
//! SM 5.1 DXBC bytecode produced by `d3dcompiler_47.dll!D3DCompile` is GPU-vendor-independent
//! across Windows PCs and Xbox Series X/S, allowing cold startup on DX12 FXC systems to skip
//! multi-second runtime `D3DCompile` passes entirely via `wgpu::Features::PASSTHROUGH_SHADERS`.

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::{Mutex, OnceLock};

/// Magic header for uncompressed FerroUI DXBC library tables (`"FDBX"` + version `1u32` LE).
pub(crate) const TABLE_MAGIC: &[u8; 8] = b"FDBX\x01\x00\x00\x00";
/// Magic header for zlib-compressed FerroUI DXBC library tables (`"FDBZ"` + version `1u32` LE).
pub(crate) const COMPRESSED_MAGIC: &[u8; 8] = b"FDBZ\x01\x00\x00\x00";
/// Magic prefix of every valid Direct3D FXC DXBC container (`"DXBC"`).
pub(crate) const DXBC_MAGIC: &[u8; 4] = b"DXBC";

/// Bundled ordinary-UI DX12 SM 5.1 DXBC table for Windows/Xbox targets, when present at build time.
#[cfg(all(windows, ferro_progpu_rust_ordinary_dxbc_libraries))]
const ORDINARY: Option<&[u8]> = Some(include_bytes!(env!(
    "FERROUI_PROGPU_RUST_ORDINARY_DXBC_LIBRARIES"
)));
#[cfg(not(all(windows, ferro_progpu_rust_ordinary_dxbc_libraries)))]
const ORDINARY: Option<&[u8]> = None;

/// A single decoded SM 5.1 DXBC entry in a library table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DxbcEntry {
    /// 128-bit content hash (`(hlsl_source, hlsl_entry_point, hlsl_target_profile)`).
    pub key: [u8; 16],
    /// Raw SM 5.1 DXBC container bytes starting with `b"DXBC"`.
    pub bytes: Vec<u8>,
}

/// Unpacks a raw (`FDBX`) or zlib-compressed (`FDBZ`) DXBC library table into its entries.
pub(crate) fn decode_table(table: &[u8]) -> Option<Vec<DxbcEntry>> {
    let raw_owned;
    let raw: &[u8] = if table.starts_with(COMPRESSED_MAGIC) {
        let mut decoder = ZlibDecoder::new(&table[COMPRESSED_MAGIC.len()..]);
        let mut out = Vec::new();
        decoder.read_to_end(&mut out).ok()?;
        raw_owned = out;
        &raw_owned
    } else if table.starts_with(TABLE_MAGIC) {
        table
    } else {
        return None;
    };

    if raw.len() < TABLE_MAGIC.len() + 4 || !raw.starts_with(TABLE_MAGIC) {
        return None;
    }
    let count = u32::from_le_bytes(raw[8..12].try_into().ok()?) as usize;
    let mut cursor = 12usize;
    let mut entries = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        if cursor + 20 > raw.len() {
            return None;
        }
        let mut key = [0u8; 16];
        key.copy_from_slice(&raw[cursor..cursor + 16]);
        let len = u32::from_le_bytes(raw[cursor + 16..cursor + 20].try_into().ok()?) as usize;
        cursor += 20;
        if cursor + len > raw.len() {
            return None;
        }
        let bytes = &raw[cursor..cursor + len];
        if !bytes.starts_with(DXBC_MAGIC) {
            return None;
        }
        entries.push(DxbcEntry {
            key,
            bytes: bytes.to_vec(),
        });
        cursor += len;
    }
    (cursor == raw.len()).then_some(entries)
}

/// Encodes a slice of `(key, dxbc_bytes)` entries into a zlib-compressed `.fdz` table.
#[allow(dead_code)]
pub(crate) fn encode_compressed_table(entries: &[([u8; 16], &[u8])]) -> Option<Vec<u8>> {
    let mut raw = Vec::new();
    raw.extend_from_slice(TABLE_MAGIC);
    raw.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for (key, bytes) in entries {
        if !bytes.starts_with(DXBC_MAGIC) {
            return None;
        }
        raw.extend_from_slice(key);
        raw.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        raw.extend_from_slice(bytes);
    }
    let mut out = Vec::with_capacity(COMPRESSED_MAGIC.len() + raw.len() / 2);
    out.extend_from_slice(COMPRESSED_MAGIC);
    let mut encoder = ZlibEncoder::new(out, Compression::best());
    encoder.write_all(&raw).ok()?;
    encoder.finish().ok()
}

fn registry() -> &'static Mutex<HashMap<[u8; 16], Vec<u8>>> {
    static REGISTRY: OnceLock<Mutex<HashMap<[u8; 16], Vec<u8>>>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut map = HashMap::new();
        if let Some(table) = ORDINARY {
            if let Some(entries) = decode_table(table) {
                for entry in entries {
                    map.insert(entry.key, entry.bytes);
                }
            }
        }
        Mutex::new(map)
    })
}

/// Looks up a precompiled SM 5.1 DXBC blob in the registered AOT tables.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn lookup(key: &[u8; 16]) -> Option<Vec<u8>> {
    let guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    guard.get(key).cloned()
}

/// Registers an application-specific ahead-of-time DX12 SM 5.1 DXBC shader table (`.fdz` / `.fdb`).
///
/// Entries in `table` take precedence over runtime `d3dcompiler_47.dll` compilation on Direct3D 12
/// devices supporting `wgpu::Features::PASSTHROUGH_SHADERS`. Safe no-op on non-DX12 backends.
pub fn register_dxbc_libraries(table: &'static [u8]) {
    if let Some(entries) = decode_table(table) {
        let mut guard = registry().lock().unwrap_or_else(|e| e.into_inner());
        for entry in entries {
            guard.insert(entry.key, entry.bytes);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compressed_dxbc_table_round_trips_and_rejects_corrupt_payloads() {
        let k1 = [0x11u8; 16];
        let k2 = [0x22u8; 16];
        let b1 = b"DXBC\x01\x02\x03\x04payload-alpha";
        let b2 = b"DXBC\x05\x06\x07\x08payload-beta";
        let encoded = encode_compressed_table(&[(k1, b1), (k2, b2)]).expect("encode");
        assert!(encoded.starts_with(COMPRESSED_MAGIC));

        let decoded = decode_table(&encoded).expect("decode");
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].key, k1);
        assert_eq!(decoded[0].bytes, b1);
        assert_eq!(decoded[1].key, k2);
        assert_eq!(decoded[1].bytes, b2);

        // Invalid DXBC header rejected during encode & decode.
        assert!(encode_compressed_table(&[(k1, b"NOPE1234")]).is_none());
        assert!(decode_table(b"BAD!").is_none());
        assert!(decode_table(&encoded[..encoded.len() - 4]).is_none());
    }

    #[test]
    fn bundled_ordinary_dxbc_table_is_valid_if_present() {
        let Some(table) = ORDINARY else {
            return;
        };
        let entries = decode_table(table).expect("bundled ordinary DXBC table decodes cleanly");
        assert!(!entries.is_empty(), "bundled ordinary DXBC table has entries");
        assert!(entries.iter().all(|e| e.bytes.starts_with(DXBC_MAGIC)));
    }
}
