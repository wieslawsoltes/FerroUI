use crate::interop::{VulkanCommandBufferPool, VulkanImageBase, VulkanMemoryHelper, VulkanSemaphore};
use crate::{
    IVulkanContextExternalObjectsFeature, IVulkanExternalImage, IVulkanExternalSemaphore,
    IVulkanPlatformGraphicsContext, VulkanError, VulkanExceptionExtensions, VulkanImageInfo,
    VulkanResultExtensions,
};
use ash::vk;
use ferroui_rendering_contracts::platform::{
    IPlatformHandle, KnownPlatformGraphicsExternalImageHandleTypes, KnownPlatformGraphicsExternalSemaphoreHandleTypes,
    PlatformGraphicsExternalImageFormat, PlatformGraphicsExternalImageProperties,
};
use ferroui_rendering_contracts::rendering::composition::frames::GpuCompletion;
use ferroui_rendering_contracts::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities;
use ferroui_rendering_contracts::PixelSize;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Imports images and semaphores into the device of a context, through the
/// external memory and external semaphore extensions of Vulkan.
pub(crate) struct VulkanExternalObjectsFeature {
    context: Rc<dyn IVulkanPlatformGraphicsContext>,
    pool: Rc<VulkanCommandBufferPool>,
    supported_image_handle_types: Vec<String>,
    supported_semaphore_types: Vec<String>,
    device_uuid: Option<Vec<u8>>,
    device_luid: Option<Vec<u8>>,
}

const REQUIRED_COMMON_DEVICE_EXTENSIONS: [&str; 3] =
    ["VK_KHR_external_memory", "VK_KHR_external_semaphore", "VK_KHR_dedicated_allocation"];

const REQUIRED_LINUX_DEVICE_EXTENSIONS: [&str; 5] = [
    REQUIRED_COMMON_DEVICE_EXTENSIONS[0],
    REQUIRED_COMMON_DEVICE_EXTENSIONS[1],
    REQUIRED_COMMON_DEVICE_EXTENSIONS[2],
    "VK_KHR_external_semaphore_fd",
    "VK_KHR_external_memory_fd",
];

const REQUIRED_WIN32_DEVICE_EXTENSIONS: [&str; 5] = [
    REQUIRED_COMMON_DEVICE_EXTENSIONS[0],
    REQUIRED_COMMON_DEVICE_EXTENSIONS[1],
    REQUIRED_COMMON_DEVICE_EXTENSIONS[2],
    "VK_KHR_external_semaphore_win32",
    "VK_KHR_external_memory_win32",
];

impl VulkanExternalObjectsFeature {
    /// The instance extensions the feature needs.
    pub const REQUIRED_INSTANCE_EXTENSIONS: &'static [&'static str] = &[
        "VK_KHR_get_physical_device_properties2",
        "VK_KHR_external_memory_capabilities",
        "VK_KHR_external_semaphore_capabilities",
    ];

    /// The device extensions the feature needs on this system: handles are
    /// file descriptors, or Windows handles on Windows.
    pub fn required_device_extensions() -> &'static [&'static str] {
        Self::required_device_extensions_for(cfg!(windows))
    }

    pub(crate) fn required_device_extensions_for(windows: bool) -> &'static [&'static str] {
        if windows {
            &REQUIRED_WIN32_DEVICE_EXTENSIONS
        } else {
            &REQUIRED_LINUX_DEVICE_EXTENSIONS
        }
    }

    /// The handle types of images and of semaphores the feature imports on
    /// a system.
    pub(crate) fn supported_types_for(windows: bool) -> (Vec<String>, Vec<String>) {
        if windows {
            (
                vec![
                    KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE.to_string(),
                    KnownPlatformGraphicsExternalImageHandleTypes::VULKAN_OPAQUE_NT_HANDLE.to_string(),
                    KnownPlatformGraphicsExternalImageHandleTypes::VULKAN_OPAQUE_KMT_HANDLE.to_string(),
                    KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE.to_string(),
                ],
                vec![
                    KnownPlatformGraphicsExternalSemaphoreHandleTypes::VULKAN_OPAQUE_NT_HANDLE.to_string(),
                    KnownPlatformGraphicsExternalSemaphoreHandleTypes::VULKAN_OPAQUE_KMT_HANDLE.to_string(),
                    KnownPlatformGraphicsExternalSemaphoreHandleTypes::DIRECT3D12_FENCE_NT_HANDLE.to_string(),
                ],
            )
        } else {
            // An `AHardwareBuffer*` is added by `new` where the device has the extensions for it. The
            // GPUs of Skia import one by `VulkanAhbImporter`, which asks the buffer for its size.
            (
                vec![KnownPlatformGraphicsExternalImageHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR.to_string()],
                vec![
                    KnownPlatformGraphicsExternalSemaphoreHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR.to_string(),
                ],
            )
        }
    }

    /// Creates the feature of `context`, whose instance and device have the
    /// required extensions.
    pub fn new(context: Rc<dyn IVulkanPlatformGraphicsContext>) -> Result<Self, VulkanError> {
        let (mut supported_image_handle_types, mut supported_semaphore_types) = Self::supported_types_for(cfg!(windows));
        let enabled_ext = context.device().enabled_extensions();
        let ahb_caps = crate::android_hardware_buffer::AndroidHardwareBufferCapabilities::from_enabled_extensions(
            &enabled_ext,
        );
        if ahb_caps.supports_ahb_import {
            supported_image_handle_types
                .push(KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER.to_string());
            let sync_fd = KnownPlatformGraphicsExternalSemaphoreHandleTypes::ANDROID_SYNC_FD.to_string();
            if !supported_semaphore_types.contains(&sync_fd) {
                supported_semaphore_types.push(sync_fd);
            }
        }

        let mut physical_device_id_properties = vk::PhysicalDeviceIDProperties::default();
        {
            let mut physical_device_properties2 =
                vk::PhysicalDeviceProperties2::default().push_next(&mut physical_device_id_properties);
            context
                .instance_api()
                .get_physical_device_properties2(context.physical_device_handle(), &mut physical_device_properties2);
        }

        let device_luid = non_zero(&physical_device_id_properties.device_luid);
        let device_uuid = non_zero(&physical_device_id_properties.device_uuid);

        let pool = VulkanCommandBufferPool::new(context.clone(), true)?;
        Ok(Self { context, pool, supported_image_handle_types, supported_semaphore_types, device_uuid, device_luid })
    }

    /// Frees what the feature created on the device. The reference leaves
    /// that to the end of the process.
    pub fn dispose(&self) {
        self.pool.dispose();
    }
}

/// The bytes of an identifier, unless all of them are zero.
fn non_zero(bytes: &[u8]) -> Option<Vec<u8>> {
    bytes.iter().any(|b| *b != 0).then(|| bytes.to_vec())
}

/// The Vulkan handle type of a semaphore handle of a kind the framework
/// names.
pub(crate) fn semaphore_handle_type(handle_descriptor: Option<&str>) -> Option<vk::ExternalSemaphoreHandleTypeFlags> {
    match handle_descriptor? {
        KnownPlatformGraphicsExternalSemaphoreHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR => {
            Some(vk::ExternalSemaphoreHandleTypeFlags::OPAQUE_FD)
        }
        KnownPlatformGraphicsExternalSemaphoreHandleTypes::ANDROID_SYNC_FD => {
            Some(vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD)
        }
        KnownPlatformGraphicsExternalSemaphoreHandleTypes::VULKAN_OPAQUE_KMT_HANDLE => {
            Some(vk::ExternalSemaphoreHandleTypeFlags::OPAQUE_WIN32_KMT)
        }
        KnownPlatformGraphicsExternalSemaphoreHandleTypes::VULKAN_OPAQUE_NT_HANDLE => {
            Some(vk::ExternalSemaphoreHandleTypeFlags::OPAQUE_WIN32)
        }
        KnownPlatformGraphicsExternalSemaphoreHandleTypes::DIRECT3D12_FENCE_NT_HANDLE => {
            Some(vk::ExternalSemaphoreHandleTypeFlags::D3D12_FENCE)
        }
        _ => None,
    }
}

/// The Vulkan handle type of an image handle of a kind the framework
/// names.
pub(crate) fn memory_handle_type(handle_descriptor: Option<&str>) -> Option<vk::ExternalMemoryHandleTypeFlags> {
    match handle_descriptor? {
        KnownPlatformGraphicsExternalImageHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR => {
            Some(vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD)
        }
        KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR => {
            Some(vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT)
        }
        KnownPlatformGraphicsExternalImageHandleTypes::VULKAN_OPAQUE_KMT_HANDLE => {
            Some(vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32_KMT)
        }
        KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE => {
            Some(vk::ExternalMemoryHandleTypeFlags::D3D11_TEXTURE)
        }
        KnownPlatformGraphicsExternalImageHandleTypes::VULKAN_OPAQUE_NT_HANDLE => {
            Some(vk::ExternalMemoryHandleTypeFlags::OPAQUE_WIN32)
        }
        KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_GLOBAL_SHARED_HANDLE => {
            Some(vk::ExternalMemoryHandleTypeFlags::D3D11_TEXTURE_KMT)
        }
        KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER => {
            Some(vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID)
        }
        _ => None,
    }
}

/// The Vulkan format of an image format the framework names.
pub(crate) fn image_format(format: PlatformGraphicsExternalImageFormat) -> vk::Format {
    match format {
        PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm => vk::Format::B8G8R8A8_UNORM,
        PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm => vk::Format::R8G8B8A8_UNORM,
    }
}

fn supports(types: &[String], handle_descriptor: Option<&str>) -> bool {
    handle_descriptor.is_some_and(|descriptor| types.iter().any(|x| x == descriptor))
}

impl IVulkanContextExternalObjectsFeature for VulkanExternalObjectsFeature {
    fn supported_image_handle_types(&self) -> Vec<String> {
        self.supported_image_handle_types.clone()
    }

    fn supported_semaphore_types(&self) -> Vec<String> {
        self.supported_semaphore_types.clone()
    }

    fn device_uuid(&self) -> Option<Vec<u8>> {
        self.device_uuid.clone()
    }

    fn device_luid(&self) -> Option<Vec<u8>> {
        self.device_luid.clone()
    }

    fn get_synchronization_capabilities(
        &self,
        image_handle_type: &str,
    ) -> CompositionGpuImportedImageSynchronizationCapabilities {
        if !supports(&self.supported_image_handle_types, Some(image_handle_type)) {
            ferroui_rendering_contracts::refuse!(
                Argument,
                return CompositionGpuImportedImageSynchronizationCapabilities::default(),
                "Value does not fall within the expected range."
            );
        }
        // No keyed mutex: no snapshot of these images takes one.
        if image_handle_type == KnownPlatformGraphicsExternalImageHandleTypes::D3D11_TEXTURE_NT_HANDLE {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC
                | CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES;
        }
        CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES
    }

    fn import_image(
        &self,
        handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<dyn IVulkanExternalImage> {
        if !supports(&self.supported_image_handle_types, handle.handle_descriptor()) {
            ferroui_rendering_contracts::refuse!(
                NotSupported,
                return Rc::new(ImportedImage::none(&self.context, &self.pool)),
                "Specified method is not supported."
            );
        }

        match ImportedImage::new(self.context.clone(), self.pool.clone(), handle, properties) {
            Ok(image) => Rc::new(image),
            Err(error) => {
                ferroui_rendering_contracts::refuse!(
                    State,
                    Rc::new(ImportedImage::none(&self.context, &self.pool)),
                    "{error}"
                )
            }
        }
    }

    fn import_semaphore(&self, handle: Rc<dyn IPlatformHandle>) -> Rc<dyn IVulkanExternalSemaphore> {
        let imported = |semaphore: Option<VulkanSemaphore>| {
            Rc::new(ImportedSemaphore { context: self.context.clone(), pool: self.pool.clone(), sem: RefCell::new(semaphore) })
        };
        let type_bit = supports(&self.supported_semaphore_types, handle.handle_descriptor())
            .then(|| semaphore_handle_type(handle.handle_descriptor()))
            .flatten();
        let Some(type_bit) = type_bit else {
            ferroui_rendering_contracts::refuse!(NotSupported, return imported(None), "Specified method is not supported.")
        };

        let semaphore = match VulkanSemaphore::new(self.context.clone()) {
            Ok(semaphore) => semaphore,
            Err(error) => ferroui_rendering_contracts::refuse!(State, return imported(None), "{error}"),
        };
        let api = self.context.device_api();
        let device = self.context.device_handle();
        let descriptor = handle.handle_descriptor();
        let is_fd = descriptor
            == Some(KnownPlatformGraphicsExternalSemaphoreHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR)
            || descriptor == Some(KnownPlatformGraphicsExternalSemaphoreHandleTypes::ANDROID_SYNC_FD);
        let result = if is_fd {
            // Per Vulkan 1.4 Section 7.4, SYNC_FD semaphore imports require TEMPORARY permanence.
            let flags = if type_bit == vk::ExternalSemaphoreHandleTypeFlags::SYNC_FD {
                vk::SemaphoreImportFlags::TEMPORARY
            } else {
                vk::SemaphoreImportFlags::empty()
            };
            let info = vk::ImportSemaphoreFdInfoKHR::default()
                .fd(handle.handle() as i32)
                .handle_type(type_bit)
                .flags(flags)
                .semaphore(semaphore.handle());
            api.import_semaphore_fd_khr(device, &info).throw_on_error("vkImportSemaphoreFdKHR")
        } else {
            let info = vk::ImportSemaphoreWin32HandleInfoKHR::default()
                .handle(handle.handle() as vk::HANDLE)
                .handle_type(type_bit)
                .semaphore(semaphore.handle());
            api.import_semaphore_win32_handle_khr(device, &info).throw_on_error("vkImportSemaphoreWin32HandleKHR")
        };
        if let Err(error) = result {
            semaphore.dispose();
            ferroui_rendering_contracts::refuse!(State, return imported(None), "{error}");
        }
        imported(Some(semaphore))
    }
}

struct ImportedSemaphore {
    context: Rc<dyn IVulkanPlatformGraphicsContext>,
    pool: Rc<VulkanCommandBufferPool>,
    sem: RefCell<Option<VulkanSemaphore>>,
}

impl ImportedSemaphore {
    fn submit_semaphore(&self, wait: bool, signal: bool) -> Result<(), VulkanError> {
        let sem = self.sem.borrow();
        let buf = self.pool.create_command_buffer()?;
        buf.begin_recording()?;
        // Kept broad (reviewed with the precise barriers of the present path): the semaphore orders this queue
        // against work of another API or process on memory this device imports, and which stages that work and the
        // next user of the memory use is not known here. It is one submission per external synchronization, not a
        // barrier of the present path.
        self.context.device_api().cmd_pipeline_barrier(
            buf.handle(),
            vk::PipelineStageFlags::ALL_COMMANDS,
            vk::PipelineStageFlags::ALL_COMMANDS,
            vk::DependencyFlags::empty(),
            &[],
        );
        buf.end_recording()?;
        let semaphore: Option<&VulkanSemaphore> = sem.as_ref();
        let semaphores = semaphore.as_slice();
        let wait = if wait { semaphores } else { &[] };
        let signal = if signal { semaphores } else { &[] };
        buf.submit_with(wait, &[vk::PipelineStageFlags::ALL_GRAPHICS], signal, None)
    }
}

impl IVulkanExternalSemaphore for ImportedSemaphore {
    fn handle(&self) -> u64 {
        match self.sem.borrow().as_ref() {
            Some(sem) => vk::Handle::as_raw(sem.handle()),
            None => panic!("Cannot access a disposed object.\nObject name: 'ImportedSemaphore'."),
        }
    }

    fn submit_wait_semaphore(&self) {
        if let Err(error) = self.submit_semaphore(true, false) {
            ferroui_rendering_contracts::refuse!(State, (), "{error}");
        }
    }

    fn submit_signal_semaphore(&self) {
        if let Err(error) = self.submit_semaphore(false, true) {
            ferroui_rendering_contracts::refuse!(State, (), "{error}");
        }
    }

    fn dispose(&self) {
        if let Some(sem) = self.sem.borrow_mut().take() {
            sem.dispose();
        }
    }
}

struct ImportedImage {
    base: VulkanImageBase,
}

impl ImportedImage {
    /// An image without anything, for a refused import. Only the library of a binding goes on after a refusal.
    #[allow(dead_code)]
    fn none(context: &Rc<dyn IVulkanPlatformGraphicsContext>, pool: &Rc<VulkanCommandBufferPool>) -> Self {
        let size = PixelSize::new(0, 0);
        Self { base: VulkanImageBase::new(context.clone(), pool.clone(), vk::Format::UNDEFINED, size, 1) }
    }

    fn new(
        context: Rc<dyn IVulkanPlatformGraphicsContext>,
        command_buffer_pool: Rc<VulkanCommandBufferPool>,
        import_handle: Rc<dyn IPlatformHandle>,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Result<Self, VulkanError> {
        let base = VulkanImageBase::new(
            context.clone(),
            command_buffer_pool,
            image_format(properties.format),
            PixelSize::new(properties.width, properties.height),
            1,
        );
        let type_bit = memory_handle_type(import_handle.handle_descriptor())
            .unwrap_or_else(|| panic!("Specified method is not supported."));
        let mut external_alloc = vk::ExternalMemoryImageCreateInfo::default().handle_types(type_bit);

        let is_d3d11 = matches!(
            type_bit,
            vk::ExternalMemoryHandleTypeFlags::D3D11_TEXTURE | vk::ExternalMemoryHandleTypeFlags::D3D11_TEXTURE_KMT
        );
        let create_memory = |image: vk::Image, size: u64, memory_type_bits: u32| {
            let handle = &import_handle;

            if properties.memory_offset != 0 {
                return Err(VulkanError::new("Invalid memory offset"));
            }
            if !is_d3d11 && properties.memory_size != size {
                return Err(VulkanError::new("Invalid memory size"));
            }

            let mut allowed_bits = memory_type_bits;
            if is_d3d11 {
                let mut handle_props = vk::MemoryWin32HandlePropertiesKHR::default();
                context
                    .device_api()
                    .get_memory_win32_handle_properties_khr(
                        context.device_handle(),
                        type_bit,
                        handle.handle() as vk::HANDLE,
                        &mut handle_props,
                    )
                    .throw_on_error("vkGetMemoryWin32HandlePropertiesKHR")?;
                allowed_bits &= handle_props.memory_type_bits;
                if allowed_bits == 0 {
                    return Err(VulkanError::new("No Vulkan memory type accepts the handle of the D3D11 texture"));
                }
            }

            let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);

            let is_posix_handle = matches!(
                handle.handle_descriptor(),
                Some(
                    KnownPlatformGraphicsExternalImageHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR
                        | KnownPlatformGraphicsExternalImageHandleTypes::DMA_BUF_FILE_DESCRIPTOR
                )
            );
            let is_ahb_handle = handle.handle_descriptor()
                == Some(KnownPlatformGraphicsExternalImageHandleTypes::ANDROID_HARDWARE_BUFFER);
            let mut win32_info = vk::ImportMemoryWin32HandleInfoKHR::default()
                .handle(handle.handle() as vk::HANDLE)
                .handle_type(type_bit);
            let mut posix_info = vk::ImportMemoryFdInfoKHR::default()
                .handle_type(type_bit)
                .fd(if is_posix_handle { handle.handle() as i32 } else { 0 });
            let mut ahb_info = vk::ImportAndroidHardwareBufferInfoANDROID::default()
                .buffer(if is_ahb_handle { handle.handle() as *mut vk::AHardwareBuffer } else { std::ptr::null_mut() });

            let memory_type_index = if is_d3d11 {
                find_memory_type_or_any(&*context, allowed_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)
            } else {
                VulkanMemoryHelper::find_suitable_memory_type_index(
                    &*context,
                    allowed_bits,
                    vk::MemoryPropertyFlags::DEVICE_LOCAL,
                ) as u32
            };

            let memory_allocate_info = vk::MemoryAllocateInfo::default()
                .allocation_size(size)
                .memory_type_index(memory_type_index)
                .push_next(&mut dedicated);
            let memory_allocate_info = if is_ahb_handle {
                memory_allocate_info.push_next(&mut ahb_info)
            } else if is_posix_handle {
                memory_allocate_info.push_next(&mut posix_info)
            } else {
                memory_allocate_info.push_next(&mut win32_info)
            };

            context
                .device_api()
                .allocate_memory(context.device_handle(), &memory_allocate_info)
                .throw_on_error("vkAllocateMemory")
        };

        base.initialize(Some(&mut external_alloc), Some(&create_memory))?;
        if is_d3d11 {
            // A D3D11 texture shared by a handle starts in COMMON (GENERAL in Vulkan) and
            // must not be transitioned from UNDEFINED (which may discard its contents).
            base.set_current_layout(
                properties
                    .vulkan_properties
                    .map_or(vk::ImageLayout::GENERAL, |vulkan_properties| vk::ImageLayout::from_raw(vulkan_properties.layout)),
            );
        } else {
            base.set_current_layout(
                properties
                    .vulkan_properties
                    .map_or(vk::ImageLayout::UNDEFINED, |vulkan_properties| vk::ImageLayout::from_raw(vulkan_properties.layout)),
            );
            base.transition_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL, vk::AccessFlags::TRANSFER_READ)?;
        }
        Ok(Self { base })
    }
}

fn find_memory_type_or_any(
    context: &dyn IVulkanPlatformGraphicsContext,
    allowed_bits: u32,
    preferred: vk::MemoryPropertyFlags,
) -> u32 {
    let props = context
        .instance_api()
        .get_physical_device_memory_properties(context.physical_device_handle());
    for index in 0..props.memory_type_count {
        if (allowed_bits & (1 << index)) != 0
            && props.memory_types[index as usize].property_flags.contains(preferred)
        {
            return index;
        }
    }
    allowed_bits.trailing_zeros()
}

/// Non-blocking Vulkan queue fence completion queue for shared GPU frame retirement.
///
/// Each flushed frame that drew one or more leased frames schedules a `VkFence` on the context's
/// main queue. Polling checks `vkGetFenceStatus` without blocking; once signalled, the fence is
/// destroyed and the `GpuCompletion` retires the frame leases.
pub struct VulkanFrameCompletionQueue {
    context: Rc<dyn IVulkanPlatformGraphicsContext>,
    pending: RefCell<Vec<(vk::Fence, GpuCompletion)>>,
    closed: Arc<AtomicBool>,
}

impl VulkanFrameCompletionQueue {
    pub fn new(context: Rc<dyn IVulkanPlatformGraphicsContext>) -> Self {
        Self {
            context,
            pending: RefCell::new(Vec::new()),
            closed: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Flag that flips to `true` when the owning Vulkan device is disposed or lost, so leased
    /// external images dropped after device teardown skip `vkDestroyImage`/`vkFreeMemory`.
    pub fn closed_flag(&self) -> Arc<AtomicBool> {
        self.closed.clone()
    }

    /// Submits an empty fence on the context's graphics queue so `completion` retires only after
    /// all prior submissions on that queue have finished on the GPU.
    pub fn schedule(&self, completion: GpuCompletion) {
        self.poll();
        if self.closed.load(Ordering::Acquire) || self.context.is_lost() {
            completion.mark_indeterminate();
            return;
        }
        let device_lock = self.context.device().lock();
        let api = self.context.device_api();
        let device = self.context.device_handle();
        let queue = vk::Handle::from_raw(self.context.device().main_queue_handle() as u64);
        let fence = match api.create_fence(device, &vk::FenceCreateInfo::default()) {
            Ok(fence) => fence,
            Err(_) => {
                device_lock.dispose();
                completion.mark_indeterminate();
                return;
            }
        };
        let submit_result = api.queue_submit_empty_fence(queue, fence);
        if submit_result != vk::Result::SUCCESS {
            api.destroy_fence(device, fence);
            device_lock.dispose();
            completion.mark_indeterminate();
            return;
        }
        device_lock.dispose();
        self.pending.borrow_mut().push((fence, completion));
    }

    /// Polls every pending fence non-blockingly and retires completed frames. Returns `true` while
    /// at least one GPU submission is still in flight.
    pub fn poll(&self) -> bool {
        let mut pending = self.pending.borrow_mut();
        if pending.is_empty() {
            return false;
        }
        let api = self.context.device_api();
        let device = self.context.device_handle();
        let mut completed = Vec::new();
        let mut indeterminate = Vec::new();
        let mut still_pending = Vec::with_capacity(pending.len());
        for (fence, completion) in pending.drain(..) {
            match api.get_fence_status(device, fence) {
                vk::Result::SUCCESS => {
                    api.destroy_fence(device, fence);
                    completed.push(completion);
                }
                vk::Result::NOT_READY => still_pending.push((fence, completion)),
                _ => {
                    api.destroy_fence(device, fence);
                    indeterminate.push(completion);
                }
            }
        }
        *pending = still_pending;
        let has_more = !pending.is_empty();
        drop(pending);
        for completion in completed {
            completion.complete();
        }
        for completion in indeterminate {
            completion.mark_indeterminate();
        }
        has_more
    }

    /// Drains all pending fences on context teardown (`lost == true` marks indeterminate without
    /// waiting on the GPU).
    pub fn release_all(&self, lost: bool) {
        self.closed.store(true, Ordering::Release);
        let pending: Vec<(vk::Fence, GpuCompletion)> = self.pending.borrow_mut().drain(..).collect();
        if pending.is_empty() {
            return;
        }
        let api = self.context.device_api();
        let device = self.context.device_handle();
        if !lost {
            let fences: Vec<vk::Fence> = pending.iter().map(|(f, _)| *f).collect();
            let _ = api.wait_for_fences(device, &fences, true, 5_000_000_000);
        }
        for (fence, completion) in pending {
            if !lost {
                api.destroy_fence(device, fence);
                completion.complete();
            } else {
                completion.mark_indeterminate();
            }
        }
    }
}

/// An imported external Vulkan image (`D3D11_TEXTURE_NT_HANDLE`) owned by an `Arc` so a
/// [`LeasedGpuBitmap`](ferroui_skia_core::leased_gpu_bitmap::LeasedGpuBitmap) keeps its
/// `VkImage` and `VkDeviceMemory` alive until the GPU fence completes.
pub struct VulkanLeasedImage {
    api: ash::Device,
    image: vk::Image,
    memory: vk::DeviceMemory,
    info: VulkanImageInfo,
    closed: Arc<AtomicBool>,
}

// SAFETY: `ash::Device` function table + raw Vulkan handles are thread-safe to destroy once no
// GPU queue references the image (guaranteed by `VulkanFrameCompletionQueue` fence completion).
unsafe impl Send for VulkanLeasedImage {}
unsafe impl Sync for VulkanLeasedImage {}

impl VulkanLeasedImage {
    /// Imports a Windows `D3D11_TEXTURE_NT_HANDLE` into `context` as a sampled 2D `VkImage` with
    /// dedicated external memory allocation. Does not take ownership of the NT handle (per Vulkan
    /// `VK_EXTERNAL_MEMORY_HANDLE_TYPE_D3D11_TEXTURE_BIT` rules); the caller's `FrameLease` keeps
    /// the handle valid for the call.
    pub fn import_d3d11_nt_handle(
        context: &dyn IVulkanPlatformGraphicsContext,
        handle: isize,
        properties: &PlatformGraphicsExternalImageProperties,
        closed: Arc<AtomicBool>,
    ) -> Result<Arc<Self>, String> {
        let format = image_format(properties.format);
        let width = u32::try_from(properties.width).ok().filter(|&w| w > 0).ok_or("invalid image width")?;
        let height = u32::try_from(properties.height).ok().filter(|&h| h > 0).ok_or("invalid image height")?;
        let type_bit = vk::ExternalMemoryHandleTypeFlags::D3D11_TEXTURE;
        let usage = vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_SRC;
        let mut ext_info = vk::ExternalMemoryImageCreateInfo::default().handle_types(type_bit);
        let image_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D { width, height, depth: 1 })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .push_next(&mut ext_info);

        let device_handle = context.device_handle();
        let dev_api = context.device_api();
        let image = dev_api
            .create_image(device_handle, &image_info)
            .map_err(|e| format!("vkCreateImage (D3D11 NT): {e:?}"))?;

        let requirements = dev_api.get_image_memory_requirements(device_handle, image);
        let mut handle_props = vk::MemoryWin32HandlePropertiesKHR::default();
        let props_res = dev_api.get_memory_win32_handle_properties_khr(
            device_handle,
            type_bit,
            handle as vk::HANDLE,
            &mut handle_props,
        );
        if props_res != vk::Result::SUCCESS {
            dev_api.destroy_image(device_handle, image);
            return Err(format!("vkGetMemoryWin32HandlePropertiesKHR: {props_res:?}"));
        }
        let allowed_bits = requirements.memory_type_bits & handle_props.memory_type_bits;
        if allowed_bits == 0 {
            dev_api.destroy_image(device_handle, image);
            return Err("no Vulkan memory type accepts the D3D11 NT handle".to_owned());
        }
        let memory_type_index = find_memory_type_or_any(context, allowed_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL);
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().image(image);
        let mut import_win32 = vk::ImportMemoryWin32HandleInfoKHR::default()
            .handle_type(type_bit)
            .handle(handle as vk::HANDLE);
        let alloc_info = vk::MemoryAllocateInfo::default()
            .allocation_size(requirements.size)
            .memory_type_index(memory_type_index)
            .push_next(&mut dedicated)
            .push_next(&mut import_win32);
        let memory = match dev_api.allocate_memory(device_handle, &alloc_info) {
            Ok(memory) => memory,
            Err(e) => {
                dev_api.destroy_image(device_handle, image);
                return Err(format!("vkAllocateMemory (D3D11 NT): {e:?}"));
            }
        };
        let bind_res = dev_api.bind_image_memory(device_handle, image, memory, 0);
        if bind_res != vk::Result::SUCCESS {
            dev_api.destroy_image(device_handle, image);
            dev_api.free_memory(device_handle, memory);
            return Err(format!("vkBindImageMemory (D3D11 NT): {bind_res:?}"));
        }

        let instance = context.instance();
        let raw_device = context.device().handle();
        // SAFETY: `device_handle` is the live Vulkan device of `context`, and the loader returns
        // device/instance entry points valid for its lifetime.
        let api = unsafe {
            ash::Device::load_with(
                |name| {
                    let Some(name_str) = name.to_str().ok() else {
                        return std::ptr::null();
                    };
                    let addr = instance.get_device_proc_address(raw_device, name_str);
                    if addr != 0 {
                        addr as *const std::ffi::c_void
                    } else {
                        instance.get_instance_proc_address(instance.handle(), name_str) as *const std::ffi::c_void
                    }
                },
                device_handle,
            )
        };

        let info = VulkanImageInfo {
            format: format.as_raw() as u32,
            handle: vk::Handle::as_raw(image),
            layout: vk::ImageLayout::GENERAL.as_raw() as u32,
            level_count: 1,
            memory_handle: vk::Handle::as_raw(memory),
            memory_size: requirements.size,
            pixel_size: PixelSize::new(properties.width, properties.height),
            sample_count: 1,
            tiling: vk::ImageTiling::OPTIMAL.as_raw() as u32,
            usage_flags: usage.as_raw(),
            view_handle: 0,
            is_protected: false,
        };
        Ok(Arc::new(Self { api, image, memory, info, closed }))
    }

    pub fn info(&self) -> VulkanImageInfo {
        self.info
    }
}

impl Drop for VulkanLeasedImage {
    fn drop(&mut self) {
        if self.closed.load(Ordering::Acquire) {
            return;
        }
        // SAFETY: the owning `VkDevice` is alive (`!closed`) and the `FrameLease` only drops
        // after `VulkanFrameCompletionQueue` observed fence completion.
        unsafe {
            self.api.destroy_image(self.image, None);
            self.api.free_memory(self.memory, None);
        }
    }
}

impl IVulkanExternalImage for ImportedImage {
    fn info(&self) -> VulkanImageInfo {
        self.base.image_info()
    }

    fn dispose(&self) {
        self.base.dispose();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_required_extensions_are_those_of_the_reference() {
        assert_eq!(
            VulkanExternalObjectsFeature::REQUIRED_INSTANCE_EXTENSIONS,
            [
                "VK_KHR_get_physical_device_properties2",
                "VK_KHR_external_memory_capabilities",
                "VK_KHR_external_semaphore_capabilities"
            ]
        );
        assert_eq!(
            VulkanExternalObjectsFeature::required_device_extensions_for(false),
            [
                "VK_KHR_external_memory",
                "VK_KHR_external_semaphore",
                "VK_KHR_dedicated_allocation",
                "VK_KHR_external_semaphore_fd",
                "VK_KHR_external_memory_fd"
            ]
        );
        assert_eq!(
            VulkanExternalObjectsFeature::required_device_extensions_for(true),
            [
                "VK_KHR_external_memory",
                "VK_KHR_external_semaphore",
                "VK_KHR_dedicated_allocation",
                "VK_KHR_external_semaphore_win32",
                "VK_KHR_external_memory_win32"
            ]
        );
        assert_eq!(
            VulkanExternalObjectsFeature::required_device_extensions(),
            VulkanExternalObjectsFeature::required_device_extensions_for(cfg!(windows))
        );
    }

    #[test]
    fn handles_are_file_descriptors_or_windows_handles() {
        let (images, semaphores) = VulkanExternalObjectsFeature::supported_types_for(false);
        assert!(images.iter().any(|t| t == "VulkanOpaquePosixFileDescriptor"));
        assert_eq!(semaphores, ["VulkanOpaquePosixFileDescriptor"]);
        let (images, semaphores) = VulkanExternalObjectsFeature::supported_types_for(true);
        assert_eq!(
            images,
            ["D3D11TextureNtHandle", "VulkanOpaqueNtHandle", "VulkanOpaqueKmtHandle", "D3D11TextureGlobalSharedHandle"]
        );
        assert_eq!(
            semaphores,
            ["VulkanOpaqueNtHandle", "VulkanOpaqueKmtHandle", "Direct3D12FenceNtHandle"]
        );
    }

    #[test]
    fn a_handle_kind_maps_to_the_handle_type_of_vulkan() {
        use vk::ExternalMemoryHandleTypeFlags as Memory;
        use vk::ExternalSemaphoreHandleTypeFlags as Semaphore;
        assert_eq!(memory_handle_type(Some("VulkanOpaquePosixFileDescriptor")), Some(Memory::OPAQUE_FD));
        assert_eq!(memory_handle_type(Some("DmaBufFileDescriptor")), Some(Memory::DMA_BUF_EXT));
        assert_eq!(memory_handle_type(Some("VulkanOpaqueKmtHandle")), Some(Memory::OPAQUE_WIN32_KMT));
        assert_eq!(memory_handle_type(Some("VulkanOpaqueNtHandle")), Some(Memory::OPAQUE_WIN32));
        assert_eq!(memory_handle_type(Some("D3D11TextureNtHandle")), Some(Memory::D3D11_TEXTURE));
        assert_eq!(memory_handle_type(Some("D3D11TextureGlobalSharedHandle")), Some(Memory::D3D11_TEXTURE_KMT));
        assert_eq!(
            memory_handle_type(Some("AndroidHardwareBuffer")),
            Some(Memory::ANDROID_HARDWARE_BUFFER_ANDROID)
        );
        assert_eq!(memory_handle_type(Some("IOSurfaceRef")), None);
        assert_eq!(memory_handle_type(None), None);
        assert_eq!(semaphore_handle_type(Some("VulkanOpaquePosixFileDescriptor")), Some(Semaphore::OPAQUE_FD));
        assert_eq!(semaphore_handle_type(Some("AndroidSyncFd")), Some(Semaphore::SYNC_FD));
        assert_eq!(semaphore_handle_type(Some("VulkanOpaqueKmtHandle")), Some(Semaphore::OPAQUE_WIN32_KMT));
        assert_eq!(semaphore_handle_type(Some("VulkanOpaqueNtHandle")), Some(Semaphore::OPAQUE_WIN32));
        assert_eq!(semaphore_handle_type(Some("Direct3D12FenceNtHandle")), Some(Semaphore::D3D12_FENCE));
        assert_eq!(semaphore_handle_type(Some("MetalSharedEvent")), None);
        assert_eq!(semaphore_handle_type(None), None);
    }

    #[test]
    fn an_image_format_maps_to_the_format_of_vulkan() {
        assert_eq!(image_format(PlatformGraphicsExternalImageFormat::B8G8R8A8UNorm), vk::Format::B8G8R8A8_UNORM);
        assert_eq!(image_format(PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm), vk::Format::R8G8B8A8_UNORM);
    }

    #[test]
    fn an_identifier_of_zeros_is_no_identifier() {
        assert_eq!(non_zero(&[0; 8]), None);
        assert_eq!(non_zero(&[0, 0, 3, 0]), Some(vec![0, 0, 3, 0]));
    }

    #[test]
    fn a_handle_kind_is_supported_when_it_is_listed() {
        let types = vec!["VulkanOpaquePosixFileDescriptor".to_string()];
        assert!(supports(&types, Some("VulkanOpaquePosixFileDescriptor")));
        assert!(!supports(&types, Some("VulkanOpaqueNtHandle")));
        assert!(!supports(&types, None));
    }
}
