use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, ferro_properties,
    input::InputElementImpl,
    instantiate,
    interactivity::InteractiveImpl,
    layout::LayoutableImpl,
    media::{RectangleGeometry, Stretch},
    rendering::composition::{frames::*, *},
    rendering::scene3d::{register_frame_provider, IScene3DFrameProvider, Scene3DFrameSlot},
    reactive::{Disposable, Subscription},
    threading::Dispatcher,
    FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs, Matrix,
    Rect, Ref, Size, StyledElementImpl, StyledProperty, Vector, Visual, VisualImpl, VisualImplExt,
    VisualTreeAttachmentEventArgs,
};
use ferroui_controls::{Control, ControlImpl};
use ferroui_media::{MediaError, MediaErrorKind, MediaEvent};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

pub struct ImportedTextureFrame {
    pub image: Rc<dyn ICompositionImportedGpuImage>,
    pub producer_ready: GpuCompletion,
}
pub trait TextureFrameImporter {
    fn import(
        &self,
        interop: &dyn ICompositionGpuInterop,
        frame: &FrameLease,
    ) -> Result<ImportedTextureFrame, MediaError>;
}
/// The frames of a presenter for a 3D material whose `VisualBrush` paints with it (#608, step
/// D7). The slot is filled only once something asks for it.
struct PresenterFrames {
    owner: RefCell<Option<ferroui_base::WeakRef<TexturePresenter>>>,
    slot: Arc<Scene3DFrameSlot>,
    followed: Cell<bool>,
    changed: MediaEvent<()>,
}
impl IScene3DFrameProvider for PresenterFrames {
    fn frame_slot(&self) -> Arc<Scene3DFrameSlot> {
        if !self.followed.replace(true) {
            // Asked while a scene is drawn: the frame shown now is imported after that.
            let owner = self.owner.borrow().clone();
            Dispatcher::ui_thread().spawn_local(async move {
                if let Some(view) = owner.and_then(|weak| weak.upgrade()) {
                    view.publish_to_slot();
                }
            });
        }
        self.slot.clone()
    }
    fn subscribe_frames(&self, handler: Rc<dyn Fn()>) -> Subscription {
        let subscription = RefCell::new(Some(self.changed.subscribe(move |_| handler())));
        Subscription::new(Disposable::create(move || {
            subscription.borrow_mut().take();
        }))
    }
}
#[repr(C)]
pub struct TexturePresenter {
    base: Control,
    frames: Rc<PresenterFrames>,
    source: RefCell<Option<Arc<FrameMailbox>>>,
    importer: RefCell<Option<Rc<dyn TextureFrameImporter>>>,
    interop: RefCell<Option<Rc<dyn ICompositionGpuInterop>>>,
    surface: RefCell<Option<CompositionDrawingSurface>>,
    visual: RefCell<Option<CompositionSurfaceVisual>>,
    generation: Cell<u64>,
    in_flight: Cell<u8>,
    current: RefCell<Option<FrameMetadata>>,
    /// Whether a frame was presented (`frame_presented`) since the last clear:
    /// `current` is the frame that was submitted, which may not be shown yet.
    shown: Cell<bool>,
    last_error: RefCell<Option<MediaError>>,
    errors: MediaEvent<MediaError>,
    presented: MediaEvent<FrameMetadata>,
    cleared: MediaEvent<()>,
}
ferro_class!(TexturePresenter:Control);
ferro_class_info!(TexturePresenter {
    new: TexturePresenter::new
});
ferro_impl_classes!(TexturePresenter:LayoutableImpl,StyledElementImpl,InteractiveImpl,InputElementImpl,ControlImpl);
#[ferroui_base::ferro_override]
impl FerroObjectImpl for TexturePresenter {
    fn constructed(this: &Self) {
        Self::parent_constructed(this);
        this.set_clip_to_bounds(true);
        *this.frames.owner.borrow_mut() = Some(this.to_ref().downgrade());
        let provider: Rc<dyn IScene3DFrameProvider> = this.frames.clone();
        register_frame_provider(&this.to_ref().upcast::<Visual>(), &provider);
    }
    fn on_property_changed(this: &Self, args: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, args);
        if args.property() == Visual::bounds_property().as_property()
            || args.property() == Self::stretch_property().as_property()
        {
            this.layout_frame();
        }
    }
}
ferro_properties! {impl TexturePresenter {
    pub fn stretch_property()->StyledProperty<Stretch> {FerroProperty::register::<Self,_>("Stretch",Stretch::Uniform)}
}}
#[ferroui_base::ferro_override]
impl VisualImpl for TexturePresenter {
    fn on_attached_to_visual_tree(this: &Self, args: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, args);
        this.attach();
    }
    fn on_detached_from_visual_tree(this: &Self, args: &VisualTreeAttachmentEventArgs) {
        this.release();
        Self::parent_on_detached_from_visual_tree(this, args);
    }
}
impl TexturePresenter {
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            frames: Rc::new(PresenterFrames {
                owner: RefCell::new(None),
                slot: Scene3DFrameSlot::new(),
                followed: Cell::new(false),
                changed: MediaEvent::default(),
            }),
            source: RefCell::new(None),
            importer: RefCell::new(None),
            interop: RefCell::new(None),
            surface: RefCell::new(None),
            visual: RefCell::new(None),
            generation: Cell::new(0),
            in_flight: Cell::new(0),
            current: RefCell::new(None),
            shown: Cell::new(false),
            last_error: RefCell::new(None),
            errors: MediaEvent::default(),
            presented: MediaEvent::default(),
            cleared: MediaEvent::default(),
        }
    }
    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }
    pub fn stretch(&self) -> Stretch {
        self.get_value(Self::stretch_property())
    }
    pub fn set_stretch(&self, value: Stretch) {
        self.set_value(Self::stretch_property(), value);
    }
    pub fn errors(&self) -> &MediaEvent<MediaError> {
        &self.errors
    }
    /// Raised after the compositor accepts a current shared frame. This is a
    /// presentation-state notification, not a GPU-completion fence.
    pub fn frame_presented(&self) -> &MediaEvent<FrameMetadata> {
        &self.presented
    }
    /// Raised when presentation is reset or the current frame is removed.
    pub fn frame_cleared(&self) -> &MediaEvent<()> {
        &self.cleared
    }
    /// Metadata for the currently presented frame, with no pixel storage.
    pub fn presented_frame(&self) -> Option<std::cell::Ref<'_, FrameMetadata>> {
        std::cell::Ref::filter_map(self.current.borrow(), Option::as_ref).ok()
    }
    pub fn last_error(&self) -> Option<MediaError> {
        self.last_error.borrow().clone()
    }
    pub fn set_frame_source(
        &self,
        source: Option<Arc<FrameMailbox>>,
        importer: Option<Rc<dyn TextureFrameImporter>>,
    ) {
        self.release();
        self.last_error.borrow_mut().take();
        *self.source.borrow_mut() = source;
        *self.importer.borrow_mut() = importer;
        if self.is_attached_to_visual_tree() {
            self.attach();
        }
    }
    fn error(&self, error: MediaError) {
        *self.last_error.borrow_mut() = Some(error.clone());
        self.errors.emit(&error);
    }
    fn attach(&self) {
        if self.source.borrow().is_none() || self.interop.borrow().is_some() {
            return;
        }
        let Some(element) = ElementComposition::get_element_visual(&self.to_ref()) else {
            return;
        };
        let compositor = element.compositor().clone();
        let generation = self.generation.get();
        let weak = self.to_ref().downgrade();
        Dispatcher::ui_thread().spawn_local(async move {
            let interop = compositor.try_get_composition_gpu_interop().await;
            let Some(view) = weak
                .upgrade()
                .filter(|v| v.generation.get() == generation && v.is_attached_to_visual_tree())
            else {
                return;
            };
            let Some(interop) = interop else {
                view.error(MediaError::new(
                    MediaErrorKind::Unsupported,
                    "Renderer has no shared texture importer",
                ));
                return;
            };
            let surface = compositor.create_drawing_surface();
            let visual = compositor.create_surface_visual();
            visual.set_surface(Some((*surface).clone()));
            ElementComposition::set_element_child_visual(&view, Some((*visual).clone()));
            *view.surface.borrow_mut() = Some(surface);
            *view.visual.borrow_mut() = Some(visual);
            *view.interop.borrow_mut() = Some(interop);
            view.present_latest();
        });
    }
    /// Retire presentation on context loss while retaining the selected source.
    /// A fresh provider/importer must be attached after the renderer recreates it.
    pub fn invalidate_device(&self) {
        self.release();
    }
    fn release(&self) {
        self.generation.set(
            self.generation
                .get()
                .checked_add(1)
                .expect("presenter generation exhausted"),
        );
        self.current.borrow_mut().take();
        self.shown.set(false);
        self.interop.borrow_mut().take();
        self.in_flight.set(0);
        ElementComposition::set_element_child_visual(&self.to_ref(), None);
        if let Some(visual) = self.visual.borrow_mut().take() {
            visual.set_surface(None);
            visual.dispose();
        }
        if let Some(surface) = self.surface.borrow_mut().take() {
            if self.frames.followed.get() {
                surface.clear_frame_slot_async(self.frames.slot.clone());
            }
            surface.dispose();
        }
        self.cleared.emit(&());
    }
    /// Called on a source frame/invalidation opportunity; unchanged paused
    /// frames do not submit another import or render job.
    pub fn present_latest(&self) {
        // A UI acknowledgement can take another render interval. Keep two
        // immutable updates in flight so it does not serialize video delivery;
        // the shared frame budget still bounds producer/GPU storage.
        if self.in_flight.get() >= 2 {
            return;
        }
        let frame = self.source.borrow().as_ref().and_then(|s| s.latest());
        let Some(frame) = frame else {
            let had_frame = self.current.borrow_mut().take().is_some();
            if had_frame {
                if let Some(surface) = self.surface.borrow().clone() {
                    surface.clear_async();
                    if self.frames.followed.get() {
                        surface.clear_frame_slot_async(self.frames.slot.clone());
                    }
                }
                // A frame that was submitted and never presented is not cleared.
                if self.shown.replace(false) {
                    self.cleared.emit(&());
                }
            }
            return;
        };
        if self.current.borrow().as_ref().is_some_and(|m| m.identity == frame.metadata().identity) {
            return;
        }
        let (Some(interop), Some(surface), Some(importer)) = (
            self.interop.borrow().clone(),
            self.surface.borrow().clone(),
            self.importer.borrow().clone(),
        ) else {
            return;
        };
        if interop.is_lost() {
            self.release();
            self.error(MediaError::new(
                MediaErrorKind::DeviceLost,
                "Graphics device was lost",
            ));
            return;
        }
        let imported = match importer.import(&*interop, &frame) {
            Ok(imported) => imported,
            Err(error) => {
                self.release();
                self.error(error);
                return;
            }
        };
        let metadata = frame.metadata().clone();
        let validity = frame.clone();
        // A 3D material follows this presenter: the same frame in its slot, acquired once.
        let for_slot = self.frames.followed.get().then(|| (frame.clone(), imported.producer_ready.clone()));
        let task =
            surface.update_shared_frame_async(&*imported.image, frame, imported.producer_ready);
        if let Some((frame, ready)) = for_slot {
            let filled = surface.update_frame_slot_async(&*imported.image, frame, ready, self.frames.slot.clone());
            let frames = self.frames.clone();
            filled.on_completed(move || frames.changed.emit(&()));
        }
        // Import, update and disposal are ordered render-thread jobs. Retire the
        // temporary import in that same batch; the acquired bitmap/GPU read
        // owns its lease independently. Waiting for the UI completion callback
        // adds a whole round trip and can exhaust the bounded frame budget.
        imported.image.dispose_async();
        let complete = task.clone();
        let weak = self.to_ref().downgrade();
        let generation = self.generation.get();
        // Publish geometry with the matching update batch. Reuse unchanged
        // geometry instead of rebuilding the visual's clip on every frame.
        let relayout = self.current.borrow().as_ref().is_none_or(|old| {
            old.width != metadata.width || old.height != metadata.height
                || old.visible != metadata.visible || old.rotation != metadata.rotation
                || old.mirrored != metadata.mirrored
        });
        *self.current.borrow_mut() = Some(metadata.clone());
        if relayout { self.layout_frame(); }
        self.in_flight.set(self.in_flight.get() + 1);
        task.on_completed(move || {
            let Some(view) = weak.upgrade().filter(|v| v.generation.get() == generation) else {
                return;
            };
            view.in_flight.set(view.in_flight.get().saturating_sub(1));
            if !validity.is_current() {
                view.present_latest();
                return;
            }
            if let Some(error) = complete.exception() {
                view.release();
                view.error(MediaError::new(
                    MediaErrorKind::Unsupported,
                    error.to_string(),
                ));
            } else {
                view.last_error.borrow_mut().take();
                view.shown.set(true);
                view.presented.emit(&metadata);
                // Pick up a newer mailbox frame when a bounded update slot opens.
                view.present_latest();
            }
        });
    }
    /// Puts the frame shown now into the slot, for a 3D material that has just asked for it.
    fn publish_to_slot(&self) {
        let frame = self.source.borrow().as_ref().and_then(|source| source.latest());
        let interop = self.interop.borrow().clone();
        let surface = self.surface.borrow().clone();
        let importer = self.importer.borrow().clone();
        let (Some(frame), Some(interop), Some(surface), Some(importer)) = (frame, interop, surface, importer) else {
            return;
        };
        if interop.is_lost() {
            return;
        }
        // A failure here is reported by the presentation of the same frame.
        let Ok(imported) = importer.import(&*interop, &frame) else {
            return;
        };
        let filled =
            surface.update_frame_slot_async(&*imported.image, frame, imported.producer_ready, self.frames.slot.clone());
        imported.image.dispose_async();
        let frames = self.frames.clone();
        filled.on_completed(move || frames.changed.emit(&()));
    }
    fn layout_frame(&self) {
        let Some(visual) = self.visual.borrow().clone() else {
            return;
        };
        let current = self.current.borrow();
        let Some(frame) = current.as_ref() else {
            return;
        };
        if let Some(layout) = frame_layout(frame, self.bounds().size(), self.stretch()) {
            visual.set_size(Vector::new(frame.width as f64, frame.height as f64));
            visual.set_transform_matrix(layout.transform);
            let clip = RectangleGeometry::new();
            clip.set_rect(Rect::new(
                frame.visible.x as f64,
                frame.visible.y as f64,
                frame.visible.width as f64,
                frame.visible.height as f64,
            ));
            visual.set_clip(clip.platform_impl());
        } else {
            visual.set_size(Vector::ZERO);
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct FrameLayout {
    pub content: Rect,
    pub transform: Matrix,
}
/// One affine mapping shared by texture sampling and QR overlays. Crop-to-fill
/// content may extend outside the viewport; clipping never replaces this rect.
pub fn frame_layout(frame: &FrameMetadata, bounds: Size, stretch: Stretch) -> Option<FrameLayout> {
    if !bounds.width.is_finite()
        || !bounds.height.is_finite()
        || bounds.width <= 0.
        || bounds.height <= 0.
    {
        return None;
    }
    let r = frame.visible;
    if r.width == 0 || r.height == 0 {
        return None;
    }
    let rotated = matches!(
        frame.rotation,
        FrameRotation::Clockwise90 | FrameRotation::Clockwise270
    );
    let (w, h) = if rotated {
        (r.height as f64, r.width as f64)
    } else {
        (r.width as f64, r.height as f64)
    };
    let (sx, sy) = match stretch {
        Stretch::None => (1., 1.),
        Stretch::Fill => (bounds.width / w, bounds.height / h),
        Stretch::Uniform => {
            let s = (bounds.width / w).min(bounds.height / h);
            (s, s)
        }
        Stretch::UniformToFill => {
            let s = (bounds.width / w).max(bounds.height / h);
            (s, s)
        }
    };
    let content = Rect::new(
        (bounds.width - w * sx) / 2.,
        (bounds.height - h * sy) / 2.,
        w * sx,
        h * sy,
    );
    let map = |x: f64, y: f64| {
        let (u, v) = frame
            .orient(
                (x - r.x as f64) / r.width as f64,
                (y - r.y as f64) / r.height as f64,
            )
            .unwrap();
        (
            content.x + u * content.width,
            content.y + v * content.height,
        )
    };
    let a = map(0., 0.);
    let b = map(1., 0.);
    let c = map(0., 1.);
    Some(FrameLayout {
        content,
        transform: Matrix::new(b.0 - a.0, b.1 - a.1, c.0 - a.0, c.1 - a.1, a.0, a.1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::platform::*;
    use ferroui_base::media::imaging::BitmapEncoderOptions;
    use ferroui_base::{PixelSize, Vector};
    use ferroui_controls::testing::{CompositorTestServices, TestServices};
    use std::any::Any;

    struct LeaseBitmap(FrameLease);
    impl IBitmapImpl for LeaseBitmap {
        fn dpi(&self) -> Vector { Vector::new(96., 96.) }
        fn pixel_size(&self) -> PixelSize { PixelSize::new(self.0.metadata().width as i32, self.0.metadata().height as i32) }
        fn version(&self) -> i32 { 1 }
        fn save(&self, _: &mut dyn std::io::Write, _: &BitmapEncoderOptions) -> std::io::Result<()> { unreachable!() }
        fn dispose(&self) {}
        fn as_any(&self) -> &dyn Any { self }
    }
    struct Imported;
    impl IPlatformRenderInterfaceImportedObject for Imported { fn dispose(&self) {} }
    impl IPlatformRenderInterfaceImportedImage for Imported {
        fn acquire_shared_bitmap(&self, frame: FrameLease) -> Result<Arc<SharedBitmapImpl>, FrameError> { Ok(Arc::new(LeaseBitmap(frame))) }
        fn snapshot_with_keyed_mutex(&self, _: u32, _: u32) -> Arc<SharedBitmapImpl> { unreachable!() }
        fn snapshot_with_semaphores(&self, _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>, _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>) -> Arc<SharedBitmapImpl> { unreachable!() }
        fn snapshot_with_timeline_semaphores(&self, _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>, _: u64, _: &Rc<dyn IPlatformRenderInterfaceImportedSemaphore>, _: u64) -> Arc<SharedBitmapImpl> { unreachable!() }
        fn snapshot_with_automatic_sync(&self) -> Arc<SharedBitmapImpl> { unreachable!() }
    }
    struct Feature;
    impl IExternalObjectsRenderInterfaceContextFeature for Feature {
        fn supported_image_handle_types(&self) -> Vec<String> { vec!["Fake".into()] }
        fn supported_semaphore_types(&self) -> Vec<String> { vec![] }
        fn import_image(&self, _: Rc<dyn IPlatformHandle>, _: PlatformGraphicsExternalImageProperties) -> Rc<dyn IPlatformRenderInterfaceImportedImage> { Rc::new(Imported) }
        fn import_shared_image(&self, _: Arc<dyn ICompositionImportableSharedGpuContextImage>) -> Rc<dyn IPlatformRenderInterfaceImportedImage> { unreachable!() }
        fn import_semaphore(&self, _: Rc<dyn IPlatformHandle>) -> Rc<dyn IPlatformRenderInterfaceImportedSemaphore> { unreachable!() }
        fn get_synchronization_capabilities(&self, _: &str) -> CompositionGpuImportedImageSynchronizationCapabilities { CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC }
        fn device_uuid(&self) -> Option<Vec<u8>> { None }
        fn device_luid(&self) -> Option<Vec<u8>> { None }
    }
    struct Importer(Cell<usize>);
    impl TextureFrameImporter for Importer {
        fn import(&self, interop: &dyn ICompositionGpuInterop, _: &FrameLease) -> Result<ImportedTextureFrame, MediaError> {
            self.0.set(self.0.get() + 1);
            let image = interop.import_image(Rc::new(PlatformHandle::new(1, Some("Fake"))), PlatformGraphicsExternalImageProperties { width: 400, height: 200, ..Default::default() });
            let producer_ready = GpuCompletion::new();
            producer_ready.complete();
            Ok(ImportedTextureFrame { image, producer_ready })
        }
    }

    #[test]
    fn two_frames_can_be_queued_before_acknowledgement_and_the_latest_waits_within_the_bound() {
        let services = CompositorTestServices::start(TestServices::styled_window());
        let compositor = services.compositor();
        let interop = CompositionInterop::new(compositor, Rc::new(Feature));
        let view = TexturePresenter::new();
        let source = Arc::new(FrameMailbox::new(1, 1));
        let budget = FrameBudget::new(Default::default());
        let importer = Rc::new(Importer(Cell::new(0)));
        view.set_frame_source(Some(source.clone()), Some(importer.clone()));
        *view.interop.borrow_mut() = Some(interop);
        *view.surface.borrow_mut() = Some(compositor.create_drawing_surface());
        for sequence in 1..=3 {
            let mut m = metadata();
            m.identity.sequence = sequence;
            source.publish(budget.lease(m, ()).unwrap()).unwrap();
            view.present_latest();
            view.present_latest(); // The pending identity must not be imported twice.
            assert_eq!(importer.0.get(), sequence.min(2) as usize);
        }
        assert_eq!(view.in_flight.get(), 2);
        assert_eq!(view.current.borrow().as_ref().unwrap().identity.sequence, 2);
        assert!(budget.usage().frames <= 3);
        services.run_jobs();
        assert_eq!(importer.0.get(), 3, "the latest queued mailbox frame must use an opened slot");
        services.run_jobs();
        assert_eq!(view.in_flight.get(), 0);
        assert_eq!(view.current.borrow().as_ref().unwrap().identity.sequence, 3);
        view.set_frame_source(None, None);
        drop(source);
        services.run_jobs();
        assert_eq!(budget.usage().frames, 0);
    }
    fn metadata() -> FrameMetadata {
        FrameMetadata {
            identity: FrameIdentity {
                source: 1,
                generation: 1,
                sequence: 1,
            },
            width: 400,
            height: 200,
            visible: FrameRegion {
                x: 100,
                y: 50,
                width: 200,
                height: 100,
            },
            format: FrameFormat::Bgra8,
            color: FrameColor::Srgb,
            alpha: FrameAlpha::Opaque,
            rotation: FrameRotation::None,
            mirrored: false,
            top_left_origin: true,
            timestamp: std::time::Duration::ZERO,
            device: None,
            device_generation: 1,
            planes: vec![FramePlane {
                offset: 0,
                stride: 1600,
                length: 320000,
            }],
            retained_bytes: 320000,
        }
    }
    /// #608 D7: a presenter puts its frames into the slot once a 3D material has asked for it,
    /// and tells the material of each.
    #[test]
    fn a_followed_presenter_fills_its_slot_and_reports_each_frame() {
        use ferroui_base::rendering::scene3d::find_frame_provider;
        let services = CompositorTestServices::start(TestServices::styled_window());
        let compositor = services.compositor();
        let interop = CompositionInterop::new(compositor, Rc::new(Feature));
        let view = TexturePresenter::new();
        let source = Arc::new(FrameMailbox::new(1, 1));
        let budget = FrameBudget::new(Default::default());
        let importer = Rc::new(Importer(Cell::new(0)));
        view.set_frame_source(Some(source.clone()), Some(importer.clone()));
        *view.interop.borrow_mut() = Some(interop);
        *view.surface.borrow_mut() = Some(compositor.create_drawing_surface());

        // Not followed: no slot job.
        source.publish(budget.lease(metadata(), ()).unwrap()).unwrap();
        view.present_latest();
        services.run_jobs();
        assert!(view.frames.slot.current().is_none());

        let visual: Ref<Visual> = view.clone().upcast();
        let provider = find_frame_provider(&visual).expect("the presenter gives its frames");
        let heard = Rc::new(Cell::new(0));
        let count = heard.clone();
        let _guard = provider.subscribe_frames(Rc::new(move || count.set(count.get() + 1)));
        let slot = provider.frame_slot();
        // The frame shown now is put into the slot once the UI thread runs again.
        view.publish_to_slot();
        services.run_jobs();
        assert_eq!(1, slot.current().expect("the frame shown").1.identity.sequence);
        assert!(heard.get() >= 1);

        let mut next = metadata();
        next.identity.sequence = 2;
        source.publish(budget.lease(next, ()).unwrap()).unwrap();
        view.present_latest();
        services.run_jobs();
        services.run_jobs();
        assert_eq!(2, slot.current().expect("the next frame").1.identity.sequence);

        view.set_frame_source(None, None);
        services.run_jobs();
        assert!(slot.current().is_none(), "the frame is given back with the source");
    }
    #[test]
    fn crop_to_fill_preserves_content_beyond_the_viewport_and_maps_true_corners() {
        let frame = metadata();
        let layout = frame_layout(&frame, Size::new(200., 200.), Stretch::UniformToFill).unwrap();
        assert_eq!(layout.content, Rect::new(-100., 0., 400., 200.));
        let mapped = ferroui_base::Point::new(100., 50.) * layout.transform;
        assert!((mapped.x + 100.).abs() < 1e-10 && mapped.y.abs() < 1e-10);
    }
    #[test]
    fn quarter_rotation_mirror_and_zero_size_are_not_applied_twice() {
        let mut frame = metadata();
        frame.rotation = FrameRotation::Clockwise90;
        frame.mirrored = true;
        let layout = frame_layout(&frame, Size::new(100., 200.), Stretch::Uniform).unwrap();
        let first = ferroui_base::Point::new(100., 50.) * layout.transform;
        let second = ferroui_base::Point::new(300., 150.) * layout.transform;
        assert!(first.x.abs() < 1e-10 && first.y.abs() < 1e-10);
        assert!((second.x - 100.).abs() < 1e-10 && (second.y - 200.).abs() < 1e-10);
        assert!(frame_layout(&frame, Size::new(0., 200.), Stretch::Uniform).is_none());
    }
}
