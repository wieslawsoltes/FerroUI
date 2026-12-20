//! A value that is an object of .NET: its place there.
//!
//! The object stays in .NET, in the list of the one that gave it (`FerroHeld.cs`), where the collector sees it:
//! a handle of it in FerroUI would keep objects that know each other for ever. FerroUI has the number of the
//! place, which it compares and copies like any other number.

/// The place of an object of .NET: the weak GC handle of its holder, shifted by [`PLACE_BITS`], and the place in
/// the list of the holder. Without a handle the holder is the object whose value it is. 0 is no object.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ManagedObject(pub u64);

/// The bits of the place. An address of a program has no more than 48.
pub const PLACE_BITS: u32 = 16;

ferroui_base::styled_value!(ManagedObject);

impl ManagedObject {
    /// The object at `place` of the holder with the weak handle `holder`.
    pub fn new(holder: usize, place: u16) -> Self {
        Self((holder as u64) << PLACE_BITS | u64::from(place))
    }

    /// The weak handle of the holder, 0 for the object whose value it is.
    pub fn holder(self) -> usize {
        (self.0 >> PLACE_BITS) as usize
    }

    /// The place in the list of the holder, 0 for no object.
    pub fn place(self) -> u16 {
        self.0 as u16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_number_has_the_handle_and_the_place() {
        let object = ManagedObject::new(0x7fff_ffff_fff8, 513);
        assert_eq!((object.holder(), object.place()), (0x7fff_ffff_fff8, 513));
        assert_eq!(ManagedObject::default().place(), 0);
    }
}
