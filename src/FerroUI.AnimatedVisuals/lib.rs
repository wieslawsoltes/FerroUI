//! ferroui-animated-visuals
//!
//! Animated visuals for FerroUI (#557): a Lottie (Bodymovin JSON) runtime and the animated
//! visual API of WinUI on it: `IAnimatedVisualSource`, `IAnimatedVisualSource2` (markers),
//! `IDynamicAnimatedVisualSource`, `IAnimatedVisual`, `LottieVisualSource`, the
//! `AnimatedVisualPlayer` and `AnimatedIcon` controls, `AnimatedIconSource`, and the animated
//! visuals WinUI ships for its icons (`AnimatedBackVisualSource`, ...), ported as the
//! composition trees LottieGen generated for them (`visuals`).
//!
//! [`register_types`] also installs the host that shows WinUI's `ProgressRingIndeterminate` and
//! `ProgressRingDeterminate` in the `ProgressRing`s of the application, which otherwise draw an
//! arc.
//!
//! A Lottie document is parsed once into a model of its layers, shapes and keyframes, evaluated at
//! its frames into trees of groups (transform, opacity, mask and matte clips) and paint
//! operations, and compiled once into composition visuals whose transforms, opacities, colours
//! and stroke widths are key frame animations driven by the visual's `Progress` (`compile`). The
//! compositor plays them and draws on the GPU path of every backend (Skia and Vello); nothing is
//! evaluated or drawn per frame on the UI thread. An application that does not depend on the
//! crate links none of it.

// The markup of other crates names the types of this crate by the name of the crate.
extern crate self as ferroui_animated_visuals;

mod animated_icon;
mod animated_visual;
pub mod codegen;
mod compile;
mod evaluate;
mod markup;
mod model;
mod player;
mod progress_ring_host;
mod register_types;
#[cfg(test)]
mod render;
mod rust_paths;
mod source;
mod value;
mod visuals;

pub use animated_icon::{AnimatedIcon, AnimatedIconAnimationQueueBehavior, AnimatedIconSource};
pub use animated_visual::{AnimatedVisual, IAnimatedVisual, PROGRESS_PROPERTY};
pub use model::LottieMarker;
pub use visuals::{
    AnimatedAcceptVisualSource, AnimatedBackVisualSource, AnimatedChevronDownSmallVisualSource,
    AnimatedChevronRightDownSmallVisualSource, AnimatedChevronUpDownSmallVisualSource,
    AnimatedFindVisualSource, AnimatedGlobalNavigationButtonVisualSource,
    AnimatedSettingsVisualSource, ProgressRingDeterminate, ProgressRingIndeterminate,
};
pub use player::{AnimatedVisualPlayer, PlayFuture};
pub use register_types::{register_types, ASSEMBLY};
pub use source::{
    IAnimatedVisualSource, IAnimatedVisualSource2, IDynamicAnimatedVisualSource, LottieError,
    LottieVisualSource, MAX_LOTTIE_BYTES,
};

#[cfg(test)]
mod tests;
#[cfg(test)]
mod visual_tests;
