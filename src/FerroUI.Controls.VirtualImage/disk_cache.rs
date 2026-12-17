//! Persistent raw-byte disk cache with SHA-256 keys, atomic temp-file writes,
//! LRU size quota, and max-age expiration.

use crate::types::ImageLoadError;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime};

/// Default disk cache quota (`256 MiB`).
pub const DEFAULT_DISK_CACHE_BYTES: u64 = 256 * 1024 * 1024;
/// Default maximum age for disk cache entries (`7 days`).
pub const DEFAULT_DISK_CACHE_MAX_AGE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// Default maximum single entry size (`32 MiB`).
pub const DEFAULT_MAX_ENTRY_BYTES: usize = 32 * 1024 * 1024;

/// Configuration for [`DiskByteCache`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiskByteCacheOptions {
    /// Directory where cached image payloads are stored.
    pub directory: PathBuf,
    /// Optional total disk quota in bytes (`None` = unlimited).
    pub max_disk_bytes: Option<u64>,
    /// Optional maximum file age (`None` = never expire by age).
    pub max_age: Option<Duration>,
    /// Maximum size of a single cached payload in bytes.
    pub max_entry_bytes: usize,
}

impl DiskByteCacheOptions {
    /// Creates options for `directory` with default 256 MiB quota and 7-day max age.
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
            max_disk_bytes: Some(DEFAULT_DISK_CACHE_BYTES),
            max_age: Some(DEFAULT_DISK_CACHE_MAX_AGE),
            max_entry_bytes: DEFAULT_MAX_ENTRY_BYTES,
        }
    }

    /// Validates disk cache options.
    pub fn validate(&self) -> Result<(), String> {
        if self.directory.as_os_str().is_empty() {
            return Err("disk cache directory cannot be empty".into());
        }
        if self.max_disk_bytes == Some(0) {
            return Err("max_disk_bytes must be greater than zero".into());
        }
        if self.max_age == Some(Duration::ZERO) {
            return Err("max_age must be greater than zero".into());
        }
        if self.max_entry_bytes == 0 {
            return Err("max_entry_bytes must be greater than zero".into());
        }
        Ok(())
    }
}

/// Persistent raw-byte cache abstraction (shared across worker threads).
pub trait IByteCache: Send + Sync {
    /// Reads cached bytes for `key`, returning `Ok(None)` on miss or expiration.
    fn try_read(&self, key: &str) -> Result<Option<Vec<u8>>, ImageLoadError>;

    /// Atomically stores `bytes` for `key` and enforces cache limits.
    fn store(&self, key: &str, bytes: &[u8]) -> Result<(), ImageLoadError>;

    /// Removes `key` from the cache if present.
    fn remove(&self, key: &str);

    /// Deletes all entries in the cache.
    fn clear(&self);
}

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

/// Filesystem-backed raw-byte cache with SHA-256 filenames, atomic rename writes,
/// max-age expiration, and LRU disk-quota eviction.
pub struct DiskByteCache {
    options: DiskByteCacheOptions,
    gate: Mutex<()>,
}

impl DiskByteCache {
    /// Creates a new [`DiskByteCache`] using `options`.
    pub fn new(options: DiskByteCacheOptions) -> Arc<Self> {
        if let Err(msg) = options.validate() {
            panic!("invalid DiskByteCacheOptions: {msg}");
        }
        Arc::new(Self {
            options,
            gate: Mutex::new(()),
        })
    }

    /// Returns the deterministic `<directory>/<sha256>.img` path for `key`.
    pub fn path_for_key(&self, key: &str) -> PathBuf {
        self.options.directory.join(format!("{}.img", sha256_hex(key.as_bytes())))
    }

    fn enforce_limits(&self, protected_path: &Path) {
        if self.options.max_disk_bytes.is_none() && self.options.max_age.is_none() {
            return;
        }
        let _guard = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        let Ok(entries) = std::fs::read_dir(&self.options.directory) else {
            return;
        };
        let now = SystemTime::now();
        let mut files: Vec<(PathBuf, u64, SystemTime)> = Vec::new();
        let mut total_bytes: u64 = 0;

        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "tmp") {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            if let Some(max_age) = self.options.max_age {
                if path != protected_path
                    && now.duration_since(modified).unwrap_or(Duration::ZERO) >= max_age
                {
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
            }
            let len = meta.len();
            let lru_time = meta.accessed().unwrap_or(modified);
            total_bytes = total_bytes.saturating_add(len);
            files.push((path, len, lru_time));
        }

        let Some(max_disk_bytes) = self.options.max_disk_bytes else {
            return;
        };
        if total_bytes <= max_disk_bytes {
            return;
        }
        files.sort_by_key(|(_, _, t)| *t);
        for (path, len, _) in files {
            if total_bytes <= max_disk_bytes {
                break;
            }
            if path == protected_path {
                continue;
            }
            if std::fs::remove_file(&path).is_ok() {
                total_bytes = total_bytes.saturating_sub(len);
            }
        }
    }
}

impl IByteCache for DiskByteCache {
    fn try_read(&self, key: &str) -> Result<Option<Vec<u8>>, ImageLoadError> {
        if key.is_empty() {
            return Ok(None);
        }
        let path = self.path_for_key(key);
        let meta = match std::fs::metadata(&path) {
            Ok(m) if m.is_file() => m,
            _ => return Ok(None),
        };
        if meta.len() > self.options.max_entry_bytes as u64 {
            let _ = std::fs::remove_file(&path);
            return Ok(None);
        }
        if let Some(max_age) = self.options.max_age {
            if let Ok(modified) = meta.modified() {
                if SystemTime::now().duration_since(modified).unwrap_or(Duration::ZERO) >= max_age {
                    let _ = std::fs::remove_file(&path);
                    return Ok(None);
                }
            }
        }
        match std::fs::read(&path) {
            Ok(bytes) => Ok(Some(bytes)),
            Err(_) => Ok(None),
        }
    }

    fn store(&self, key: &str, bytes: &[u8]) -> Result<(), ImageLoadError> {
        if key.is_empty() || bytes.len() > self.options.max_entry_bytes {
            return Ok(());
        }
        std::fs::create_dir_all(&self.options.directory)
            .map_err(|e| ImageLoadError::Io(e.to_string()))?;
        let path = self.path_for_key(key);
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp_path = self.options.directory.join(format!(
            "{}.{id}.tmp",
            sha256_hex(key.as_bytes())
        ));
        if let Err(err) = std::fs::write(&temp_path, bytes) {
            let _ = std::fs::remove_file(&temp_path);
            return Err(ImageLoadError::Io(err.to_string()));
        }
        if let Err(err) = std::fs::rename(&temp_path, &path) {
            let _ = std::fs::remove_file(&temp_path);
            return Err(ImageLoadError::Io(err.to_string()));
        }
        self.enforce_limits(&path);
        Ok(())
    }

    fn remove(&self, key: &str) {
        if !key.is_empty() {
            let _ = std::fs::remove_file(self.path_for_key(key));
        }
    }

    fn clear(&self) {
        let _guard = self.gate.lock().unwrap_or_else(PoisonError::into_inner);
        if let Ok(entries) = std::fs::read_dir(&self.options.directory) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_file() {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }
}

/// Computes a lowercase hex-encoded SHA-256 digest (pure Rust, zero external crate dependencies).
pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(((data.len() + 9 + 63) / 64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    let mut w = [0u32; 64];
    for chunk in padded.chunks_exact(64) {
        for (i, word) in chunk.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut hex = String::with_capacity(64);
    for word in h {
        use std::fmt::Write;
        let _ = write!(&mut hex, "{word:08x}");
    }
    hex
}
