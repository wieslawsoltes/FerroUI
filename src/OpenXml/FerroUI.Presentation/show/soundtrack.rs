//! What is heard of a show that plays by itself: the sounds of its transitions, its effects and its
//! slides, mixed to one.

use super::{MediaRequest, ShowEvent, SlideShow};
use crate::model::MediaCut;
use crate::timing::Repeat;
use rustc_hash::FxHashMap;
use std::rc::Rc;

/// How many samples a second of a film has, in each of its two channels.
pub const SAMPLE_RATE: u32 = 44_100;

/// Samples as they are played, left and right.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    /// How many there are in a second.
    pub rate: u32,
    pub samples: Vec<[f32; 2]>,
}

impl Sound {
    /// Reads a WAV file with samples that are not compressed, or only by the curves of telephones.
    pub fn read_wave(file: &[u8]) -> Option<Self> {
        if !file.starts_with(b"RIFF") || file.get(8..12)? != b"WAVE" {
            return None;
        }
        let number = |bytes: &[u8], at: usize| Some(u16::from_le_bytes(*bytes.get(at..)?.first_chunk()?));
        let (mut rest, mut format, mut data) = (&file[12..], None, None);
        while let (Some(name), Some(size)) = (rest.get(..4), rest.get(4..8)) {
            let size = u32::from_le_bytes(size.try_into().ok()?) as usize;
            let content = &rest[8..];
            // Files that were never finished say too much, or nothing.
            let content = &content[..size.min(content.len())];
            match name {
                b"fmt " => format = Some(content),
                b"data" => data = data.or(Some(content)),
                _ => {}
            }
            rest = rest.get(8 + size + size % 2..).unwrap_or_default();
        }
        let (format, data) = (format?, data?);
        let (mut kind, channels) = (number(format, 0)?, usize::from(number(format, 2)?));
        let rate = u32::from_le_bytes(*format.get(4..)?.first_chunk()?);
        let bits = number(format, 14)?;
        if kind == 0xFFFE {
            // The kind is in front of an identifier then.
            kind = number(format, 24)?;
        }
        let read: fn(&[u8]) -> f32 = match (kind, bits) {
            (1, 8) => |bytes| (f32::from(bytes[0]) - 128.0) / 128.0,
            (1, 16) => |bytes| f32::from(i16::from_le_bytes([bytes[0], bytes[1]])) / 32_768.0,
            (1, 24) => |bytes| i32::from_le_bytes([0, bytes[0], bytes[1], bytes[2]]) as f32 / 2_147_483_648.0,
            (1, 32) => |bytes| i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as f32 / 2_147_483_648.0,
            (3, 32) => |bytes| f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            (3, 64) => |bytes| bytes.first_chunk().map_or(0.0, |bytes| f64::from_le_bytes(*bytes) as f32),
            (6, 8) => |bytes| a_law(bytes[0]),
            (7, 8) => |bytes| mu_law(bytes[0]),
            _ => return None,
        };
        let length = usize::from(bits / 8);
        if channels == 0 || !(1_000..=768_000).contains(&rate) {
            return None;
        }
        let clean = |value: f32| if value.is_finite() { value.clamp(-4.0, 4.0) } else { 0.0 };
        let samples = data.chunks_exact(length * channels).map(|frame| {
            let left = clean(read(frame));
            [left, if channels > 1 { clean(read(&frame[length..])) } else { left }]
        });
        Some(Self { rate, samples: samples.collect() })
    }

    /// In milliseconds.
    pub fn duration(&self) -> f64 {
        self.samples.len() as f64 * 1_000.0 / f64::from(self.rate.max(1))
    }

    /// What is heard at a time in milliseconds.
    fn at(&self, time: f64) -> [f32; 2] {
        let place = (time * f64::from(self.rate) / 1_000.0).max(0.0);
        let (index, part) = (place as usize, place.fract() as f32);
        let Some(here) = self.samples.get(index) else { return [0.0; 2] };
        let next = self.samples.get(index + 1).unwrap_or(here);
        [here[0] + (next[0] - here[0]) * part, here[1] + (next[1] - here[1]) * part]
    }
}

/// A sample by the A-law of G.711.
fn a_law(byte: u8) -> f32 {
    let byte = byte ^ 0x55;
    let (exponent, mantissa) = (byte >> 4 & 7, i32::from(byte & 15));
    let size = if exponent == 0 { mantissa << 4 | 8 } else { (mantissa << 4 | 0x108) << (exponent - 1) };
    let size = size as f32 / 32_768.0;
    if byte & 0x80 == 0 {
        -size
    } else {
        size
    }
}

/// A sample by the µ-law of G.711.
fn mu_law(byte: u8) -> f32 {
    let byte = !byte;
    let (exponent, mantissa) = (byte >> 4 & 7, i32::from(byte & 15));
    let size = (((mantissa << 3 | 0x84) << exponent) - 0x84) as f32 / 32_768.0;
    if byte & 0x80 == 0 {
        size
    } else {
        -size
    }
}

/// Reads the samples of a file of a type such as `audio/mpeg`. `None` when it cannot.
pub type SoundDecoder = Rc<dyn Fn(&str, &[u8]) -> Option<Sound>>;

/// Something that is heard, or a video of which nothing is.
struct Voice {
    /// `None` for what cannot be read: it plays all the same, without an end.
    sound: Option<Rc<Sound>>,
    /// The slide and the shape of a sound or a video; `None` for the sound of a transition or an effect.
    shape: Option<(usize, u32)>,
    /// For how many slides it goes on.
    slides: u32,
    /// Where it is, in milliseconds from the start of the file.
    time: f64,
    is_playing: bool,
    is_looped: bool,
    rewinds: bool,
    volume: f64,
    cut: MediaCut,
}

impl Voice {
    fn end(&self) -> Option<f64> {
        let duration = self.sound.as_ref()?.duration();
        Some((duration - self.cut.end.max(0.0)).max(self.cut.start))
    }

    /// Goes on for some milliseconds. What is over starts again or stops.
    fn pass(&mut self, time: f64) {
        self.time += time;
        let Some(end) = self.end().filter(|end| self.time >= *end - 1e-6) else { return };
        let length = end - self.cut.start;
        if self.is_looped && length > 1.0 {
            self.time = self.cut.start + (self.time - self.cut.start) % length;
        } else {
            self.is_playing = false;
            self.time = if self.rewinds { self.cut.start } else { end };
        }
    }
}

/// Follows what a show asks for, and mixes what is heard of it.
pub(super) struct Soundtrack {
    decoder: Option<SoundDecoder>,
    /// The files that were read, by the names of their parts.
    sounds: FxHashMap<String, Option<Rc<Sound>>>,
    voices: Vec<Voice>,
}

impl Soundtrack {
    pub fn new() -> Self {
        Self { decoder: None, sounds: FxHashMap::default(), voices: Vec::new() }
    }

    pub fn set_decoder(&mut self, decoder: Option<SoundDecoder>) {
        self.decoder = decoder;
        self.sounds.clear();
    }

    /// The sound in a part of the presentation.
    pub fn sound(&mut self, show: &SlideShow, part: &str) -> Option<Rc<Sound>> {
        if let Some(known) = self.sounds.get(part) {
            return known.clone();
        }
        let read = || {
            let part = show.presentation().package().part(part)?;
            let data = part.data().ok()?;
            let decode = |decoder: &SoundDecoder| decoder(part.content_type(), &data);
            Sound::read_wave(&data).or_else(|| self.decoder.as_ref().and_then(decode))
        };
        let sound = read().filter(|sound| !sound.samples.is_empty()).map(Rc::new);
        self.sounds.insert(part.to_owned(), sound.clone());
        sound
    }

    /// Does what the show asks for, and tells it what plays and where it is.
    pub fn follow(&mut self, show: &mut SlideShow) {
        for event in show.take_events() {
            match event {
                ShowEvent::PlaySound { part, is_looped } => {
                    self.voices.retain(|voice| voice.shape.is_some());
                    let sound = self.sound(show, &part);
                    self.voices.extend(sound.map(|sound| Voice {
                        sound: Some(sound),
                        shape: None,
                        slides: 1,
                        time: 0.0,
                        is_playing: true,
                        is_looped,
                        rewinds: false,
                        volume: 1.0,
                        cut: MediaCut::default(),
                    }));
                }
                ShowEvent::StopSound => self.voices.retain(|voice| voice.shape.is_some()),
                ShowEvent::Slide(slide) => self.voices.retain(|voice| {
                    let goes_on = |(first, _): (usize, u32)| (first..first + voice.slides as usize).contains(&slide);
                    voice.shape.is_none_or(goes_on)
                }),
                ShowEvent::Media { shape, command } => self.run_media(show, shape, command),
                ShowEvent::Ended => self.voices.clear(),
                ShowEvent::Open(_) | ShowEvent::Program(_) | ShowEvent::Macro { .. } => {}
            }
        }
        let slide = show.slide();
        let playing = self.voices.iter().filter(|voice| voice.is_playing);
        let here =
            playing.filter_map(|voice| Some((voice.shape.filter(|(own, _)| slide == Some(*own))?.1, voice.time)));
        let here: Vec<_> = here.collect();
        show.set_playing(here.iter().map(|(shape, _)| *shape).collect());
        here.into_iter().for_each(|(shape, time)| show.media_is_at(shape, time));
    }

    fn run_media(&mut self, show: &mut SlideShow, shape: u32, command: MediaRequest) {
        let Some(slide) = show.slide() else { return };
        if let Some(voice) = self.voices.iter_mut().find(|voice| voice.shape == Some((slide, shape))) {
            match command {
                MediaRequest::Play(time) => {
                    (voice.time, voice.is_playing) = (voice.cut.start + time.max(0.0), true);
                    show.media_starts(shape, voice.time);
                }
                MediaRequest::Toggle => voice.is_playing = !voice.is_playing,
                MediaRequest::Stop => voice.is_playing = false,
            }
            return;
        }
        if command == MediaRequest::Stop {
            return;
        }
        let Some(sheet) = show.sheet().map(|sheet| std::sync::Arc::clone(&sheet.context.sheet)) else { return };
        let Some(media) = sheet.shape(shape).and_then(|shape| shape.media()) else { return };
        let sound = media.part(&sheet).and_then(|part| self.sound(show, &part));
        let node = show.media(shape);
        let voice = Voice {
            sound,
            shape: Some((slide, shape)),
            slides: node.map_or(1, |node| node.slides.max(1)),
            time: media.cut.start.max(0.0) + if let MediaRequest::Play(time) = command { time.max(0.0) } else { 0.0 },
            is_playing: true,
            is_looped: node.is_some_and(|node| node.repeat == Repeat::Forever),
            rewinds: node.is_some_and(|node| node.rewinds),
            volume: node.map_or(1.0, |node| if node.is_mute { 0.0 } else { node.volume.clamp(0.0, 1.0) }),
            cut: media.cut,
        };
        show.media_starts(shape, voice.time);
        self.voices.push(voice);
    }

    /// How long it takes until something that plays comes to a bookmark that effects wait for.
    pub fn time_to_bookmark(&self, show: &SlideShow) -> Option<f64> {
        let slide = show.slide();
        let playing = self.voices.iter().filter(|voice| voice.is_playing);
        let times = playing.filter_map(|voice| {
            let (own, shape) = voice.shape?;
            show.time_to_bookmark(shape, voice.time).filter(|_| slide == Some(own))
        });
        times.min_by(f64::total_cmp).map(|time| time.max(1.0))
    }

    /// How long the sounds of a slide still play that end with it, and do not start again.
    pub fn time_left(&self, slide: usize) -> f64 {
        let own = |voice: &&Voice| voice.is_playing && !voice.is_looped && voice.slides == 1;
        let of_slide = self.voices.iter().filter(own).filter(|voice| voice.shape.is_some_and(|(own, _)| own == slide));
        of_slide.filter_map(|voice| Some(voice.end()? - voice.time)).fold(0.0, f64::max)
    }

    /// Goes on from one sample of the film to another. What is heard meanwhile is added to `into`.
    pub fn play(&mut self, samples: usize, mut into: Option<&mut Vec<[i16; 2]>>) {
        let step = 1_000.0 / f64::from(SAMPLE_RATE);
        let Some(into) = &mut into else {
            let time = samples as f64 * step;
            self.voices.iter_mut().filter(|voice| voice.is_playing).for_each(|voice| voice.pass(time));
            return;
        };
        let mut mix = vec![[0.0_f32; 2]; samples];
        for voice in &mut self.voices {
            let Some(sound) = voice.sound.clone() else {
                voice.time += if voice.is_playing { samples as f64 * step } else { 0.0 };
                continue;
            };
            let duration = sound.duration();
            for mixed in &mut mix {
                if !voice.is_playing {
                    break;
                }
                let volume = (voice.volume * voice.cut.volume_at(voice.time, Some(duration))) as f32;
                let heard = sound.at(voice.time);
                mixed[0] += heard[0] * volume;
                mixed[1] += heard[1] * volume;
                voice.pass(step);
            }
        }
        let whole = |value: f32| (value.clamp(-1.0, 1.0) * 32_767.0) as i16;
        into.extend(mix.into_iter().map(|[left, right]| [whole(left), whole(right)]));
    }
}
