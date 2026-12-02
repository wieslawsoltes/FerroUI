//! The decoder of vector images (SVG documents) that a crate registers.
//!
//! The base library decodes bitmaps only. A crate that draws SVG documents as vectors (for
//! example `ferroui-media-svg`) registers its decoder here from its `register_types()`; the
//! converter of image references in markup (`Source="/Assets/icon.svg"`) then hands an `.svg`
//! reference to it and receives an image that draws through the drawing context. An application
//! that registers no decoder links nothing of it, and an `.svg` reference fails to load there as
//! it did before.

use crate::media::IImage;
use std::cell::Cell;
use std::io::{self, Read};
use std::rc::Rc;

/// Decodes the bytes of a vector image. The bytes are untrusted: a decoder bounds the work it
/// does, fetches no external reference, and fails with an error rather than panicking.
pub type VectorImageDecoder = fn(&[u8]) -> io::Result<Rc<dyn IImage>>;

/// The largest vector image document read from a stream, in bytes: a larger document fails to
/// load without being read to its end.
pub const MAX_VECTOR_IMAGE_BYTES: usize = 16 * 1024 * 1024;

crate::ferro_thread_local! {
    static DECODER: Cell<Option<VectorImageDecoder>> = const { Cell::new(None) };
}

/// The registered decoder of vector images of the thread.
pub struct VectorImages;

impl VectorImages {
    /// Registers the decoder of SVG documents. A later registration replaces an earlier one.
    pub fn register(decoder: VectorImageDecoder) {
        DECODER.with(|slot| slot.set(Some(decoder)));
    }

    /// The registered decoder, if a crate registered one.
    pub fn decoder() -> Option<VectorImageDecoder> {
        DECODER.with(Cell::get)
    }

    /// Whether a path or URI names an SVG document: its path (before a query or a fragment)
    /// ends in `.svg`, in any case.
    pub fn is_vector_path(reference: &str) -> bool {
        let path = reference.split(['?', '#']).next().unwrap_or(reference);
        path.len() >= 4 && path[path.len() - 4..].eq_ignore_ascii_case(".svg")
    }

    /// Reads a vector image document from `stream`, at most [`MAX_VECTOR_IMAGE_BYTES`] of it,
    /// and decodes it with the registered decoder.
    pub fn decode_stream(stream: &mut dyn io::Read) -> io::Result<Rc<dyn IImage>> {
        let decoder = Self::decoder().ok_or_else(|| {
            io::Error::new(io::ErrorKind::Unsupported, "no vector image decoder is registered")
        })?;
        let mut bytes = Vec::new();
        stream
            .take(MAX_VECTOR_IMAGE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() > MAX_VECTOR_IMAGE_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "the vector image is larger than the limit",
            ));
        }
        decoder(&bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::DrawingContext;
    use crate::{Rect, Size};

    struct Empty;
    impl IImage for Empty {
        fn size(&self) -> Size {
            Size::new(1.0, 2.0)
        }
        fn draw(&self, _context: &mut DrawingContext<'_>, _source: Rect, _destination: Rect) {}
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    #[test]
    fn svg_paths_are_recognised_without_their_query_or_fragment() {
        for reference in ["a.svg", "/Assets/Icon.SVG", "avares://x/y.svg?v=2", "z.Svg#frag"] {
            assert!(VectorImages::is_vector_path(reference), "{reference}");
        }
        for reference in ["a.png", "svg", "a.svgz", "a.svg.png", ""] {
            assert!(!VectorImages::is_vector_path(reference), "{reference}");
        }
    }

    #[test]
    fn decode_stream_uses_the_registered_decoder_and_bounds_the_input() {
        fn decode(bytes: &[u8]) -> io::Result<Rc<dyn IImage>> {
            if bytes.starts_with(b"<svg") {
                Ok(Rc::new(Empty))
            } else {
                Err(io::Error::new(io::ErrorKind::InvalidData, "not svg"))
            }
        }
        VectorImages::register(decode);
        let image = VectorImages::decode_stream(&mut &b"<svg/>"[..]).unwrap();
        assert_eq!(image.size(), Size::new(1.0, 2.0));
        assert!(VectorImages::decode_stream(&mut &b"png"[..]).is_err());
        let large = vec![b' '; MAX_VECTOR_IMAGE_BYTES + 1];
        let error = VectorImages::decode_stream(&mut &large[..]).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }
}
