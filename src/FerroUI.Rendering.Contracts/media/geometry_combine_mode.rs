/// Specifies the different methods by which two geometries can be combined.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum GeometryCombineMode {
    /// The two regions are combined by taking the union of both. The
    /// resulting geometry is geometry A + geometry B.
    #[default]
    Union = 0,

    /// The two regions are combined by taking the intersection of both. The
    /// new area consists of the overlapping region between the two
    /// geometries.
    Intersect = 1,

    /// The two regions are combined by taking the area that exists in the
    /// first region but not the second and the area that exists in the
    /// second region but not the first. The new region consists of
    /// (A-B) + (B-A), where A and B are geometries.
    Xor = 2,

    /// The second region is excluded from the first. Given two geometries, A
    /// and B, the area of geometry B is removed from the area of geometry A,
    /// producing a region that is A-B.
    Exclude = 3,
}
