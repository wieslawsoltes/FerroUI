//! Pure ARGB/HSL/HSV color primitives and named CSS/XAML colors.

mod color;
mod colors;
mod hsl_color;
mod hsv_color;
pub(crate) mod known_colors;

pub use color::{Color, ScRgbColor};
pub use colors::Colors;
pub use hsl_color::HslColor;
pub use hsv_color::HsvColor;
pub(crate) use known_colors::{KnownColor, KnownColors};
