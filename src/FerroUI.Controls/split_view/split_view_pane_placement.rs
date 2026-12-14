/// Defines constants for where the pane of a split view should appear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum SplitViewPanePlacement {
    /// The pane is shown to the left of content.
    #[default]
    Left = 0,

    /// The pane is shown to the right of content.
    Right = 1,

    /// The pane is shown above the content.
    Top = 2,

    /// The pane is shown below the content.
    Bottom = 3,
}

/// The value of a number, as stored by a serialized layout (Dock's JSON layouts, for example).
impl TryFrom<i32> for SplitViewPanePlacement {
    type Error = i32;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Left),
            1 => Ok(Self::Right),
            2 => Ok(Self::Top),
            3 => Ok(Self::Bottom),
            other => Err(other),
        }
    }
}
