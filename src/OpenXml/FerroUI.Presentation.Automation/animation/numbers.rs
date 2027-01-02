//! The numbers that macros have for effects and their variants.

use ferroui_presentation::reveal::{Axis, Side};
use ferroui_presentation::timing::{Effect, EffectClass, EffectOption, MediaCommand, Preset};

/// The effects that bring a shape in or take it out, as numbers of `MsoAnimEffect` and of the file.
const ENTRANCES: [(i32, i32); 53] = [
    (1, 1),
    (2, 2),
    (3, 3),
    (4, 4),
    (5, 5),
    (6, 6),
    (7, 7),
    (8, 8),
    (9, 9),
    (10, 10),
    (11, 11),
    (12, 12),
    (13, 13),
    (14, 14),
    (15, 15),
    (16, 16),
    (17, 17),
    (18, 18),
    (19, 19),
    (20, 20),
    (21, 21),
    (22, 22),
    (23, 23),
    (24, 24),
    (25, 25),
    (26, 26),
    (27, 27),
    (28, 28),
    (29, 29),
    (30, 30),
    (31, 31),
    (32, 34),
    (33, 35),
    (34, 37),
    (35, 38),
    (36, 39),
    (37, 40),
    (38, 41),
    (39, 42),
    (40, 43),
    (41, 45),
    (42, 47),
    (43, 48),
    (44, 49),
    (45, 50),
    (46, 51),
    (47, 52),
    (48, 53),
    (49, 54),
    (50, 55),
    (51, 56),
    (52, 57),
    (53, 58),
];

/// The effects that change a shape that is there.
const EMPHASES: [(i32, i32); 29] = [
    (54, 1),
    (55, 2),
    (56, 3),
    (57, 4),
    (58, 5),
    (59, 6),
    (60, 7),
    (61, 8),
    (62, 9),
    (63, 10),
    (64, 14),
    (65, 15),
    (66, 16),
    (67, 18),
    (68, 19),
    (69, 20),
    (70, 21),
    (71, 22),
    (72, 23),
    (73, 24),
    (74, 25),
    (75, 26),
    (76, 27),
    (77, 28),
    (78, 30),
    (79, 31),
    (80, 32),
    (81, 33),
    (82, 34),
];

/// The first path; the others follow in the same order as in a file, from 1 on.
const FIRST_PATH: i32 = 86;
const LAST_PATH: i32 = 149;

/// The class and the number in a file for a number of `MsoAnimEffect`.
pub(super) fn preset_of(number: i32) -> Option<(EffectClass, i32)> {
    let find = |list: &[(i32, i32)]| list.iter().find(|known| known.0 == number).map(|known| known.1);
    match number {
        1..=53 => Some((EffectClass::Entrance, find(&ENTRANCES)?)),
        54..=82 => Some((EffectClass::Emphasis, find(&EMPHASES)?)),
        FIRST_PATH..=LAST_PATH => Some((EffectClass::Path, number - FIRST_PATH + 1)),
        _ => None,
    }
}

/// What the numbers from 83 on do with a sound or a video.
pub(super) fn command_of(number: i32) -> Option<MediaCommand> {
    usize::try_from(number - 83).ok().and_then(|at| MediaCommand::ALL.get(at)).copied()
}

/// The number of `MsoAnimEffect` of an effect; 0 for one of its own.
pub(super) fn number_of(effect: &Effect) -> i32 {
    let find = |list: &[(i32, i32)]| list.iter().find(|known| known.1 == effect.preset).map_or(0, |known| known.0);
    match effect.class {
        EffectClass::Entrance | EffectClass::Exit => find(&ENTRANCES),
        EffectClass::Emphasis => find(&EMPHASES),
        EffectClass::Path if (1..=LAST_PATH - FIRST_PATH + 1).contains(&effect.preset) => {
            effect.preset + FIRST_PATH - 1
        }
        EffectClass::Media => {
            let command = effect.media_command();
            let at = command.and_then(|command| MediaCommand::ALL.iter().position(|known| *known == command));
            at.map_or(0, |at| at as i32 + 83)
        }
        _ => 0,
    }
}

/// The variants with their numbers of `MsoAnimDirection`. Where a variant has several numbers, the one
/// that it is read as comes first.
const DIRECTIONS: [(i32, EffectOption); 31] = {
    const fn corner(from_left: bool, from_top: bool) -> EffectOption {
        EffectOption::FromCorner { from_left, from_top }
    }
    const fn split(line: Axis, is_out: bool) -> EffectOption {
        EffectOption::Split { line, is_out }
    }
    [
        (0, EffectOption::None),
        (1, EffectOption::From(Side::Top)),
        (10, EffectOption::From(Side::Top)),
        (2, EffectOption::From(Side::Right)),
        (3, EffectOption::From(Side::Bottom)),
        (11, EffectOption::From(Side::Bottom)),
        (4, EffectOption::From(Side::Left)),
        (6, corner(true, true)),
        (12, corner(true, true)),
        (7, corner(false, true)),
        (13, corner(false, true)),
        (8, corner(false, false)),
        (14, corner(false, false)),
        (9, corner(true, false)),
        (15, corner(true, false)),
        (16, EffectOption::Axis(Axis::Horizontal)),
        (18, EffectOption::Axis(Axis::Horizontal)),
        (17, EffectOption::Axis(Axis::Vertical)),
        (19, EffectOption::In),
        (20, EffectOption::Out),
        (23, split(Axis::Horizontal, false)),
        (24, split(Axis::Horizontal, true)),
        (25, split(Axis::Vertical, false)),
        (26, split(Axis::Vertical, true)),
        (28, EffectOption::InFromCenter),
        (30, EffectOption::InFromCenter),
        (29, EffectOption::InSlightly),
        (27, EffectOption::InSlightly),
        (32, EffectOption::OutSlightly),
        (34, EffectOption::OutFromBottom),
        (33, EffectOption::Out),
    ]
};

/// The variant of an effect, as far as it is known.
pub(super) fn option_of(effect: &Effect) -> Option<EffectOption> {
    Preset::of(effect)?.options.iter().copied().find(|option| option.subtype() == effect.subtype)
}

/// The number of `MsoAnimDirection` of a variant.
pub(super) fn direction_of(option: Option<EffectOption>) -> i32 {
    let option = option.unwrap_or(EffectOption::None);
    DIRECTIONS.iter().find(|known| known.1 == option).map_or(0, |known| known.0)
}

/// The variant of an effect for a number of `MsoAnimDirection`.
pub(super) fn option_for(preset: &Preset, number: i32) -> Option<EffectOption> {
    let option = DIRECTIONS.iter().find(|known| known.0 == number)?.1;
    preset.options.contains(&option).then_some(option)
}

/// The effects of `PpEntryEffect`, the numbers from before there was a time line: each with the number
/// of the effect in a file and its variant.
pub(super) const OLD: [(i32, i32, EffectOption); 53] = {
    const fn corner(from_left: bool, from_top: bool) -> EffectOption {
        EffectOption::FromCorner { from_left, from_top }
    }
    const fn from(side: Side) -> EffectOption {
        EffectOption::From(side)
    }
    const fn split(line: Axis, is_out: bool) -> EffectOption {
        EffectOption::Split { line, is_out }
    }
    const HORIZONTAL: EffectOption = EffectOption::Axis(Axis::Horizontal);
    const VERTICAL: EffectOption = EffectOption::Axis(Axis::Vertical);
    [
        (3844, 1, EffectOption::None),
        (257, 1, EffectOption::None),
        (3329, 2, from(Side::Left)),
        (3330, 2, from(Side::Top)),
        (3331, 2, from(Side::Right)),
        (3332, 2, from(Side::Bottom)),
        (3333, 2, corner(true, true)),
        (3334, 2, corner(false, true)),
        (3335, 2, corner(true, false)),
        (3336, 2, corner(false, false)),
        (769, 3, HORIZONTAL),
        (770, 3, VERTICAL),
        (3073, 4, EffectOption::Out),
        (3074, 4, EffectOption::In),
        (1025, 5, HORIZONTAL),
        (1026, 5, VERTICAL),
        (3845, 6, EffectOption::Out),
        (3341, 7, from(Side::Left)),
        (3342, 7, from(Side::Top)),
        (3343, 7, from(Side::Right)),
        (3344, 7, from(Side::Bottom)),
        (3846, 8, EffectOption::Out),
        (1537, 9, EffectOption::None),
        (1793, 10, EffectOption::None),
        (3849, 10, EffectOption::None),
        (3842, 11, EffectOption::None),
        (3337, 12, from(Side::Left)),
        (3338, 12, from(Side::Bottom)),
        (3339, 12, from(Side::Right)),
        (3340, 12, from(Side::Top)),
        (3851, 13, EffectOption::Out),
        (2305, 14, HORIZONTAL),
        (2306, 14, VERTICAL),
        (3357, 15, EffectOption::None),
        (3585, 16, split(Axis::Horizontal, true)),
        (3586, 16, split(Axis::Horizontal, false)),
        (3587, 16, split(Axis::Vertical, true)),
        (3588, 16, split(Axis::Vertical, false)),
        (3351, 17, HORIZONTAL),
        (3352, 17, from(Side::Left)),
        (3353, 17, from(Side::Top)),
        (3354, 17, from(Side::Right)),
        (3355, 17, from(Side::Bottom)),
        (3356, 19, HORIZONTAL),
        (2817, 22, from(Side::Right)),
        (2818, 22, from(Side::Bottom)),
        (2819, 22, from(Side::Left)),
        (2820, 22, from(Side::Top)),
        (3345, 23, EffectOption::In),
        (3346, 23, EffectOption::InSlightly),
        (3347, 23, EffectOption::Out),
        (3348, 23, EffectOption::OutSlightly),
        (3350, 23, EffectOption::OutFromBottom),
    ]
};
