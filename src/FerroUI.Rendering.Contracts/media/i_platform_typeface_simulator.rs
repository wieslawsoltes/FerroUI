use std::rc::Rc;
use std::sync::OnceLock;

use crate::media::{FontSimulations, FontStretch, FontStyle, FontWeight, IPlatformTypeface};

/// Implemented by an [`IPlatformTypeface`] that can make variants of itself with other
/// [`FontSimulations`], reached through [`typeface_simulator`].
///
/// A font collection that needs a synthetic bold or oblique face asks the platform typeface it
/// already holds for a simulated variant. The variant shares the font data of its source, so no
/// copy of the font file is made. When the variant is refused, the collection uses the source
/// face without the simulations. Only a platform typeface without a simulator makes the
/// collection create the synthetic face from the font stream of
/// [`IPlatformTypeface::try_get_stream`].
pub trait IPlatformTypefaceSimulator {
    /// The platform typeface of the same font face with `font_simulations`, reporting `style`,
    /// `weight` and `stretch`.
    ///
    /// `font_simulations` are all the simulations of the variant: a simulation this typeface
    /// carries is kept only when it is listed. The variant shares the font data of this
    /// typeface.
    ///
    /// `None` when the variant would leave out a simulation the platform applied inside this
    /// typeface, which cannot be removed.
    fn try_create_simulated_typeface(
        &self,
        font_simulations: FontSimulations,
        style: FontStyle,
        weight: FontWeight,
        stretch: FontStretch,
    ) -> Option<Rc<dyn IPlatformTypeface>>;
}

/// The simulator of a platform typeface of the active backend: the typeface as an
/// [`IPlatformTypefaceSimulator`], or `None` for one the backend did not make.
pub type TypefaceSimulatorOf = for<'a> fn(&'a dyn IPlatformTypeface) -> Option<&'a dyn IPlatformTypefaceSimulator>;

static SIMULATOR_OF: OnceLock<TypefaceSimulatorOf> = OnceLock::new();

/// Registers the simulator of the backend's typefaces. A feature that makes simulated faces
/// registers it (the desktop feature `simulated-typefaces`), not the backend: an application
/// without such a feature links no simulator. The first registration is kept.
pub fn register_typeface_simulator(simulator_of: TypefaceSimulatorOf) {
    let _ = SIMULATOR_OF.set(simulator_of);
}

/// The simulator of `typeface`, which makes variants of it with other simulations that share its
/// font data. `None` where none is registered or the backend has none for it: a font collection
/// then makes a simulated face from [`IPlatformTypeface::try_get_stream`].
pub fn typeface_simulator(typeface: &dyn IPlatformTypeface) -> Option<&dyn IPlatformTypefaceSimulator> {
    SIMULATOR_OF.get().and_then(|simulator_of| simulator_of(typeface))
}
