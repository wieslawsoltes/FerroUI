//! The sounds that come with the application, for transitions and effects. Each is made of a few
//! tones and noises when it is needed, so that none has to be stored.

use std::f64::consts::TAU;

/// Samples in a second.
const RATE: u32 = 22_050;
/// The type of the files.
pub(crate) const WAVE: &str = "audio/wav";

#[derive(Clone, Copy, Debug)]
enum Source {
    /// From a pitch to another one, in Hz.
    Tone(f64, f64),
    /// The same with a hard edge.
    Buzz(f64, f64),
    /// Noise without what is above a pitch, which changes too.
    Noise(f64, f64),
}

/// A part of a sound. Times are in seconds.
#[derive(Clone, Copy, Debug)]
struct Layer {
    source: Source,
    start: f64,
    length: f64,
    gain: f64,
    /// How long it takes to get loud.
    attack: f64,
    /// How fast it gets quiet after that: 0 for not before the end.
    decay: f64,
}

const fn layer(source: Source, start: f64, length: f64, gain: f64, attack: f64, decay: f64) -> Layer {
    Layer { source, start, length, gain, attack, decay }
}

/// A sound that comes with the application.
#[derive(Clone, Copy, Debug)]
pub struct BuiltInSound {
    pub name: &'static str,
    layers: &'static [Layer],
    /// How often all of it comes again, and after which time.
    repeat: (u32, f64),
}

use Source::{Buzz, Noise, Tone};

const ONCE: (u32, f64) = (1, 0.0);

/// All sounds in the order of the alphabet.
pub static SOUNDS: [BuiltInSound; 19] = [
    BuiltInSound {
        name: "Applause",
        layers: &[
            layer(Noise(3_000.0, 2_600.0), 0.0, 0.03, 0.35, 0.002, 90.0),
            layer(Noise(2_200.0, 2_400.0), 0.011, 0.03, 0.3, 0.002, 80.0),
            layer(Noise(4_000.0, 3_000.0), 0.019, 0.03, 0.25, 0.002, 70.0),
        ],
        repeat: (80, 0.027),
    },
    BuiltInSound {
        name: "Arrow",
        layers: &[
            layer(Noise(900.0, 5_000.0), 0.0, 0.22, 0.5, 0.12, 6.0),
            layer(Tone(190.0, 120.0), 0.22, 0.3, 0.8, 0.002, 14.0),
            layer(Buzz(70.0, 66.0), 0.22, 0.35, 0.25, 0.002, 10.0),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Bomb",
        layers: &[
            layer(Tone(1_500.0, 500.0), 0.0, 0.9, 0.25, 0.05, 0.0),
            layer(Noise(1_800.0, 120.0), 0.9, 1.4, 1.0, 0.004, 3.0),
            layer(Tone(75.0, 30.0), 0.9, 1.2, 0.9, 0.004, 3.5),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Breeze",
        layers: &[
            layer(Noise(300.0, 1_400.0), 0.0, 0.9, 0.55, 0.8, 1.0),
            layer(Noise(1_400.0, 250.0), 0.85, 1.1, 0.55, 0.05, 2.2),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Camera",
        layers: &[
            layer(Noise(5_500.0, 3_000.0), 0.0, 0.05, 0.8, 0.001, 70.0),
            layer(Noise(2_500.0, 1_500.0), 0.09, 0.08, 0.9, 0.001, 50.0),
            layer(Tone(420.0, 300.0), 0.09, 0.06, 0.3, 0.001, 60.0),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Cash Register",
        layers: &[
            layer(Noise(3_500.0, 2_000.0), 0.0, 0.05, 0.6, 0.001, 60.0),
            layer(Noise(2_500.0, 1_500.0), 0.1, 0.07, 0.7, 0.001, 40.0),
            layer(Tone(2_350.0, 2_350.0), 0.2, 0.9, 0.4, 0.002, 5.0),
            layer(Tone(4_710.0, 4_710.0), 0.2, 0.6, 0.15, 0.002, 8.0),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Chime",
        layers: &[
            layer(Tone(1_046.5, 1_046.5), 0.0, 1.2, 0.35, 0.003, 3.5),
            layer(Tone(1_318.5, 1_318.5), 0.14, 1.2, 0.35, 0.003, 3.5),
            layer(Tone(1_568.0, 1_568.0), 0.28, 1.3, 0.35, 0.003, 3.2),
            layer(Tone(3_136.0, 3_136.0), 0.28, 0.8, 0.1, 0.003, 6.0),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Click",
        layers: &[
            layer(Noise(4_500.0, 2_500.0), 0.0, 0.02, 0.9, 0.0005, 220.0),
            layer(Tone(1_800.0, 1_200.0), 0.0, 0.02, 0.4, 0.0005, 200.0),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Coin",
        layers: &[
            layer(Tone(988.0, 988.0), 0.0, 0.08, 0.4, 0.002, 4.0),
            layer(Tone(1_319.0, 1_319.0), 0.08, 0.6, 0.45, 0.002, 6.0),
            layer(Tone(2_638.0, 2_638.0), 0.08, 0.4, 0.12, 0.002, 9.0),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Drum Roll",
        layers: &[
            layer(Tone(185.0, 160.0), 0.0, 0.07, 0.45, 0.001, 40.0),
            layer(Noise(2_600.0, 1_800.0), 0.0, 0.07, 0.5, 0.001, 45.0),
        ],
        repeat: (34, 0.052),
    },
    BuiltInSound {
        name: "Explosion",
        layers: &[
            layer(Noise(3_500.0, 90.0), 0.0, 2.0, 1.0, 0.003, 2.4),
            layer(Tone(95.0, 28.0), 0.0, 1.6, 0.9, 0.003, 2.8),
            layer(Noise(500.0, 80.0), 0.3, 1.7, 0.5, 0.1, 2.0),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Hammer",
        layers: &[
            layer(Tone(310.0, 230.0), 0.0, 0.16, 0.8, 0.001, 32.0),
            layer(Tone(2_900.0, 2_850.0), 0.0, 0.25, 0.25, 0.001, 22.0),
            layer(Noise(3_000.0, 1_000.0), 0.0, 0.04, 0.6, 0.001, 80.0),
        ],
        repeat: (3, 0.34),
    },
    BuiltInSound {
        name: "Laser",
        layers: &[
            layer(Buzz(2_400.0, 180.0), 0.0, 0.38, 0.35, 0.002, 4.0),
            layer(Tone(3_200.0, 240.0), 0.0, 0.38, 0.4, 0.002, 4.0),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Push",
        layers: &[
            layer(Noise(350.0, 900.0), 0.0, 0.45, 0.8, 0.3, 3.0),
            layer(Tone(110.0, 70.0), 0.42, 0.2, 0.8, 0.002, 18.0),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Suction",
        layers: &[
            layer(Noise(300.0, 3_500.0), 0.0, 0.4, 0.5, 0.36, 2.0),
            layer(Tone(240.0, 1_100.0), 0.3, 0.14, 0.6, 0.01, 8.0),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Typewriter",
        layers: &[
            layer(Noise(4_000.0, 2_200.0), 0.0, 0.03, 0.8, 0.0005, 120.0),
            layer(Tone(520.0, 380.0), 0.0, 0.03, 0.4, 0.0005, 90.0),
            layer(Noise(3_000.0, 1_800.0), 0.045, 0.02, 0.35, 0.0005, 150.0),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Voltage",
        layers: &[
            layer(Buzz(100.0, 100.0), 0.0, 0.7, 0.3, 0.01, 0.5),
            layer(Buzz(203.0, 197.0), 0.0, 0.7, 0.2, 0.01, 0.5),
            layer(Noise(7_000.0, 7_000.0), 0.0, 0.7, 0.25, 0.01, 0.5),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Whoosh",
        layers: &[
            layer(Noise(400.0, 3_600.0), 0.0, 0.26, 0.7, 0.22, 2.0),
            layer(Noise(3_600.0, 300.0), 0.25, 0.4, 0.7, 0.01, 6.0),
        ],
        repeat: ONCE,
    },
    BuiltInSound {
        name: "Wind",
        layers: &[
            layer(Noise(350.0, 800.0), 0.0, 1.5, 0.7, 1.2, 0.5),
            layer(Noise(800.0, 300.0), 1.4, 1.6, 0.7, 0.1, 1.4),
            layer(Tone(420.0, 610.0), 0.4, 1.2, 0.04, 0.6, 1.5),
        ],
        repeat: ONCE,
    },
];

impl BuiltInSound {
    pub fn find(name: &str) -> Option<&'static Self> {
        SOUNDS.iter().find(|sound| sound.name == name)
    }

    /// The name of its file in a presentation.
    pub fn file_name(&self) -> String {
        format!("{}.wav", self.name.to_ascii_lowercase())
    }

    /// The sound as a file of one channel with 16 bits for each sample.
    pub fn wave(&self) -> Vec<u8> {
        let one = self.layers.iter().fold(0.0, |end: f64, layer| end.max(layer.start + layer.length));
        let (count, step) = self.repeat;
        let length = one + step * f64::from(count.saturating_sub(1));
        let mut samples = vec![0.0; (length * f64::from(RATE)).ceil() as usize];
        for round in 0..count {
            for (number, layer) in self.layers.iter().enumerate() {
                let seed = 0x9E37_79B9_u32.wrapping_mul(round * 31 + number as u32 + 1) | 1;
                layer.add(&mut samples, f64::from(round) * step, seed);
            }
        }
        let loudest = samples.iter().fold(1.0, |loudest: f64, sample| loudest.max(sample.abs()));
        let samples: Vec<i16> = samples.iter().map(|sample| (sample / loudest * 30_000.0) as i16).collect();
        write_wave(&samples, 1, RATE)
    }
}

impl Layer {
    fn add(&self, samples: &mut [f64], after: f64, seed: u32) {
        let rate = f64::from(RATE);
        let first = ((self.start + after) * rate) as usize;
        let count = (self.length * rate) as usize;
        let (mut phase, mut random, mut held) = (0.0_f64, seed, 0.0_f64);
        for (index, sample) in samples.iter_mut().skip(first).take(count).enumerate() {
            let time = index as f64 / rate;
            let part = time / self.length;
            let between = |from: f64, to: f64| from * (to / from).powf(part);
            let value = match self.source {
                Source::Tone(from, to) | Source::Buzz(from, to) => {
                    phase = (phase + between(from, to) / rate).fract();
                    let wave = (phase * TAU).sin();
                    if matches!(self.source, Source::Buzz(..)) {
                        (wave * 6.0).tanh()
                    } else {
                        wave
                    }
                }
                Source::Noise(from, to) => {
                    random ^= random << 13;
                    random ^= random >> 17;
                    random ^= random << 5;
                    let white = f64::from(random) / f64::from(u32::MAX) * 2.0 - 1.0;
                    let pass = 1.0 - (-TAU * between(from, to) / rate).exp();
                    held += (white - held) * pass;
                    // What is filtered out more is louder, so that all noises are about the same.
                    held * (1.6 / pass.sqrt()).min(8.0)
                }
            };
            let loudness =
                if time < self.attack { time / self.attack } else { (-(time - self.attack) * self.decay).exp() };
            // The last moments fade, as a sound that ends at once is heard as a click.
            let end = ((self.length - time) / 0.004).min(1.0);
            *sample += value * loudness * end * self.gain;
        }
    }
}

/// A file with samples, those of all channels one after the other.
pub(crate) fn write_wave(samples: &[i16], channels: u16, rate: u32) -> Vec<u8> {
    let size = samples.len() as u32 * 2;
    let mut file = Vec::with_capacity(44 + size as usize);
    file.extend_from_slice(b"RIFF");
    file.extend_from_slice(&(36 + size).to_le_bytes());
    file.extend_from_slice(b"WAVEfmt ");
    file.extend_from_slice(&16_u32.to_le_bytes());
    file.extend_from_slice(&1_u16.to_le_bytes());
    file.extend_from_slice(&channels.to_le_bytes());
    file.extend_from_slice(&rate.to_le_bytes());
    file.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
    file.extend_from_slice(&(channels * 2).to_le_bytes());
    file.extend_from_slice(&16_u16.to_le_bytes());
    file.extend_from_slice(b"data");
    file.extend_from_slice(&size.to_le_bytes());
    samples.iter().for_each(|sample| file.extend_from_slice(&sample.to_le_bytes()));
    file
}
