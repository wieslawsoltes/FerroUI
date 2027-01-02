use crate::platform::{
    INativeControlHostControlTopLevelAttachment, INativeControlHostImpl, IPlatformHandle,
};
use crate::native_view_cover::{NativeViewPlace, NativeViewRegions};
use crate::presentation_source::PresentationSource;
use crate::utils::HeardProperties;
use crate::{Control, ControlImpl};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{LayoutHelper, LayoutableImpl};
use ferroui_base::media::DrawingContext;
use ferroui_base::platform::IOptionalFeatureProvider;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::rendering::composition::{
    INativeOverlaySurfaceProvider, NativeHostSliceEntry, NativeOverlayMode, OverlayTargetCoordinator,
};
use ferroui_base::rendering::scene_graph::ICustomDrawOperation;
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, FerroPropertyChangedEventArgs,
    PixelRect, Point, Rect, Ref, StyledElementImpl, Visual, VisualImpl, VisualTreeAttachmentEventArgs,
};
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

static NEXT_NATIVE_HOST_SLICE_ID: AtomicU64 = AtomicU64::new(1);

ferroui_base::ferro_thread_local! {
    /// Demand-rooted map from `PresentationSource` pointer to the overlays of the top level.
    /// Weak ownership prevents ABA pointer-reuse collisions across closed windows and is only
    /// populated when a `NativeControlHost` attaches, keeping `samples/HelloWorld` at +0 B for
    /// overlay planning/routing (#2499).
    static OVERLAY_COORDINATORS: RefCell<FxHashMap<usize, TopLevelOverlays>> = RefCell::new(FxHashMap::default());
}

/// What the native hosts of one top level share.
struct TopLevelOverlays {
    source: Weak<PresentationSource>,
    coordinator: Rc<OverlayTargetCoordinator>,
    /// The native views below the main surface, where the platform can place them there (#2672).
    regions: Option<Rc<NativeViewRegions>>,
}

/// Hosts a native control of the platform inside the visual tree: the
/// native control is created for the top-level the host is attached to and
/// follows the bounds and the visibility of the host.
#[repr(C)]
pub struct NativeControlHost {
    base: Control,
    current_root: RefCell<Option<Rc<PresentationSource>>>,
    current_host: RefCell<Option<Rc<dyn INativeControlHostImpl>>>,
    attachment: RefCell<Option<Rc<dyn INativeControlHostControlTopLevelAttachment>>>,
    native_control_handle: RefCell<Option<Rc<dyn IPlatformHandle>>>,
    queued_for_destruction: Cell<bool>,
    queued_for_move_resize: Cell<bool>,
    property_changed_subscriptions: RefCell<Option<HeardProperties>>,
    /// The subscriptions to the changes of the render transforms of the
    /// host and of its visual ancestors (not upstream: see
    /// `subscribe_render_transforms`).
    render_transform_subscriptions: RefCell<Vec<Subscription>>,
    native_control_handle_changed: HandlerList<dyn Fn()>,
    /// Stable slice identifier for compositor overlay slicing (#2499).
    slice_host_id: u64,
    /// Overlay rendering strategy for in-tree FerroUI visuals above this host.
    overlay_mode: Cell<NativeOverlayMode>,
    /// Key of the `PresentationSource` whose overlay coordinator tracks this host.
    registered_coordinator_root: Cell<usize>,
    /// The native control is shown below the main surface: the host clears its place in the scene.
    shows_below_surface: Cell<bool>,
}

ferro_class! {
    NativeControlHost: Control, virtuals NativeControlHostImpl: ControlImpl {
        /// Creates the native control as a child of `parent`. The default
        /// asks the native control host of the platform for its default
        /// child.
        fn create_native_control_core(this, parent: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformHandle>;
        /// Destroys the native control. The default destroys a handle that
        /// can be destroyed.
        fn destroy_native_control_core(this, control: Rc<dyn IPlatformHandle>);
        /// Whether the native control is shown in the bounds of the host. A host that draws the
        /// content of the native control itself (the frame modes of a web view) keeps it attached
        /// and hidden. The default shows it.
        fn is_native_control_shown(this) -> bool;
    }
}
ferro_class_info!(NativeControlHost { new: NativeControlHost::new });

ferro_impl_classes!(
    NativeControlHost: FerroObjectImpl,
    StyledElementImpl,
    LayoutableImpl,
    InteractiveImpl,
    InputElementImpl
);

#[ferroui_base::ferro_override]
impl VisualImpl for NativeControlHost {
    fn render(this: &Self, context: &mut DrawingContext) {
        if this.shows_below_surface.get() {
            let place: Arc<dyn ICustomDrawOperation> =
                Arc::new(NativeViewPlace { bounds: Rect::from_size(this.bounds().size()) });
            context.custom(&place);
        }
    }

    // As upstream, the base implementation is not called.
    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        *this.current_root.borrow_mut() = PresentationSource::from_root_visual(e.root_visual());
        let weak = this.to_ref().downgrade();
        let heard = HeardProperties::of_visual_and_ancestors(
            Some(this.to_ref().upcast()),
            &[
                Visual::bounds_property().as_property(),
                Visual::is_visible_property().as_property(),
                Visual::render_transform_property().as_property(),
                Visual::render_transform_origin_property().as_property(),
            ],
            move |e| {
                if let Some(this) = weak.upgrade() {
                    this.property_changed_handler(e);
                }
            },
        );
        this.property_changed_subscriptions.replace(Some(heard));
        this.subscribe_render_transforms();

        this.update_host();
    }

    // As upstream, the base implementation is not called.
    fn on_detached_from_visual_tree(this: &Self, _e: &VisualTreeAttachmentEventArgs) {
        this.unregister_overlay_slice();
        *this.current_root.borrow_mut() = None;
        drop(this.property_changed_subscriptions.take());
        this.unsubscribe_render_transforms();
        this.update_host();
    }
}

#[ferroui_base::ferro_override]
impl NativeControlHostImpl for NativeControlHost {
    fn create_native_control_core(this: &Self, parent: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformHandle> {
        let Some(current_host) = this.current_host.borrow().clone() else {
            panic!("Operation is not valid due to the current state of the object.");
        };
        current_host.create_default_child(parent)
    }

    fn is_native_control_shown(_this: &Self) -> bool {
        true
    }

    fn destroy_native_control_core(_this: &Self, control: Rc<dyn IPlatformHandle>) {
        if let Some(native_control_host_destroyable_control_handle) =
            control.as_native_control_host_destroyable_control_handle()
        {
            native_control_host_destroyable_control_handle.destroy();
        }
    }
}

#[ferroui_base::ferro_override]
impl ControlImpl for NativeControlHost {
    fn on_create_automation_peer(this: &Self) -> Ref<crate::automation::peers::AutomationPeer> {
        crate::automation::peers::NativeControlHostPeer::new(this).upcast()
    }
}

fn same_host(a: Option<&Rc<dyn INativeControlHostImpl>>, b: Option<&Rc<dyn INativeControlHostImpl>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b)),
        (None, None) => true,
        _ => false,
    }
}

fn same_handle(a: Option<&Rc<dyn IPlatformHandle>>, b: Option<&Rc<dyn IPlatformHandle>>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b)),
        (None, None) => true,
        _ => false,
    }
}

impl NativeControlHost {
    fn static_constructor() {
        Visual::flow_direction_property()
            .changed()
            .add_class_handler::<NativeControlHost>(Self::on_flow_direction_changed)
            .detach();
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            current_root: RefCell::new(None),
            current_host: RefCell::new(None),
            attachment: RefCell::new(None),
            native_control_handle: RefCell::new(None),
            queued_for_destruction: Cell::new(false),
            queued_for_move_resize: Cell::new(false),
            property_changed_subscriptions: RefCell::new(None),
            render_transform_subscriptions: RefCell::new(Vec::new()),
            native_control_handle_changed: HandlerList::new(),
            slice_host_id: NEXT_NATIVE_HOST_SLICE_ID.fetch_add(1, Ordering::Relaxed),
            overlay_mode: Cell::new(NativeOverlayMode::SlicedGpuOverlay),
            registered_coordinator_root: Cell::new(0),
            shows_below_surface: Cell::new(false),
        }
    }

    /// Creates a native control host.
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    /// Returns the overlay slicing strategy used when FerroUI visuals render
    /// above this native control host (#2499).
    pub fn overlay_mode(&self) -> NativeOverlayMode {
        self.overlay_mode.get()
    }

    /// Sets the overlay slicing strategy for this native control host and
    /// propagates it to the active demand-rooted [`OverlayTargetCoordinator`].
    pub fn set_overlay_mode(&self, mode: NativeOverlayMode) {
        if self.overlay_mode.replace(mode) == mode {
            return;
        }
        if let Some(coordinator) = self.overlay_coordinator() {
            coordinator.set_mode(mode);
            self.try_update_native_control_position();
        }
    }

    /// Whether the native control is shown below the main surface of the top level, through the
    /// place the host clears in the scene, so that what is painted after the host shows above it.
    pub(crate) fn shows_below_surface(&self) -> bool {
        self.shows_below_surface.get()
    }

    fn set_shows_below_surface(&self, value: bool) {
        if self.shows_below_surface.replace(value) != value {
            self.invalidate_visual();
        }
        if let Some(regions) = self.native_view_regions() {
            if value {
                regions.add(self);
            } else {
                regions.remove(self);
            }
        }
    }

    fn native_view_regions(&self) -> Option<Rc<NativeViewRegions>> {
        let root_key = self.registered_coordinator_root.get();
        OVERLAY_COORDINATORS.with(|map| map.borrow().get(&root_key).and_then(|overlays| overlays.regions.clone()))
    }

    /// Stable slice identifier assigned to this host instance.
    pub fn slice_host_id(&self) -> u64 {
        self.slice_host_id
    }

    /// Returns the demand-rooted [`OverlayTargetCoordinator`] associated with
    /// this host's active [`PresentationSource`], if attached.
    pub fn overlay_coordinator(&self) -> Option<Rc<OverlayTargetCoordinator>> {
        let root_key = self.registered_coordinator_root.get();
        if root_key == 0 {
            return None;
        }
        OVERLAY_COORDINATORS.with(|map| {
            map.borrow()
                .get(&root_key)
                .filter(|overlays| overlays.source.strong_count() > 0)
                .map(|overlays| overlays.coordinator.clone())
        })
    }

    fn ensure_overlay_coordinator(&self) -> Option<Rc<OverlayTargetCoordinator>> {
        let root = self.current_root.borrow().clone()?;
        let root_key = Rc::as_ptr(&root) as usize;
        let prev_key = self.registered_coordinator_root.replace(root_key);
        if prev_key != 0 && prev_key != root_key {
            self.detach_from_coordinator_key(prev_key);
        }

        // Fast lookup without holding borrow across `platform_impl()` / `try_get`.
        let existing = OVERLAY_COORDINATORS.with(|map| {
            let mut map = map.borrow_mut();
            map.retain(|_, overlays| overlays.source.strong_count() > 0);
            map.get(&root_key).map(|overlays| overlays.coordinator.clone())
        });
        let coordinator = if let Some(coord) = existing {
            coord
        } else {
            let coord = Rc::new(OverlayTargetCoordinator::default());
            let mut regions = None;
            if let Some(platform_impl) = root.platform_impl() {
                let provider: &dyn IOptionalFeatureProvider = &*platform_impl;
                if let Some(overlay_provider) = provider.try_get::<dyn INativeOverlaySurfaceProvider>() {
                    if overlay_provider.draws_over_native_hosts() {
                        regions = Some(NativeViewRegions::new(&root, overlay_provider.clone()));
                    }
                    coord.set_provider(Some(overlay_provider));
                }
            }
            OVERLAY_COORDINATORS.with(|map| {
                map.borrow_mut()
                    .entry(root_key)
                    .or_insert_with(|| TopLevelOverlays { source: Rc::downgrade(&root), coordinator: coord, regions })
                    .coordinator
                    .clone()
            })
        };
        coordinator.set_mode(self.overlay_mode.get());
        Some(coordinator)
    }

    fn detach_from_coordinator_key(&self, root_key: usize) {
        let overlays = OVERLAY_COORDINATORS
            .with(|map| map.borrow().get(&root_key).map(|overlays| (overlays.coordinator.clone(), overlays.regions.clone())));
        if let Some((coord, regions)) = overlays {
            coord.remove_host(self.slice_host_id);
            if let Some(regions) = regions {
                regions.remove(self);
            }
            if coord.hosts().is_empty() {
                let removed = OVERLAY_COORDINATORS.with(|map| {
                    let mut map = map.borrow_mut();
                    let should_remove = map
                        .get(&root_key)
                        .is_some_and(|overlays| Rc::ptr_eq(&overlays.coordinator, &coord) && coord.hosts().is_empty());
                    if should_remove {
                        map.remove(&root_key)
                    } else {
                        None
                    }
                });
                if let Some(removed) = removed {
                    if let Some(regions) = removed.regions {
                        regions.clear();
                    }
                    removed.coordinator.dispose();
                }
            }
        }
    }

    fn unregister_overlay_slice(&self) {
        let root_key = self.registered_coordinator_root.replace(0);
        if root_key == 0 {
            return;
        }
        self.detach_from_coordinator_key(root_key);
    }

    /// The handle of the native control, once it has been created
    /// (internal upstream).
    pub fn native_control_handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        self.native_control_handle.borrow().clone()
    }

    fn set_native_control_handle(&self, value: Option<Rc<dyn IPlatformHandle>>) {
        let changed = !same_handle(self.native_control_handle.borrow().as_ref(), value.as_ref());
        if changed {
            let old = self.native_control_handle.replace(value);
            drop(old);
            let handlers = self.native_control_handle_changed.snapshot();
            for (_, handler) in handlers.iter() {
                handler();
            }
        }
    }

    /// Raised when the handle of the native control changes (internal
    /// upstream).
    ///
    /// Dropping the returned guard removes the handler; [`Subscription::detach`] keeps it for the
    /// life of the host.
    pub fn native_control_handle_changed(&self, handler: impl Fn() + 'static) -> Subscription {
        let token = self.native_control_handle_changed.add(Rc::new(handler));
        let weak = self.to_ref().downgrade();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.native_control_handle_changed.remove(token);
            }
        }))
    }

    fn on_flow_direction_changed(native_control_host: &NativeControlHost, _e: &FerroPropertyChangedEventArgs<'_>) {
        native_control_host.try_update_native_control_position();
    }

    fn property_changed_handler(&self, e: &FerroPropertyChangedEventArgs<'_>) {
        if !e.is_effective_value_change() {
            return;
        }
        if e.property() == Visual::render_transform_property().as_property() {
            // Deviation (DEVIATIONS.md, Native control host): see
            // `subscribe_render_transforms`.
            self.subscribe_render_transforms();
        }
        self.enqueue_for_move_resize();
    }

    /// Subscribes to the changes of the render transforms of the host and
    /// of its visual ancestors, in place of the previous subscriptions.
    ///
    /// Deviation (DEVIATIONS.md, Native control host): upstream
    /// (`NativeControlHost.PropertyChangedHandler`) moves the native control
    /// only when the bounds or the visibility of the host or of an ancestor
    /// change. The position of the native control is the position of the
    /// host in the root, which the render transforms are part of, so a
    /// host whose first arrange falls into a transition that slides its
    /// page in stayed where the first frame of the transition had it. The
    /// host is moved when a render transform of the chain is set, replaced
    /// or removed, and when a mutable one changes in place (an animation);
    /// a host under no transform that changes is not looked at.
    fn subscribe_render_transforms(&self) {
        self.unsubscribe_render_transforms();
        let mut subscriptions = Vec::new();
        let mut visual = Some(self.to_ref().upcast::<Visual>());
        while let Some(current) = visual {
            let render_transform = current.render_transform();
            if let Some(mutable_transform) =
                render_transform.as_ref().and_then(|render_transform| render_transform.as_mutable_transform())
            {
                let weak = self.to_ref().downgrade();
                subscriptions.push(Subscription::new(mutable_transform.changed(Rc::new(move || {
                    if let Some(this) = weak.upgrade() {
                        this.enqueue_for_move_resize();
                    }
                }))));
            }

            visual = current.get_visual_parent();
        }
        *self.render_transform_subscriptions.borrow_mut() = subscriptions;
    }

    fn unsubscribe_render_transforms(&self) {
        drop(self.render_transform_subscriptions.take());
    }

    fn update_host(&self) {
        self.queued_for_move_resize.set(false);
        let current_host = self
            .current_root
            .borrow()
            .as_ref()
            .and_then(|current_root| current_root.platform_impl())
            .and_then(|platform_impl| {
                let provider: &dyn IOptionalFeatureProvider = &*platform_impl;
                provider.try_get::<dyn INativeControlHostImpl>()
            });
        *self.current_host.borrow_mut() = current_host.clone();

        if let Some(current_host) = &current_host {
            // If there is an existing attachment, ensure that we are attached to the proper host or destroy the attachment
            let attachment = self.attachment.borrow().clone();
            if let Some(attachment) = attachment {
                if !same_host(attachment.attached_to().as_ref(), Some(current_host)) {
                    if attachment.is_compatible_with(&**current_host) {
                        attachment.set_attached_to(Some(current_host.clone()));
                    } else {
                        attachment.dispose();
                        *self.attachment.borrow_mut() = None;
                    }
                }
            }

            // If there is no attachment, but the control exists,
            // attempt to attach to the current toplevel or destroy the control if it's incompatible
            // The borrow of the attachment must end before the branch: both
            // arms set the attachment.
            let has_attachment = self.attachment.borrow().is_some();
            let native_control_handle = self.native_control_handle();
            if let (false, Some(native_control_handle)) = (has_attachment, native_control_handle) {
                if current_host.is_compatible_with(&*native_control_handle) {
                    let attachment = current_host.create_new_attachment(native_control_handle);
                    *self.attachment.borrow_mut() = Some(attachment);
                } else {
                    self.destroy_native_control();
                }
            }

            // There is no control handle an no attachment, create both
            if self.native_control_handle().is_none() {
                let weak = self.to_ref().downgrade();
                let attachment = current_host.create_new_attachment_with(Rc::new(move |parent| {
                    let this = weak.upgrade().expect("the native control host is alive while its control is created");
                    let handle = this.create_native_control_core(parent);
                    this.set_native_control_handle(Some(handle.clone()));
                    handle
                }));
                *self.attachment.borrow_mut() = Some(attachment);
            }
        } else {
            // Immediately detach the control from the current toplevel if there is an existing attachment
            let attachment = self.attachment.borrow().clone();
            if let Some(attachment) = attachment {
                attachment.set_attached_to(None);
            }

            // Don't destroy the control immediately, it might be just being reparented to another TopLevel
            if self.native_control_handle().is_some() && !self.queued_for_destruction.get() {
                self.queued_for_destruction.set(true);
                let this = self.to_ref();
                Dispatcher::ui_thread().post_local(move || this.check_destruction(), DispatcherPriority::BACKGROUND);
            }
        }

        let attached_to = self.attachment.borrow().as_ref().and_then(|attachment| attachment.attached_to());
        if !same_host(attached_to.as_ref(), current_host.as_ref()) {
            return;
        }

        self.try_update_native_control_position();
    }

    fn get_absolute_bounds(&self) -> Option<Rect> {
        let current_root = self.current_root.borrow().clone();
        debug_assert!(current_root.is_some());

        let bounds = self.bounds();
        // Native window is not rendered by the framework
        let root_visual = current_root.and_then(|current_root| current_root.root_visual());
        let transform_to_visual = root_visual.and_then(|root_visual| self.transform_to_visual(&root_visual))?;
        let mut transformed_rect =
            Rect::from_position_size(Point::default(), bounds.size()).transform_to_aabb(transform_to_visual);
        // Transformed rect should be pixel-rounded if layout rounding is enabled.
        // This is important for native controls to align correctly with the visual tree.
        if self.use_layout_rounding() {
            let scale = LayoutHelper::get_layout_scale(self);
            let left = LayoutHelper::round_layout_value(transformed_rect.x, scale);
            let top = LayoutHelper::round_layout_value(transformed_rect.y, scale);
            let right = LayoutHelper::round_layout_value(transformed_rect.right(), scale);
            let bottom = LayoutHelper::round_layout_value(transformed_rect.bottom(), scale);
            transformed_rect = Rect::from_points(Point::new(left, top), Point::new(right, bottom));
        }

        Some(transformed_rect)
    }

    fn enqueue_for_move_resize(&self) {
        if self.queued_for_move_resize.get() {
            return;
        }
        self.queued_for_move_resize.set(true);
        let this = self.to_ref();
        Dispatcher::ui_thread().post_local(move || this.update_host(), DispatcherPriority::AFTER_RENDER);
    }

    /// Moves the native control to the bounds of the host, or hides it
    /// when the host is not visible. Returns `false` when there is no
    /// native control host or the host has no size yet.
    pub fn try_update_native_control_position(&self) -> bool {
        if self.current_host.borrow().is_none() {
            return false;
        }

        let bounds = self.get_absolute_bounds();
        let attachment = self.attachment.borrow().clone();

        match bounds {
            Some(bounds) if self.is_effectively_visible() && self.is_native_control_shown() => {
                if bounds.width == 0.0 && bounds.height == 0.0 {
                    return false;
                }
                let coordinator = self.ensure_overlay_coordinator();
                let below =
                    self.overlay_mode.get() == NativeOverlayMode::SlicedGpuOverlay && self.native_view_regions().is_some();
                if let Some(attachment) = attachment {
                    attachment.set_below_surface(below);
                    attachment.show_in_bounds(bounds);
                }
                self.set_shows_below_surface(below);
                if let Some(coordinator) = coordinator {
                    let scale = LayoutHelper::get_layout_scale(self);
                    let left = (bounds.x * scale).floor() as i32;
                    let top = (bounds.y * scale).floor() as i32;
                    let right = ((bounds.x + bounds.width) * scale).ceil() as i32;
                    let bottom = ((bounds.y + bounds.height) * scale).ceil() as i32;
                    let px = PixelRect::new(
                        left,
                        top,
                        right.saturating_sub(left).max(1),
                        bottom.saturating_sub(top).max(1),
                    );
                    let ordered_z = (i64::from(self.z_index()) - i64::from(i32::MIN)) as u32;
                    coordinator.upsert_host(NativeHostSliceEntry {
                        host_id: self.slice_host_id,
                        bounds: px,
                        z_order: ordered_z,
                        visible: true,
                    });
                }
            }
            _ => {
                if let Some(attachment) = attachment {
                    attachment.hide_with_size(self.bounds().size());
                }
                self.set_shows_below_surface(false);
                if let Some(coordinator) = self.overlay_coordinator() {
                    let ordered_z = (i64::from(self.z_index()) - i64::from(i32::MIN)) as u32;
                    coordinator.upsert_host(NativeHostSliceEntry {
                        host_id: self.slice_host_id,
                        bounds: PixelRect::default(),
                        z_order: ordered_z,
                        visible: false,
                    });
                }
            }
        }
        true
    }

    fn check_destruction(&self) {
        self.queued_for_destruction.set(false);
        if self.current_root.borrow().is_none() {
            self.destroy_native_control();
        }
    }

    fn destroy_native_control(&self) {
        if let Some(native_control_handle) = self.native_control_handle() {
            let attachment = self.attachment.borrow_mut().take();
            if let Some(attachment) = attachment {
                attachment.dispose();
            }

            self.destroy_native_control_core(native_control_handle);
            self.set_native_control_handle(None);
        }
    }
}

impl Drop for NativeControlHost {
    fn drop(&mut self) {
        self.unregister_overlay_slice();
    }
}
