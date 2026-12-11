//! SVG icons without the feature `svg-icons`: a load of an SVG document fails, and the icon shows
//! nothing, as an icon whose file cannot be read (#1549, item 4).
use ferroui_base::{WeakRef, media::IImage};
use ferroui_controls::Image;
use std::{io, rc::Rc};

/// Fails: SVG icons need the feature `svg-icons` of the crate.
pub(super) fn decode_svg(_bytes: &[u8], _target: WeakRef<Image>) -> io::Result<Rc<dyn IImage>> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "SVG icons need the feature `svg-icons` of ferroribbon",
    ))
}
