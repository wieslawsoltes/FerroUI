//! Core motion math utilities and text splitting helpers (`split_text`) for staggered
//! typography, clamping, snapping, wrapping, range mapping, and frame-rate-independent damping.

use crate::eases::splitmix64;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// Clamps `value` between `min` and `max` (order-independent).
pub fn clamp(value: f64, min: f64, max: f64) -> f64 {
    let lo = min.min(max);
    let hi = min.max(max);
    value.clamp(lo, hi)
}

/// Snaps `value` to the nearest multiple of `increment` (if positive).
pub fn snap(value: f64, increment: f64) -> f64 {
    if increment <= 0.0 || !increment.is_finite() {
        return value;
    }
    (value / increment).round() * increment
}

/// Snaps `value` to the closest number in `points`.
pub fn snap_to_list(value: f64, points: &[f64]) -> f64 {
    points
        .iter()
        .copied()
        .min_by(|a, b| (a - value).abs().total_cmp(&(b - value).abs()))
        .unwrap_or(value)
}

/// Wraps `value` cleanly into `[min, max)`.
pub fn wrap(value: f64, min: f64, max: f64) -> f64 {
    let lo = min.min(max);
    let hi = min.max(max);
    let span = hi - lo;
    if span.abs() < 1e-12 {
        return lo;
    }
    lo + (value - lo).rem_euclid(span)
}

/// Maps `value` from `[in_min, in_max]` linearly into `[out_min, out_max]`.
pub fn map_range(value: f64, in_min: f64, in_max: f64, out_min: f64, out_max: f64) -> f64 {
    let span = in_max - in_min;
    if span.abs() < 1e-12 {
        return out_min;
    }
    out_min + ((value - in_min) / span) * (out_max - out_min)
}

/// Linear interpolation between `a` and `b` by factor `t`.
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Frame-rate-independent exponential damping from `current` toward `target`.
///
/// `lambda` is the responsiveness speed (higher = snappier, typical `4.0..=18.0`);
/// `dt_secs` is elapsed delta time in seconds.
pub fn damp(current: f64, target: f64, lambda: f64, dt_secs: f64) -> f64 {
    let factor = 1.0 - (-lambda.max(0.0) * dt_secs.max(0.0)).exp();
    lerp(current, target, factor.clamp(0.0, 1.0))
}

/// Rounds `value` to `decimals` decimal places.
pub fn round_to(value: f64, decimals: u8) -> f64 {
    let factor = 10_f64.powi(i32::from(decimals.min(9)));
    (value * factor).round() / factor
}

/// Pads the start of `text` to `target_len` using `pad_char`.
pub fn pad_start(text: &str, target_len: usize, pad_char: char) -> String {
    let cur = text.chars().count();
    if cur >= target_len {
        text.to_owned()
    } else {
        let prefix: String = std::iter::repeat_n(pad_char, target_len - cur).collect();
        format!("{prefix}{text}")
    }
}

/// Pads the end of `text` to `target_len` using `pad_char`.
pub fn pad_end(text: &str, target_len: usize, pad_char: char) -> String {
    let cur = text.chars().count();
    if cur >= target_len {
        text.to_owned()
    } else {
        let suffix: String = std::iter::repeat_n(pad_char, target_len - cur).collect();
        format!("{text}{suffix}")
    }
}

/// Converts degrees to radians.
pub fn deg_to_rad(deg: f64) -> f64 {
    deg * PI / 180.0
}

/// Converts radians to degrees.
pub fn rad_to_deg(rad: f64) -> f64 {
    rad * 180.0 / PI
}

/// Deterministically shuffles a slice in-place using SplitMix64 (Fisher-Yates).
pub fn shuffle_seeded<T>(items: &mut [T], seed: u64) {
    if items.len() <= 1 {
        return;
    }
    let mut state = seed;
    for i in (1..items.len()).rev() {
        state = splitmix64(state.wrapping_add(i as u64 + 1));
        let j = (state as usize) % (i + 1);
        items.swap(i, j);
    }
}

/// Granularity for splitting text strings into staggered motion targets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TextSplitMode {
    Lines,
    Words,
    #[default]
    Chars,
}

/// Single split text unit with hierarchical indices for 1D or 2D staggered choreography.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextSegment {
    pub text: String,
    pub index: usize,
    pub line_index: usize,
    pub word_index: usize,
    pub char_index: usize,
}

/// Splits `source` into lines, words, or characters for staggered typography animations.
pub fn split_text(source: &str, mode: TextSplitMode) -> Vec<TextSegment> {
    let mut out = Vec::new();
    let mut global_idx = 0usize;
    let mut global_word = 0usize;
    let mut global_char = 0usize;

    for (line_idx, line) in source.lines().enumerate() {
        match mode {
            TextSplitMode::Lines => {
                out.push(TextSegment {
                    text: line.to_owned(),
                    index: global_idx,
                    line_index: line_idx,
                    word_index: global_word,
                    char_index: global_char,
                });
                global_idx += 1;
                global_word += line.split_whitespace().count();
                global_char += line.chars().count();
            }
            TextSplitMode::Words => {
                for word in line.split_whitespace() {
                    out.push(TextSegment {
                        text: word.to_owned(),
                        index: global_idx,
                        line_index: line_idx,
                        word_index: global_word,
                        char_index: global_char,
                    });
                    global_idx += 1;
                    global_word += 1;
                    global_char += word.chars().count();
                }
            }
            TextSplitMode::Chars => {
                let mut in_word = false;
                for ch in line.chars() {
                    if ch.is_whitespace() {
                        if in_word {
                            global_word += 1;
                            in_word = false;
                        }
                        continue;
                    }
                    in_word = true;
                    out.push(TextSegment {
                        text: ch.to_string(),
                        index: global_idx,
                        line_index: line_idx,
                        word_index: global_word,
                        char_index: global_char,
                    });
                    global_idx += 1;
                    global_char += 1;
                }
                if in_word {
                    global_word += 1;
                }
            }
        }
    }
    out
}
