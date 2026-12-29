pub use ferroui_rendering_contracts::media::{ITextOptionsHost, TextOptions};

use crate::{ObjectType, Ref, Upcast, Visual};

impl ITextOptionsHost for Visual {
    #[inline]
    fn text_options(&self) -> TextOptions {
        Visual::text_options(self)
    }

    #[inline]
    fn set_text_options(&self, value: TextOptions) {
        Visual::set_text_options(self, value)
    }
}

impl<T: ObjectType + Upcast<Visual>> ITextOptionsHost for Ref<T> {
    #[inline]
    fn text_options(&self) -> TextOptions {
        Upcast::<Visual>::upcast(&**self).text_options()
    }

    #[inline]
    fn set_text_options(&self, value: TextOptions) {
        Upcast::<Visual>::upcast(&**self).set_text_options(value)
    }
}
