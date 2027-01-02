//! UI automation peer for [`SpatialCanvas`] exposing `IScrollProvider` pan/viewport semantics.

use crate::canvas_control::SpatialCanvas;
use ferroui_base::{ferro_class, ferro_class_info, instantiate, FerroObjectImpl, Ref};
use ferroui_controls::automation::peers::{
    AutomationControlType, AutomationPeer, AutomationPeerImpl, ControlAutomationPeer,
    ControlAutomationPeerImpl,
};
use ferroui_controls::automation::provider::{IScrollProvider, ScrollAmount};
use ferroui_controls::automation::{AutomationError, ScrollPatternIdentifiers};
use std::rc::Rc;

const SMALL_STEP_PX: f64 = 64.0;

/// Automation peer representing a [`SpatialCanvas`] as a scrollable pane.
#[repr(C)]
pub struct SpatialCanvasAutomationPeer {
    base: ControlAutomationPeer,
}

ferro_class!(SpatialCanvasAutomationPeer: ControlAutomationPeer);
ferro_class_info!(SpatialCanvasAutomationPeer {
    interfaces: [Rc<dyn IScrollProvider> => SpatialCanvasAutomationPeer::as_scroll_provider]
});

#[ferroui_base::ferro_override]
impl FerroObjectImpl for SpatialCanvasAutomationPeer {}
#[ferroui_base::ferro_override]
impl ControlAutomationPeerImpl for SpatialCanvasAutomationPeer {}

#[ferroui_base::ferro_override]
impl AutomationPeerImpl for SpatialCanvasAutomationPeer {
    fn get_automation_control_type_core(_this: &Self) -> AutomationControlType {
        AutomationControlType::Pane
    }

    fn get_class_name_core(_this: &Self) -> String {
        "SpatialCanvas".to_owned()
    }
}

struct ScrollProviderAdapter(Ref<SpatialCanvasAutomationPeer>);

impl IScrollProvider for ScrollProviderAdapter {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn horizontally_scrollable(&self) -> bool {
        self.0.owner().input_policy().allow_pan
    }

    fn horizontal_scroll_percent(&self) -> f64 {
        self.0.scroll_percent().0
    }

    fn horizontal_view_size(&self) -> f64 {
        self.0.view_size_percent().0
    }

    fn vertically_scrollable(&self) -> bool {
        self.0.owner().input_policy().allow_pan
    }

    fn vertical_scroll_percent(&self) -> f64 {
        self.0.scroll_percent().1
    }

    fn vertical_view_size(&self) -> f64 {
        self.0.view_size_percent().1
    }

    fn scroll(
        &self,
        horizontal_amount: ScrollAmount,
        vertical_amount: ScrollAmount,
    ) -> Result<(), AutomationError> {
        self.0.scroll(horizontal_amount, vertical_amount)
    }

    fn set_scroll_percent(
        &self,
        horizontal_percent: f64,
        vertical_percent: f64,
    ) -> Result<(), AutomationError> {
        self.0.set_scroll_percent(horizontal_percent, vertical_percent)
    }
}

impl SpatialCanvasAutomationPeer {
    pub fn construct(owner: &SpatialCanvas) -> Self {
        Self {
            base: ControlAutomationPeer::construct(owner),
        }
    }

    pub fn new(owner: &SpatialCanvas) -> Ref<Self> {
        instantiate(Self::construct(owner))
    }

    fn as_scroll_provider(peer: Ref<Self>) -> Rc<dyn IScrollProvider> {
        Rc::new(ScrollProviderAdapter(peer))
    }

    pub fn owner(&self) -> Ref<SpatialCanvas> {
        ControlAutomationPeer::owner(self)
            .cast()
            .expect("The owner of the peer is a SpatialCanvas.")
    }

    fn scroll_percent(&self) -> (f64, f64) {
        let owner = self.owner();
        let controller = owner.controller();
        let ctrl = controller.borrow();
        let Some(content) = ctrl.index.content_bounds() else {
            return (50.0, 50.0);
        };
        let px = if content.width > 1e-6 {
            ((ctrl.camera.center.x - content.min_x()) / content.width * 100.0).clamp(0.0, 100.0)
        } else {
            50.0
        };
        let py = if content.height > 1e-6 {
            ((ctrl.camera.center.y - content.min_y()) / content.height * 100.0).clamp(0.0, 100.0)
        } else {
            50.0
        };
        (px, py)
    }

    fn view_size_percent(&self) -> (f64, f64) {
        let owner = self.owner();
        let controller = owner.controller();
        let ctrl = controller.borrow();
        let vis = ctrl.camera.visible_world_bounds(ctrl.viewport);
        let Some(content) = ctrl.index.content_bounds() else {
            return (100.0, 100.0);
        };
        let vx = if content.width > 1e-6 {
            (vis.width / content.width * 100.0).clamp(0.0, 100.0)
        } else {
            100.0
        };
        let vy = if content.height > 1e-6 {
            (vis.height / content.height * 100.0).clamp(0.0, 100.0)
        } else {
            100.0
        };
        (vx, vy)
    }

    fn scroll(
        &self,
        horizontal_amount: ScrollAmount,
        vertical_amount: ScrollAmount,
    ) -> Result<(), AutomationError> {
        let owner = self.owner();
        if !owner.input_policy().allow_pan {
            return Err(AutomationError::element_not_enabled());
        }
        let size = owner.bounds().size();
        let step = |amount: ScrollAmount, page: f64| match amount {
            ScrollAmount::LargeDecrement => page,
            ScrollAmount::SmallDecrement => SMALL_STEP_PX,
            ScrollAmount::NoAmount => 0.0,
            ScrollAmount::SmallIncrement => -SMALL_STEP_PX,
            ScrollAmount::LargeIncrement => -page,
        };
        let dx = step(horizontal_amount, size.width.max(SMALL_STEP_PX));
        let dy = step(vertical_amount, size.height.max(SMALL_STEP_PX));
        if dx != 0.0 || dy != 0.0 {
            owner.pan_by_screen(dx, dy);
        }
        Ok(())
    }

    fn set_scroll_percent(
        &self,
        horizontal_percent: f64,
        vertical_percent: f64,
    ) -> Result<(), AutomationError> {
        let owner = self.owner();
        if !owner.input_policy().allow_pan {
            return Err(AutomationError::element_not_enabled());
        }
        let check = |value: f64| {
            value == ScrollPatternIdentifiers::NO_SCROLL
                || (value.is_finite() && (0.0..=100.0).contains(&value))
        };
        if !check(horizontal_percent) {
            return Err(AutomationError::argument_out_of_range("horizontal_percent"));
        }
        if !check(vertical_percent) {
            return Err(AutomationError::argument_out_of_range("vertical_percent"));
        }
        {
            let controller = owner.controller();
            let mut ctrl = controller.borrow_mut();
            if let Some(content) = ctrl.index.content_bounds() {
                if horizontal_percent != ScrollPatternIdentifiers::NO_SCROLL {
                    ctrl.camera.center.x =
                        content.min_x() + content.width * (horizontal_percent / 100.0);
                }
                if vertical_percent != ScrollPatternIdentifiers::NO_SCROLL {
                    ctrl.camera.center.y =
                        content.min_y() + content.height * (vertical_percent / 100.0);
                }
                ctrl.mark_camera_changed();
            }
        }
        owner.after_camera_mutated(true);
        Ok(())
    }
}
