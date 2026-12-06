//! The animated visuals WinUI ships (`Microsoft.UI.Xaml.Controls.AnimatedVisuals`): the icons an
//! `AnimatedIcon` plays (`AnimatedBackVisualSource`, ...), each a port of the composition tree
//! LottieGen generated for it (`scripts/animated-visuals/port_lottiegen.py`).
//!
//! A source builds its tree once per visual it is asked for; the compositor runs its animations
//! from the `Progress` of the root visual. The theme colours (`Foreground`) live in a property set
//! the visuals of a source share, so a colour set later recolours the visuals already shown.

use crate::animated_visual::{AnimatedVisual, IAnimatedVisual, ThemeProperties};
use crate::codegen::ticks;
use crate::source::{IAnimatedVisualSource, IAnimatedVisualSource2};
use ferroui_base::media::Color;
use ferroui_base::rendering::composition::{CompositionPropertySet, Compositor};
use ferroui_base::Size;
use std::any::Any;
use std::rc::Rc;
use std::time::Duration;

mod animated_accept_visual_source;
mod animated_back_visual_source;
mod animated_chevron_down_small_visual_source;
mod animated_chevron_right_down_small_visual_source;
mod animated_chevron_up_down_small_visual_source;
mod animated_find_visual_source;
mod animated_global_navigation_button_visual_source;
mod animated_settings_visual_source;
mod progress_ring_determinate;
mod progress_ring_indeterminate;

/// The members of a ported source `$name` whose tree, size, duration, markers and colours are in
/// the generated module `$module`.
macro_rules! animated_visual_sources {
    ($($name:ident => $module:ident;)*) => {$(
        // A source is a reference object: equal only to itself.
        impl PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                std::ptr::eq(self, other)
            }
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.debug_struct(stringify!($name)).finish_non_exhaustive()
            }
        }

        impl $name {
            /// A source with the default colours.
            pub fn new() -> Rc<Self> {
                Rc::new(Self { theme: ThemeProperties::new($module::THEME) })
            }

            /// The colour of the strokes and fills (`Foreground`).
            pub fn foreground(&self) -> Color {
                self.theme.color("Foreground").unwrap_or_default()
            }

            /// Sets the colour of the strokes and fills (`Foreground`), also of the visuals shown.
            pub fn set_foreground(&self, value: Color) {
                self.theme.set_color("Foreground", value);
            }

            /// The number of frames of the animation (`FrameCount`).
            pub fn frame_count(&self) -> f64 {
                $module::FRAME_COUNT
            }

            /// The frame rate of the animation (`Framerate`).
            pub fn framerate(&self) -> f64 {
                $module::FRAME_RATE
            }

            /// The progress of the frame `frame_number` (`FrameToProgress`).
            pub fn frame_to_progress(&self, frame_number: f64) -> f64 {
                if $module::FRAME_COUNT > 0.0 {
                    frame_number / $module::FRAME_COUNT
                } else {
                    0.0
                }
            }

            /// The property set of the theme colours on `compositor` (`GetThemeProperties`).
            pub fn theme_properties(&self, compositor: &Rc<Compositor>) -> Rc<CompositionPropertySet> {
                self.theme.ensure(compositor)
            }
        }

        impl IAnimatedVisualSource for $name {
            fn size(&self) -> Size {
                Size::new($module::SIZE.0, $module::SIZE.1)
            }

            fn duration(&self) -> Duration {
                ticks($module::DURATION_TICKS)
            }

            fn try_create_animated_visual(&self, compositor: &Rc<Compositor>) -> Option<Box<dyn IAnimatedVisual>> {
                let theme = self.theme.ensure(compositor);
                let root = $module::root(compositor, &theme);
                Some(Box::new(AnimatedVisual::new(root, self.size(), self.duration())))
            }

            fn as_markers(&self) -> Option<&dyn IAnimatedVisualSource2> {
                Some(self)
            }

            fn as_any(&self) -> &dyn Any {
                self
            }
        }

        impl IAnimatedVisualSource2 for $name {
            fn markers(&self) -> Vec<(String, f64)> {
                $module::MARKERS.iter().map(|(name, progress)| ((*name).to_owned(), *progress)).collect()
            }

            fn set_color_property(&self, name: &str, color: Color) -> bool {
                self.theme.set_color(name, color)
            }
        }
    )*};
}

pub(crate) use animated_visual_sources;

/// The check mark of a check box, with the on, off and indeterminate states of each of the
/// normal, pointer over and pressed states (WinUI's `AnimatedAcceptVisualSource`).
///
/// Theme colour: `Foreground` (see [`set_color_property`](IAnimatedVisualSource2::set_color_property)).
pub struct AnimatedAcceptVisualSource {
    theme: ThemeProperties,
}

/// The back arrow (WinUI's `AnimatedBackVisualSource`): states `Normal`, `PointerOver` and
/// `Pressed`.
///
/// Theme colour: `Foreground` (see [`set_color_property`](IAnimatedVisualSource2::set_color_property)).
pub struct AnimatedBackVisualSource {
    theme: ThemeProperties,
}

/// A small chevron pointing down (WinUI's `AnimatedChevronDownSmallVisualSource`): states
/// `Normal`, `PointerOver` and `Pressed`.
///
/// Theme colour: `Foreground` (see [`set_color_property`](IAnimatedVisualSource2::set_color_property)).
pub struct AnimatedChevronDownSmallVisualSource {
    theme: ThemeProperties,
}

/// A small chevron that turns from right to down (WinUI's
/// `AnimatedChevronRightDownSmallVisualSource`): the on and off variants of `Normal`,
/// `PointerOver` and `Pressed`.
///
/// Theme colour: `Foreground` (see [`set_color_property`](IAnimatedVisualSource2::set_color_property)).
pub struct AnimatedChevronRightDownSmallVisualSource {
    theme: ThemeProperties,
}

/// A small chevron that turns from up to down (WinUI's
/// `AnimatedChevronUpDownSmallVisualSource`): the on and off variants of `Normal`,
/// `PointerOver` and `Pressed`.
///
/// Theme colour: `Foreground` (see [`set_color_property`](IAnimatedVisualSource2::set_color_property)).
pub struct AnimatedChevronUpDownSmallVisualSource {
    theme: ThemeProperties,
}

/// The magnifying glass of a search (WinUI's `AnimatedFindVisualSource`): states `Normal`,
/// `PointerOver` and `Pressed`.
///
/// Theme colour: `Foreground` (see [`set_color_property`](IAnimatedVisualSource2::set_color_property)).
pub struct AnimatedFindVisualSource {
    theme: ThemeProperties,
}

/// The menu button of a navigation pane (WinUI's
/// `AnimatedGlobalNavigationButtonVisualSource`): states `Normal`, `PointerOver` and
/// `Pressed`.
///
/// Theme colour: `Foreground` (see [`set_color_property`](IAnimatedVisualSource2::set_color_property)).
pub struct AnimatedGlobalNavigationButtonVisualSource {
    theme: ThemeProperties,
}

/// The gear of the settings (WinUI's `AnimatedSettingsVisualSource`): states `Normal`,
/// `PointerOver` and `Pressed`.
///
/// Theme colour: `Foreground` (see [`set_color_property`](IAnimatedVisualSource2::set_color_property)).
pub struct AnimatedSettingsVisualSource {
    theme: ThemeProperties,
}

/// The ring of a determinate `ProgressRing` (WinUI's `ProgressRingDeterminate`): the track in the
/// `Background` colour and the arc of the progress in the `Foreground` colour, from no arc at the
/// progress 0 to the full ring at 1, over two seconds.
pub struct ProgressRingDeterminate {
    theme: ThemeProperties,
}

/// The spinning arc of an indeterminate `ProgressRing` (WinUI's `ProgressRingIndeterminate`): the
/// track in the `Background` colour and an arc in the `Foreground` colour that grows to half the
/// ring and shrinks again while it turns, looped over two seconds.
pub struct ProgressRingIndeterminate {
    theme: ThemeProperties,
}

impl ProgressRingDeterminate {
    /// The colour of the track (`Background`).
    pub fn background(&self) -> Color {
        self.theme.color("Background").unwrap_or_default()
    }

    /// Sets the colour of the track (`Background`), also of the visuals shown.
    pub fn set_background(&self, value: Color) {
        self.theme.set_color("Background", value);
    }
}

impl ProgressRingIndeterminate {
    /// The colour of the track (`Background`).
    pub fn background(&self) -> Color {
        self.theme.color("Background").unwrap_or_default()
    }

    /// Sets the colour of the track (`Background`), also of the visuals shown.
    pub fn set_background(&self, value: Color) {
        self.theme.set_color("Background", value);
    }
}

animated_visual_sources! {
    ProgressRingDeterminate => progress_ring_determinate;
    ProgressRingIndeterminate => progress_ring_indeterminate;
    AnimatedAcceptVisualSource => animated_accept_visual_source;
    AnimatedBackVisualSource => animated_back_visual_source;
    AnimatedChevronDownSmallVisualSource => animated_chevron_down_small_visual_source;
    AnimatedChevronRightDownSmallVisualSource => animated_chevron_right_down_small_visual_source;
    AnimatedChevronUpDownSmallVisualSource => animated_chevron_up_down_small_visual_source;
    AnimatedFindVisualSource => animated_find_visual_source;
    AnimatedGlobalNavigationButtonVisualSource => animated_global_navigation_button_visual_source;
    AnimatedSettingsVisualSource => animated_settings_visual_source;
}
