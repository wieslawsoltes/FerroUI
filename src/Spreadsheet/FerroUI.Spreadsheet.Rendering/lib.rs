//! Draws worksheets, without a user interface framework.
//!
//! The crate stands on the rendering contracts and the compositor alone: an application can show a
//! workbook in a window of its own, and a server can draw one into an image.

mod cache;
mod canvas;
mod changes;
mod headings;
mod layout;
mod overlay;
mod paint;
mod scene;
mod shapes;
#[cfg(test)]
mod testing;
mod text;
mod theme;
mod view;

pub use cache::{Appearance, Cache, CellFont};
pub use canvas::{Canvas, ImmediateCanvas, RecordingCanvas};
pub use layout::{Scale, SheetLayout, Track, PIXELS_PER_POINT};
pub use overlay::{fill_handle, Frame, Overlay, FILL_HANDLE};
pub use paint::{filter_button, PaintOptions, SheetPainter};
pub use scene::{SceneView, SheetScene, Work};
pub use theme::Colors;
pub use view::{Band, Hit, ViewLayout, ViewOptions};
