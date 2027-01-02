//! Draws worksheets, without a user interface framework.
//!
//! The crate stands on the rendering contracts and the compositor alone: an application can show a
//! workbook in a window of its own, and a server can draw one into an image.

mod cache;
mod canvas;
mod changes;
mod controls;
mod diagrams;
mod drawings;
mod fit;
mod headings;
mod layout;
mod outline;
mod overlay;
mod pages;
mod paint;
mod pivot_charts;
mod scene;
mod shapes;
mod slicers;
#[cfg(test)]
mod testing;
mod text;
mod theme;
mod view;

pub use cache::{Appearance, Cache, CellFont};
pub use canvas::{Canvas, ImmediateCanvas, RecordingCanvas, SceneCanvas};
pub use controls::{ControlPart, ControlView, PaintedControl};
pub use diagrams::{lay_out_diagram, PaintedDiagram};
pub use drawings::{
    anchor_after, anchor_area, anchor_at, cells_under, DrawingInput, DrawingLayer, DrawingPlace, Painted, PaintedChart,
};
pub use fit::Fitter;
pub use layout::{Scale, SheetLayout, Track, PIXELS_PER_POINT};
pub use overlay::{fill_handle, Frame, Overlay, FILL_HANDLE};
pub use pages::{
    PageArea, PageBand, PageBreaks, PageContent, PageEdge, PageGrid, PageOptions, PagePlanner, Pages, PrintedSheet, SheetPage,
};
pub use paint::{expand_button, filter_button, PaintOptions, SheetPainter};
pub use pivot_charts::{follow_pivot_tables, refresh_charts};
pub use scene::{SceneView, SheetScene, Work};
pub use slicers::{slicer_styles, PaintedSlicer, SlicerButtonColors, SlicerColors, SlicerPart, SlicerView};
pub use theme::Colors;
pub use view::{Band, Hit, ViewLayout, ViewOptions};
