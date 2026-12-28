use super::super::test_mocks::MockDrawingContext;
use super::*;

const SIDE: usize = 96;

struct Dice(u64);

impl Dice {
    fn below(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % below
    }
}

/// How often each pixel is in one of the rectangles.
fn picture(rects: &[LtrbRect]) -> Vec<u8> {
    let mut picture = vec![0; SIDE * SIDE];
    for rect in rects {
        for y in rect.top as usize..rect.bottom as usize {
            for x in rect.left as usize..rect.right as usize {
                picture[y * SIDE + x] += 1;
            }
        }
    }
    picture
}

fn rects(random: &mut Dice, most: usize) -> Vec<LtrbRect> {
    let count = random.below(most);
    let mut place = |largest: usize| {
        let (x, y) = (random.below(SIDE), random.below(SIDE));
        let (right, bottom) = ((x + random.below(largest)).min(SIDE), (y + random.below(largest)).min(SIDE));
        LtrbRect::new(x as f64, y as f64, right as f64, bottom as f64)
    };
    (0..count).map(|at| place(if at % 7 == 0 { SIDE } else { 14 })).collect()
}

#[test]
fn every_pixel_of_the_rectangles_is_in_one_of_the_places() {
    let mut random = Dice(41);
    let mut places = Places::default();
    for _ in 0..2_000 {
        let rects = rects(&mut random, 40);
        places.set(&rects);
        let wanted: Vec<u8> = picture(&rects).iter().map(|times| (*times).min(1)).collect();
        assert_eq!(picture(places.rects()), wanted, "{rects:?}");
    }
}

#[test]
fn each_place_a_rectangle_touches_is_found_once() {
    let mut random = Dice(42);
    let mut places = Places::default();
    for _ in 0..2_000 {
        places.set(&rects(&mut random, 40));
        for _ in 0..20 {
            let (x, y) = (random.below(SIDE) as f64 - 10.25, random.below(SIDE) as f64 - 10.5);
            let looked_for = LtrbRect::new(x, y, x + random.below(60) as f64, y + random.below(60) as f64);
            let mut wanted: Vec<LtrbRect> = places.rects().iter().copied().filter(|place| place.intersects(looked_for)).collect();
            let mut found = Vec::new();
            places.each(looked_for, |place| found.push(place));
            let by_corner = |one: &LtrbRect, other: &LtrbRect| (one.top, one.left).partial_cmp(&(other.top, other.left)).unwrap();
            wanted.sort_by(by_corner);
            found.sort_by(by_corner);
            assert_eq!(found, wanted, "{looked_for:?}");
            assert_eq!(places.touches(looked_for), !wanted.is_empty(), "{looked_for:?}");
        }
    }
}

#[test]
fn no_place_is_touched_by_what_is_nowhere() {
    let mut places = Places::default();
    for _ in 0..2 {
        // Without any, and after a frame that had some.
        assert!(!places.touches(LtrbRect::new(-10.0, -10.0, 10.0, 10.0)));
        places.set(&[LtrbRect::new(0.0, 0.0, 10.0, 10.0)]);
        places.set(&[]);
    }
    places.set(&[LtrbRect::new(0.0, 40.0, 10.0, 50.0), LtrbRect::new(0.0, 400.0, 10.0, 500.0)]);
    for nowhere in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(!places.touches(LtrbRect::new(nowhere, nowhere, nowhere, nowhere)));
    }
    assert!(places.touches(LtrbRect::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY)));
}

/// By it the next frame is cut into rectangles: a drawing that lies in one costs what it always does.
#[test]
fn a_drawing_that_is_cut_costs_a_clip_for_each_part_and_another_drawing() {
    let mut places = Places::default();
    places.set(&[LtrbRect::new(0.0, 0.0, 10.0, 10.0), LtrbRect::new(20.0, 0.0, 30.0, 10.0)]);
    let in_places = InPlaces { places: &places, part: LtrbRect::new(0.0, 0.0, 96.0, 96.0), transform: Matrix::IDENTITY };
    let cost = |left: f64, right: f64| {
        let mut times = 0;
        let cost = in_places.draw(&mut MockDrawingContext::default(), LtrbRect::new(left, 2.0, right, 8.0), |_| times += 1);
        (times, cost)
    };
    assert_eq!((1, 0), cost(0.0, 10.0));
    assert_eq!((1, 1), cost(4.0, 15.0));
    assert_eq!((2, 3), cost(4.0, 25.0));
    assert_eq!((0, 0), cost(12.0, 18.0));
}
