//! Ahead-of-time Direct3D 12 Shader Model 5.1 DXBC shader library tables for the ProGPU (Rust)
//! backend (`.fdz` zlib-compressed tables, paralleling `metal_libraries.rs` `.fmz`).
//!
//! SM 5.1 DXBC bytecode produced by `d3dcompiler_47.dll!D3DCompile` is GPU-vendor-independent
//! across Windows PCs and Xbox Series X/S, allowing cold startup on DX12 FXC systems to skip
//! multi-second runtime `D3DCompile` passes entirely via `wgpu::Features::PASSTHROUGH_SHADERS`.
//!
//! Format versions:
//! - **v1** (`FDBX` / `FDBZ`): keyed by 128-bit HLSL content hash (`hlsl_key`). Still supported
//!   for backward compatibility with existing application tables.
//! - **v2** (`FDB2` / `FDZ2`): keyed by BOTH 128-bit WGSL stage source hash (`stage_key`) and
//!   `hlsl_key`, plus compute `workgroup_size: (u32, u32, u32)`. A v2 hit bypasses `naga` WGSL
//!   parsing, validation, and HLSL emission completely on cold launch.

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex, OnceLock};

/// Magic header for uncompressed FerroUI DXBC v1 library tables (`"FDBX"` + version `1u32` LE).
pub(crate) const TABLE_MAGIC: &[u8; 8] = b"FDBX\x01\x00\x00\x00";
/// Magic header for zlib-compressed FerroUI DXBC v1 library tables (`"FDBZ"` + version `1u32` LE).
pub(crate) const COMPRESSED_MAGIC: &[u8; 8] = b"FDBZ\x01\x00\x00\x00";
/// Magic header for uncompressed FerroUI DXBC v2 library tables (`"FDB2"` + version `2u32` LE).
pub(crate) const TABLE_MAGIC_V2: &[u8; 8] = b"FDB2\x02\x00\x00\x00";
/// Magic header for zlib-compressed FerroUI DXBC v2 library tables (`"FDZ2"` + version `2u32` LE).
pub(crate) const COMPRESSED_MAGIC_V2: &[u8; 8] = b"FDZ2\x02\x00\x00\x00";
/// Magic prefix of every valid Direct3D FXC DXBC container (`"DXBC"`).
pub(crate) const DXBC_MAGIC: &[u8; 4] = b"DXBC";

/// Bundled ordinary-UI DX12 SM 5.1 DXBC table for Windows/Xbox targets, when present at build time.
#[cfg(all(windows, ferro_progpu_rust_ordinary_dxbc_libraries))]
const ORDINARY: Option<&[u8]> = Some(include_bytes!(env!(
    "FERROUI_PROGPU_RUST_ORDINARY_DXBC_LIBRARIES"
)));
#[cfg(not(all(windows, ferro_progpu_rust_ordinary_dxbc_libraries)))]
const ORDINARY: Option<&[u8]> = None;

/// A single decoded SM 5.1 DXBC entry in a v1 library table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DxbcEntry {
    /// 128-bit content hash (`(hlsl_source, hlsl_entry_point, hlsl_target_profile)`).
    pub key: [u8; 16],
    /// Raw SM 5.1 DXBC container bytes starting with `b"DXBC"`.
    pub bytes: Vec<u8>,
}

/// Compute shader workgroup dimensions `(x, y, z)` (`(0, 0, 0)` for render stages).
pub(crate) type WorkgroupSize = (u32, u32, u32);

/// Borrowed entry input for encoding a v2 `.fdz` table.
#[allow(dead_code)]
pub(crate) struct DxbcV2Input<'a> {
    pub stage_key: [u8; 16],
    pub hlsl_key: [u8; 16],
    pub workgroup_size: WorkgroupSize,
    pub bytes: &'a [u8],
}

/// A single decoded SM 5.1 DXBC entry in a v2 library table (zero-Naga lookup on `stage_key`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DxbcV2Entry {
    /// 128-bit WGSL-stage source hash (WGSL source + stage + entry points + layout + workgroup init).
    pub stage_key: [u8; 16],
    /// 128-bit HLSL-stage content hash (backward-compatible fallback key).
    pub hlsl_key: [u8; 16],
    /// Compute shader workgroup size `(x, y, z)` (`(0, 0, 0)` for vertex/fragment).
    pub workgroup_size: WorkgroupSize,
    /// Raw SM 5.1 DXBC container bytes starting with `b"DXBC"`.
    pub bytes: Vec<u8>,
}

/// Decoded contents of either a v1 (`FDBX`/`FDBZ`) or v2 (`FDB2`/`FDZ2`) DXBC library table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DecodedDxbcTable {
    V1(Vec<DxbcEntry>),
    V2(Vec<DxbcV2Entry>),
}

fn decode_raw_v1(raw: &[u8]) -> Option<Vec<DxbcEntry>> {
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

fn decode_raw_v2(raw: &[u8]) -> Option<Vec<DxbcV2Entry>> {
    if raw.len() < TABLE_MAGIC_V2.len() + 4 || !raw.starts_with(TABLE_MAGIC_V2) {
        return None;
    }
    let count = u32::from_le_bytes(raw[8..12].try_into().ok()?) as usize;
    let mut cursor = 12usize;
    let mut entries = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        if cursor + 48 > raw.len() {
            return None;
        }
        let mut stage_key = [0u8; 16];
        stage_key.copy_from_slice(&raw[cursor..cursor + 16]);
        let mut hlsl_key = [0u8; 16];
        hlsl_key.copy_from_slice(&raw[cursor + 16..cursor + 32]);
        let wg_x = u32::from_le_bytes(raw[cursor + 32..cursor + 36].try_into().ok()?);
        let wg_y = u32::from_le_bytes(raw[cursor + 36..cursor + 40].try_into().ok()?);
        let wg_z = u32::from_le_bytes(raw[cursor + 40..cursor + 44].try_into().ok()?);
        let len = u32::from_le_bytes(raw[cursor + 44..cursor + 48].try_into().ok()?) as usize;
        cursor += 48;
        if cursor + len > raw.len() {
            return None;
        }
        let bytes = &raw[cursor..cursor + len];
        if !bytes.starts_with(DXBC_MAGIC) {
            return None;
        }
        entries.push(DxbcV2Entry {
            stage_key,
            hlsl_key,
            workgroup_size: (wg_x, wg_y, wg_z),
            bytes: bytes.to_vec(),
        });
        cursor += len;
    }
    (cursor == raw.len()).then_some(entries)
}

/// Unpacks any v1 (`FDBX`/`FDBZ`) or v2 (`FDB2`/`FDZ2`) DXBC library table.
pub(crate) fn decode_table_any(table: &[u8]) -> Option<DecodedDxbcTable> {
    if table.starts_with(COMPRESSED_MAGIC_V2) {
        let mut decoder = ZlibDecoder::new(&table[COMPRESSED_MAGIC_V2.len()..]);
        let mut raw = Vec::new();
        decoder.read_to_end(&mut raw).ok()?;
        return decode_raw_v2(&raw).map(DecodedDxbcTable::V2);
    }
    if table.starts_with(TABLE_MAGIC_V2) {
        return decode_raw_v2(table).map(DecodedDxbcTable::V2);
    }
    if table.starts_with(COMPRESSED_MAGIC) {
        let mut decoder = ZlibDecoder::new(&table[COMPRESSED_MAGIC.len()..]);
        let mut raw = Vec::new();
        decoder.read_to_end(&mut raw).ok()?;
        return decode_raw_v1(&raw).map(DecodedDxbcTable::V1);
    }
    if table.starts_with(TABLE_MAGIC) {
        return decode_raw_v1(table).map(DecodedDxbcTable::V1);
    }
    None
}

/// Unpacks a v1 or v2 DXBC library table into `(hlsl_key, bytes)` entries.
#[allow(dead_code)]
pub(crate) fn decode_table(table: &[u8]) -> Option<Vec<DxbcEntry>> {
    match decode_table_any(table)? {
        DecodedDxbcTable::V1(entries) => Some(entries),
        DecodedDxbcTable::V2(entries) => Some(
            entries
                .into_iter()
                .map(|e| DxbcEntry {
                    key: e.hlsl_key,
                    bytes: e.bytes,
                })
                .collect(),
        ),
    }
}

/// Unpacks a v2 (`FDB2`/`FDZ2`) DXBC library table into full stage-keyed entries.
#[allow(dead_code)]
pub(crate) fn decode_table_v2(table: &[u8]) -> Option<Vec<DxbcV2Entry>> {
    match decode_table_any(table)? {
        DecodedDxbcTable::V2(entries) => Some(entries),
        DecodedDxbcTable::V1(_) => None,
    }
}

/// Encodes a slice of `(hlsl_key, dxbc_bytes)` entries into a v1 zlib-compressed `.fdz` table.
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

/// Encodes a slice of [`DxbcV2Input`] entries into a v2 zlib-compressed `.fdz` table (`FDZ2`),
/// supporting zero-Naga cold startup lookups.
#[allow(dead_code)]
pub(crate) fn encode_compressed_table_v2(entries: &[DxbcV2Input<'_>]) -> Option<Vec<u8>> {
    let mut raw = Vec::new();
    raw.extend_from_slice(TABLE_MAGIC_V2);
    raw.extend_from_slice(&(entries.len() as u32).to_le_bytes());
    for entry in entries {
        if !entry.bytes.starts_with(DXBC_MAGIC) {
            return None;
        }
        let (wg_x, wg_y, wg_z) = entry.workgroup_size;
        raw.extend_from_slice(&entry.stage_key);
        raw.extend_from_slice(&entry.hlsl_key);
        raw.extend_from_slice(&wg_x.to_le_bytes());
        raw.extend_from_slice(&wg_y.to_le_bytes());
        raw.extend_from_slice(&wg_z.to_le_bytes());
        raw.extend_from_slice(&(entry.bytes.len() as u32).to_le_bytes());
        raw.extend_from_slice(entry.bytes);
    }
    let mut out = Vec::with_capacity(COMPRESSED_MAGIC_V2.len() + raw.len() / 2);
    out.extend_from_slice(COMPRESSED_MAGIC_V2);
    let mut encoder = ZlibEncoder::new(out, Compression::best());
    encoder.write_all(&raw).ok()?;
    encoder.finish().ok()
}

/// Cached v2 entry stored in the in-memory AOT registry.
#[derive(Clone)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct CachedDxbcStage {
    pub workgroup_size: WorkgroupSize,
    pub bytes: Arc<[u8]>,
}

#[derive(Default)]
struct DxbcRegistry {
    by_stage_key: HashMap<[u8; 16], CachedDxbcStage>,
    by_hlsl_key: HashMap<[u8; 16], Arc<[u8]>>,
}

impl DxbcRegistry {
    fn insert_decoded(&mut self, decoded: DecodedDxbcTable) {
        match decoded {
            DecodedDxbcTable::V1(entries) => {
                for entry in entries {
                    let bytes: Arc<[u8]> = Arc::from(entry.bytes.into_boxed_slice());
                    self.by_hlsl_key.insert(entry.key, bytes);
                }
            }
            DecodedDxbcTable::V2(entries) => {
                for entry in entries {
                    // Intern identical DXBC blobs across multiple stage keys sharing HLSL output.
                    let bytes = if let Some(existing) = self.by_hlsl_key.get(&entry.hlsl_key) {
                        Arc::clone(existing)
                    } else {
                        let arc: Arc<[u8]> = Arc::from(entry.bytes.into_boxed_slice());
                        self.by_hlsl_key.insert(entry.hlsl_key, Arc::clone(&arc));
                        arc
                    };
                    self.by_stage_key.insert(
                        entry.stage_key,
                        CachedDxbcStage {
                            workgroup_size: entry.workgroup_size,
                            bytes,
                        },
                    );
                }
            }
        }
    }
}

fn registry() -> &'static Mutex<DxbcRegistry> {
    static REGISTRY: OnceLock<Mutex<DxbcRegistry>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut reg = DxbcRegistry::default();
        if let Some(table) = ORDINARY {
            if let Some(decoded) = decode_table_any(table) {
                reg.insert_decoded(decoded);
            }
        }
        Mutex::new(reg)
    })
}

/// Looks up a precompiled SM 5.1 DXBC blob directly by WGSL stage source key (zero-Naga fast path).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn lookup_stage_v2(stage_key: &[u8; 16]) -> Option<CachedDxbcStage> {
    let guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    guard.by_stage_key.get(stage_key).cloned()
}

/// Looks up a precompiled SM 5.1 DXBC blob by translated HLSL content hash (v1 fallback path).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn lookup(key: &[u8; 16]) -> Option<Arc<[u8]>> {
    let guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    guard.by_hlsl_key.get(key).map(Arc::clone)
}

/// Returns the number of precompiled SM 5.1 DXBC entries currently loaded in the AOT registry.
pub(crate) fn aot_entry_count() -> usize {
    let guard = registry().lock().unwrap_or_else(|e| e.into_inner());
    guard.by_stage_key.len().max(guard.by_hlsl_key.len())
}

/// Registers an application-specific ahead-of-time DX12 SM 5.1 DXBC shader table (`.fdz` / `.fdb`,
/// v1 `FDBX`/`FDBZ` or v2 `FDB2`/`FDZ2`).
///
/// Entries in `table` take precedence over runtime `d3dcompiler_47.dll` compilation on Direct3D 12
/// devices supporting `wgpu::Features::PASSTHROUGH_SHADERS`. Safe no-op on non-DX12 backends.
pub fn register_dxbc_libraries(table: &'static [u8]) {
    if let Some(decoded) = decode_table_any(table) {
        let mut guard = registry().lock().unwrap_or_else(|e| e.into_inner());
        guard.insert_decoded(decoded);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compressed_dxbc_table_v1_round_trips_and_rejects_corrupt_payloads() {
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
    fn compressed_dxbc_table_v2_round_trips_with_workgroup_and_stage_key() {
        let s1 = [0xA1u8; 16];
        let h1 = [0xB1u8; 16];
        let s2 = [0xA2u8; 16];
        let h2 = [0xB2u8; 16];
        let b1 = b"DXBC\x10\x20\x30\x40render-stage";
        let b2 = b"DXBC\x50\x60\x70\x80compute-stage";

        let encoded = encode_compressed_table_v2(&[
            DxbcV2Input {
                stage_key: s1,
                hlsl_key: h1,
                workgroup_size: (0, 0, 0),
                bytes: b1,
            },
            DxbcV2Input {
                stage_key: s2,
                hlsl_key: h2,
                workgroup_size: (8, 8, 1),
                bytes: b2,
            },
        ])
        .expect("encode v2");
        assert!(encoded.starts_with(COMPRESSED_MAGIC_V2));

        let decoded = decode_table_v2(&encoded).expect("decode v2");
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded[0].stage_key, s1);
        assert_eq!(decoded[0].hlsl_key, h1);
        assert_eq!(decoded[0].workgroup_size, (0, 0, 0));
        assert_eq!(decoded[0].bytes, b1);
        assert_eq!(decoded[1].stage_key, s2);
        assert_eq!(decoded[1].hlsl_key, h2);
        assert_eq!(decoded[1].workgroup_size, (8, 8, 1));
        assert_eq!(decoded[1].bytes, b2);

        // Backward-compatible `decode_table` also unpacks v2 tables cleanly.
        let compat = decode_table(&encoded).expect("compat decode v2");
        assert_eq!(compat.len(), 2);
        assert_eq!(compat[0].key, h1);
        assert_eq!(compat[1].key, h2);

        // Registry interning & dual-key lookup work cleanly.
        let mut reg = DxbcRegistry::default();
        reg.insert_decoded(decode_table_any(&encoded).expect("decode_any"));
        let cached = reg.by_stage_key.get(&s2).expect("stage_key lookup");
        assert_eq!(cached.workgroup_size, (8, 8, 1));
        assert_eq!(&*cached.bytes, b2);
        assert_eq!(&**reg.by_hlsl_key.get(&h2).expect("hlsl_key lookup"), b2);

        // Rejects non-DXBC blobs and truncated payloads.
        assert!(encode_compressed_table_v2(&[DxbcV2Input {
            stage_key: s1,
            hlsl_key: h1,
            workgroup_size: (0, 0, 0),
            bytes: b"NOPE",
        }])
        .is_none());
        assert!(decode_table_v2(&encoded[..encoded.len() - 4]).is_none());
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
