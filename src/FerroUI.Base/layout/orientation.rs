/// Defines vertical or horizontal orientation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum Orientation {
    /// Horizontal orientation.
    #[default]
    Horizontal = 0,
    /// Vertical orientation.
    Vertical = 1,
}

/// The value of a number, as stored by a serialized layout (Dock's JSON layouts, for example).
impl TryFrom<i32> for Orientation {
    type Error = i32;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Horizontal),
            1 => Ok(Self::Vertical),
            other => Err(other),
        }
    }
}
