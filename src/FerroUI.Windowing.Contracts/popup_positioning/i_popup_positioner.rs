// The documentation and flag names in this file are initially taken from the
// xdg_shell wayland protocol this API is designed after; see the `NOTICE.md` of
// the crate for the license of the wayland-protocols repository.

use bitflags::bitflags;
use ferroui_geometry::{Point, Rect, Size, Thickness};

/// Provides positioning parameters to [`IPopupPositioner`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PopupPositionerParameters {
    gravity: PopupGravity,
    anchor: PopupAnchor,

    /// The size of the popup that is to be positioned with the positioner
    /// object, in device-independent pixels.
    pub size: Size,

    /// How far to deflate [`size`](Self::size) when positioning the popup.
    pub deflate: Thickness,

    /// Specifies the anchor rectangle within the parent that the popup will
    /// be placed relative to, in device-independent pixels.
    pub anchor_rectangle: Rect,

    /// Specify how the popup should be positioned if the originally
    /// intended position caused the popup to be constrained.
    pub constraint_adjustment: PopupPositionerConstraintAdjustment,

    /// Specify the popup position offset relative to the position of the
    /// anchor on the anchor rectangle and the anchor on the popup.
    pub offset: Point,
}

impl PopupPositionerParameters {
    /// Gets the anchor point for the anchor rectangle.
    pub fn anchor(&self) -> PopupAnchor {
        self.anchor
    }

    /// Defines the anchor point for the anchor rectangle.
    ///
    /// # Panics
    /// Panics when opposite edges are specified.
    pub fn set_anchor(&mut self, value: PopupAnchor) {
        ferroui_platform_core::unless_refused!(value.validate_edge(), return);
        self.anchor = value;
    }

    /// Gets in what direction a popup should be positioned, relative to the
    /// anchor point of the parent.
    pub fn gravity(&self) -> PopupGravity {
        self.gravity
    }

    /// Defines in what direction a popup should be positioned, relative to
    /// the anchor point of the parent.
    ///
    /// # Panics
    /// Panics when opposite edges are specified.
    pub fn set_gravity(&mut self, value: PopupGravity) {
        value.validate_gravity();
        self.gravity = value;
    }
}

bitflags! {
    /// Defines how a popup position will be adjusted if the unadjusted
    /// position would result in the popup being partly constrained.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct PopupPositionerConstraintAdjustment: i32 {
        /// Don't alter the surface position even if it is constrained on some axis.
        const NONE = 0;
        /// Slide the surface along the x axis until it is no longer constrained.
        const SLIDE_X = 1;
        /// Slide the surface along the y axis until it is no longer constrained.
        const SLIDE_Y = 2;
        /// Invert the anchor and gravity on the x axis if constrained on the x axis.
        const FLIP_X = 4;
        /// Invert the anchor and gravity on the y axis if constrained on the y axis.
        const FLIP_Y = 8;
        /// Horizontally resize the surface.
        const RESIZE_X = 16;
        /// Vertically resize the surface.
        const RESIZE_Y = 32;
        /// All the adjustments.
        const ALL = Self::SLIDE_X.bits()
            | Self::SLIDE_Y.bits()
            | Self::FLIP_X.bits()
            | Self::FLIP_Y.bits()
            | Self::RESIZE_X.bits()
            | Self::RESIZE_Y.bits();
    }
}

impl PopupAnchor {
    /// Checks that the edge does not specify opposite edges.
    pub fn validate_edge(self) {
        if self.contains(PopupAnchor::LEFT | PopupAnchor::RIGHT) || self.contains(PopupAnchor::TOP | PopupAnchor::BOTTOM)
        {
            ferroui_platform_core::refuse!(Argument, return, "Opposite edges specified");
        }
    }

    /// Inverts the edge on both axes.
    pub fn flip(self) -> PopupAnchor {
        let mut edge = self;
        if edge.intersects(PopupAnchor::HORIZONTAL_MASK) {
            edge ^= PopupAnchor::HORIZONTAL_MASK;
        }
        if edge.intersects(PopupAnchor::VERTICAL_MASK) {
            edge ^= PopupAnchor::VERTICAL_MASK;
        }
        edge
    }

    /// Inverts the edge on the x axis.
    pub fn flip_x(self) -> PopupAnchor {
        let mut edge = self;
        if edge.intersects(PopupAnchor::HORIZONTAL_MASK) {
            edge ^= PopupAnchor::HORIZONTAL_MASK;
        }
        edge
    }

    /// Inverts the edge on the y axis.
    pub fn flip_y(self) -> PopupAnchor {
        let mut edge = self;
        if edge.intersects(PopupAnchor::VERTICAL_MASK) {
            edge ^= PopupAnchor::VERTICAL_MASK;
        }
        edge
    }
}

impl PopupGravity {
    /// Checks that the gravity does not specify opposite directions.
    pub fn validate_gravity(self) {
        ferroui_platform_core::unless_refused!(PopupAnchor::from_bits_retain(self.bits()).validate_edge(), return);
    }

    /// Inverts the gravity on the x axis.
    pub fn flip_x(self) -> PopupGravity {
        PopupGravity::from_bits_retain(PopupAnchor::from_bits_retain(self.bits()).flip_x().bits())
    }

    /// Inverts the gravity on the y axis.
    pub fn flip_y(self) -> PopupGravity {
        PopupGravity::from_bits_retain(PopupAnchor::from_bits_retain(self.bits()).flip_y().bits())
    }
}

bitflags! {
    /// Defines the edges around an anchor rectangle on which a popup will open.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct PopupAnchor: i32 {
        const NONE = 0;
        const TOP = 1;
        const BOTTOM = 2;
        const LEFT = 4;
        const RIGHT = 8;
        const TOP_LEFT = Self::TOP.bits() | Self::LEFT.bits();
        const TOP_RIGHT = Self::TOP.bits() | Self::RIGHT.bits();
        const BOTTOM_LEFT = Self::BOTTOM.bits() | Self::LEFT.bits();
        const BOTTOM_RIGHT = Self::BOTTOM.bits() | Self::RIGHT.bits();
        const VERTICAL_MASK = Self::TOP.bits() | Self::BOTTOM.bits();
        const HORIZONTAL_MASK = Self::LEFT.bits() | Self::RIGHT.bits();
        const ALL_MASK = Self::VERTICAL_MASK.bits() | Self::HORIZONTAL_MASK.bits();
    }
}

bitflags! {
    /// Defines the direction in which a popup will open.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct PopupGravity: i32 {
        const NONE = 0;
        const TOP = 1;
        const BOTTOM = 2;
        const LEFT = 4;
        const RIGHT = 8;
        const TOP_LEFT = Self::TOP.bits() | Self::LEFT.bits();
        const TOP_RIGHT = Self::TOP.bits() | Self::RIGHT.bits();
        const BOTTOM_LEFT = Self::BOTTOM.bits() | Self::LEFT.bits();
        const BOTTOM_RIGHT = Self::BOTTOM.bits() | Self::RIGHT.bits();
    }
}

/// Positions a popup host.
///
/// [`IPopupPositioner`] is an abstraction of the wayland xdg_positioner spec.
pub trait IPopupPositioner {
    /// Updates the position of the associated popup host according to the
    /// specified parameters.
    fn update(&self, parameters: PopupPositionerParameters);
}
