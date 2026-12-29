//! Raw gamepad snapshots and motor levels shared by hosts and views.

bitflags::bitflags! {
    /// Standard gamepad buttons. Triggers are reported separately as axes.
    #[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
    pub struct GamepadButtons: u32 {
        const MENU = 0x0001;
        const VIEW = 0x0002;
        const A = 0x0004;
        const B = 0x0008;
        const X = 0x0010;
        const Y = 0x0020;
        const DPAD_UP = 0x0040;
        const DPAD_DOWN = 0x0080;
        const DPAD_LEFT = 0x0100;
        const DPAD_RIGHT = 0x0200;
        const LEFT_SHOULDER = 0x0400;
        const RIGHT_SHOULDER = 0x0800;
        const LEFT_STICK = 0x1000;
        const RIGHT_STICK = 0x2000;
    }
}

/// The input of one connected controller, before application dead zones.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadState {
    /// Index within the current controller list. Hotplug may reassign indices.
    pub index: usize,
    pub count: usize,
    /// Timestamp in the input source's clock.
    pub timestamp: u64,
    pub buttons: GamepadButtons,
    /// X rightwards, Y upwards, each from −1 to 1.
    pub left_stick: [f64; 2],
    pub right_stick: [f64; 2],
    /// Pressure from 0 to 1.
    pub left_trigger: f64,
    pub right_trigger: f64,
}

impl GamepadState {
    /// Compare input with a previous *published* reading so slow movement
    /// accumulates across polls. The hardware timestamp is metadata.
    pub fn changed_since(&self, previous: &Self, epsilon: f64) -> bool {
        self.index != previous.index
            || self.count != previous.count
            || self.buttons != previous.buttons
            || self
                .left_stick
                .iter()
                .chain(&self.right_stick)
                .chain([&self.left_trigger, &self.right_trigger])
                .zip(
                    previous
                        .left_stick
                        .iter()
                        .chain(&previous.right_stick)
                        .chain([&previous.left_trigger, &previous.right_trigger]),
                )
                .any(|(now, old)| (now - old).abs() > epsilon)
    }
}

impl GamepadState {
    /// Whether any button is down or any axis is beyond `epsilon` from rest.
    pub fn has_input(&self, epsilon: f64) -> bool {
        !self.buttons.is_empty()
            || self
                .left_stick
                .iter()
                .chain(&self.right_stick)
                .chain([&self.left_trigger, &self.right_trigger])
                .any(|value| value.abs() > epsilon)
    }
}

/// The controller an application that follows one pad should show: the one
/// whose input changed most recently.
///
/// `previous` is the snapshot before `readings`, and `followed` the result
/// for it. When several pads change in the same snapshot, the followed one
/// wins if it is among them, else the first. When none changed, the
/// followed pad stays. Until one is followed, and after the controller list
/// changes (indices may then name other pads), the first pad that has input
/// is chosen. `None` when no pad has had input yet.
pub fn follow_active_gamepad(
    followed: Option<usize>,
    previous: &[GamepadState],
    readings: &[GamepadState],
    epsilon: f64,
) -> Option<usize> {
    let same_list = previous.len() == readings.len()
        && previous
            .first()
            .zip(readings.first())
            .is_none_or(|(old, new)| old.count == new.count);
    if same_list {
        let mut changed = readings
            .iter()
            .zip(previous)
            .enumerate()
            .filter(|(_, (now, old))| now.changed_since(old, epsilon))
            .map(|(index, _)| index);
        let first = changed.next();
        if let Some(followed) =
            followed.filter(|&index| Some(index) == first || changed.any(|other| other == index))
        {
            return Some(followed);
        }
        if let Some(first) = first {
            return Some(first);
        }
        if let Some(followed) = followed.filter(|&index| index < readings.len()) {
            return Some(followed);
        }
    }
    readings
        .iter()
        .position(|reading| reading.has_input(epsilon))
}

/// Intensity from 0 to 1 for each motor. Zero on all motors stops vibration.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GamepadMotors {
    pub left_motor: f64,
    pub right_motor: f64,
    pub left_trigger: f64,
    pub right_trigger: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_input_and_topology_changes_but_ignores_noise_and_timestamp() {
        let published = GamepadState {
            count: 1,
            ..Default::default()
        };
        let mut reading = published;
        reading.timestamp += 1;
        reading.left_stick[0] = 0.004;
        assert!(!reading.changed_since(&published, 0.005));
        reading.left_stick[0] = 0.008;
        assert!(reading.changed_since(&published, 0.005));
        for changed in [
            GamepadState {
                right_stick: [0.0, -0.5],
                ..published
            },
            GamepadState {
                left_trigger: 0.5,
                ..published
            },
            GamepadState {
                right_trigger: 0.5,
                ..published
            },
            GamepadState {
                buttons: GamepadButtons::LEFT_SHOULDER,
                ..published
            },
            GamepadState {
                index: 1,
                ..published
            },
            GamepadState {
                count: 2,
                ..published
            },
        ] {
            assert!(changed.changed_since(&published, 0.005));
        }
    }

    fn pad(index: usize, count: usize) -> GamepadState {
        GamepadState {
            index,
            count,
            ..Default::default()
        }
    }

    #[test]
    fn follows_nothing_until_a_pad_has_input_then_the_first_with_input() {
        let rest = [pad(0, 3), pad(1, 3), pad(2, 3)];
        assert_eq!(None, follow_active_gamepad(None, &[], &rest, 0.005));
        let mut pressed = rest;
        pressed[1].buttons = GamepadButtons::A;
        pressed[2].left_trigger = 0.5;
        assert_eq!(Some(1), follow_active_gamepad(None, &[], &pressed, 0.005));
    }

    #[test]
    fn follows_the_pad_that_changed_and_keeps_it_while_others_rest() {
        let rest = [pad(0, 3), pad(1, 3), pad(2, 3)];
        let mut moved = rest;
        moved[2].right_stick = [0.0, 0.5];
        assert_eq!(
            Some(2),
            follow_active_gamepad(Some(0), &rest, &moved, 0.005)
        );
        // Pad 0 rests with drift: no change, so pad 2 stays followed.
        let mut drift = moved;
        drift[0].left_stick = [0.2, 0.0];
        assert_eq!(
            Some(2),
            follow_active_gamepad(Some(2), &drift, &drift, 0.005)
        );
        // Noise below epsilon is not a change.
        let mut noise = drift;
        noise[0].left_stick = [0.203, 0.0];
        assert_eq!(
            Some(2),
            follow_active_gamepad(Some(2), &drift, &noise, 0.005)
        );
        // Back to pad 0 once it really moves.
        let mut pressed = drift;
        pressed[0].buttons = GamepadButtons::B;
        assert_eq!(
            Some(0),
            follow_active_gamepad(Some(2), &drift, &pressed, 0.005)
        );
    }

    #[test]
    fn prefers_the_followed_pad_when_several_change_together() {
        let rest = [pad(0, 3), pad(1, 3), pad(2, 3)];
        let mut both = rest;
        both[0].buttons = GamepadButtons::A;
        both[2].buttons = GamepadButtons::A;
        assert_eq!(Some(2), follow_active_gamepad(Some(2), &rest, &both, 0.005));
        assert_eq!(Some(0), follow_active_gamepad(Some(1), &rest, &both, 0.005));
    }

    #[test]
    fn starts_over_when_the_controller_list_changes() {
        let before = [pad(0, 3), pad(1, 3), pad(2, 3)];
        let after = [pad(0, 2), pad(1, 2)];
        assert_eq!(None, follow_active_gamepad(Some(2), &before, &after, 0.005));
        let mut pressed = after;
        pressed[1].right_trigger = 1.0;
        assert_eq!(
            Some(1),
            follow_active_gamepad(Some(0), &before, &pressed, 0.005)
        );
        assert_eq!(None, follow_active_gamepad(Some(0), &before, &[], 0.005));
    }
}
