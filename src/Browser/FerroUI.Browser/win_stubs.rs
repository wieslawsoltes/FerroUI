use ferroui_windowing_contracts::platform::{IPlatformIconLoader, IWindowIconImpl};
use std::io;
use std::rc::Rc;

/// The legacy stub icon loader kept for backward compatibility.
#[derive(Default)]
pub struct IconLoaderStub;

struct IconStub;

impl IWindowIconImpl for IconStub {
    fn save(&self, _output_stream: &mut dyn io::Write) -> io::Result<()> {
        Ok(())
    }
}

impl IPlatformIconLoader for IconLoaderStub {
    fn load_icon_from_file(&self, _file_name: &str) -> io::Result<Rc<dyn IWindowIconImpl>> {
        Ok(Rc::new(IconStub))
    }

    fn load_icon_from_stream(&self, _stream: &mut dyn io::Read) -> io::Result<Rc<dyn IWindowIconImpl>> {
        Ok(Rc::new(IconStub))
    }

    fn load_icon_from_bitmap(&self, _bitmap: std::sync::Arc<ferroui_rendering_contracts::platform::SharedBitmapImpl>) -> Rc<dyn IWindowIconImpl> {
        Rc::new(IconStub)
    }
}

/// Browser icon implementation that retains icon image bytes so `Window::set_icon`
/// can set a `<link rel="icon">` data URL on both the main document and child popup windows.
pub struct BrowserWindowIcon {
    bytes: Vec<u8>,
}

impl BrowserWindowIcon {
    pub fn from_bytes(bytes: Vec<u8>) -> Self {
        Self { bytes }
    }

    /// Encodes the stored bytes as a browser `data:` URL suitable for `<link rel="icon">`,
    /// returning `None` when empty.
    pub fn to_data_url(&self) -> Option<String> {
        icon_bytes_to_data_url(&self.bytes)
    }
}

impl IWindowIconImpl for BrowserWindowIcon {
    fn save(&self, output_stream: &mut dyn io::Write) -> io::Result<()> {
        output_stream.write_all(&self.bytes)
    }
}

/// Loads window icons for the browser platform, retaining raw bytes for favicon mirroring.
#[derive(Default)]
pub struct BrowserIconLoader;

impl IPlatformIconLoader for BrowserIconLoader {
    fn load_icon_from_file(&self, file_name: &str) -> io::Result<Rc<dyn IWindowIconImpl>> {
        let bytes = std::fs::read(file_name).unwrap_or_default();
        Ok(Rc::new(BrowserWindowIcon::from_bytes(bytes)))
    }

    fn load_icon_from_stream(&self, stream: &mut dyn io::Read) -> io::Result<Rc<dyn IWindowIconImpl>> {
        let mut bytes = Vec::new();
        stream.read_to_end(&mut bytes)?;
        Ok(Rc::new(BrowserWindowIcon::from_bytes(bytes)))
    }

    fn load_icon_from_bitmap(&self, _bitmap: std::sync::Arc<ferroui_rendering_contracts::platform::SharedBitmapImpl>) -> Rc<dyn IWindowIconImpl> {
        Ok::<_, io::Error>(Rc::new(BrowserWindowIcon::from_bytes(Vec::new()))).unwrap()
    }
}

/// Converts raw icon bytes (`IWindowIconImpl::save`) into a `data:image/...;base64,...` URL.
pub(crate) fn icon_bytes_to_data_url(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }
    let mime = if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        "image/png"
    } else if bytes.starts_with(&[0x00, 0x00, 0x01, 0x00]) {
        "image/x-icon"
    } else if bytes.starts_with(b"<svg") || bytes.starts_with(b"<?xml") {
        "image/svg+xml"
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        "image/jpeg"
    } else if bytes.starts_with(b"RIFF") && bytes.len() >= 12 && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/png"
    };
    Some(format!("data:{mime};base64,{}", encode_base64(bytes)))
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((n >> 12) & 0x3F) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((n >> 6) & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(n & 0x3F) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_source_gives_an_icon_that_saves_nothing() {
        let loader = IconLoaderStub;
        let mut output = Vec::new();

        loader.load_icon_from_file("icon.ico").unwrap().save(&mut output).unwrap();
        loader.load_icon_from_stream(&mut io::Cursor::new(vec![1, 2, 3])).unwrap().save(&mut output).unwrap();

        assert!(output.is_empty());
    }

    #[test]
    fn browser_icon_loader_retains_bytes_and_encodes_png_data_url() {
        let png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00];
        let icon = BrowserIconLoader.load_icon_from_stream(&mut io::Cursor::new(png.clone())).unwrap();
        let mut saved = Vec::new();
        icon.save(&mut saved).unwrap();
        assert_eq!(png, saved);
        let url = icon_bytes_to_data_url(&saved).unwrap();
        assert!(url.starts_with("data:image/png;base64,"));
    }
}
