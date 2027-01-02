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
use ferroui_presentation::edit::{Clip, ClipKind, Editor};
use ferroui_presentation::model::{Presentation, Shape, SheetRef};
use ferroui_presentation::render::{LaidShape, SlideRenderer};
use std::rc::Rc;

/// The kind of the pictures that slides become.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PictureFormat {
    #[default]
    Png,
    /// Shapes that stay sharp at every size, with the outlines of the letters.
    Svg,
}

impl PictureFormat {
    pub fn extension(self) -> &'static str {
        match self {
            PictureFormat::Png => "png",
            PictureFormat::Svg => "svg",
        }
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
    let mut data = Vec::new();
    let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
    bitmap_of(area, scale, back, draw).save(&mut data, &options)?;
    Ok(data)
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
        let Some(sheet) = self.laid_at(SheetRef::Slide(slide)) else {
            return Err(std::io::Error::other("there is no such slide"));
        };
        let renderer = self.renderer();
        let white = Color::from_rgb(255, 255, 255);
        png_of(Rect::from_size(sheet.size), options.scale, white, |target| renderer.draw_final(&sheet, target))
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
        match format {
            PictureFormat::Png => self.slide_png(slide, options),
            PictureFormat::Svg => match self.slide_svg(slide, options) {
                Some(picture) => Ok(picture.into_bytes()),
                None => Err(std::io::Error::other("there is no such slide")),
            },
        }
    }

    /// The selected shapes as a PNG file with a transparent background; `None` without any.
    pub fn selection_png(&self, options: ExportOptions) -> Option<std::io::Result<Vec<u8>>> {
        let shapes = self.read(|editor| editor.selected());
        shapes_png(&self.renderer(), &shapes, options.scale).map(|drawn| drawn.map(|(data, _)| data))
    }
}

/// Some shapes of a sheet as a PNG file with a transparent background, and their size in units.
fn shapes_png(
    renderer: &SlideRenderer,
    shapes: &[Rc<LaidShape>],
    scale: f64,
) -> Option<std::io::Result<(Vec<u8>, Size)>> {
    let area = shapes.iter().map(|laid| {
        let scene = renderer.scene(laid);
        let size = laid.transform.bounds;
        let bounds = Rect::new(0.0, 0.0, emu_to_pixels(size.width), emu_to_pixels(size.height));
        bounds.union(scene.bounds()).transform_to_aabb(laid.to_sheet())
    });
    let area = area.reduce(|one, two| one.union(two))?.inflate(1.0);
    let clear = Color::from_argb(0, 255, 255, 255);
    let data = png_of(area, scale, clear, |target| {
        shapes.iter().for_each(|laid| renderer.draw_laid(laid, target));
    });
    Some(data.map(|data| (data, area.size())))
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
    let (data, size) = shapes_png(renderer, &editor.selected(), SCALE)?.ok()?;
    Some((data.into(), size))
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
