//! Bitmaps: the device-independent bitmaps of the formats, as pixels.

use crate::bytes::Bytes;
use ferroui_graphics_contracts::Color;

/// A pixel: red, green, blue and alpha, which the colors are not multiplied with.
pub type Pixel = [u8; 4];

pub(crate) const OPAQUE: u8 = 255;
pub(crate) const CLEAR: Pixel = [0; 4];

/// An image of a metafile.
#[derive(Clone, Debug, PartialEq)]
pub enum Image {
    Pixels(Pixels),
    /// A file in the format of an image, such as JPEG or PNG, with the size that the metafile
    /// gives it.
    Encoded {
        data: Vec<u8>,
        width: u32,
        height: u32,
    },
}

impl Image {
    pub fn width(&self) -> u32 {
        match self {
            Image::Pixels(pixels) => pixels.width,
            Image::Encoded { width, .. } => *width,
        }
    }

    pub fn height(&self) -> u32 {
        match self {
            Image::Pixels(pixels) => pixels.height,
            Image::Encoded { height, .. } => *height,
        }
    }
}

/// Pixels from the top row down.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<Pixel>,
}

impl Pixels {
    /// Clear pixels, if there may be so many.
    pub(crate) fn clear(width: u32, height: u32, budget: &mut u64) -> Option<Self> {
        let count = u64::from(width) * u64::from(height);
        if count == 0 || count > *budget {
            return None;
        }
        *budget -= count;
        Some(Self {
            width,
            height,
            data: vec![CLEAR; usize::try_from(count).ok()?],
        })
    }

    pub(crate) fn rows_mut(
        &mut self,
    ) -> impl DoubleEndedIterator<Item = &mut [Pixel]> + ExactSizeIterator {
        self.data.chunks_exact_mut(self.width as usize)
    }
}

pub(crate) fn pixel(color: Color) -> Pixel {
    [color.r, color.g, color.b, color.a]
}

/// Takes back that the colors of a pixel are multiplied with its alpha.
pub(crate) fn divide_by_alpha(pixel: &mut Pixel) {
    let [red, green, blue, alpha] = *pixel;
    if alpha != 0 && alpha != OPAQUE {
        let alpha = u32::from(alpha);
        let straight = |value: u8| ((u32::from(value) * 255 + alpha / 2) / alpha).min(255) as u8;
        *pixel = [straight(red), straight(green), straight(blue), pixel[3]];
    }
}

/// A color as the formats of GDI have it: blue in the third byte.
pub(crate) fn color_ref(value: u32) -> Color {
    let [red, green, blue, _] = value.to_le_bytes();
    Color {
        a: OPAQUE,
        r: red,
        g: green,
        b: blue,
    }
}

const BI_RGB: u32 = 0;
const BI_RLE8: u32 = 1;
const BI_RLE4: u32 = 2;
const BI_BITFIELDS: u32 = 3;
const BI_JPEG: u32 = 4;
const BI_PNG: u32 = 5;
const BI_ALPHABITFIELDS: u32 = 6;

/// The color table holds indexes of the palette that is selected.
const DIB_PAL_COLORS: u32 = 1;
/// There is no color table: the pixels themselves are indexes of the palette.
const DIB_PAL_INDICES: u32 = 2;

/// A channel of a pixel: its bits, moved to the right and scaled to a byte.
#[derive(Clone, Copy, Debug, Default)]
struct Channel {
    shift: u32,
    /// The largest value.
    most: u32,
}

impl Channel {
    fn new(mask: u32) -> Self {
        let shift = mask.trailing_zeros() % 32;
        Self {
            shift,
            most: mask >> shift,
        }
    }

    fn read(self, value: u32) -> u8 {
        if self.most == 0 {
            return 0;
        }
        let value = u64::from((value >> self.shift) & self.most);
        ((value * 255 + u64::from(self.most) / 2) / u64::from(self.most)) as u8
    }
}

/// A device-independent bitmap that is not decoded yet.
#[derive(Debug)]
pub(crate) struct Dib<'a> {
    width: u32,
    height: u32,
    is_top_down: bool,
    depth: u16,
    compression: u32,
    channels: [Channel; 4],
    colors: Vec<Pixel>,
    bits: &'a [u8],
}

impl<'a> Dib<'a> {
    /// A bitmap whose pixels follow its color table.
    pub fn packed(data: &'a [u8], usage: u32, palette: &[Color]) -> Option<Self> {
        let (mut dib, rest) = Self::header(data, usage, palette)?;
        dib.bits = rest;
        Some(dib)
    }

    /// A bitmap with its header and its pixels in two places.
    pub fn parted(info: &[u8], bits: &'a [u8], usage: u32, palette: &[Color]) -> Option<Self> {
        let (dib, _) = Self::header(info, usage, palette)?;
        Some(Self { bits, ..dib })
    }

    fn header<'b>(data: &'b [u8], usage: u32, palette: &[Color]) -> Option<(Dib<'a>, &'b [u8])> {
        let mut bytes = Bytes::new(data);
        let header = bytes.u32()?;
        let is_core = header == 12;
        let (width, height, depth, mut compression, mut used) = if is_core {
            let (width, height) = (i32::from(bytes.u16()?), i32::from(bytes.u16()?));
            bytes.skip(2)?;
            (width, height, bytes.u16()?, BI_RGB, 0)
        } else if header >= 40 {
            let (width, height) = (bytes.i32()?, bytes.i32()?);
            bytes.skip(2)?;
            let (depth, compression) = (bytes.u16()?, bytes.u32()?);
            bytes.skip(12)?;
            let used = bytes.u32()?;
            (width, height, depth, compression, used)
        } else {
            return None;
        };
        if width <= 0 || height == 0 {
            return None;
        }
        let masks = {
            let mut bytes = Bytes::from(data, 40).unwrap_or(Bytes::new(&[]));
            let mut mask = || bytes.u32().unwrap_or(0);
            let (colors, alpha) = ([mask(), mask(), mask()], mask());
            (
                colors,
                if compression == BI_ALPHABITFIELDS || header >= 56 {
                    alpha
                } else {
                    0
                },
            )
        };
        // The masks follow a header of the first version, and are a part of the later ones.
        let after = match compression {
            BI_BITFIELDS if header == 40 => 12,
            BI_ALPHABITFIELDS if header == 40 => 16,
            _ => 0,
        };
        let mut bytes = Bytes::from(data, (header as usize).checked_add(after)?)?;
        let channels = match (compression, depth) {
            (BI_BITFIELDS | BI_ALPHABITFIELDS, 16 | 32) if masks.0 != [0; 3] => {
                let ([red, green, blue], alpha) = masks;
                [red, green, blue, alpha]
            }
            (_, 16) => [0x7C00, 0x3E0, 0x1F, 0],
            _ => [0xFF_0000, 0xFF00, 0xFF, 0],
        };
        if matches!(compression, BI_BITFIELDS | BI_ALPHABITFIELDS) {
            compression = BI_RGB;
        }
        let most = if depth <= 8 { 1u32 << depth } else { 0 };
        if depth <= 8 && (used == 0 || used > most) {
            used = most;
        }
        if matches!(compression, BI_JPEG | BI_PNG) {
            // The image has its colors in itself.
            used = 0;
        }
        let size = match usage {
            DIB_PAL_COLORS => 2,
            _ if is_core => 3,
            _ => 4,
        };
        let colors = if usage == DIB_PAL_INDICES {
            if depth == 1 {
                vec![[0, 0, 0, OPAQUE], [OPAQUE; 4]]
            } else {
                palette.iter().take(256).copied().map(pixel).collect()
            }
        } else {
            // A table may end early.
            let table = bytes.take((used as usize).saturating_mul(size).min(bytes.remaining()))?;
            let color = |entry: &[u8]| match *entry {
                [low, high] => palette
                    .get(usize::from(u16::from_le_bytes([low, high])))
                    .copied()
                    .map_or([0, 0, 0, OPAQUE], pixel),
                [blue, green, red, ..] => [red, green, blue, OPAQUE],
                _ => [0, 0, 0, OPAQUE],
            };
            table.chunks_exact(size).take(256).map(color).collect()
        };
        let dib = Dib {
            width: width.unsigned_abs(),
            height: height.unsigned_abs(),
            is_top_down: height < 0,
            depth,
            compression,
            channels: channels.map(Channel::new),
            colors,
            bits: &[],
        };
        Some((dib, bytes.rest()))
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn is_top_down(&self) -> bool {
        self.is_top_down
    }

    /// Whether the bitmap has two colors and they are black and white: what such a bitmap of a
    /// device has, whose pixels take the colors of the text and its ground.
    pub fn is_mono(&self) -> bool {
        const BLACK: Pixel = [0, 0, 0, OPAQUE];
        self.depth == 1 && self.colors == [BLACK, [OPAQUE; 4]]
    }

    /// Gives the pixels of a bitmap of two colors other ones.
    pub fn recolor(&mut self, zero: Color, one: Color) {
        self.colors = vec![pixel(zero), pixel(one)];
    }

    /// Takes the alpha of a bitmap of 32 bits, which most drawing leaves out.
    pub fn use_alpha(&mut self) {
        if self.depth == 32 && self.channels[3].most == 0 {
            self.channels[3] = Channel::new(0xFF00_0000);
        }
    }

    /// A bitmap of some rows of another one, whose pixels are all there is.
    pub fn with_rows(mut self, rows: u32) -> Self {
        self.height = rows.clamp(1, self.height);
        self
    }

    pub fn decode(&self, budget: &mut u64) -> Option<Image> {
        if matches!(self.compression, BI_JPEG | BI_PNG) {
            return encoded(self.bits, self.width, self.height);
        }
        match (self.compression, self.depth) {
            (BI_RGB, 1 | 4 | 8 | 16 | 24 | 32) | (BI_RLE8, 8) | (BI_RLE4, 4) => {}
            _ => return None,
        }
        if self.bits.is_empty() {
            return None;
        }
        let mut pixels = Pixels::clear(self.width, self.height, budget)?;
        if self.compression == BI_RGB {
            self.rows(&mut pixels);
        } else {
            self.run_lengths(&mut pixels);
        }
        if !self.is_top_down {
            flip(&mut pixels);
        }
        Some(Image::Pixels(pixels))
    }

    fn color(&self, index: usize) -> Pixel {
        self.colors.get(index).copied().unwrap_or([0, 0, 0, OPAQUE])
    }

    fn rows(&self, pixels: &mut Pixels) {
        let stride = (self.width as usize * usize::from(self.depth)).div_ceil(32) * 4;
        let has_alpha = self.channels[3].most != 0;
        let from_value = |value: u32| {
            let [red, green, blue, alpha] = self.channels.map(|channel| channel.read(value));
            [red, green, blue, if has_alpha { alpha } else { OPAQUE }]
        };
        for (row, data) in pixels.rows_mut().zip(self.bits.chunks(stride)) {
            match self.depth {
                1 | 4 | 8 => {
                    let depth = usize::from(self.depth);
                    let per_byte = 8 / depth;
                    for (pixels, byte) in row.chunks_mut(per_byte).zip(data) {
                        for (index, pixel) in pixels.iter_mut().enumerate() {
                            let shift = 8 - depth * (index + 1);
                            *pixel = self.color((usize::from(*byte) >> shift) & ((1 << depth) - 1));
                        }
                    }
                }
                16 => {
                    for (pixel, value) in row.iter_mut().zip(data.as_chunks::<2>().0) {
                        *pixel = from_value(u32::from(u16::from_le_bytes(*value)));
                    }
                }
                24 => {
                    for (pixel, [blue, green, red]) in row.iter_mut().zip(data.as_chunks::<3>().0) {
                        *pixel = [*red, *green, *blue, OPAQUE];
                    }
                }
                _ => {
                    for (pixel, value) in row.iter_mut().zip(data.as_chunks::<4>().0) {
                        *pixel = from_value(u32::from_le_bytes(*value));
                    }
                }
            }
        }
    }

    /// Runs of pixels of one color, and pixels that are left out.
    fn run_lengths(&self, pixels: &mut Pixels) {
        let is_half = self.depth == 4;
        let (width, height) = (self.width as usize, self.height as usize);
        let mut bytes = Bytes::new(self.bits);
        let (mut x, mut y) = (0usize, 0usize);
        let mut put = |x: &mut usize, y: usize, color: Pixel| {
            if *x < width && y < height {
                pixels.data[y * width + *x] = color;
            }
            *x = x.saturating_add(1);
        };
        let half = |byte: u8, index: usize| {
            usize::from(if index.is_multiple_of(2) {
                byte >> 4
            } else {
                byte & 15
            })
        };
        while let (Some(count), Some(value)) = (bytes.u8(), bytes.u8()) {
            match (count, value) {
                (0, 0) => (x, y) = (0, y + 1),
                (0, 1) => break,
                (0, 2) => {
                    let (Some(right), Some(down)) = (bytes.u8(), bytes.u8()) else {
                        break;
                    };
                    (x, y) = (x + usize::from(right), y + usize::from(down));
                }
                (0, count) => {
                    let count = usize::from(count);
                    let length = if is_half { count.div_ceil(2) } else { count };
                    let Some(data) = bytes.take(length) else {
                        break;
                    };
                    for index in 0..count {
                        let color = if is_half {
                            half(data[index / 2], index)
                        } else {
                            usize::from(data[index])
                        };
                        put(&mut x, y, self.color(color));
                    }
                    // The pixels are followed by a byte when their number is odd.
                    if length % 2 == 1 && bytes.skip(1).is_none() {
                        break;
                    }
                }
                (count, value) => {
                    for index in 0..usize::from(count) {
                        let color = if is_half {
                            half(value, index)
                        } else {
                            usize::from(value)
                        };
                        put(&mut x, y, self.color(color));
                    }
                }
            }
            if y >= height {
                break;
            }
        }
    }
}

fn flip(pixels: &mut Pixels) {
    let mut rows = pixels.rows_mut();
    while let (Some(first), Some(last)) = (rows.next(), rows.next_back()) {
        first.swap_with_slice(last);
    }
}

/// An image in a format of its own.
pub(crate) fn encoded(data: &[u8], width: u32, height: u32) -> Option<Image> {
    (!data.is_empty()).then(|| Image::Encoded {
        data: data.to_vec(),
        width,
        height,
    })
}

/// A bitmap of a device, as old files have it: its rows are aligned to 16 bits and go down.
pub(crate) fn device_bitmap(
    bytes: &mut Bytes<'_>,
    skipped: usize,
    colors: (Color, Color),
    budget: &mut u64,
) -> Option<Pixels> {
    bytes.skip(2)?;
    let (width, height) = (bytes.i16()?, bytes.i16()?);
    let stride = usize::try_from(bytes.i16()?).ok()?;
    bytes.skip(1)?;
    let depth = bytes.u8()?;
    bytes.skip(skipped)?;
    let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    if stride == 0 || bytes.remaining() == 0 || !matches!(depth, 1 | 24 | 32) {
        return None;
    }
    let mut pixels = Pixels::clear(width, height, budget)?;
    let (zero, one) = (pixel(colors.0), pixel(colors.1));
    for (row, data) in pixels.rows_mut().zip(bytes.rest().chunks(stride)) {
        for (x, pixel) in row.iter_mut().enumerate() {
            *pixel = match depth {
                1 => match data.get(x / 8) {
                    Some(byte) if byte & (0x80 >> (x % 8)) != 0 => one,
                    _ => zero,
                },
                _ => {
                    let size = usize::from(depth) / 8;
                    match data.get(x * size..x * size + 3) {
                        Some([blue, green, red]) => [*red, *green, *blue, OPAQUE],
                        _ => CLEAR,
                    }
                }
            };
        }
    }
    Some(pixels)
}
