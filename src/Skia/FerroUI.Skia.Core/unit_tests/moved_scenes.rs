//! Pixels that a layer moves in place of drawing them again (docs/porting/desktop-performance.md, section 9.152) are the bytes that were
//! there, and all others stay. The check for the layer of any target of Skia: the tests of this crate have it for a surface in memory, and
//! the GPU backends include this file by its path.

use super::{ImmutableBitmap, SurfaceRenderTarget, SurfaceRenderTargetCreateInfo};
use ferroui_base::media::Colors;
use ferroui_base::platform::{AlphaFormat, IDrawingContextLayerImpl, LtrbPixelRect, MovedPixels, PixelFormat};
use ferroui_base::{PixelSize, Rect, Vector};

const WIDTH: i32 = 80;
const HEIGHT: i32 = 60;
const DPI: Vector = Vector::new(96.0, 96.0);

fn moved(area: [i32; 4], by: (i32, i32)) -> MovedPixels {
    MovedPixels { area: LtrbPixelRect::new(area[0], area[1], area[2], area[3]), by }
}

fn bytes(layer: &SurfaceRenderTarget) -> Vec<u8> {
    let snapshot = layer.create_shared_snapshot();
    let image = snapshot.as_any().downcast_ref::<ImmutableBitmap>().expect("a bitmap of Skia").image();
    let info = skia_safe::ImageInfo::new((WIDTH, HEIGHT), skia_safe::ColorType::BGRA8888, skia_safe::AlphaType::Premul, None);
    let mut bytes = vec![0; (WIDTH * HEIGHT * 4) as usize];
    assert!(image.read_pixels(&info, &mut bytes, (WIDTH * 4) as usize, (0, 0), skia_safe::image::CachingHint::Disallow));
    bytes
}

/// A layer whose pixels all have another color, a third of them half transparent.
fn layer_with_a_pattern(info: SurfaceRenderTargetCreateInfo) -> SurfaceRenderTarget {
    let layer = SurfaceRenderTarget::new(SurfaceRenderTargetCreateInfo { width: WIDTH, height: HEIGHT, dpi: DPI, ..info });
    let pattern: Vec<u8> = (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .flat_map(|(x, y)| [x as u8, y as u8, (x ^ y) as u8, if (x + y) % 3 == 0 { 0x80 } else { 0xff }])
        .collect();
    let bitmap =
        ImmutableBitmap::from_pixels(PixelSize::new(WIDTH, HEIGHT), DPI, WIDTH * 4, PixelFormat::BGRA8888, AlphaFormat::Premul, &pattern)
            .expect("the pattern is a bitmap");
    let all = Rect::new(0.0, 0.0, f64::from(WIDTH), f64::from(HEIGHT));
    let mut context = layer.create_drawing_context();
    context.clear(Colors::TRANSPARENT);
    context.draw_bitmap(&bitmap, 1.0, all, all);
    context.dispose();
    assert!(bytes(&layer) == pattern, "the layer has the pattern");
    layer
}

/// The bytes after `moves`: a pixel whose place before was in the rectangle, too, has the bytes from there.
fn after(before: &[u8], moves: &[MovedPixels]) -> Vec<u8> {
    let at = |x: i32, y: i32| ((y * WIDTH + x) * 4) as usize;
    let mut after = before.to_vec();
    for MovedPixels { area, by } in moves {
        for (y, x) in (area.top..area.bottom).flat_map(|y| (area.left..area.right).map(move |x| (y, x))) {
            let from = (x - by.0, y - by.1);
            if (area.left..area.right).contains(&from.0) && (area.top..area.bottom).contains(&from.1) {
                after[at(x, y)..][..4].copy_from_slice(&before[at(from.0, from.1)..][..4]);
            }
        }
    }
    after
}

pub(crate) fn check_moved_pixels(info: SurfaceRenderTargetCreateInfo) {
    let layer = layer_with_a_pattern(info);
    assert!(layer.move_pixels(&[]), "the layer can move pixels");
    let mut shown = bytes(&layer);
    let cases: [&[MovedPixels]; 8] = [
        &[moved([0, 0, WIDTH, HEIGHT], (0, -20))],
        &[moved([0, 0, WIDTH, HEIGHT], (0, 7))],
        &[moved([5, 10, 70, 50], (0, 13))],
        &[moved([5, 10, 70, 50], (-9, 0))],
        &[moved([11, 3, 47, 41], (6, -5))],
        // One that is farther than half of the rectangle, and one that keeps nothing.
        &[moved([11, 3, 47, 41], (0, 30))],
        &[moved([11, 3, 47, 41], (0, 38))],
        &[moved([0, 0, 40, HEIGHT], (0, -9)), moved([40, 0, WIDTH, HEIGHT], (0, 16))],
    ];
    for (number, moves) in cases.iter().enumerate() {
        assert!(layer.move_pixels(moves), "move {number}");
        let expected = after(&shown, moves);
        shown = bytes(&layer);
        let differ = expected.chunks_exact(4).zip(shown.chunks_exact(4)).filter(|(a, b)| a != b).count();
        assert_eq!(differ, 0, "move {number}: pixels that are not the ones that were there");
    }
    // A rectangle that goes over the edge is not moved by a part of it: nothing is, and the frame draws all of it.
    let over = [moved([0, 0, 40, 30], (0, 5)), moved([40, 0, WIDTH + 10, HEIGHT], (0, 5))];
    assert!(!layer.move_pixels(&over));
    assert!(bytes(&layer) == shown, "nothing was moved");
}
