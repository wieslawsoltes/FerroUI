//! How the transitions of an element begin and end in its store ([`TransitionFrame`]).

use super::*;
use crate::property_store::transition_frame::TransitionFrame;

impl ValueStore {
    /// A transition of the property of `entry` begins, and the entry has its first value: the animation of a property that begins last gives it its value. The
    /// store keeps the entry from the first time on. Each other value of the run is told as that of a binding is
    /// ([`on_binding_value_changed`](Self::on_binding_value_changed)).
    pub(crate) fn transition_begins(&self, owner: &FerroObject, entry: &Rc<dyn IValueEntry>) {
        debug_assert!(entry.has_value(), "a transition begins with its first value");
        let property = entry.property();
        match self.strongest_transition(entry) {
            Some(frame) => {
                with_transitions(&frame, |frame| frame.set_runs(property, true));
                self.note_frames();
            }
            None => {
                // Behind the animations that came since.
                self.take_transition(entry);
                let last = self.rare().frames.borrow().last().cloned();
                if last.is_some_and(|last| with_transitions(&last, |frame| frame.takes(entry) && frame.set_runs(property, true))) {
                    self.note_frames();
                } else {
                    let frame = TransitionFrame::new();
                    frame.takes(entry);
                    frame.set_runs(property, true);
                    self.insert_frame(owner, frame);
                }
            }
        }
        self.on_binding_value_changed(owner, entry, BindingPriority::Animation);
    }

    /// The transition is over, and its entry has no value any more: the property has its base value again. The entry stays.
    pub(crate) fn transition_ends(&self, owner: &FerroObject, entry: &Rc<dyn IValueEntry>) {
        debug_assert!(!entry.has_value(), "a transition that is over has no value");
        let Some(frame) = self.frame_of_transition(entry) else { return };
        if with_transitions(&frame, |frame| frame.set_runs(entry.property(), false)) {
            self.note_frames();
            self.transition_ended(owner, entry);
        }
    }

    /// The element has the transition no more: its entry goes, and the value of the property with it, where it runs.
    pub(crate) fn remove_transition(&self, owner: &FerroObject, entry: &Rc<dyn IValueEntry>) {
        if self.take_transition(entry) {
            self.transition_ended(owner, entry);
        }
    }

    fn transition_ended(&self, owner: &FerroObject, entry: &Rc<dyn IValueEntry>) {
        let property = entry.property();
        // Under another animation nobody hears of it.
        if let Some(existing) = self.get_rare_effective_value(property).filter(|existing| existing.is_given_by(entry)) {
            self.animation_ended(owner, property, existing, Some(entry));
        }
    }

    /// The frame with the entry, where no other animation of its property that runs comes after it.
    fn strongest_transition(&self, entry: &Rc<dyn IValueEntry>) -> Option<Rc<dyn ValueFrame>> {
        let frames = self.rare.get()?.frames.borrow();
        for frame in frames.iter().rev().take_while(|frame| frame.base().priority() <= BindingPriority::Animation) {
            if with_transitions(frame, |frame| frame.has(entry)) {
                return Some(frame.clone());
            }
            if frame.has_say_in(entry.property()) {
                return None;
            }
        }
        None
    }

    fn frame_of_transition(&self, entry: &Rc<dyn IValueEntry>) -> Option<Rc<dyn ValueFrame>> {
        let frames = self.rare.get()?.frames.borrow();
        frames.iter().rev().find(|frame| with_transitions(frame, |frame| frame.has(entry))).cloned()
    }

    /// Takes the entry out of the store, and tells nobody. Whether it was there.
    fn take_transition(&self, entry: &Rc<dyn IValueEntry>) -> bool {
        let Some(frame) = self.frame_of_transition(entry) else { return false };
        if with_transitions(&frame, |frame| frame.loses(entry.property())) {
            let mut frames = self.rare().frames.borrow_mut();
            if let Some(index) = frames.iter().position(|other| frame_ptr_eq(other, &frame)) {
                frames.remove(index);
            }
            drop(frames);
            self.frames_did_change();
        }
        self.note_frames();
        true
    }
}

/// What `of` says of a frame of transitions; `false` for another one.
fn with_transitions(frame: &Rc<dyn ValueFrame>, of: impl FnOnce(&TransitionFrame) -> bool) -> bool {
    frame.as_any().downcast_ref::<TransitionFrame>().is_some_and(of)
}

#[cfg(test)]
#[path = "transitions_tests.rs"]
mod tests;
