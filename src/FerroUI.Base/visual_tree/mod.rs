//! Helpers for traversing and querying the visual tree.

mod i_hosted_visual_tree_root;
mod transformed_bounds;
mod visual_extensions;
mod visual_locator;

pub use i_hosted_visual_tree_root::IHostedVisualTreeRoot;
pub use transformed_bounds::TransformedBounds;
pub(crate) use visual_extensions::local_transform;
#[doc(hidden)]
pub use visual_extensions::TransformsTo;
pub use visual_extensions::{VisualAncestors, VisualDescendants};
pub use visual_locator::VisualLocator;
