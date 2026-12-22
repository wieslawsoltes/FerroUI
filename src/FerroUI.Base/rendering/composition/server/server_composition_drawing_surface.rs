use super::{IServerCompositionSurface, IServerObject, ServerCompositor, ServerCompositionSurfaceChanged};
use crate::platform::{IPlatformRenderInterfaceContext, PlatformGraphicsContextLostError};
use crate::rendering::composition::{IServerGpuImportedObject, ServerImportedGpuImage, ServerImportedGpuSemaphore};
use crate::utilities::{RefCountable, RefCounted, WeakRefCounted};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::rc::{Rc, Weak};

/// The error of an update that cannot proceed (`InvalidOperationException`).
#[derive(Clone, Debug)]
pub struct DrawingSurfaceUpdateError(&'static str);

impl std::fmt::Display for DrawingSurfaceUpdateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for DrawingSurfaceUpdateError {}

type UpdateResult = Result<(), crate::rendering::composition::ServerJobError>;

fn context_lost() -> crate::rendering::composition::ServerJobError {
    Arc::new(PlatformGraphicsContextLostError)
}

/// A frame acquired on the render thread: what names it, and its bitmap for as long as something
/// shows it.
struct AcquiredFrame {
    identity: crate::rendering::composition::frames::FrameIdentity,
    device_generation: u64,
    context: *const (),
    bitmap: WeakRefCounted<crate::platform::SharedBitmapImpl>,
}

crate::ferro_thread_local! {
    /// The frames on screen, so that a frame shown flat and on a 3D material is acquired, and
    /// converted, once (#608, step D7).
    static ACQUIRED_FRAMES: RefCell<Vec<AcquiredFrame>> = const { RefCell::new(Vec::new()) };
}

/// The bitmap of `frame` on the context of `image`: the one acquired for that frame while
/// something still shows it, otherwise a new one.
fn acquire_frame(
    image: &ServerImportedGpuImage,
    frame: crate::rendering::composition::frames::FrameLease,
) -> Result<RefCounted<crate::platform::SharedBitmapImpl>, crate::rendering::composition::frames::FrameError> {
    let identity = frame.metadata().identity;
    let device_generation = frame.metadata().device_generation;
    let context = Rc::as_ptr(image.context()) as *const ();
    let held = ACQUIRED_FRAMES.with(|frames| {
        let mut frames = frames.borrow_mut();
        frames.retain(|acquired| acquired.bitmap.is_alive());
        frames
            .iter()
            .find(|acquired| {
                acquired.identity == identity
                    && acquired.device_generation == device_generation
                    && std::ptr::eq(acquired.context, context)
            })
            .and_then(|acquired| acquired.bitmap.upgrade())
    });
    if let Some(bitmap) = held {
        return Ok(bitmap);
    }
    let bitmap = image.image().acquire_shared_bitmap(frame)?;
    let item = bitmap.clone();
    let counted = RefCountable::create(bitmap, move || item.dispose());
    let weak = counted.downgrade();
    ACQUIRED_FRAMES.with(|frames| {
        frames.borrow_mut().push(AcquiredFrame { identity, device_generation, context, bitmap: weak });
    });
    Ok(counted)
}

/// The server-side counterpart of a
/// [`CompositionDrawingSurface`](crate::rendering::composition::CompositionDrawingSurface):
/// a surface whose content is a snapshot of an imported GPU image.
pub struct ServerCompositionDrawingSurface {
    compositor: Weak<ServerCompositor>,
    bitmap: RefCell<Option<RefCounted<crate::platform::SharedBitmapImpl>>>,
    created_with_context: RefCell<Option<Rc<dyn IPlatformRenderInterfaceContext>>>,
    disposed: Cell<bool>,
    changed: ServerCompositionSurfaceChanged,
}

impl ServerCompositionDrawingSurface {
    pub fn new(compositor: &Rc<ServerCompositor>) -> Rc<ServerCompositionDrawingSurface> {
        Rc::new(ServerCompositionDrawingSurface {
            compositor: Rc::downgrade(compositor),
            bitmap: RefCell::new(None),
            created_with_context: RefCell::new(None),
            disposed: Cell::new(false),
            changed: ServerCompositionSurfaceChanged::new(),
        })
    }

    fn compositor(&self) -> Rc<ServerCompositor> {
        self.compositor.upgrade().expect("the compositor of a server object is alive while the object is used")
    }

    fn current_context(&self) -> Rc<dyn IPlatformRenderInterfaceContext> {
        self.compositor().render_interface().value()
    }

    /// The counted reference to the content of the surface.
    pub fn bitmap_ref(&self) -> Option<RefCounted<crate::platform::SharedBitmapImpl>> {
        // Failsafe to avoid consuming an image imported with a different context
        let current = self.current_context();
        let same = self
            .created_with_context
            .borrow()
            .as_ref()
            .is_some_and(|context| std::ptr::addr_eq(Rc::as_ptr(context), Rc::as_ptr(&current)));
        if !same {
            return None;
        }
        self.bitmap.borrow().as_ref().map(|bitmap| bitmap.clone_ref())
    }

    fn perform_sanity_checks(&self, image: &ServerImportedGpuImage) -> UpdateResult {
        // Failsafe to avoid consuming an image imported with a different context
        if !image.is_usable(&self.compositor()) {
            return Err(context_lost());
        }

        match image.base().import_result() {
            // This should never happen, but check for it anyway to avoid a deadlock
            None => Err(std::sync::Arc::new(DrawingSurfaceUpdateError("The import operation is not completed yet"))),
            // Rethrow the import here exception
            Some(Err(error)) => Err(error),
            Some(Ok(())) => Ok(()),
        }
    }

    fn update(&self, new_image: std::sync::Arc<crate::platform::SharedBitmapImpl>, context: Rc<dyn IPlatformRenderInterfaceContext>) {
        if self.disposed.get() {
            // Batches are processed with disposals before server jobs, so an update job
            // can be processed after this surface was disposed in the same batch.
            // Dispose the snapshot here on the render thread (context is current)
            // instead of orphaning it.
            new_image.dispose();
            return;
        }
        if let Some(bitmap) = self.bitmap.borrow_mut().take() {
            bitmap.dispose();
        }
        let item = new_image.clone();
        *self.bitmap.borrow_mut() = Some(RefCountable::create(new_image, move || item.dispose()));
        *self.created_with_context.borrow_mut() = Some(context);
        self.changed.invoke();
    }

    /// [`update`](Self::update) with a counted reference another holder may share: the bitmap
    /// is disposed when the last reference goes.
    fn update_counted(
        &self,
        new_image: RefCounted<crate::platform::SharedBitmapImpl>,
        context: Rc<dyn IPlatformRenderInterfaceContext>,
    ) {
        if self.disposed.get() {
            new_image.dispose();
            return;
        }
        if let Some(bitmap) = self.bitmap.borrow_mut().take() {
            bitmap.dispose();
        }
        *self.bitmap.borrow_mut() = Some(new_image);
        *self.created_with_context.borrow_mut() = Some(context);
        self.changed.invoke();
    }

    /// Runs `f` with the graphics context current.
    fn with_current_context(&self, f: impl FnOnce() -> UpdateResult) -> UpdateResult {
        let current = self.compositor().render_interface().ensure_current();
        let result = f();
        current.dispose();
        result
    }

    pub fn clear(&self) {
        let previous = self.bitmap.borrow_mut().take();
        if let Some(bitmap) = previous { bitmap.dispose(); }
        self.created_with_context.borrow_mut().take();
        self.changed.invoke();
    }

    pub fn update_shared_frame(
        &self,
        image: &ServerImportedGpuImage,
        frame: crate::rendering::composition::frames::FrameLease,
        ready: crate::rendering::composition::frames::GpuCompletion,
    ) -> UpdateResult {
        use crate::rendering::composition::frames::{FrameError, GpuCompletionStatus};
        self.with_current_context(|| {
            self.perform_sanity_checks(image)?;
            if !frame.is_current() { return Err(Arc::new(FrameError::StaleGeneration)); }
            if ready.status() != GpuCompletionStatus::Complete {
                return Err(Arc::new(FrameError::ProducerNotReady));
            }
            let bitmap = acquire_frame(image, frame)
                .map_err(|e| Arc::new(e) as crate::rendering::composition::ServerJobError)?;
            self.update_counted(bitmap, image.context().clone());
            Ok(())
        })
    }

    /// Puts `frame` into `slot` for the 3D materials that sample it: the checks of
    /// [`update_shared_frame`](Self::update_shared_frame), and the same acquired bitmap when the
    /// frame is also shown flat. The surface itself does not change.
    pub fn update_frame_slot(
        &self,
        image: &ServerImportedGpuImage,
        frame: crate::rendering::composition::frames::FrameLease,
        ready: crate::rendering::composition::frames::GpuCompletion,
        slot: &crate::rendering::scene3d::Scene3DFrameSlot,
    ) -> UpdateResult {
        use crate::rendering::composition::frames::{FrameError, GpuCompletionStatus};
        self.with_current_context(|| {
            self.perform_sanity_checks(image)?;
            if !frame.is_current() { return Err(Arc::new(FrameError::StaleGeneration)); }
            if ready.status() != GpuCompletionStatus::Complete {
                return Err(Arc::new(FrameError::ProducerNotReady));
            }
            let metadata = frame.metadata().clone();
            let bitmap = acquire_frame(image, frame)
                .map_err(|e| Arc::new(e) as crate::rendering::composition::ServerJobError)?;
            slot.publish(bitmap, metadata);
            Ok(())
        })
    }

    pub fn update_with_automatic_sync(&self, image: &ServerImportedGpuImage) -> UpdateResult {
        self.with_current_context(|| {
            self.perform_sanity_checks(image)?;
            // What a refused snapshot gives is no content: the job ends with what was refused.
            let snapshot = crate::unless_refused!(image.image().snapshot_with_automatic_sync(), return Ok(()));
            self.update(snapshot, image.context().clone());
            Ok(())
        })
    }

    pub fn update_with_keyed_mutex(
        &self,
        image: &ServerImportedGpuImage,
        acquire_index: u32,
        release_index: u32,
    ) -> UpdateResult {
        self.with_current_context(|| {
            self.perform_sanity_checks(image)?;
            let snapshot = crate::unless_refused!(
                image.image().snapshot_with_keyed_mutex(acquire_index, release_index),
                return Ok(())
            );
            self.update(snapshot, image.context().clone());
            Ok(())
        })
    }

    pub fn update_with_semaphores(
        &self,
        image: &ServerImportedGpuImage,
        wait: &ServerImportedGpuSemaphore,
        signal: &ServerImportedGpuSemaphore,
    ) -> UpdateResult {
        self.with_current_context(|| {
            self.perform_sanity_checks(image)?;
            let compositor = self.compositor();
            if !wait.is_usable(&compositor) || !signal.is_usable(&compositor) {
                return Err(context_lost());
            }
            let snapshot = crate::unless_refused!(
                image.image().snapshot_with_semaphores(&wait.semaphore(), &signal.semaphore()),
                return Ok(())
            );
            self.update(snapshot, image.context().clone());
            Ok(())
        })
    }

    pub fn update_with_timeline_semaphores(
        &self,
        image: &ServerImportedGpuImage,
        wait: &ServerImportedGpuSemaphore,
        wait_for_value: u64,
        signal: &ServerImportedGpuSemaphore,
        signal_value: u64,
    ) -> UpdateResult {
        self.with_current_context(|| {
            self.perform_sanity_checks(image)?;
            let compositor = self.compositor();
            if !wait.is_usable(&compositor) || !signal.is_usable(&compositor) {
                return Err(context_lost());
            }
            let snapshot = crate::unless_refused!(
                image.image().try_snapshot_with_timeline_semaphores(
                    &wait.semaphore(),
                    wait_for_value,
                    &signal.semaphore(),
                    signal_value,
                ),
                return Ok(())
            )
            .map_err(|_| context_lost())?;
            self.update(snapshot, image.context().clone());
            Ok(())
        })
    }
}

impl IServerObject for ServerCompositionDrawingSurface {
    fn dispose(&self) {
        if let Some(bitmap) = self.bitmap.borrow_mut().take() {
            bitmap.dispose();
        }
        *self.created_with_context.borrow_mut() = None;
        self.disposed.set(true);
    }

    fn release_gpu_resources(&self, context_reset: bool) {
        if context_reset {
            if let Some(bitmap) = self.bitmap.borrow_mut().take() {
                bitmap.dispose();
            }
            *self.created_with_context.borrow_mut() = None;
        }
    }

    fn as_surface(self: Rc<Self>) -> Option<Rc<dyn IServerCompositionSurface>> {
        Some(self)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn into_any_rc(self: Rc<Self>) -> Rc<dyn Any> {
        self
    }
}

impl IServerCompositionSurface for ServerCompositionDrawingSurface {
    fn bitmap(&self) -> Option<std::sync::Arc<crate::platform::SharedBitmapImpl>> {
        self.bitmap_ref().map(|bitmap| bitmap.item())
    }

    fn changed(&self) -> &ServerCompositionSurfaceChanged {
        &self.changed
    }
}
