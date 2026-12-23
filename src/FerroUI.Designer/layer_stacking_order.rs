//! Assign exact native paint levels, keeping source order and protected values fixed.
use super::LayerStackDirection;
use std::collections::BTreeMap;

#[derive(Clone, Copy)]
pub(super) struct Level {
    pub(super) z: i32,
    pub(super) selected: bool,
    pub(super) writable: bool,
}

pub(super) fn plan(
    levels: &[Level],
    direction: LayerStackDirection,
) -> Result<Vec<(usize, i32)>, String> {
    let mut order = (0..levels.len()).collect::<Vec<_>>();
    order.sort_by_key(|&index| (levels[index].z, index));
    let desired = move_selection(&order, levels, direction);
    if desired == order {
        return Ok(Vec::new());
    }

    // At a descent in source order there must be a strict z step, otherwise
    // the native equal-value tie would reverse the two siblings. Subtract the
    // number of preceding strict steps to get a nondecreasing sequence.
    let mut offsets = vec![0_i64];
    for pair in desired.windows(2) {
        let step = if pair[0] > pair[1] { 1 } else { 0 };
        offsets.push(offsets.last().unwrap() + step);
    }
    let minimum = i64::from(i32::MIN);
    let maximum = i64::from(i32::MAX) - offsets.last().unwrap();
    let previous = |rank: usize| i64::from(levels[desired[rank]].z) - offsets[rank];
    let mut pins = BTreeMap::new();
    for (rank, &index) in desired.iter().enumerate() {
        if !levels[index].writable && !pin(&mut pins, rank, previous(rank), minimum, maximum) {
            return Err(
                "The exact order would change a locked layer or a protected ZIndex value".into(),
            );
        }
    }

    // Keep unselected values when possible. At ties, prefer retaining the
    // unaffected layers on the destination side of the move.
    let mut ranks = (0..desired.len()).collect::<Vec<_>>();
    if matches!(
        direction,
        LayerStackDirection::Forward | LayerStackDirection::Front
    ) {
        ranks.reverse();
    }
    for rank in ranks {
        let level = levels[desired[rank]];
        if !level.selected && level.writable {
            pin(&mut pins, rank, previous(rank), minimum, maximum);
        }
    }

    let mut changes = Vec::new();
    let mut lower = minimum;
    for (rank, &index) in desired.iter().enumerate() {
        let upper = pins
            .range(rank..)
            .next()
            .map_or(maximum, |(_, &value)| value);
        lower = pins
            .get(&rank)
            .copied()
            .unwrap_or_else(|| previous(rank).clamp(lower, upper));
        let next = i32::try_from(lower + offsets[rank])
            .map_err(|_| "The exact stacking order does not fit native ZIndex")?;
        if next != levels[index].z {
            changes.push((index, next));
        }
    }
    Ok(changes)
}

fn pin(
    pins: &mut BTreeMap<usize, i64>,
    rank: usize,
    value: i64,
    minimum: i64,
    maximum: i64,
) -> bool {
    let lower = pins
        .range(..rank)
        .next_back()
        .map_or(minimum, |(_, &value)| value);
    let upper = pins
        .range(rank..)
        .next()
        .map_or(maximum, |(_, &value)| value);
    if (lower..=upper).contains(&value) {
        pins.insert(rank, value);
        true
    } else {
        false
    }
}

fn move_selection(order: &[usize], levels: &[Level], direction: LayerStackDirection) -> Vec<usize> {
    let mut desired = order.to_vec();
    let selected = |index: usize| levels[index].selected;
    match direction {
        LayerStackDirection::Forward => {
            for index in (1..desired.len()).rev() {
                if selected(desired[index - 1]) && !selected(desired[index]) {
                    desired.swap(index - 1, index);
                }
            }
        }
        LayerStackDirection::Backward => {
            for index in 1..desired.len() {
                if !selected(desired[index - 1]) && selected(desired[index]) {
                    desired.swap(index - 1, index);
                }
            }
        }
        LayerStackDirection::Front => desired.sort_by_key(|&index| selected(index)),
        LayerStackDirection::Back => desired.sort_by_key(|&index| !selected(index)),
    }
    desired
}
