//! Pure scroll rubber-banding math shared by scroll physics and the compositor's `InteractionTracker`.

/// The constant of the rubber band.
const RUBBER_BAND_CONSTANT: f64 = 0.55;

/// The rubber band of a pull past an edge: `(1 - 1 / (pull * 0.55 / dimension + 1)) * dimension`,
/// the distance shown for a pull, which approaches `dimension`. The rubber band of the scroll
/// views of iOS and macOS with the viewport as the dimension, and of the composition
/// `InteractionTracker` with its overpan limit.
#[inline]
pub fn rubber_band_distance(pull: f64, dimension: f64) -> f64 {
    if pull <= 0.0 || dimension <= 0.0 {
        return 0.0;
    }
    (1.0 - 1.0 / (pull * RUBBER_BAND_CONSTANT / dimension + 1.0)) * dimension
}

/// The inverse of [`rubber_band_distance`].
#[inline]
pub fn rubber_band_pull(distance: f64, dimension: f64) -> f64 {
    if distance <= 0.0 || dimension <= 0.0 {
        return 0.0;
    }
    let share = (distance / dimension).min(0.999);
    dimension / RUBBER_BAND_CONSTANT * (1.0 / (1.0 - share) - 1.0)
}
