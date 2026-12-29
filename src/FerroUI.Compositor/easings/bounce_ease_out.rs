use crate::easings::IEasing;
use ferroui_platform_core::animation::BounceEaseUtils;

/// Eases out a value using a simulated bounce function.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BounceEaseOut;

impl BounceEaseOut {
    pub fn new() -> Self {
        Self
    }
}

impl IEasing for BounceEaseOut {
    fn to_shared(&self) -> std::sync::Arc<crate::easings::SharedEasing> {
        std::sync::Arc::new(*self)
    }

    fn ease(&self, progress: f64) -> f64 {
        BounceEaseUtils::bounce(progress)
    }
}
