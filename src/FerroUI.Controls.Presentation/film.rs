//! Shows as animated pictures and videos.

use crate::export::slide_pixels;
use crate::session::PresentationSession;
use ferroui_base::{PixelSize, Size};
use ferroui_drawingml::drawing::DrawTarget;
use ferroui_presentation::render::{FieldValues, SlideRenderer};
use ferroui_presentation::show::{Film, FilmFrame, FilmOptions, Sound, SoundDecoder, SAMPLE_RATE};
use gif::{DisposalMethod, Encoder, Frame, Repeat};
use std::collections::VecDeque;
use std::io::{Error, Result};
use std::rc::Rc;
use std::sync::Arc;

/// The kind of file that a show becomes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum FilmFormat {
    /// An animated GIF picture, which starts again when it is over.
    #[default]
    Gif,
    /// An AVI video whose frames are JPEG pictures, with a sound that is not compressed.
    Avi,
}

impl FilmFormat {
    pub fn extension(self) -> &'static str {
        match self {
            FilmFormat::Gif => "gif",
            FilmFormat::Avi => "avi",
        }
    }
}

/// How a show is exported as an animated picture or a video.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FilmExport {
    pub format: FilmFormat,
    /// The height of the picture in pixels.
    pub height: u32,
    pub film: FilmOptions,
}

impl FilmExport {
    /// What suits a format: a picture is small and has few frames.
    pub fn new(format: FilmFormat) -> Self {
        let film = FilmOptions::default();
        match format {
            FilmFormat::Gif => {
                let film = FilmOptions { slide_time: 2_000.0, frame_rate: 12.5, has_sound: false, ..film };
                Self { format, height: 480, film }
            }
            FilmFormat::Avi => Self { format, height: 720, film },
        }
    }
}

/// A file that is made frame by frame, so that an application goes on meanwhile.
pub struct FilmWriter {
    film: Film,
    renderer: Rc<SlideRenderer>,
    size: PixelSize,
    scale: f64,
    encoder: FilmEncoder,
}

enum FilmEncoder {
    Gif(Box<GifWriter>),
    Avi(Box<AviWriter>),
}

impl FilmWriter {
    /// Begins a film of the presentation of a session as it is now. Sounds are heard in it that are in
    /// WAV files, and in MP3 files with the feature `mp3`.
    pub fn new(session: &PresentationSession, options: FilmExport) -> Result<Self> {
        Self::with_decoder(session, options, None)
    }

    /// The same with something that reads the samples of sounds in other files.
    pub fn with_decoder(
        session: &PresentationSession,
        options: FilmExport,
        decoder: Option<SoundDecoder>,
    ) -> Result<Self> {
        let renderer = session.renderer();
        let mut film = Film::new(&renderer, Arc::new(session.document()), options.film);
        film.set_decoder(Some(Rc::new(move |kind, data| {
            let decoded = decoder.as_ref().and_then(|decoder| decoder(kind, data));
            decoded.or_else(|| decode(kind, data))
        })));
        film.show().set_fields(FieldValues { number: None, now: Some(crate::session::now()) });
        let slide: Size = film.show().size();
        // The frames of most videos have even sizes.
        let even = |length: f64| ((length / 2.0).round() as i32 * 2).clamp(16, 4_096);
        let scale = f64::from(options.height) / slide.height.max(1.0);
        let size = PixelSize::new(even(slide.width * scale), even(slide.height * scale));
        film.show().set_scale(scale);
        let encoder = match options.format {
            FilmFormat::Gif => FilmEncoder::Gif(Box::new(GifWriter::new(size)?)),
            FilmFormat::Avi => {
                let has_sound = film.has_sound();
                FilmEncoder::Avi(Box::new(AviWriter::new(size, options.film.frame_rate, has_sound)))
            }
        };
        Ok(Self { film, renderer, size, scale, encoder })
    }

    /// How many slides have been begun, and how many there are.
    pub fn progress(&self) -> (usize, usize) {
        self.film.progress()
    }

    /// Adds the next frame. `false` when there is none any more.
    pub fn step(&mut self) -> Result<bool> {
        let Some(frame) = self.film.next_frame(&self.renderer) else { return Ok(false) };
        let FilmFrame { scene, start, duration, samples } = frame;
        let end = start + duration;
        let draw = |target: &mut dyn DrawTarget| scene.draw(target);
        let pixels = slide_pixels(self.size, self.scale, draw).ok_or_else(|| Error::other("no picture"))?;
        match &mut self.encoder {
            FilmEncoder::Gif(gif) => gif.add(pixels, end)?,
            FilmEncoder::Avi(avi) => avi.add(&pixels, &samples, end)?,
        }
        Ok(true)
    }

    /// The file with the frames that were added.
    pub fn finish(self) -> Result<Vec<u8>> {
        match self.encoder {
            FilmEncoder::Gif(gif) => gif.finish(),
            FilmEncoder::Avi(avi) => avi.finish(),
        }
    }
}

/// The samples of a file that is no WAV file.
fn decode(_kind: &str, _data: &[u8]) -> Option<Sound> {
    #[cfg(feature = "mp3")]
    if matches!(_kind, "audio/mpeg" | "audio/mp3" | "audio/x-mpeg" | "audio/x-mp3") || nanomp3::detect(_data) {
        let decoded = nanomp3::decode_all::<f32>(_data);
        let samples = match decoded.channels? {
            nanomp3::Channels::Mono => decoded.samples.iter().map(|sample| [*sample; 2]).collect(),
            nanomp3::Channels::Stereo => decoded.samples.as_chunks().0.to_vec(),
        };
        return Some(Sound { rate: decoded.sample_rate, samples });
    }
    None
}

/// A color without its lowest bits: what colors are counted by.
fn cell(color: [u8; 3]) -> usize {
    color.iter().fold(0, |cell, part| cell << 5 | usize::from(part >> 3))
}

const CELLS: usize = 1 << 15;

/// The colors of a picture that stand for all of them.
struct Palette {
    colors: Vec<u8>,
    /// Which one stands for each cell.
    index: Vec<u8>,
}

impl Palette {
    /// At most `count` colors for some pixels: the cell of the colors is divided again and again in
    /// the middle of those that are there.
    fn of(pixels: impl Iterator<Item = [u8; 3]>, count: usize) -> Self {
        let mut sums = vec![[0u64; 4]; CELLS];
        for color in pixels {
            let sum = &mut sums[cell(color)];
            sum[0] += 1;
            (0..3).for_each(|part| sum[part + 1] += u64::from(color[part]));
        }
        let mean = |cell: usize, part: usize| sums[cell][part + 1] / sums[cell][0].max(1);
        let all: Vec<usize> = (0..CELLS).filter(|cell| sums[*cell][0] > 0).collect();
        // How much is lost with one color for some cells, and in which part most of it.
        let spread = |cells: &[usize]| {
            let pixels: u64 = cells.iter().map(|cell| sums[*cell][0]).sum();
            let range = |part: usize| {
                let values = cells.iter().map(|cell| mean(*cell, part));
                values.clone().max().unwrap_or(0) - values.min().unwrap_or(0)
            };
            let part = (0..3).max_by_key(|part| range(*part)).unwrap_or(0);
            let is_one = cells.len() < 2;
            ((range(part) as f64).powi(2) * (pixels as f64).sqrt() * f64::from(u8::from(!is_one)), part)
        };
        let mut boxes = vec![(spread(&all), all)];
        while boxes.len() < count {
            let widest = (0..boxes.len()).max_by(|one, two| boxes[*one].0 .0.total_cmp(&boxes[*two].0 .0));
            let Some(widest) = widest.filter(|index| boxes[*index].0 .0 > 0.0) else { break };
            let ((_, part), mut cells) = boxes.swap_remove(widest);
            cells.sort_unstable_by_key(|cell| mean(*cell, part));
            let half = cells.iter().map(|cell| sums[*cell][0]).sum::<u64>() / 2;
            let mut seen = 0;
            let at = cells.iter().position(|cell| {
                seen += sums[*cell][0];
                seen > half
            });
            let rest = cells.split_off(at.unwrap_or(1).clamp(1, cells.len() - 1));
            boxes.push((spread(&cells), cells));
            boxes.push((spread(&rest), rest));
        }
        let (mut colors, mut index) = (Vec::with_capacity(boxes.len() * 3), vec![0; CELLS]);
        for (number, (_, cells)) in boxes.iter().enumerate() {
            let pixels: u64 = cells.iter().map(|cell| sums[*cell][0]).sum::<u64>().max(1);
            let part = |part: usize| cells.iter().map(|cell| sums[*cell][part]).sum::<u64>();
            colors.extend([part(1), part(2), part(3)].map(|sum| ((sum + pixels / 2) / pixels) as u8));
            cells.iter().for_each(|cell| index[*cell] = number as u8);
        }
        Self { colors, index }
    }

    fn index_of(&self, color: [u8; 3]) -> u8 {
        self.index[cell(color)]
    }
}

/// An animated GIF. Each frame has only what is not as in the one before.
struct GifWriter {
    encoder: Encoder<Vec<u8>>,
    size: PixelSize,
    /// The frame before, whose end is only known when the next one comes.
    last: Option<(Vec<u8>, Frame<'static>)>,
    /// Until when frames are written, in hundredths of a second.
    written: u64,
    end: f64,
}

impl GifWriter {
    fn new(size: PixelSize) -> Result<Self> {
        let mut encoder = Encoder::new(Vec::new(), size.width as u16, size.height as u16, &[]).map_err(Error::other)?;
        encoder.set_repeat(Repeat::Infinite).map_err(Error::other)?;
        Ok(Self { encoder, size, last: None, written: 0, end: 0.0 })
    }

    fn add(&mut self, pixels: Vec<u8>, end: f64) -> Result<()> {
        let width = self.size.width as usize;
        let before = self.last.as_ref().map(|(pixels, _)| &pixels[..]);
        let Some(frame) = frame_of(&pixels, before, width) else {
            // Nothing is another: the frame before is seen longer.
            self.end = end;
            return Ok(());
        };
        self.write_last()?;
        self.last = Some((pixels, frame));
        self.end = end;
        Ok(())
    }

    fn write_last(&mut self) -> Result<()> {
        let Some((_, mut frame)) = self.last.take() else { return Ok(()) };
        // The length of a frame has 16 bits: more than ten minutes.
        let end = (self.end / 10.0).round() as u64;
        frame.delay = end.saturating_sub(self.written).clamp(2, u64::from(u16::MAX)) as u16;
        self.written += u64::from(frame.delay);
        self.encoder.write_frame(&frame).map_err(Error::other)
    }

    fn finish(mut self) -> Result<Vec<u8>> {
        self.write_last()?;
        self.encoder.into_inner().map_err(Error::other)
    }
}

/// The part of a picture that is not as in the one before; `None` when all of it is. Pixels are
/// blue, green, red and alpha.
pub(crate) fn frame_of(pixels: &[u8], before: Option<&[u8]>, width: usize) -> Option<Frame<'static>> {
    let (pixels, before) = (pixels.as_chunks::<4>().0, before.map(|before| before.as_chunks::<4>().0));
    let is_new = |at: usize| before.is_none_or(|before| before[at] != pixels[at]);
    let (mut left, mut top, mut right, mut bottom) = (width, usize::MAX, 0, 0);
    for (y, row) in pixels.chunks(width).enumerate() {
        let start = y * width;
        let Some(first) = (0..row.len()).find(|x| is_new(start + x)) else { continue };
        let last = (first..row.len()).rfind(|x| is_new(start + x)).unwrap_or(first);
        (left, right) = (left.min(first), right.max(last));
        (top, bottom) = (top.min(y), y);
    }
    if top == usize::MAX {
        return None;
    }
    let rows = (top..=bottom).flat_map(|y| (left..=right).map(move |x| y * width + x));
    let color = |at: usize| [pixels[at][2], pixels[at][1], pixels[at][0]];
    // One is for the pixels that stay, which also makes the file smaller.
    let palette = Palette::of(rows.clone().filter(|at| is_new(*at)).map(color), 255);
    let stays = (palette.colors.len() / 3) as u8;
    let buffer = rows.map(|at| if is_new(at) { palette.index_of(color(at)) } else { stays }).collect::<Vec<_>>();
    let mut colors = palette.colors;
    colors.extend([0; 3]);
    Some(Frame {
        left: left as u16,
        top: top as u16,
        width: (right - left + 1) as u16,
        height: (bottom - top + 1) as u16,
        palette: Some(colors),
        transparent: Some(stays),
        dispose: DisposalMethod::Keep,
        buffer: buffer.into(),
        ..Frame::default()
    })
}

/// A video with a JPEG picture for each frame (Motion JPEG).
struct AviWriter {
    size: PixelSize,
    rate: f64,
    /// The chunks of the frames and the sounds.
    chunks: Vec<u8>,
    /// What each of them is, where it begins and its length.
    index: Vec<(ChunkKind, u32, u32)>,
    /// How many frames there are, and the longest picture.
    count: usize,
    largest: usize,
    /// What is heard with frames to come, and how many samples were heard before it. `None` for a
    /// video without sound.
    sound: Option<(VecDeque<[i16; 2]>, usize)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum ChunkKind {
    Pictures,
    Sound,
}

impl ChunkKind {
    fn name(self) -> &'static [u8; 4] {
        match self {
            ChunkKind::Pictures => b"00dc",
            ChunkKind::Sound => b"01wb",
        }
    }
}

/// The quality of the pictures of a video, of 100.
const QUALITY: u8 = 90;

impl AviWriter {
    fn new(size: PixelSize, rate: f64, has_sound: bool) -> Self {
        let sound = has_sound.then(Default::default);
        Self { size, rate, chunks: Vec::new(), index: Vec::new(), count: 0, largest: 0, sound }
    }

    fn add(&mut self, pixels: &[u8], samples: &[[i16; 2]], end: f64) -> Result<()> {
        if let Some((waiting, _)) = &mut self.sound {
            waiting.extend(samples);
        }
        let last = (end * self.rate / 1_000.0).round() as usize;
        if last <= self.count {
            return Ok(());
        }
        let mut picture = Vec::new();
        let mut encoder = jpeg_encoder::Encoder::new(&mut picture, QUALITY);
        // The colors with half of the pixels, which all players know.
        encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_2_2);
        let (width, height) = (self.size.width as u16, self.size.height as u16);
        encoder.encode(pixels, width, height, jpeg_encoder::ColorType::Bgra).map_err(Error::other)?;
        // An empty frame is the one before; one each second has a picture, so that one can go there.
        let second = self.rate.round().max(1.0) as usize;
        for number in 0..last - self.count {
            let picture = if number.is_multiple_of(second) { &picture[..] } else { &[] };
            self.chunk(ChunkKind::Pictures, picture)?;
            self.largest = self.largest.max(picture.len());
            self.count += 1;
            self.add_sound((self.count as f64 * f64::from(SAMPLE_RATE) / self.rate).round() as usize)?;
        }
        Ok(())
    }

    /// Writes what is heard until a sample of the video.
    fn add_sound(&mut self, end: usize) -> Result<()> {
        let Some((waiting, heard)) = &mut self.sound else { return Ok(()) };
        let count = end.saturating_sub(*heard).min(waiting.len());
        let data: Vec<u8> = waiting.drain(..count).flatten().flat_map(i16::to_le_bytes).collect();
        *heard += count;
        if data.is_empty() {
            return Ok(());
        }
        self.chunk(ChunkKind::Sound, &data)
    }

    fn chunk(&mut self, stream: ChunkKind, data: &[u8]) -> Result<()> {
        // All numbers of the file have 32 bits, and many programs take the highest one for a sign.
        let start = u32::try_from(self.chunks.len() + data.len()).ok().filter(|end| *end < 0x7F00_0000);
        let start = start.ok_or_else(|| Error::other("The video is larger than 2 GB."))? - data.len() as u32;
        self.index.push((stream, start + 4, data.len() as u32));
        self.chunks.extend(stream.name());
        self.chunks.extend((data.len() as u32).to_le_bytes());
        self.chunks.extend(data);
        self.chunks.extend(&[0][..data.len() % 2]);
        Ok(())
    }

    fn finish(mut self) -> Result<Vec<u8>> {
        self.add_sound(usize::MAX)?;
        let (width, height) = (self.size.width as u32, self.size.height as u32);
        let (count, largest) = (self.count as u32, self.largest as u32);
        let rate = (self.rate * 1_000.0).round() as u32;
        let numbers = |numbers: &[u32]| numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<u8>>();
        let list = |kind: &[u8; 4], name: &[u8; 4], data: Vec<u8>| {
            let size = (data.len() as u32 + 4).to_le_bytes();
            [&kind[..], &size, name, &data].concat()
        };
        let chunk = |name: &[u8; 4], data: Vec<u8>| [&name[..], &(data.len() as u32).to_le_bytes(), &data].concat();
        // With an index, frames of which each is a picture, and the sound of each frame behind it.
        let (flags, streams) = if self.sound.is_some() { (0x110, 2) } else { (0x10, 1) };
        let header = [1_000_000_000 / rate.max(1), 0, 0, flags, count, 0, streams, largest, width, height, 0, 0, 0, 0];
        let mut stream = b"vidsMJPG".to_vec();
        stream.extend(numbers(&[0, 0, 0, 1_000, rate, 0, count, largest, u32::MAX, 0]));
        stream
            .extend([0, 0, 0, 0].into_iter().chain((width as u16).to_le_bytes()).chain((height as u16).to_le_bytes()));
        let mut format = numbers(&[40, width, height, 24 << 16 | 1]);
        format.extend(b"MJPG");
        format.extend(numbers(&[width * height * 3, 0, 0, 0, 0]));
        let mut streams = list(b"LIST", b"strl", [chunk(b"strh", stream), chunk(b"strf", format)].concat());
        if let Some((_, heard)) = &self.sound {
            // Two channels of 16 bits.
            const LENGTH: u32 = 4;
            let mut stream = b"auds".to_vec();
            let second = SAMPLE_RATE * LENGTH;
            stream.extend(numbers(&[0, 0, 0, 0, LENGTH, second, 0, *heard as u32, second, u32::MAX, LENGTH, 0, 0]));
            let format = numbers(&[2 << 16 | 1, SAMPLE_RATE, second, 16 << 16 | LENGTH]);
            streams.extend(list(b"LIST", b"strl", [chunk(b"strh", stream), chunk(b"strf", format)].concat()));
        }
        let headers = list(b"LIST", b"hdrl", [chunk(b"avih", numbers(&header)), streams].concat());
        let mut index = Vec::with_capacity(self.index.len() * 16);
        for (stream, start, length) in &self.index {
            index.extend(stream.name());
            index.extend(numbers(&[if *length > 0 { 0x10 } else { 0 }, *start, *length]));
        }
        let movie = list(b"LIST", b"movi", self.chunks);
        Ok(list(b"RIFF", b"AVI ", [headers, movie, chunk(b"idx1", index)].concat()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{run, session};
    use ferroui_drawingml::properties::Geometry;
    use ferroui_drawingml::transform::EmuRect;
    use ferroui_openxml::units::EMU_PER_INCH;
    use ferroui_presentation::edit::Editor;
    use ferroui_presentation::model::Shape;
    use ferroui_presentation::timing::Preset;
    use ferroui_presentation::transition::{Transition, TransitionSound};

    /// The bytes of a picture with a color at each place.
    fn pixels(width: usize, height: usize, color: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        let all = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        all.flat_map(|(x, y)| [color(x, y)[2], color(x, y)[1], color(x, y)[0], 255]).collect()
    }

    #[test]
    fn a_picture_with_few_colors_keeps_them() {
        let color = |x: usize, y: usize| [(x * 16) as u8, (y * 32) as u8, 40];
        let frame = frame_of(&pixels(16, 8, color), None, 16).unwrap();
        assert_eq!((frame.width, frame.height, frame.palette.as_ref().unwrap().len()), (16, 8, 129 * 3));
        let palette = frame.palette.unwrap();
        for (at, index) in frame.buffer.iter().enumerate() {
            let index = usize::from(*index) * 3;
            assert_eq!(palette[index..index + 3], color(at % 16, at / 16));
        }
        // Of many colors those stay that are near to all.
        let many = |x: usize, y: usize| [x as u8, y as u8, (x ^ y) as u8];
        let frame = frame_of(&pixels(256, 256, many), None, 256).unwrap();
        let palette = frame.palette.unwrap();
        assert_eq!(palette.len(), 256 * 3);
        let far = frame.buffer.iter().enumerate().map(|(at, index)| {
            let (own, index) = (many(at % 256, at / 256), usize::from(*index) * 3);
            (0..3).map(|part| own[part].abs_diff(palette[index + part])).max().unwrap()
        });
        assert!(far.max().unwrap() < 48);
    }

    #[test]
    fn only_what_changes_is_in_a_frame() {
        let one = pixels(32, 16, |_, _| [255; 3]);
        let two = pixels(32, 16, |x, y| if (4..8).contains(&x) && y == 3 { [255, 0, 0] } else { [255; 3] });
        assert!(frame_of(&one, Some(&one), 32).is_none());
        let frame = frame_of(&two, Some(&one), 32).unwrap();
        assert_eq!((frame.left, frame.top, frame.width, frame.height), (4, 3, 4, 1));
    }

    /// Two slides, with a shape that comes in on the first one.
    fn film(format: FilmFormat) -> (FilmExport, Vec<u8>) {
        let session = session();
        session.edit(|editor: &mut Editor| {
            let bounds = EmuRect::new(EMU_PER_INCH, EMU_PER_INCH, EMU_PER_INCH, EMU_PER_INCH);
            editor.insert_shape("Shape", Shape::drawn(Geometry::rectangle(), bounds), "Square");
            editor.animate(Preset::all().iter().find(|preset| preset.name == "Fade"), None, false);
            editor.new_slide(None);
        });
        let mut options = FilmExport::new(format);
        (options.height, options.film.slide_time, options.film.frame_rate) = (90, 1_000.0, 10.0);
        let mut writer = FilmWriter::new(&session, options).unwrap();
        assert_eq!(writer.progress(), (1, 2));
        while writer.step().unwrap() {}
        (options, writer.finish().unwrap())
    }

    #[test]
    fn a_show_becomes_an_animated_picture() {
        run(|| {
            let (_, data) = film(FilmFormat::Gif);
            let mut options = gif::DecodeOptions::new();
            options.set_color_output(gif::ColorOutput::Indexed);
            let mut decoder = options.read_info(&data[..]).unwrap();
            assert_eq!((decoder.width(), decoder.height()), (160, 90));
            let (mut count, mut time) = (0, 0);
            while let Some(frame) = decoder.read_next_frame().unwrap() {
                count += 1;
                time += u32::from(frame.delay);
            }
            // The slide, its square coming in, and the next slide.
            assert!((5..=8).contains(&count), "{count}");
            assert_eq!(time, 250);
        });
    }

    #[test]
    fn a_show_becomes_a_video() {
        run(|| {
            let (_, data) = film(FilmFormat::Avi);
            let number = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
            assert_eq!((&data[..4], number(4) + 8, &data[8..12]), (&b"RIFF"[..], data.len(), &b"AVI "[..]));
            let find = |name: &[u8; 4]| data.windows(4).position(|part| part == name).unwrap();
            let header = find(b"avih") + 8;
            assert_eq!((number(header + 16), number(header + 24)), (25, 1), "frames in two and a half seconds");
            let (movie, index) = (find(b"movi"), find(b"idx1"));
            assert_eq!(number(index + 4), 25 * 16);
            for frame in 0..25 {
                let at = index + 8 + frame * 16;
                let (start, length) = (movie + number(at + 8), number(at + 12));
                assert_eq!((&data[start..start + 4], number(start + 4)), (&b"00dc"[..], length));
                assert!(length == 0 || data[start + 8..].starts_with(&[0xFF, 0xD8]));
            }
            assert!(number(index + 8 + 12) > 0, "the first frame is a picture");
        });
    }

    /// A slide with a sound of half a second when it comes, as a video: how many samples it has, and
    /// those of the sound that are heard.
    fn with_sound(data: Vec<u8>, name: &str, kind: &str) -> (usize, Vec<i16>) {
        let session = session();
        let mut document = session.document();
        let uri = document.add_media(Arc::<[u8]>::from(data), "bin", kind);
        document.change_slide(0, |sheet| {
            let relationship = sheet.relate(ferroui_openxml::rel::AUDIO, &uri).to_string();
            let sound = TransitionSound::Play { relationship, name: name.to_owned(), is_looped: false };
            Transition { sound: Some(sound), ..Transition::default() }.set_on(sheet);
        });
        session.open(document, None);
        let mut options = FilmExport::new(FilmFormat::Avi);
        (options.height, options.film.slide_time, options.film.frame_rate) = (90, 1_000.0, 10.0);
        let mut writer = FilmWriter::new(&session, options).unwrap();
        while writer.step().unwrap() {}
        let data = writer.finish().unwrap();
        let number = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        let find = |name: &[u8; 4]| data.windows(4).position(|part| part == name).unwrap();
        assert_eq!(number(find(b"avih") + 8 + 24), 2);
        let length = number(find(b"auds") + 32);
        let (movie, index) = (find(b"movi"), find(b"idx1"));
        let mut samples = Vec::new();
        for entry in data[index + 8..].as_chunks::<16>().0.iter().filter(|entry| entry.starts_with(b"01wb")) {
            let number = |at: usize| u32::from_le_bytes(entry[at..at + 4].try_into().unwrap()) as usize;
            let start = movie + number(8) + 8;
            samples
                .extend(data[start..start + number(12)].as_chunks().0.iter().map(|bytes| i16::from_le_bytes(*bytes)));
        }
        (length, samples)
    }

    #[test]
    fn a_video_has_the_sounds_of_its_show() {
        run(|| {
            let wave = ferroui_presentation::show::BuiltInSound::find("Chime").unwrap().wave();
            let (length, samples) = with_sound(wave, "chime.wav", "audio/wav");
            assert_eq!((length, samples.len()), (44_100, 88_200));
            assert!(samples.iter().any(|sample| sample.unsigned_abs() > 10_000));
        });
    }

    #[cfg(feature = "mp3")]
    #[test]
    fn a_sound_in_an_mp3_file_is_heard() {
        run(|| {
            let file = include_bytes!("editor/testdata/tone.mp3").to_vec();
            let (length, samples) = with_sound(file, "tone.mp3", "audio/mpeg");
            assert_eq!((length, samples.len()), (44_100, 88_200));
            // A tone of 441 Hz for half a second: it crosses zero 882 times in a second, on each side.
            let left: Vec<i16> = samples.iter().step_by(2).copied().collect();
            let crossings = left[4_410..17_640].windows(2).filter(|pair| (pair[0] < 0) != (pair[1] < 0)).count();
            assert!((260..=268).contains(&crossings), "{crossings}");
            assert!(left[26_460..].iter().all(|sample| sample.unsigned_abs() < 300));
        });
    }
}
