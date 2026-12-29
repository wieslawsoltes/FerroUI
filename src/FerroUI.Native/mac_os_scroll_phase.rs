//! The phases of the scroll gestures of a trackpad on macOS (#1842, docs/porting/
//! native-os-integration.md, section 5): `NSEvent.phase` and `momentumPhase` of the wheel events
//! the view sends (`IFrnTopLevelScrollPhaseEvents`), as the gesture of the wheel events
//! (`PointerWheelGesture`). The contact and the momentum the system scrolls on with after the
//! fingers lift are two gestures, each with its own identifier; the scroll viewer scrolls by the
//! deltas of their events, adds no inertia of its own and rubber-bands past its edges.

use ferroui_geometry::Vector;
use ferroui_windowing_contracts::input::{next_scroll_gesture_id, PointerWheelGesture, PointerWheelPhase};
use std::cell::Cell;

/// The bits of `NSEventPhase`.
pub(crate) mod ns_event_phase {
    pub(crate) const BEGAN: i32 = 1;
    pub(crate) const STATIONARY: i32 = 2;
    pub(crate) const CHANGED: i32 = 4;
    pub(crate) const ENDED: i32 = 8;
    pub(crate) const CANCELLED: i32 = 16;
    /// The fingers rest on the trackpad; nothing scrolls yet (no gesture).
    #[allow(dead_code)]
    pub(crate) const MAY_BEGIN: i32 = 32;
}

/// The time the first event of a gesture is measured over (a frame of 60 Hz), and the shortest
/// and longest time between two events the velocity is measured over, in milliseconds.
const FRAME_MS: u64 = 16;
const MIN_INTERVAL_MS: u64 = 1;
const MAX_INTERVAL_MS: u64 = 100;

/// The scroll gestures of the trackpad of one top level.
pub(crate) struct TrackpadScroll {
    /// The identifier of the contact, while the fingers scroll.
    contact: Cell<Option<i32>>,
    /// The identifier of the momentum, while the system scrolls on.
    momentum: Cell<Option<i32>>,
    /// The time stamp of the last event of the gesture, in milliseconds.
    last_time_stamp: Cell<Option<u64>>,
    /// Makes the identifiers of the gestures.
    next_id: fn() -> i32,
}

impl TrackpadScroll {
    /// The gestures of a top level, with the identifiers of the scroll gestures.
    pub(crate) fn new() -> Self {
        Self::with_ids(next_scroll_gesture_id)
    }

    fn with_ids(next_id: fn() -> i32) -> Self {
        Self { contact: Cell::new(None), momentum: Cell::new(None), last_time_stamp: Cell::new(None), next_id }
    }

    /// The identifier of the gesture `slot` holds, a new one when `begins` or when it holds none.
    fn begin_or_continue(&self, slot: &Cell<Option<i32>>, begins: bool) -> (i32, bool) {
        match slot.get() {
            Some(id) if !begins => (id, false),
            _ => {
                let id = (self.next_id)();
                slot.set(Some(id));
                self.last_time_stamp.set(None);
                (id, true)
            }
        }
    }

    /// The gesture of a wheel event with the phases `phase` and `momentum_phase` (bits of
    /// `NSEventPhase`) that scrolls by `delta` (the platform delta, in points) at `time_stamp`
    /// (milliseconds); `None` for the wheel of a mouse, which has neither, and for a phase that
    /// belongs to no gesture (an end without a beginning, fingers that rest without scrolling).
    pub(crate) fn on_wheel(
        &self,
        phase: i32,
        momentum_phase: i32,
        delta: Vector,
        time_stamp: u64,
    ) -> Option<PointerWheelGesture> {
        use ns_event_phase::*;
        const MOVES: i32 = BEGAN | CHANGED | STATIONARY;
        const ENDS: i32 = ENDED | CANCELLED;
        let (id, phase) = if phase != 0 {
            // A contact stops the momentum of the previous one.
            self.momentum.set(None);
            if phase & MOVES != 0 {
                let (id, began) = self.begin_or_continue(&self.contact, phase & BEGAN != 0);
                (id, if began { PointerWheelPhase::Began } else { PointerWheelPhase::Changed })
            } else if phase & ENDS != 0 {
                let id = self.contact.take()?;
                (id, if phase & ENDED != 0 { PointerWheelPhase::Ended } else { PointerWheelPhase::Cancelled })
            } else {
                // `MayBegin`: the fingers rest on the trackpad and nothing scrolls yet.
                return None;
            }
        } else if momentum_phase & MOVES != 0 {
            let (id, began) = self.begin_or_continue(&self.momentum, momentum_phase & BEGAN != 0);
            (id, if began { PointerWheelPhase::MomentumBegan } else { PointerWheelPhase::MomentumChanged })
        } else if momentum_phase & ENDS != 0 {
            (self.momentum.take()?, PointerWheelPhase::MomentumEnded)
        } else {
            // The wheel of a mouse.
            return None;
        };
        let interval = match self.last_time_stamp.replace(Some(time_stamp)) {
            Some(last) => time_stamp.saturating_sub(last),
            None => FRAME_MS,
        };
        if phase.is_end() {
            self.last_time_stamp.set(None);
        }
        let seconds = interval.clamp(MIN_INTERVAL_MS, MAX_INTERVAL_MS) as f64 / 1000.0;
        Some(PointerWheelGesture { id, phase, velocity: Vector::new(delta.x / seconds, delta.y / seconds) })
    }
}

#[cfg(test)]
mod tests {
    use super::ns_event_phase::*;
    use super::*;
    use std::sync::atomic::{AtomicI32, Ordering};

    fn ids() -> i32 {
        static NEXT: AtomicI32 = AtomicI32::new(1);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    fn phases(scroll: &TrackpadScroll, events: &[(i32, i32, f64, u64)]) -> Vec<Option<(i32, PointerWheelPhase, f64)>> {
        events
            .iter()
            .map(|&(phase, momentum, dy, time)| {
                scroll.on_wheel(phase, momentum, Vector::new(0.0, dy), time).map(|g| (g.id, g.phase, g.velocity.y))
            })
            .collect()
    }

    #[test]
    fn a_mouse_wheel_is_no_gesture() {
        let scroll = TrackpadScroll::with_ids(ids);
        assert_eq!(scroll.on_wheel(0, 0, Vector::new(0.0, 10.0), 5), None);
    }

    #[test]
    fn a_contact_and_its_momentum_are_two_gestures() {
        use PointerWheelPhase::*;
        let scroll = TrackpadScroll::with_ids(ids);
        let events = phases(
            &scroll,
            &[
                (BEGAN, 0, 2.0, 100),
                (CHANGED, 0, 8.0, 108),
                (ENDED, 0, 0.0, 116),
                (0, BEGAN, 16.0, 124),
                (0, CHANGED, 8.0, 140),
                (0, ENDED, 0.0, 156),
            ],
        );
        let contact = events[0].expect("began").0;
        let momentum = events[3].expect("momentum began").0;
        assert_ne!(contact, momentum);
        assert_eq!(
            events,
            [
                // The first event of a gesture is measured over a frame.
                Some((contact, Began, 2.0 / 0.016)),
                Some((contact, Changed, 8.0 / 0.008)),
                Some((contact, Ended, 0.0)),
                Some((momentum, MomentumBegan, 16.0 / 0.016)),
                Some((momentum, MomentumChanged, 8.0 / 0.016)),
                Some((momentum, MomentumEnded, 0.0)),
            ]
        );
    }

    #[test]
    fn a_cancelled_contact_and_phases_without_a_gesture() {
        use PointerWheelPhase::*;
        let scroll = TrackpadScroll::with_ids(ids);
        // The fingers rest and lift without scrolling: no gesture.
        assert_eq!(scroll.on_wheel(MAY_BEGIN, 0, Vector::default(), 1), Option::None);
        assert_eq!(scroll.on_wheel(CANCELLED, 0, Vector::default(), 2), Option::None);
        // A contact whose first event is a change begins there.
        let began = scroll.on_wheel(CHANGED, 0, Vector::new(0.0, 4.0), 3).expect("a contact");
        assert_eq!(began.phase, Began);
        let cancelled = scroll.on_wheel(CANCELLED, 0, Vector::default(), 4).expect("its end");
        assert_eq!((cancelled.id, cancelled.phase), (began.id, Cancelled));
        // Ends of gestures that are over.
        assert_eq!(scroll.on_wheel(ENDED, 0, Vector::default(), 5), Option::None);
        assert_eq!(scroll.on_wheel(0, ENDED, Vector::default(), 6), Option::None);
    }

    #[test]
    fn a_new_contact_stops_the_momentum() {
        use PointerWheelPhase::*;
        let scroll = TrackpadScroll::with_ids(ids);
        let momentum = scroll.on_wheel(0, BEGAN, Vector::new(0.0, 30.0), 10).expect("momentum");
        let contact = scroll.on_wheel(BEGAN, 0, Vector::new(0.0, 1.0), 20).expect("contact");
        assert_ne!(momentum.id, contact.id);
        assert_eq!(contact.phase, Began);
        // A late momentum change after the new contact begins a momentum of its own.
        let late = scroll.on_wheel(0, CHANGED, Vector::new(0.0, 1.0), 30).expect("a momentum");
        assert_eq!(late.phase, MomentumBegan);
        assert_ne!(late.id, momentum.id);
    }

    #[test]
    fn the_velocity_is_measured_over_a_bounded_interval() {
        let scroll = TrackpadScroll::with_ids(ids);
        scroll.on_wheel(BEGAN, 0, Vector::new(0.0, 1.0), 1_000);
        // Two events at the same time are a millisecond apart; a pause counts as 100 ms.
        let close = |a: Vector, b: Vector| (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6;
        let same = scroll.on_wheel(CHANGED, 0, Vector::new(3.0, 2.0), 1_000).expect("change");
        assert!(close(same.velocity, Vector::new(3000.0, 2000.0)), "{:?}", same.velocity);
        let paused = scroll.on_wheel(CHANGED, 0, Vector::new(0.0, 5.0), 2_000).expect("change");
        assert!(close(paused.velocity, Vector::new(0.0, 50.0)), "{:?}", paused.velocity);
    }
}
