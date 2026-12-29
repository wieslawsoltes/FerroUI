use crate::helpers::image_saving_helper;
use crate::helpers::pixel_format_helper::{self, to_image, to_premul_rgba};
use crate::i_drawable_bitmap_impl::IDrawableBitmapImpl;
use crate::immutable_bitmap::{decode_bitmap, decode_bitmap_to_size};
use crate::vello_platform::VelloPlatform;
use ferroui_rendering_contracts::media::imaging::{BitmapEncoderOptions, BitmapInterpolationMode};
use ferroui_rendering_contracts::platform::{
    AlphaFormat, Held, HeldPixels, IBitmapImpl, ILockedFramebuffer, IReadableBitmapImpl, IWriteableBitmapImpl,
    LentPixels, PixelFormat,
};
use ferroui_rendering_contracts::{PixelSize, Vector};
use peniko::ImageData;
use std::any::Any;
use std::cell::RefCell;
use std::io::{self, Read, Write};
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, Weak};

/// A writeable bitmap: pixels in memory, in one of the formats of the
/// contract.
///
/// The UI thread writes the pixels and the render thread draws them: the
/// pixels and the image drawn from them are under one lock. With a language
/// binding a thread has the pixels for as long as it writes them, and the
/// others wait ([`HeldPixels`]).
pub struct WriteableBitmapImpl {
    weak_self: Weak<WriteableBitmapImpl>,
    pixels: Mutex<Pixels>,
    dpi: Vector,
    pixel_size: PixelSize,
    format: PixelFormat,
    alpha_format: AlphaFormat,
    version: AtomicI32,
    held: HeldPixels,
}

struct Pixels {
    /// The pixels in the format of the bitmap, rows without padding. Stored in
    /// an `Arc<Vec<u8>>` so `RGBA8888 + Premul` snapshots share the buffer
    /// zero-copy via `peniko::Blob::new` and copy-on-write on mutation.
    data: Option<Arc<Vec<u8>>>,
    /// The snapshot the bitmap is drawn from, until the pixels change.
    image: Option<ImageData>,
}

impl WriteableBitmapImpl {
    fn from_data(data: Vec<u8>, pixel_size: PixelSize, dpi: Vector, format: PixelFormat, alpha_format: AlphaFormat) -> Arc<Self> {
        Arc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            pixels: Mutex::new(Pixels { data: Some(Arc::new(data)), image: None }),
            dpi,
            pixel_size,
            format,
            alpha_format,
            version: AtomicI32::new(1),
            held: HeldPixels::default(),
        })
    }

    fn from_image(image: ImageData, alpha_format: AlphaFormat) -> Arc<Self> {
        let pixel_size = PixelSize::new(image.width as i32, image.height as i32);
        let data = image.data.data().to_vec();

        Self::from_data(data, pixel_size, VelloPlatform::default_dpi(), PixelFormat::RGBA8888, alpha_format)
    }

    /// Creates a writeable bitmap from the given stream. A bitmap of an
    /// image without alpha is opaque, as the codec of Skia reports it.
    pub fn from_stream(stream: &mut dyn Read) -> io::Result<Arc<Self>> {
        let (image, opaque) = decode_bitmap(stream)?;

        Ok(Self::from_image(image, if opaque { AlphaFormat::Opaque } else { AlphaFormat::Premul }))
    }

    /// Creates a writeable bitmap from a stream, decoded so that its width
    /// (`horizontal`) or height is `decode_size`.
    pub fn from_stream_to_size(
        stream: &mut dyn Read,
        decode_size: i32,
        horizontal: bool,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<Arc<Self>> {
        let image = decode_bitmap_to_size(stream, decode_size, horizontal, interpolation_mode)?;

        Ok(Self::from_image(image, AlphaFormat::Premul))
    }

    /// Creates a writeable bitmap with the given size, DPI and formats. The
    /// pixels start out transparent.
    ///
    /// # Panics
    /// Panics when the pixel format is not one the backend reads and writes
    /// or the size has no pixels.
    pub fn new(size: PixelSize, dpi: Vector, format: PixelFormat, alpha_format: AlphaFormat) -> Arc<Self> {
        let pixel_bytes = pixel_format_helper::bytes_per_pixel(format);
        if size.width < 1 || size.height < 1 {
            panic!("Unable to allocate a {}x{} bitmap", size.width, size.height);
        }

        let data = vec![0u8; size.width as usize * size.height as usize * pixel_bytes];

        Self::from_data(data, size, dpi, format, alpha_format)
    }

    fn with_data<R>(&self, f: impl FnOnce(&mut Vec<u8>) -> R) -> R {
        let mut pixels = self.pixels.lock().unwrap_or_else(|e| e.into_inner());
        let data = pixels.data.as_mut().expect("WriteableBitmapImpl has been disposed");
        f(Arc::make_mut(data))
    }

    /// What was drawn from the pixels goes: they are other ones now.
    fn pixels_changed(&self) {
        let retired = self.pixels.lock().unwrap_or_else(|e| e.into_inner()).image.take().map(|image| image.data.id());
        if let Some(id) = retired {
            crate::scene::image_textures::retire_bitmap_blob_id(id);
        }
    }

    fn row_bytes(&self) -> usize {
        self.pixel_size.width as usize * pixel_format_helper::bytes_per_pixel(self.format)
    }
}

impl IBitmapImpl for WriteableBitmapImpl {
    fn dpi(&self) -> Vector {
        self.dpi
    }

    fn pixel_size(&self) -> PixelSize {
        self.pixel_size
    }

    fn version(&self) -> i32 {
        self.version.load(Ordering::SeqCst).wrapping_add(self.held.version())
    }

    fn save(&self, stream: &mut dyn Write, options: &BitmapEncoderOptions) -> io::Result<()> {
        let image = self.image().ok_or_else(|| io::Error::other("WriteableBitmapImpl has been disposed"))?;
        image_saving_helper::save_image(&image, stream, options)
    }

    fn dispose(&self) {
        let retired = {
            let mut pixels = self.pixels.lock().unwrap_or_else(|e| e.into_inner());
            let id = pixels.image.take().map(|img| img.data.id());
            pixels.data.take();
            id
        };
        if let Some(id) = retired {
            crate::scene::image_textures::retire_bitmap_blob_id(id);
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_readable_bitmap(&self) -> Option<&dyn IReadableBitmapImpl> {
        Some(self)
    }
}

impl Drop for WriteableBitmapImpl {
    fn drop(&mut self) {
        self.dispose();
    }
}

impl IDrawableBitmapImpl for WriteableBitmapImpl {
    fn image(&self) -> Option<ImageData> {
        let _held = self.held.enter();
        if self.held.were_written() {
            self.pixels_changed();
        }
        let mut pixels = self.pixels.lock().unwrap_or_else(|e| e.into_inner());
        if pixels.image.is_none() {
            let data = pixels.data.as_ref()?;
            let image = if self.format == PixelFormat::RGBA8888 && self.alpha_format == AlphaFormat::Premul {
                let shared: Arc<Vec<u8>> = self.held.drawn(data);
                ImageData {
                    data: peniko::Blob::new(shared),
                    format: peniko::ImageFormat::Rgba8,
                    alpha_type: peniko::ImageAlphaType::AlphaPremultiplied,
                    width: self.pixel_size.width as u32,
                    height: self.pixel_size.height as u32,
                }
            } else {
                let rgba = to_premul_rgba(data, self.row_bytes(), self.pixel_size, self.format, self.alpha_format);
                to_image(rgba, self.pixel_size)
            };
            pixels.image = Some(image);
        }
        pixels.image.clone()
    }
}

impl IReadableBitmapImpl for WriteableBitmapImpl {
    fn format(&self) -> Option<PixelFormat> {
        Some(self.format)
    }

    fn alpha_format(&self) -> Option<AlphaFormat> {
        Some(self.alpha_format)
    }

    fn lock(&self) -> Rc<dyn ILockedFramebuffer> {
        let parent = self.weak_self.upgrade().expect("WriteableBitmapImpl is alive while it is used");
        let held = self.held.enter();
        Rc::new(BitmapFramebuffer { parent: RefCell::new(Some((parent, held))), lent: LentPixels::default() })
    }

    ferroui_rendering_contracts::pixels_stay!(held);
}

impl IWriteableBitmapImpl for WriteableBitmapImpl {}

/// Framebuffer for a bitmap.
struct BitmapFramebuffer {
    parent: RefCell<Option<(Arc<WriteableBitmapImpl>, Held)>>,
    lent: LentPixels,
}

impl BitmapFramebuffer {
    fn with_parent<R>(&self, f: impl FnOnce(&WriteableBitmapImpl) -> R) -> R {
        let parent = self.parent.borrow();
        let (parent, _) = parent.as_ref().expect("the framebuffer has been unlocked");
        f(parent)
    }
}

impl ILockedFramebuffer for BitmapFramebuffer {
    fn address(&self) -> *mut u8 {
        // The pixels stay where they are until the bitmap is disposed: the
        // address outlives the lock it is read under, as the contract of a
        // framebuffer has it.
        self.lent.address().unwrap_or_else(|| self.with_parent(|parent| parent.with_data(|data| data.as_mut_ptr())))
    }

    fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
        self.with_parent(|parent| parent.with_data(|data| self.lent.lend(data, access)));
    }

    fn size(&self) -> PixelSize {
        self.with_parent(|parent| parent.pixel_size)
    }

    fn row_bytes(&self) -> i32 {
        self.with_parent(|parent| parent.row_bytes() as i32)
    }

    fn dpi(&self) -> Vector {
        self.with_parent(|parent| parent.dpi)
    }

    fn format(&self) -> PixelFormat {
        self.with_parent(|parent| parent.format)
    }

    fn alpha_format(&self) -> AlphaFormat {
        self.with_parent(|parent| parent.alpha_format)
    }

    fn dispose(&self) {
        if let Some((parent, _held)) = self.parent.borrow_mut().take() {
            // The image is taken again from the new pixels when drawn.
            parent.pixels_changed();
            // A reader that sees the new number finds the new pixels.
            parent.version.fetch_add(1, Ordering::SeqCst);
        }
    }
}

impl Drop for BitmapFramebuffer {
    fn drop(&mut self) {
        self.dispose();
    }
}
