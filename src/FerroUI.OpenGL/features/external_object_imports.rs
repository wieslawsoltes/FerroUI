//! Imports of images and semaphores of other graphics APIs into the OpenGL context that is
//! current.
//!
//! What stands for a context differs: the contexts of this crate are objects of one thread,
//! those of a language binding are objects of that language, on any thread. The imports
//! themselves are calls of OpenGL and EGL on the thread whose context is current, and what
//! they make are numbers. So they are here, without a context and for every thread. What
//! knows the context asks for them while it is current, and ends what was imported:
//! [`ImportedImageTexture`] and [`ImportedSemaphore`] for the contexts of this crate.

use crate::egl::DmaBufImports;
use crate::entry_points::{gl_entry_points, GetProcAddress};
use crate::gl_consts::*;
use crate::{
    IGlContext, IGlExternalImageTexture, IGlExternalSemaphore, OpenGlError, SharedGlTextureRetirementQueue,
};
use ferroui_rendering_contracts::logging::{LogEventLevel, Logger};
use ferroui_rendering_contracts::platform::{
    IPlatformHandle, KnownPlatformGraphicsExternalImageHandleTypes, KnownPlatformGraphicsExternalSemaphoreHandleTypes,
    LeasedPlatformHandle, PlatformGraphicsDrmFormat, PlatformGraphicsExternalImageFormat,
    PlatformGraphicsExternalImageProperties,
};
use ferroui_rendering_contracts::rendering::composition::frames::{FrameError, FrameLease};
use ferroui_rendering_contracts::rendering::composition::CompositionGpuImportedImageSynchronizationCapabilities;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::fmt;
use std::ptr;
use std::rc::Rc;
use std::sync::Arc;

/// The entry points of OpenGL an import needs beside those of the extensions.
struct TextureInterface {
    gl: TextureEntryPoints,
}

gl_entry_points! {
    table TextureEntryPoints for TextureInterface.gl(get, info: ());

    required safe pub(crate) fn get_error() -> i32 = get("glGetError");

    required unsafe pub(crate) fn get_integerv(name: i32, rv: *mut i32) = get("glGetIntegerv");

    required unsafe pub(crate) fn gen_textures(count: i32, res: *mut i32) = get("glGenTextures");

    required safe pub(crate) fn bind_texture(target: i32, texture: i32) = get("glBindTexture");

    required unsafe pub(crate) fn delete_textures(count: i32, textures: *const i32) = get("glDeleteTextures");

    required safe pub(crate) fn tex_parameteri(target: i32, name: i32, value: i32) = get("glTexParameteri");

    optional unsafe pub(crate) fn egl_image_target_texture_2d_oes(target: i32, image: *mut c_void)
        = get("glEGLImageTargetTexture2DOES");
}

impl TextureInterface {
    /// A limit or a binding, which is one value.
    fn get_integer(&self, name: i32) -> i32 {
        let mut value = 0;
        // SAFETY: the parameters asked for here have one value.
        unsafe { self.get_integerv(name, &mut value) };
        value
    }

    fn gen_texture(&self) -> i32 {
        let mut texture = 0;
        // SAFETY: the pointer is valid for the one name written.
        unsafe { self.gen_textures(1, &mut texture) };
        texture
    }

    fn delete_texture(&self, texture: i32) {
        // SAFETY: the pointer is valid for the one name read.
        unsafe { self.delete_textures(1, &texture) };
    }
}

/// The entry points of `GL_EXT_memory_object`, `GL_EXT_semaphore` and their file descriptor
/// forms.
struct ExternalObjectsInterface {
    ext: ExternalObjectsEntryPoints,
}

gl_entry_points! {
    table ExternalObjectsEntryPoints for ExternalObjectsInterface.ext(get, info: ());

    optional safe pub(crate) fn import_memory_fd_ext(memory: u32, size: u64, handle_type: i32, fd: i32)
        = get("glImportMemoryFdEXT");

    optional safe pub(crate) fn import_semaphore_fd_ext(semaphore: u32, handle_type: i32, fd: i32)
        = get("glImportSemaphoreFdEXT");

    required unsafe pub(crate) fn create_memory_objects_ext(n: i32, memory_objects: *mut u32)
        = get("glCreateMemoryObjectsEXT");

    required unsafe pub(crate) fn delete_memory_objects_ext(n: i32, objects: *const u32)
        = get("glDeleteMemoryObjectsEXT");

    optional unsafe pub(crate) fn memory_object_parameteriv_ext(memory_object: u32, pname: i32, parameters: *const i32)
        = get("glMemoryObjectParameterivEXT");

    required safe pub(crate) fn tex_storage_mem_2d_ext(
        target: i32,
        levels: i32,
        internal_format: i32,
        width: i32,
        height: i32,
        memory: u32,
        offset: u64
    ) = get("glTexStorageMem2DEXT");

    required unsafe pub(crate) fn gen_semaphores_ext(n: i32, semaphores: *mut u32) = get("glGenSemaphoresEXT");

    required unsafe pub(crate) fn delete_semaphores_ext(n: i32, semaphores: *const u32) = get("glDeleteSemaphoresEXT");

    required unsafe pub(crate) fn wait_semaphore_ext(
        semaphore: u32,
        num_buffer_barriers: u32,
        buffers: *const u32,
        num_texture_barriers: u32,
        textures: *const i32,
        src_layouts: *const i32
    ) = get("glWaitSemaphoreEXT");

    required unsafe pub(crate) fn signal_semaphore_ext(
        semaphore: u32,
        num_buffer_barriers: u32,
        buffers: *const u32,
        num_texture_barriers: u32,
        textures: *const i32,
        dst_layouts: *const i32
    ) = get("glSignalSemaphoreEXT");

    optional unsafe pub(crate) fn get_unsigned_bytei_v_ext(target: i32, index: u32, data: *mut u8)
        = get("glGetUnsignedBytei_vEXT");

    optional unsafe pub(crate) fn get_unsigned_bytev_ext(target: i32, data: *mut u8) = get("glGetUnsignedBytevEXT");
}

/// Why something was not imported.
#[doc(hidden)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ExternalObjectImportError {
    /// The handle or its properties are of no kind the context imports (the
    /// `ArgumentException` of the original).
    Argument(String),
    /// The context lacks what the import needs (the `NotSupportedException` of the
    /// original).
    NotSupported(String),
    /// OpenGL or EGL did not take it.
    OpenGl(OpenGlError),
}

impl fmt::Display for ExternalObjectImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Argument(message) | Self::NotSupported(message) => f.write_str(message),
            Self::OpenGl(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for ExternalObjectImportError {}

impl From<OpenGlError> for ExternalObjectImportError {
    fn from(error: OpenGlError) -> Self {
        Self::OpenGl(error)
    }
}

impl From<ExternalObjectImportError> for OpenGlError {
    fn from(error: ExternalObjectImportError) -> Self {
        match error {
            ExternalObjectImportError::OpenGl(error) => error,
            other => OpenGlError::new(other.to_string()),
        }
    }
}

/// `handle.Handle.ToInt32()`. A handle that is no file descriptor is an error (the overflow
/// of the original).
pub(crate) fn file_descriptor(handle: isize) -> Result<i32, ExternalObjectImportError> {
    i32::try_from(handle).map_err(|_| ExternalObjectImportError::Argument("The handle is not a file descriptor".into()))
}

/// What the extensions for memory objects and semaphores offer.
struct MemoryObjects {
    ext: ExternalObjectsInterface,
    has_file_descriptors: bool,
    device_luid: Option<Vec<u8>>,
    device_uuid: Option<Vec<u8>>,
}

impl MemoryObjects {
    /// Asks the current context, which has the extensions.
    fn new(
        gl: &TextureInterface,
        get_proc_address: &GetProcAddress,
        extensions: &[String],
    ) -> Result<Self, OpenGlError> {
        let has = |extension: &str| extensions.iter().any(|e| e == extension);
        let ext = ExternalObjectsInterface { ext: ExternalObjectsEntryPoints::load(get_proc_address, &())? };

        let mut device_uuid = None;
        if ext.is_get_unsigned_bytei_v_ext_available() && gl.get_integer(GL_NUM_DEVICE_UUIDS_EXT) > 0 {
            let mut uuid = vec![0u8; 16];
            // SAFETY: a device UUID is 16 bytes, which the buffer holds.
            unsafe { ext.get_unsigned_bytei_v_ext(GL_DEVICE_UUID_EXT, 0, uuid.as_mut_ptr()) };
            device_uuid = Some(uuid);
        }

        let mut device_luid = None;
        if ext.is_get_unsigned_bytev_ext_available()
            && (has("GL_EXT_memory_object_win32") || has("GL_EXT_semaphore_win32"))
        {
            let mut luid = vec![0u8; 8];
            // SAFETY: a device LUID is 8 bytes, which the buffer holds.
            unsafe { ext.get_unsigned_bytev_ext(GL_DEVICE_LUID_EXT, luid.as_mut_ptr()) };
            device_luid = Some(luid);
        }

        let has_file_descriptors = has("GL_EXT_memory_object_fd") && has("GL_EXT_semaphore_fd");
        Ok(Self { ext, has_file_descriptors, device_luid, device_uuid })
    }

    fn import_image(
        &self,
        gl: &TextureInterface,
        handle: isize,
        properties: &PlatformGraphicsExternalImageProperties,
        is_dedicated_allocation: bool,
    ) -> Result<ImportedImage, ExternalObjectImportError> {
        let descriptor = file_descriptor(handle)?;
        while gl.get_error() != 0 {
            // Skip existing errors
        }
        if is_dedicated_allocation && !self.ext.is_memory_object_parameteriv_ext_available() {
            return Err(ExternalObjectImportError::NotSupported(
                "glMemoryObjectParameterivEXT is required to import dedicated allocations".into(),
            ));
        }
        let mut memory_object = 0u32;
        // SAFETY: the pointer is valid for the one name written.
        unsafe { self.ext.create_memory_objects_ext(1, &mut memory_object) };
        if is_dedicated_allocation {
            let dedicated = 1;
            // SAFETY: the parameter is one value, which the pointer is valid for.
            unsafe {
                self.ext.memory_object_parameteriv_ext(memory_object, GL_DEDICATED_MEMORY_OBJECT_EXT, &dedicated)
            };
        }
        self.ext.import_memory_fd_ext(memory_object, properties.memory_size, GL_HANDLE_TYPE_OPAQUE_FD_EXT, descriptor);

        let err = gl.get_error();
        if err != 0 {
            self.delete_memory_object(memory_object);
            return Err(OpenGlError::get_formatted_exception_for_code("glImportMemoryFdEXT", err).into());
        }

        let old_texture = gl.get_integer(GL_TEXTURE_BINDING_2D);
        let texture = gl.gen_texture();
        gl.bind_texture(GL_TEXTURE_2D, texture);
        self.ext.tex_storage_mem_2d_ext(
            GL_TEXTURE_2D,
            1,
            GL_RGBA8,
            properties.width,
            properties.height,
            memory_object,
            properties.memory_offset,
        );
        let err = gl.get_error();

        gl.bind_texture(GL_TEXTURE_2D, old_texture);
        if err != 0 {
            gl.delete_texture(texture);
            self.delete_memory_object(memory_object);
            return Err(OpenGlError::get_formatted_exception_for_code("glTexStorageMem2DEXT", err).into());
        }

        Ok(ImportedImage { texture, memory: ImageMemory::MemoryObject(memory_object) })
    }

    fn delete_memory_object(&self, memory_object: u32) {
        // SAFETY: the pointer is valid for the one name read.
        unsafe { self.ext.delete_memory_objects_ext(1, &memory_object) };
    }
}

/// An image that was imported: a texture of the context, and the name of its memory. Its
/// importer ends it.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportedImage {
    texture: i32,
    memory: ImageMemory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ImageMemory {
    /// A memory object of the context.
    MemoryObject(u32),
    /// An `EGLImageKHR` of the display.
    EglImage(isize),
}

impl ImportedImage {
    /// The texture.
    pub fn texture_id(&self) -> i32 {
        self.texture
    }

    /// The texture once the image has ended: the one of an `EGLImageKHR` is none then, and
    /// the one of a memory object keeps its name.
    pub fn ended_texture_id(&self) -> i32 {
        match self.memory {
            ImageMemory::MemoryObject(_) => self.texture,
            ImageMemory::EglImage(_) => 0,
        }
    }

    /// The format of the texture.
    pub const INTERNAL_FORMAT: i32 = GL_RGBA8;

    /// The target of the texture.
    pub const TEXTURE_TYPE: i32 = GL_TEXTURE_2D;
}

/// What a context imports: the images and semaphores of the extensions
/// `GL_EXT_memory_object` and `GL_EXT_semaphore`, and the images of its display (dma-bufs and
/// the hardware buffers of Android).
///
/// All of its functions, but [`abandon_image`](Self::abandon_image) and those that read what
/// is supported, are for the thread on which the context they were made for is current.
#[doc(hidden)]
pub struct ExternalObjectImports {
    gl: TextureInterface,
    memory: Option<MemoryObjects>,
    /// The images of the display. Shared with the frames that end one after its texture.
    display: Option<Arc<DmaBufImports>>,
}

impl ExternalObjectImports {
    /// What the current context imports, which has the `extensions`, with the images of its
    /// `display`; `None` when that is nothing. An extension that lacks entry points is
    /// logged and left out.
    ///
    /// # Safety
    /// See [`GlBasicInfoInterface::new`](crate::GlBasicInfoInterface::new). What is imported
    /// is asked for and ended while that context, or one that shares its objects, is current.
    pub unsafe fn try_create(
        get_proc_address: &GetProcAddress,
        extensions: &[String],
        display: Option<DmaBufImports>,
    ) -> Option<Self> {
        let has = |extension: &str| extensions.iter().any(|e| e == extension);
        let has_memory = has("GL_EXT_memory_object") && has("GL_EXT_semaphore");
        // The extension of OpenGL that binds the image to a texture is needed as well.
        let display = display.filter(|_| has("GL_OES_EGL_image")).map(Arc::new);
        if !has_memory && display.is_none() {
            return None;
        }

        let gl = match TextureEntryPoints::load(get_proc_address, &()) {
            Ok(gl) => TextureInterface { gl },
            Err(error) => {
                log_error(&error);
                return None;
            }
        };
        let memory = if has_memory {
            MemoryObjects::new(&gl, get_proc_address, extensions).inspect_err(log_error).ok()
        } else {
            None
        };
        (memory.is_some() || display.is_some()).then_some(Self { gl, memory, display })
    }

    /// The images of the display, for a handle of a type whose images it imports.
    fn display_for(&self, type_: Option<&str>) -> Option<&Arc<DmaBufImports>> {
        self.display.as_ref().filter(|display| display.imports(type_))
    }

    /// The types of the handles whose images are imported.
    pub fn image_types(&self) -> Vec<&'static str> {
        let mut types = Vec::new();
        if self.memory.as_ref().is_some_and(|memory| memory.has_file_descriptors) {
            types.push(KnownPlatformGraphicsExternalImageHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR);
        }
        types.extend(self.display.iter().flat_map(|display| display.image_types()));
        types
    }

    /// The types of the handles whose semaphores are imported.
    pub fn semaphore_types(&self) -> Vec<&'static str> {
        let mut types = Vec::new();
        if self.memory.as_ref().is_some_and(|memory| memory.has_file_descriptors) {
            types.push(KnownPlatformGraphicsExternalSemaphoreHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR);
        }
        types
    }

    /// The formats an image with a handle of a type can have.
    pub fn image_formats(&self, type_: &str) -> Vec<PlatformGraphicsExternalImageFormat> {
        if self.display_for(Some(type_)).is_some() {
            return DmaBufImports::image_formats();
        }
        if self.memory.is_some() {
            return vec![PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm];
        }
        Vec::new()
    }

    /// The formats and layouts of a dma-buf the display imports; `None` when it does not name
    /// them.
    pub fn dma_buf_formats(&self) -> Option<Vec<PlatformGraphicsDrmFormat>> {
        self.display.as_ref()?.formats()
    }

    /// How the users of an image with a handle of a type wait for each other.
    pub fn synchronization_capabilities(&self, image_type: &str) -> CompositionGpuImportedImageSynchronizationCapabilities {
        if self.display_for(Some(image_type)).is_some() {
            return CompositionGpuImportedImageSynchronizationCapabilities::AUTOMATIC;
        }
        if self.memory.is_some()
            && image_type == KnownPlatformGraphicsExternalImageHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR
        {
            return CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES;
        }
        CompositionGpuImportedImageSynchronizationCapabilities::default()
    }

    /// The 8 bytes of the number of the graphics card, where the context has it.
    pub fn device_luid(&self) -> Option<&[u8]> {
        self.memory.as_ref()?.device_luid.as_deref()
    }

    /// The 16 bytes of the number of the graphics card, where the context has it.
    pub fn device_uuid(&self) -> Option<&[u8]> {
        self.memory.as_ref()?.device_uuid.as_deref()
    }

    /// The objects of a handle of the one type the memory objects and semaphores have here.
    fn memory_for(&self, descriptor: Option<&str>, known: &str) -> Result<&MemoryObjects, ExternalObjectImportError> {
        let unsupported =
            || ExternalObjectImportError::Argument(format!("{} is not supported", descriptor.unwrap_or_default()));
        let memory = self.memory.as_ref().ok_or_else(unsupported)?;
        match descriptor {
            None | Some("") => Err(ExternalObjectImportError::Argument("The handle must have a descriptor".into())),
            Some(descriptor) if descriptor == known && memory.has_file_descriptors => Ok(memory),
            Some(_) => Err(unsupported()),
        }
    }

    /// Imports an image as a texture, by a handle whose type is `descriptor`. The memory
    /// behind it may be one that was allocated for this image alone.
    pub fn import_image(
        &self,
        handle: isize,
        descriptor: Option<&str>,
        properties: &PlatformGraphicsExternalImageProperties,
        is_dedicated_allocation: bool,
    ) -> Result<ImportedImage, ExternalObjectImportError> {
        match self.display_for(descriptor) {
            Some(display) => self.import_display_image(display, handle, descriptor, properties),
            None => self
                .memory_for(descriptor, KnownPlatformGraphicsExternalImageHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR)?
                .import_image(&self.gl, handle, properties, is_dedicated_allocation),
        }
    }

    fn import_display_image(
        &self,
        display: &DmaBufImports,
        handle: isize,
        descriptor: Option<&str>,
        properties: &PlatformGraphicsExternalImageProperties,
    ) -> Result<ImportedImage, ExternalObjectImportError> {
        let image = display.create_image(handle, descriptor, properties)?;
        let old_texture = self.gl.get_integer(GL_TEXTURE_BINDING_2D);
        let texture = self.gl.gen_texture();
        self.gl.bind_texture(GL_TEXTURE_2D, texture);
        let bound = self.bind_egl_image(image);
        self.gl.bind_texture(GL_TEXTURE_2D, old_texture);
        if let Err(error) = bound {
            self.gl.delete_texture(texture);
            display.destroy_image(image);
            return Err(error.into());
        }
        Ok(ImportedImage { texture, memory: ImageMemory::EglImage(image) })
    }

    /// Has the bound texture sample an `EGLImageKHR`.
    fn bind_egl_image(&self, image: isize) -> Result<(), OpenGlError> {
        // Calling an entry point the context lacks is an exception of the original.
        if !self.gl.is_egl_image_target_texture_2d_oes_available() {
            return Err(OpenGlError::new("Unable to find an entry point named 'glEGLImageTargetTexture2DOES'."));
        }
        // SAFETY: the image is one `eglCreateImageKHR` has just returned for the display of
        // the context, and it is alive: only what calls this destroys it.
        unsafe { self.gl.egl_image_target_texture_2d_oes(GL_TEXTURE_2D, image as *mut c_void) };
        let err = self.gl.get_error();
        if err != 0 {
            return Err(OpenGlError::get_formatted_exception_for_code("glEGLImageTargetTexture2DOES", err));
        }

        // The imported texture has no mip levels; ensure it is sampling-complete.
        self.gl.tex_parameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
        self.gl.tex_parameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
        Ok(())
    }

    /// Ends an image: the texture and its memory.
    pub fn delete_image(&self, image: ImportedImage) {
        self.gl.delete_texture(image.texture);
        match (image.memory, &self.memory) {
            (ImageMemory::MemoryObject(memory_object), Some(memory)) => memory.delete_memory_object(memory_object),
            _ => self.abandon_image(image),
        }
    }

    /// Ends what is left of an image whose context is lost or gone: the `EGLImageKHR`, which
    /// outlives the contexts of its display. For any thread, without a context.
    pub fn abandon_image(&self, image: ImportedImage) {
        if let (ImageMemory::EglImage(image), Some(display)) = (image.memory, &self.display) {
            display.destroy_image(image);
        }
    }

    /// Imports a semaphore by a handle whose type is `descriptor`, and gives its name.
    pub fn import_semaphore(&self, handle: isize, descriptor: Option<&str>) -> Result<u32, ExternalObjectImportError> {
        let memory = self.memory_for(
            descriptor,
            KnownPlatformGraphicsExternalSemaphoreHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR,
        )?;
        let descriptor = file_descriptor(handle)?;
        let mut semaphore = 0u32;
        // SAFETY: the pointer is valid for the one name written.
        unsafe { memory.ext.gen_semaphores_ext(1, &mut semaphore) };
        memory.ext.import_semaphore_fd_ext(semaphore, GL_HANDLE_TYPE_OPAQUE_FD_EXT, descriptor);
        Ok(semaphore)
    }

    /// Ends a semaphore.
    pub fn delete_semaphore(&self, semaphore: u32) {
        if let Some(memory) = &self.memory {
            // SAFETY: the pointer is valid for the one name read.
            unsafe { memory.ext.delete_semaphores_ext(1, &semaphore) };
        }
    }

    /// Has the context wait for a semaphore before it uses a texture.
    pub fn wait_semaphore(&self, semaphore: u32, texture: i32) {
        if let Some(memory) = &self.memory {
            let src_layout = GL_LAYOUT_TRANSFER_SRC_EXT;
            // SAFETY: there are no buffer barriers; the texture and layout pointers are valid
            // for the one value read.
            unsafe { memory.ext.wait_semaphore_ext(semaphore, 0, ptr::null(), 1, &texture, &src_layout) };
        }
    }

    /// Has the context signal a semaphore when it is done with a texture.
    pub fn signal_semaphore(&self, semaphore: u32, texture: i32) {
        if let Some(memory) = &self.memory {
            let dst_layout = 0;
            // SAFETY: there are no buffer barriers; the texture and layout pointers are valid
            // for the one value read.
            unsafe { memory.ext.signal_semaphore_ext(semaphore, 0, ptr::null(), 1, &texture, &dst_layout) };
        }
    }
}

fn log_error(error: &OpenGlError) {
    if let Some(logger) = Logger::try_get(LogEventLevel::Error, "OpenGL") {
        logger.log(None, &format!("Unable to initialize EXT_external_objects extension: {error}"));
    }
}

/// The image of a display that was imported for a frame which is leased. It ends with the last
/// lease that keeps it alive, which may be after the texture was disposed of, and on any
/// thread: the context ends it when it next looks at what it has to retire, and only then the
/// producer has its frame back.
struct ImportedFrameImage {
    queue: SharedGlTextureRetirementQueue,
    display: Arc<DmaBufImports>,
    texture: i32,
    image: isize,
    frame: Option<FrameLease>,
}

impl Drop for ImportedFrameImage {
    fn drop(&mut self) {
        let (display, texture, image, frame) = (self.display.clone(), self.texture, self.image, self.frame.take());
        self.queue.retire_native(move |gl| {
            if let Some(gl) = gl {
                gl.delete_texture(texture);
            }
            // The EGL display outlives a lost GL context; still destroy the EGLImageKHR.
            display.destroy_image(image);
            drop(frame);
        });
    }
}

/// An image that was imported into a context of this crate.
pub(crate) struct ImportedImageTexture {
    context: Rc<dyn IGlContext>,
    imports: Rc<ExternalObjectImports>,
    /// The image, unless its frame has it.
    image: Cell<Option<ImportedImage>>,
    /// The image of a frame that is leased, which its leases share.
    frame: RefCell<Option<Arc<ImportedFrameImage>>>,
    texture_id: Cell<i32>,
    properties: PlatformGraphicsExternalImageProperties,
}

impl ImportedImageTexture {
    pub(crate) fn new(
        context: Rc<dyn IGlContext>,
        imports: Rc<ExternalObjectImports>,
        image: ImportedImage,
        properties: PlatformGraphicsExternalImageProperties,
    ) -> Rc<Self> {
        Rc::new(Self {
            context,
            imports,
            texture_id: Cell::new(image.texture_id()),
            image: Cell::new(Some(image)),
            frame: RefCell::new(None),
            properties,
        })
    }

    /// The texture of an image that was imported by `handle`: where that is the one of a frame
    /// which is leased, the leases of the frame keep an image of the display alive.
    pub(crate) fn of_handle(
        context: Rc<dyn IGlContext>,
        imports: Rc<ExternalObjectImports>,
        image: ImportedImage,
        properties: PlatformGraphicsExternalImageProperties,
        handle: &dyn IPlatformHandle,
    ) -> Rc<Self> {
        let this = Self::new(context, imports, image, properties);
        let leased = handle.as_any().downcast_ref::<LeasedPlatformHandle>().map(|leased| leased.frame().clone());
        if let (Some(frame), Some(queue), ImageMemory::EglImage(egl_image), Some(display)) =
            (leased, this.context.shared_frame_retirement_queue(), image.memory, &this.imports.display)
        {
            this.image.set(None);
            *this.frame.borrow_mut() = Some(Arc::new(ImportedFrameImage {
                queue,
                display: display.clone(),
                texture: image.texture,
                image: egl_image,
                frame: Some(frame),
            }));
        }
        this
    }
}

impl IGlExternalImageTexture for ImportedImageTexture {
    fn acquire_frame_lease(&self, frame: FrameLease) -> Result<FrameLease, FrameError> {
        let image = self.frame.borrow().clone().ok_or(FrameError::MissingImporter)?;
        if !image.frame.as_ref().is_some_and(|source| source.same_storage(&frame)) {
            return Err(FrameError::DeviceMismatch);
        }
        if frame.metadata().device_generation != self.context.shared_frame_context_generation() || !frame.is_current() {
            return Err(FrameError::StaleGeneration);
        }
        Ok(frame.with_keep_alive(image))
    }

    fn dispose(&self) {
        if self.frame.take().is_some() {
            // The last lease of the frame ends the image.
            self.texture_id.set(0);
            return;
        }
        let Some(image) = self.image.take() else {
            return;
        };
        self.texture_id.set(image.ended_texture_id());
        if self.context.is_lost() {
            // The EGL display outlives a lost GL context; still destroy the EGLImageKHR.
            self.imports.abandon_image(image);
            return;
        }
        let current = self.context.ensure_current();
        self.imports.delete_image(image);
        current.dispose();
    }

    fn acquire_keyed_mutex(&self, _key: u32) {
        ferroui_rendering_contracts::refuse!(NotSupported, return, "Specified method is not supported.");
    }

    fn release_keyed_mutex(&self, _key: u32) {
        ferroui_rendering_contracts::refuse!(NotSupported, return, "Specified method is not supported.");
    }

    fn texture_id(&self) -> i32 {
        self.texture_id.get()
    }

    fn internal_format(&self) -> i32 {
        ImportedImage::INTERNAL_FORMAT
    }

    fn texture_type(&self) -> i32 {
        ImportedImage::TEXTURE_TYPE
    }

    fn properties(&self) -> PlatformGraphicsExternalImageProperties {
        self.properties.clone()
    }
}

impl Drop for ImportedImageTexture {
    /// A texture nobody disposed of stays with its context, as no context is current here.
    fn drop(&mut self) {
        if let Some(image) = self.image.take() {
            self.imports.abandon_image(image);
        }
    }
}

/// A semaphore that was imported into a context of this crate.
pub(crate) struct ImportedSemaphore {
    context: Rc<dyn IGlContext>,
    imports: Rc<ExternalObjectImports>,
    semaphore: Cell<u32>,
}

impl ImportedSemaphore {
    pub(crate) fn new(context: Rc<dyn IGlContext>, imports: Rc<ExternalObjectImports>, semaphore: u32) -> Rc<Self> {
        Rc::new(Self { context, imports, semaphore: Cell::new(semaphore) })
    }
}

impl IGlExternalSemaphore for ImportedSemaphore {
    fn dispose(&self) {
        if self.context.is_lost() {
            return;
        }
        let current = self.context.ensure_current();
        self.imports.delete_semaphore(self.semaphore.take());
        current.dispose();
    }

    // The original casts the texture to its own texture class and reads its identifier; the
    // identifier is part of the contract of a texture, so no cast is needed.
    fn wait_semaphore(&self, texture: &dyn IGlExternalImageTexture) {
        self.imports.wait_semaphore(self.semaphore.get(), texture.texture_id());
    }

    fn signal_semaphore(&self, texture: &dyn IGlExternalImageTexture) {
        self.imports.signal_semaphore(self.semaphore.get(), texture.texture_id());
    }

    fn wait_timeline_semaphore(&self, _texture: &dyn IGlExternalImageTexture, _value: u64) {
        ferroui_rendering_contracts::refuse!(NotSupported, return, "This semaphore type doesn't support value-based wait");
    }

    fn signal_timeline_semaphore(&self, _texture: &dyn IGlExternalImageTexture, _value: u64) {
        ferroui_rendering_contracts::refuse!(NotSupported, return, "This semaphore type doesn't support value-based signaling");
    }
}

#[cfg(test)]
mod tests {
    // Not ports: the upstream project has no tests of the feature. The dma-buf images are
    // tested with the feature of the EGL contexts.
    use super::*;
    use crate::testing::FakeGl;
    use crate::{GlProfileType, GlVersion};
    use std::cell::RefCell;

    const FD: &str = KnownPlatformGraphicsExternalImageHandleTypes::VULKAN_OPAQUE_POSIX_FILE_DESCRIPTOR;

    ferroui_rendering_contracts::ferro_thread_local! {
        static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    fn record(call: String) {
        CALLS.with(|calls| calls.borrow_mut().push(call));
    }

    fn taken() -> Vec<String> {
        CALLS.with(|calls| calls.take())
    }

    unsafe extern "system" fn create_memory_objects(_n: i32, memory_objects: *mut u32) {
        // SAFETY: the importer passes storage for one name.
        unsafe { *memory_objects = 21 };
    }

    unsafe extern "system" fn delete_memory_objects(_n: i32, objects: *const u32) {
        // SAFETY: the importer passes one name.
        record(format!("delete memory {}", unsafe { *objects }));
    }

    unsafe extern "system" fn memory_object_parameteriv(memory: u32, name: i32, value: *const i32) {
        // SAFETY: the importer passes one value.
        record(format!("parameter {memory} {name:#x} {}", unsafe { *value }));
    }

    unsafe extern "system" fn import_memory_fd(memory: u32, size: u64, handle_type: i32, fd: i32) {
        record(format!("import memory {memory} {size} {handle_type:#x} {fd}"));
    }

    #[allow(clippy::too_many_arguments)]
    unsafe extern "system" fn tex_storage_mem_2d(_: i32, _: i32, format: i32, width: i32, height: i32, memory: u32, offset: u64) {
        record(format!("storage {format:#x} {width} {height} {memory} {offset}"));
    }

    unsafe extern "system" fn gen_semaphores(_n: i32, semaphores: *mut u32) {
        // SAFETY: the importer passes storage for one name.
        unsafe { *semaphores = 31 };
    }

    unsafe extern "system" fn delete_semaphores(_n: i32, semaphores: *const u32) {
        // SAFETY: the importer passes one name.
        record(format!("delete semaphore {}", unsafe { *semaphores }));
    }

    unsafe extern "system" fn import_semaphore_fd(semaphore: u32, handle_type: i32, fd: i32) {
        record(format!("import semaphore {semaphore} {handle_type:#x} {fd}"));
    }

    unsafe extern "system" fn wait_semaphore(semaphore: u32, _: u32, _: *const u32, _: u32, textures: *const i32, layouts: *const i32) {
        // SAFETY: the importer passes one texture and its layout.
        record(unsafe { format!("wait {semaphore} {} {:#x}", *textures, *layouts) });
    }

    unsafe extern "system" fn signal_semaphore(semaphore: u32, _: u32, _: *const u32, _: u32, textures: *const i32, layouts: *const i32) {
        // SAFETY: the importer passes one texture and its layout.
        record(unsafe { format!("signal {semaphore} {} {:#x}", *textures, *layouts) });
    }

    /// The imports of a scripted context with the extensions for file descriptors.
    fn imports(fake: &FakeGl, has_dedicated: bool) -> ExternalObjectImports {
        taken();
        let gl = fake.loader();
        let loader: GetProcAddress = Rc::new(move |name: &str| match name {
            "glCreateMemoryObjectsEXT" => create_memory_objects as *const c_void,
            "glDeleteMemoryObjectsEXT" => delete_memory_objects as *const c_void,
            "glMemoryObjectParameterivEXT" if has_dedicated => memory_object_parameteriv as *const c_void,
            "glImportMemoryFdEXT" => import_memory_fd as *const c_void,
            "glTexStorageMem2DEXT" => tex_storage_mem_2d as *const c_void,
            "glGenSemaphoresEXT" => gen_semaphores as *const c_void,
            "glDeleteSemaphoresEXT" => delete_semaphores as *const c_void,
            "glImportSemaphoreFdEXT" => import_semaphore_fd as *const c_void,
            "glWaitSemaphoreEXT" => wait_semaphore as *const c_void,
            "glSignalSemaphoreEXT" => signal_semaphore as *const c_void,
            name if name.ends_with("EXT") => ptr::null(),
            name => gl(name),
        });
        let extensions =
            ["GL_EXT_memory_object", "GL_EXT_semaphore", "GL_EXT_memory_object_fd", "GL_EXT_semaphore_fd"].map(str::to_string);
        // SAFETY: the loader returns functions of the declared signatures.
        unsafe { ExternalObjectImports::try_create(&loader, &extensions, None) }.expect("the imports")
    }

    fn fake() -> FakeGl {
        FakeGl::install(GlVersion::new(GlProfileType::OpenGLES, 3, 0))
    }

    fn properties() -> PlatformGraphicsExternalImageProperties {
        PlatformGraphicsExternalImageProperties {
            width: 640,
            height: 480,
            memory_size: 4096,
            memory_offset: 16,
            ..Default::default()
        }
    }

    #[test]
    fn a_context_with_the_extensions_names_what_it_imports() {
        let imports = imports(&fake(), true);

        assert_eq!(vec![FD], imports.image_types());
        assert_eq!(vec![FD], imports.semaphore_types());
        assert_eq!(vec![PlatformGraphicsExternalImageFormat::R8G8B8A8UNorm], imports.image_formats(FD));
        assert_eq!(
            CompositionGpuImportedImageSynchronizationCapabilities::SEMAPHORES,
            imports.synchronization_capabilities(FD)
        );
        assert_eq!(None, imports.dma_buf_formats());
        assert_eq!(None, imports.device_luid());
        assert_eq!(None, imports.device_uuid());
    }

    #[test]
    fn an_image_is_the_storage_of_a_texture() {
        let fake = fake();
        let imports = imports(&fake, true);

        let image = imports.import_image(7, Some(FD), &properties(), false).expect("an image");
        assert_eq!(vec!["import memory 21 4096 0x9586 7", "storage 0x8058 640 480 21 16"], taken());

        fake.clear_calls();
        imports.delete_image(image);
        assert_eq!(vec!["delete memory 21"], taken());
        assert_eq!(vec![format!("glDeleteTextures({})", image.texture_id())], fake.calls());
        assert_eq!(image.texture_id(), image.ended_texture_id());
    }

    #[test]
    fn a_dedicated_allocation_is_told_before_the_import() {
        let imports = imports(&fake(), true);

        imports.import_image(7, Some(FD), &properties(), true).expect("an image");
        assert_eq!(Some(&"parameter 21 0x9581 1".to_string()), taken().first());
    }

    #[test]
    fn a_dedicated_allocation_needs_its_entry_point() {
        let imports = imports(&fake(), false);

        let refused = imports.import_image(7, Some(FD), &properties(), true);
        assert!(matches!(refused, Err(ExternalObjectImportError::NotSupported(_))));
        assert!(taken().is_empty());
    }

    #[test]
    fn a_handle_of_another_type_or_of_none_is_refused() {
        let imports = imports(&fake(), true);
        let argument = |message: &str| ExternalObjectImportError::Argument(message.to_string());

        assert_eq!(Err(argument("Other is not supported")), imports.import_image(7, Some("Other"), &properties(), false));
        assert_eq!(Err(argument("The handle must have a descriptor")), imports.import_image(7, None, &properties(), false));
        assert_eq!(Err(argument("The handle must have a descriptor")), imports.import_semaphore(7, Some("")));
    }

    #[test]
    fn a_semaphore_is_waited_for_and_signalled_with_a_texture() {
        let imports = imports(&fake(), true);

        let semaphore = imports.import_semaphore(9, Some(FD)).expect("a semaphore");
        imports.wait_semaphore(semaphore, 5);
        imports.signal_semaphore(semaphore, 5);
        imports.delete_semaphore(semaphore);
        assert_eq!(
            vec!["import semaphore 31 0x9586 9", "wait 31 5 0x9592", "signal 31 5 0x0", "delete semaphore 31"],
            taken()
        );
    }
}
