//! A surface that is drawn for a frame goes to the GPU with the frame (docs/porting/desktop-performance.md, section 9.r8-pixels-1). What
//! leaves the context before the end of the frame has what was drawn on it all the same: the one who hands it out sends the commands. The
//! GPU backends include this file by its path.

use super::{ImmutableBitmap, SurfaceRenderTarget, SurfaceRenderTargetCreateInfo};
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{BoxShadows, Colors};
use ferroui_base::platform::{IBitmapImpl, IDrawingContextImpl, IDrawingContextLayerImpl, IPlatformRenderInterfaceContext};
use ferroui_base::{PixelSize, Rect, RoundedRect, Vector};
use ferroui_skia_core::{ISkiaApiLeaseFeature, SkiaContext};
use std::any::TypeId;
use std::rc::Rc;

const SIZE: i32 = 64;
const GROUND: [u8; 4] = [0x25, 0x63, 0xeb, 0xff];
const DRAWN: [u8; 4] = [0x22, 0xc5, 0x5e, 0xff];

fn fill(context: &mut dyn IDrawingContextImpl, [red, green, blue, alpha]: [u8; 4], area: Rect) {
    let brush = ImmutableSolidColorBrush::from_uint32(u32::from_be_bytes([alpha, red, green, blue]));
    context.draw_rectangle(Some(&brush), None, RoundedRect::from_rect(area), &BoxShadows::default());
}

fn pixel(image: &skia_safe::Image, x: i32, y: i32) -> [u8; 4] {
    let info = skia_safe::ImageInfo::new((1, 1), skia_safe::ColorType::RGBA8888, skia_safe::AlphaType::Premul, None);
    let mut pixel = [0; 4];
    assert!(image.read_pixels(&info, &mut pixel, 4, (x, y), skia_safe::image::CachingHint::Disallow), "the pixels are in memory");
    pixel
}

fn image_of(bitmap: &dyn std::any::Any) -> skia_safe::Image {
    bitmap.downcast_ref::<ImmutableBitmap>().expect("a bitmap of Skia").image().clone()
}

fn snapshot(surface: &SurfaceRenderTarget) -> skia_safe::Image {
    image_of(surface.create_non_affined_snapshot().as_any())
}

fn shared_snapshot(surface: &SurfaceRenderTarget) -> skia_safe::Image {
    image_of(surface.create_shared_snapshot().as_any())
}

fn saved(surface: &SurfaceRenderTarget) -> skia_safe::Image {
    let mut file = Vec::new();
    surface.save(&mut file, &BitmapEncoderOptions::from(PngBitmapEncoderOptions::default())).expect("the surface is saved");
    skia_safe::Image::from_encoded(skia_safe::Data::new_copy(&file)).expect("the file is a picture")
}

/// Reads a surface that was drawn within a frame before the frame ends, in each way there is, and gives the API of the device away; the
/// frame shows what was drawn before and after. `window` is what the frame is drawn on, `flushes` tells how often the context was flushed.
pub(crate) fn check(context: &SkiaContext, window: SurfaceRenderTargetCreateInfo, flushes: impl Fn() -> u64) {
    let window = SurfaceRenderTarget::new(SurfaceRenderTargetCreateInfo {
        width: SIZE,
        height: SIZE,
        dpi: Vector::new(96.0, 96.0),
        disable_manual_fbo: true,
        ..window
    });
    let all = Rect::new(0.0, 0.0, f64::from(SIZE), f64::from(SIZE));
    let (left, right) = (Rect::new(0.0, 0.0, 32.0, 64.0), Rect::new(32.0, 0.0, 32.0, 64.0));
    // Draws a frame that has the surface at its right, and `leave` what happens between the two.
    let frame = |name: &str, leave: &dyn Fn(&mut dyn IDrawingContextImpl, &SurfaceRenderTarget)| {
        let mut frame = window.create_drawing_context();
        frame.clear(Colors::MAGENTA);
        fill(&mut *frame, GROUND, left);

        let begun = flushes();
        let surface: Rc<dyn IDrawingContextLayerImpl> =
            context.create_offscreen_render_target(PixelSize::new(SIZE, SIZE), Vector::new(1.0, 1.0), true);
        let mut drawing = surface.create_drawing_context();
        fill(&mut *drawing, DRAWN, all);
        drawing.dispose();
        assert_eq!(begun, flushes(), "{name}: the surface goes with the frame");

        leave(&mut *frame, surface.as_any().downcast_ref().expect("a surface of Skia"));
        assert!(flushes() > begun, "{name}: what was drawn is sent before the pixels leave");

        frame.draw_bitmap(&*surface, 1.0, right, right);
        frame.dispose();
        surface.dispose();
        let shown = snapshot(&window);
        for (x, color) in [(0, GROUND), (31, GROUND), (32, DRAWN), (63, DRAWN)] {
            assert_eq!(color, pixel(&shown, x, 40), "{name}: the frame at {x}");
        }
    };

    let ways: [(&str, fn(&SurfaceRenderTarget) -> skia_safe::Image); 3] =
        [("snapshot", snapshot), ("shared snapshot", shared_snapshot), ("save", saved)];
    for (name, read) in ways {
        frame(name, &|_, surface| {
            let image = read(surface);
            for at in [0, 33, 63] {
                assert_eq!(DRAWN, pixel(&image, at, at), "{name}: the surface at {at}, {at}");
            }
        });
    }
    frame("lease of the device", &|frame, _| {
        let feature = frame
            .get_feature(TypeId::of::<dyn ISkiaApiLeaseFeature>())
            .and_then(|feature| feature.downcast_ref::<Rc<dyn ISkiaApiLeaseFeature>>().cloned())
            .expect("the drawing context of a surface leases Skia");
        let lease = feature.lease();
        lease.try_lease_platform_graphics_api().expect("the API of the device").dispose();
        lease.dispose();
    });
    window.dispose();
}
