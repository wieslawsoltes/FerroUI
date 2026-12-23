use super::ResourceKey;
use crate::styling::ThemeVariant;
use crate::BoxedValue;

/// The value of a resource. `None` is a resource that is present with a null
/// value.
pub type ResourceValue = Option<BoxedValue>;

/// Represents a resource provider in a tree.
pub trait IResourceNode {
    /// Whether the resource node has resources.
    fn has_resources(&self) -> bool;

    /// Tries to find a resource within the node.
    ///
    /// Returns `Some` with the resource if it was found. See the theme
    /// dictionaries of a resource dictionary for how `theme` is used.
    fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue>;

    /// Returns `(contains_key, may_vary_by_theme)` for `key` without materializing deferred
    /// resources. Conservative default: `(true, true)`.
    #[doc(hidden)]
    fn resource_key_variance(&self, _key: (&ResourceKey,)) -> (bool, bool) {
        (true, true)
    }

    /// Like [`try_get_resource`](Self::try_get_resource), also returning whether the found entry
    /// is guaranteed theme-invariant (cannot change on a pure `ThemeVariant` switch without
    /// `ResourcesChanged`).
    #[doc(hidden)]
    fn try_get_resource_with_variance(
        &self,
        key: &ResourceKey,
        theme: Option<&ThemeVariant>,
    ) -> Option<(ResourceValue, bool)> {
        self.try_get_resource(key, theme).map(|value| (value, false))
    }

    /// Optional fast path for hosts (such as `ApplicationHost`) that cache pre-converted
    /// target-typed `BoxedValue`s per `(key, theme, target_type)`.
    /// Returns `Some((converted_value, theme_invariant))` when the host resolved and converted the
    /// key (or `None` to fall back to `try_get_resource_with_variance` + caller conversion).
    #[doc(hidden)]
    fn try_get_cached_resource_for_target(
        &self,
        _key: &ResourceKey,
        _theme: Option<&ThemeVariant>,
        _target_type: crate::data::core::ValueType,
        _convert_color_to_brush: fn(Option<BoxedValue>) -> Option<BoxedValue>,
    ) -> Option<(Option<BoxedValue>, bool)> {
        None
    }

    /// The identity of the node, used for reference equality: the address
    /// of the object the node is, whichever adapter it is seen through.
    #[doc(hidden)]
    fn reference_id(&self) -> *const () {
        self as *const Self as *const ()
    }
}

/// Handles compare by identity (reference equality): two handles are equal
/// when they refer to the same object, whichever adapter they were made
/// from.
impl PartialEq for dyn IResourceNode {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.reference_id() == other.reference_id()
    }
}
