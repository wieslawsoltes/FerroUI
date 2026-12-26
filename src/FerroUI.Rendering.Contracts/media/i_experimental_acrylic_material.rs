use crate::media::{AcrylicBackgroundSource, Color, IMutableExperimentalAcrylicMaterial};
use std::any::Any;

/// Experimental interface for producing acrylic-like materials.
///
/// Implemented by [`ImmutableExperimentalAcrylicMaterial`](crate::media::ImmutableExperimentalAcrylicMaterial)
/// and, in `ferroui-base`, through an adapter by handles of `ExperimentalAcrylicMaterial`.
pub trait IExperimentalAcrylicMaterial: 'static {
    /// The background source mode.
    fn background_source(&self) -> AcrylicBackgroundSource;

    /// The tint color of the material.
    fn tint_color(&self) -> Color;

    /// The tint opacity of the material.
    fn tint_opacity(&self) -> f64;

    /// The effective material color.
    fn material_color(&self) -> Color;

    /// The fallback color if acrylic is unavailable.
    fn fallback_color(&self) -> Color;

    /// The implementing value, for downcasts to concrete material types.
    fn as_any(&self) -> &dyn Any;

    /// The material viewed as [`IMutableExperimentalAcrylicMaterial`], when
    /// it is one.
    fn as_mutable_material(&self) -> Option<&dyn IMutableExperimentalAcrylicMaterial> {
        None
    }

    /// The identity of the material, used for reference equality.
    #[doc(hidden)]
    fn reference_id(&self) -> *const () {
        self as *const Self as *const ()
    }
}

/// Materials compare by reference.
impl PartialEq for dyn IExperimentalAcrylicMaterial {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.reference_id() == other.reference_id()
    }
}

impl std::fmt::Debug for dyn IExperimentalAcrylicMaterial {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "IExperimentalAcrylicMaterial({})", self.tint_color())
    }
}
