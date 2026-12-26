//! OpenGL of an application in the composition for .NET, by the rules of [`crate::members`]: the context that shares its textures with the one the
//! compositor draws with, the textures, and the frames an application draws into one (`OpenGlCompositionInterop`). All of that is for the UI thread.
//!
//! An application draws with the functions of the context, which it asks for by their names, into a texture of the graphics card, and the compositor
//! shows that texture: no pixel crosses here, and none is copied into the memory of the process. A context can be lost at any time, so what makes one
//! current, makes a texture or begins a frame gives an error then.

use crate::members_composition::{compositor_handle, compositor_of, drawing_surface_of, Completed, Told};
use crate::members_interop::follow;
use ferroui_base::reactive::IDisposable;
use ferroui_base::threading::Dispatcher;
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroReleaseFn, FerroStatus, FERRO_INVALID_STATE};
use ferroui_capi_base::{opaque, FerroBasePixelSize};
use ferroui_controls_opengl::composition::{
    CompositionGlContextOptions, CompositionGlTextureInfo, ICompositionGlContext, ICompositionGlTexture, ICompositionGlTextureLease, OpenGlCompositionInterop,
};
use ferroui_opengl::{GlProfileType, GlVersion, IGlContext, OpenGlError};
use std::ffi::c_void;
use std::future::Future;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

// ---- values ------------------------------------------------------------------------------------------------------------

/// The version of a context, with the fields the C ABI of `ferroui-opengl` has: this library leaves that part of it out.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroOpenglGlVersion {
    type_: i32,
    major: i32,
    minor: i32,
    is_compatibility_profile: bool,
}

impl FerroOpenglGlVersion {
    fn of(version: GlVersion) -> Self {
        Self {
            type_: version.type_() as i32,
            major: version.major(),
            minor: version.minor(),
            is_compatibility_profile: version.is_compatibility_profile(),
        }
    }

    fn version(self) -> GlVersion {
        let type_ = if self.type_ == GlProfileType::OpenGLES as i32 { GlProfileType::OpenGLES } else { GlProfileType::OpenGL };
        GlVersion::with_compatibility_profile(type_, self.major, self.minor, self.is_compatibility_profile)
    }
}

/// A texture to draw into, with the fields the C ABI of `ferroui-opengl` has.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FerroOpenglCompositionGlTextureInfo {
    texture_id: i32,
    target: i32,
    internal_format: i32,
    size: FerroBasePixelSize,
}

/// The versions an application would like to have, in this order, or none where it does not say.
///
/// # Safety
/// `versions` has `count` items where there are any.
unsafe fn versions(has_versions: bool, versions: *const FerroOpenglGlVersion, count: i64) -> Outcome<Option<Vec<GlVersion>>> {
    if !has_versions {
        return Ok(None);
    }
    // SAFETY: the caller's.
    let versions = unsafe { shim::slice(versions, count) }?;
    Ok(Some(versions.iter().map(|version| version.version()).collect()))
}

/// What a context, a texture or a frame cannot do in its state.
fn failed(error: OpenGlError) -> shim::Fault {
    shim::failed_as(FERRO_INVALID_STATE, &error)
}

/// Gives .NET a value of the object a handle is of.
///
/// # Safety
/// `out` can be written.
unsafe fn read<T, R>(object: Outcome<T>, out: *mut R, value: impl FnOnce(T) -> Outcome<R>) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        shim::ui()?;
        out.set(value(object?)?);
        Ok(())
    })
}

/// Ends the task of .NET with what a future gives: at once where that is known, and by a job of the dispatcher otherwise.
fn end_with(work: impl Future<Output = FerroHandle> + 'static, told: Told) {
    let mut work = Box::pin(work);
    match work.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(handle) => told.tell(Ok(handle)),
        Poll::Pending => drop(Dispatcher::ui_thread().spawn_local(async move { told.tell(Ok(work.await)) })),
    }
}

// ---- the context that fits the compositor ------------------------------------------------------------------------------

/// Calls with the handle of a context whose textures the compositor can show, 0 where the platform or the renderer has none; why is in the log. The
/// context has the first of the versions the platform can make one of. UI thread only.
///
/// # Safety
/// `gl_profiles` has `gl_profiles_count` items where there are any; `completed_release` takes the data once.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_compositor_try_create_compatible_gl_context_async(
    this: FerroHandle,
    has_gl_profiles: bool,
    gl_profiles: *const FerroOpenglGlVersion,
    gl_profiles_count: i64,
    completed: Completed,
    completed_data: *mut c_void,
    completed_release: FerroReleaseFn,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, here and below.
        let told = unsafe { Told::of(completed, completed_data, completed_release) }?;
        shim::ui()?;
        let mut options = CompositionGlContextOptions::new();
        options.set_gl_profiles(unsafe { versions(has_gl_profiles, gl_profiles, gl_profiles_count) }?);
        let context = OpenGlCompositionInterop::try_create_compatible_gl_context_async(&compositor_of(this)?, Some(&options));
        end_with(async move { opaque::optional_insert_rc_dyn(context.await) }, told);
        Ok(())
    })
}

fn composed(handle: FerroHandle) -> Outcome<Rc<dyn ICompositionGlContext>> {
    opaque::get_rc_dyn(handle)
}

/// Writes the handle of the compositor a context was made for. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gl_context_compositor(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(composed(this), out, |context| Ok(compositor_handle(context.compositor()))) }
}

/// Writes the handle of the OpenGL context itself. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gl_context_gl_context(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(composed(this), out, |context| Ok(opaque::insert_rc_dyn(context.gl_context()))) }
}

/// Writes whether the compositor can still show textures of the context: not once it or its own context is lost. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gl_context_is_valid_for_interop(this: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(composed(this), out, |context| Ok(context.is_valid_for_interop())) }
}

/// A texture of .NET. It has the context, which FerroUI's texture does not keep alive: an application need not hold it.
struct Texture {
    _context: Rc<dyn ICompositionGlContext>,
    texture: Rc<dyn ICompositionGlTexture>,
}

/// A frame of .NET, with the texture it is drawn into.
struct Frame {
    _texture: Rc<Texture>,
    lease: Rc<dyn ICompositionGlTextureLease>,
}

/// Makes a texture whose frames a surface shows, and writes its handle. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gl_context_create_texture(
    this: FerroHandle,
    surface: FerroHandle,
    size: FerroBasePixelSize,
    out: *mut FerroHandle,
) -> FerroStatus {
    let made = |context: Rc<dyn ICompositionGlContext>| {
        let texture = context.try_create_texture(&drawing_surface_of(surface)?, size.into_rust()?).map_err(failed)?;
        Ok(opaque::insert(Texture { _context: context, texture }))
    };
    // SAFETY: the caller's.
    unsafe { read(composed(this), out, made) }
}

/// Releases a context and its textures, and calls once the compositor needs none of them any more. UI thread only.
///
/// # Safety
/// `completed_release` takes the data once.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gl_context_dispose_async(
    this: FerroHandle,
    completed: Completed,
    completed_data: *mut c_void,
    completed_release: FerroReleaseFn,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let told = unsafe { Told::of(completed, completed_data, completed_release) }?;
        shim::ui()?;
        let context = composed(this)?;
        let disposed = context.dispose_async();
        end_with(
            async move {
                // The job of the disposal has the context for as long as it needs it, and so does this.
                _ = disposed.await;
                drop(context);
                0
            },
            told,
        );
        Ok(())
    })
}

// ---- a texture and its frames ------------------------------------------------------------------------------------------

/// Writes the size of a texture. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gl_texture_size(this: FerroHandle, out: *mut FerroBasePixelSize) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(opaque::get_rc::<Texture>(this), out, |own| Ok(FerroBasePixelSize::from_rust(&own.texture.size()))) }
}

/// Writes whether a frame can begin: there is none, and the compositor has taken the last one. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gl_texture_is_ready_for_draw(this: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(opaque::get_rc::<Texture>(this), out, |own| Ok(own.texture.is_ready_for_draw())) }
}

/// Begins a frame, and writes its handle. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gl_texture_begin_draw(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    let begun = |texture: Rc<Texture>| {
        let lease = texture.texture.try_begin_draw().map_err(failed)?;
        Ok(opaque::insert(Frame { _texture: texture, lease }))
    };
    // SAFETY: the caller's.
    unsafe { read(opaque::get_rc(this), out, begun) }
}

/// Releases a texture, and calls once the compositor does not need it any more. UI thread only.
///
/// # Safety
/// `completed_release` takes the data once.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gl_texture_dispose_async(
    this: FerroHandle,
    completed: Completed,
    completed_data: *mut c_void,
    completed_release: FerroReleaseFn,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let told = unsafe { Told::of(completed, completed_data, completed_release) }?;
        shim::ui()?;
        let own = opaque::get_rc::<Texture>(this)?;
        let disposed = own.texture.dispose_async();
        end_with(
            async move {
                _ = disposed.await;
                drop(own);
                0
            },
            told,
        );
        Ok(())
    })
}

/// Writes which texture a frame is drawn into. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gl_texture_lease_texture_info(
    this: FerroHandle,
    out: *mut FerroOpenglCompositionGlTextureInfo,
) -> FerroStatus {
    let info = |frame: Rc<Frame>| {
        let CompositionGlTextureInfo { texture_id, target, internal_format, size } = frame.lease.texture_info();
        Ok(FerroOpenglCompositionGlTextureInfo { texture_id, target, internal_format, size: FerroBasePixelSize::from_rust(&size) })
    };
    // SAFETY: the caller's.
    unsafe { read(opaque::get_rc(this), out, info) }
}

/// Has the surface show a frame, and calls once its texture can be drawn into again, or with the failure. UI thread only.
///
/// # Safety
/// `completed_release` takes the data once.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_composition_gl_texture_lease_present_async(
    this: FerroHandle,
    completed: Completed,
    completed_data: *mut c_void,
    completed_release: FerroReleaseFn,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let told = unsafe { Told::of(completed, completed_data, completed_release) }?;
        shim::ui()?;
        let frame = opaque::get_rc::<Frame>(this)?;
        // What is refused is the error of the call, and no task ends with it.
        let presented = ferroui_base::unless_refused!(frame.lease.present_async(), return Ok(()));
        follow(&presented, told);
        Ok(())
    })
}

/// Ends a frame, which nobody sees, where it was not presented. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_i_composition_gl_texture_lease_dispose(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::ui()?;
        opaque::get_rc::<Frame>(this)?.lease.dispose();
        Ok(())
    })
}

// ---- the context itself ------------------------------------------------------------------------------------------------

fn gl(handle: FerroHandle) -> Outcome<Rc<dyn IGlContext>> {
    opaque::get_rc_dyn(handle)
}

/// A context that is current for as long as somebody has the handle of this; then the one from before is.
struct Current(Rc<dyn IDisposable>);

impl Drop for Current {
    fn drop(&mut self) {
        self.0.dispose();
    }
}

/// What a context has for .NET.
macro_rules! of_context {
    ($($name:ident $out:ty, $value:expr;)*) => {$(
        /// Writes what the function is named after. UI thread only.
        ///
        /// # Safety
        /// `out` can be written.
        #[no_mangle]
        pub unsafe extern "C" fn $name(this: FerroHandle, out: *mut $out) -> FerroStatus {
            // SAFETY: the caller's.
            unsafe { read(gl(this), out, $value) }
        }
    )*};
}

of_context! {
    ferro_avalonia_i_gl_context_version FerroOpenglGlVersion, |context| Ok(FerroOpenglGlVersion::of(context.version()));
    ferro_avalonia_i_gl_context_sample_count i32, |context| Ok(context.sample_count());
    ferro_avalonia_i_gl_context_stencil_size i32, |context| Ok(context.stencil_size());
    ferro_avalonia_i_gl_context_is_lost bool, |context| Ok(context.is_lost());
    ferro_avalonia_i_gl_context_can_create_shared_context bool, |context| Ok(context.can_create_shared_context());
    ferro_avalonia_i_gl_context_make_current FerroHandle, |context| Ok(opaque::insert(Current(context.try_make_current().map_err(failed)?)));
    ferro_avalonia_i_gl_context_ensure_current FerroHandle, |context| Ok(opaque::insert(Current(context.try_ensure_current().map_err(failed)?)));
}

/// Writes whether two contexts have the same objects. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_gl_context_is_shared_with(this: FerroHandle, context: FerroHandle, out: *mut bool) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { read(gl(this), out, |own| Ok(own.is_shared_with(&*gl(context)?))) }
}

/// Makes a context that has the same objects, and writes its handle, 0 where there cannot be one. UI thread only.
///
/// # Safety
/// `preferred_versions` has `preferred_versions_count` items where there are any; `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_i_gl_context_create_shared_context(
    this: FerroHandle,
    has_preferred_versions: bool,
    preferred_versions: *const FerroOpenglGlVersion,
    preferred_versions_count: i64,
    out: *mut FerroHandle,
) -> FerroStatus {
    let shared = |context: Rc<dyn IGlContext>| {
        // SAFETY: the caller's.
        let versions = unsafe { versions(has_preferred_versions, preferred_versions, preferred_versions_count) }?;
        Ok(opaque::optional_insert_rc_dyn(context.create_shared_context(versions.as_deref())))
    };
    // SAFETY: the caller's.
    unsafe { read(gl(this), out, shared) }
}

/// Releases a context. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_i_gl_context_dispose(this: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::ui()?;
        gl(this)?.dispose();
        Ok(())
    })
}

/// The address of the function `name` of a context, which has to be current; 0 where it has none.
pub(crate) fn address_of(handle: FerroHandle, name: &str) -> isize {
    gl(handle).map_or(0, |context| context.gl_interface().get_proc_address(name) as isize)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use ferroui_base::platform::{IOptionalFeatureProvider, IPlatformGraphicsContext};
    use ferroui_base::reactive::Disposable;
    use ferroui_base::rendering::composition::{CompositionDrawingSurface, Compositor, ServerJobTask};
    use ferroui_base::threading::JoinHandle;
    use ferroui_base::PixelSize;
    use ferroui_capi::FERRO_OK;
    use ferroui_opengl::GlInterface;
    use std::any::{Any, TypeId};
    use std::cell::{Cell, RefCell};

    /// A context that says when it is current, and cannot be once it is lost.
    #[derive(Default)]
    struct Said {
        calls: Rc<RefCell<Vec<&'static str>>>,
        is_lost: Cell<bool>,
    }

    impl IOptionalFeatureProvider for Said {
        fn try_get_feature(&self, _: TypeId) -> Option<Rc<dyn Any>> {
            None
        }
    }

    impl IPlatformGraphicsContext for Said {
        fn is_lost(&self) -> bool {
            self.is_lost.get()
        }

        fn ensure_current(&self) -> Rc<dyn IDisposable> {
            self.make_current()
        }

        fn dispose(&self) {
            self.calls.borrow_mut().push("disposed");
        }

        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    impl IGlContext for Said {
        fn version(&self) -> GlVersion {
            GlVersion::with_compatibility_profile(GlProfileType::OpenGLES, 3, 2, true)
        }

        fn gl_interface(&self) -> Rc<GlInterface> {
            unreachable!("no function of OpenGL is called")
        }

        fn sample_count(&self) -> i32 {
            4
        }

        fn stencil_size(&self) -> i32 {
            8
        }

        fn make_current(&self) -> Rc<dyn IDisposable> {
            self.calls.borrow_mut().push("current");
            let calls = self.calls.clone();
            Disposable::create(move || calls.borrow_mut().push("restored"))
        }

        fn try_make_current(&self) -> Result<Rc<dyn IDisposable>, OpenGlError> {
            if self.is_lost.get() { Err(OpenGlError::new("The context is lost.")) } else { Ok(self.make_current()) }
        }

        fn is_shared_with(&self, context: &dyn IGlContext) -> bool {
            context.sample_count() == self.sample_count()
        }

        fn can_create_shared_context(&self) -> bool {
            true
        }

        fn create_shared_context(&self, versions: Option<&[GlVersion]>) -> Option<Rc<dyn IGlContext>> {
            versions.is_some_and(|versions| versions == [self.version()]).then(|| Rc::new(Said::default()) as Rc<dyn IGlContext>)
        }
    }

    /// A handle holds a context current, and a lost one is refused with its text; a shared one is made of the versions of the caller.
    pub fn a_context_is_current_as_long_as_its_handle() {
        let said = Rc::new(Said::default());
        let own = opaque::insert_rc_dyn::<dyn IGlContext>(said.clone());
        let (mut current, mut shared, mut is_shared) = (0, 0, false);
        let mut version = FerroOpenglGlVersion { type_: 0, major: 0, minor: 0, is_compatibility_profile: false };
        // SAFETY: the places can be written, and the list has one item.
        unsafe {
            assert_eq!(ferro_avalonia_i_gl_context_make_current(own, &mut current), FERRO_OK);
            assert_eq!(*said.calls.borrow(), ["current"]);
            opaque::ferro_opaque_release(current);
            assert_eq!(*said.calls.borrow(), ["current", "restored"]);
            assert_eq!(ferro_avalonia_i_gl_context_version(own, &mut version), FERRO_OK);
            assert_eq!((version.type_, version.major, version.minor, version.is_compatibility_profile), (1, 3, 2, true));
            assert_eq!(ferro_avalonia_i_gl_context_create_shared_context(own, false, std::ptr::null(), 0, &mut shared), FERRO_OK);
            assert_eq!(shared, 0, "There is none without a version");
            assert_eq!(ferro_avalonia_i_gl_context_create_shared_context(own, true, &version, 1, &mut shared), FERRO_OK);
            assert_eq!(ferro_avalonia_i_gl_context_is_shared_with(own, shared, &mut is_shared), FERRO_OK);
            assert!(is_shared);
            said.is_lost.set(true);
            assert_eq!(ferro_avalonia_i_gl_context_make_current(own, &mut current), FERRO_INVALID_STATE);
        }
        assert_eq!(ferro_avalonia_i_gl_context_dispose(own), FERRO_OK);
        assert_eq!(*said.calls.borrow(), ["current", "restored", "disposed"]);
        opaque::ferro_opaque_release(shared);
        opaque::ferro_opaque_release(own);
    }

    /// A context of the composition with one texture, whose frame can be begun once.
    struct Drawn(Rc<Said>, Rc<Cell<bool>>);

    impl ICompositionGlContext for Drawn {
        fn compositor(&self) -> Rc<Compositor> {
            unreachable!("nobody asks for it")
        }

        fn gl_context(&self) -> Rc<dyn IGlContext> {
            self.0.clone()
        }

        fn is_valid_for_interop(&self) -> bool {
            !self.0.is_lost()
        }

        fn try_create_texture(&self, _: &CompositionDrawingSurface, _: PixelSize) -> Result<Rc<dyn ICompositionGlTexture>, OpenGlError> {
            Err(OpenGlError::new("There is no surface."))
        }

        fn dispose_async(&self) -> JoinHandle<()> {
            Dispatcher::ui_thread().spawn_local(async {})
        }
    }

    impl ICompositionGlTexture for Drawn {
        fn size(&self) -> PixelSize {
            PixelSize::new(20, 10)
        }

        fn is_ready_for_draw(&self) -> bool {
            !self.1.get()
        }

        fn try_begin_draw(&self) -> Result<Rc<dyn ICompositionGlTextureLease>, OpenGlError> {
            if self.1.replace(true) { Err(OpenGlError::new("The texture is being drawn into.")) } else { Ok(Rc::new(Drawn(self.0.clone(), self.1.clone()))) }
        }

        fn dispose_async(&self) -> JoinHandle<()> {
            Dispatcher::ui_thread().spawn_local(async {})
        }
    }

    impl IDisposable for Drawn {
        fn dispose(&self) {
            self.1.set(false);
        }
    }

    impl ICompositionGlTextureLease for Drawn {
        fn texture_info(&self) -> CompositionGlTextureInfo {
            CompositionGlTextureInfo::new(7, 0x0DE1, 0x8058, PixelSize::new(20, 10))
        }

        fn present_async(&self) -> ServerJobTask<()> {
            self.dispose();
            ServerJobTask::from_result(())
        }
    }

    /// A frame keeps its texture and the context of that, one is drawn at a time, and the task of a presented one ends.
    pub fn a_frame_keeps_what_it_is_drawn_with() {
        unsafe extern "C" fn ended(data: *mut c_void, status: i32, _: FerroHandle) {
            // SAFETY: the cell of the test, which is still there.
            unsafe { &*data.cast::<Cell<i32>>() }.set(status);
        }
        let drawn = Rc::new(Drawn(Rc::default(), Rc::default()));
        let alive = Rc::downgrade(&drawn);
        let texture = opaque::insert(Texture { _context: drawn.clone(), texture: drawn });
        let (mut frame, mut other, mut is_ready) = (0, 0, true);
        let mut info = FerroOpenglCompositionGlTextureInfo { texture_id: 0, target: 0, internal_format: 0, size: FerroBasePixelSize { width: 0, height: 0 } };
        let done = Cell::new(1);
        // SAFETY: the places can be written, and the cell outlives the call that ends the task at once.
        unsafe {
            assert_eq!(ferro_avalonia_i_composition_gl_texture_begin_draw(texture, &mut frame), FERRO_OK);
            assert_eq!(ferro_avalonia_i_composition_gl_texture_begin_draw(texture, &mut other), FERRO_INVALID_STATE);
            opaque::ferro_opaque_release(texture);
            assert!(alive.upgrade().is_some(), "A frame has its texture");
            assert_eq!(ferro_avalonia_i_composition_gl_texture_lease_texture_info(frame, &mut info), FERRO_OK);
            assert_eq!((info.texture_id, info.target, info.internal_format, info.size.width, info.size.height), (7, 0x0DE1, 0x8058, 20, 10));
            let data = std::ptr::from_ref(&done).cast_mut().cast();
            assert_eq!(ferro_avalonia_i_composition_gl_texture_lease_present_async(frame, Some(ended), data, None), FERRO_OK);
            assert_eq!(done.get(), FERRO_OK);
            assert_eq!(ferro_avalonia_i_composition_gl_texture_is_ready_for_draw(frame, &mut is_ready), ferroui_capi::FERRO_TYPE_MISMATCH, "A frame is no texture");
        }
        opaque::ferro_opaque_release(frame);
        assert!(alive.upgrade().is_none(), "Nobody has the texture any more");
    }
}
