//! Common benchmark target trait unifying all FerroUI backends and GPUI reference engines.

/// Viewport size used across all scenarios (`1280x720`).
pub const VIEWPORT_W: u32 = 1280;
pub const VIEWPORT_H: u32 = 720;

/// Single image draw command submitted in a frame.
#[derive(Clone, Copy, Debug)]
pub struct DrawCmd {
    pub handle: u64,
    pub src: (f64, f64, f64, f64),
    pub dst: (f64, f64, f64, f64),
    pub high_quality: bool,
}

/// Decoded RGBA8888 pixel buffer returned for visual quality inspection (PSNR/SSIM/bleed).
pub struct RgbaFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Uniform interface implemented by every FerroUI backend and GPUI comparison target.
pub trait BenchEngine {
    fn id(&self) -> &'static str;
    fn display_name(&self) -> &'static str;
    fn is_gpui(&self) -> bool;

    /// Loads an uncompressed premultiplied RGBA8888 image.
    fn load_rgba(&mut self, width: u32, height: u32, rgba: &[u8]) -> u64;

    /// Loads an encoded PNG or JPEG byte stream.
    fn load_encoded(&mut self, bytes: &[u8]) -> u64;

    /// Decodes an encoded stream directly to `target_width` (virtualized thumbnail pipeline),
    /// optionally returning decoded RGBA8888 pixels for PSNR/SSIM evaluation.
    fn decode_to_width(&mut self, bytes: &[u8], target_width: u32, high_quality: bool, readback: bool) -> (u64, Option<RgbaFrame>);

    /// Creates a mutable writeable bitmap initialized with `initial_rgba`.
    fn create_writeable(&mut self, width: u32, height: u32, initial_rgba: &[u8]) -> u64;

    /// Mutates the live pixel content of a writeable bitmap in place.
    fn update_writeable(&mut self, handle: u64, new_rgba: &[u8]);

    /// Explicitly disposes and releases an image handle (virtualized item recycled / scrolled off).
    fn dispose_image(&mut self, handle: u64);

    /// Renders a single `1280x720` frame containing `draws`.
    fn render_frame(&mut self, draws: &[DrawCmd]);

    /// Renders a frame and reads back premultiplied RGBA8888 pixels for visual quality probes.
    fn render_frame_and_readback(&mut self, draws: &[DrawCmd]) -> Option<RgbaFrame>;

    /// Notifies the backend of a background/critical memory trim (e.g. app backgrounded / page closed).
    fn trim_background(&mut self);

    /// Returns tracked GPU image cache bytes when the backend/target exposes explicit accounting.
    fn tracked_gpu_bytes(&self) -> Option<u64> {
        None
    }

    /// Releases all live images and graphics resources cleanly.
    fn dispose_all(&mut self);
}

/// Decodes a PNG byte stream produced by `IBitmapImpl::save` back into RGBA8888 pixels.
pub fn decode_png_to_rgba(png_bytes: &[u8]) -> Option<RgbaFrame> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let raw = &buf[..info.buffer_size()];
    let pixel_count = (info.width * info.height) as usize;
    let rgba = match info.color_type {
        png::ColorType::Rgba => raw.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity(pixel_count * 4);
            for c in raw.chunks_exact(3) {
                out.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
            out
        }
        png::ColorType::GrayscaleAlpha => {
            let mut out = Vec::with_capacity(pixel_count * 4);
            for c in raw.chunks_exact(2) {
                out.extend_from_slice(&[c[0], c[0], c[0], c[1]]);
            }
            out
        }
        png::ColorType::Grayscale => {
            let mut out = Vec::with_capacity(pixel_count * 4);
            for &g in raw {
                out.extend_from_slice(&[g, g, g, 255]);
            }
            out
        }
        png::ColorType::Indexed => return None,
    };
    Some(RgbaFrame { width: info.width, height: info.height, rgba })
}

/// Decodes either a PNG or JPEG byte stream into premultiplied RGBA8888 pixels.
pub fn decode_encoded_to_rgba(bytes: &[u8]) -> Option<RgbaFrame> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        let mut decoder = zune_jpeg::JpegDecoder::new(std::io::Cursor::new(bytes));
        decoder.decode_headers().ok()?;
        let info = decoder.info()?;
        let rgb = decoder.decode().ok()?;
        let mut rgba = Vec::with_capacity((info.width as usize) * (info.height as usize) * 4);
        match info.components {
            3 => {
                for px in rgb.chunks_exact(3) {
                    rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
            1 => {
                for &g in &rgb {
                    rgba.extend_from_slice(&[g, g, g, 255]);
                }
            }
            4 => rgba.extend_from_slice(&rgb),
            _ => return None,
        }
        return Some(RgbaFrame { width: u32::from(info.width), height: u32::from(info.height), rgba });
    }
    decode_png_to_rgba(bytes)
}
