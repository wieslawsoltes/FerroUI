//! Persistent SHA-256 disk resource cache for native platforms (desktop & mobile) with an
//! in-memory LRU index, atomic writes, validator persistence (`ETag` / `Last-Modified`), and
//! `MemoryTrimLevel` pruning.

use crate::options::DiskCacheOptions;
use ferroui_base::platform::{
    IWebResourceProvider, MemoryTrimLevel, ResourceCacheMode, WebResourceError, WebResourceFuture,
    WebResourcePayload, WebResourceRequest,
};
use ferroui_system::threading::CancellationToken;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const MAGIC: &[u8; 4] = b"FWR1";

#[derive(Clone, Debug)]
struct DiskEntryMeta {
    path: PathBuf,
    bytes: usize,
    modified_secs: u64,
}

struct DiskIndex {
    initialized: bool,
    entries: HashMap<String, DiskEntryMeta>,
    total_bytes: usize,
}

impl DiskIndex {
    fn new() -> Self {
        Self { initialized: false, entries: HashMap::new(), total_bytes: 0 }
    }
}

/// Pure-Rust SHA-256 hex digest (FIPS 180-4) used to map resource URLs safely to filenames.
pub(crate) fn sha256_hex(input: &[u8]) -> String {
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
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (input.len() as u64).wrapping_mul(8);
    let mut padded = input.to_vec();
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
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
            let temp1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        for (slot, delta) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *slot = slot.wrapping_add(delta);
        }
    }
    let mut out = String::with_capacity(64);
    for word in h {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{word:08x}");
    }
    out
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

fn encode_entry(payload: &WebResourcePayload) -> Vec<u8> {
    let ct = payload.content_type().unwrap_or("").as_bytes();
    let etag = payload.etag().unwrap_or("").as_bytes();
    let lm = payload.last_modified().unwrap_or("").as_bytes();
    let body = payload.as_bytes();
    let mut buf = Vec::with_capacity(4 + 12 + ct.len() + etag.len() + lm.len() + body.len());
    buf.extend_from_slice(MAGIC);
    buf.extend_from_slice(&(ct.len() as u32).to_le_bytes());
    buf.extend_from_slice(ct);
    buf.extend_from_slice(&(etag.len() as u32).to_le_bytes());
    buf.extend_from_slice(etag);
    buf.extend_from_slice(&(lm.len() as u32).to_le_bytes());
    buf.extend_from_slice(lm);
    buf.extend_from_slice(body);
    buf
}

fn decode_entry(data: &[u8], resolved_uri: &str, max_size: usize) -> Option<WebResourcePayload> {
    if data.len() < 16 || &data[0..4] != MAGIC {
        return None;
    }
    let mut cursor = 4usize;
    let read_str = |cursor: &mut usize| -> Option<Option<String>> {
        let len_bytes: [u8; 4] = data.get(*cursor..*cursor + 4)?.try_into().ok()?;
        *cursor += 4;
        let len = u32::from_le_bytes(len_bytes) as usize;
        let slice = data.get(*cursor..*cursor + len)?;
        *cursor += len;
        if len == 0 {
            Some(None)
        } else {
            Some(std::str::from_utf8(slice).ok().map(str::to_owned))
        }
    };
    let ct = read_str(&mut cursor)?;
    let etag = read_str(&mut cursor)?;
    let lm = read_str(&mut cursor)?;
    let body = data.get(cursor..)?;
    if body.len() > max_size {
        return None;
    }
    Some(
        WebResourcePayload::new(body.to_vec(), resolved_uri, ct, true)
            .with_etag(etag)
            .with_last_modified(lm),
    )
}

/// Bounded SHA-256 on-disk cache storing web resource payloads and HTTP validators.
#[derive(Clone)]
pub struct DiskWebResourceCache {
    options: Arc<DiskCacheOptions>,
    index: Arc<Mutex<DiskIndex>>,
}

impl DiskWebResourceCache {
    /// Creates a disk cache configured by `options`. The cache directory is created lazily.
    pub fn new(options: DiskCacheOptions) -> Self {
        Self { options: Arc::new(options), index: Arc::new(Mutex::new(DiskIndex::new())) }
    }

    fn key_for(uri: &str) -> String {
        sha256_hex(uri.as_bytes())
    }

    fn path_for(&self, key: &str) -> PathBuf {
        self.options.directory.join(format!("{key}.fwr"))
    }

    fn ensure_indexed(&self, idx: &mut DiskIndex) {
        if idx.initialized {
            return;
        }
        idx.initialized = true;
        let Ok(read_dir) = fs::read_dir(&self.options.directory) else {
            return;
        };
        let now = now_unix_secs();
        let max_age_secs = self.options.max_age.as_secs();
        for entry in read_dir.flatten() {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) != Some("fwr") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(meta) = entry.metadata() else { continue };
            let modified_secs = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if now.saturating_sub(modified_secs) >= max_age_secs {
                let _ = fs::remove_file(&path);
                continue;
            }
            let bytes = meta.len() as usize;
            idx.total_bytes = idx.total_bytes.saturating_add(bytes);
            idx.entries.insert(stem.to_owned(), DiskEntryMeta { path, bytes, modified_secs });
        }
        self.enforce_quota_locked(idx, self.options.max_bytes);
    }

    fn enforce_quota_locked(&self, idx: &mut DiskIndex, target_bytes: usize) {
        if idx.total_bytes <= target_bytes {
            return;
        }
        let mut ordered: Vec<(String, u64)> = idx
            .entries
            .iter()
            .map(|(k, m)| (k.clone(), m.modified_secs))
            .collect();
        ordered.sort_by_key(|(_, ts)| *ts);
        for (key, _) in ordered {
            if idx.total_bytes <= target_bytes {
                break;
            }
            if let Some(meta) = idx.entries.remove(&key) {
                let _ = fs::remove_file(&meta.path);
                idx.total_bytes = idx.total_bytes.saturating_sub(meta.bytes);
            }
        }
    }

    /// Reads a fresh cached payload for `uri`, returning `None` if absent or expired.
    pub fn get(&self, uri: &str, max_size: usize) -> Option<WebResourcePayload> {
        let key = Self::key_for(uri);
        let path = {
            let mut idx = self.index.lock().unwrap_or_else(|e| e.into_inner());
            self.ensure_indexed(&mut idx);
            let now = now_unix_secs();
            let expired = idx
                .entries
                .get(&key)
                .map(|m| now.saturating_sub(m.modified_secs) >= self.options.max_age.as_secs())?;
            if expired {
                if let Some(meta) = idx.entries.remove(&key) {
                    let _ = fs::remove_file(&meta.path);
                    idx.total_bytes = idx.total_bytes.saturating_sub(meta.bytes);
                }
                return None;
            }
            let meta = idx.entries.get_mut(&key)?;
            meta.modified_secs = now;
            meta.path.clone()
        };
        let bytes = fs::read(&path).ok()?;
        decode_entry(&bytes, uri, max_size)
    }

    /// Atomically persists a cacheable `payload` to disk and enforces the configured disk quota.
    pub fn put(&self, uri: &str, payload: &WebResourcePayload) {
        if !payload.is_cacheable()
            || self.options.max_bytes == 0
            || payload.len() > self.options.max_entry_bytes
            || payload.len() > self.options.max_bytes
        {
            return;
        }
        if fs::create_dir_all(&self.options.directory).is_err() {
            return;
        }
        let encoded = encode_entry(payload);
        if encoded.len() > self.options.max_bytes {
            return;
        }
        let key = Self::key_for(uri);
        let final_path = self.path_for(&key);
        let tmp_path = self.options.directory.join(format!("{key}.{}.tmp", std::process::id()));
        let write_ok = fs::File::create(&tmp_path)
            .and_then(|mut f| f.write_all(&encoded).and_then(|_| f.flush()))
            .and_then(|_| fs::rename(&tmp_path, &final_path));
        if write_ok.is_err() {
            let _ = fs::remove_file(&tmp_path);
            return;
        }
        let mut idx = self.index.lock().unwrap_or_else(|e| e.into_inner());
        self.ensure_indexed(&mut idx);
        if let Some(prev) = idx.entries.remove(&key) {
            idx.total_bytes = idx.total_bytes.saturating_sub(prev.bytes);
        }
        let bytes = encoded.len();
        idx.total_bytes = idx.total_bytes.saturating_add(bytes);
        idx.entries.insert(
            key,
            DiskEntryMeta { path: final_path, bytes, modified_secs: now_unix_secs() },
        );
        self.enforce_quota_locked(&mut idx, self.options.max_bytes);
    }

    /// Removes expired entries and trims disk usage under memory/storage pressure.
    pub fn trim_memory(&self, level: MemoryTrimLevel) {
        let mut idx = self.index.lock().unwrap_or_else(|e| e.into_inner());
        if !idx.initialized {
            return;
        }
        let now = now_unix_secs();
        let max_age_secs = self.options.max_age.as_secs();
        let expired: Vec<String> = idx
            .entries
            .iter()
            .filter_map(|(k, m)| (now.saturating_sub(m.modified_secs) >= max_age_secs).then_some(k.clone()))
            .collect();
        for key in expired {
            if let Some(meta) = idx.entries.remove(&key) {
                let _ = fs::remove_file(&meta.path);
                idx.total_bytes = idx.total_bytes.saturating_sub(meta.bytes);
            }
        }
        if matches!(level, MemoryTrimLevel::Background | MemoryTrimLevel::Critical) {
            let target = match level {
                MemoryTrimLevel::Background => (self.options.max_bytes * 3) / 4,
                MemoryTrimLevel::Critical => self.options.max_bytes / 2,
                MemoryTrimLevel::Idle => self.options.max_bytes,
            };
            self.enforce_quota_locked(&mut idx, target);
        }
    }

    /// Clears every cached entry from disk and resets the in-memory index.
    pub fn clear(&self) {
        let mut idx = self.index.lock().unwrap_or_else(|e| e.into_inner());
        self.ensure_indexed(&mut idx);
        for (_, meta) in idx.entries.drain() {
            let _ = fs::remove_file(&meta.path);
        }
        idx.total_bytes = 0;
    }

    /// Returns `(entry_count, total_bytes)` currently tracked on disk.
    pub fn stats(&self) -> (usize, usize) {
        let mut idx = self.index.lock().unwrap_or_else(|e| e.into_inner());
        self.ensure_indexed(&mut idx);
        (idx.entries.len(), idx.total_bytes)
    }
}

/// Decorates an inner [`IWebResourceProvider`] with a persistent [`DiskWebResourceCache`].
///
/// Honors [`ResourceCacheMode::NoStore`] and [`ResourceCacheMode::Reload`], and reads/writes disk
/// off the UI thread so large cached entries never stutter frames.
pub struct DiskCachedResourceProvider {
    inner: Rc<dyn IWebResourceProvider>,
    cache: DiskWebResourceCache,
}

impl DiskCachedResourceProvider {
    /// Wraps `inner` with persistent disk caching backed by `cache`.
    pub fn new(inner: Rc<dyn IWebResourceProvider>, cache: DiskWebResourceCache) -> Self {
        Self { inner, cache }
    }
}

impl IWebResourceProvider for DiskCachedResourceProvider {
    fn order(&self) -> i32 {
        self.inner.order()
    }

    fn can_handle(&self, request: &WebResourceRequest) -> bool {
        self.inner.can_handle(request)
    }

    fn fetch(
        &self,
        request: &WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<Option<WebResourcePayload>, WebResourceError>> {
        let inner = Rc::clone(&self.inner);
        let cache = self.cache.clone();
        let req = request.clone();
        let token = cancellation_token.clone();
        let uri = req.resolved_uri_string();
        let max_size = req
            .max_size
            .unwrap_or(ferroui_base::platform::web_resources::DEFAULT_MAX_RESOURCE_BYTES);
        Box::pin(async move {
            if token.is_cancelled() {
                return Err(WebResourceError::Canceled);
            }
            // Read disk cache when Default (and no custom headers that could alter auth/content).
            let allow_disk_read = req.cache_mode == ResourceCacheMode::Default && req.headers.is_empty();
            if allow_disk_read {
                let cache_read = cache.clone();
                let uri_read = uri.clone();
                let (tx, rx) = ferroui_system::task::oneshot::channel();
                let _ = std::thread::Builder::new().name("ferroui-disk-cache".to_string()).spawn(move || {
                    let _ = tx.send(cache_read.get(&uri_read, max_size));
                });
                if let Ok(Some(hit)) = rx.await {
                    return Ok(Some(hit));
                }
                if token.is_cancelled() {
                    return Err(WebResourceError::Canceled);
                }
            }

            let fetched = inner.fetch(&req, &token).await?;
            if let Some(ref payload) = fetched {
                if req.cache_mode != ResourceCacheMode::NoStore && req.headers.is_empty() && payload.is_cacheable() {
                    let cache_write = cache.clone();
                    let uri_write = uri;
                    let payload_write = payload.clone();
                    let _ = std::thread::Builder::new().name("ferroui-disk-cache".to_string()).spawn(move || {
                        cache_write.put(&uri_write, &payload_write);
                    });
                }
            }
            Ok(fetched)
        })
    }

    fn trim_memory(&self, level: MemoryTrimLevel) {
        self.cache.trim_memory(level);
        self.inner.trim_memory(level);
    }
}
