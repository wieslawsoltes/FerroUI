//! The preset shapes and text warps by name.

use super::preset_names::{PRESET_SHAPES, TEXT_WARPS};
use super::GeometryDefinition;
use std::fmt;
use std::sync::OnceLock;

static SHAPE_DEFINITIONS: &[u8] = include_bytes!("preset_shapes.bin");
static WARP_DEFINITIONS: &[u8] = include_bytes!("text_warps.bin");

macro_rules! preset {
    ($(#[$doc:meta])* $type:ident, $names:ident, $data:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $type(u8);

        impl $type {
            /// The preset of a name of the schema.
            pub fn from_name(name: &str) -> Option<Self> {
                $names.binary_search_by(|(known, _)| (*known).cmp(name)).ok().map(|index| Self(index as u8))
            }

            /// The name in the schema.
            pub fn name(self) -> &'static str {
                $names[usize::from(self.0)].0
            }

            /// Every preset, by name.
            pub fn all() -> impl ExactSizeIterator<Item = Self> {
                (0..$names.len()).map(|index| Self(index as u8))
            }

            /// The definition, which is decoded when it is first used and kept.
            pub fn definition(self) -> &'static GeometryDefinition {
                static DECODED: [OnceLock<GeometryDefinition>; $names.len()] =
                    [const { OnceLock::new() }; $names.len()];
                let index = usize::from(self.0);
                DECODED[index].get_or_init(|| GeometryDefinition::decode(&$data[$names[index].1 as usize..]))
            }
        }

        impl fmt::Debug for $type {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!(stringify!($type), "({})"), self.name())
            }
        }
    };
}

preset! {
    /// A preset shape: a name of `ST_ShapeType` (ECMA-376 Part 1, 20.1.10.56).
    PresetShape, PRESET_SHAPES, SHAPE_DEFINITIONS
}

preset! {
    /// A preset text warp: a name of `ST_TextShapeType` (20.1.10.76) other than `textNoShape`,
    /// which is the absence of a warp.
    TextWarp, TEXT_WARPS, WARP_DEFINITIONS
}

impl PresetShape {
    /// Whether the preset is a line that connects shapes: it has no inside to fill.
    pub fn is_connector(self) -> bool {
        let name = self.name();
        name.ends_with("Connector1")
            || name.starts_with("bentConnector")
            || name.starts_with("curvedConnector")
            || matches!(name, "line" | "lineInv")
    }
}
