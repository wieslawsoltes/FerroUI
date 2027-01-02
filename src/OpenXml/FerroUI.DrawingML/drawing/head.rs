//! What the file of a picture says besides its pixels: how large it is meant to be, and how the
//! camera was held.

use super::tiff;

/// The size and the turn of the picture in a file.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PictureHead {
    /// The pixels for each inch across and down, where the file says them.
    pub resolution: Option<(f64, f64)>,
    /// How far the picture has to be turned clockwise, in quarters, to be seen as it was taken. Its
    /// pixels are in the file as the camera saw them.
    pub quarters: u8,
    /// Whether the picture is mirrored from left to right before it is turned.
    pub is_mirrored: bool,
}

fn long(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn short(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

/// A resolution that a picture can have. Some files only say the form of their pixels.
fn plausible(resolution: (f64, f64)) -> Option<(f64, f64)> {
    let is_one = |value: f64| (5.0..=20_000.0).contains(&value);
    (is_one(resolution.0) && is_one(resolution.1)).then_some(resolution)
}

const INCHES_PER_METRE: f64 = 1.0 / 0.0254;

impl PictureHead {
    /// Reads the head of a picture in PNG, JPEG, TIFF or BMP. Others have none.
    pub fn read(data: &[u8]) -> Self {
        let found = match data {
            [0x89, b'P', b'N', b'G', ..] => Self::of_png(data),
            [0xFF, 0xD8, ..] => Self::of_jpeg(data),
            [b'I', b'I', b'*', 0, ..] | [b'M', b'M', 0, b'*', ..] => Self::of_tiff(data),
            [b'B', b'M', ..] => Self::of_bmp(data),
            _ => None,
        };
        found.unwrap_or_default()
    }

    fn with_resolution(across: f64, down: f64) -> Option<Self> {
        Some(Self { resolution: plausible((across, down)), ..Self::default() })
    }

    fn of_png(data: &[u8]) -> Option<Self> {
        let mut at = 8;
        loop {
            let (length, kind) = (long(data, at)? as usize, data.get(at + 4..at + 8)?);
            match kind {
                b"pHYs" => {
                    // In pixels for each metre, or only the form of a pixel.
                    let is_length = data.get(at + 16) == Some(&1);
                    let values = (f64::from(long(data, at + 8)?), f64::from(long(data, at + 12)?));
                    let of_inch = |value: f64| (value / INCHES_PER_METRE * 100.0).round() / 100.0;
                    return Self::with_resolution(of_inch(values.0), of_inch(values.1)).filter(|_| is_length);
                }
                b"IDAT" | b"IEND" => return None,
                _ => at = at.checked_add(length)?.checked_add(12)?,
            }
        }
    }

    fn of_bmp(data: &[u8]) -> Option<Self> {
        let value = |at: usize| Some(f64::from(long(data, at)?.swap_bytes()) / INCHES_PER_METRE);
        // Only the head of today has them.
        (long(data, 14)?.swap_bytes() >= 40).then(|| Self::with_resolution(value(38)?, value(42)?))?
    }

    fn of_tiff(data: &[u8]) -> Option<Self> {
        let (resolution, orientation) = tiff::head(data)?;
        let (quarters, is_mirrored) = match orientation {
            2 => (0, true),
            3 => (2, false),
            4 => (2, true),
            5 => (3, true),
            6 => (1, false),
            7 => (1, true),
            8 => (3, false),
            _ => (0, false),
        };
        Some(Self { resolution: resolution.and_then(plausible), quarters, is_mirrored })
    }

    fn of_jpeg(data: &[u8]) -> Option<Self> {
        let mut head = Self::default();
        let mut at = 2;
        // The pieces before the pixels.
        while let (Some([0xFF, kind]), Some(length)) = (data.get(at..at + 2), short(data, at + 2)) {
            let piece = data.get(at + 4..at + 2 + usize::from(length)).unwrap_or_default();
            match (kind, piece) {
                (0xE0, [b'J', b'F', b'I', b'F', 0, _, _, unit @ (1 | 2), rest @ ..]) => {
                    let unit = if *unit == 2 { 2.54 } else { 1.0 };
                    let value = |at: usize| Some(f64::from(short(rest, at)?) * unit);
                    head.resolution = value(0).zip(value(2)).and_then(plausible);
                }
                (0xE1, [b'E', b'x', b'i', b'f', 0, 0, rest @ ..]) => {
                    if let Some(camera) = Self::of_tiff(rest) {
                        head = Self { resolution: head.resolution.or(camera.resolution), ..camera };
                    }
                }
                (0xD9 | 0xDA, _) => break,
                _ => {}
            }
            at += 2 + usize::from(length);
        }
        Some(head)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(unit: u8) -> Vec<u8> {
        let mut data = b"\x89PNG\r\n\x1a\n\0\0\0\x0DIHDR".to_vec();
        data.extend([0; 17]);
        data.extend(b"\0\0\0\x09pHYs");
        data.extend(11_811_u32.to_be_bytes());
        data.extend(5_906_u32.to_be_bytes());
        data.push(unit);
        data
    }

    /// A JPEG file with some pieces.
    fn jpeg(pieces: &[(u8, &[u8])]) -> Vec<u8> {
        let mut data = vec![0xFF, 0xD8];
        for (kind, piece) in pieces {
            data.extend([0xFF, *kind]);
            data.extend((piece.len() as u16 + 2).to_be_bytes());
            data.extend(*piece);
        }
        data.extend([0xFF, 0xDA, 0, 2]);
        data
    }

    fn camera(orientation: u8) -> Vec<u8> {
        let mut data = b"Exif\0\0MM\0*\0\0\0\x08\0\x04".to_vec();
        data.extend([1, 0x12, 0, 3, 0, 0, 0, 1, 0, orientation, 0, 0]);
        data.extend([1, 0x1A, 0, 5, 0, 0, 0, 1, 0, 0, 0, 62]);
        data.extend([1, 0x1B, 0, 5, 0, 0, 0, 1, 0, 0, 0, 62]);
        data.extend([1, 0x28, 0, 3, 0, 0, 0, 1, 0, 2, 0, 0]);
        data.extend([0; 4]);
        data.extend([0, 0, 1, 0x2C, 0, 0, 0, 2]);
        data
    }

    #[test]
    fn files_say_how_large_they_are() {
        assert_eq!(PictureHead::read(&png(1)).resolution, Some((300.0, 150.01)));
        assert_eq!(PictureHead::read(&png(0)), PictureHead::default());
        let of = |unit: u8, across: u8| {
            PictureHead::read(&jpeg(&[(0xE0, &[b'J', b'F', b'I', b'F', 0, 1, 1, unit, 0, across, 0, 100, 0, 0])]))
        };
        assert_eq!(of(1, 200).resolution, Some((200.0, 100.0)));
        assert_eq!(of(2, 50).resolution, Some((127.0, 254.0)));
        assert_eq!((of(0, 1).resolution, of(1, 1).resolution), (None, None));
        let mut bmp = b"BM".to_vec();
        bmp.resize(54, 0);
        bmp[14] = 40;
        bmp[38..42].copy_from_slice(&11_811_u32.to_le_bytes());
        bmp[42..46].copy_from_slice(&11_811_u32.to_le_bytes());
        assert_eq!(PictureHead::read(&bmp).resolution.map(|found| found.0.round()), Some(300.0));
    }

    #[test]
    fn photos_say_how_the_camera_was_held() {
        let of = |orientation: u8| {
            let head = PictureHead::read(&jpeg(&[(0xE2, b"other"), (0xE1, &camera(orientation))]));
            assert_eq!(head.resolution, Some((150.0, 150.0)));
            (head.quarters, head.is_mirrored)
        };
        assert_eq!([1, 2, 3, 4].map(of), [(0, false), (0, true), (2, false), (2, true)]);
        assert_eq!([5, 6, 7, 8].map(of), [(3, true), (1, false), (1, true), (3, false)]);
        assert_eq!(of(9), (0, false));
    }

    #[test]
    fn damaged_files_have_no_head() {
        for file in [png(1), jpeg(&[(0xE1, &camera(6))])] {
            (0..file.len()).for_each(|length| {
                PictureHead::read(&file[..length]);
            });
        }
        let endless = [&png(1)[..8], &[0xFF; 8], b"more"].concat();
        assert_eq!(PictureHead::read(&endless), PictureHead::default());
    }
}
