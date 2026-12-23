//! Built-in zero-dependency resource providers (`data:`, `ferres:`/`resm:`, and `file:`) and
//! bounded reading helpers shared across FerroUI crates.

use super::contract::{IWebResourceProvider, WebResourceFuture};
use super::types::{
    WebResourceError, WebResourcePayload, WebResourceRequest, DEFAULT_MAX_RESOURCE_BYTES,
};
use crate::platform::IAssetLoader;
use crate::{FerroLocator, LocatorExtensions};
use ferroui_system::threading::CancellationToken;
#[cfg(not(target_family = "wasm"))]
use std::future::Future;
use std::io::Read;

/// Reads from `reader` into a `Vec<u8>`, failing with [`WebResourceError::SizeLimitExceeded`] if
/// more than `max_size` bytes are produced.
pub fn read_limited(reader: impl Read, max_size: usize) -> Result<Vec<u8>, WebResourceError> {
    let mut output = Vec::new();
    let limit = (max_size as u64).saturating_add(1);
    reader
        .take(limit)
        .read_to_end(&mut output)
        .map_err(|err| WebResourceError::Io(err.to_string()))?;
    if output.len() > max_size {
        return Err(WebResourceError::SizeLimitExceeded { limit: max_size });
    }
    Ok(output)
}

/// Reads from `reader` in chunks while checking `cancellation_token` between reads and enforcing
/// `max_size`.
pub fn read_limited_cancellable(
    mut reader: impl Read,
    max_size: usize,
    cancellation_token: &CancellationToken,
) -> Result<Vec<u8>, WebResourceError> {
    let mut output = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        if cancellation_token.is_cancelled() {
            return Err(WebResourceError::Canceled);
        }
        let read = reader.read(&mut chunk).map_err(|err| WebResourceError::Io(err.to_string()))?;
        if read == 0 {
            break;
        }
        if output.len().saturating_add(read) > max_size {
            return Err(WebResourceError::SizeLimitExceeded { limit: max_size });
        }
        output.extend_from_slice(&chunk[..read]);
    }
    Ok(output)
}

fn base64_value(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    }
}

fn decode_base64(text: &str, max_size: usize) -> Result<Vec<u8>, WebResourceError> {
    let invalid = || WebResourceError::InvalidUri("invalid base64 in data URI".into());
    let mut output = Vec::with_capacity((text.len() / 4 * 3).min(max_size));
    let (mut bits, mut count) = (0u32, 0u32);
    for byte in text.bytes() {
        if byte == b'=' {
            break;
        }
        if byte.is_ascii_whitespace() {
            continue;
        }
        bits = (bits << 6) | base64_value(byte).ok_or_else(invalid)? as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            if output.len() >= max_size {
                return Err(WebResourceError::SizeLimitExceeded { limit: max_size });
            }
            output.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Ok(output)
}

fn decode_percent(text: &str, max_size: usize) -> Result<Vec<u8>, WebResourceError> {
    let bytes = text.as_bytes();
    let mut output = Vec::with_capacity(bytes.len().min(max_size));
    let mut index = 0;
    while index < bytes.len() {
        let mut byte = bytes[index];
        if byte == b'%' {
            let hex = text.get(index + 1..index + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok());
            byte = hex.ok_or_else(|| WebResourceError::InvalidUri("invalid percent-escape in data URI".into()))?;
            index += 2;
        }
        if output.len() >= max_size {
            return Err(WebResourceError::SizeLimitExceeded { limit: max_size });
        }
        output.push(byte);
        index += 1;
    }
    Ok(output)
}

/// Decodes an RFC 2397 `data:` URI into `(bytes, media_type)` bounded strictly by `max_size`.
pub fn decode_data_uri(uri: &str, max_size: usize) -> Result<(Vec<u8>, Option<String>), WebResourceError> {
    let trimmed = uri.trim();
    let body = trimmed
        .get(5..)
        .filter(|_| trimmed.len() >= 5 && trimmed[..5].eq_ignore_ascii_case("data:"))
        .ok_or_else(|| WebResourceError::InvalidUri("not a data URI".into()))?;
    let (header, payload) = body
        .split_once(',')
        .ok_or_else(|| WebResourceError::InvalidUri("data URI missing comma separator".into()))?;
    let is_base64 = header
        .rsplit(';')
        .next()
        .is_some_and(|part| part.trim().eq_ignore_ascii_case("base64"));
    let media_type = header
        .split(';')
        .next()
        .map(str::trim)
        .filter(|m| !m.is_empty() && !m.eq_ignore_ascii_case("base64"))
        .map(str::to_owned);
    let bytes = if is_base64 {
        decode_base64(payload, max_size)?
    } else {
        decode_percent(payload, max_size)?
    };
    Ok((bytes, media_type))
}

/// Built-in provider (order `50`) for inline RFC 2397 `data:` URIs.
#[derive(Clone, Copy, Debug)]
pub struct DataUriResourceProvider {
    default_max_size: usize,
}

impl Default for DataUriResourceProvider {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_RESOURCE_BYTES)
    }
}

impl DataUriResourceProvider {
    /// Creates a `data:` URI provider with a fallback size limit when `request.max_size` is unset.
    pub fn new(default_max_size: usize) -> Self {
        Self { default_max_size: default_max_size.max(1) }
    }
}

impl IWebResourceProvider for DataUriResourceProvider {
    fn order(&self) -> i32 {
        50
    }

    fn can_handle(&self, request: &WebResourceRequest) -> bool {
        let raw = request.raw_uri().trim();
        raw.len() >= 5 && raw[..5].eq_ignore_ascii_case("data:")
    }

    fn fetch(
        &self,
        request: &WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<Option<WebResourcePayload>, WebResourceError>> {
        let raw = request.raw_uri().trim().to_owned();
        let max_size = request.max_size.unwrap_or(self.default_max_size);
        let token = cancellation_token.clone();
        Box::pin(async move {
            if token.is_cancelled() {
                return Err(WebResourceError::Canceled);
            }
            if raw.len() < 5 || !raw[..5].eq_ignore_ascii_case("data:") {
                return Ok(None);
            }
            let (bytes, media_type) = decode_data_uri(&raw, max_size)?;
            Ok(Some(WebResourcePayload::new(bytes, raw, media_type, false)))
        })
    }
}

/// Built-in provider (order `100`) for embedded FerroUI application assets (`ferres:` and `resm:`)
/// via the registered [`IAssetLoader`].
#[derive(Clone, Copy, Debug)]
pub struct EmbeddedAssetResourceProvider {
    default_max_size: usize,
}

impl Default for EmbeddedAssetResourceProvider {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_RESOURCE_BYTES)
    }
}

impl EmbeddedAssetResourceProvider {
    /// Creates an embedded asset provider with a fallback size limit.
    pub fn new(default_max_size: usize) -> Self {
        Self { default_max_size: default_max_size.max(1) }
    }

    fn is_embedded_scheme(scheme: &str) -> bool {
        scheme.eq_ignore_ascii_case(crate::platform::ASSET_SCHEME) || scheme.eq_ignore_ascii_case("resm")
    }
}

impl IWebResourceProvider for EmbeddedAssetResourceProvider {
    fn order(&self) -> i32 {
        100
    }

    fn can_handle(&self, request: &WebResourceRequest) -> bool {
        if let Some(scheme) = request.scheme() {
            return Self::is_embedded_scheme(&scheme);
        }
        // Relative URI without a base URI can still match via an explicit asset loader if present
        // only when it has a base URI; otherwise let browser/custom providers handle relative URLs.
        false
    }

    fn fetch(
        &self,
        request: &WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<Option<WebResourcePayload>, WebResourceError>> {
        let uri = request.uri.clone();
        let base_uri = request.base_uri.clone();
        let resolved = request.resolved_uri_string();
        let handles = self.can_handle(request);
        let max_size = request.max_size.unwrap_or(self.default_max_size);
        let token = cancellation_token.clone();
        Box::pin(async move {
            if token.is_cancelled() {
                return Err(WebResourceError::Canceled);
            }
            if !handles {
                return Ok(None);
            }
            let Some(loader) = FerroLocator::current().get_service::<dyn IAssetLoader>() else {
                return Err(WebResourceError::NotFound(resolved));
            };
            let stream = loader.open(&uri, base_uri.as_ref()).map_err(|err| {
                if err.kind() == std::io::ErrorKind::NotFound {
                    WebResourceError::NotFound(resolved.clone())
                } else {
                    WebResourceError::Io(err.to_string())
                }
            })?;
            let bytes = read_limited(stream, max_size)?;
            Ok(Some(WebResourcePayload::new(bytes, resolved, None, false)))
        })
    }
}

/// Built-in provider (order `200`) for local `file://` URIs, reading files asynchronously off the
/// UI thread on native platforms.
#[derive(Clone, Copy, Debug)]
pub struct LocalFileResourceProvider {
    default_max_size: usize,
}

impl Default for LocalFileResourceProvider {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_RESOURCE_BYTES)
    }
}

impl LocalFileResourceProvider {
    /// Creates a local `file:` provider with a fallback size limit.
    pub fn new(default_max_size: usize) -> Self {
        Self { default_max_size: default_max_size.max(1) }
    }

    #[cfg(any(unix, windows, target_os = "redox", target_os = "wasi", target_os = "hermit"))]
    fn resolve_file_path(request: &WebResourceRequest) -> Option<std::path::PathBuf> {
        let url = request.resolved_url()?;
        if !url.scheme().eq_ignore_ascii_case("file") {
            return None;
        }
        url.to_file_path().ok()
    }

    #[cfg(not(any(unix, windows, target_os = "redox", target_os = "wasi", target_os = "hermit")))]
    fn resolve_file_path(_request: &WebResourceRequest) -> Option<std::path::PathBuf> {
        None
    }
}

impl IWebResourceProvider for LocalFileResourceProvider {
    fn order(&self) -> i32 {
        200
    }

    fn can_handle(&self, request: &WebResourceRequest) -> bool {
        Self::resolve_file_path(request).is_some()
    }

    fn fetch(
        &self,
        request: &WebResourceRequest,
        cancellation_token: &CancellationToken,
    ) -> WebResourceFuture<Result<Option<WebResourcePayload>, WebResourceError>> {
        let path = Self::resolve_file_path(request);
        let resolved = request.resolved_uri_string();
        let max_size = request.max_size.unwrap_or(self.default_max_size);
        let token = cancellation_token.clone();
        Box::pin(async move {
            if token.is_cancelled() {
                return Err(WebResourceError::Canceled);
            }
            let Some(path) = path else {
                return Ok(None);
            };
            #[cfg(not(target_family = "wasm"))]
            {
                let work_token = token.clone();
                let resolved_for_err = resolved.clone();
                let (tx, rx) = ferroui_system::task::oneshot::channel();
                let spawned = std::thread::Builder::new().name("ferroui-file-res".into()).spawn(move || {
                    let result = (|| {
                        if work_token.is_cancelled() {
                            return Err(WebResourceError::Canceled);
                        }
                        let file = std::fs::File::open(&path).map_err(|err| match err.kind() {
                            std::io::ErrorKind::NotFound => WebResourceError::NotFound(resolved_for_err),
                            std::io::ErrorKind::PermissionDenied => WebResourceError::Forbidden(err.to_string()),
                            _ => WebResourceError::Io(err.to_string()),
                        })?;
                        read_limited_cancellable(file, max_size, &work_token)
                    })();
                    let _ = tx.send(result);
                });
                if let Err(err) = spawned {
                    return Err(WebResourceError::Io(err.to_string()));
                }
                let mut rx = Box::pin(rx);
                let mut cancelled = Box::pin(token.cancelled());
                let bytes = std::future::poll_fn(|cx| {
                    if token.is_cancelled() {
                        return std::task::Poll::Ready(Err(WebResourceError::Canceled));
                    }
                    if let std::task::Poll::Ready(res) = rx.as_mut().poll(cx) {
                        return std::task::Poll::Ready(match res {
                            Ok(inner) => inner,
                            Err(_) => Err(WebResourceError::Canceled),
                        });
                    }
                    if cancelled.as_mut().poll(cx).is_ready() {
                        return std::task::Poll::Ready(Err(WebResourceError::Canceled));
                    }
                    std::task::Poll::Pending
                })
                .await?;
                Ok(Some(WebResourcePayload::new(bytes, resolved, None, false)))
            }
            #[cfg(target_family = "wasm")]
            {
                let _ = (path, max_size, resolved);
                Ok(None)
            }
        })
    }
}
