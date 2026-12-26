use crate::HarfBuzzTextShaper;
use ferroui_rendering_contracts::platform::ITextShaperImpl;
use ferroui_rendering_contracts::FerroLocator;
use std::rc::Rc;

/// HarfBuzz text shaping subsystem initializer.
pub struct HarfBuzzPlatform;

impl HarfBuzzPlatform {
    /// Constructs a standalone [`HarfBuzzTextShaper`] without touching [`FerroLocator`].
    pub fn create_standalone() -> Rc<dyn ITextShaperImpl> {
        Rc::new(HarfBuzzTextShaper::new())
    }

    /// Registers the HarfBuzz text shaper in the service locator.
    pub fn initialize() {
        let text_shaper = Self::create_standalone();

        FerroLocator::current_mutable().bind::<dyn ITextShaperImpl>().to_constant(text_shaper);
    }
}
