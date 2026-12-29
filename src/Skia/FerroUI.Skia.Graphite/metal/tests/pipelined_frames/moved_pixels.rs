//! Pixels of a layer that are moved in place of being drawn again (docs/porting/desktop-performance.md, section 9.152): they are the bytes
//! that were there, whoever draws the frame after them, they are moved after the frame before was shown, and it costs two passes of the GPU
//! and no texture that is made anew. When they may be moved is decided by the compositor, whose tests are in `FerroUI.Base`.

use super::*;
use ferroui_rendering_contracts::platform::{IDrawingContextLayerImpl, LtrbPixelRect, MovedPixels};

const MODES: [SkiaFramePipelining; 2] = [SkiaFramePipelining::Adaptive, SkiaFramePipelining::On];

fn moved(area: [i32; 4], by: (i32, i32)) -> MovedPixels {
    MovedPixels { area: LtrbPixelRect::new(area[0], area[1], area[2], area[3]), by }
}

/// The parts of the area of `moved` that have no pixels from inside of it: above, below, left and right of what has.
fn uncovered(moved: &MovedPixels) -> Vec<Rect> {
    let area = moved.area;
    let rect = |left: i32, top: i32, right: i32, bottom: i32| {
        Rect::new(f64::from(left), f64::from(top), f64::from(right - left), f64::from(bottom - top))
    };
    let Some(kept) = moved.kept() else { return vec![rect(area.left, area.top, area.right, area.bottom)] };
    [
        rect(area.left, area.top, area.right, kept.top),
        rect(area.left, kept.bottom, area.right, area.bottom),
        rect(area.left, kept.top, kept.left, kept.bottom),
        rect(kept.right, kept.top, area.right, kept.bottom),
    ]
    .into_iter()
    .filter(|part| part.width > 0.0 && part.height > 0.0)
    .collect()
}

/// Draws a frame, band by band where the layer records it so and `in_bands` asks for it, as the compositor does.
fn draw_frame(layer: &SurfaceRenderTarget, in_bands: bool, draw: impl Fn(&mut dyn IDrawingContextImpl)) {
    if in_bands && layer.record_in_bands(None, &mut |_, context| draw(context)) {
        return;
    }
    let mut context = layer.create_drawing_context();
    draw(&mut *context);
    context.dispose();
}

fn fill(context: &mut dyn IDrawingContextImpl, rect: Rect, color: u32) {
    context.draw_rectangle(Some(&solid(color)), None, RoundedRect::from_rect(rect), &BoxShadows::default());
}

/// The bytes `before` after `moves`, with the parts they leave open of one color.
fn after(before: &[u8], moves: &[MovedPixels], color: [u8; 4]) -> Vec<u8> {
    let mut after = before.to_vec();
    let at = |x: i32, y: i32| ((y * WIDTH + x) * 4) as usize;
    for moved in moves {
        for (y, x) in (moved.area.top..moved.area.bottom).flat_map(|y| (moved.area.left..moved.area.right).map(move |x| (y, x))) {
            let from = (x - moved.by.0, y - moved.by.1);
            let is_inside = (moved.area.left..moved.area.right).contains(&from.0) && (moved.area.top..moved.area.bottom).contains(&from.1);
            let pixel: [u8; 4] = match is_inside {
                true => before[at(from.0, from.1)..][..4].try_into().expect("four bytes"),
                false => color,
            };
            after[at(x, y)..][..4].copy_from_slice(&pixel);
        }
    }
    after
}

fn assert_same_bytes(expected: &[u8], shown: &[u8], what: &str) {
    assert_eq!(expected.len(), shown.len());
    let pixels = || expected.chunks_exact(4).zip(shown.chunks_exact(4)).enumerate().filter(|(_, (a, b))| a != b);
    let first: Vec<_> = pixels().take(8).map(|(at, (a, b))| (at as i32 % WIDTH, at as i32 / WIDTH, a.to_vec(), b.to_vec())).collect();
    assert!(first.is_empty(), "{what}: {} pixels differ, the first (x, y, expected, shown) {first:?}", pixels().count());
}

/// The scene has every kind of drawing, half transparent ones as well: wherever its pixels are moved to, they are the same bytes, those a move
/// before has moved among them.
#[test]
fn moved_pixels_are_the_bytes_that_were_there() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let cases: [&[MovedPixels]; 7] = [
        &[moved([0, 0, WIDTH, HEIGHT], (0, -20))],
        &[moved([10, 30, 300, 240], (0, 37))],
        &[moved([10, 30, 300, 240], (13, 0))],
        &[moved([33, 17, 211, 201], (-7, 5))],
        // Farther than what is left of it, and one that keeps nothing.
        &[moved([40, 40, 200, 140], (0, 90))],
        &[moved([40, 40, 200, 140], (0, 100))],
        &[moved([0, 0, 150, HEIGHT], (0, -9)), moved([150, 0, WIDTH, HEIGHT], (0, 16))],
    ];
    for mode in MODES {
        for in_bands in [false, true] {
            let layers = Layers::new(&device, mode);
            let layer = &layers.pipelined;
            assert!(layer.move_pixels(&[]), "the layer can move pixels");
            draw_frame(layer, in_bands, draw_scene);
            let mut shown = bytes(layer);
            for (number, moves) in cases.iter().enumerate() {
                assert!(layer.move_pixels(moves));
                draw_frame(layer, in_bands, |context| {
                    moves.iter().flat_map(uncovered).for_each(|part| fill(context, part, 0xff336699));
                });
                assert!(mode != SkiaFramePipelining::On || layers.is_pending(), "the threads draw the frame");
                let expected = after(&shown, moves, [0x33, 0x66, 0x99, 0xff]);
                shown = bytes(layer);
                assert_same_bytes(&expected, &shown, &format!("move {number}, {mode:?}, in bands: {in_bands}"));
            }
            layers.dispose();
        }
    }
}

/// A frame in the threads is shown a tick after it is drawn. What it moves is moved then, too: until then the window shows the frame before.
#[test]
fn a_pipelined_frame_moves_pixels_after_the_frame_before_it_is_shown() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::On);
    let layer = &layers.pipelined;
    draw_frame(layer, false, draw_scene);
    let mut before = bytes(layer);
    let target = window(&layers, WIDTH, HEIGHT);
    let show = || {
        let mut context = target.create_drawing_context();
        assert!(layer.blit_replacing(&mut *context), "the layer covers the target");
        context.dispose();
        layers.gr_context.flush();
    };
    for by in [-12, -12, 30, 7] {
        let moves = [moved([20, 10, 300, 250], (0, by))];
        assert!(layer.move_pixels(&moves));
        draw_frame(layer, true, |context| uncovered(&moves[0]).into_iter().for_each(|part| fill(context, part, 0xff336699)));
        assert!(layers.is_pending());
        show();
        assert_same_bytes(&before, &bytes(&target), "the window shows the frame before");
        layer.complete_pending_frame();
        show();
        before = after(&before, &moves, [0x33, 0x66, 0x99, 0xff]);
        assert_same_bytes(&before, &bytes(&target), "and then the frame");
    }
    target.dispose();
    layers.dispose();
}

/// Rows of one color with a text and a bar that ends between two pixels, `offset` pixels from where they were first, at `scale`.
fn draw_list(context: &mut dyn IDrawingContextImpl, offset: (i32, i32), scale: f64, with_corners: bool) {
    context.set_transform(Matrix::create_scale(scale, scale) * Matrix::create_translation(f64::from(offset.0), f64::from(offset.1)));
    for row in -40..60 {
        let (top, color) = (f64::from(row) * 20.0, [0xfff4f4f8, 0xffe0e8f0, 0xffd0e0c8][(row + 60) as usize % 3]);
        fill(context, Rect::new(-400.0, top, 1200.0, 20.0), color);
        fill(context, Rect::new(200.3, top + 4.0, 41.9, 12.0), 0xff2060c0);
        if with_corners {
            let button = RoundedRect::from_radius(Rect::new(140.0, top + 3.0, 40.0, 14.0), 4.0);
            context.draw_rectangle(Some(&solid(0xffc06020)), None, button, &BoxShadows::default());
        }
        if let Some(run) = glyph_run(&format!("Row {row} of the list"), 12.0, Point::new(8.2, top + 14.3)) {
            context.draw_glyph_run(Some(&solid(0xff202020)), &run);
        }
    }
    context.set_transform(Matrix::IDENTITY);
}

/// A list that is scrolled by whole pixels, at any scale of the window: one layer draws all of it in every frame, the other moves its pixels
/// and draws what came into view. They show the same bytes. Where the edge of that strip cuts a corner, its pixels may be another shade, as
/// with any frame that draws a part of the window (see the head of the file above).
#[test]
fn a_scrolled_list_shows_the_bytes_of_a_drawing_of_all() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let viewport = [16, 8, 304, 248];
    let inside = Rect::new(16.0, 8.0, 288.0, 240.0);
    for (mode, scale, with_corners) in MODES.into_iter().flat_map(|mode| {
        [1.0, 1.25, 1.5].into_iter().flat_map(move |scale| [(mode, scale, false), (mode, scale, true)])
    }) {
        let layers = Layers::new(&device, mode);
        let mut offset = (0, 0);
        let whole = |context: &mut dyn IDrawingContextImpl, offset: (i32, i32)| {
            context.push_clip(inside);
            draw_list(context, offset, scale, with_corners);
            context.pop_clip();
        };
        draw_frame(&layers.ordinary, false, |context| whole(context, offset));
        draw_frame(&layers.pipelined, true, |context| whole(context, offset));
        for by in [(0, -20), (0, -3), (0, -3), (0, 11), (0, 90), (0, -61), (5, 0), (-3, -7), (0, 25)] {
            offset = (offset.0 + by.0, offset.1 + by.1);
            draw_frame(&layers.ordinary, false, |context| whole(context, offset));
            let moves = [moved(viewport, by)];
            assert!(layers.pipelined.move_pixels(&moves));
            draw_frame(&layers.pipelined, true, |context| {
                for part in uncovered(&moves[0]) {
                    context.push_clip(part);
                    draw_list(context, offset, scale, with_corners);
                    context.pop_clip();
                }
            });
        }
        let what = format!("{mode:?} at {scale}, with corners: {with_corners}");
        match with_corners {
            true => layers.assert_pixels_within(&what, 120, 48),
            false => layers.assert_same_pixels(&what),
        }
        layers.dispose();
    }
}

/// The pixels go once onto a texture of the cache and once back, and nothing else is read or made.
#[test]
fn moved_pixels_cost_two_passes_and_make_nothing_new() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let layers = Layers::new(&device, SkiaFramePipelining::Adaptive);
    let layer = &layers.pipelined;
    draw_frame(layer, false, draw_scene);
    let frame = |moves: bool| {
        let moved = moved([20, 10, 300, 250], (0, -12));
        assert!(!moves || layer.move_pixels(&[moved]));
        draw_frame(layer, false, |context| uncovered(&moved).into_iter().for_each(|part| fill(context, part, 0xff336699)));
        layers.gr_context.flush();
        let context = layers.gr_context.shared_context().expect("the context is alive");
        assert!(context.lock().submit_and_wait());
    };
    (0..12).for_each(|_| frame(true));
    (0..12).for_each(|_| frame(false));
    let without = count(&device, || frame(false));
    (0..12).for_each(|_| frame(true));
    let with = count(&device, || frame(true));
    assert_eq!(1, without.passes.len(), "{without:?}");
    assert!(with.passes.len() <= 3, "{with:?}");
    assert!(with.textures.is_empty() && with.buffers.is_empty(), "{with:?}");
    assert!(with.commits <= without.commits + 1, "{with:?}");
    layers.dispose();
}

/// Moving pixels without drawing another frame applies them before a readback of the layer, and an
/// out-of-bounds move is rejected without moving any rectangle in the batch.
#[test]
fn moved_pixels_apply_before_readback_and_reject_out_of_bounds() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    for mode in MODES {
        let layers = Layers::new(&device, mode);
        let layer = &layers.pipelined;
        draw_frame(layer, false, draw_scene);
        let before = bytes(layer);
        let moves = [moved([0, 0, WIDTH, HEIGHT], (0, -20))];
        assert!(layer.move_pixels(&moves));
        let shown = bytes(layer);
        let mut expected = before.clone();
        let at = |x: i32, y: i32| ((y * WIDTH + x) * 4) as usize;
        for (y, x) in (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (y, x))) {
            let from_y = y + 20;
            if (0..HEIGHT).contains(&from_y) {
                expected[at(x, y)..][..4].copy_from_slice(&before[at(x, from_y)..][..4]);
            }
        }
        assert_same_bytes(&expected, &shown, &format!("move without frame, {mode:?}"));
        let over = [moved([0, 0, 40, 30], (0, 5)), moved([40, 0, WIDTH + 10, HEIGHT], (0, 5))];
        assert!(!layer.move_pixels(&over));
        assert_same_bytes(&shown, &bytes(layer), &format!("out-of-bounds move rejected, {mode:?}"));
        layers.dispose();
    }
}
