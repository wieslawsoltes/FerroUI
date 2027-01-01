pub use ferroui_rendering_contracts::media::effects::{IBlurEffect, ImmutableBlurEffect};

use crate::media::effects::BlurEffect;
use crate::media::ref_adapter::RefAdapter;

impl IBlurEffect for RefAdapter<BlurEffect> {
    #[inline]
    fn radius(&self) -> f64 {
        self.0.radius()
    }
}
