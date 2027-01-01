//! The automation peer of the map (WinUI's `MapControlAutomationPeer`): a pane that scrolls.
//!
//! The scroll pattern moves the map: a small step is 64 pixels and a large one the size of the
//! map, as the arrow keys and paging do. The scroll position is where the centre of the map is in
//! the world: its longitude from the left edge of the world and its projected latitude from the
//! top, in percent; the view size is how much of the world the map shows.

use crate::geo::{project, unproject, world_size, Geopoint};
use crate::MapControl;
use ferroui_base::{ferro_class, instantiate, FerroObjectImpl, Ref};
use ferroui_controls::automation::peers::{
    AutomationControlType, AutomationPeer, AutomationPeerImpl, ControlAutomationPeer,
    ControlAutomationPeerImpl,
};
use ferroui_controls::automation::provider::{IScrollProvider, ScrollAmount};
use ferroui_controls::automation::{AutomationError, ScrollPatternIdentifiers};
use std::rc::Rc;

/// The step of a small scroll, in pixels.
const SMALL_STEP: f64 = 64.0;

/// An automation peer which represents a [`MapControl`].
#[repr(C)]
pub struct MapControlAutomationPeer {
    base: ControlAutomationPeer,
}

ferro_class!(MapControlAutomationPeer: ControlAutomationPeer);
ferroui_base::ferro_class_info!(MapControlAutomationPeer {
    interfaces: [Rc<dyn IScrollProvider> => MapControlAutomationPeer::as_scroll_provider]
});

#[ferroui_base::ferro_override]
impl FerroObjectImpl for MapControlAutomationPeer {}
#[ferroui_base::ferro_override]
impl ControlAutomationPeerImpl for MapControlAutomationPeer {}

#[ferroui_base::ferro_override]
impl AutomationPeerImpl for MapControlAutomationPeer {
    fn get_automation_control_type_core(_this: &Self) -> AutomationControlType {
        AutomationControlType::Pane
    }

    fn get_class_name_core(_this: &Self) -> String {
        "MapControl".to_owned()
    }
}

/// The handle through which the peer implements [`IScrollProvider`].
struct ScrollProviderAdapter(Ref<MapControlAutomationPeer>);

impl IScrollProvider for ScrollProviderAdapter {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn horizontally_scrollable(&self) -> bool {
        self.0.owner().pan_interaction_mode() != crate::MapInteractionMode::Disabled
    }

    fn horizontal_scroll_percent(&self) -> f64 {
        self.0.scroll_percent().0
    }

    fn horizontal_view_size(&self) -> f64 {
        self.0.view_size().0
    }

    fn vertically_scrollable(&self) -> bool {
        self.horizontally_scrollable()
    }

    fn vertical_scroll_percent(&self) -> f64 {
        self.0.scroll_percent().1
    }

    fn vertical_view_size(&self) -> f64 {
        self.0.view_size().1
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

impl MapControlAutomationPeer {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    pub fn construct(owner: &MapControl) -> Self {
        Self {
            base: ControlAutomationPeer::construct(owner),
        }
    }

    /// Initializes a new peer of `owner`.
    pub fn new(owner: &MapControl) -> Ref<Self> {
        instantiate(Self::construct(owner))
    }

    fn as_scroll_provider(peer: Ref<Self>) -> Rc<dyn IScrollProvider> {
        Rc::new(ScrollProviderAdapter(peer))
    }

    /// The owning map.
    pub fn owner(&self) -> Ref<MapControl> {
        ControlAutomationPeer::owner(self)
            .cast()
            .expect("The owner of the peer is a MapControl.")
    }

    /// Where the centre of the map is in the world, in percent from its left and top edges.
    pub fn scroll_percent(&self) -> (f64, f64) {
        let (x, y) = project(self.owner().center().position, 0.0);
        let size = world_size(0.0);
        (x / size * 100.0, y / size * 100.0)
    }

    /// How much of the world the map shows across and down, in percent.
    pub fn view_size(&self) -> (f64, f64) {
        let owner = self.owner();
        let world = world_size(owner.zoom_level());
        let size = owner.bounds().size();
        (
            (size.width / world * 100.0).min(100.0),
            (size.height / world * 100.0).min(100.0),
        )
    }

    fn check_enabled(&self) -> Result<(), AutomationError> {
        if self.owner().is_effectively_enabled() {
            Ok(())
        } else {
            Err(AutomationError::element_not_enabled())
        }
    }

    /// Moves the map by small or large steps.
    pub fn scroll(
        &self,
        horizontal_amount: ScrollAmount,
        vertical_amount: ScrollAmount,
    ) -> Result<(), AutomationError> {
        self.check_enabled()?;
        let owner = self.owner();
        let size = owner.bounds().size();
        let step = |amount: ScrollAmount, page: f64| match amount {
            ScrollAmount::SmallIncrement => SMALL_STEP,
            ScrollAmount::SmallDecrement => -SMALL_STEP,
            ScrollAmount::LargeIncrement => page,
            ScrollAmount::LargeDecrement => -page,
            ScrollAmount::NoAmount => 0.0,
        };
        // Scrolling forward shows what is right of and below the view: the map moves the other way.
        let dx = step(horizontal_amount, size.width);
        let dy = step(vertical_amount, size.height);
        if dx != 0.0 || dy != 0.0 {
            owner.pan_by(-dx, -dy);
        }
        Ok(())
    }

    /// Moves the centre of the map to a position given in percent of the world
    /// (`ScrollPatternIdentifiers::NO_SCROLL` keeps that axis).
    pub fn set_scroll_percent(
        &self,
        horizontal_percent: f64,
        vertical_percent: f64,
    ) -> Result<(), AutomationError> {
        self.check_enabled()?;
        let valid = |p: f64| p == ScrollPatternIdentifiers::NO_SCROLL || (0.0..=100.0).contains(&p);
        if !valid(horizontal_percent) || !valid(vertical_percent) {
            return Err(AutomationError::ArgumentOutOfRange(
                "horizontalPercent, verticalPercent".to_owned(),
            ));
        }
        let owner = self.owner();
        let size = world_size(0.0);
        let (mut x, mut y) = project(owner.center().position, 0.0);
        if horizontal_percent != ScrollPatternIdentifiers::NO_SCROLL {
            x = horizontal_percent / 100.0 * size;
        }
        if vertical_percent != ScrollPatternIdentifiers::NO_SCROLL {
            y = vertical_percent / 100.0 * size;
        }
        owner.set_center(Geopoint::new(unproject(x, y, 0.0)));
        Ok(())
    }
}
