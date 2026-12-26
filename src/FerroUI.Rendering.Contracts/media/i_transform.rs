use crate::media::IMutableTransform;
use ferroui_geometry::Matrix;
use std::any::Any;

/// Represents a transform on a visual or brush.
///
/// Implemented by the immutable transform types and, in `ferroui-base`,
/// through an adapter by every class deriving from `Transform`.
pub trait ITransform: 'static {
    /// The transform's matrix.
    fn value(&self) -> Matrix;

    /// The implementing value, for downcasts to concrete transform types.
    fn as_any(&self) -> &dyn Any;

    /// The transform viewed as [`IMutableTransform`], when it is one.
    fn as_mutable_transform(&self) -> Option<&dyn IMutableTransform> {
        None
    }

    /// The identity of the transform, used for reference equality.
    #[doc(hidden)]
    fn reference_id(&self) -> *const () {
        self as *const Self as *const ()
    }
}

/// Transforms compare by reference.
impl PartialEq for dyn ITransform {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.reference_id() == other.reference_id()
    }
}

impl std::fmt::Debug for dyn ITransform {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.value())
    }
}
