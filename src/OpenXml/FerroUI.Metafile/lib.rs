//! Windows metafiles for FerroUI: WMF with and without the header for its place, EMF, and the EMF+
//! records in the comments of EMF files.
//!
//! Office documents have pictures in these formats. [`vector_reader`] goes to the cache of images of
//! `ferroui-drawingml`, which then draws them like all others:
//!
//! ```
//! use ferroui_drawingml::drawing::ImageCache;
//!
//! let images = ImageCache::default();
//! images.add_vector_reader(ferroui_metafile::vector_reader());
//! ```
//!
//! A file is read in two steps. [`Picture::parse`] plays the records on a device that keeps the state
//! and the objects of a real one, and gives a list of a few kinds of [`Operation`]s. It needs no
//! render backend. [`Picture::to_scene`] makes the commands of the rendering contracts from them.
//! [`read`] does both.
//!
//! The data may come from anywhere. A record that is broken draws nothing and the others go on, and
//! what a file may cost in time and memory has an end: its bitmaps, outlines and clips together have
//! a budget that goes by the length of the file.
#![forbid(unsafe_code)]

mod bitmap;
mod bytes;
mod codepage;
mod font;
mod gdi;
mod operation;
mod outline;
mod pattern;
mod plus;
mod region;
mod scene;
mod text;

pub use bitmap::{Image, Pixel, Pixels};
pub use font::{Font, FontMetrics, FontSize, RoughFonts};
pub use operation::{
    Advance, Cap, Drawing, Gradient, Join, Mix, Operation, Paint, Picture, Repeat, Stroke, Text,
    Tiles,
};
pub use outline::Outline;
pub use region::{Combine, Region};

use ferroui_drawingml::drawing::Scene;
use ferroui_geometry::Size;
use ferroui_rendering_contracts::platform::IPlatformRenderInterface;
use std::rc::Rc;

/// A reader for [`ImageCache::add_vector_reader`](ferroui_drawingml::drawing::ImageCache::add_vector_reader).
pub type VectorReader = dyn Fn(
    &ferroui_drawingml::drawing::Image,
    &dyn IPlatformRenderInterface,
) -> Option<(Rc<Scene>, Size)>;

/// The reader of metafiles for the images of a document. It goes by the data and not by the media
/// type, which files often have wrong.
pub fn vector_reader() -> Box<VectorReader> {
    Box::new(|image, render| read(&image.data, render))
}

/// Reads a metafile as a scene, and its size in 1/96 inch. The text takes the fonts of this thread;
/// without a font manager and a text shaper it is left out.
pub fn read(data: &[u8], render: &dyn IPlatformRenderInterface) -> Option<(Rc<Scene>, Size)> {
    if !is_metafile(data) {
        return None;
    }
    let fonts = text::Fonts::current();
    let metrics: &dyn FontMetrics = fonts.as_ref().map_or(&RoughFonts, |fonts| fonts);
    let picture = Picture::parse(data, metrics)?;
    Some((
        Rc::new(scene::scene(&picture, render, fonts.as_ref())),
        picture.size,
    ))
}

/// Whether the data is a metafile, by its first bytes.
pub fn is_metafile(data: &[u8]) -> bool {
    gdi::wmf::is_wmf(data) || gdi::emf::is_emf(data)
}

impl Picture {
    /// Reads a metafile. `None` when the data is none, or when it says and draws nothing that gives
    /// it a size.
    pub fn parse(data: &[u8], fonts: &dyn FontMetrics) -> Option<Self> {
        Self::read(data, fonts, &mut operation::Output::new(data.len()))
    }

    /// The picture as commands for a render backend.
    pub fn to_scene(&self, render: &dyn IPlatformRenderInterface) -> Scene {
        scene::scene(self, render, text::Fonts::current().as_ref())
    }

    /// Reads a metafile that is in another picture.
    pub(crate) fn read(
        data: &[u8],
        fonts: &dyn FontMetrics,
        out: &mut operation::Output,
    ) -> Option<Self> {
        gdi::emf::read(data, fonts, out).or_else(|| gdi::wmf::read(data, fonts, out))
    }
}
