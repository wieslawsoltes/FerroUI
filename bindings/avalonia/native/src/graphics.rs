//! What an application of .NET draws with OpenGL in FerroUI (feature `opengl`): the class its control is made as, and the functions of the
//! context that is current while FerroUI calls it.

use ferroui_base::TypeInfo;
use ferroui_capi::FerroStatus;

#[cfg(feature = "opengl")]
mod opengl {
    use ferroui_base::input::InputElementImpl;
    use ferroui_base::interactivity::InteractiveImpl;
    use ferroui_base::layout::LayoutableImpl;
    use ferroui_base::{FerroObjectImpl, Ref, StyledElementImpl, VisualImpl};
    use ferroui_controls::ControlImpl;
    use ferroui_opengl::controls::{OpenGlControlBase, OpenGlControlBaseImpl};
    use ferroui_opengl::GlInterface;
    use std::cell::Cell;

    /// The OpenGL control of a class of .NET, which draws nothing once its object there is gone.
    #[repr(C)]
    pub struct ManagedOpenGl {
        base: OpenGlControlBase,
    }

    ferroui_base::ferro_class!(ManagedOpenGl: OpenGlControlBase);
    ferroui_base::ferro_class_info!(ManagedOpenGl { new: ManagedOpenGl::new });
    ferroui_base::ferro_impl_classes!(
        ManagedOpenGl: FerroObjectImpl,
        StyledElementImpl,
        VisualImpl,
        LayoutableImpl,
        InteractiveImpl,
        InputElementImpl,
        ControlImpl
    );

    impl OpenGlControlBaseImpl for ManagedOpenGl {
        fn on_open_gl_render(_this: &Self, _gl: &GlInterface, _framebuffer: i32) {}
    }

    impl ManagedOpenGl {
        fn new() -> Ref<Self> {
            ferroui_base::instantiate(Self { base: OpenGlControlBase::construct() })
        }
    }

    ferroui_base::ferro_thread_local! {
        /// The interface of the context FerroUI calls .NET with, null while it calls nobody.
        static CURRENT: Cell<*const GlInterface> = Cell::new(std::ptr::null());
    }

    /// Has .NET ask the context of an interface for its functions, as long as this lives.
    pub(crate) struct Current(*const GlInterface);

    impl Current {
        pub(crate) fn of(gl: &GlInterface) -> Self {
            Self(CURRENT.with(|current| current.replace(gl)))
        }
    }

    impl Drop for Current {
        fn drop(&mut self) {
            CURRENT.with(|current| current.set(self.0));
        }
    }

    /// The version of a context in one number: the kind of its API, the major and the minor one in a byte each, and above them whether it has
    /// the compatibility profile.
    pub(crate) fn version_of(gl: &GlInterface) -> i64 {
        let version = gl.context_info().version();
        version.type_() as i64
            | i64::from(version.major() & 0xff) << 8
            | i64::from(version.minor() & 0xff) << 16
            | i64::from(version.is_compatibility_profile()) << 24
    }

    /// The address of a function of the context FerroUI calls .NET with, null for none.
    pub(super) fn address_of(name: &str) -> *const std::ffi::c_void {
        let gl = CURRENT.with(Cell::get);
        // SAFETY: the reference it was made of is there as long as the guard that put it here (`Current`).
        unsafe { gl.as_ref() }.map_or(std::ptr::null(), |gl| gl.get_proc_address(name))
    }
}

#[cfg(feature = "opengl")]
pub use opengl::ManagedOpenGl;
#[cfg(feature = "opengl")]
pub(crate) use opengl::{version_of, Current};

/// What an object of an abstract class of this module's is made as; any other class is its own.
pub(crate) fn stand_in(class: &'static TypeInfo) -> &'static TypeInfo {
    #[cfg(feature = "opengl")]
    if std::ptr::eq(class, <ferroui_opengl::controls::OpenGlControlBase as ferroui_base::StaticType>::TYPE) {
        return <ManagedOpenGl as ferroui_base::StaticType>::TYPE;
    }
    class
}

/// The class a stand-in of this module is for, whose virtual table it has as it is; any other class is its own.
pub(crate) fn stood_in(class: &'static TypeInfo) -> &'static TypeInfo {
    #[cfg(feature = "opengl")]
    if std::ptr::eq(class, <ManagedOpenGl as ferroui_base::StaticType>::TYPE) {
        return <ferroui_opengl::controls::OpenGlControlBase as ferroui_base::StaticType>::TYPE;
    }
    class
}

/// The address of the function `name` of OpenGL in the context FerroUI calls the control of .NET with; 0 where the context has none, while no
/// such call runs, and in a library without OpenGL. UI thread only.
///
/// # Safety
/// `name` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_gl_address(name: *const u8, length: i32) -> isize {
    #[cfg(feature = "opengl")]
    {
        let mut address = 0;
        if !name.is_null() && length > 0 {
            // SAFETY: the caller's.
            let name = String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(name, length as usize) });
            crate::managed::status_of(|| address = opengl::address_of(&name) as isize);
        }
        address
    }
    #[cfg(not(feature = "opengl"))]
    {
        let _ = (name, length);
        0
    }
}

/// Gives Skia the options of an application, which the renderer reads when it starts: how many bytes of textures and other resources it keeps on
/// the GPU (negative for the number of Skia), whether opacity always draws through a layer, and whether it may use stencil buffers (negative where
/// the application does not say). A library without Skia has no use for them. UI thread only, before the application starts.
#[no_mangle]
pub extern "C" fn ferro_avalonia_skia_options(max_gpu_resource_size_bytes: i64, use_opacity_save_layer: bool, use_stencil_buffers: i32) -> FerroStatus {
    #[cfg(feature = "skia")]
    {
        crate::managed::status_of(|| {
            let options = ferroui_skia::SkiaOptions {
                max_gpu_resource_size_bytes: (max_gpu_resource_size_bytes >= 0).then_some(max_gpu_resource_size_bytes),
                use_opacity_save_layer,
                use_stencil_buffers: (use_stencil_buffers >= 0).then_some(use_stencil_buffers != 0),
                ..ferroui_skia::SkiaOptions::default()
            };
            ferroui_base::FerroLocator::current_mutable().bind::<ferroui_skia::SkiaOptions>().to_constant(std::rc::Rc::new(options));
        })
    }
    #[cfg(not(feature = "skia"))]
    {
        let _ = (max_gpu_resource_size_bytes, use_opacity_save_layer, use_stencil_buffers);
        ferroui_capi::FERRO_OK
    }
}

#[cfg(all(test, feature = "opengl"))]
pub(crate) mod tests {
    use super::*;
    use crate::managed::tests::{class as class_of, make};
    use crate::managed_calls::{ManagedCallbacks, HOOK_MEMBERS};
    use crate::managed_events::*;
    use crate::managed_input::ferro_avalonia_member;
    use ferroui_capi::{ferro_init, ferro_last_error, FERRO_NOT_SUPPORTED, FERRO_OK};
    use ferroui_opengl::controls::OpenGlControlBase;
    use ferroui_opengl::{GlInterface, GlProfileType, GlVersion};
    use std::cell::RefCell;
    use std::ffi::{c_char, c_void, CStr};
    use std::rc::Rc;

    ferroui_base::ferro_thread_local! {
        /// What .NET was called with: the member, its number, and the address of a function of OpenGL at that time.
        static CALLED: RefCell<Vec<(i32, i64, isize)>> = const { RefCell::new(Vec::new()) };
    }

    extern "system" fn get_string(_: i32) -> *const c_char {
        std::ptr::null()
    }

    extern "system" fn get_integerv(_: i32, value: *mut i32) {
        // SAFETY: the interface gives the place of a number.
        unsafe { value.write(0) };
    }

    extern "system" fn get_error() -> i32 {
        0
    }

    fn address(name: &str) -> isize {
        // SAFETY: the name has its length.
        unsafe { ferro_avalonia_gl_address(name.as_ptr(), name.len() as i32) }
    }

    unsafe extern "C" fn member_with(_: *mut c_void, member: i32, values: *mut f64) {
        // SAFETY: the number lies in the place of the first value.
        let value = unsafe { values.cast::<i64>().read() };
        CALLED.with(|called| called.borrow_mut().push((member, value, address("glGetError"))));
    }

    pub(crate) fn the_members_of_the_control_are_those_of_net() {
        assert_eq!(ferro_init(), FERRO_OK);
        let calls = ManagedCallbacks { member_with, ..ManagedCallbacks::none() };
        // SAFETY: the table lives through the call, the name has its length, and the types are those the module gave.
        let class = unsafe {
            assert_eq!(crate::managed::ferro_avalonia_managed_callbacks(&calls), FERRO_OK);
            let class = crate::managed::ferro_avalonia_class(c"NetOpenGl".as_ptr().cast(), 9, crate::managed::ferro_avalonia_type(-1));
            crate::managed::ferro_avalonia_class_hooks(class, HOOK_MEMBERS);
            class
        };
        let element = make(class);
        let control = element.object.downcast_ref::<OpenGlControlBase>().expect("the object is an OpenGL control");
        let known = get_error as *const () as isize;
        // SAFETY: the functions that are called have the signature of theirs; no other one is.
        let gl = unsafe {
            GlInterface::new(
                GlVersion::with_compatibility_profile(GlProfileType::OpenGLES, 3, 2, true),
                Rc::new(|name| match name {
                    "glGetString" => get_string as *const c_void,
                    "glGetIntegerv" => get_integerv as *const c_void,
                    _ => get_error as *const c_void,
                }),
            )
        };
        assert_eq!(address("glGetError"), 0, "no context is current");
        control.on_open_gl_init(&gl);
        control.on_open_gl_render(&gl, 70_000);
        control.on_open_gl_deinit(&gl);
        control.on_open_gl_lost();
        assert_eq!(address("glGetError"), 0, "the context is current for the calls only");
        assert_eq!(
            CALLED.with(RefCell::take),
            [
                (MEMBER_OPEN_GL_CONTROL_BASE_ON_OPEN_GL_INIT, 1 | 3 << 8 | 2 << 16 | 1 << 24, known),
                (MEMBER_OPEN_GL_CONTROL_BASE_ON_OPEN_GL_RENDER, 70_000, known),
                (MEMBER_OPEN_GL_CONTROL_BASE_ON_OPEN_GL_DEINIT, 0, known),
                (MEMBER_OPEN_GL_CONTROL_BASE_ON_OPEN_GL_LOST, 0, 0),
            ]
        );
        // The object .NET has is the control itself, and another element says what it is not.
        assert_eq!(ferro_avalonia_member(element.handle, MEMBER_OPEN_GL_CONTROL_BASE_REQUEST_NEXT_FRAME_RENDERING), FERRO_OK);
        let other = make(class_of("Border", 0));
        assert_eq!(ferro_avalonia_member(other.handle, MEMBER_OPEN_GL_CONTROL_BASE_REQUEST_NEXT_FRAME_RENDERING), FERRO_NOT_SUPPORTED);
        // SAFETY: the text is there until the next failure.
        assert_eq!(unsafe { CStr::from_ptr(ferro_last_error()) }, c"the element has no such member");
        other.release();
        // Without its object the control draws nothing.
        element.release();
        control.on_open_gl_render(&gl, 1);
        assert!(CALLED.with(RefCell::take).is_empty());
    }
}
