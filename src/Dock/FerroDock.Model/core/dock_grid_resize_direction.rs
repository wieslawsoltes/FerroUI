// Copyright (c) Wiesław Šoltés. All rights reserved.
// Licensed under the MIT license. See LICENSE.TXT in the workspace root.

/// Specifies the direction in which a grid can be resized.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum DockGridResizeDirection {
    /// Resize grid columns.
    #[default]
    Columns = 0,
    /// Resize grid rows.
    Rows = 1,
}

impl TryFrom<i32> for DockGridResizeDirection {
    type Error = i32;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Columns),
            1 => Ok(Self::Rows),
            other => Err(other),
        }
    }
}

impl DockGridResizeDirection {
    /// Original declaration for UI metadata generation without a Domain UI dependency.
    #[doc(hidden)]
    pub const DECLARATION_SOURCE: &'static str = include_str!("dock_grid_resize_direction.rs");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numeric_values_preserve_the_contract() {
        assert_eq!(DockGridResizeDirection::Columns as i32, 0);
        assert_eq!(
            DockGridResizeDirection::try_from(0),
            Ok(DockGridResizeDirection::Columns)
        );
        assert_eq!(DockGridResizeDirection::Rows as i32, 1);
        assert_eq!(
            DockGridResizeDirection::try_from(1),
            Ok(DockGridResizeDirection::Rows)
        );
        assert_eq!(DockGridResizeDirection::default() as i32, 0);
        assert_eq!(DockGridResizeDirection::try_from(999), Err(999));
    }
}
