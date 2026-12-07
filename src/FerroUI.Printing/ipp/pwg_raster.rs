//! PWG raster (PWG 5102.4): the page format of driverless printers that take no PDF. Each page is
//! a header of 1796 bytes and its lines, compressed: a line repeat count, then runs of repeated
//! pixels and of literal pixels.

#![allow(dead_code)]

/// The settings of a page header.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PwgPageHeader {
    /// Pixels.
    pub width: u32,
    pub height: u32,
    /// Dots per inch.
    pub resolution: (u32, u32),
    /// Points.
    pub page_size: (u32, u32),
    pub copies: u32,
    pub duplex: bool,
    /// Duplex flipped on the short edge.
    pub tumble: bool,
    /// Grayscale (`sgray`, 8 bits) rather than color (`srgb`, 24 bits).
    pub gray: bool,
    pub total_pages: u32,
    /// The PWG media name.
    pub media: String,
}

fn put_u32(header: &mut [u8], at: usize, value: u32) {
    header[at..at + 4].copy_from_slice(&value.to_be_bytes());
}

fn put_str(header: &mut [u8], at: usize, value: &str) {
    let bytes = value.as_bytes();
    let length = bytes.len().min(63);
    header[at..at + length].copy_from_slice(&bytes[..length]);
}

/// The 1796 bytes of a page header.
pub(crate) fn page_header(page: &PwgPageHeader) -> Vec<u8> {
    let mut header = vec![0u8; 1796];
    put_str(&mut header, 0, "PwgRaster");
    put_u32(&mut header, 264, 0);
    put_u32(&mut header, 272, u32::from(page.duplex));
    put_u32(&mut header, 276, page.resolution.0);
    put_u32(&mut header, 280, page.resolution.1);
    put_u32(&mut header, 340, page.copies.max(1));
    put_u32(&mut header, 352, page.page_size.0);
    put_u32(&mut header, 356, page.page_size.1);
    put_u32(&mut header, 368, u32::from(page.tumble));
    put_u32(&mut header, 372, page.width);
    put_u32(&mut header, 376, page.height);
    let bytes_per_pixel = if page.gray { 1 } else { 3 };
    put_u32(&mut header, 384, 8);
    put_u32(&mut header, 388, 8 * bytes_per_pixel);
    put_u32(&mut header, 392, page.width * bytes_per_pixel);
    // Chunky pixels, in sGray (18) or sRGB (19).
    put_u32(&mut header, 396, 0);
    put_u32(&mut header, 400, if page.gray { 18 } else { 19 });
    put_u32(&mut header, 420, bytes_per_pixel);
    // TotalPageCount, CrossFeedTransform and FeedTransform.
    put_u32(&mut header, 452, page.total_pages);
    put_u32(&mut header, 456, 1);
    put_u32(&mut header, 460, 1);
    put_str(&mut header, 1732, &page.media);
    header
}

/// Compresses one line: runs of a repeated pixel (a count byte `n - 1` and the pixel) and of
/// literal pixels (a count byte `257 - n` and the pixels).
pub(crate) fn encode_line(out: &mut Vec<u8>, line: &[u8], bytes_per_pixel: usize) {
    let pixels = line.len() / bytes_per_pixel;
    let pixel = |i: usize| &line[i * bytes_per_pixel..(i + 1) * bytes_per_pixel];
    let mut i = 0;
    while i < pixels {
        let mut run = 1;
        while i + run < pixels && run < 128 && pixel(i + run) == pixel(i) {
            run += 1;
        }
        if run >= 2 || i + 1 == pixels {
            out.push((run - 1) as u8);
            out.extend_from_slice(pixel(i));
            i += run;
            continue;
        }
        let start = i;
        let mut count = 0;
        while i < pixels && count < 128 {
            if i + 1 < pixels && pixel(i) == pixel(i + 1) {
                break;
            }
            i += 1;
            count += 1;
        }
        if count == 1 {
            out.push(0);
        } else {
            out.push((257 - count) as u8);
        }
        out.extend_from_slice(&line[start * bytes_per_pixel..(start + count) * bytes_per_pixel]);
    }
}

/// Writes a PWG raster document: the sync word, then pages of lines.
pub(crate) struct PwgRasterWriter {
    out: Vec<u8>,
    bytes_per_pixel: usize,
    previous: Option<Vec<u8>>,
    repeat: u8,
}

impl PwgRasterWriter {
    pub(crate) fn new() -> Self {
        Self { out: b"RaS2".to_vec(), bytes_per_pixel: 3, previous: None, repeat: 0 }
    }

    /// Starts a page.
    pub(crate) fn begin_page(&mut self, header: &PwgPageHeader) {
        self.flush();
        self.bytes_per_pixel = if header.gray { 1 } else { 3 };
        self.out.extend_from_slice(&page_header(header));
    }

    /// Adds the next line of the page (the width of the page in pixels of the page's format).
    pub(crate) fn push_line(&mut self, line: &[u8]) {
        if self.previous.as_deref() == Some(line) && self.repeat < 255 {
            self.repeat += 1;
            return;
        }
        self.flush();
        self.previous = Some(line.to_vec());
    }

    fn flush(&mut self) {
        if let Some(line) = self.previous.take() {
            self.out.push(self.repeat);
            encode_line(&mut self.out, &line, self.bytes_per_pixel);
        }
        self.repeat = 0;
    }

    /// The document.
    pub(crate) fn finish(mut self) -> Vec<u8> {
        self.flush();
        self.out
    }
}

/// Decodes the lines of one page (for tests): `height` lines of `width` pixels.
#[cfg(test)]
pub(crate) fn decode_lines(data: &[u8], width: usize, height: usize, bytes_per_pixel: usize) -> (Vec<Vec<u8>>, usize) {
    let mut lines = Vec::new();
    let mut at = 0;
    while lines.len() < height {
        let repeat = data[at] as usize + 1;
        at += 1;
        let mut line = Vec::with_capacity(width * bytes_per_pixel);
        while line.len() < width * bytes_per_pixel {
            let control = data[at];
            at += 1;
            if control < 128 {
                let pixel = &data[at..at + bytes_per_pixel];
                for _ in 0..=control {
                    line.extend_from_slice(pixel);
                }
                at += bytes_per_pixel;
            } else {
                let count = 257 - control as usize;
                line.extend_from_slice(&data[at..at + count * bytes_per_pixel]);
                at += count * bytes_per_pixel;
            }
        }
        for _ in 0..repeat {
            lines.push(line.clone());
        }
    }
    (lines, at)
}
