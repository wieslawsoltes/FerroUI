pub use ferroui_rendering_contracts::media::effects::{IBlurEffect, ImmutableBlurEffect};

use crate::media::effects::{BlurEffect, Effect};
use crate::media::ref_adapter::RefAdapter;
use crate::{ObjectType, Upcast};

impl<T: ObjectType + Upcast<Effect>> IBlurEffect for RefAdapter<T> {
    #[inline]
    fn radius(&self) -> f64 {
        self.class::<BlurEffect>().radius()
    }
}
