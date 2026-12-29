use crate::easings::IEasing;
use ferroui_platform_core::animation::BounceEaseUtils;

/// Eases in a value using a simulated bounce function.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BounceEaseIn;

impl BounceEaseIn {
    pub fn new() -> Self {
        Self
    }
}

impl IEasing for BounceEaseIn {
    fn to_shared(&self) -> std::sync::Arc<crate::easings::SharedEasing> {
        std::sync::Arc::new(*self)
    }

    fn ease(&self, progress: f64) -> f64 {
        1.0 - BounceEaseUtils::bounce(1.0 - progress)
    }
}
