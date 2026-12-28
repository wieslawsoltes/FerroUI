use crate::gpu::{draw_cached_image_with_token, drawable_image, needs_mipmaps, ISkiaGrContext};
use crate::helpers::image_saving_helper;
use crate::i_drawable_bitmap_impl::IDrawableBitmapImpl;
use crate::image_memory::next_managed_image_id;
use crate::immutable_bitmap::{decode_bitmap, decode_bitmap_to_size, SendBitmap};
use crate::skia_platform::SkiaPlatform;
use crate::skia_sharp_extensions::{
    to_alpha_format, to_pixel_format, to_pixel_format_opt, to_sk_alpha_type, to_sk_color_type_or_panic,
};
use ferroui_rendering_contracts::media::imaging::{BitmapEncoderOptions, BitmapInterpolationMode};
use ferroui_rendering_contracts::platform::{
    AlphaFormat, Held, HeldPixels, IBitmapImpl, ILockedFramebuffer, IReadableBitmapImpl, IWriteableBitmapImpl, PixelFormat,
};
use ferroui_rendering_contracts::{PixelSize, Vector};
use skia_safe::canvas::SrcRectConstraint;
use skia_safe::{images, Bitmap, Canvas, Color, ColorType, Data, Image, ImageInfo, Paint, Rect, SamplingOptions};
use std::any::Any;
use std::cell::RefCell;
use std::io::{self, Read, Write};
use std::rc::Rc;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, Weak};

/// Skia based writeable bitmap.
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
    version: AtomicI32,
    held: HeldPixels,
}

struct Pixels {
    bitmap: Option<SendBitmap>,
    /// The snapshot the bitmap is drawn from on software Raster canvases, until the pixels change.
    /// GPU contexts upload directly from a transient snapshot keyed by `(cache_id, version_token)`
    /// and never retain this duplicate CPU copy.
    image: Option<Image>,
    cache_id: u32,
    version_token: Option<Arc<()>>,
}

impl WriteableBitmapImpl {
    fn from_bitmap(bitmap: Bitmap, pixel_size: PixelSize, dpi: Vector) -> Arc<Self> {
        Arc::new_cyclic(|weak_self| Self {
            weak_self: weak_self.clone(),
            pixels: Mutex::new(Pixels {
                bitmap: Some(SendBitmap(bitmap)),
                image: None,
                cache_id: next_managed_image_id(),
                version_token: Some(Arc::new(())),
            }),
            dpi,
            pixel_size,
            version: AtomicI32::new(1),
            held: HeldPixels::default(),
        })
    }

    /// Creates a writeable bitmap from the given stream.
    pub fn from_stream(stream: &mut dyn Read) -> io::Result<Arc<Self>> {
        let bitmap = decode_bitmap(stream)?;
        let pixel_size = PixelSize::new(bitmap.width(), bitmap.height());

        Ok(Self::from_bitmap(bitmap, pixel_size, SkiaPlatform::default_dpi()))
    }

    /// Creates a writeable bitmap from a stream, decoded so that its width
    /// (`horizontal`) or height is `decode_size`.
    pub fn from_stream_to_size(
        stream: &mut dyn Read,
        decode_size: i32,
        horizontal: bool,
        interpolation_mode: BitmapInterpolationMode,
    ) -> io::Result<Arc<Self>> {
        let bitmap = decode_bitmap_to_size(stream, decode_size, horizontal, interpolation_mode)?;
        let pixel_size = PixelSize::new(bitmap.width(), bitmap.height());

        Ok(Self::from_bitmap(bitmap, pixel_size, SkiaPlatform::default_dpi()))
    }

    /// Creates a writeable bitmap with the given size, DPI and formats. The
    /// pixels start out transparent.
    ///
    /// # Panics
    /// Panics when the pixel format is unknown to Skia or the pixels cannot
    /// be allocated.
    pub fn new(size: PixelSize, dpi: Vector, format: PixelFormat, alpha_format: AlphaFormat) -> Arc<Self> {
        let color_type = to_sk_color_type_or_panic(format);
        let alpha_type = to_sk_alpha_type(alpha_format);

        let nfo = ImageInfo::new((size.width, size.height), color_type, alpha_type, None);

        let mut bitmap = Bitmap::new();
        if !bitmap.try_alloc_pixels_info(&nfo, None) {
            panic!("Unable to allocate a {}x{} bitmap", size.width, size.height);
        }
        // Skia gives them as zeros, which is transparent. Only the byte of a format that has no alpha is another one.
        if color_type == ColorType::RGB888x {
            bitmap.erase_color(Color::TRANSPARENT);
        }

        Self::from_bitmap(bitmap, size, dpi)
    }

    /// Has the pixels until the result is dropped. What was drawn from them goes where a language binding has written them since.
    #[inline]
    fn enter(&self) -> Held {
        let held = self.held.enter();
        if self.held.were_written() {
            self.pixels_changed();
        }
        held
    }

    /// What was drawn from the pixels goes: they are other ones now.
    #[inline]
    fn pixels_changed(&self) {
        let (retired_raster, retired_gpu) = {
            let mut pixels = self.pixels.lock().unwrap();
            if let Some(bitmap) = pixels.bitmap.as_ref() {
                bitmap.notify_pixels_changed();
            }
            let raster = pixels.image.take().map(|image| image.unique_id());
            let old_gpu = if pixels.version_token.is_some() {
                let old_id = pixels.cache_id;
                pixels.cache_id = next_managed_image_id();
                pixels.version_token = Some(Arc::new(()));
                Some(old_id)
            } else {
                None
            };
            (raster, old_gpu)
        };
        if let Some(id) = retired_raster {
            crate::gpu::retire_image_id(id);
        }
        if let Some(id) = retired_gpu {
            crate::gpu::retire_image_id(id);
        }
    }

    fn with_bitmap<R>(&self, f: impl FnOnce(&Bitmap) -> R) -> R {
        let pixels = self.pixels.lock().unwrap();
        f(pixels.bitmap.as_ref().expect("WriteableBitmapImpl has been disposed"))
    }

    fn snapshot_of(bitmap: &Bitmap) -> Image {
        let pixmap = bitmap.pixmap();
        let bytes = pixmap.bytes().unwrap_or(&[]);
        images::raster_from_data(bitmap.info(), Data::new_copy(bytes), bitmap.row_bytes())
            .unwrap_or_else(|| panic!("Unable to create an image from the bitmap pixels"))
    }

    /// Gets a snapshot of the bitmap: an image holding a copy of the current
    /// pixels.
    pub fn get_snapshot(&self) -> Image {
        let _held = self.held.enter();
        self.with_bitmap(Self::snapshot_of)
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
        let image = self.get_snapshot();
        image_saving_helper::save_image(&image, stream, options)
    }

    fn dispose(&self) {
        let (retired_raster, retired_gpu) = {
            let mut pixels = self.pixels.lock().unwrap();
            let raster = pixels.image.take().map(|image| image.unique_id());
            let gpu = pixels.version_token.take().map(|_| pixels.cache_id);
            pixels.bitmap.take();
            (raster, gpu)
        };
        if let Some(id) = retired_raster {
            crate::gpu::retire_image_id(id);
        }
        if let Some(id) = retired_gpu {
            crate::gpu::retire_image_id(id);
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
    fn draw(
        &self,
        gr_context: Option<&dyn ISkiaGrContext>,
        canvas: &Canvas,
        source_rect: &Rect,
        dest_rect: &Rect,
        sampling_options: SamplingOptions,
        paint: &Paint,
    ) {
        let _held = self.enter();
        let mipmapped = needs_mipmaps(&sampling_options);
        if gr_context.is_some() {
            let Some((cache_id, token)) = ({
                let mut pixels = self.pixels.lock().unwrap();
                // Drop any prior software snapshot when drawing on GPU to avoid 2x CPU RAM.
                pixels.image = None;
                pixels.version_token.clone().map(|tok| (pixels.cache_id, tok))
            }) else {
                return;
            };
            let (drawn, _) = draw_cached_image_with_token(
                gr_context,
                cache_id,
                &token,
                mipmapped,
                || self.get_snapshot(),
            );
            canvas.draw_image_rect_with_sampling_options(
                drawn,
                Some((source_rect, SrcRectConstraint::Fast)),
                dest_rect,
                sampling_options,
                paint,
            );
            return;
        }

        let image = {
            let mut pixels = self.pixels.lock().unwrap();
            if pixels.image.is_none() {
                let snapshot =
                    Self::snapshot_of(pixels.bitmap.as_ref().expect("WriteableBitmapImpl has been disposed"));
                pixels.image = Some(snapshot);
            }
            pixels.image.clone()
        };

        if let Some(image) = image {
            canvas.draw_image_rect_with_sampling_options(
                drawable_image(gr_context, image, mipmapped),
                Some((source_rect, SrcRectConstraint::Fast)),
                dest_rect,
                sampling_options,
                paint,
            );
        }
    }
}

impl IReadableBitmapImpl for WriteableBitmapImpl {
    fn format(&self) -> Option<PixelFormat> {
        self.with_bitmap(|bitmap| to_pixel_format_opt(bitmap.color_type()))
    }

    fn alpha_format(&self) -> Option<AlphaFormat> {
        self.with_bitmap(|bitmap| Some(to_alpha_format(bitmap.alpha_type())))
    }

    fn lock(&self) -> Rc<dyn ILockedFramebuffer> {
        let parent = self.weak_self.upgrade().expect("WriteableBitmapImpl is alive while it is used");
        let held = self.held.enter();
        let bitmap = self.pixels.lock().unwrap().bitmap.as_ref().map(|bitmap| Bitmap::clone(bitmap));
        Rc::new(BitmapFramebuffer { bitmap, parent: RefCell::new(Some((parent, held))) })
    }

    ferroui_rendering_contracts::pixels_stay!(held);
}

impl IWriteableBitmapImpl for WriteableBitmapImpl {}

/// Framebuffer for a bitmap.
struct BitmapFramebuffer {
    /// The bitmap as it was locked, with a share of its pixels: neither they nor what they are change while it is locked, so nobody has to wait for it.
    bitmap: Option<Bitmap>,
    parent: RefCell<Option<(Arc<WriteableBitmapImpl>, Held)>>,
}

impl BitmapFramebuffer {
    fn with_parent<R>(&self, f: impl FnOnce(&WriteableBitmapImpl) -> R) -> R {
        let parent = self.parent.borrow();
        let (parent, _) = parent.as_ref().expect("the framebuffer has been unlocked");
        f(parent)
    }

    fn bitmap(&self) -> &Bitmap {
        self.with_parent(|_| ());
        self.bitmap.as_ref().expect("WriteableBitmapImpl has been disposed")
    }
}

impl ILockedFramebuffer for BitmapFramebuffer {
    fn address(&self) -> *mut u8 {
        self.bitmap().pixmap().addr() as *mut u8
    }

    fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
        let bitmap = self.bitmap();
        self.with_parent(|parent| {
            // The pictures of the bitmap are drawn before or after this.
            let _pixels = parent.pixels.lock().unwrap();
            match bitmap.peek_pixels().as_mut().and_then(|pixmap| pixmap.bytes_mut()) {
                Some(bytes) => access(bytes),
                None => access(&mut []),
            }
        });
    }

    fn size(&self) -> PixelSize {
        PixelSize::new(self.bitmap().width(), self.bitmap().height())
    }

    fn row_bytes(&self) -> i32 {
        self.bitmap().row_bytes() as i32
    }

    fn dpi(&self) -> Vector {
        self.with_parent(|parent| parent.dpi)
    }

    fn format(&self) -> PixelFormat {
        to_pixel_format(self.bitmap().color_type())
    }

    fn alpha_format(&self) -> AlphaFormat {
        to_alpha_format(self.bitmap().alpha_type())
    }

    fn dispose(&self) {
        if let Some((parent, _held)) = self.parent.borrow_mut().take() {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The bitmap may go before who has locked it is done.
    #[test]
    fn locked_pixels_stay_until_they_are_given_back() {
        let made = WriteableBitmapImpl::new(PixelSize::new(4, 2), SkiaPlatform::default_dpi(), PixelFormat::BGRA8888, AlphaFormat::Premul);
        let lock = made.lock();
        let address = lock.address();
        lock.with_data(&mut |bytes| bytes.fill(7));
        made.dispose();
        drop(made);
        assert_eq!((lock.address(), lock.size(), lock.row_bytes()), (address, PixelSize::new(4, 2), 16));
        lock.with_data(&mut |bytes| assert_eq!(bytes, [7; 32]));
        lock.dispose();
    }

    /// The pixels are cleared once, by the allocation, and are what a clearing of them gives.
    #[test]
    fn new_pixels_are_transparent_in_every_format() {
        for format in [PixelFormat::RGB565, PixelFormat::BGRA8888, PixelFormat::RGBA8888, PixelFormat::RGB32] {
            for alpha_format in [AlphaFormat::Premul, AlphaFormat::Unpremul, AlphaFormat::Opaque] {
                let made = WriteableBitmapImpl::new(PixelSize::new(33, 7), SkiaPlatform::default_dpi(), format, alpha_format);
                let bytes = |bitmap: &Bitmap| bitmap.pixmap().bytes().expect("the bitmap has pixels").to_vec();
                let (new, cleared) = made.with_bitmap(|bitmap| {
                    let new = bytes(bitmap);
                    bitmap.erase_color(Color::TRANSPARENT);
                    (new, bytes(bitmap))
                });
                assert!(new == cleared, "{format} with {alpha_format:?}");
            }
        }
    }
}
