//! Pictures of the graphics of an application in the composition, by the rules of `members.rs`: what the graphics card of the compositor can import, the
//! images and semaphores that were, and the updates of a surface with them.
//!
//! What crosses is the handle the platform has for the memory of the graphics card, and what that is like. The renderer of FerroUI opens it in its own
//! context, and the picture is drawn from there: nothing here or below reads or writes a pixel in the memory of the process. What a renderer cannot open
//! is a type it does not name among those it supports, and the import of one ends with a failure, never with a copy.
//!
//! The renderer opens and draws on its own thread; the task of .NET ends on that of the UI, where all functions here belong.

use crate::members_composition::{compositor_of, drawing_surface_of, Completed, Told};
use ferroui_base::platform::{
    PlatformGraphicsExternalImageDmaBufProperties, PlatformGraphicsExternalImageProperties, PlatformGraphicsExternalImageVulkanProperties, PlatformHandle,
};
use ferroui_base::refusal::{Refusal, RefusalKind};
use ferroui_base::rendering::composition::{
    ICompositionGpuImportedObject, ICompositionGpuInterop, ICompositionImportableSharedGpuContextImage, ICompositionImportedGpuImage,
    ICompositionImportedGpuSemaphore, ServerJobError, ServerJobTask,
};
use ferroui_base::threading::Dispatcher;
use ferroui_capi::shim::{self, Fault, FerroReleaseFn, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_ERROR, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NOT_SUPPORTED};
use ferroui_capi_base::{enums, opaque, FerroBasePlatformGraphicsDrmFormat};
use std::ffi::{c_char, c_void};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

// ---- how a task ends ---------------------------------------------------------------------------------------------------

/// What went wrong in a job of the renderer, as the status .NET has an exception for.
fn failed(error: &ServerJobError) -> Fault {
    let status = match error.downcast_ref::<Refusal>().map(|refusal| refusal.kind) {
        Some(RefusalKind::NotSupported) => FERRO_NOT_SUPPORTED,
        Some(RefusalKind::Argument | RefusalKind::Range) => FERRO_INVALID_ARGUMENT,
        Some(RefusalKind::Failure) => FERRO_ERROR,
        Some(RefusalKind::State) | None => FERRO_INVALID_STATE,
    };
    shim::failed_as(status, error)
}

/// Ends the task of .NET when that of the renderer does.
pub(crate) fn follow(task: &ServerJobTask<()>, told: Told) {
    let done = task.clone();
    task.on_completed(move || told.tell(done.exception().map_or(Ok(0), |error| Err(failed(&error)))));
}

// ---- what the graphics card can import ---------------------------------------------------------------------------------

/// Calls with the handle of what imports pictures into the context the compositor draws with, 0 where that cannot, and at once where it is known. UI
/// thread only.
///
/// # Safety
/// `completed_release` takes the data once.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_compositor_try_get_composition_gpu_interop(
    this: FerroHandle,
    completed: Completed,
    completed_data: *mut c_void,
    completed_release: FerroReleaseFn,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let told = unsafe { Told::of(completed, completed_data, completed_release) }?;
        let mut interop = compositor_of(this)?.try_get_composition_gpu_interop();
        match interop.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(interop) => told.tell(Ok(opaque::optional_insert_rc_dyn(interop))),
            Poll::Pending => drop(Dispatcher::ui_thread().spawn_local(async move { told.tell(Ok(opaque::optional_insert_rc_dyn(interop.await))) })),
        }
        Ok(())
    })
}

/// What imports pictures.
fn interop_of(handle: FerroHandle) -> Outcome<Rc<dyn ICompositionGpuInterop>> {
    shim::ui()?;
    opaque::get_rc_dyn(handle)
}

/// The kinds of handles that can be imported.
macro_rules! kinds {
    ($($name:ident $of:ident;)*) => {$(
        /// Writes the names of the kinds of handles that can be imported, with a zero between them. UI thread only.
        ///
        /// # Safety
        /// `buffer` has room for `capacity` bytes; `length` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $name(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's.
                let out = unsafe { shim::text_out(buffer, capacity, length) }?;
                out.set(&interop_of(this)?.$of().join("\0"))
            })
        }
    )*};
}

kinds! {
    ferro_avalonia_i_composition_gpu_interop_supported_image_handle_types supported_image_handle_types;
    ferro_avalonia_i_composition_gpu_interop_supported_semaphore_types supported_semaphore_types;
}

/// Writes the formats of a dma-buf that can be imported, each with its layout; none are `present` where the renderer cannot name them. UI thread only.
///
/// # Safety
/// `buffer` has room for `capacity` formats; `count` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gpu_interop_supported_dma_buf_formats(
    this: FerroHandle,
    buffer: *mut FerroBasePlatformGraphicsDrmFormat,
    capacity: i64,
    count: *mut i64,
    present: *mut bool,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let (out, present) = unsafe { (shim::slice_out(buffer, capacity, count)?, shim::out(present)?) };
        let formats = interop_of(this)?.supported_dma_buf_formats();
        present.set(formats.is_some());
        formats.map_or(Ok(()), |formats| out.set(formats.iter().map(FerroBasePlatformGraphicsDrmFormat::from_rust)))
    })
}

/// The numbers of the graphics card, which an application finds the same one by.
macro_rules! devices {
    ($($name:ident $set:ident $of:ident $change:ident;)*) => {$(
        /// Writes the bytes of the number of the graphics card; none are `present` where it has no such number. UI thread only.
        ///
        /// # Safety
        /// `buffer` has room for `capacity` bytes; `count` and `present` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $name(this: FerroHandle, buffer: *mut u8, capacity: i64, count: *mut i64, present: *mut bool) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's.
                let (out, present) = unsafe { (shim::slice_out(buffer, capacity, count)?, shim::out(present)?) };
                let number = interop_of(this)?.$of();
                present.set(number.is_some());
                number.map_or(Ok(()), |number| out.copy(&number))
            })
        }

        /// Sets the bytes of the number of the graphics card, or none. UI thread only.
        ///
        /// # Safety
        /// `value` has `value_count` bytes.
        #[no_mangle]
        pub unsafe extern "C" fn $set(this: FerroHandle, has_value: bool, value: *const u8, value_count: i64) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's.
                let number = if has_value { Some(unsafe { shim::slice(value, value_count) }?.to_vec()) } else { None };
                interop_of(this)?.$change(number);
                Ok(())
            })
        }
    )*};
}

devices! {
    ferro_avalonia_i_composition_gpu_interop_device_luid ferro_avalonia_i_composition_gpu_interop_set_device_luid device_luid set_device_luid;
    ferro_avalonia_i_composition_gpu_interop_device_uuid ferro_avalonia_i_composition_gpu_interop_set_device_uuid device_uuid set_device_uuid;
}

// ---- what is imported --------------------------------------------------------------------------------------------------

/// The handle of an image that was imported, which is asked by the interface of all that was too.
fn image_handle(image: Rc<dyn ICompositionImportedGpuImage>) -> FerroHandle {
    opaque::insert_rc_dyn_as::<dyn ICompositionImportedGpuImage, dyn ICompositionGpuImportedObject>(image, |image| image)
}

/// A handle of the platform as the application gives it.
///
/// # Safety
/// `descriptor` has `length` bytes where there is one.
unsafe fn platform_handle(handle: isize, has_descriptor: bool, descriptor: *const c_char, length: i64) -> Outcome<Rc<PlatformHandle>> {
    // SAFETY: the caller's.
    let descriptor = if has_descriptor { Some(unsafe { shim::text(descriptor, length) }?) } else { None };
    Ok(Rc::new(PlatformHandle::new(handle, descriptor)))
}

/// The numbers of the planes of a dma-buf: one for each at least, where the application gives them.
///
/// # Safety
/// `items` has `count` items where there are any.
unsafe fn planes<T: Copy>((has_items, items, count): OfPlanes<T>, planes: i32) -> Outcome<Option<Vec<T>>> {
    if !has_items {
        return Ok(None);
    }
    // SAFETY: the caller's.
    let items = unsafe { shim::slice(items, count) }?;
    // Without a number of planes there is the one of the handle itself.
    if items.len() < planes.max(1) as usize {
        return Err(shim::fault(FERRO_INVALID_ARGUMENT, "A plane of the dma-buf has no file descriptor, stride or offset."));
    }
    Ok(Some(items.to_vec()))
}

/// The planes a dma-buf can have.
const MOST_PLANES: i32 = 4;

/// Numbers an application gives for each plane of a dma-buf: whether it does, where they are, and how many.
type OfPlanes<T> = (bool, *const T, i64);

/// What a dma-buf is like: its format, modifier and number of planes, and for each of those its file descriptor, stride and offset.
///
/// # Safety
/// The numbers of the planes are there where the application gives them.
pub(crate) unsafe fn dma_buf_of(
    (drm_format, drm_modifier, plane_count): (u32, u64, i32),
    fds: OfPlanes<i32>,
    strides: OfPlanes<u32>,
    offsets: OfPlanes<u32>,
) -> Outcome<PlatformGraphicsExternalImageDmaBufProperties> {
    if !(0..=MOST_PLANES).contains(&plane_count) {
        return Err(shim::fault(FERRO_INVALID_ARGUMENT, "A dma-buf has four planes at most."));
    }
    // SAFETY: the caller's, for all three.
    let (plane_fds, plane_strides, plane_offsets) = unsafe { (planes(fds, plane_count)?, planes(strides, plane_count)?, planes(offsets, plane_count)?) };
    Ok(PlatformGraphicsExternalImageDmaBufProperties { drm_format, drm_modifier, plane_count, plane_fds, plane_strides, plane_offsets })
}

/// Imports a picture by the handle the platform has for its memory, and gives the image. It can be used at once: the renderer opens it before what comes
/// later. What is in the properties for Vulkan or a dma-buf is asked for by both names. UI thread only.
///
/// # Safety
/// The texts and lists have as many items as their lengths say where there are any; `out` can be written.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gpu_interop_import_image(
    this: FerroHandle,
    handle: isize,
    has_handle_descriptor: bool,
    handle_descriptor: *const c_char,
    handle_descriptor_length: i64,
    width: i32,
    height: i32,
    format: i32,
    memory_size: u64,
    memory_offset: u64,
    top_left_origin: bool,
    has_vulkan_properties_layout: bool,
    vulkan_properties_layout: i32,
    has_dma_buf_properties_drm_format: bool,
    dma_buf_properties_drm_format: u32,
    dma_buf_properties_drm_modifier: u64,
    dma_buf_properties_plane_count: i32,
    has_dma_buf_properties_plane_fds: bool,
    dma_buf_properties_plane_fds: *const i32,
    dma_buf_properties_plane_fds_count: i64,
    has_dma_buf_properties_plane_strides: bool,
    dma_buf_properties_plane_strides: *const u32,
    dma_buf_properties_plane_strides_count: i64,
    has_dma_buf_properties_plane_offsets: bool,
    dma_buf_properties_plane_offsets: *const u32,
    dma_buf_properties_plane_offsets_count: i64,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let interop = interop_of(this)?;
        // SAFETY: the caller's.
        let dma_buf_properties = has_dma_buf_properties_drm_format.then(|| unsafe {
            dma_buf_of(
                (dma_buf_properties_drm_format, dma_buf_properties_drm_modifier, dma_buf_properties_plane_count),
                (has_dma_buf_properties_plane_fds, dma_buf_properties_plane_fds, dma_buf_properties_plane_fds_count),
                (has_dma_buf_properties_plane_strides, dma_buf_properties_plane_strides, dma_buf_properties_plane_strides_count),
                (has_dma_buf_properties_plane_offsets, dma_buf_properties_plane_offsets, dma_buf_properties_plane_offsets_count),
            )
        });
        let properties = PlatformGraphicsExternalImageProperties {
            width,
            height,
            format: enums::platform_graphics_external_image_format_from(format)?,
            memory_size,
            memory_offset,
            top_left_origin,
            vulkan_properties: has_vulkan_properties_layout.then_some(PlatformGraphicsExternalImageVulkanProperties { layout: vulkan_properties_layout }),
            dma_buf_properties: dma_buf_properties.transpose()?,
        };
        // SAFETY: the caller's.
        let handle = unsafe { platform_handle(handle, has_handle_descriptor, handle_descriptor, handle_descriptor_length) }?;
        out.set(image_handle(interop.import_image(handle, properties)));
        Ok(())
    })
}

/// Imports a picture of a context that shares its objects with the one of the compositor, and gives the image. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gpu_interop_import_shared_image(this: FerroHandle, image: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let interop = interop_of(this)?;
        out.set(image_handle(interop.import_shared_image(opaque::get_arc_dyn::<dyn ICompositionImportableSharedGpuContextImage>(image)?)));
        Ok(())
    })
}

/// Imports a semaphore by the handle the platform has for it, and gives it. UI thread only.
///
/// # Safety
/// `handle_descriptor` has `handle_descriptor_length` bytes where there is one; `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gpu_interop_import_semaphore(
    this: FerroHandle,
    handle: isize,
    has_handle_descriptor: bool,
    handle_descriptor: *const c_char,
    handle_descriptor_length: i64,
    out: *mut FerroHandle,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let interop = interop_of(this)?;
        // SAFETY: the caller's.
        let handle = unsafe { platform_handle(handle, has_handle_descriptor, handle_descriptor, handle_descriptor_length) }?;
        out.set(opaque::insert_rc_dyn_as::<dyn ICompositionImportedGpuSemaphore, dyn ICompositionGpuImportedObject>(interop.import_semaphore(handle), |one| one));
        Ok(())
    })
}

/// The jobs of what was imported.
macro_rules! imported {
    ($($name:ident $of:ident;)*) => {$(
        /// Calls when the job the function is named after is done, or with its failure, and at once if it was already. UI thread only.
        ///
        /// # Safety
        /// `completed_release` takes the data once.
        #[no_mangle]
        pub unsafe extern "C" fn $name(this: FerroHandle, completed: Completed, completed_data: *mut c_void, completed_release: FerroReleaseFn) -> FerroStatus {
            shim::run(|| {
                // SAFETY: the caller's.
                let told = unsafe { Told::of(completed, completed_data, completed_release) }?;
                shim::ui()?;
                follow(&opaque::get_rc_dyn::<dyn ICompositionGpuImportedObject>(this)?.$of(), told);
                Ok(())
            })
        }
    )*};
}

imported! {
    ferro_avalonia_i_composition_gpu_imported_object_import_completed import_completed;
    ferro_avalonia_i_composition_gpu_imported_object_dispose_async dispose_async;
}

// ---- a surface that shows an image -------------------------------------------------------------------------------------

fn image_of(handle: FerroHandle) -> Outcome<Rc<dyn ICompositionImportedGpuImage>> {
    opaque::get_rc_dyn(handle)
}

fn semaphore_of(handle: FerroHandle) -> Outcome<Rc<dyn ICompositionImportedGpuSemaphore>> {
    opaque::get_rc_dyn(handle)
}

/// Has a surface show what is in an image now, where the platform has all that draws to it wait for each other. Calls when the renderer has taken it, or
/// with the failure. UI thread only.
///
/// # Safety
/// `completed_release` takes the data once.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_drawing_surface_update_async(
    this: FerroHandle,
    image: FerroHandle,
    completed: Completed,
    completed_data: *mut c_void,
    completed_release: FerroReleaseFn,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let told = unsafe { Told::of(completed, completed_data, completed_release) }?;
        follow(&drawing_surface_of(this)?.update_async(&*image_of(image)?), told);
        Ok(())
    })
}

/// Has a surface show what is in an image, whose mutex the renderer takes with one key and gives back with the other. Calls as
/// [`ferro_avalonia_composition_drawing_surface_update_async`] does. UI thread only.
///
/// # Safety
/// `completed_release` takes the data once.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_drawing_surface_update_with_keyed_mutex_async(
    this: FerroHandle,
    image: FerroHandle,
    acquire_index: u32,
    release_index: u32,
    completed: Completed,
    completed_data: *mut c_void,
    completed_release: FerroReleaseFn,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let told = unsafe { Told::of(completed, completed_data, completed_release) }?;
        follow(&drawing_surface_of(this)?.update_with_keyed_mutex_async(&*image_of(image)?, acquire_index, release_index), told);
        Ok(())
    })
}

/// Has a surface show what is in an image, after one semaphore and before the other, which the renderer signals. Calls as
/// [`ferro_avalonia_composition_drawing_surface_update_async`] does. UI thread only.
///
/// # Safety
/// `completed_release` takes the data once.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_drawing_surface_update_with_semaphores_async(
    this: FerroHandle,
    image: FerroHandle,
    wait_for_semaphore: FerroHandle,
    signal_semaphore: FerroHandle,
    completed: Completed,
    completed_data: *mut c_void,
    completed_release: FerroReleaseFn,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let told = unsafe { Told::of(completed, completed_data, completed_release) }?;
        let (wait_for, signal) = (semaphore_of(wait_for_semaphore)?, semaphore_of(signal_semaphore)?);
        follow(&drawing_surface_of(this)?.update_with_semaphores_async(&*image_of(image)?, &*wait_for, &*signal), told);
        Ok(())
    })
}

/// Has a surface show what is in an image, after one semaphore has a value and before the other gets one. Calls as
/// [`ferro_avalonia_composition_drawing_surface_update_async`] does. UI thread only.
///
/// # Safety
/// `completed_release` takes the data once.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_composition_drawing_surface_update_with_timeline_semaphores_async(
    this: FerroHandle,
    image: FerroHandle,
    wait_for_semaphore: FerroHandle,
    wait_for_value: u64,
    signal_semaphore: FerroHandle,
    signal_value: u64,
    completed: Completed,
    completed_data: *mut c_void,
    completed_release: FerroReleaseFn,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let told = unsafe { Told::of(completed, completed_data, completed_release) }?;
        let (wait_for, signal) = (semaphore_of(wait_for_semaphore)?, semaphore_of(signal_semaphore)?);
        follow(&drawing_surface_of(this)?.update_with_timeline_semaphores_async(&*image_of(image)?, &*wait_for, wait_for_value, &*signal, signal_value), told);
        Ok(())
    })
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use ferroui_base::platform::{IPlatformHandle, PlatformGraphicsDrmFormat, PlatformGraphicsExternalImageFormat};
    use ferroui_base::rendering::composition::{CompositionGpuImportedImageSynchronizationCapabilities, ICompositionImportableSharedGpuContextSemaphore};
    use ferroui_capi::{FERRO_BUFFER_TOO_SMALL, FERRO_OK};
    use std::cell::RefCell;
    use std::sync::Arc;

    /// A renderer that says what it is asked to import.
    #[derive(Default)]
    struct Said {
        images: RefCell<Vec<(isize, Option<String>, PlatformGraphicsExternalImageProperties)>>,
        device: RefCell<Option<Vec<u8>>>,
    }

    /// What it imports: an image is released, and could not be opened.
    struct Image;

    impl ICompositionGpuImportedObject for Image {
        fn import_completed(&self) -> ServerJobTask<()> {
            ServerJobTask::from_exception(Arc::new(std::io::Error::other("The renderer cannot open it.")))
        }

        fn is_lost(&self) -> bool {
            true
        }

        fn dispose_async(&self) -> ServerJobTask<()> {
            ServerJobTask::from_result(())
        }
    }

    impl ICompositionImportedGpuImage for Image {}
    impl ICompositionImportedGpuSemaphore for Image {}

    impl ICompositionGpuInterop for Said {
        fn supported_image_handle_types(&self) -> Vec<String> {
            vec!["First".into(), "Second".into()]
        }

        fn supported_semaphore_types(&self) -> Vec<String> {
            Vec::new()
        }

        fn supported_dma_buf_formats(&self) -> Option<Vec<PlatformGraphicsDrmFormat>> {
            Some(vec![PlatformGraphicsDrmFormat::new(1, 2), PlatformGraphicsDrmFormat::new(3, 4)])
        }

        fn get_synchronization_capabilities(&self, _: &str) -> CompositionGpuImportedImageSynchronizationCapabilities {
            CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
        }

        fn import_image(&self, handle: Rc<dyn IPlatformHandle>, properties: PlatformGraphicsExternalImageProperties) -> Rc<dyn ICompositionImportedGpuImage> {
            self.images.borrow_mut().push((handle.handle(), handle.handle_descriptor().map(str::to_owned), properties));
            Rc::new(Image)
        }

        fn import_shared_image(&self, _: Arc<dyn ICompositionImportableSharedGpuContextImage>) -> Rc<dyn ICompositionImportedGpuImage> {
            Rc::new(Image)
        }

        fn import_semaphore(&self, _: Rc<dyn IPlatformHandle>) -> Rc<dyn ICompositionImportedGpuSemaphore> {
            Rc::new(Image)
        }

        fn import_shared_semaphore(&self, _: Rc<dyn ICompositionImportableSharedGpuContextSemaphore>) -> Rc<dyn ICompositionImportedGpuImage> {
            Rc::new(Image)
        }

        fn is_lost(&self) -> bool {
            false
        }

        fn device_luid(&self) -> Option<Vec<u8>> {
            self.device.borrow().clone()
        }

        fn set_device_luid(&self, value: Option<Vec<u8>>) {
            *self.device.borrow_mut() = value;
        }

        fn device_uuid(&self) -> Option<Vec<u8>> {
            None
        }

        fn set_device_uuid(&self, _: Option<Vec<u8>>) {}
    }

    /// A picture whose dma-buf has as many file descriptors as given.
    fn import(interop: FerroHandle, planes: i32, fds: &[i32]) -> (FerroStatus, FerroHandle) {
        let (name, mut image) = ("DmaBuf", 0);
        // SAFETY: the lengths are those of what they are given with.
        let status = unsafe {
            ferro_avalonia_i_composition_gpu_interop_import_image(
                interop, 7, true, name.as_ptr().cast(), name.len() as i64, 20, 10, 1, 800, 16, true, false, 0, true, 5, 6, planes, true, fds.as_ptr(),
                fds.len() as i64, false, std::ptr::null(), 0, false, std::ptr::null(), 0, &mut image,
            )
        };
        (status, image)
    }

    /// The handle and all that an application says of a picture reach the renderer, and a list that is too short does not.
    pub fn a_picture_crosses_with_what_it_is_like() {
        let said = Rc::new(Said::default());
        let interop = opaque::insert_rc_dyn::<dyn ICompositionGpuInterop>(said.clone());
        let (status, image) = import(interop, 2, &[8, 9]);
        assert_eq!(status, FERRO_OK);
        assert_eq!(import(interop, 2, &[8]).0, FERRO_INVALID_ARGUMENT);
        assert_eq!(import(interop, 5, &[8; 5]).0, FERRO_INVALID_ARGUMENT);
        let expected = PlatformGraphicsExternalImageProperties {
            width: 20,
            height: 10,
            format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
            memory_size: 800,
            memory_offset: 16,
            top_left_origin: true,
            vulkan_properties: None,
            dma_buf_properties: Some(PlatformGraphicsExternalImageDmaBufProperties {
                drm_format: 5,
                drm_modifier: 6,
                plane_count: 2,
                plane_fds: Some(vec![8, 9]),
                plane_strides: None,
                plane_offsets: None,
            }),
        };
        assert_eq!(*said.images.borrow(), [(7, Some("DmaBuf".to_owned()), expected)]);
        let mut is_lost = false;
        // SAFETY: the place can be written.
        assert_eq!(unsafe { ferroui_capi_base::ferro_i_composition_gpu_imported_object_is_lost(image, &mut is_lost) }, FERRO_OK);
        assert!(is_lost, "An image is asked as anything that was imported");
        opaque::ferro_opaque_release(image);
        opaque::ferro_opaque_release(interop);
    }

    /// What the renderer can import comes in one call, and the number of the graphics card is the one that was set.
    pub fn a_renderer_says_what_it_can_import() {
        let interop = opaque::insert_rc_dyn::<dyn ICompositionGpuInterop>(Rc::new(Said::default()));
        let (mut text, mut length) = ([0u8; 16], 0);
        // SAFETY: the lengths are those of what they are given with, here and below.
        unsafe {
            assert_eq!(ferro_avalonia_i_composition_gpu_interop_supported_image_handle_types(interop, text.as_mut_ptr().cast(), 16, &mut length), FERRO_OK);
            assert_eq!(&text[..length as usize], b"First\0Second");
            let (mut formats, mut count, mut present) = ([FerroBasePlatformGraphicsDrmFormat::from_rust(&PlatformGraphicsDrmFormat::new(0, 0)); 2], 0, false);
            let formats_of = ferro_avalonia_i_composition_gpu_interop_supported_dma_buf_formats;
            assert_eq!(formats_of(interop, formats.as_mut_ptr(), 1, &mut count, &mut present), FERRO_BUFFER_TOO_SMALL);
            assert_eq!(formats_of(interop, formats.as_mut_ptr(), 2, &mut count, &mut present), FERRO_OK);
            assert_eq!((present, count, formats[1].format, formats[1].modifier), (true, 2, 3, 4));
            let (mut bytes, luid, set) = ([0u8; 8], ferro_avalonia_i_composition_gpu_interop_device_luid, ferro_avalonia_i_composition_gpu_interop_set_device_luid);
            assert_eq!(luid(interop, bytes.as_mut_ptr(), 8, &mut count, &mut present), FERRO_OK);
            assert!(!present);
            assert_eq!(set(interop, true, [1u8, 2].as_ptr(), 2), FERRO_OK);
            assert_eq!(luid(interop, bytes.as_mut_ptr(), 8, &mut count, &mut present), FERRO_OK);
            assert_eq!((present, &bytes[..count as usize]), (true, &[1u8, 2][..]));
        }
        opaque::ferro_opaque_release(interop);
    }

    /// The end of a job ends the task once: with the failure of the job, or with nothing.
    pub fn a_task_ends_as_the_job_does() {
        unsafe extern "C" fn ended(data: *mut c_void, status: i32, handle: FerroHandle) {
            // SAFETY: the cell of the test, which is still there.
            unsafe { &*data.cast::<RefCell<Vec<(i32, FerroHandle)>>>() }.borrow_mut().push((status, handle));
        }
        let ends: RefCell<Vec<(i32, FerroHandle)>> = RefCell::default();
        let data = std::ptr::from_ref(&ends).cast_mut().cast();
        let image = image_handle(Rc::new(Image));
        // SAFETY: the cell outlives both calls, which end at once.
        unsafe {
            assert_eq!(ferro_avalonia_i_composition_gpu_imported_object_import_completed(image, Some(ended), data, None), FERRO_OK);
            assert_eq!(ferro_avalonia_i_composition_gpu_imported_object_dispose_async(image, Some(ended), data, None), FERRO_OK);
        }
        assert_eq!(*ends.borrow(), [(FERRO_INVALID_STATE, 0), (FERRO_OK, 0)]);
        opaque::ferro_opaque_release(image);
    }
}
