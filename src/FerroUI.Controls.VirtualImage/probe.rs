//! Format header probing (magic bytes, MIME content types, extensions) and RFC 2397 `data:` URI parsing.

use crate::types::ImageLoadError;

/// Maximum header bytes examined during format detection.
pub const PROBE_HEADER_BYTES: usize = 512;

/// Carries leading header bytes, MIME content type, file extension, and explicit format hint
/// for format decoder resolution.
#[derive(Clone, Debug)]
pub struct ImageFormatProbe<'a> {
    source: &'a str,
    header: &'a [u8],
    content_type: Option<&'a str>,
    file_extension: Option<&'a str>,
    format_hint: Option<&'a str>,
}

impl<'a> ImageFormatProbe<'a> {
    /// Creates a new format probe over a payload slice (clamped to [`PROBE_HEADER_BYTES`]).
    pub fn new(
        source: &'a str,
        payload: &'a [u8],
        content_type: Option<&'a str>,
        file_extension: Option<&'a str>,
        format_hint: Option<&'a str>,
    ) -> Self {
        let len = payload.len().min(PROBE_HEADER_BYTES);
        Self {
            source,
            header: &payload[..len],
            content_type,
            file_extension,
            format_hint,
        }
    }

    /// Original source identifier.
    pub fn source(&self) -> &'a str {
        self.source
    }

    /// Leading bytes of the payload (up to [`PROBE_HEADER_BYTES`]).
    pub fn header(&self) -> &'a [u8] {
        self.header
    }

    /// Optional MIME media type reported by the source provider.
    pub fn content_type(&self) -> Option<&'a str> {
        self.content_type
    }

    /// Optional file extension (including leading `.`).
    pub fn file_extension(&self) -> Option<&'a str> {
        self.file_extension
    }

    /// Optional caller-supplied format hint.
    pub fn format_hint(&self) -> Option<&'a str> {
        self.format_hint
    }

    /// Returns `true` if either `file_extension` or `format_hint` matches `extension_with_dot` (ASCII case-insensitive).
    pub fn has_extension(&self, extension_with_dot: &str) -> bool {
        if self.file_extension.is_some_and(|e| e.eq_ignore_ascii_case(extension_with_dot)) {
            return true;
        }
        self.format_hint
            .map(str::trim)
            .is_some_and(|h| !h.is_empty() && h.eq_ignore_ascii_case(extension_with_dot))
    }

    /// Returns `true` if either `content_type` or `format_hint` matches `media_type` (ASCII case-insensitive).
    pub fn has_content_type(&self, media_type: &str) -> bool {
        if self.content_type.is_some_and(|c| c.eq_ignore_ascii_case(media_type)) {
            return true;
        }
        self.format_hint
            .map(str::trim)
            .is_some_and(|h| !h.is_empty() && h.eq_ignore_ascii_case(media_type))
    }

    /// Detects WebP by MIME, extension, or `RIFF....WEBP` magic bytes.
    pub fn is_webp(&self) -> bool {
        if self.has_content_type("image/webp") || self.has_extension(".webp") {
            return true;
        }
        let h = self.header;
        h.len() >= 12 && &h[0..4] == b"RIFF" && &h[8..12] == b"WEBP"
    }

    /// Detects PNG by MIME, extension, or 8-byte PNG signature.
    pub fn is_png(&self) -> bool {
        if self.has_content_type("image/png") || self.has_extension(".png") {
            return true;
        }
        let h = self.header;
        h.len() >= 8 && h[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]
    }

    /// Detects JPEG by MIME, extension, or `FF D8 FF` SOI magic bytes.
    pub fn is_jpeg(&self) -> bool {
        if self.has_content_type("image/jpeg")
            || self.has_extension(".jpg")
            || self.has_extension(".jpeg")
        {
            return true;
        }
        let h = self.header;
        h.len() >= 3 && h[0] == 0xFF && h[1] == 0xD8 && h[2] == 0xFF
    }

    /// Detects GIF by MIME, extension, or `GIF87a` / `GIF89a` magic bytes.
    pub fn is_gif(&self) -> bool {
        if self.has_content_type("image/gif") || self.has_extension(".gif") {
            return true;
        }
        let h = self.header;
        h.len() >= 6 && (&h[0..6] == b"GIF87a" || &h[0..6] == b"GIF89a")
    }

    /// Detects BMP by MIME, extension, or `BM` magic bytes.
    pub fn is_bmp(&self) -> bool {
        if self.has_content_type("image/bmp") || self.has_extension(".bmp") {
            return true;
        }
        let h = self.header;
        h.len() >= 2 && &h[0..2] == b"BM"
    }

    /// Detects ICO/CUR by MIME, extension, or ICO header bytes.
    pub fn is_ico(&self) -> bool {
        if self.has_content_type("image/x-icon")
            || self.has_content_type("image/vnd.microsoft.icon")
            || self.has_extension(".ico")
        {
            return true;
        }
        let h = self.header;
        h.len() >= 4 && h[0] == 0x00 && h[1] == 0x00 && (h[2] == 0x01 || h[2] == 0x02) && h[3] == 0x00
    }

    /// Detects SVG by MIME, extension, or XML/SVG leading markup (skipping UTF-8 BOM and whitespace).
    pub fn is_svg(&self) -> bool {
        if self.has_content_type("image/svg+xml") || self.has_extension(".svg") {
            return true;
        }
        let h = self.header;
        if h.len() < 4 {
            return false;
        }
        let mut offset = 0usize;
        if h.len() >= 3 && h[0] == 0xEF && h[1] == 0xBB && h[2] == 0xBF {
            offset = 3;
        }
        while offset < h.len() && matches!(h[offset], b' ' | b'\t' | b'\r' | b'\n') {
            offset += 1;
        }
        if offset >= h.len() || h[offset] != b'<' {
            return false;
        }
        let preview = String::from_utf8_lossy(&h[offset..]);
        let lower = preview.to_ascii_lowercase();
        lower.starts_with("<svg")
            || (lower.starts_with("<?xml") && lower.contains("<svg"))
            || lower.starts_with("<!doctype svg")
    }

    /// Returns the canonical format identifier if recognized.
    pub fn detect_known_format_id(&self) -> Option<&'static str> {
        if self.is_webp() {
            return Some("webp");
        }
        if self.is_png() {
            return Some("png");
        }
        if self.is_jpeg() {
            return Some("jpeg");
        }
        if self.is_gif() {
            return Some("gif");
        }
        if self.is_bmp() {
            return Some("bmp");
        }
        if self.is_ico() {
            return Some("ico");
        }
        if self.is_svg() {
            return Some("svg");
        }
        None
    }
}

/// Extracts a lowercase file extension (including leading `.`) from a URI or path, stripping
/// query strings and fragments.
pub fn extract_extension(source: &str) -> Option<String> {
    let trimmed = source.trim();
    if trimmed.is_empty() || trimmed.len() >= 5 && trimmed[..5].eq_ignore_ascii_case("data:") {
        return None;
    }
    let path_part = if let Ok(url) = url::Url::parse(trimmed) {
        url.path().to_owned()
    } else {
        trimmed.split(['?', '#']).next().unwrap_or(trimmed).to_owned()
    };
    let file_name = path_part.rsplit(['/', '\\']).next()?;
    let dot = file_name.rfind('.')?;
    if dot == 0 || dot + 1 >= file_name.len() {
        return None;
    }
    Some(file_name[dot..].to_ascii_lowercase())
}

/// Parsed payload from an RFC 2397 `data:` URI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedDataUri {
    /// Decoded payload bytes.
    pub bytes: Vec<u8>,
    /// Optional MIME media type (without parameters or `;base64`).
    pub media_type: Option<String>,
}

/// Parses an RFC 2397 `data:` URI (base64 or percent-encoded UTF-8) bounded by `max_size` bytes.
pub fn parse_data_uri(source: &str, max_size: usize) -> Result<Option<ParsedDataUri>, ImageLoadError> {
    if source.len() < 5 || !source[..5].eq_ignore_ascii_case("data:") {
        return Ok(None);
    }
    let body = &source[5..];
    let Some((header, payload)) = body.split_once(',') else {
        return Err(ImageLoadError::Decode("data URI is missing ',' separator".into()));
    };

    let is_base64 = header.len() >= 7 && header[header.len() - 7..].eq_ignore_ascii_case(";base64");
    let raw_media = if is_base64 { &header[..header.len() - 7] } else { header };
    let media_part = raw_media.split(';').next().unwrap_or("").trim();
    let media_type = if media_part.is_empty() {
        None
    } else {
        Some(media_part.to_owned())
    };

    let bytes = if is_base64 {
        decode_base64(payload, max_size)?
    } else {
        decode_percent(payload, max_size)?
    };
    Ok(Some(ParsedDataUri { bytes, media_type }))
}

#[inline]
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

fn decode_base64(text: &str, max_size: usize) -> Result<Vec<u8>, ImageLoadError> {
    let mut output = Vec::with_capacity((text.len() / 4 * 3).min(max_size));
    let (mut bits, mut count) = (0u32, 0u32);
    for byte in text.bytes() {
        if byte == b'=' {
            break;
        }
        if byte.is_ascii_whitespace() {
            continue;
        }
        let val = base64_value(byte)
            .ok_or_else(|| ImageLoadError::Decode("invalid base64 character in data URI".into()))?;
        bits = (bits << 6) | u32::from(val);
        count += 6;
        if count >= 8 {
            count -= 8;
            if output.len() >= max_size {
                return Err(ImageLoadError::SizeLimitExceeded { limit: max_size });
            }
            output.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    Ok(output)
}

fn decode_percent(text: &str, max_size: usize) -> Result<Vec<u8>, ImageLoadError> {
    let bytes = text.as_bytes();
    let mut output = Vec::with_capacity(bytes.len().min(max_size));
    let mut idx = 0;
    while idx < bytes.len() {
        let mut byte = bytes[idx];
        if byte == b'%' {
            let hex = text
                .get(idx + 1..idx + 3)
                .and_then(|s| u8::from_str_radix(s, 16).ok())
                .ok_or_else(|| ImageLoadError::Decode("invalid percent escape in data URI".into()))?;
            byte = hex;
            idx += 2;
        }
        if output.len() >= max_size {
            return Err(ImageLoadError::SizeLimitExceeded { limit: max_size });
        }
        output.push(byte);
        idx += 1;
    }
    Ok(output)
}

/// Peeks intrinsic `(width, height)` pixel dimensions from common raster headers (PNG, GIF, BMP,
/// JPEG SOF, and WebP VP8/VP8L/VP8X) without decoding pixel buffers.
///
/// Returns `None` if the header is incomplete or the format is unrecognized.
pub fn probe_raster_dimensions(bytes: &[u8]) -> Option<(i32, i32)> {
    // PNG: 8-byte signature + 4-byte length + "IHDR" + u32 BE width + u32 BE height.
    if bytes.len() >= 24
        && bytes[0..8] == [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]
        && &bytes[12..16] == b"IHDR"
    {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return positive_i32_pair(w, h);
    }

    // GIF87a / GIF89a: u16 LE width + u16 LE height at bytes 6..10.
    if bytes.len() >= 10 && (&bytes[0..6] == b"GIF87a" || &bytes[0..6] == b"GIF89a") {
        let w = u32::from(u16::from_le_bytes([bytes[6], bytes[7]]));
        let h = u32::from(u16::from_le_bytes([bytes[8], bytes[9]]));
        return positive_i32_pair(w, h);
    }

    // BMP: "BM" + 14-byte file header + DIB header (>= 40 bytes -> i32 LE width/height at 18..26).
    if bytes.len() >= 26 && &bytes[0..2] == b"BM" {
        let dib_size = u32::from_le_bytes([bytes[14], bytes[15], bytes[16], bytes[17]]);
        if dib_size >= 40 {
            let w = i32::from_le_bytes([bytes[18], bytes[19], bytes[20], bytes[21]]);
            let h = i32::from_le_bytes([bytes[22], bytes[23], bytes[24], bytes[25]]).saturating_abs();
            if w > 0 && h > 0 {
                return Some((w, h));
            }
        }
    }

    // WebP: RIFF....WEBP + VP8X / VP8L / VP8 chunk.
    if bytes.len() >= 30 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        match &bytes[12..16] {
            b"VP8X" => {
                let w = 1 + (u32::from(bytes[24]) | (u32::from(bytes[25]) << 8) | (u32::from(bytes[26]) << 16));
                let h = 1 + (u32::from(bytes[27]) | (u32::from(bytes[28]) << 8) | (u32::from(bytes[29]) << 16));
                return positive_i32_pair(w, h);
            }
            b"VP8L" if bytes[20] == 0x2F => {
                let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
                let w = (bits & 0x3FFF) + 1;
                let h = ((bits >> 14) & 0x3FFF) + 1;
                return positive_i32_pair(w, h);
            }
            b"VP8 " if bytes[23] == 0x9D && bytes[24] == 0x01 && bytes[25] == 0x2A => {
                let w = u32::from(u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3FFF);
                let h = u32::from(u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3FFF);
                return positive_i32_pair(w, h);
            }
            _ => {}
        }
    }

    // JPEG: scan marker segments for SOF0..SOF3 / SOF5..SOF7 / SOF9..SOF11 / SOF13..SOF15.
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 3 < bytes.len() {
            if bytes[i] != 0xFF {
                break;
            }
            while i < bytes.len() && bytes[i] == 0xFF {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let marker = bytes[i];
            i += 1;
            if marker == 0xD9 || marker == 0xDA {
                break;
            }
            if (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
                continue;
            }
            if i + 1 >= bytes.len() {
                break;
            }
            let seg_len = u16::from_be_bytes([bytes[i], bytes[i + 1]]) as usize;
            if seg_len < 2 || i + seg_len > bytes.len() {
                break;
            }
            let is_sof = matches!(
                marker,
                0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
            );
            if is_sof && seg_len >= 7 && i + 7 <= bytes.len() {
                let h = u32::from(u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]));
                let w = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
                return positive_i32_pair(w, h);
            }
            i += seg_len;
        }
    }

    None
}

#[inline]
fn positive_i32_pair(w: u32, h: u32) -> Option<(i32, i32)> {
    let wi = i32::try_from(w).ok()?;
    let hi = i32::try_from(h).ok()?;
    (wi > 0 && hi > 0).then_some((wi, hi))
}
