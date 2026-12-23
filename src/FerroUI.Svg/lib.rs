//! SVG images for FerroUI (#1260).
//!
//! An SVG document is decoded into [`SvgDocument`], a tree of paths, paints and clips, and
//! converted by [`SvgDocument::to_image`] to a `DrawingImage` of geometry drawings. Nothing is
//! rasterised here: the image is drawn as vectors through the drawing context of the backend, so
//! it stays sharp at any scale and on the GPU path of that backend.
//!
//! The input is untrusted. The decoder
//!
//! - bounds the bytes, the elements (after `use` is expanded), the nesting, the path segments and
//!   the size of the image ([`SvgLimits`]), and fails with an [`SvgError`] rather than a panic;
//! - rejects a document type definition, so no entity is expanded;
//! - fetches nothing: a reference is followed only to an element of the same document, and
//!   `image`, `script`, `style`, `foreignObject` and every other element it does not draw are
//!   skipped.
//!
//! In markup the image is `{SvgImage}`, from the default XML namespace with no prefix, and reads
//! only the assets of the application: `<Image Source="{SvgImage /Assets/logo.svg}" />`.
//!
//! Drawn: `svg`, `g`, `a`, `switch`, `use`, `symbol`, `path`, `rect`, `circle`, `ellipse`, `line`,
//! `polyline`, `polygon`, linear and radial gradients, `clipPath`, and the presentation attributes
//! of those, as attributes or in a `style` attribute. Not drawn: text, embedded images, masks,
//! filters, patterns and markers. What a document asks for and is not drawn is listed by
//! [`SvgDocument::unsupported_features`] and logged once.

mod async_svg_image;
mod color;
mod css;
mod decoder;
mod document;
mod embedded_image;
mod numbers;
mod path;
mod register_types;
mod svg_image_extension;
mod text_layout;
mod transform;

#[cfg(test)]
mod render_tests;
#[cfg(test)]
mod tests;

pub use async_svg_image::AsyncSvgImage;
pub use document::{SvgDocument, SvgError, SvgLimits};
pub use register_types::{register_types, ASSEMBLY};
pub use svg_image_extension::SvgImageExtension;
