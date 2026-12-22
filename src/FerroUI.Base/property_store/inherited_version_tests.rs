//! What a language binding compares before it uses an inherited value again: a number ([`inherited_version`]) and the nearest holder.

use super::inherited_version;
use super::value_store::INHERITED_CHANGES;
use crate::media::FlowDirection;
use crate::{FerroObject, Ref, Upcast, Visual};
use std::sync::atomic::Ordering;

fn version() -> u64 {
    inherited_version().load(Ordering::Relaxed)
}

/// What a binding compares of an object: which holder is the nearest.
fn holder(object: &FerroObject) -> u64 {
    let at = std::ptr::from_ref(object).cast::<u8>().wrapping_add(FerroObject::store_layout().holder as usize);
    // SAFETY: the layout says where the eight bytes are.
    unsafe { at.cast::<u64>().read_unaligned() }
}

/// Values set, cleared and moved with their parents at random: an object with the holder and the version of the last look, and no value of its
/// own, inherits what that look found.
#[test]
fn an_inherited_value_is_the_one_seen_while_holder_and_version_stay() {
    let property = Visual::flow_direction_property().as_property();
    let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
    let mut next = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let visuals: Vec<Ref<Visual>> = (0..24).map(|_| Visual::new()).collect();
    let mut parents: Vec<Option<usize>> = vec![None; visuals.len()];
    let (mut seen, mut again) = (None::<(u64, u64, FlowDirection)>, 0);
    for _ in 0..6000 {
        let at = next(visuals.len());
        match next(5) {
            0 => visuals[at].set_flow_direction(FlowDirection::RightToLeft),
            1 => visuals[at].set_flow_direction(FlowDirection::LeftToRight),
            2 => visuals[at].clear_value_untyped(property),
            _ => {
                if let Some(parent) = parents[at].take() {
                    visuals[parent].visual_children().remove(&visuals[at]);
                }
                // Parents have lower numbers, so that no visual is its own ancestor.
                if at > 0 {
                    let parent = next(at);
                    visuals[parent].visual_children().add(visuals[at].clone());
                    parents[at] = Some(parent);
                }
            }
        }
        for visual in &visuals {
            let object: &FerroObject = (**visual).upcast();
            if object.is_set(property) {
                continue;
            }
            let now = (holder(object), version());
            let value = visual.flow_direction();
            match seen {
                Some((holder, version, seen)) if (holder, version) == now => {
                    assert_eq!(seen, value);
                    again += 1;
                }
                _ => seen = Some((now.0, now.1, value)),
            }
        }
    }
    assert!(again > 1000, "looks were answered by the one before: {again}");
}

/// An element that comes below a holder, or below another one, is no other version: its holder says it. A holder that moves with what is below it
/// is one, and so is a holder that goes.
#[test]
fn only_a_holder_that_moves_is_another_version() {
    let changes = || INHERITED_CHANGES.with(std::cell::Cell::get);
    let (first, second) = (Visual::new(), Visual::new());
    first.set_flow_direction(FlowDirection::RightToLeft);
    second.set_flow_direction(FlowDirection::RightToLeft);
    let child = Visual::new();
    let object: &FerroObject = (*child).upcast();
    assert_eq!(holder(object), 0);
    let before = changes();
    let below = [&first, &second].map(|parent| {
        parent.visual_children().add(child.clone());
        let holder = holder(object);
        parent.visual_children().remove(&child);
        holder
    });
    assert!(below[0] != 0 && below[1] != 0 && below[0] != below[1]);
    assert_eq!((holder(object), changes()), (0, before));
    first.visual_children().add(second.clone());
    let moved = changes();
    assert_ne!(moved, before);
    drop(first);
    assert_ne!(changes(), moved);
}
