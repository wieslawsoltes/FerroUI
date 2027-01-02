//! Hit testing of the composition visual tree.

mod composition_hit_test_aabb_tree;
mod geometry_composition_hit_tester;
mod gpu_spatial_hit_tester;
mod i_composition_hit_tester;
mod point_composition_hit_tester;

pub use composition_hit_test_aabb_tree::CompositionHitTestAabbTree;
pub(crate) use composition_hit_test_aabb_tree::ORDER_BUCKET_SIZE;
#[cfg(any(test, feature = "test-probes"))]
#[doc(hidden)]
pub use composition_hit_test_aabb_tree::HEARS_WRITTEN;
pub use geometry_composition_hit_tester::GeometryCompositionHitTester;
pub use gpu_spatial_hit_tester::GpuSpatialHitTester;
pub use i_composition_hit_tester::{is_hit, ICompositionHitTester};
pub use point_composition_hit_tester::PointCompositionHitTester;
