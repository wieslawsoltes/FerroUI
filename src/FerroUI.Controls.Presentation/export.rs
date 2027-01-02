//! Slides as pictures.

use crate::session::PresentationSession;
use crate::util::solid;
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions, RenderTargetBitmap};
use ferroui_base::media::Color;
use ferroui_base::platform::PixelFormats;
use ferroui_base::{Matrix, PixelRect, PixelSize, Rect, Size};
use ferroui_drawingml::drawing::{with_smooth_pictures, DrawTarget, ImmediateTarget, SceneRecorder};
use ferroui_drawingml::transform::EmuRect;
use ferroui_openxml::units::emu_to_pixels;
use ferroui_presentation::edit::{Clip, ClipKind, Editor, MediaFile};
use ferroui_presentation::model::{Presentation, Shape, SheetRef};
use ferroui_presentation::render::{LaidShape, SlideRenderer};
use std::rc::Rc;

/// The kind of the pictures that slides become.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum PictureFormat {
    #[default]
    Png,
    /// Shapes that stay sharp at every size, with the outlines of the letters.
    Svg,
    Jpeg,
    Gif,
    Bmp,
}

impl PictureFormat {
    pub fn extension(self) -> &'static str {
        match self {
            PictureFormat::Png => "png",
            PictureFormat::Svg => "svg",
            PictureFormat::Jpeg => "jpg",
            PictureFormat::Gif => "gif",
            PictureFormat::Bmp => "bmp",
        }
    }

    /// The one with an extension, such as `jpg` or `JPEG`.
    pub fn of_extension(extension: &str) -> Option<Self> {
        Some(match extension.to_ascii_lowercase().as_str() {
            "png" => PictureFormat::Png,
            "svg" => PictureFormat::Svg,
            "jpg" | "jpeg" | "jpe" | "jfif" => PictureFormat::Jpeg,
            "gif" => PictureFormat::Gif,
            "bmp" | "dib" => PictureFormat::Bmp,
            _ => return None,
        })
    }

    /// Whether a picture can have a transparent background.
    fn has_alpha(self) -> bool {
        matches!(self, PictureFormat::Png | PictureFormat::Svg)
    }
}

/// Writes a bitmap as a file of a format that has pixels.
fn encode(bitmap: &RenderTargetBitmap, format: PictureFormat) -> std::io::Result<Vec<u8>> {
    use std::io::Error;
    let mut data = Vec::new();
    if format == PictureFormat::Png {
        bitmap.save(&mut data, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default()))?;
        return Ok(data);
    }
    let size = bitmap.pixel_size();
    let pixels = bitmap_pixels(bitmap).ok_or_else(|| Error::other("the picture cannot be read"))?;
    let (width, height) = match (u16::try_from(size.width), u16::try_from(size.height)) {
        (Ok(width), Ok(height)) => (width, height),
        _ => return Err(Error::other("the picture is too large")),
    };
    match format {
        PictureFormat::Jpeg => {
            const QUALITY: u8 = 92;
            let encoder = jpeg_encoder::Encoder::new(&mut data, QUALITY);
            encoder.encode(&pixels, width, height, jpeg_encoder::ColorType::Bgra).map_err(Error::other)?;
        }
        PictureFormat::Gif => {
            let mut encoder = gif::Encoder::new(&mut data, width, height, &[]).map_err(Error::other)?;
            if let Some(frame) = crate::film::frame_of(&pixels, None, usize::from(width)) {
                encoder.write_frame(&frame).map_err(Error::other)?;
            }
        }
        _ => write_bmp(&mut data, usize::from(width), &pixels),
    }
    Ok(data)
}

/// Writes pixels with their blue, green, red and alpha as a bitmap of Windows, which has the last line
/// first and no transparency.
fn write_bmp(data: &mut Vec<u8>, width: usize, pixels: &[u8]) {
    const HEADERS: usize = 14 + 40;
    let lines = pixels.chunks_exact(width * 4);
    let length = (width * 3).next_multiple_of(4);
    let (height, size) = (lines.len(), length * lines.len());
    data.extend(b"BM");
    for number in [HEADERS + size, 0, HEADERS, 40, width, height] {
        data.extend((number as u32).to_le_bytes());
    }
    // One plane of 24 bits that is not compressed, for 96 pixels in each inch.
    data.extend([1, 0, 24, 0]);
    for number in [0, size as u32, 3_780, 3_780, 0, 0] {
        data.extend(number.to_le_bytes());
    }
    for line in lines.rev() {
        let start = data.len();
        data.extend(line.as_chunks::<4>().0.iter().flat_map(|[blue, green, red, _]| [*blue, *green, *red]));
        data.resize(start + length, 0);
    }
}

/// How slides are exported.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExportOptions {
    /// The pixels for each unit of 1/96 of an inch: 2 makes 2560 pixels of a wide slide.
    pub scale: f64,
    /// Whether slides that the show leaves out are exported too.
    pub with_hidden: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self { scale: 2.0, with_hidden: false }
    }
}

/// Draws an area of a sheet into a PNG file. `draw` gets a target in the units of the sheet.
pub(crate) fn png_of(
    area: Rect,
    scale: f64,
    back: Color,
    draw: impl FnOnce(&mut dyn DrawTarget),
) -> std::io::Result<Vec<u8>> {
    encode(&bitmap_of(area, scale, back, draw), PictureFormat::Png)
}

fn bitmap_of(area: Rect, scale: f64, back: Color, draw: impl FnOnce(&mut dyn DrawTarget)) -> RenderTargetBitmap {
    let pixels = |length: f64| (length * scale).round().clamp(1.0, 16_384.0) as i32;
    let bitmap = RenderTargetBitmap::new(PixelSize::new(pixels(area.width), pixels(area.height)));
    {
        let mut context = bitmap.create_platform_drawing_context(true);
        context.clear(back);
        context.set_transform(Matrix::create_translation(-area.x, -area.y) * Matrix::create_scale(scale, scale));
        with_smooth_pictures(&mut *context, |context| draw(&mut ImmediateTarget::new(context)));
        context.dispose();
    }
    bitmap
}

/// The pixels of the sheet that is edited, without what is only for editing: how many there are in
/// both directions, and the blue, green, red and alpha of each of them.
pub(crate) fn pixels_of(session: &PresentationSession) -> Option<(usize, usize, Vec<u8>)> {
    let (renderer, sheet) = (session.renderer(), session.read(|editor| editor.laid().clone()));
    let white = Color::from_rgb(255, 255, 255);
    let bitmap = bitmap_of(Rect::from_size(sheet.size), 1.0, white, |target| renderer.draw(&sheet, target));
    let size = bitmap.pixel_size();
    Some((usize::try_from(size.width).ok()?, usize::try_from(size.height).ok()?, bitmap_pixels(&bitmap)?))
}

/// The blue, green, red and alpha of all pixels of a bitmap.
fn bitmap_pixels(bitmap: &RenderTargetBitmap) -> Option<Vec<u8>> {
    let size = bitmap.pixel_size();
    let mut data = vec![0; usize::try_from(size.width).ok()? * usize::try_from(size.height).ok()? * 4];
    let format = bitmap.format()?;
    if format != PixelFormats::BGRA8888 && format != PixelFormats::RGBA8888 {
        return None;
    }
    bitmap.copy_pixels(PixelRect::new(0, 0, size.width, size.height), &mut data, size.width * 4);
    if format == PixelFormats::RGBA8888 {
        data.as_chunks_mut::<4>().0.iter_mut().for_each(|pixel| pixel.swap(0, 2));
    }
    Some(data)
}

/// The pixels of what a show draws, on black.
pub(crate) fn slide_pixels(size: PixelSize, scale: f64, draw: impl FnOnce(&mut dyn DrawTarget)) -> Option<Vec<u8>> {
    let area = Rect::new(0.0, 0.0, f64::from(size.width) / scale, f64::from(size.height) / scale);
    bitmap_pixels(&bitmap_of(area, scale, Color::from_rgb(0, 0, 0), draw))
}

/// The slides that are exported, from 0.
pub(crate) fn exported_slides(session: &PresentationSession, options: ExportOptions) -> Vec<usize> {
    session.read(|editor| {
        let document = editor.document();
        (0..document.slide_count()).filter(|slide| options.with_hidden || !document.slide(*slide).is_hidden()).collect()
    })
}

impl PresentationSession {
    /// A slide as a PNG file, as a show has it.
    pub fn slide_png(&self, slide: usize, options: ExportOptions) -> std::io::Result<Vec<u8>> {
        self.slide_picture(slide, PictureFormat::Png, options)
    }

    /// A slide as an SVG file; `None` without such a slide. Parts that SVG cannot have are pictures with
    /// the scale of the options.
    pub fn slide_svg(&self, slide: usize, options: ExportOptions) -> Option<String> {
        let sheet = self.laid_at(SheetRef::Slide(slide))?;
        let mut recorder = SceneRecorder::new();
        self.renderer().draw_final(&sheet, &mut recorder);
        let render = ferroui_base::platform::render_interface();
        Some(recorder.finish().to_svg(sheet.size, Some(Color::from_rgb(255, 255, 255)), options.scale, &*render))
    }

    /// A slide as a picture of a format.
    pub fn slide_picture(
        &self,
        slide: usize,
        format: PictureFormat,
        options: ExportOptions,
    ) -> std::io::Result<Vec<u8>> {
        let missing = || std::io::Error::other("there is no such slide");
        if format == PictureFormat::Svg {
            return Ok(self.slide_svg(slide, options).ok_or_else(missing)?.into_bytes());
        }
        let sheet = self.laid_at(SheetRef::Slide(slide)).ok_or_else(missing)?;
        let (renderer, white) = (self.renderer(), Color::from_rgb(255, 255, 255));
        let draw = |target: &mut dyn DrawTarget| renderer.draw_final(&sheet, target);
        encode(&bitmap_of(Rect::from_size(sheet.size), options.scale, white, draw), format)
    }

    /// The selected shapes as a PNG file with a transparent background; `None` without any.
    pub fn selection_png(&self, options: ExportOptions) -> Option<std::io::Result<Vec<u8>>> {
        let shapes = self.read(|editor| editor.selected());
        shapes_picture(&self.renderer(), &shapes, PictureFormat::Png, |_| options.scale)
            .map(|drawn| drawn.map(|(data, _)| data))
    }
}

/// Some shapes of a sheet as a picture, and their size in units. The background is transparent where
/// the format can have that. `scale` gets the width in units.
pub(crate) fn shapes_picture(
    renderer: &SlideRenderer,
    shapes: &[Rc<LaidShape>],
    format: PictureFormat,
    scale: impl FnOnce(f64) -> f64,
) -> Option<std::io::Result<(Vec<u8>, Size)>> {
    let area = shapes.iter().map(|laid| {
        let scene = renderer.scene(laid);
        let size = laid.transform.bounds;
        let bounds = Rect::new(0.0, 0.0, emu_to_pixels(size.width), emu_to_pixels(size.height));
        bounds.union(scene.bounds()).transform_to_aabb(laid.to_sheet())
    });
    let area = area.reduce(|one, two| one.union(two))?.inflate(1.0);
    let scale = scale(area.width);
    let draw = |target: &mut dyn DrawTarget| shapes.iter().for_each(|laid| renderer.draw_laid(laid, target));
    if format == PictureFormat::Svg {
        let mut recorder = SceneRecorder::new();
        recorder.push_transform(Matrix::create_translation(-area.x, -area.y));
        draw(&mut recorder);
        recorder.pop();
        let render = ferroui_base::platform::render_interface();
        let picture = recorder.finish().to_svg(area.size(), None, scale, &*render);
        return Some(Ok((picture.into_bytes(), area.size())));
    }
    let back = Color::from_argb(if format.has_alpha() { 0 } else { 255 }, 255, 255, 255);
    Some(encode(&bitmap_of(area, scale, back, draw), format).map(|data| (data, area.size())))
}

/// What was copied as a picture: a PNG file, and its size in units.
pub(crate) fn clip_png(renderer: &Rc<SlideRenderer>, clip: &Clip) -> Option<(std::sync::Arc<[u8]>, Size)> {
    const SCALE: f64 = 3.0;
    let mut document = Presentation::open(clip.save().ok()?).ok()?;
    if clip.kind() == ClipKind::Text {
        // A text has no place of its own: its lines are as long as they are.
        document.change_slide(0, |sheet| {
            for shape in &mut sheet.shapes {
                let mut text = Shape::drawn_text_box(EmuRect::new(0, 0, 9_525, 9_525), false);
                text.text_mut().paragraphs =
                    shape.text.as_ref().map(|text| text.paragraphs.clone()).unwrap_or_default();
                text.id = shape.id;
                *shape = std::sync::Arc::new(text);
            }
        });
    }
    let mut editor = Editor::new(Rc::clone(renderer), document);
    if clip.kind() == ClipKind::Slides {
        let slide = editor.laid_at(SheetRef::Slide(0))?;
        let white = Color::from_rgb(255, 255, 255);
        let data = png_of(Rect::from_size(slide.size), 2.0, white, |target| renderer.draw_final(&slide, target));
        return Some((data.ok()?.into(), slide.size));
    }
    editor.select_all();
    let (data, size) = shapes_picture(renderer, &editor.selected(), PictureFormat::Png, |_| SCALE)?.ok()?;
    Some((data.into(), size))
}

/// The type of a sound or a video by the extension of its file, and whether it is a video.
fn media_type(extension: &str) -> Option<(&'static str, bool)> {
    Some(match extension {
        "mp4" | "m4v" => ("video/mp4", true),
        "mov" => ("video/quicktime", true),
        "avi" => ("video/x-msvideo", true),
        "wmv" => ("video/x-ms-wmv", true),
        "mpg" | "mpeg" => ("video/mpeg", true),
        "webm" => ("video/webm", true),
        "mkv" => ("video/x-matroska", true),
        "mp3" => ("audio/mpeg", false),
        "m4a" => ("audio/mp4", false),
        "wav" => ("audio/x-wav", false),
        "wma" => ("audio/x-ms-wma", false),
        "aac" => ("audio/aac", false),
        "ogg" => ("audio/ogg", false),
        "flac" => ("audio/flac", false),
        _ => return None,
    })
}

/// A sound or a video for a slide, from a file with this extension; `None` for one of another kind.
pub(crate) fn media_file(data: std::sync::Arc<[u8]>, extension: &str) -> Option<std::io::Result<MediaFile>> {
    let extension = extension.to_lowercase();
    let (content_type, is_video) = media_type(&extension)?;
    let content_type = content_type.to_owned();
    let media = |(size, poster)| MediaFile { data, extension, content_type, is_video, size, poster };
    Some(poster(is_video).map(media))
}

/// What is seen of a sound or a video until it plays: its size in units and a PNG file.
pub(crate) fn poster(is_video: bool) -> std::io::Result<(Size, std::sync::Arc<[u8]>)> {
    let size = if is_video { Size::new(640.0, 360.0) } else { Size::new(96.0, 96.0) };
    let render = ferroui_base::platform::render_interface();
    let back = if is_video { Color::from_rgb(0x20, 0x20, 0x20) } else { Color::from_argb(0, 255, 255, 255) };
    let data = png_of(Rect::from_size(size), 2.0, back, |target| {
        let (x, y, unit) = (size.width / 2.0, size.height / 2.0, if is_video { 1.0 } else { 0.9 });
        let circle = Rect::new(x - 48.0 * unit, y - 48.0 * unit, 96.0 * unit, 96.0 * unit);
        let (disk, sign) = (Color::from_argb(0xC0, 0x60, 0x60, 0x60), Color::from_rgb(255, 255, 255));
        target.draw_geometry(Some(&solid(disk)), None, &render.create_ellipse_geometry(circle));
        let path = if is_video {
            format!("M{} {} l44 26 l-44 26 z", x - 16.0, y - 26.0)
        } else {
            // A loudspeaker with two waves.
            format!(
                "M{} {} h12 l16 -14 v36 l-16 -14 h-12 z M{} {} a12 12 0 0 1 0 16 l3 3 a16 16 0 0 0 0 -22 z",
                x - 24.0,
                y - 4.0,
                x + 10.0,
                y - 8.0,
            )
        };
        if let Ok(path) = ferroui_base::media::StreamGeometry::parse(&path) {
            if let Some(path) = path.platform_impl() {
                target.draw_geometry(Some(&solid(sign)), None, &path);
            }
        }
    })?;
    Ok((size, data.into()))
}
