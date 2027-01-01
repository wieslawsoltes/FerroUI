//! Lengths of the file format in device-independent pixels, 96 to an inch.

pub(crate) fn twips(twips: i32) -> f64 {
    f64::from(twips) / 15.0
}

pub(crate) fn emu(emu: i64) -> f64 {
    emu as f64 / 9525.0
}

pub(crate) fn half_points(half_points: i32) -> f64 {
    f64::from(half_points) * 2.0 / 3.0
}

pub(crate) fn points(points: f64) -> f64 {
    points * 4.0 / 3.0
}

/// The eighths of a point of a border.
pub(crate) fn eighths(eighths: i32) -> f64 {
    f64::from(eighths) / 6.0
}
