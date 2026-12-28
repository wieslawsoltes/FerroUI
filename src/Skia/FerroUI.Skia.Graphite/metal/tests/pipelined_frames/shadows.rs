//! The shadow of a card is the same shadow wherever the card is (docs/porting/desktop-performance.md, section 9.153): its radii are one number in
//! pixels of the device, so Skia always blurs it with the mask it keeps, and never in passes of its own.

use super::*;

const CARD: (f64, f64) = (80.4, 50.3);
const RADIUS: f64 = 8.0;
/// How far the shadow reaches out of the card, and a pixel more.
const AROUND: i32 = 26;

fn draw_card(context: &mut dyn IDrawingContextImpl, scale: f64, at: (f64, f64)) {
    context.clear(Colors::WHITE);
    context.set_transform(Matrix::create_scale(scale, scale) * Matrix::create_translation(at.0, at.1));
    let card = RoundedRect::from_radius(Rect::new(0.0, 0.0, CARD.0, CARD.1), RADIUS);
    context.draw_rectangle(Some(&solid(0xfff0f0f8)), None, card, &BoxShadows::parse("0 4 12 #80000000").unwrap());
    context.set_transform(Matrix::IDENTITY);
}

/// The pixels of the card at `at` and around it.
fn crop(all: &[u8], scale: f64, at: (f64, f64)) -> Vec<[u8; 4]> {
    let (left, top) = (at.0.floor() as i32 - AROUND, at.1.floor() as i32 - AROUND);
    let (width, height) = ((CARD.0 * scale).ceil() as i32 + 2 * AROUND, (CARD.1 * scale).ceil() as i32 + 2 * AROUND);
    assert!(left >= 0 && top >= 0 && left + width <= WIDTH && top + height <= HEIGHT, "the card at {at:?} is in the layer");
    let pixel = |x: i32, y: i32| -> [u8; 4] { all[((y * WIDTH + x) * 4) as usize..][..4].try_into().expect("four bytes") };
    (top..top + height).flat_map(|y| (left..left + width).map(move |x| (x, y))).map(|(x, y)| pixel(x, y)).collect()
}

/// The card is moved by whole pixels. At some of the places the radii that Skia works out by itself are not equal: there the shadow was drawn
/// in more passes, and was another one.
#[test]
fn the_shadow_of_a_card_is_the_same_at_every_place() {
    let Some(device) = TestMetalDevice::try_new() else {
        eprintln!("skipped: no Metal device available");
        return;
    };
    let mut unequal = 0;
    for scale in [1.0, 1.25, 1.5] {
        let layers = Layers::new(&device, SkiaFramePipelining::Adaptive);
        let layer = &layers.ordinary;
        let frame = |at: (f64, f64)| {
            let mut context = layer.create_drawing_context();
            draw_card(&mut *context, scale, at);
            context.dispose();
            layers.gr_context.flush();
            assert!(layers.gr_context.shared_context().expect("the context is alive").lock().submit_and_wait());
        };
        let shape = skia_safe::RRect::new_rect_xy(
            skia_safe::Rect::from_xywh(0.0, 0.0, CARD.0 as f32, CARD.1 as f32),
            RADIUS as f32,
            RADIUS as f32,
        );
        // Whether the radii are equal for Skia by itself.
        let is_equal = |at: (f64, f64)| {
            let mut matrix = skia_safe::Matrix::scale((scale as f32, scale as f32));
            matrix.post_translate((at.0 as f32, (at.1 + 4.0 * scale) as f32));
            shape.transform(&matrix).is_some_and(|shape| shape.is_simple())
        };
        let places: Vec<(f64, f64)> =
            (0..8).flat_map(|y| (0..18).map(move |x| (26.3 + f64::from(x * 7), 26.7 + f64::from(y * 13)))).collect();
        let first = *places.iter().find(|at| is_equal(**at)).expect("Skia finds equal radii at most places");
        frame(first);
        frame(first);
        let work = count(&device, || frame(first));
        let expected = crop(&bytes(layer), scale, first);
        for at in places {
            unequal += usize::from(!is_equal(at));
            let here = count(&device, || frame(at));
            assert_eq!(work.passes.len(), here.passes.len(), "at {at:?} and {scale}: {here:?}, at {first:?}: {work:?}");
            let step = |(a, b): (&[u8; 4], &[u8; 4])| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
            let shown = crop(&bytes(layer), scale, at);
            let largest = expected.iter().zip(&shown).map(step).max().unwrap_or(0);
            assert!(largest <= 1, "the card at {at:?} and {scale} differs from the one at {first:?} by {largest}");
        }
        layers.dispose();
    }
    assert!(unequal > 0, "the test has no place at which Skia finds other radii");
}
