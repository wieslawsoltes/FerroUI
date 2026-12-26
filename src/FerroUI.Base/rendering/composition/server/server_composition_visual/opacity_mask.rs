//! The opacity mask of a visual is a render resource where it is a brush of the composition or one with a server object: the visual observes it, and
//! draws again when it changes.

use super::ServerCompositionVisual;
use crate::rendering::composition::server::{IServerRenderResource, IServerRenderResourceObserver};
use std::rc::Rc;

impl ServerCompositionVisual {
    fn opacity_mask_resource(&self) -> Option<Rc<dyn IServerRenderResource>> {
        self.props.base().opacity_mask_brush().and_then(|mask| mask.resource)
    }

    /// Starts or stops observing the mask.
    pub(super) fn observe_opacity_mask(&self, observe: bool) {
        let (Some(resource), Some(this)) = (self.opacity_mask_resource(), self.rc()) else { return };
        let observer: Rc<dyn IServerRenderResourceObserver> = this;
        if observe {
            resource.add_observer(&observer);
        } else {
            resource.remove_observer(&observer);
        }
    }

    /// Whether `sender` is the mask of the visual.
    pub(super) fn is_opacity_mask(&self, sender: &dyn IServerRenderResource) -> bool {
        self.opacity_mask_resource()
            .is_some_and(|resource| std::ptr::addr_eq(Rc::as_ptr(&resource), sender as *const dyn IServerRenderResource))
    }

    /// Something of the mask changed: what another mask does.
    pub(super) fn opacity_mask_changed(&self) {
        self.trigger_composition_fields_dirty();
        if let Some(cache) = self.cache() {
            cache.invalidate_properties();
        }
    }
}
