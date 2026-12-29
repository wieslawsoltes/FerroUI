//! Popup positioning contracts and managed positioner.

mod i_popup_positioner;
mod managed_popup_positioner;
mod managed_popup_positioner_popup_impl_helper;

pub use i_popup_positioner::{
    IPopupPositioner, PopupAnchor, PopupGravity, PopupPositionerConstraintAdjustment, PopupPositionerParameters,
};
pub use managed_popup_positioner::{
    IManagedPopupPositionerPopup, ManagedPopupPositioner, ManagedPopupPositionerScreenInfo,
};
pub use managed_popup_positioner_popup_impl_helper::{ManagedPopupPositionerPopupImplHelper, MoveResizeDelegate};

#[cfg(test)]
mod managed_popup_positioner_tests;
