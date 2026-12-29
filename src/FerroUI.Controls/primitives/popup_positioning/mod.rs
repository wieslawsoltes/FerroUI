//! Popup positioning: the positioner contract, its parameters and the
//! managed positioner for platforms on which popups can be arbitrarily
//! positioned.

mod custom_popup_placement;
mod custom_popup_placement_callback;
mod i_popup_positioner;
mod popup_position_request;

pub use custom_popup_placement::CustomPopupPlacement;
pub use custom_popup_placement_callback::CustomPopupPlacementCallback;
pub use ferroui_windowing_contracts::popup_positioning::{
    IManagedPopupPositionerPopup, IPopupPositioner, ManagedPopupPositioner, ManagedPopupPositionerPopupImplHelper,
    ManagedPopupPositionerScreenInfo, MoveResizeDelegate, PopupAnchor, PopupGravity,
    PopupPositionerConstraintAdjustment, PopupPositionerParameters,
};
pub use i_popup_positioner::PopupPositionerRequestExt;
pub use popup_position_request::PopupPositionRequest;

#[cfg(test)]
mod managed_popup_positioner_tests;
