//! Authored rooms for Flux Relay. Geometry is expressed in metres in an
//! eighteen-by-ten chamber; the UI chooses its own pixels-per-metre scale.

use ferroui_physics::prelude::Vec2;

pub const WORLD_WIDTH: f32 = 18.0;
pub const WORLD_HEIGHT: f32 = 10.0;
pub const LEVEL_COUNT: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gravity {
    Down,
    Left,
    Up,
    Right,
}

impl Gravity {
    pub const ALL: [Self; 4] = [Self::Down, Self::Left, Self::Up, Self::Right];

    pub const fn vector(self, strength: f32) -> Vec2 {
        match self {
            Self::Down => Vec2::new(0.0, strength),
            Self::Left => Vec2::new(-strength, 0.0),
            Self::Up => Vec2::new(0.0, -strength),
            Self::Right => Vec2::new(strength, 0.0),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Down => "Down",
            Self::Left => "Left",
            Self::Up => "Up",
            Self::Right => "Right",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Attract,
    Repel,
    Wind,
}

#[derive(Clone, Copy, Debug)]
pub struct FieldSpec {
    pub position: Vec2,
    pub radius: f32,
    pub strength: f32,
    pub kind: FieldKind,
    /// Used by wind fields; radial fields use `strength` instead.
    pub acceleration: Vec2,
    pub enabled: bool,
    pub label: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct PlatformSpec {
    pub position: Vec2,
    pub size: Vec2,
    pub angle: f32,
    pub label: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct BumperSpec {
    pub position: Vec2,
    pub radius: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct RotorSpec {
    pub pivot: Vec2,
    pub length: f32,
    pub angle: f32,
    pub motor_speed: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct LevelSpec {
    pub name: &'static str,
    pub subtitle: &'static str,
    pub hint: &'static str,
    pub launcher: Vec2,
    pub receiver: Vec2,
    pub receiver_size: Vec2,
    pub goal: u32,
    pub launch_limit: u32,
    pub pulse_limit: u32,
    pub gravity_strength: f32,
    pub default_aim: f32,
    pub default_power: f32,
    pub platforms: &'static [PlatformSpec],
    pub bumpers: &'static [BumperSpec],
    pub fields: &'static [FieldSpec],
    pub rotor: Option<RotorSpec>,
}

/// Reproducible solutions use the same public actions as a player. They are
/// starting configurations, not prerecorded positions or scoring shortcuts.
#[derive(Clone, Copy, Debug)]
pub struct ReferenceSolution {
    pub aim: f32,
    pub power: f32,
    pub gravity: Gravity,
    pub enabled_fields: &'static [usize],
}

pub static LEVELS: [LevelSpec; LEVEL_COUNT] = [
    LevelSpec {
        name: "First light",
        subtitle: "Learn the arc",
        hint: "Launch with the starting settings. Deliver two capsules; spare launches improve your medal.",
        launcher: Vec2::new(1.5, 4.6),
        receiver: Vec2::new(15.7, 6.8),
        receiver_size: Vec2::new(2.0, 2.2),
        goal: 2,
        launch_limit: 5,
        pulse_limit: 2,
        gravity_strength: 2.8,
        default_aim: -8.0,
        default_power: 8.0,
        platforms: &[],
        bumpers: &[],
        fields: &[FieldSpec {
            position: Vec2::new(9.1, 7.8),
            radius: 3.0,
            strength: 5.0,
            kind: FieldKind::Repel,
            acceleration: Vec2::ZERO,
            enabled: false,
            label: "LIFT",
        }],
        rotor: None,
    },
    LevelSpec {
        name: "Magnetic turn",
        subtitle: "Bend the route",
        hint: "The receiver is high. Aim upward, add power, and use the attractor to bend the flight.",
        launcher: Vec2::new(1.5, 5.4),
        receiver: Vec2::new(15.7, 3.2),
        receiver_size: Vec2::new(2.0, 2.2),
        goal: 2,
        launch_limit: 5,
        pulse_limit: 2,
        gravity_strength: 2.8,
        default_aim: -12.0,
        default_power: 8.5,
        platforms: &[PlatformSpec {
            position: Vec2::new(8.6, 7.7),
            size: Vec2::new(4.2, 0.38),
            angle: -0.1,
            label: "LOWER SHELF",
        }],
        bumpers: &[BumperSpec {
            position: Vec2::new(12.4, 7.8),
            radius: 0.65,
        }],
        fields: &[FieldSpec {
            position: Vec2::new(10.3, 2.6),
            radius: 4.0,
            strength: 3.0,
            kind: FieldKind::Attract,
            acceleration: Vec2::ZERO,
            enabled: false,
            label: "ATTRACT",
        }],
        rotor: None,
    },
    LevelSpec {
        name: "Crosswind",
        subtitle: "Ride the air stream",
        hint: "The air stream adds rightward thrust. Try a shallow downward shot and watch its speed change.",
        launcher: Vec2::new(1.5, 2.6),
        receiver: Vec2::new(15.7, 7.5),
        receiver_size: Vec2::new(2.0, 2.2),
        goal: 3,
        launch_limit: 6,
        pulse_limit: 2,
        gravity_strength: 2.8,
        default_aim: -16.0,
        default_power: 7.0,
        platforms: &[PlatformSpec {
            position: Vec2::new(6.1, 7.4),
            size: Vec2::new(3.6, 0.38),
            angle: 0.2,
            label: "DEFLECTOR",
        }],
        bumpers: &[BumperSpec {
            position: Vec2::new(10.4, 2.1),
            radius: 0.6,
        }],
        fields: &[FieldSpec {
            position: Vec2::new(9.4, 5.0),
            radius: 3.0,
            strength: 0.0,
            kind: FieldKind::Wind,
            acceleration: Vec2::new(2.4, 0.0),
            enabled: false,
            label: "THRUST",
        }],
        rotor: None,
    },
    LevelSpec {
        name: "Clockwork",
        subtitle: "Pass the moving gate",
        hint: "Time your shot past the moving gate. A low, fast shot passes beneath it; pulses rescue a stalled capsule.",
        launcher: Vec2::new(1.5, 7.3),
        receiver: Vec2::new(15.7, 7.6),
        receiver_size: Vec2::new(2.0, 2.2),
        goal: 3,
        launch_limit: 6,
        pulse_limit: 2,
        gravity_strength: 2.8,
        default_aim: -24.0,
        default_power: 9.0,
        platforms: &[PlatformSpec {
            position: Vec2::new(5.0, 3.5),
            size: Vec2::new(3.6, 0.4),
            angle: 0.0,
            label: "UPPER SHELF",
        }],
        bumpers: &[],
        fields: &[FieldSpec {
            position: Vec2::new(12.0, 3.3),
            radius: 3.5,
            strength: 4.0,
            kind: FieldKind::Repel,
            acceleration: Vec2::ZERO,
            enabled: false,
            label: "REPEL",
        }],
        rotor: Some(RotorSpec {
            pivot: Vec2::new(9.0, 4.5),
            length: 2.5,
            angle: -0.8,
            motor_speed: 0.55,
        }),
    },
    LevelSpec {
        name: "Upside down",
        subtitle: "Rewrite gravity",
        hint: "Gravity is a control, too. Switch it upward, then send a nearly level shot toward the high dock.",
        launcher: Vec2::new(1.5, 7.8),
        receiver: Vec2::new(15.7, 3.1),
        receiver_size: Vec2::new(2.0, 2.2),
        goal: 3,
        launch_limit: 6,
        pulse_limit: 2,
        gravity_strength: 2.8,
        default_aim: -8.0,
        default_power: 10.0,
        platforms: &[
            PlatformSpec {
                position: Vec2::new(8.1, 8.6),
                size: Vec2::new(3.4, 0.4),
                angle: -0.1,
                label: "LOWER SHELF",
            },
            PlatformSpec {
                position: Vec2::new(11.8, 1.2),
                size: Vec2::new(2.6, 0.4),
                angle: 0.0,
                label: "UPPER SHELF",
            },
        ],
        bumpers: &[],
        fields: &[FieldSpec {
            position: Vec2::new(8.3, 4.1),
            radius: 3.0,
            strength: 3.5,
            kind: FieldKind::Attract,
            acceleration: Vec2::ZERO,
            enabled: false,
            label: "ATTRACT",
        }],
        rotor: None,
    },
    LevelSpec {
        name: "Resonance",
        subtitle: "Bring the machine together",
        hint: "Balance the arc, air stream and gate. Three deliveries complete the relay; replay for a clean three-star run.",
        launcher: Vec2::new(1.5, 5.0),
        receiver: Vec2::new(15.7, 4.8),
        receiver_size: Vec2::new(2.0, 2.4),
        goal: 3,
        launch_limit: 6,
        pulse_limit: 2,
        gravity_strength: 2.8,
        default_aim: -26.0,
        default_power: 9.0,
        platforms: &[PlatformSpec {
            position: Vec2::new(6.0, 7.8),
            size: Vec2::new(4.0, 0.38),
            angle: -0.12,
            label: "RETURN RAMP",
        }],
        bumpers: &[BumperSpec {
            position: Vec2::new(12.5, 7.7),
            radius: 0.65,
        }],
        fields: &[
            FieldSpec {
                position: Vec2::new(6.5, 3.3),
                radius: 2.8,
                strength: 0.0,
                kind: FieldKind::Wind,
                acceleration: Vec2::new(1.6, 0.0),
                enabled: false,
                label: "THRUST",
            },
            FieldSpec {
                position: Vec2::new(12.0, 2.4),
                radius: 3.2,
                strength: 4.0,
                kind: FieldKind::Attract,
                acceleration: Vec2::ZERO,
                enabled: false,
                label: "ATTRACT",
            },
        ],
        rotor: Some(RotorSpec {
            pivot: Vec2::new(9.7, 1.5),
            length: 2.3,
            angle: -0.6,
            motor_speed: 0.45,
        }),
    },
];

pub static REFERENCE_SOLUTIONS: [ReferenceSolution; LEVEL_COUNT] = [
    ReferenceSolution {
        aim: -8.0,
        power: 8.0,
        gravity: Gravity::Down,
        enabled_fields: &[],
    },
    ReferenceSolution {
        aim: -25.0,
        power: 10.0,
        gravity: Gravity::Down,
        enabled_fields: &[0],
    },
    ReferenceSolution {
        aim: 8.0,
        power: 8.0,
        gravity: Gravity::Down,
        enabled_fields: &[0],
    },
    ReferenceSolution {
        aim: -8.0,
        power: 11.0,
        gravity: Gravity::Down,
        enabled_fields: &[],
    },
    ReferenceSolution {
        aim: -8.0,
        power: 10.0,
        gravity: Gravity::Up,
        enabled_fields: &[],
    },
    ReferenceSolution {
        aim: -10.0,
        power: 11.0,
        gravity: Gravity::Down,
        enabled_fields: &[0],
    },
];
