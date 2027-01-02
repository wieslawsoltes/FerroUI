//! Pictures in TIFF, which programs on a Mac often put into documents and which no backend reads:
//! the forms with strips and with tiles of up to 16 bits for each part of a color, without
//! compression or packed with LZW, Deflate or PackBits. Those of a fax or with JPEG inside are not
//! read.

use flate2::read::ZlibDecoder;
use std::io::Read;

/// The pixels of a picture as straight RGBA, row by row.
pub(super) struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    /// Pixels for each inch across and down.
    pub resolution: (f64, f64),
}

/// More pixels than this are not read: a damaged file can say anything.
const LARGEST: u64 = 120_000_000;

struct Reader<'a> {
    data: &'a [u8],
    is_big: bool,
}

/// An entry of a directory.
struct Field {
    tag: u16,
    kind: u16,
    count: u32,
    /// Where its values are.
    place: usize,
}

impl Reader<'_> {
    fn bytes<const COUNT: usize>(&self, place: usize) -> Option<[u8; COUNT]> {
        self.data.get(place..place.checked_add(COUNT)?)?.try_into().ok()
    }

    fn short(&self, place: usize) -> Option<u16> {
        let bytes = self.bytes(place)?;
        Some(if self.is_big { u16::from_be_bytes(bytes) } else { u16::from_le_bytes(bytes) })
    }

    fn long(&self, place: usize) -> Option<u32> {
        let bytes = self.bytes(place)?;
        Some(if self.is_big { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) })
    }

    /// The entries of the first directory, which is the first page.
    fn fields(&self) -> Option<Vec<Field>> {
        let start = self.long(4)? as usize;
        let count = usize::from(self.short(start)?);
        let field = |index: usize| {
            let at = start + 2 + index * 12;
            let (tag, kind, count) = (self.short(at)?, self.short(at + 2)?, self.long(at + 4)?);
            let size = match kind {
                1 | 2 | 6 | 7 => 1,
                3 | 8 => 2,
                4 | 9 | 11 => 4,
                _ => 8,
            };
            // Up to four bytes are in the entry itself.
            let is_inside = u64::from(count) * size <= 4;
            let place = if is_inside { at + 8 } else { self.long(at + 8)? as usize };
            Some(Field { tag, kind, count, place })
        };
        Some((0..count).map_while(field).collect())
    }

    fn values(&self, field: &Field) -> Vec<u32> {
        let value = |index: u32| match field.kind {
            1 => self.data.get(field.place + index as usize).copied().map(u32::from),
            3 => self.short(field.place + index as usize * 2).map(u32::from),
            4 => self.long(field.place + index as usize * 4),
            _ => None,
        };
        (0..field.count).map_while(value).collect()
    }

    fn ratio(&self, field: &Field) -> Option<f64> {
        let (above, below) = (self.long(field.place)?, self.long(field.place + 4)?);
        (below != 0).then(|| f64::from(above) / f64::from(below))
    }
}

/// The resolution and the orientation that a file says. The data of a camera in a photo has the same
/// form.
pub(super) fn head(data: &[u8]) -> Option<(Option<(f64, f64)>, u32)> {
    let reader = Reader { data, is_big: data.starts_with(b"MM") };
    let fields = reader.fields()?;
    let field = |tag: u16| fields.iter().find(|field| field.tag == tag);
    let number = |tag: u16| field(tag).and_then(|field| reader.values(field).first().copied());
    let unit = match number(296) {
        Some(1) => None,
        Some(3) => Some(2.54),
        _ => Some(1.0),
    };
    let resolution = |tag: u16| Some(field(tag).and_then(|field| reader.ratio(field))? * unit?);
    Some((resolution(282).zip(resolution(283)), number(274).unwrap_or(1)))
}

fn unpack_bits(data: &[u8], length: usize) -> Vec<u8> {
    let mut result = Vec::with_capacity(length);
    let mut rest = data.iter().copied();
    while result.len() < length {
        let Some(head) = rest.next() else { break };
        match head {
            0..=127 => result.extend(rest.by_ref().take(usize::from(head) + 1)),
            128 => {}
            _ => {
                let Some(value) = rest.next() else { break };
                result.extend(std::iter::repeat_n(value, 257 - usize::from(head)));
            }
        }
    }
    result
}

fn unpack_lzw(data: &[u8], length: usize) -> Vec<u8> {
    const CLEAR: usize = 256;
    const END: usize = 257;
    // Each code is the piece of the result where it was seen first.
    let mut codes: Vec<(usize, usize)> = Vec::with_capacity(4096);
    let mut result: Vec<u8> = Vec::with_capacity(length);
    let (mut bits, mut held, mut width) = (0_u32, 0, 9);
    let mut last: Option<(usize, usize)> = None;
    for byte in data {
        bits = bits << 8 | u32::from(*byte);
        held += 8;
        if held < width {
            continue;
        }
        held -= width;
        let code = (bits >> held) as usize & ((1 << width) - 1);
        bits &= (1 << held) - 1;
        match code {
            CLEAR => {
                codes.clear();
                (width, last) = (9, None);
                continue;
            }
            END => break,
            _ => {}
        }
        let start = result.len();
        if let Some((from, count)) = last {
            // The piece before with the first byte of this one.
            codes.push((from, count + 1));
        }
        if code < CLEAR {
            result.push(code as u8);
        } else {
            let Some((from, count)) = codes.get(code - END - 1).copied() else { break };
            for index in from..from + count {
                let Some(value) = result.get(index).copied() else { break };
                result.push(value);
            }
        }
        last = Some((start, result.len() - start));
        // The width grows one code early.
        width = match codes.len() + END + 1 {
            ..=510 => 9,
            511..=1022 => 10,
            1023..=2046 => 11,
            _ => 12,
        };
        if result.len() >= length {
            break;
        }
    }
    result
}

/// How the numbers of a picture are laid out.
struct Layout {
    width: usize,
    height: usize,
    /// The bits of each number.
    depth: usize,
    /// The numbers of each pixel.
    samples: usize,
    is_planar: bool,
    compression: u32,
    /// Each number is the difference to the one of the pixel before.
    is_difference: bool,
    /// The size of a strip or of a tile.
    block: (usize, usize),
}

/// The numbers of all pixels with 8 bits each, or as they are where there are less.
fn samples(reader: &Reader<'_>, layout: &Layout, offsets: &[u32], counts: &[u32]) -> Option<Vec<u8>> {
    let Layout { width, height, depth, samples, .. } = *layout;
    let mut result = vec![0; width * height * samples];
    let (columns, rows) = (width.div_ceil(layout.block.0), height.div_ceil(layout.block.1));
    let (planes, together) = if layout.is_planar { (samples, 1) } else { (1, samples) };
    let row_bytes = (layout.block.0 * together * depth).div_ceil(8);
    for (index, offset) in offsets.iter().enumerate().take(columns * rows * planes) {
        let (plane, index) = (index / (columns * rows), index % (columns * rows));
        let (left, top) = (index % columns * layout.block.0, index / columns * layout.block.1);
        let lines = match layout.block.0 == width {
            true => layout.block.1.min(height - top),
            false => layout.block.1,
        };
        let start = *offset as usize;
        let end = counts.get(index + plane * columns * rows).map_or(reader.data.len(), |count| start + *count as usize);
        let data = reader.data.get(start..end.min(reader.data.len()))?;
        let length = row_bytes * lines;
        let mut block = match layout.compression {
            1 => data.to_vec(),
            5 => unpack_lzw(data, length),
            8 | 32_946 => {
                let mut block = Vec::with_capacity(length);
                // What could be read of a damaged strip is shown.
                let _ = ZlibDecoder::new(data).take(length as u64).read_to_end(&mut block);
                block
            }
            32_773 => unpack_bits(data, length),
            _ => return None,
        };
        block.resize(length, 0);
        for (line, row) in block.chunks_exact_mut(row_bytes).enumerate().take(height - top) {
            if layout.is_difference && depth == 8 {
                for index in together..row.len() {
                    row[index] = row[index].wrapping_add(row[index - together]);
                }
            } else if layout.is_difference && depth == 16 {
                for index in together..row.len() / 2 {
                    let value = |row: &[u8], index: usize| match reader.is_big {
                        true => u16::from_be_bytes([row[index * 2], row[index * 2 + 1]]),
                        false => u16::from_le_bytes([row[index * 2], row[index * 2 + 1]]),
                    };
                    let sum = value(row, index).wrapping_add(value(row, index - together));
                    let sum = if reader.is_big { sum.to_be_bytes() } else { sum.to_le_bytes() };
                    row[index * 2..index * 2 + 2].copy_from_slice(&sum);
                }
            }
            for column in 0..layout.block.0.min(width - left) {
                for part in 0..together {
                    let index = column * together + part;
                    let value = match depth {
                        8 => row[index],
                        16 => row[index * 2 + usize::from(!reader.is_big)],
                        _ => {
                            let bit = index * depth;
                            row[bit / 8] >> (8 - depth - bit % 8) & ((1 << depth) - 1)
                        }
                    };
                    result[((top + line) * width + left + column) * samples + plane + part] = value;
                }
            }
        }
    }
    Some(result)
}

/// The first picture of a file. `None` when it is no TIFF, or in a form that is not read.
pub(super) fn read(data: &[u8]) -> Option<Picture> {
    let is_big = match data.get(..4)? {
        b"II*\0" => false,
        b"MM\0*" => true,
        _ => return None,
    };
    let reader = Reader { data, is_big };
    let fields = reader.fields()?;
    let field = |tag: u16| fields.iter().find(|field| field.tag == tag);
    let list = |tag: u16| field(tag).map(|field| reader.values(field)).unwrap_or_default();
    let number = |tag: u16| list(tag).first().copied();
    let (width, height) = (number(256)?, number(257)?);
    let is_sane = width > 0 && height > 0 && u64::from(width) * u64::from(height) <= LARGEST;
    let (samples_of_pixel, depths) = (number(277).unwrap_or(1) as usize, list(258));
    let depth = depths.first().copied().unwrap_or(1) as usize;
    let is_known = matches!(depth, 1 | 2 | 4 | 8 | 16) && depths.iter().all(|other| *other as usize == depth);
    // The fourth kind of numbers are integers; others have fractions.
    if !is_sane || !is_known || !(1..=8).contains(&samples_of_pixel) || number(339).is_some_and(|kind| kind != 1) {
        return None;
    }
    let is_tiled = field(322).is_some();
    let block = match is_tiled {
        true => (number(322)?.min(65_536), number(323)?.min(65_536)),
        false => (width, number(278).unwrap_or(height).min(height)),
    };
    if block.0 == 0 || block.1 == 0 {
        return None;
    }
    let layout = Layout {
        width: width as usize,
        height: height as usize,
        depth,
        samples: samples_of_pixel,
        is_planar: number(284) == Some(2) && samples_of_pixel > 1,
        compression: number(259).unwrap_or(1),
        is_difference: number(317) == Some(2),
        block: (block.0 as usize, block.1 as usize),
    };
    let (offsets, counts) = if is_tiled { (list(324), list(325)) } else { (list(273), list(279)) };
    let samples = samples(&reader, &layout, &offsets, &counts)?;
    let photometric = number(262).unwrap_or(1);
    let colors = match photometric {
        0 | 1 | 3 => 1,
        2 => 3,
        5 => 4,
        _ => return None,
    };
    if samples_of_pixel < colors {
        return None;
    }
    // The values of an entry of a palette are one after the other for each color.
    let palette = list(320);
    let entries = 1 << depth.min(8);
    if photometric == 3 && palette.len() < entries * 3 {
        return None;
    }
    let highest = (1_u32 << depth.min(8)) - 1;
    let full = |value: u8| (u32::from(value) * 255 / highest) as u8;
    let extra = (samples_of_pixel > colors).then(|| number(338).unwrap_or(0));
    let mut pixels = Vec::with_capacity(layout.width * layout.height * 4);
    for pixel in samples.chunks_exact(samples_of_pixel) {
        let mut color = match photometric {
            0 => [255 - full(pixel[0]); 3],
            1 => [full(pixel[0]); 3],
            2 => [full(pixel[0]), full(pixel[1]), full(pixel[2])],
            3 => [0, 1, 2].map(|part| (palette[part * entries + usize::from(pixel[0])] >> 8) as u8),
            _ => [0, 1, 2].map(|part| {
                let ink = |index: usize| 255 - u32::from(full(pixel[index]));
                ((ink(part) * ink(3) + 127) / 255) as u8
            }),
        };
        let alpha = match extra {
            Some(1 | 2) => full(pixel[colors]),
            _ => 255,
        };
        if extra == Some(1) && alpha != 0 && alpha != 255 {
            // The colors are multiplied with it.
            let alpha = u32::from(alpha);
            color = color.map(|value| ((u32::from(value) * 255 + alpha / 2) / alpha).min(255) as u8);
        }
        pixels.extend([color[0], color[1], color[2], alpha]);
    }
    let resolution = head(data).and_then(|(resolution, _)| resolution);
    let resolution = resolution.filter(|(across, down)| *across > 0.0 && *down > 0.0).unwrap_or((96.0, 96.0));
    Some(Picture { width, height, pixels, resolution })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file with one strip.
    fn file(is_big: bool, tags: &[(u16, &[u32])], strip: &[u8]) -> Vec<u8> {
        let short = |value: u16| if is_big { value.to_be_bytes() } else { value.to_le_bytes() };
        let long = |value: u32| if is_big { value.to_be_bytes() } else { value.to_le_bytes() };
        let mut tags: Vec<(u16, Vec<u32>)> = tags.iter().map(|(tag, values)| (*tag, values.to_vec())).collect();
        tags.extend([(273, vec![8]), (279, vec![strip.len() as u32])]);
        let directory = 8 + strip.len() as u32;
        let mut end = directory + 2 + tags.len() as u32 * 12 + 4;
        let mut data = if is_big { b"MM\0*".to_vec() } else { b"II*\0".to_vec() };
        data.extend(long(directory));
        data.extend(strip);
        data.extend(short(tags.len() as u16));
        let mut after = Vec::new();
        for (tag, values) in &tags {
            data.extend(short(*tag));
            data.extend(short(4));
            data.extend(long(values.len() as u32));
            match &values[..] {
                [value] => data.extend(long(*value)),
                values => {
                    data.extend(long(end));
                    end += values.len() as u32 * 4;
                    after.extend(values.iter().flat_map(|value| long(*value)));
                }
            }
        }
        data.extend(long(0));
        data.extend(after);
        data
    }

    const COLORS: &[(u16, &[u32])] = &[(256, &[2]), (257, &[2]), (258, &[8, 8, 8]), (262, &[2]), (277, &[3])];

    fn with(tags: &[(u16, &'static [u32])]) -> Vec<(u16, &'static [u32])> {
        COLORS.iter().chain(tags).copied().collect()
    }

    #[test]
    fn strips_are_unpacked() {
        let plain: Vec<u8> = (1..=12).collect();
        let expected = [1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255];
        for is_big in [false, true] {
            let picture = read(&file(is_big, COLORS, &plain)).unwrap();
            assert_eq!((picture.width, picture.height, picture.resolution), (2, 2, (96.0, 96.0)));
            assert_eq!(picture.pixels, expected);
        }
        let mut packed = vec![11];
        packed.extend(&plain);
        assert_eq!(read(&file(false, &with(&[(259, &[32_773])]), &packed)).unwrap().pixels, expected);
        // Each row begins anew with its differences.
        let differences = [1, 2, 3, 3, 3, 3, 7, 8, 9, 3, 3, 3];
        let tags = with(&[(317, &[2])]);
        assert_eq!(read(&file(false, &tags, &differences)).unwrap().pixels, expected);
        let mut encoder = flate2::read::ZlibEncoder::new(&plain[..], flate2::Compression::fast());
        let mut deflated = Vec::new();
        encoder.read_to_end(&mut deflated).unwrap();
        assert_eq!(read(&file(true, &with(&[(259, &[8])]), &deflated)).unwrap().pixels, expected);
    }

    #[test]
    fn lzw_is_unpacked_through_all_widths() {
        // A plain encoder, to have codes of every width.
        let data: Vec<u8> = (0..40_000_u32).map(|index| (index * index / 7 % 251) as u8).collect();
        let (mut bits, mut held, mut out) = (0_u64, 0, Vec::new());
        let mut put = |code: u32, width: u32, out: &mut Vec<u8>| {
            bits = bits << width | u64::from(code);
            held += width;
            while held >= 8 {
                held -= 8;
                out.push((bits >> held) as u8);
                bits &= (1 << held) - 1;
            }
        };
        let mut known = std::collections::HashMap::new();
        let mut width = 9;
        put(256, 9, &mut out);
        let mut piece: Vec<u8> = Vec::new();
        let code = |known: &std::collections::HashMap<Vec<u8>, u32>, piece: &[u8]| match piece {
            [one] => u32::from(*one),
            piece => known[piece],
        };
        for byte in &data {
            let mut longer = piece.clone();
            longer.push(*byte);
            if longer.len() == 1 || known.contains_key(&longer) {
                piece = longer;
                continue;
            }
            put(code(&known, &piece), width, &mut out);
            known.insert(longer, 258 + known.len() as u32);
            width = match 257 + known.len() {
                ..=510 => 9,
                511..=1022 => 10,
                1023..=2046 => 11,
                _ => 12,
            };
            if known.len() == 4094 - 257 {
                put(256, width, &mut out);
                known.clear();
                width = 9;
            }
            piece = vec![*byte];
        }
        put(code(&known, &piece), width, &mut out);
        put(257, width, &mut out);
        put(0, 7, &mut out);
        assert_eq!(unpack_lzw(&out, data.len()), data);
    }

    #[test]
    fn grays_palettes_and_inks_are_read() {
        let black_and_white = [(256, &[3][..]), (257, &[1]), (262, &[0])];
        let pixels = read(&file(false, &black_and_white, &[0b0100_0000])).unwrap().pixels;
        assert_eq!(pixels, [255, 255, 255, 255, 0, 0, 0, 255, 255, 255, 255, 255]);
        let palette = [0, 0xFF00, 0, 0, 0, 0, 0x8000, 0, 0, 0, 0, 0x1000];
        let tags = [(256, &[2][..]), (257, &[1]), (258, &[2]), (262, &[3]), (320, &palette)];
        assert_eq!(read(&file(false, &tags, &[0b0111_0000])).unwrap().pixels, [255, 0, 0, 255, 0, 0, 16, 255]);
        let tags = [(256, &[1][..]), (257, &[1]), (258, &[8, 8, 8, 8]), (262, &[5]), (277, &[4])];
        assert_eq!(read(&file(false, &tags, &[255, 0, 0, 128])).unwrap().pixels, [0, 127, 127, 255]);
        // With the alpha multiplied, in 16 bits.
        let tags = [(256, &[1][..]), (257, &[1]), (258, &[16, 16]), (262, &[1]), (277, &[2]), (338, &[1])];
        assert_eq!(read(&file(true, &tags, &[64, 0, 128, 0])).unwrap().pixels, [128, 128, 128, 128]);
    }

    #[test]
    fn damaged_files_are_refused_or_read_in_part() {
        let whole = file(false, COLORS, &(1..=12).collect::<Vec<u8>>());
        for end in 0..whole.len() {
            let _ = read(&whole[..end]);
        }
        for index in 0..whole.len() {
            let mut damaged = whole.clone();
            damaged[index] ^= 0x7F;
            let _ = read(&damaged);
        }
        let huge = [(256, &[u32::MAX][..]), (257, &[u32::MAX]), (262, &[1])];
        assert!(read(&file(false, &huge, &[0])).is_none());
    }
}
