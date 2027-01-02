//! Colors, texts, edges and pictures of the controls of forms.
//!
//! Forms have the colors of Windows, as their files name them, and not those of the theme of the
//! application: who designs a form sees what its users see.

use crate::style::brush;
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::media::immutable::{ImmutableDashStyle, ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::text_formatting::{TextLayout, TextLayoutOptions};
use ferroui_base::media::{
    Color, DrawingContext, FontFamily, FontStretch, FontStyle, FontWeight, IPen, PenLineCap, PenLineJoin, TextAlignment,
    TextDecorationCollection, TextDecorations, TextTrimming, TextWrapping, Typeface,
};
use ferroui_base::platform::{render_interface, AlphaFormat, PixelFormats};
use ferroui_base::{Matrix, PixelSize, Point, Rect, Size, Vector};
use ferroui_drawingml::drawing::{Image, ImageCache, ImageContent};
use ferroui_visualbasic_forms::FormItem;
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::rc::Rc;

/// Pixels of a point, which is the unit of forms of Office.
pub(crate) const PIXELS: f64 = 96.0 / 72.0;

/// The colors of the system by their numbers.
const SYSTEM: [u32; 31] = [
    0xC8C8C8, 0x000000, 0x99B4D1, 0xBFCDDB, 0xF0F0F0, 0xFFFFFF, 0x646464, 0x000000, 0x000000, 0x000000, 0xB4B4B4, 0xF4F7FC,
    0xABABAB, 0x0078D7, 0xFFFFFF, 0xF0F0F0, 0xA0A0A0, 0x6D6D6D, 0x000000, 0x000000, 0xFFFFFF, 0x696969, 0xE3E3E3, 0x000000,
    0xFFFFE1, 0xF0F0F0, 0x0066CC, 0xB9D1EA, 0xD7E4F2, 0x3399FF, 0xF0F0F0,
];

pub(crate) const FACE: i32 = 0x8000_000Fu32 as i32;
pub(crate) const HIGHLIGHT: u32 = 0xFF00_78D7;
pub(crate) const GRAY_TEXT: u32 = 0xFF6D_6D6D;
pub(crate) const SHADOW: u32 = 0xFFA0_A0A0;
pub(crate) const DARK: u32 = 0xFF69_6969;
pub(crate) const LIGHT: u32 = 0xFFE3_E3E3;
pub(crate) const WHITE: u32 = 0xFFFF_FFFF;

/// The names of the colors of the system in the order of their numbers.
#[cfg(feature = "editor")]
pub(crate) const SYSTEM_NAMES: [&str; 25] = [
    "Scroll Bars",
    "Desktop",
    "Active Title Bar",
    "Inactive Title Bar",
    "Menu Bar",
    "Window Background",
    "Window Frame",
    "Menu Text",
    "Window Text",
    "Active Title Bar Text",
    "Active Border",
    "Inactive Border",
    "Application Workspace",
    "Highlight",
    "Highlight Text",
    "Button Face",
    "Button Shadow",
    "Disabled Text",
    "Button Text",
    "Inactive Title Bar Text",
    "Button Highlight",
    "Button Dark Shadow",
    "Button Light Shadow",
    "Tooltip Text",
    "Tooltip",
];

/// A color of a form, `&H00BBGGRR` or `&H800000NN` for one of the system, as `0xAARRGGBB`.
pub(crate) fn color_of(color: i32) -> u32 {
    let color = color as u32;
    if color & 0x8000_0000 != 0 {
        return 0xFF00_0000 | SYSTEM.get((color & 0xFF) as usize).copied().unwrap_or(0xF0F0F0);
    }
    0xFF00_0000 | (color & 0xFF) << 16 | (color & 0xFF00) | (color >> 16) & 0xFF
}

/// The number that a color `0xRRGGBB` has in a form.
#[cfg(feature = "editor")]
pub(crate) fn number_of(color: u32) -> i32 {
    ((color & 0xFF) << 16 | (color & 0xFF00) | (color >> 16) & 0xFF) as i32
}

/// The color of a property.
pub(crate) fn color(item: &FormItem, name: &str) -> u32 {
    color_of(item.whole(name))
}

pub(crate) fn pen(color: u32, width: f64) -> Rc<dyn IPen> {
    pen_with(color, width, None)
}

pub(crate) fn pen_with(color: u32, width: f64, dashes: Option<Rc<ImmutableDashStyle>>) -> Rc<dyn IPen> {
    let brush = Rc::new(ImmutableSolidColorBrush::new(Color::from_uint32(color)));
    Rc::new(ImmutablePen::new(Some(brush), width, dashes, PenLineCap::Flat, PenLineJoin::Miter, 10.0))
}

pub(crate) fn fill(context: &mut DrawingContext, color: u32, area: Rect) {
    if area.width > 0.0 && area.height > 0.0 && color >> 24 != 0 {
        context.fill_rectangle(&brush(color), area, 0.0);
    }
}

/// A line of one pixel at the inner side of the edge of an area.
pub(crate) fn outline(context: &mut DrawingContext, color: u32, area: Rect) {
    if area.width >= 1.0 && area.height >= 1.0 {
        context.draw_rectangle_outline(&pen(color, 1.0), area.deflate(0.5), 0.0);
    }
}

/// Lines at the left and top, and others at the right and bottom.
fn bevel(context: &mut DrawingContext, light: u32, dark: u32, area: Rect) {
    fill(context, light, Rect::new(area.x, area.y, area.width, 1.0));
    fill(context, light, Rect::new(area.x, area.y, 1.0, area.height));
    fill(context, dark, Rect::new(area.x, area.bottom() - 1.0, area.width, 1.0));
    fill(context, dark, Rect::new(area.right() - 1.0, area.y, 1.0, area.height));
}

/// Draws the edge of a control with `SpecialEffect`, and gives what is inside.
pub(crate) fn edge(context: &mut DrawingContext, item: &FormItem, area: Rect) -> Rect {
    let inner = inside_edge(item, area);
    if item.whole("BorderStyle") == 1 {
        outline(context, color(item, "BorderColor"), area);
        return inner;
    }
    let ((light, dark), (light2, dark2)) = match item.whole("SpecialEffect") {
        1 => ((LIGHT, DARK), (WHITE, SHADOW)),
        2 => ((SHADOW, WHITE), (DARK, LIGHT)),
        3 => ((SHADOW, WHITE), (WHITE, SHADOW)),
        6 => ((WHITE, SHADOW), (SHADOW, WHITE)),
        _ => return inner,
    };
    bevel(context, light, dark, area);
    bevel(context, light2, dark2, area.deflate(1.0));
    inner
}

/// What is inside the edge of a control.
pub(crate) fn inside_edge(item: &FormItem, area: Rect) -> Rect {
    let has = |name: &str| item.class().property(name).is_some();
    let width = match () {
        () if has("BorderStyle") && item.whole("BorderStyle") == 1 => 1.0,
        () if has("SpecialEffect") && item.whole("SpecialEffect") != 0 => 2.0,
        () => 0.0,
    };
    shrink(area, width)
}

/// An area that is smaller at each side, and never less than nothing.
pub(crate) fn shrink(area: Rect, by: f64) -> Rect {
    let by = by.min(area.width / 2.0).min(area.height / 2.0).max(0.0);
    area.deflate(by)
}

/// The font of a control with its size in pixels.
pub(crate) struct Lettering {
    pub face: Typeface,
    pub size: f64,
    pub decorations: Option<TextDecorationCollection>,
}

/// The families that stand in for those of Windows, where they are not there.
fn family_of(name: &str) -> String {
    let others = match name.to_ascii_lowercase().as_str() {
        "courier new" | "fixedsys" | "terminal" | "consolas" => "Consolas, Menlo, DejaVu Sans Mono, monospace",
        "times new roman" | "ms serif" => "Times New Roman, Liberation Serif, serif",
        _ => "Tahoma, Segoe UI, DejaVu Sans, sans-serif",
    };
    format!("{name}, {others}")
}

pub(crate) fn lettering(item: &FormItem, scale: f64) -> Lettering {
    let font = item.font();
    let slant = if font.is_italic { FontStyle::Italic } else { FontStyle::Normal };
    let weight = FontWeight(font.weight.clamp(1, 999));
    let family = FontFamily::new(&family_of(&font.name));
    let mut decorations = Vec::new();
    if font.is_underlined {
        decorations.extend(TextDecorations::underline().iter());
    }
    if font.is_struck {
        decorations.extend(TextDecorations::strikethrough().iter());
    }
    Lettering {
        face: Typeface::with_style(family, slant, weight, FontStretch::Normal),
        size: (font.size * 96.0 / 72.0 * scale).clamp(1.0, 2_000.0),
        decorations: (!decorations.is_empty()).then(|| TextDecorationCollection::from_items(decorations)),
    }
}

/// The title of a window in a designer.
#[cfg(feature = "editor")]
pub(crate) fn lay_out_title(text: &str, width: f64) -> TextLayout {
    let family = FontFamily::new("Segoe UI, Tahoma, Arial, Liberation Sans, sans-serif");
    let face = Typeface::with_style(family, FontStyle::Normal, FontWeight(400), FontStretch::Normal);
    Lettering { face, size: 12.0, decorations: None }.line(text, 0xFF00_0000, width)
}

/// How a text is laid out.
#[derive(Clone, Copy)]
pub(crate) struct Writing {
    pub color: u32,
    /// `fmTextAlign`
    pub align: i32,
    pub wraps: bool,
    pub width: f64,
}

impl Lettering {
    pub fn lay_out(&self, text: &str, writing: Writing) -> TextLayout {
        let options = TextLayoutOptions {
            font_size: self.size,
            foreground: Some(brush(writing.color)),
            text_alignment: match writing.align {
                2 => TextAlignment::Center,
                3 => TextAlignment::Right,
                _ => TextAlignment::Left,
            },
            text_wrapping: if writing.wraps { TextWrapping::Wrap } else { TextWrapping::NoWrap },
            text_decorations: self.decorations.clone(),
            max_width: if writing.width > 0.0 { writing.width } else { f64::INFINITY },
            ..TextLayoutOptions::default()
        };
        TextLayout::new(text, self.face.clone(), options)
    }

    /// A text in one line that ends with dots where it has no space.
    pub fn line(&self, text: &str, color: u32, width: f64) -> TextLayout {
        let options = TextLayoutOptions {
            font_size: self.size,
            foreground: Some(brush(color)),
            text_trimming: Some(<dyn TextTrimming>::none()),
            max_width: width.max(0.0),
            max_lines: 1,
            ..TextLayoutOptions::default()
        };
        TextLayout::new(text, self.face.clone(), options)
    }

    /// The height of a line, in whole pixels.
    pub fn line_height(&self) -> f64 {
        self.lay_out("Xg", Writing { color: 0, align: 1, wraps: false, width: 0.0 }).height().ceil().max(1.0)
    }
}

/// Draws a text, and the line below the letter of its access key.
pub(crate) fn write(context: &mut DrawingContext, layout: &TextLayout, at: Point, key: Option<usize>, color: u32) {
    layout.draw(context, at);
    if let Some(key) = key {
        let place = layout.hit_test_text_position(key as i32);
        let end = layout.hit_test_text_position(key as i32 + 1);
        let width = if end.y == place.y && end.x > place.x { end.x - place.x } else { 6.0 };
        let line = Rect::new((at.x + place.x).round(), (at.y + place.bottom() - 2.0).round(), width.round().max(3.0), 1.0);
        fill(context, color, line);
    }
}

/// The place of the letter of an access key in a text, in units of UTF-16. The same letter in
/// another case counts only where there is no better one.
pub(crate) fn place_of_key(text: &str, key: &str) -> Option<usize> {
    let key = key.chars().next()?;
    let places = || text.char_indices();
    let same = places().find(|(_, own)| *own == key);
    let found = same.or_else(|| places().find(|(_, own)| own.to_lowercase().eq(key.to_lowercase())))?;
    Some(text[..found.0].encode_utf16().count())
}

/// The pictures of forms, each read once.
#[derive(Default)]
pub(crate) struct Pictures {
    images: ImageCache,
    known: RefCell<FxHashMap<usize, Known>>,
}

/// The bytes of a picture, which keep its address, and what they are.
type Known = (Rc<[u8]>, Option<Rc<Bitmap>>);

impl Pictures {
    pub fn new() -> Self {
        let images = ImageCache::default();
        images.add_vector_reader(ferroui_metafile::vector_reader());
        Self { images, known: RefCell::default() }
    }

    /// The picture that a property of a control has.
    pub fn of(&self, item: &FormItem, name: &str) -> Option<Rc<Bitmap>> {
        let data = item.picture(name).filter(|data| !data.is_empty())?;
        let address = data.as_ptr() as usize;
        if let Some((_, known)) = self.known.borrow().get(&address) {
            return known.clone();
        }
        let found = self.read(&data);
        self.known.borrow_mut().insert(address, (data, found.clone()));
        found
    }

    fn read(&self, data: &[u8]) -> Option<Rc<Bitmap>> {
        let data = match icon(data) {
            Some(Icon::File(file)) => file,
            Some(Icon::Pixels(pixels, size)) => {
                let dpi = Vector::new(96.0, 96.0);
                let stride = size.width * 4;
                let format = PixelFormats::BGRA8888;
                return Some(Rc::new(Bitmap::from_pixels(format, AlphaFormat::Unpremul, &pixels, size, dpi, stride)));
            }
            None => data.to_vec(),
        };
        let content_type = if data.starts_with(b"BM") { "image/bmp" } else { "image/png" };
        let image = Image { data: data.into(), content_type: content_type.into() };
        match self.images.decode(&image, &*render_interface())? {
            ImageContent::Bitmap(bitmap) => Some(bitmap),
            ImageContent::Vector(scene, size) => {
                // Twice as large, for screens with small pixels.
                let pixels = |length: f64| (length * 2.0).ceil().clamp(1.0, 4_096.0) as i32;
                let pixel_size = PixelSize::new(pixels(size.width), pixels(size.height));
                let target = render_interface().create_render_target_bitmap(pixel_size, Vector::new(192.0, 192.0));
                let mut context = target.create_drawing_context();
                context.clear(Color::from_uint32(0));
                context.set_transform(Matrix::create_scale(2.0, 2.0));
                scene.draw_to(&mut *context);
                context.dispose();
                Some(Rc::new(Bitmap::from_impl(target)))
            }
        }
    }
}

/// What a picture of an icon is.
enum Icon {
    /// A file that other readers know.
    File(Vec<u8>),
    /// Blue, green, red and alpha, line by line.
    Pixels(Vec<u8>, PixelSize),
}

/// The largest picture of an icon or a cursor.
fn icon(data: &[u8]) -> Option<Icon> {
    let short = |at: usize| Some(usize::from(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?)));
    let long = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize);
    if short(0)? != 0 || !matches!(short(2)?, 1 | 2) {
        return None;
    }
    let count = short(4)?;
    let entries = (0..count).filter_map(|at| {
        let width = *data.get(6 + at * 16)?;
        let (length, start) = (long(6 + at * 16 + 8)?, long(6 + at * 16 + 12)?);
        Some((if width == 0 { 256 } else { u32::from(width) }, length, data.get(start..start.checked_add(length)?)?))
    });
    let (_, _, picture) = entries.max_by_key(|own| (own.0, own.1))?;
    if picture.starts_with(b"\x89PNG") {
        return Some(Icon::File(picture.to_vec()));
    }
    // A bitmap with a mask below its colors.
    let long = |at: usize| Some(i32::from_le_bytes(picture.get(at..at + 4)?.try_into().ok()?));
    let (width, height) = (usize::try_from(long(4)?).ok()?, usize::try_from(long(8)?).ok()? / 2);
    let bits = usize::from(u16::from_le_bytes(picture.get(14..16)?.try_into().ok()?));
    if width == 0 || height == 0 || width > 1_024 || height > 1_024 {
        return None;
    }
    let colors = if bits <= 8 { 1usize << bits } else { 0 };
    let palette = picture.get(40..40 + colors * 4)?;
    let pixels = picture.get(40 + colors * 4..)?;
    let (row, mask_row) = ((width * bits).div_ceil(32) * 4, width.div_ceil(32) * 4);
    let mask = pixels.get(row * height..).unwrap_or_default();
    let pixel = |x: usize, y: usize| -> Option<[u8; 4]> {
        let line = pixels.get(row * y..)?;
        let own = match bits {
            1 | 4 | 8 => {
                let byte = usize::from(*line.get(x * bits / 8)?);
                let at = byte >> (8 - bits - x * bits % 8) & (colors - 1);
                let own = palette.get(at * 4..at * 4 + 3)?;
                [own[0], own[1], own[2], 255]
            }
            24 => line.get(x * 3..x * 3 + 3).map(|own| [own[0], own[1], own[2], 255])?,
            32 => line.get(x * 4..x * 4 + 4)?.try_into().ok()?,
            _ => return None,
        };
        let is_masked = bits != 32 && mask.get(mask_row * y + x / 8).is_some_and(|own| own >> (7 - x % 8) & 1 == 1);
        Some(if is_masked { [0; 4] } else { own })
    };
    let mut all = Vec::with_capacity(width * height * 4);
    for y in (0..height).rev() {
        for x in 0..width {
            all.extend_from_slice(&pixel(x, y)?);
        }
    }
    Some(Icon::Pixels(all, PixelSize::new(width as i32, height as i32)))
}

/// Draws a picture in an area, with `PictureSizeMode`, `PictureAlignment` and `PictureTiling`.
pub(crate) fn draw_picture(context: &mut DrawingContext, item: &FormItem, picture: &Bitmap, area: Rect, scale: f64) {
    let size = Size::new(picture.size().width * scale, picture.size().height * scale);
    if size.width < 0.5 || size.height < 0.5 || area.width <= 0.0 || area.height <= 0.0 {
        return;
    }
    let size = match item.whole("PictureSizeMode") {
        1 => area.size(),
        3 => {
            let by = (area.width / size.width).min(area.height / size.height);
            Size::new(size.width * by, size.height * by)
        }
        _ => size,
    };
    let (x, y) = match item.whole("PictureAlignment") {
        0 => (0.0, 0.0),
        1 => (1.0, 0.0),
        3 => (0.0, 1.0),
        4 => (1.0, 1.0),
        _ => (0.5, 0.5),
    };
    let first = Point::new(area.x + (area.width - size.width) * x, area.y + (area.height - size.height) * y);
    let clip = context.push_clip(area);
    let mut draw = |at: Point| context.draw_image(picture, Rect::new(at.x, at.y, size.width, size.height));
    if item.flag("PictureTiling") && size.width >= 2.0 && size.height >= 2.0 {
        let begin = |first: f64, edge: f64, step: f64| first - ((first - edge) / step).ceil().max(0.0) * step;
        let mut y = begin(first.y, area.y, size.height);
        while y < area.bottom() {
            let mut x = begin(first.x, area.x, size.width);
            while x < area.right() {
                draw(Point::new(x, y));
                x += size.width;
            }
            y += size.height;
        }
    } else {
        draw(first);
    }
    context.pop(clip);
}
