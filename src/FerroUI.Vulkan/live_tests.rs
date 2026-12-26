//! Tests against the Vulkan implementation of the machine, through the
//! loader of the system.
//!
//! Where no loader can be opened (or no device is found) a test prints why
//! it does nothing and passes; with `FERROUI_VULKAN_TEST_REQUIRE=1` it fails
//! instead, which is how the CI job with a software implementation makes
//! sure the tests ran. Parts that need something an implementation may lack
//! (a headless surface, exportable semaphores or memory) say so when they
//! are passed over.

use crate::interop::{VulkanCommandBufferPool, VulkanFence, VulkanImage};
use crate::{
    IVulkanContextExternalObjectsFeature, IVulkanDevice, IVulkanInstance, IVulkanKhrSurfacePlatformSurface,
    IVulkanKhrSurfacePlatformSurfaceFactory, IVulkanPlatformGraphicsContext, VkGetInstanceProcAddressDelegate,
    VulkanInstanceCreationOptions, VulkanOptions, VulkanPlatformGraphics, VulkanPlatformSpecificOptions,
};
use ash::vk;
use ferroui_rendering_contracts::platform::surfaces::IPlatformRenderSurface;
use ferroui_rendering_contracts::platform::{
    IOptionalFeatureProvider, IPlatformGraphics, IPlatformGraphicsContext,
    KnownPlatformGraphicsExternalImageHandleTypes, KnownPlatformGraphicsExternalSemaphoreHandleTypes, PlatformHandle,
    PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
};
use ferroui_rendering_contracts::PixelSize;
use std::any::Any;
use std::ffi::{c_void, CStr, CString};
use std::rc::Rc;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

/// Serializes live Vulkan tests against software implementations (such as
/// Mesa lavapipe on Linux CI) whose loader/ICD initialisation and LLVM JIT
/// state are not safe under concurrent instance/device bring-up and teardown.
/// Every test of the crate that creates an instance or a device holds it, in
/// whichever file it is, until all it created is released.
static LIVE_TEST_LOCK: Mutex<()> = Mutex::new(());

/// Keeps one process-wide handle to the system Vulkan loader so tests never
/// race `dlopen`/`dlclose` of `libvulkan` or unload the loader while live
/// instances or driver worker threads remain active.
static VULKAN_ENTRY: OnceLock<Result<Arc<ash::Entry>, String>> = OnceLock::new();

pub(crate) fn lock_live_tests() -> MutexGuard<'static, ()> {
    LIVE_TEST_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn required() -> bool {
    std::env::var("FERROUI_VULKAN_TEST_REQUIRE").is_ok_and(|value| value == "1")
}

fn skip(test: &str, reason: &str) {
    if required() {
        panic!("{test}: {reason} (FERROUI_VULKAN_TEST_REQUIRE=1)");
    }
    eprintln!("{test}: passed over: {reason}");
}

/// The lookup of the loader of the system, when there is one.
pub(crate) fn loader() -> Result<VkGetInstanceProcAddressDelegate, String> {
    let entry = VULKAN_ENTRY
        .get_or_init(|| {
            // SAFETY: the library that is opened is the Vulkan loader, whose
            // initialisation has no preconditions.
            unsafe { ash::Entry::load() }
                .map(Arc::new)
                .map_err(|error| format!("no Vulkan loader: {error}"))
        })
        .clone()?;
    Ok(Arc::new(move |instance: isize, name: &str| {
        let Ok(name) = CString::new(name) else { return 0 };
        // SAFETY: the name is a zero-terminated string and the instance is
        // null or an instance of this loader; the entry keeps the library
        // open for as long as the lookup lives.
        let address = unsafe {
            (entry.static_fn().get_instance_proc_addr)(vk::Handle::from_raw(instance as u64), name.as_ptr())
        };
        address.map_or(0, |address| address as usize as isize)
    }))
}

struct Live {
    graphics: Arc<VulkanPlatformGraphics>,
}

/// Platform graphics without a window system: no surface extension is
/// required of the instance and no swap chain extension of the device,
/// unless `platform_options` bring a headless surface.
fn live(test: &str, mut platform_options: VulkanPlatformSpecificOptions, with_swapchain: bool) -> Option<Live> {
    let get_proc_address = match loader() {
        Ok(loader) => loader,
        Err(reason) => {
            skip(test, &reason);
            return None;
        }
    };
    platform_options.get_proc_address_delegate = Some(get_proc_address);
    let mut options = VulkanOptions {
        vulkan_instance_creation_options: VulkanInstanceCreationOptions {
            application_name: Some("ferroui-vulkan tests".to_string()),
            require_surface_extension: with_swapchain,
            ..Default::default()
        },
        ..Default::default()
    };
    options.vulkan_device_creation_options.require_swapchain_extension = with_swapchain;
    match VulkanPlatformGraphics::try_create(&options, platform_options) {
        Some(graphics) => Some(Live { graphics }),
        None => {
            skip(test, "the Vulkan implementation has no instance or no device for these options");
            None
        }
    }
}

fn vulkan_context(context: &Rc<dyn IPlatformGraphicsContext>) -> Rc<dyn IVulkanPlatformGraphicsContext> {
    let features: &dyn IOptionalFeatureProvider = &**context;
    features.try_get::<dyn IVulkanPlatformGraphicsContext>().expect("the context is a Vulkan context")
}

#[test]
fn an_instance_and_a_device_are_created_and_the_context_reads_them() {
    let _guard = lock_live_tests();
    let Some(live) = live("instance and device", Default::default(), false) else { return };
    assert!(!live.graphics.uses_shared_context());

    let context = live.graphics.create_context();
    let vulkan = vulkan_context(&context);
    assert!(!context.is_lost());
    let device = vulkan.device();
    assert_ne!(device.handle(), 0);
    assert_ne!(device.physical_device_handle(), 0);
    assert_ne!(vulkan.instance().handle(), 0);
    assert_eq!(vk::Handle::as_raw(vulkan.device_handle()) as isize, device.handle());
    assert_eq!(vulkan.graphics_queue_family_index(), device.graphics_queue_family_index());

    // The entry points are found through the instance, by name.
    let instance = vulkan.instance();
    assert_ne!(instance.get_instance_proc_address(instance.handle(), "vkCreateDevice"), 0);
    assert_ne!(instance.get_device_proc_address(device.handle(), "vkQueueSubmit"), 0);
    assert_eq!(instance.get_device_proc_address(device.handle(), "vkNoSuchFunction"), 0);

    // The queue family the device was created for has graphics.
    let families = vulkan.instance_api().get_physical_device_queue_family_properties(vulkan.physical_device_handle());
    let family = &families[vulkan.graphics_queue_family_index() as usize];
    assert!(family.queue_flags.contains(vk::QueueFlags::GRAPHICS));

    // The queue is read under the lock only.
    let lock = context.ensure_current();
    assert_ne!(vk::Handle::as_raw(vulkan.main_queue_handle()), 0);
    lock.dispose();

    context.dispose();
    device.dispose();
    assert_eq!(device.handle(), 0);
}

#[test]
fn the_queue_of_a_device_is_refused_without_the_lock() {
    let _guard = lock_live_tests();
    let Some(live) = live("queue without the lock", Default::default(), false) else { return };
    let context = live.graphics.create_context();
    let device = vulkan_context(&context).device();
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| device.main_queue_handle()));
    let message = result.err().and_then(|payload| payload.downcast_ref::<&str>().map(|s| s.to_string()));
    assert_eq!(message.as_deref(), Some("This class is only usable when locked"));
    context.dispose();
    device.dispose();
}

#[test]
fn the_lock_of_a_device_is_reentrant_and_excludes_other_threads() {
    let _guard = lock_live_tests();
    let Some(live) = live("device lock", Default::default(), false) else { return };
    let context = live.graphics.create_context();
    let device: Arc<dyn IVulkanDevice> = vulkan_context(&context).device();

    let outer = device.lock();
    let inner = device.lock();
    assert_ne!(device.main_queue_handle(), 0);
    inner.dispose();
    // Still locked by the outer lock.
    assert_ne!(device.main_queue_handle(), 0);

    let (locked, has_locked) = mpsc::channel();
    let other = {
        let device = device.clone();
        std::thread::spawn(move || {
            let lock = device.lock();
            let queue = device.main_queue_handle();
            locked.send(queue).unwrap();
            lock.dispose();
        })
    };
    assert!(has_locked.recv_timeout(Duration::from_millis(100)).is_err(), "the other thread waits");
    outer.dispose();
    assert_ne!(has_locked.recv_timeout(Duration::from_secs(10)).expect("the other thread locks"), 0);
    other.join().unwrap();
    context.dispose();
    device.dispose();
}

#[test]
fn commands_are_submitted_and_an_image_is_created_and_transitioned() {
    let _guard = lock_live_tests();
    let Some(live) = live("commands and images", Default::default(), false) else { return };
    let context = live.graphics.create_context();
    let vulkan = vulkan_context(&context);
    let lock = context.ensure_current();

    let fence = VulkanFence::new(vulkan.clone(), vk::FenceCreateFlags::SIGNALED).unwrap();
    assert!(fence.is_signaled());
    fence.wait().unwrap();
    fence.dispose();

    let pool = VulkanCommandBufferPool::new(vulkan.clone(), false).unwrap();
    let image =
        VulkanImage::new(vulkan.clone(), pool.clone(), vk::Format::R8G8B8A8_UNORM, PixelSize::new(64, 48), 0).unwrap();
    let info = image.image_info();
    assert_ne!(info.handle, 0);
    assert_ne!(info.memory_handle, 0);
    assert_ne!(info.view_handle, 0);
    assert!(info.memory_size >= 64 * 48 * 4);
    assert_eq!(info.pixel_size, PixelSize::new(64, 48));
    assert_eq!(info.format, vk::Format::R8G8B8A8_UNORM.as_raw() as u32);
    assert_eq!(info.layout, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL.as_raw() as u32);
    assert_eq!(info.tiling, vk::ImageTiling::OPTIMAL.as_raw() as u32);
    assert_eq!(info.level_count, 6);
    assert_eq!(info.sample_count, 1);
    assert!(!info.is_protected);
    assert_eq!(info.usage_flags, image.usage_flags().as_raw());

    image.transition_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::AccessFlags::TRANSFER_READ).unwrap();
    assert_eq!(image.current_layout(), vk::ImageLayout::TRANSFER_SRC_OPTIMAL);
    assert_eq!(image.image_info().layout, vk::ImageLayout::TRANSFER_SRC_OPTIMAL.as_raw() as u32);

    // The two transitions were submitted; freeing them waits for their fences.
    pool.free_used_command_buffers();
    let buffer = pool.create_command_buffer().unwrap();
    buffer.begin_recording().unwrap();
    buffer.submit().unwrap();
    pool.free_finished_command_buffers();

    assert_eq!(vulkan.device_api().device_wait_idle(vulkan.device_handle()), vk::Result::SUCCESS);
    image.dispose();
    assert_eq!(image.image_info().handle, 0);
    pool.dispose();
    lock.dispose();
    context.dispose();
    vulkan.device().dispose();
}

/// A surface of the tests: a size that can change.
struct TestSurface {
    size: Mutex<PixelSize>,
}

impl IPlatformRenderSurface for TestSurface {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// The Vulkan view of a [`TestSurface`]: a headless surface of the
/// instance.
struct HeadlessSurface {
    surface: Arc<dyn IPlatformRenderSurface>,
}

impl IPlatformRenderSurface for HeadlessSurface {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IVulkanKhrSurfacePlatformSurface for HeadlessSurface {
    fn scaling(&self) -> f64 {
        1.5
    }

    fn size(&self) -> PixelSize {
        let surface = self.surface.as_any().downcast_ref::<TestSurface>().unwrap();
        *surface.size.lock().unwrap()
    }

    fn create_surface(&self, context: &dyn IVulkanPlatformGraphicsContext) -> u64 {
        create_headless_surface(&context.instance())
    }

    fn dispose(&self) {}
}

fn create_headless_surface(instance: &Arc<dyn IVulkanInstance>) -> u64 {
    let handle = instance.handle();
    let fp = ash::ext::headless_surface::InstanceFn::load(|name: &CStr| {
        instance.get_instance_proc_address(handle, name.to_str().unwrap()) as *const c_void
    });
    let info = vk::HeadlessSurfaceCreateInfoEXT::default();
    let mut surface = vk::SurfaceKHR::null();
    // SAFETY: the instance has the headless surface extension (the test
    // enabled it), the structure is complete and the result is a local.
    let result = unsafe {
        (fp.create_headless_surface_ext)(vk::Handle::from_raw(handle as u64), &info, std::ptr::null(), &mut surface)
    };
    assert_eq!(result, vk::Result::SUCCESS);
    vk::Handle::as_raw(surface)
}

struct HeadlessSurfaceFactory;

impl IVulkanKhrSurfacePlatformSurfaceFactory for HeadlessSurfaceFactory {
    fn can_render_to_surface(
        &self,
        _context: &dyn IVulkanPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> bool {
        surface.as_any().is::<TestSurface>()
    }

    fn create_surface(
        &self,
        _context: &dyn IVulkanPlatformGraphicsContext,
        surface: &Arc<dyn IPlatformRenderSurface>,
    ) -> Rc<dyn IVulkanKhrSurfacePlatformSurface> {
        Rc::new(HeadlessSurface { surface: surface.clone() })
    }
}

fn has_instance_extension(name: &str) -> Result<bool, String> {
    let loader = loader()?;
    let api = crate::unmanaged_interop::VulkanGlobalApi::new(loader);
    let extensions = api.vk_enumerate_instance_extension_properties().map_err(|error| format!("{error:?}"))?;
    Ok(extensions
        .iter()
        .any(|properties| crate::unmanaged_interop::vulkan_global_api::fixed_name(&properties.extension_name) == name))
}

#[test]
fn frames_are_presented_through_a_swap_chain_and_the_swap_chain_follows_the_surface() {
    let _guard = lock_live_tests();
    const TEST: &str = "swap chain on a headless surface";
    match has_instance_extension("VK_EXT_headless_surface") {
        Ok(true) => {}
        Ok(false) => return skip(TEST, "the Vulkan implementation has no VK_EXT_headless_surface"),
        Err(reason) => return skip(TEST, &reason),
    }
    let mut platform_options = VulkanPlatformSpecificOptions {
        required_instance_extensions: vec!["VK_EXT_headless_surface".to_string()],
        // The devices are asked whether they present to a headless surface, as a platform asks
        // about a window of its own.
        device_check_surface_factory: Some(Arc::new(|instance: &Arc<dyn IVulkanInstance>| Ok(create_headless_surface(instance)))),
        ..Default::default()
    };
    platform_options.set_khr_surface_factory(Arc::new(HeadlessSurfaceFactory));
    let Some(live) = live(TEST, platform_options, true) else { return };

    let context = live.graphics.create_context();
    let vulkan = vulkan_context(&context);
    assert!(vulkan.instance().enabled_extensions().iter().any(|name| name == "VK_KHR_surface"));
    assert!(vulkan.device().enabled_extensions().iter().any(|name| name == "VK_KHR_swapchain"));
    let features: &dyn IOptionalFeatureProvider = &*context;
    assert!(features.try_get_shared::<dyn IVulkanKhrSurfacePlatformSurfaceFactory>().is_some());

    let surface = Arc::new(TestSurface { size: Mutex::new(PixelSize::new(320, 200)) });
    let surfaces: Vec<Arc<dyn IPlatformRenderSurface>> = vec![surface.clone()];
    let target = vulkan.create_render_target(&surfaces);
    assert!(target.state().is_ready);

    let mut first_image = 0;
    // More frames than the display has slots for frames in flight, so that every slot is reused.
    for frame in 0..5 {
        let session = target.begin_draw();
        // The device is locked for the time of the frame.
        assert_ne!(vk::Handle::as_raw(vulkan.main_queue_handle()), 0);
        assert_eq!(session.size(), PixelSize::new(320, 200));
        assert_eq!(session.scaling(), 1.5);
        assert!(session.is_y_flipped());
        let info = session.image_info();
        assert_ne!(info.handle, 0);
        assert_eq!(info.pixel_size, PixelSize::new(320, 200));
        assert_eq!(info.layout, vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL.as_raw() as u32);
        let expected = if session.is_rgba() { vk::Format::R8G8B8A8_UNORM } else { vk::Format::B8G8R8A8_UNORM };
        assert_eq!(info.format, expected.as_raw() as u32);
        if frame == 0 {
            first_image = info.handle;
        } else {
            assert_eq!(info.handle, first_image, "the image is kept while the size is");
        }
        session.dispose();
        // Disposing twice presents once.
        session.dispose();
    }

    // The lock was released with the session.
    let device = vulkan.device();
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| device.main_queue_handle())).is_err());

    // The surface changes its size: the swap chain and the image follow.
    *surface.size.lock().unwrap() = PixelSize::new(400, 240);
    let session = target.begin_draw();
    assert_eq!(session.size(), PixelSize::new(400, 240));
    assert_eq!(session.image_info().pixel_size, PixelSize::new(400, 240));
    let usage = session.image_info().usage_flags;
    session.dispose();

    // A consumer asks for more usage flags (Graphite: input attachment): the next image has them, besides the
    // default ones.
    target.request_image_usage(vk::ImageUsageFlags::INPUT_ATTACHMENT.as_raw());
    let session = target.begin_draw();
    let flags = vk::ImageUsageFlags::from_raw(session.image_info().usage_flags);
    assert!(flags.contains(vk::ImageUsageFlags::INPUT_ATTACHMENT));
    assert!(flags.contains(vk::ImageUsageFlags::from_raw(usage)));
    session.dispose();

    target.dispose();
    context.dispose();
    device.dispose();
}

#[test]
fn an_offscreen_image_is_made_with_its_usage_without_a_command_and_released_on_another_thread() {
    let _guard = lock_live_tests();
    let Some(live) = live("offscreen image", Default::default(), false) else { return };
    let context = live.graphics.create_context();
    let vulkan = vulkan_context(&context);
    let lock = context.ensure_current();

    let input = vk::ImageUsageFlags::INPUT_ATTACHMENT;
    let image = crate::VulkanOffscreenImage::new(
        &*vulkan,
        PixelSize::new(96, 40),
        vk::Format::B8G8R8A8_UNORM.as_raw() as u32,
        input.as_raw(),
    )
    .unwrap();
    let info = image.image_info();
    assert_ne!(info.handle, 0);
    assert_ne!(info.memory_handle, 0);
    assert_eq!(info.view_handle, 0);
    assert!(info.memory_size >= 96 * 40 * 4);
    assert_eq!(info.pixel_size, PixelSize::new(96, 40));
    assert_eq!(info.format, vk::Format::B8G8R8A8_UNORM.as_raw() as u32);
    assert_eq!(info.layout, vk::ImageLayout::UNDEFINED.as_raw() as u32);
    assert_eq!(info.tiling, vk::ImageTiling::OPTIMAL.as_raw() as u32);
    assert_eq!((info.level_count, info.sample_count), (1, 1));
    let usage = vk::ImageUsageFlags::from_raw(info.usage_flags);
    assert!(usage.contains(input | vk::ImageUsageFlags::from_raw(crate::VulkanOffscreenImage::DEFAULT_USAGE)));
    assert!(crate::VulkanOffscreenImage::new(&*vulkan, PixelSize::new(0, 40), info.format, 0).is_err());

    // Nothing used the image: it is released on another thread.
    std::thread::spawn(move || drop(image)).join().unwrap();
    lock.dispose();
    context.dispose();
    vulkan.device().dispose();
}

fn external_objects(
    test: &str,
) -> Option<(Rc<dyn IPlatformGraphicsContext>, Rc<dyn IVulkanPlatformGraphicsContext>, Rc<dyn IVulkanContextExternalObjectsFeature>)>
{
    let live = live(test, Default::default(), false)?;
    let context = live.graphics.create_context();
    let vulkan = vulkan_context(&context);
    let features: &dyn IOptionalFeatureProvider = &*context;
    let Some(feature) = features.try_get::<dyn IVulkanContextExternalObjectsFeature>() else {
        eprintln!("{test}: passed over: the device lacks the extensions of the external objects feature");
        context.dispose();
        vulkan.device().dispose();
        return None;
    };
    Some((context, vulkan, feature))
}

/// The device of a context with the entry points of the bindings, for what
/// the tests create themselves.
fn ash_device(vulkan: &Rc<dyn IVulkanPlatformGraphicsContext>) -> ash::Device {
    let instance = vulkan.instance();
    let device = vulkan.device().handle();
    // SAFETY: the handle is the device of the context, and the lookup is
    // that of its instance.
    unsafe {
        ash::Device::load_with(
            |name| instance.get_device_proc_address(device, name.to_str().unwrap()) as *const c_void,
            vulkan.device_handle(),
        )
    }
}

fn ash_instance(vulkan: &Rc<dyn IVulkanPlatformGraphicsContext>) -> ash::Instance {
    let instance = vulkan.instance();
    let handle = instance.handle();
    // SAFETY: the handle is the instance of the context, and the lookup is
    // its own.
    unsafe {
        ash::Instance::load_with(
            |name| instance.get_instance_proc_address(handle, name.to_str().unwrap()) as *const c_void,
            vulkan.instance_handle(),
        )
    }
}

#[test]
fn the_external_objects_feature_names_what_it_imports() {
    let _guard = lock_live_tests();
    const TEST: &str = "external objects";
    let Some((context, vulkan, feature)) = external_objects(TEST) else { return };
    use ferroui_rendering_contracts::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities as Capabilities;
    if cfg!(windows) {
        assert_eq!(
            feature.supported_image_handle_types(),
            ["D3D11TextureNtHandle", "VulkanOpaqueNtHandle", "VulkanOpaqueKmtHandle", "D3D11TextureGlobalSharedHandle"]
        );
    } else {
        assert_eq!(feature.supported_image_handle_types(), ["VulkanOpaquePosixFileDescriptor"]);
        assert_eq!(feature.supported_semaphore_types(), ["VulkanOpaquePosixFileDescriptor"]);
    }
    for kind in feature.supported_image_handle_types() {
        let is_automatic = kind == "D3D11TextureNtHandle";
        let expected = if is_automatic { Capabilities::AUTOMATIC | Capabilities::SEMAPHORES } else { Capabilities::SEMAPHORES };
        assert_eq!(expected, feature.get_synchronization_capabilities(&kind), "{kind}");
    }
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        feature.get_synchronization_capabilities("IOSurfaceRef")
    }))
    .is_err());
    // A device has a universally unique identifier; the locally unique one exists on Windows.
    assert_eq!(feature.device_uuid().map(|uuid| uuid.len()), Some(16));
    if let Some(luid) = feature.device_luid() {
        assert_eq!(luid.len(), 8);
    }
    // A handle of another kind is refused before anything is asked of the device.
    let foreign: Rc<dyn ferroui_rendering_contracts::platform::IPlatformHandle> = Rc::new(PlatformHandle::new(1, Some("IOSurfaceRef")));
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = feature.import_semaphore(foreign.clone());
    }))
    .is_err());
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = feature.import_image(foreign.clone(), Default::default());
    }))
    .is_err());
    drop(feature);
    context.dispose();
    vulkan.device().dispose();
}

#[cfg(unix)]
#[test]
fn a_semaphore_exported_as_a_file_descriptor_is_imported_signalled_and_waited_for() {
    let _guard = lock_live_tests();
    const TEST: &str = "semaphore import";
    let Some((context, vulkan, feature)) = external_objects(TEST) else { return };
    let instance = ash_instance(&vulkan);
    let device = ash_device(&vulkan);
    let handle_type = vk::ExternalSemaphoreHandleTypeFlags::OPAQUE_FD;

    let query = vk::PhysicalDeviceExternalSemaphoreInfo::default().handle_type(handle_type);
    let mut properties = vk::ExternalSemaphoreProperties::default();
    // SAFETY: the structures are complete and outlive the call.
    unsafe {
        instance.get_physical_device_external_semaphore_properties(
            vulkan.physical_device_handle(),
            &query,
            &mut properties,
        )
    };
    let needed = vk::ExternalSemaphoreFeatureFlags::EXPORTABLE | vk::ExternalSemaphoreFeatureFlags::IMPORTABLE;
    if !properties.external_semaphore_features.contains(needed) {
        eprintln!("{TEST}: passed over: the device neither exports nor imports opaque file descriptors of semaphores");
        drop(feature);
        context.dispose();
        vulkan.device().dispose();
        return;
    }

    let lock = context.ensure_current();
    let mut export = vk::ExportSemaphoreCreateInfo::default().handle_types(handle_type);
    let create_info = vk::SemaphoreCreateInfo::default().push_next(&mut export);
    // SAFETY: the device is that of the context, locked by this thread; the
    // structures are complete.
    let exported = unsafe { device.create_semaphore(&create_info, None) }.unwrap();
    let fns = ash::khr::external_semaphore_fd::Device::new(&instance, &device);
    let get = vk::SemaphoreGetFdInfoKHR::default().semaphore(exported).handle_type(handle_type);
    // SAFETY: as above.
    let fd = unsafe { fns.get_semaphore_fd(&get) }.unwrap();

    let handle = Rc::new(PlatformHandle::new(
        fd as isize,
        Some(KnownPlatformGraphicsExternalSemaphoreHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR),
    ));
    let imported = feature.import_semaphore(handle);
    assert_ne!(imported.handle(), 0);
    assert_ne!(imported.handle(), vk::Handle::as_raw(exported));

    // A batch signals the semaphore, a second one waits for it: both run to their end.
    imported.submit_signal_semaphore();
    imported.submit_wait_semaphore();
    assert_eq!(vulkan.device_api().device_wait_idle(vulkan.device_handle()), vk::Result::SUCCESS);

    imported.dispose();
    assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| imported.handle())).is_err());
    // SAFETY: nothing uses the semaphore anymore.
    unsafe { device.destroy_semaphore(exported, None) };
    lock.dispose();
    drop(feature);
    context.dispose();
    vulkan.device().dispose();
}

#[cfg(unix)]
#[test]
fn the_memory_of_an_image_exported_as_a_file_descriptor_is_imported() {
    let _guard = lock_live_tests();
    const TEST: &str = "image import";
    let Some((context, vulkan, feature)) = external_objects(TEST) else { return };
    let instance = ash_instance(&vulkan);
    let device = ash_device(&vulkan);
    let handle_type = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;
    let format = vk::Format::R8G8B8A8_UNORM;
    let usage = vk::ImageUsageFlags::COLOR_ATTACHMENT
        | vk::ImageUsageFlags::TRANSFER_DST
        | vk::ImageUsageFlags::TRANSFER_SRC
        | vk::ImageUsageFlags::SAMPLED;
    let flags = vk::ImageCreateFlags::MUTABLE_FORMAT;

    let mut external_query = vk::PhysicalDeviceExternalImageFormatInfo::default().handle_type(handle_type);
    let query = vk::PhysicalDeviceImageFormatInfo2::default()
        .format(format)
        .ty(vk::ImageType::TYPE_2D)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(usage)
        .flags(flags)
        .push_next(&mut external_query);
    let mut external_properties = vk::ExternalImageFormatProperties::default();
    let mut properties = vk::ImageFormatProperties2::default().push_next(&mut external_properties);
    // SAFETY: the structures are complete and outlive the call.
    let supported = unsafe {
        instance.get_physical_device_image_format_properties2(vulkan.physical_device_handle(), &query, &mut properties)
    };
    let needed = vk::ExternalMemoryFeatureFlags::EXPORTABLE | vk::ExternalMemoryFeatureFlags::IMPORTABLE;
    if supported.is_err() || !external_properties.external_memory_properties.external_memory_features.contains(needed) {
        eprintln!("{TEST}: passed over: the device neither exports nor imports opaque file descriptors of image memory");
        drop(feature);
        context.dispose();
        vulkan.device().dispose();
        return;
    }

    let lock = context.ensure_current();
    let size = PixelSize::new(32, 16);
    let mut external = vk::ExternalMemoryImageCreateInfo::default().handle_types(handle_type);
    let image_info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(format)
        .extent(vk::Extent3D { width: 32, height: 16, depth: 1 })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(usage)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .flags(flags)
        .push_next(&mut external);
    // SAFETY: the device is that of the context, locked by this thread; the
    // structures are complete. The same holds for the calls below.
    let image = unsafe { device.create_image(&image_info, None) }.unwrap();
    let requirements = unsafe { device.get_image_memory_requirements(image) };
    let memory_properties = unsafe { instance.get_physical_device_memory_properties(vulkan.physical_device_handle()) };
    let memory_type = crate::interop::VulkanMemoryHelper::find_suitable_memory_type_index_in(
        &memory_properties,
        requirements.memory_type_bits,
        vk::MemoryPropertyFlags::DEVICE_LOCAL,
    );
    assert!(memory_type >= 0);
    let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(handle_type);
    let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
    let allocate_info = vk::MemoryAllocateInfo::default()
        .allocation_size(requirements.size)
        .memory_type_index(memory_type as u32)
        .push_next(&mut export)
        .push_next(&mut dedicated);
    let memory = unsafe { device.allocate_memory(&allocate_info, None) }.unwrap();
    unsafe { device.bind_image_memory(image, memory, 0) }.unwrap();
    let fns = ash::khr::external_memory_fd::Device::new(&instance, &device);
    let get = vk::MemoryGetFdInfoKHR::default().memory(memory).handle_type(handle_type);
    let fd = unsafe { fns.get_memory_fd(&get) }.unwrap();

    let handle = Rc::new(PlatformHandle::new(
        fd as isize,
        Some(KnownPlatformGraphicsExternalImageHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR),
    ));
    let properties = PlatformGraphicsExternalImageProperties {
        width: size.width,
        height: size.height,
        format: PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm,
        memory_size: requirements.size,
        memory_offset: 0,
        top_left_origin: true,
        ..Default::default()
    };
    let imported = feature.import_image(handle, properties.clone());
    let info = imported.info();
    assert_ne!(info.handle, 0);
    assert_ne!(info.handle, vk::Handle::as_raw(image));
    assert_ne!(info.memory_handle, 0);
    assert_eq!(info.memory_size, requirements.size);
    assert_eq!(info.pixel_size, size);
    assert_eq!(info.format, format.as_raw() as u32);
    assert_eq!(info.level_count, 1);
    assert_eq!(info.layout, vk::ImageLayout::TRANSFER_SRC_OPTIMAL.as_raw() as u32);

    // A size that is not the size the device computes is refused, and so is an offset.
    let wrong = PlatformGraphicsExternalImageProperties { memory_size: requirements.size + 1, ..properties };
    let fd = unsafe { fns.get_memory_fd(&get) }.unwrap();
    let handle = Rc::new(PlatformHandle::new(
        fd as isize,
        Some(KnownPlatformGraphicsExternalImageHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR),
    ));
    let refused = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = feature.import_image(handle, wrong);
    }));
    let message = refused.err().and_then(|payload| payload.downcast_ref::<String>().cloned());
    assert_eq!(message.as_deref(), Some("Invalid memory size"));
    // The descriptor that was not imported is still owned here.
    // SAFETY: the descriptor was returned by the device and given to nobody.
    unsafe { libc_close(fd) };

    assert_eq!(vulkan.device_api().device_wait_idle(vulkan.device_handle()), vk::Result::SUCCESS);
    imported.dispose();
    unsafe {
        device.destroy_image(image, None);
        device.free_memory(memory, None);
    }
    lock.dispose();
    drop(feature);
    context.dispose();
    vulkan.device().dispose();
}

/// A texture of Direct3D 11 is seen by the device through both kinds of handles it can be shared by:
/// what was drawn into it before is read from the imported image.
#[cfg(windows)]
#[test]
fn a_texture_of_direct3d_11_is_imported_by_both_kinds_of_shared_handles() {
    use windows::core::{Interface, BOOL, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
    use windows::Win32::Graphics::Dxgi::*;

    const WIDTH: u32 = 32;
    const HEIGHT: u32 = 16;
    const PIXEL: [u8; 4] = [200, 100, 50, 255];

    let _guard = lock_live_tests();
    const TEST: &str = "texture of Direct3D 11";
    let Some((context, vulkan, feature)) = external_objects(TEST) else { return };
    let luid = feature.device_luid().map(|luid| luid.to_vec());
    // SAFETY: the interfaces are alive as long as they are used, and the structures are complete.
    let made = unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().unwrap();
        let adapter = (0..).map_while(|index| factory.EnumAdapters1(index).ok()).find(|adapter| {
            let id = adapter.GetDesc1().unwrap().AdapterLuid;
            luid.as_deref() == Some(&[id.LowPart.to_le_bytes(), id.HighPart.to_le_bytes()].concat()[..])
        });
        adapter.map(|adapter| {
            let (mut device, mut immediate) = (None, None);
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                Default::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut immediate),
            )
            .unwrap();
            (device.unwrap(), immediate.unwrap())
        })
    };
    let Some((d3d, immediate)) = made else {
        eprintln!("{TEST}: passed over: Direct3D 11 has no adapter with the identifier of the device");
        drop(feature);
        context.dispose();
        vulkan.device().dispose();
        return;
    };

    let instance = ash_instance(&vulkan);
    let device = ash_device(&vulkan);
    let lock = context.ensure_current();
    let pixels = PIXEL.repeat((WIDTH * HEIGHT) as usize);
    for is_nt in [true, false] {
        let kind = if is_nt {
            KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE
        } else {
            KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE
        };
        let shared = if is_nt {
            D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0
        } else {
            D3D11_RESOURCE_MISC_SHARED.0
        };
        // SAFETY: as above; the initial data is read by the call.
        let (texture, handle) = unsafe {
            let description = D3D11_TEXTURE2D_DESC {
                Width: WIDTH,
                Height: HEIGHT,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_SHADER_RESOURCE.0 | D3D11_BIND_RENDER_TARGET.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: shared as u32,
            };
            let data =
                D3D11_SUBRESOURCE_DATA { pSysMem: pixels.as_ptr().cast(), SysMemPitch: WIDTH * 4, SysMemSlicePitch: 0 };
            let (mut texture, mut query) = (None, None);
            d3d.CreateTexture2D(&description, Some(&data), Some(&mut texture)).unwrap();
            let texture: ID3D11Texture2D = texture.unwrap();
            // The pixels are there before another device looks at them.
            d3d.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut query)).unwrap();
            let query = query.unwrap();
            immediate.End(&query);
            immediate.Flush();
            let mut is_done = BOOL(0);
            while !is_done.as_bool() {
                immediate.GetData(&query, Some((&raw mut is_done).cast()), size_of::<BOOL>() as u32, 0).unwrap();
                std::thread::yield_now();
            }
            let handle: HANDLE = if is_nt {
                let access = DXGI_SHARED_RESOURCE_READ.0 | DXGI_SHARED_RESOURCE_WRITE.0;
                texture.cast::<IDXGIResource1>().unwrap().CreateSharedHandle(None, access, PCWSTR::null()).unwrap()
            } else {
                texture.cast::<IDXGIResource>().unwrap().GetSharedHandle().unwrap()
            };
            (texture, handle)
        };

        let imported = feature.import_image(
            Rc::new(PlatformHandle::new(handle.0 as isize, Some(kind))),
            PlatformGraphicsExternalImageProperties {
                width: WIDTH as i32,
                height: HEIGHT as i32,
                format: PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm,
                top_left_origin: true,
                ..Default::default()
            },
        );
        let info = imported.info();
        assert_ne!((0, 0), (info.handle, info.memory_handle), "{kind}");
        assert_eq!(vk::Format::B8G8R8A8_UNORM.as_raw() as u32, info.format, "{kind}");
        // SAFETY: the device is that of the context, locked by this thread, and it is idle when what was made here ends.
        let read = unsafe {
            let size = u64::from(WIDTH * HEIGHT * 4);
            let info_of_buffer = vk::BufferCreateInfo::default().size(size).usage(vk::BufferUsageFlags::TRANSFER_DST);
            let buffer = device.create_buffer(&info_of_buffer, None).unwrap();
            let needs = device.get_buffer_memory_requirements(buffer);
            let memory_type = crate::interop::VulkanMemoryHelper::find_suitable_memory_type_index_in(
                &instance.get_physical_device_memory_properties(vulkan.physical_device_handle()),
                needs.memory_type_bits,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            );
            let allocation = vk::MemoryAllocateInfo::default().allocation_size(needs.size).memory_type_index(memory_type as u32);
            let memory = device.allocate_memory(&allocation, None).unwrap();
            device.bind_buffer_memory(buffer, memory, 0).unwrap();
            let family = vulkan.graphics_queue_family_index();
            let pool = device.create_command_pool(&vk::CommandPoolCreateInfo::default().queue_family_index(family), None).unwrap();
            let commands = device
                .allocate_command_buffers(&vk::CommandBufferAllocateInfo::default().command_pool(pool).command_buffer_count(1))
                .unwrap()[0];
            device
                .begin_command_buffer(
                    commands,
                    &vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .unwrap();
            let layers = vk::ImageSubresourceLayers::default().aspect_mask(vk::ImageAspectFlags::COLOR).layer_count(1);
            let range = vk::ImageSubresourceRange::default().aspect_mask(vk::ImageAspectFlags::COLOR).level_count(1).layer_count(1);
            let image = vk::Handle::from_raw(info.handle);
            let to_be_read = vk::ImageMemoryBarrier::default()
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                .old_layout(vk::ImageLayout::from_raw(info.layout as i32))
                .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(image)
                .subresource_range(range);
            device.cmd_pipeline_barrier(
                commands,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[to_be_read],
            );
            let copy = vk::BufferImageCopy::default()
                .image_subresource(layers)
                .image_extent(vk::Extent3D { width: WIDTH, height: HEIGHT, depth: 1 });
            device.cmd_copy_image_to_buffer(commands, image, vk::ImageLayout::TRANSFER_SRC_OPTIMAL, buffer, &[copy]);
            device.end_command_buffer(commands).unwrap();
            let submitted = [commands];
            device
                .queue_submit(
                    vulkan.main_queue_handle(),
                    &[vk::SubmitInfo::default().command_buffers(&submitted)],
                    vk::Fence::null(),
                )
                .unwrap();
            device.device_wait_idle().unwrap();
            let bytes = device.map_memory(memory, 0, size, vk::MemoryMapFlags::empty()).unwrap();
            let read = std::slice::from_raw_parts(bytes.cast::<u8>(), size as usize).to_vec();
            device.unmap_memory(memory);
            device.destroy_command_pool(pool, None);
            device.destroy_buffer(buffer, None);
            device.free_memory(memory, None);
            read
        };
        assert!(read == pixels, "{kind}: the first pixel is {:?}", &read[..4]);
        imported.dispose();
        if is_nt {
            // SAFETY: the handle was made for this test, which is its only owner. The other kind is not one to close.
            unsafe { CloseHandle(handle) }.unwrap();
        }
        drop(texture);
    }
    lock.dispose();
    drop(feature);
    context.dispose();
    vulkan.device().dispose();
}

#[cfg(unix)]
unsafe fn libc_close(fd: i32) {
    extern "C" {
        fn close(fd: i32) -> i32;
    }
    // SAFETY: the caller owns the descriptor.
    unsafe { close(fd) };
}
