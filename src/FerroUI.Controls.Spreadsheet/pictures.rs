//! Pictures that are put into a workbook, from files and from the clipboard.

use ferroui_base::media::imaging::{Bitmap, BitmapEncoderOptions, BitmapInterpolationMode, PngBitmapEncoderOptions};
use ferroui_base::media::{Color, RenderOptions};
use ferroui_base::platform::render_interface;
use ferroui_base::{Matrix, PixelSize, Size, Vector};
use ferroui_controls_office::svg_reader;
use ferroui_document_text::TextContext;
use ferroui_drawingml::drawing::{Image, ImageCache, ImageContent, Scene};
use ferroui_openxml::ct;
use ferroui_spreadsheet_core::drawing::{DrawingContent, Picture};
use ferroui_spreadsheet_rendering::{Cache, Colors};
use ferroui_spreadsheet_xlsx::DrawingObject;
use std::rc::Rc;
use std::sync::Arc;

/// A cache for a painter, with the readers of all kinds of pictures.
pub(crate) fn cache(context: &Rc<TextContext>, colors: Colors) -> Cache {
    let cache = Cache::new(render_interface(), Rc::clone(context), colors);
    cache.images().add_vector_reader(svg_reader());
    cache
}

/// The type of an image, from its first bytes.
fn type_of(data: &[u8]) -> Option<&'static str> {
    let starts = |magic: &[u8]| data.starts_with(magic);
    Some(match () {
        () if starts(b"\x89PNG\r\n\x1a\n") => ct::PNG,
        () if starts(b"\xFF\xD8\xFF") => ct::JPEG,
        () if starts(b"GIF8") => ct::GIF,
        () if starts(b"BM") => ct::BMP,
        () if starts(b"II*\0") || starts(b"MM\0*") => ct::TIFF,
        () if starts(b"\x01\0\0\0") && data.get(40..44) == Some(b" EMF") => ct::EMF,
        () if starts(b"\xD7\xCD\xC6\x9A") => ct::WMF,
        () if String::from_utf8_lossy(&data[..data.len().min(1_024)]).contains("<svg") => ct::SVG,
        () => return None,
    })
}

/// A picture that can be shown.
pub(crate) struct FoundPicture {
    pub data: Arc<[u8]>,
    pub content_type: &'static str,
    /// In pixels, with the resolution that it says.
    pub size: Size,
    /// An SVG image as a bitmap, which is there for the programs that cannot read it.
    pixels: Option<Arc<[u8]>>,
}

impl FoundPicture {
    /// Reads a picture. `None` when nothing can show it.
    pub fn read(data: &Arc<[u8]>) -> Option<Self> {
        let content_type = type_of(data)?;
        let images = ImageCache::new(0);
        images.add_vector_reader(ferroui_metafile::vector_reader());
        images.add_vector_reader(svg_reader());
        let image = Image { data: Arc::clone(data), content_type: content_type.into() };
        let content = images.decode(&image, &*render_interface())?;
        let (size, pixels) = match &content {
            ImageContent::Bitmap(bitmap) => (bitmap.size(), None),
            ImageContent::Vector(scene, size) if content_type == ct::SVG => (*size, Some(pixels_of(scene, *size)?)),
            ImageContent::Vector(_, size) => (*size, None),
        };
        (size.width >= 1.0 && size.height >= 1.0).then(|| Self { data: Arc::clone(data), content_type, size, pixels })
    }

    /// The picture on a worksheet.
    pub fn content(&self) -> DrawingContent {
        let (data, content_type) = self.file();
        let picture = Picture { data, content_type: content_type.into(), crop: [0; 4] };
        match &self.pixels {
            Some(_) => DrawingContent::Other(Arc::new(DrawingObject::of_picture(&picture).with_svg(&self.data))),
            None => DrawingContent::Picture(picture),
        }
    }

    /// The image for places that take a file that every program can read, and its type.
    pub fn file(&self) -> (Arc<[u8]>, &'static str) {
        self.pixels.as_ref().map_or((Arc::clone(&self.data), self.content_type), |pixels| (Arc::clone(pixels), ct::PNG))
    }
}

/// A vector image as a PNG file.
fn pixels_of(scene: &Scene, size: Size) -> Option<Arc<[u8]>> {
    // Sharp where it is enlarged, without files that are larger than all others.
    let scale = (1_600.0 / size.width.max(size.height).max(1.0)).clamp(0.25, 4.0);
    let pixels = |length: f64| (length * scale - 1e-3).ceil().clamp(1.0, 8_192.0) as i32;
    let pixel_size = PixelSize::new(pixels(size.width), pixels(size.height));
    let target = render_interface().create_render_target_bitmap(pixel_size, Vector::new(96.0, 96.0));
    let mut context = target.create_drawing_context();
    context.clear(Color::from_argb(0, 0, 0, 0));
    context.set_transform(Matrix::create_scale(
        f64::from(pixel_size.width) / size.width,
        f64::from(pixel_size.height) / size.height,
    ));
    let smooth = BitmapInterpolationMode::MediumQuality;
    context.push_render_options(RenderOptions { bitmap_interpolation_mode: smooth, ..RenderOptions::default() });
    scene.draw_to(&mut *context);
    context.pop_render_options();
    // The bitmap has its pixels only when the context is finished.
    context.dispose();
    png(&Bitmap::from_impl(target))
}

/// A bitmap as a file.
pub(crate) fn png(bitmap: &Bitmap) -> Option<Arc<[u8]>> {
    let mut data = Vec::new();
    bitmap.save(&mut data, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default())).ok()?;
    Some(data.into())
}
