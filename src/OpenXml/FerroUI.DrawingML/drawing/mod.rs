//! Drawing: what a shape becomes, as a [`Scene`] of commands over the rendering contracts.
//!
//! A scene holds geometries, brushes, bitmaps and glyph runs of a render backend, so it is made
//! once and drawn many times: into a drawing context of any backend ([`ImmediateTarget`]), or into
//! whatever implements [`DrawTarget`], such as the recorder of the compositor.

mod effects;
mod head;
mod images;
mod light;
mod paint;
mod print;
mod scene;
mod shape;
mod solid;
mod stroke;
mod svg;
#[cfg(test)]
mod tests;
mod tiff;
mod tones;

pub use head::PictureHead;
pub use images::{Image, ImageCache, ImageContent, ImageSource, NoImages, VectorReader};
pub use paint::{fill_brush, solid_brush, PaintArea};
pub use print::SceneRecorder;
pub use scene::{with_smooth_pictures, DrawCommand, DrawTarget, Group, ImmediateTarget, Layer, Scene};
pub use shape::{Painter, ShapeInput};
pub use stroke::{line_pen, stroke_path};
pub use tones::{Tone, Tones};

pub(crate) use effects::EffectInput;
pub(crate) use scene::rectangle_path;
pub(crate) use shape::place;
