use super::CanvasComposite;

/// Whether an effect factory loaded its effect (WinUI
/// `Microsoft.UI.Composition.CompositionEffectFactoryLoadStatus`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum CompositionEffectFactoryLoadStatus {
    /// The effect was loaded; its brushes draw it.
    #[default]
    Success = 0,
    /// The graph has too many effects or is nested too deeply.
    EffectTooComplex = 1,
    /// The effect is still loading (never reported: loading is immediate).
    Pending = 2,
    /// The effect cannot be loaded: an unsupported effect type or composite
    /// mode, a missing source, an animatable property that does not exist.
    /// [`CompositionEffectFactory::extended_error`] says which.
    Other = -1,
}

/// Why an effect factory did not load its effect: the `ExtendedError` of
/// WinUI's factory, as a value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompositionEffectFactoryError {
    /// An effect of the graph is of a type the drawing contexts cannot
    /// draw (the name of its Win2D class).
    EffectTypeNotSupported(&'static str),
    /// A composite effect has a mode the drawing contexts do not have
    /// (`MaskInvert`).
    CompositeModeNotSupported(CanvasComposite),
    /// An effect of the graph has an input that is not set.
    MissingSource {
        /// The Win2D class of the effect.
        effect: &'static str,
        /// The name of the effect.
        name: String,
    },
    /// An animatable property name does not name an animatable property of
    /// a named effect of the graph (`EffectName.PropertyName`).
    InvalidAnimatableProperty(String),
    /// The graph has too many effects or is nested too deeply.
    EffectTooComplex,
}

impl std::fmt::Display for CompositionEffectFactoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CompositionEffectFactoryError::EffectTypeNotSupported(effect) => {
                write!(f, "the effect type {effect} is not supported")
            }
            CompositionEffectFactoryError::CompositeModeNotSupported(mode) => {
                write!(f, "the composite mode {mode:?} is not supported")
            }
            CompositionEffectFactoryError::MissingSource { effect, name } => {
                write!(f, "the {effect} '{name}' has an input that is not set")
            }
            CompositionEffectFactoryError::InvalidAnimatableProperty(key) => {
                write!(f, "'{key}' is not an animatable property of the effect")
            }
            CompositionEffectFactoryError::EffectTooComplex => f.write_str("the effect graph is too complex"),
        }
    }
}

impl std::error::Error for CompositionEffectFactoryError {}

