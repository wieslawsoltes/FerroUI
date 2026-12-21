//! The two numbers a language binding compares before it uses an inherited value again ([`inherited_versions`]).

use super::inherited_versions;
use crate::media::FlowDirection;
use crate::{FerroObject, Ref, Upcast, Visual};
use std::sync::atomic::Ordering;

fn version() -> u64 {
    inherited_versions().iter().map(|version| version.load(Ordering::Relaxed)).sum()
}

/// What a binding compares of an object: which holder is the nearest.
fn holder(object: &FerroObject) -> [u64; 2] {
    let at = std::ptr::from_ref(object).cast::<u8>().wrapping_add(FerroObject::store_layout().holder as usize);
    // SAFETY: the layout says where the sixteen bytes are.
    unsafe { at.cast::<[u64; 2]>().read_unaligned() }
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
    let (mut seen, mut again) = (None::<([u64; 2], u64, FlowDirection)>, 0);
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
