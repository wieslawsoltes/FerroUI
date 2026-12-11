//! WinUI's `IAnimatedVisual`: the composition tree an animated visual source builds once, and
//! the theme properties the ported sources keep their colours in.

use crate::codegen::color_as_vector4;
use ferroui_base::media::Color;
use ferroui_base::rendering::composition::{CompositionPropertySet, CompositionVisual, Compositor};
use ferroui_base::Size;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

/// The name of the property of the root visual of an animated visual that drives its
/// animations, from 0 to 1.
pub const PROGRESS_PROPERTY: &str = "Progress";

/// An animated visual built on a compositor (WinUI's `IAnimatedVisual`): a tree of composition
/// visuals and shapes whose animations follow the scalar `Progress` of the property set of the
/// root visual. A host shows [`root_visual`](Self::root_visual) and moves `Progress`; the
/// compositor draws every frame, nothing is rebuilt.
pub trait IAnimatedVisual {
    /// The root of the tree (`RootVisual`).
    fn root_visual(&self) -> Rc<CompositionVisual>;

    /// The size of the visual, in device independent pixels (`Size`).
    fn size(&self) -> Size;

    /// The length of the animation at a playback rate of one (`Duration`).
    fn duration(&self) -> Duration;
}

/// An [`IAnimatedVisual`] of a root visual, a size and a duration.
pub struct AnimatedVisual {
    root: Rc<CompositionVisual>,
    size: Size,
    duration: Duration,
}

impl AnimatedVisual {
    /// The animated visual of `root`.
    pub fn new(root: Rc<CompositionVisual>, size: Size, duration: Duration) -> Self {
        Self { root, size, duration }
    }
}

impl IAnimatedVisual for AnimatedVisual {
    fn root_visual(&self) -> Rc<CompositionVisual> {
        self.root.clone()
    }

    fn size(&self) -> Size {
        self.size
    }

    fn duration(&self) -> Duration {
        self.duration
    }
}

/// The theme colours of a ported source (`Foreground`, `Background`) and the property set its
/// visuals read them from (`EnsureThemeProperties` of LottieGen's sources): one set per
/// compositor, shared by every visual the source builds, so a colour set later reaches the
/// visuals already shown.
pub(crate) struct ThemeProperties {
    colors: RefCell<Vec<(&'static str, Color)>>,
    set: RefCell<Option<(Weak<Compositor>, Rc<CompositionPropertySet>)>>,
}

impl ThemeProperties {
    /// The properties with their default colours (A, R, G, B).
    pub(crate) fn new(defaults: &[(&'static str, [u8; 4])]) -> Self {
        Self {
            colors: RefCell::new(
                defaults
                    .iter()
                    .map(|(name, [a, r, g, b])| (*name, Color::from_argb(*a, *r, *g, *b)))
                    .collect(),
            ),
            set: RefCell::new(None),
        }
    }

    /// The property set of the colours on `compositor`, created on first use.
    pub(crate) fn ensure(&self, compositor: &Rc<Compositor>) -> Rc<CompositionPropertySet> {
        if let Some((owner, set)) = &*self.set.borrow() {
            if owner.upgrade().is_some_and(|owner| Rc::ptr_eq(&owner, compositor)) {
                return set.clone();
            }
        }
        let set = compositor.create_property_set();
        for (name, color) in self.colors.borrow().iter() {
            set.insert_vector4(name, color_as_vector4(*color));
        }
        *self.set.borrow_mut() = Some((Rc::downgrade(compositor), set.clone()));
        set
    }

    /// The colour named `name`, if the source has it.
    pub(crate) fn color(&self, name: &str) -> Option<Color> {
        self.colors.borrow().iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
    }

    /// Sets the colour named `name` (`SetColorProperty`); returns whether the source has it.
    pub(crate) fn set_color(&self, name: &str, color: Color) -> bool {
        let found = {
            let mut colors = self.colors.borrow_mut();
            match colors.iter_mut().find(|(n, _)| *n == name) {
                Some(entry) => {
                    entry.1 = color;
                    Some(entry.0)
                }
                None => None,
            }
        };
        let Some(name) = found else {
            return false;
        };
        if let Some((_, set)) = &*self.set.borrow() {
            set.insert_vector4(name, color_as_vector4(color));
        }
        true
    }
}
