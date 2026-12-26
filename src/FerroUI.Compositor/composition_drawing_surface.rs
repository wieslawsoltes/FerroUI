use super::server::{IServerObject, LockBound, ServerCompositionDrawingSurface, ServerCompositor, ServerObjectId};
use super::{
    CompositionSurface, Compositor, ICompositionImportedGpuImage, ICompositionImportedGpuSemaphore, ServerImportedGpuImage,
    ServerImportedGpuSemaphore, ServerJobError, ServerJobTask,
};
use crate::platform::PlatformGraphicsContextLostError;
use std::ops::Deref;
use std::rc::Rc;
use std::sync::Arc;

/// A composition surface whose content is set from imported GPU images.
#[derive(Clone)]
pub struct CompositionDrawingSurface(Rc<CompositionSurface>);

impl Deref for CompositionDrawingSurface {
    type Target = Rc<CompositionSurface>;

    fn deref(&self) -> &Rc<CompositionSurface> {
        &self.0
    }
}

/// The server part of an imported image: what the job of an update takes
/// to the render thread. The object of the caller stays on its thread.
fn imported_image(image: &dyn ICompositionImportedGpuImage) -> Arc<LockBound<ServerImportedGpuImage>> {
    match image.as_imported_gpu_image() {
        Some(image) => image.server(),
        None => panic!("the image was not imported by a composition interop"),
    }
}

/// The server part of an imported semaphore; see [`imported_image`].
fn imported_semaphore(semaphore: &dyn ICompositionImportedGpuSemaphore) -> Arc<LockBound<ServerImportedGpuSemaphore>> {
    match semaphore.as_imported_gpu_semaphore() {
        Some(semaphore) => semaphore.server(),
        None => panic!("the semaphore was not imported by a composition interop"),
    }
}

/// What was imported, for the compositor it was imported with. Another one has another graphics context, which is the error of the update.
fn imported<'a, T: 'static>(object: &'a LockBound<T>, compositor: &'a ServerCompositor) -> Result<&'a T, ServerJobError> {
    object.of(compositor).ok_or_else(|| Arc::new(PlatformGraphicsContextLostError) as ServerJobError)
}

impl CompositionDrawingSurface {
    pub(crate) fn new(compositor: &Rc<Compositor>) -> CompositionDrawingSurface {
        let server = compositor.create_server_object(|compositor, _| ServerCompositionDrawingSurface::new(compositor));
        CompositionDrawingSurface(CompositionSurface::new(compositor, server))
    }

    fn server_id(&self) -> ServerObjectId {
        super::ICompositionObject::server(&*self.0)
    }

    /// Runs `update` on the server surface on the render thread.
    ///
    /// The job names the surface by id. The id stays bound to the server
    /// surface while this object is alive, disposed or not (see
    /// [`CompositionObject`](super::CompositionObject)), so the job reaches
    /// the surface as upstream, where it holds the server object itself; a
    /// disposed surface disposes the new snapshot.
    fn invoke(
        &self,
        update: impl FnOnce(&ServerCompositor, &ServerCompositionDrawingSurface) -> Result<(), ServerJobError>
            + Send
            + 'static,
    ) -> ServerJobTask<()> {
        // What an update takes to the render thread are plain values and the
        // server parts of the image and of the synchronisation objects,
        // which are confined to the compositor lock the job runs under.
        self.compositor().invoke_server_object_job_async(
            self.server_id(),
            move |compositor, server: Option<Rc<dyn IServerObject>>| {
                let server = server.and_then(|server| server.into_any_rc().downcast::<ServerCompositionDrawingSurface>().ok());
                match server {
                    Some(server) => update(compositor, &server),
                    None => panic!("the server object of a live drawing surface is not a drawing surface"),
                }
            },
            false,
        )
    }

    /// Replaces the displayed image with an immutable bitmap snapshot. The
    /// server retains the backing bitmap, so the caller can drop its handle
    /// immediately. This shares the same surface and invalidation path as GPU
    /// imports, without decoding or allocating another composition visual.
    pub fn update_with_bitmap(&self, bitmap: &crate::media::imaging::Bitmap) -> ServerJobTask<()> {
        self.update_with_shared_bitmap(bitmap.platform_impl())
    }

    /// Replaces the displayed image with a counted platform bitmap reference.
    pub fn update_with_shared_bitmap(
        &self,
        bitmap: &crate::utilities::RefCounted<crate::platform::SharedBitmapImpl>,
    ) -> ServerJobTask<()> {
        let image = bitmap.clone_ref();
        self.invoke(move |_, surface| {
            surface.set_bitmap(image, None);
            Ok(())
        })
    }

    /// Updates the surface contents using an imported memory image using a keyed mutex as the means of synchronization
    ///
    /// `acquire_index` is the mutex key to wait for before accessing the
    /// image, `release_index` the mutex key to release for after accessing
    /// the image. Returns a task that completes when update operation is
    /// completed and user code is free to destroy or dispose the image.
    pub fn update_with_keyed_mutex_async(
        &self,
        image: &dyn ICompositionImportedGpuImage,
        acquire_index: u32,
        release_index: u32,
    ) -> ServerJobTask<()> {
        let img = imported_image(image);
        self.invoke(move |compositor, server| {
            server.update_with_keyed_mutex(imported(&img, compositor)?, acquire_index, release_index)
        })
    }

    /// Updates the surface contents using an imported memory image using a semaphore pair as the means of synchronization
    ///
    /// `wait_for_semaphore` is the semaphore to wait for before accessing
    /// the image, `signal_semaphore` the semaphore to signal after
    /// accessing the image.
    pub fn update_with_semaphores_async(
        &self,
        image: &dyn ICompositionImportedGpuImage,
        wait_for_semaphore: &dyn ICompositionImportedGpuSemaphore,
        signal_semaphore: &dyn ICompositionImportedGpuSemaphore,
    ) -> ServerJobTask<()> {
        let img = imported_image(image);
        let wait = imported_semaphore(wait_for_semaphore);
        let signal = imported_semaphore(signal_semaphore);
        self.invoke(move |compositor, server| {
            server.update_with_semaphores(imported(&img, compositor)?, imported(&wait, compositor)?, imported(&signal, compositor)?)
        })
    }

    /// Updates the surface contents using an imported memory image using a semaphore pair as the means of synchronization
    ///
    /// The semaphores are timeline semaphores: `wait_for_value` is the value
    /// to wait for before accessing the image, `signal_value` the value to
    /// signal after accessing it.
    pub fn update_with_timeline_semaphores_async(
        &self,
        image: &dyn ICompositionImportedGpuImage,
        wait_for_semaphore: &dyn ICompositionImportedGpuSemaphore,
        wait_for_value: u64,
        signal_semaphore: &dyn ICompositionImportedGpuSemaphore,
        signal_value: u64,
    ) -> ServerJobTask<()> {
        let img = imported_image(image);
        let wait = imported_semaphore(wait_for_semaphore);
        let signal = imported_semaphore(signal_semaphore);
        self.invoke(move |compositor, server| {
            server.update_with_timeline_semaphores(
                imported(&img, compositor)?,
                imported(&wait, compositor)?,
                wait_for_value,
                imported(&signal, compositor)?,
                signal_value,
            )
        })
    }

    /// Updates the surface contents using an unspecified automatic means of synchronization
    /// provided by the underlying platform
    pub fn update_async(&self, image: &dyn ICompositionImportedGpuImage) -> ServerJobTask<()> {
        let img = imported_image(image);
        self.invoke(move |compositor, server| server.update_with_automatic_sync(imported(&img, compositor)?))
    }

    /// Publishes a directly sampled immutable frame. Producer readiness is
    /// independent of this render job; no snapshot fallback is performed here.
    pub fn update_shared_frame_async(
        &self,
        image: &dyn ICompositionImportedGpuImage,
        frame: super::frames::FrameLease,
        producer_ready: super::frames::GpuCompletion,
    ) -> ServerJobTask<()> {
        let image = imported_image(image);
        self.invoke(move |compositor, server| {
            server.update_shared_frame(imported(&image, compositor)?, frame, producer_ready)
        })
    }

    /// Puts a directly sampled frame into `slot`, for the 3D materials that sample it. The surface
    /// keeps its content; it is the way to the render thread and to the checks of the import.
    pub fn update_frame_slot_async(
        &self,
        image: &dyn ICompositionImportedGpuImage,
        frame: super::frames::FrameLease,
        producer_ready: super::frames::GpuCompletion,
        slot: Arc<ferroui_rendering_contracts::rendering::scene3d::Scene3DFrameSlot>,
    ) -> ServerJobTask<()> {
        let image = imported_image(image);
        self.invoke(move |compositor, server| {
            server.update_frame_slot(imported(&image, compositor)?, frame, producer_ready, &slot)
        })
    }

    /// Empties `slot` on the render thread, where its frame is released.
    pub fn clear_frame_slot_async(
        &self,
        slot: Arc<ferroui_rendering_contracts::rendering::scene3d::Scene3DFrameSlot>,
    ) -> ServerJobTask<()> {
        self.invoke(move |_, _| {
            slot.clear();
            Ok(())
        })
    }

    /// Clears presentation without pretending outstanding GPU reads completed.
    pub fn clear_async(&self) -> ServerJobTask<()> {
        self.invoke(|_, server| { server.clear(); Ok(()) })
    }

    pub fn dispose(&self) {
        self.0.dispose()
    }
}
