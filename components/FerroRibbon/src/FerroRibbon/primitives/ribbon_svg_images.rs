//! SVG icons drawn as geometry through the drawing context, on the GPU of every backend: the SVG
//! images of FerroUI (`ferroui-media-svg`), which parse the document once and draw its paths at
//! the scale of every frame. Nothing is rasterised on the CPU.
use ferroui_base::{WeakRef, media::IImage};
use ferroui_controls::Image;
use std::{io, rc::Rc};

/// Decodes `bytes` into an icon. `_target`, the `Image` that shows it, is not needed: the
/// geometry is drawn at the scale of every frame. A document beyond the limits of the decoder or
/// a malformed one fails, and the icon shows nothing.
pub(super) fn decode_svg(bytes: &[u8], _target: WeakRef<Image>) -> io::Result<Rc<dyn IImage>> {
    ferroui_media_svg::decode(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::media::{DrawingContext, PlatformDrawingContext};
    use ferroui_base::rendering::testing::{DrawingLog, MockDrawingContextImpl};
    use ferroui_base::{Rect, Size};

    fn record(image: &dyn IImage, source: Rect, destination: Rect) -> DrawingLog {
        let log = DrawingLog::new();
        let mut platform_impl = MockDrawingContextImpl::new(log.clone());
        let mut core = PlatformDrawingContext::borrowed(&mut platform_impl);
        let mut context = DrawingContext::new(&mut core);
        image.draw(&mut context, source, destination);
        context.dispose();
        log
    }

    const ICON: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 16 16">
        <defs><linearGradient id="g" x1="0" y1="0" x2="16" y2="0" gradientUnits="userSpaceOnUse">
            <stop offset="0" stop-color="#ff0000"/><stop offset="1" stop-color="#0000ff"/></linearGradient></defs>
        <rect x="1" y="1" width="14" height="14" fill="url(#g)" stroke="#000000" stroke-width="2"/>
        <g opacity="0.5"><circle cx="8" cy="8" r="3" fill="#00ff00"/></g>
    </svg>"##;

    /// The icon is drawn as geometry with its brushes and pen, under the transform that maps it
    /// onto the destination: no bitmap is drawn for a vector icon.
    #[test]
    fn a_vector_icon_is_drawn_as_geometry_and_never_as_a_bitmap() {
        crate::group_tests::run(|| {
            let image = decode_svg(ICON, Image::new().downgrade()).expect("the icon parses");
            assert_eq!(image.size(), Size::new(16.0, 16.0));
            let log = record(&*image, Rect::new(0.0, 0.0, 16.0, 16.0), Rect::new(10.0, 20.0, 32.0, 32.0));
            let entries = log.entries();
            assert_eq!(log.count("DrawBitmap"), 0, "{entries:?}");
            assert_eq!(log.count("DrawGeometry"), 2, "the rectangle and the circle: {entries:?}");
            assert_eq!(log.count("PushOpacity"), 1, "the group opacity: {entries:?}");
            assert_eq!(log.count("PushClip"), 1, "clipped to the destination: {entries:?}");
        });
    }
}
