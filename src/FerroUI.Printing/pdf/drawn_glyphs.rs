//! Letters that cannot be written with their font: the sign for a letter that the font does not have, which is no text,
//! and the letters of fonts without outlines that PDF knows, such as colored emoji. They are drawn on the page.

use crate::page_recording::{picture_of, PageBrush, PageGlyph, PageGlyphRun, PageImageData};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::imaging::RenderTargetBitmap;
use ferroui_base::media::text_formatting::GlyphInfo;
use ferroui_base::media::{Color, GeometryPath, GlyphInfoList, GlyphRun, IBrush};
use ferroui_base::platform::IPlatformRenderInterface;
use ferroui_base::utilities::ReadOnlyMemory;
use ferroui_base::{FerroLocator, LocatorExtensions, PixelSize, Point, Rect, Vector};
use std::rc::Rc;

/// The size of the letters in pictures, in pixels: about that of the pictures in the fonts of emoji. The same letter is
/// the same picture at every size on the page, so the document has it once.
const PICTURE_SIZE: f64 = 128.0;

/// The most pixels in each direction that the picture of one letter has.
const MOST_PIXELS: f64 = 1024.0;

/// How a letter is on the page.
pub(super) enum Drawn {
    Shape(GeometryPath),
    Picture(PageImageData, Rect),
}

/// A run with one glyph only.
fn run_of(run: &PageGlyphRun, glyph: &PageGlyph, size: f64, origin: Point) -> Rc<GlyphRun> {
    let info = GlyphInfo::new(glyph.id, 0, size);
    let text: Vec<u16> = glyph.text.encode_utf16().collect();
    let text = ReadOnlyMemory::from(text);
    GlyphRun::new(run.font.typeface.clone(), size, text, GlyphInfoList::from(vec![info]), Some(origin), 0)
}

/// The pixels around `ink`: where they begin, and how many there are in each direction.
fn pixels_around(ink: Rect) -> Option<(Point, PixelSize)> {
    let (left, top) = (ink.x.floor(), ink.y.floor());
    let (width, height) = ((ink.x + ink.width).ceil() - left, (ink.y + ink.height).ceil() - top);
    let is_size = |length: f64| (1.0..=MOST_PIXELS).contains(&length);
    (is_size(width) && is_size(height)).then(|| (Point::new(left, top), PixelSize::new(width as i32, height as i32)))
}

/// What is drawn for a glyph of a run, nothing if it has no look or nothing here can draw it.
pub(super) fn draw(run: &PageGlyphRun, glyph: &PageGlyph) -> Option<Drawn> {
    // Without a renderer there are no pictures of letters.
    let renderer = FerroLocator::current().get_service::<dyn IPlatformRenderInterface>()?;
    let origin = run.origin + glyph.offset;
    let shape = run_of(run, glyph, run.em_size, origin);
    let outline = match glyph.id {
        0 => Some(shape.build_geometry_impl_with(&*renderer)),
        _ => shape.try_build_geometry_impl_with(&*renderer),
    };
    if let Some(path) = outline.and_then(|outline| outline.try_get_path_data()?.fill) {
        return (!path.segments.is_empty()).then_some(Drawn::Shape(path));
    }
    let letter = run_of(run, glyph, PICTURE_SIZE, Point::new(0.0, 0.0));
    let (corner, pixels) = pixels_around(letter.ink_bounds())?;
    let letter = run_of(run, glyph, PICTURE_SIZE, Point::new(-corner.x, -corner.y));
    let color = match &run.brush {
        PageBrush::Solid(color) => *color,
        _ => Color::from_rgb(0, 0, 0),
    };
    let picture = RenderTargetBitmap::with_dpi(pixels, Vector::new(96.0, 96.0));
    let mut context = picture.create_drawing_context();
    let brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(color));
    context.draw_glyph_run(Some(&brush), &letter);
    context.dispose();
    let image = picture_of(&*picture.platform_impl().item());
    picture.dispose();
    let scale = run.em_size / PICTURE_SIZE;
    let size = (f64::from(pixels.width) * scale, f64::from(pixels.height) * scale);
    let place = Rect::new(origin.x + corner.x * scale, origin.y + corner.y * scale, size.0, size.1);
    Some(Drawn::Picture(image?, place))
}
