use super::{thread_number, HeldPixels, PixelPlace, IS_AWAITED};
use std::any::Any;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// Something that says when it goes.
struct Kept(Arc<AtomicBool>);

impl Drop for Kept {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

fn holder(place: &PixelPlace) -> u32 {
    place.holder.load(Ordering::Acquire)
}

/// Goes on as soon as another thread sleeps until the pixels are free.
fn until_somebody_waits(place: &PixelPlace) {
    while holder(place) & IS_AWAITED == 0 {
        thread::yield_now();
    }
}

#[test]
fn one_thread_has_the_pixels_as_often_as_it_locks_them() {
    let pixels = HeldPixels::default();
    let place = pixels.place();
    let first = pixels.enter();
    let second = pixels.enter();
    assert_eq!((holder(place), place.depth.get()), (thread_number(), 1));
    // In any order.
    drop(first);
    assert_eq!((holder(place), place.depth.get()), (thread_number(), 0));
    drop(second);
    assert_eq!(holder(place), 0);
}

#[test]
fn others_sleep_until_the_pixels_are_given_back() {
    let pixels = Arc::new(HeldPixels::default());
    let place = pixels.place();
    let (inside, most) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
    let held = pixels.enter();
    let others: Vec<_> = (0..4)
        .map(|_| {
            let (pixels, inside, most) = (pixels.clone(), inside.clone(), most.clone());
            thread::spawn(move || {
                for _ in 0..200 {
                    let _held = pixels.enter();
                    most.fetch_max(inside.fetch_add(1, Ordering::AcqRel) + 1, Ordering::AcqRel);
                    thread::yield_now();
                    inside.fetch_sub(1, Ordering::AcqRel);
                }
            })
        })
        .collect();
    until_somebody_waits(place);
    thread::sleep(Duration::from_millis(5));
    assert_eq!(most.load(Ordering::Acquire), 0, "nobody has them while this thread does");
    drop(held);
    others.into_iter().for_each(|other| other.join().expect("another thread"));
    assert_eq!((most.load(Ordering::Acquire), holder(place)), (1, 0));
}

#[test]
fn a_bitmap_that_is_released_while_its_pixels_are_held_goes_when_they_are_given_back() {
    let pixels = HeldPixels::default();
    let place = pixels.place();
    let has_gone = Arc::new(AtomicBool::new(false));
    let keep = || -> Box<dyn Any + Send> { Box::new(Kept(has_gone.clone())) };
    // Nobody has them: nothing is kept.
    place.release(|| unreachable!("nobody has the pixels"));

    let (first, second) = (pixels.enter(), pixels.enter());
    place.release(keep);
    drop(first);
    assert!(!has_gone.load(Ordering::Acquire), "this thread has the pixels once more");
    drop(second);
    assert!(has_gone.load(Ordering::Acquire));
    assert_eq!(holder(place), 0);
}

#[test]
fn a_place_has_the_next_bitmap_when_its_own_has_gone() {
    let pixels = HeldPixels::default();
    let place = pixels.place();
    place.bitmap.store(7, Ordering::Release);
    assert!(!pixels.were_written());
    place.version.fetch_add(1, Ordering::Relaxed);
    assert!(pixels.were_written() && !pixels.were_written(), "it says it once");
    drop(pixels);
    assert_eq!(place.bitmap.load(Ordering::Acquire), u64::MAX, "who has the place yet finds no bitmap there");

    // Another one has a place that belongs to nobody, and what was written of the last bitmap is not its own.
    let next = HeldPixels::default();
    next.place();
    assert!(!next.were_written());
}

#[test]
fn a_place_is_not_given_to_another_bitmap_while_its_pixels_are_held() {
    let pixels = HeldPixels::default();
    let place = pixels.place();
    let held = pixels.enter();
    drop(pixels);
    let others: Vec<_> = (0..64).map(|_| HeldPixels::default()).collect();
    assert!(others.iter().all(|other| !std::ptr::eq(other.place(), place)));
    assert_eq!(holder(place) & super::THREAD, thread_number());
    drop(held);
    assert_eq!(holder(place), 0);
}

#[test]
fn what_is_lent_for_one_lock_goes_on_any_thread() {
    let once = HeldPixels::default();
    let place = once.place();
    let has_gone = Arc::new(AtomicBool::new(false));
    place.lend_once(Box::new((Kept(has_gone.clone()), once)));
    thread::spawn(move || place.give_back()).join().expect("another thread");
    assert!(has_gone.load(Ordering::Acquire));
    assert_eq!((holder(place), place.bitmap.load(Ordering::Acquire)), (0, u64::MAX));
}
