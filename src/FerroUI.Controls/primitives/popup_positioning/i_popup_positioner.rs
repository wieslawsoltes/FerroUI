use super::{CustomPopupPlacement, PopupPositionRequest};
use crate::{PlacementMode, TopLevel};
use ferroui_base::media::FlowDirection;
use ferroui_base::{Rect, Size, Thickness, Visual};
pub use ferroui_windowing_contracts::popup_positioning::{
    IPopupPositioner, PopupAnchor, PopupGravity, PopupPositionerParameters,
};

/// Extension trait providing UI-level popup positioning from a [`PopupPositionRequest`].
pub trait PopupPositionerRequestExt {
    /// Updates the position of the popup of size `popup_size` that belongs
    /// to `top_level` according to `position_request`; `deflate` is the
    /// margin of the popup's child and `flow_direction` the flow direction
    /// of the popup (internal upstream).
    fn update_request(
        &self,
        top_level: &TopLevel,
        position_request: &PopupPositionRequest,
        popup_size: Size,
        deflate: Thickness,
        flow_direction: FlowDirection,
    );
}

impl PopupPositionerRequestExt for dyn IPopupPositioner {
    fn update_request(
        &self,
        top_level: &TopLevel,
        position_request: &PopupPositionRequest,
        popup_size: Size,
        deflate: Thickness,
        flow_direction: FlowDirection,
    ) {
        if popup_size == Size::default() {
            return;
        }

        let mut positioner_parameters = PopupPositionerParameters::default();
        positioner_parameters.offset = position_request.offset();
        positioner_parameters.size = popup_size;
        positioner_parameters.deflate = deflate;
        positioner_parameters.constraint_adjustment = position_request.constraint_adjustment();

        if position_request.placement() == PlacementMode::Pointer {
            let position = position_request.pointer_position().unwrap_or_else(|| top_level.pointer_in_client());

            positioner_parameters.anchor_rectangle = Rect::from_position_size(position, Size::new(1.0, 1.0));
            positioner_parameters.set_anchor(PopupAnchor::TOP_LEFT);
            positioner_parameters.set_gravity(PopupGravity::BOTTOM_RIGHT);
        } else if position_request.placement() == PlacementMode::Custom {
            let Some(placement_callback) = position_request.placement_callback() else {
                ferroui_base::refuse!(State, return, "CustomPopupPlacementCallback property must be set, when Placement=PlacementMode.Custom");
            };

            positioner_parameters.anchor_rectangle = calculate_anchor_rect(top_level, position_request);

            let mut custom_placement_parameters =
                CustomPopupPlacement::new(popup_size, deflate, position_request.target());
            custom_placement_parameters.anchor_rectangle = positioner_parameters.anchor_rectangle;
            custom_placement_parameters.set_anchor(positioner_parameters.anchor());
            custom_placement_parameters.set_gravity(positioner_parameters.gravity());
            custom_placement_parameters.constraint_adjustment = positioner_parameters.constraint_adjustment;
            custom_placement_parameters.offset = positioner_parameters.offset;

            placement_callback(&mut custom_placement_parameters);

            positioner_parameters.anchor_rectangle = custom_placement_parameters.anchor_rectangle;
            positioner_parameters.set_anchor(custom_placement_parameters.anchor());
            positioner_parameters.set_gravity(custom_placement_parameters.gravity());
            positioner_parameters.constraint_adjustment = custom_placement_parameters.constraint_adjustment;
            positioner_parameters.offset = custom_placement_parameters.offset;
        } else {
            positioner_parameters.anchor_rectangle = calculate_anchor_rect(top_level, position_request);

            let (anchor, gravity) = match position_request.placement() {
                PlacementMode::Bottom => (PopupAnchor::BOTTOM, PopupGravity::BOTTOM),
                PlacementMode::Right => (PopupAnchor::RIGHT, PopupGravity::RIGHT),
                PlacementMode::Left => (PopupAnchor::LEFT, PopupGravity::LEFT),
                PlacementMode::Top => (PopupAnchor::TOP, PopupGravity::TOP),
                PlacementMode::Center => (PopupAnchor::NONE, PopupGravity::NONE),
                PlacementMode::AnchorAndGravity => (position_request.anchor(), position_request.gravity()),
                PlacementMode::TopEdgeAlignedRight => (PopupAnchor::TOP_RIGHT, PopupGravity::TOP_LEFT),
                PlacementMode::TopEdgeAlignedLeft => (PopupAnchor::TOP_LEFT, PopupGravity::TOP_RIGHT),
                PlacementMode::BottomEdgeAlignedLeft => (PopupAnchor::BOTTOM_LEFT, PopupGravity::BOTTOM_RIGHT),
                PlacementMode::BottomEdgeAlignedRight => (PopupAnchor::BOTTOM_RIGHT, PopupGravity::BOTTOM_LEFT),
                PlacementMode::LeftEdgeAlignedTop => (PopupAnchor::TOP_LEFT, PopupGravity::BOTTOM_LEFT),
                PlacementMode::LeftEdgeAlignedBottom => (PopupAnchor::BOTTOM_LEFT, PopupGravity::TOP_LEFT),
                PlacementMode::RightEdgeAlignedTop => (PopupAnchor::TOP_RIGHT, PopupGravity::BOTTOM_RIGHT),
                PlacementMode::RightEdgeAlignedBottom => (PopupAnchor::BOTTOM_RIGHT, PopupGravity::TOP_RIGHT),
                placement @ (PlacementMode::Pointer | PlacementMode::Custom) => {
                    ferroui_base::refuse!(Argument, return, "Invalid value for Popup.PlacementMode: {placement:?}")
                }
            };
            positioner_parameters.set_anchor(anchor);
            positioner_parameters.set_gravity(gravity);
        }

        // Invert coordinate system if FlowDirection is RTL
        if flow_direction == FlowDirection::RightToLeft {
            let mut anchor = positioner_parameters.anchor();
            if anchor.contains(PopupAnchor::RIGHT) {
                anchor ^= PopupAnchor::RIGHT;
                anchor |= PopupAnchor::LEFT;
            } else if anchor.contains(PopupAnchor::LEFT) {
                anchor ^= PopupAnchor::LEFT;
                anchor |= PopupAnchor::RIGHT;
            }
            positioner_parameters.set_anchor(anchor);

            let mut gravity = positioner_parameters.gravity();
            if gravity.contains(PopupGravity::RIGHT) {
                gravity ^= PopupGravity::RIGHT;
                gravity |= PopupGravity::LEFT;
            } else if gravity.contains(PopupGravity::LEFT) {
                gravity ^= PopupGravity::LEFT;
                gravity |= PopupGravity::RIGHT;
            }
            positioner_parameters.set_gravity(gravity);
        }

        self.update(positioner_parameters);
    }
}

/// The anchor rectangle of a position request, in the coordinates of the
/// root visual of `top_level`.
fn calculate_anchor_rect(top_level: &TopLevel, position_request: &PopupPositionRequest) -> Rect {
    let target = position_request.target();
    let root_visual = top_level.presentation_source().root_visual();
    let matrix = root_visual.and_then(|root_visual| {
        let root_visual: &Visual = &root_visual;
        target.transform_to_visual(root_visual)
    });

    let Some(matrix) = matrix else {
        if !target.is_attached_to_visual_tree() {
            ferroui_base::refuse!(State, return Rect::default(), "Target control is not attached to the visual tree");
        }
        ferroui_base::refuse!(State, return Rect::default(), "Target control is not in the same tree as the popup parent");
    };

    let bounds = Rect::from_size(target.bounds().size());
    let anchor_rect = position_request.anchor_rect().unwrap_or(bounds);
    constrain_anchor_rect(anchor_rect, bounds).transform_to_aabb(matrix)
}

/// The anchor rectangle limited to the bounds of the placement target.
fn constrain_anchor_rect(anchor_rect: Rect, bounds: Rect) -> Rect {
    if anchor_rect.width == 0.0 && anchor_rect.height == 0.0 {
        Rect::new(anchor_rect.x.clamp(bounds.x, bounds.right()), anchor_rect.y.clamp(bounds.y, bounds.bottom()), 0.0, 0.0)
    } else {
        anchor_rect.intersect(bounds)
    }
}

#[cfg(test)]
mod anchor_tests {
    use super::constrain_anchor_rect;
    use ferroui_base::Rect;

    #[test]
    fn a_zero_size_anchor_is_kept_as_a_point_inside_the_bounds() {
        let bounds = Rect::new(0.0, 0.0, 100.0, 50.0);
        assert_eq!(constrain_anchor_rect(Rect::new(30.0, 20.0, 0.0, 0.0), bounds), Rect::new(30.0, 20.0, 0.0, 0.0));
        assert_eq!(constrain_anchor_rect(Rect::new(130.0, -5.0, 0.0, 0.0), bounds), Rect::new(100.0, 0.0, 0.0, 0.0));
    }

    #[test]
    fn an_anchor_with_an_area_is_intersected_with_the_bounds_as_upstream() {
        let bounds = Rect::new(0.0, 0.0, 100.0, 50.0);
        assert_eq!(constrain_anchor_rect(Rect::new(80.0, 40.0, 40.0, 40.0), bounds), Rect::new(80.0, 40.0, 20.0, 10.0));
        assert_eq!(constrain_anchor_rect(Rect::new(10.0, 10.0, 20.0, 0.0), bounds), Rect::new(10.0, 10.0, 20.0, 0.0).intersect(bounds));
    }
}
