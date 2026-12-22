use super::egl_consts::*;
use super::egl_display_utils::{required_egl, EglConfigInfo, EglDisplayUtils};
use super::{EglContext, EglContextOptions, EglDisplayCreationOptions, EglDisplayOptions, EglInterface, EglSurface};
use crate::OpenGlError;
use ferroui_base::platform::IPlatformGraphicsContext;
use ferroui_base::reactive::{Disposable, IDisposable};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// A display of EGL: the configuration that was chosen for it and the contexts and surfaces
/// that are created on it.
// The original guards the display with a monitor, which a deriving class can share with
// the contexts of the display (`DisplayLockIsSharedWithContexts`, `ContextSharedSyncRoot`).
// The display and its contexts are `Rc` objects of one thread here (not `Send`; the
// platform graphics bind the display to its thread), so no second thread can enter
// either: `lock` returns a handle that does nothing and the two members have nothing to
// share.
pub struct EglDisplay {
    this: Weak<EglDisplay>,
    egl: Rc<EglInterface>,
    display: Cell<isize>,
    options: EglDisplayOptions,
    config: EglConfigInfo,
    is_lost: Cell<bool>,
    supports_sharing: bool,
    contexts: RefCell<Vec<Rc<EglContext>>>,
    partial_presentation_support: EglPartialPresentationSupport,
}

/// What the display offers for partial presentation (upstream 070c3be990): the extensions,
/// with the entry points they need.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EglPartialPresentationSupport {
    /// `EGL_EXT_buffer_age`.
    pub buffer_age: bool,
    /// `EGL_KHR_partial_update` with `eglSetDamageRegionKHR`.
    pub partial_update: bool,
    /// `EGL_KHR_swap_buffers_with_damage` with its entry point.
    pub swap_buffers_with_damage_khr: bool,
    /// `EGL_EXT_swap_buffers_with_damage` with its entry point.
    pub swap_buffers_with_damage_ext: bool,
}

impl EglPartialPresentationSupport {
    /// The support of the extension string of a display (names separated by spaces) with the
    /// entry points the library has.
    pub fn from_extensions(
        extensions: &str,
        has_set_damage_region: bool,
        has_swap_with_damage_khr: bool,
        has_swap_with_damage_ext: bool,
    ) -> Self {
        let has = |name: &str| extensions.split_ascii_whitespace().any(|extension| extension == name);
        Self {
            buffer_age: has("EGL_EXT_buffer_age"),
            partial_update: has("EGL_KHR_partial_update") && has_set_damage_region,
            swap_buffers_with_damage_khr: has("EGL_KHR_swap_buffers_with_damage") && has_swap_with_damage_khr,
            swap_buffers_with_damage_ext: has("EGL_EXT_swap_buffers_with_damage") && has_swap_with_damage_ext,
        }
    }
}

impl EglDisplay {
    /// The default display of the EGL library of the system (`new EglDisplay()`):
    /// the interface is [`EglInterface::new_default`].
    pub fn new_default() -> Result<Rc<EglDisplay>, OpenGlError> {
        let egl = EglInterface::new_default()?;
        Self::new_with_creation_options(EglDisplayCreationOptions {
            base: EglDisplayOptions { egl: Some(Rc::new(egl)), ..Default::default() },
            ..Default::default()
        })
    }

    /// Creates the display the options describe (`new EglDisplay(EglDisplayCreationOptions)`).
    pub fn new_with_creation_options(options: EglDisplayCreationOptions) -> Result<Rc<EglDisplay>, OpenGlError> {
        let display = EglDisplayUtils::create_display(&options)?;
        Self::new(display, options.base)
    }

    /// Wraps a display of EGL and chooses its configuration.
    ///
    /// # Panics
    /// Panics when `display` is zero.
    pub fn new(display: isize, options: EglDisplayOptions) -> Result<Rc<EglDisplay>, OpenGlError> {
        let egl = required_egl(&options.egl);
        let supports_sharing = options.supports_context_sharing;
        if display == 0 {
            panic!("Value does not fall within the expected range.");
        }

        let config = EglDisplayUtils::initialize_and_get_config(
            &egl,
            display,
            options.gl_versions.as_deref(),
            options.probe_config.as_ref(),
            options.allow_pbuffer_only_configs,
        )?;

        let partial_presentation_support = EglPartialPresentationSupport::from_extensions(
            &egl.query_string(display, EGL_EXTENSIONS).unwrap_or_default(),
            egl.is_set_damage_region_khr_available(),
            egl.is_swap_buffers_with_damage_khr_available(),
            egl.is_swap_buffers_with_damage_ext_available(),
        );

        Ok(Rc::new_cyclic(|this| Self {
            this: this.clone(),
            egl,
            display: Cell::new(display),
            options,
            config,
            is_lost: Cell::new(false),
            supports_sharing,
            contexts: RefCell::new(Vec::new()),
            partial_presentation_support,
        }))
    }

    /// What the display offers for partial presentation.
    pub fn partial_presentation_support(&self) -> EglPartialPresentationSupport {
        self.partial_presentation_support
    }

    fn this(&self) -> Rc<EglDisplay> {
        self.this.upgrade().expect("a display that is called is alive")
    }

    pub fn supports_sharing(&self) -> bool {
        self.supports_sharing
    }

    pub fn handle(&self) -> isize {
        self.display.get()
    }

    pub fn config(&self) -> isize {
        self.config.config()
    }

    pub(crate) fn single_context(&self) -> bool {
        !self.options.supports_multiple_contexts
    }

    pub fn egl_interface(&self) -> &Rc<EglInterface> {
        &self.egl
    }

    pub(crate) fn api(&self) -> i32 {
        self.config.api()
    }

    /// Creates a context of the display.
    ///
    /// # Panics
    /// Panics when the options name a context to share with and the display does not
    /// support sharing (the `NotSupportedException` of the original).
    pub fn create_context(&self, options: Option<EglContextOptions>) -> Result<Rc<EglContext>, OpenGlError> {
        if self.single_context() && !self.contexts.borrow().is_empty() {
            return Err(OpenGlError::new("This EGLDisplay can only have one active context"));
        }

        let options = options.unwrap_or_default();
        let share = options.share_with;
        if share.is_some() && !self.supports_sharing {
            panic!("Context sharing is not supported by this display");
        }

        let mut offscreen_surface = options.offscreen_surface;

        if offscreen_surface.is_none() {
            // Check if eglMakeCurrent can work with EGL_NONE as read-write surfaces
            let extensions = self.egl.query_string(self.handle(), EGL_EXTENSIONS);
            if !extensions.is_some_and(|extensions| extensions.contains("EGL_KHR_surfaceless_context")) {
                // Attempt to create a PBuffer as a surface for offscreen rendering. Deviation: the
                // original combines the bits with `|`, a test that never fails; the bit is tested
                // with `&`, so a config without PBUFFER surfaces gets this error before the
                // creation below fails with a less clear one.
                if (self.config.surface_type() & EGL_PBUFFER_BIT) == 0 {
                    return Err(OpenGlError::new(
                        "Platform doesn't support EGL_KHR_surfaceless_context and PBUFFER surfaces",
                    ));
                }

                let p_buffer_surface = self.egl.create_pbuffer_surface(
                    self.display.get(),
                    self.config(),
                    Some(&[EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE]),
                );
                if p_buffer_surface == 0 {
                    return Err(OpenGlError::get_formatted_exception_for_egl("eglCreatePBufferSurface", &self.egl));
                }

                offscreen_surface = Some(EglSurface::new(&self.this(), p_buffer_surface));
            }
        }

        let previous_api = self.egl.query_api();
        self.egl.bind_api(self.config.api());
        let ctx = self.egl.create_context(
            self.display.get(),
            self.config(),
            share.as_ref().map_or(0, |share| share.context()),
            self.config.attributes(),
        );
        if previous_api != EGL_NONE {
            self.egl.bind_api(previous_api);
        }
        if ctx == 0 {
            let ex = OpenGlError::get_formatted_exception_for_egl("eglCreateContext", &self.egl);
            if let Some(offscreen_surface) = &offscreen_surface {
                offscreen_surface.dispose();
            }
            return Err(ex);
        }

        let rv = EglContext::new(
            &self.this(),
            self.egl.clone(),
            share,
            ctx,
            offscreen_surface.clone(),
            self.config.version(),
            self.config.sample_count(),
            self.config.stencil_size(),
            options.dispose_callback,
            options.extra_features.unwrap_or_default(),
        );
        let rv = match rv {
            Ok(context) => context,
            Err(error) => {
                // The context has not entered the display's owned list yet.
                // In particular, another wrapper may keep the native display
                // alive, so eglTerminate cannot be relied on for this cleanup.
                self.egl.destroy_context(self.handle(), ctx);
                if let Some(surface) = &offscreen_surface {
                    surface.dispose();
                }
                return Err(error);
            }
        };
        self.contexts.borrow_mut().push(rv.clone());
        Ok(rv)
    }

    pub fn create_window_surface(&self, window: isize) -> Result<Rc<EglSurface>, OpenGlError> {
        if window == 0 {
            return Err(OpenGlError::new(format!("Window {window} is invalid.")));
        }

        let lock = self.lock();
        let s = self.egl.create_window_surface(self.handle(), self.config(), window, Some(&[EGL_NONE, EGL_NONE]));
        let result = if s == 0 {
            Err(OpenGlError::get_formatted_exception_for_egl("eglCreateWindowSurface", &self.egl))
        } else {
            Ok(EglSurface::new(&self.this(), s))
        };
        lock.dispose();
        result
    }

    /// Creates a surface from a buffer of another API. `attribs` is terminated with
    /// `EGL_NONE`. (The two overloads of the original, with an array and with a pointer,
    /// are this one function.)
    pub fn create_pbuffer_from_client_buffer(
        &self,
        buffer_type: i32,
        handle: isize,
        attribs: &[i32],
    ) -> Result<Rc<EglSurface>, OpenGlError> {
        let lock = self.lock();
        let s = self.egl.create_pbuffer_from_client_buffer(self.handle(), buffer_type, handle, self.config(), Some(attribs));

        let result = if s == 0 {
            Err(OpenGlError::get_formatted_exception_for_egl("eglCreatePbufferFromClientBuffer", &self.egl))
        } else {
            Ok(EglSurface::new(&self.this(), s))
        };
        lock.dispose();
        result
    }

    pub(crate) fn on_context_lost(&self, _context: &EglContext) {
        if self.options.context_loss_is_display_loss {
            self.is_lost.set(true);
        }
    }

    pub(crate) fn on_context_disposed(&self, context: &EglContext) {
        self.contexts.borrow_mut().retain(|other| !std::ptr::eq(&**other, context));
    }

    pub fn is_lost(&self) -> bool {
        if self.is_lost.get() || self.display.get() == 0 {
            return true;
        }
        if self.options.device_lost_check_callback.as_ref().is_some_and(|callback| callback()) {
            self.is_lost.set(true);
            return true;
        }
        false
    }

    /// Enters the lock of the display; see the note of the type.
    pub fn lock(&self) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }
}

impl IDisposable for EglDisplay {
    fn dispose(&self) {
        let contexts = self.contexts.borrow().clone();
        for ctx in contexts {
            ctx.dispose();
        }
        self.contexts.borrow_mut().clear();
        if self.display.get() != 0 {
            if let Some(lifetime) = &self.options.native_lifetime {
                lifetime.dispose();
            } else {
                self.egl.terminate(self.display.get());
            }
        }
        self.display.set(0);
        if let Some(dispose_callback) = &self.options.dispose_callback {
            dispose_callback();
        }
    }
}

#[cfg(test)]
mod tests {
    // Not ports: the upstream project has no tests of the display.
    use super::*;
    use crate::GetProcAddress;
    use std::ffi::c_void;

    ferroui_base::ferro_thread_local! {
        static TERMINATED: Cell<i32> = const { Cell::new(0) };
        static DESTROYED_SURFACES: Cell<i32> = const { Cell::new(0) };
        static DESTROYED_CONTEXTS: Cell<i32> = const { Cell::new(0) };
        static CURRENT_CONTEXT: Cell<isize> = const { Cell::new(0) };
    }

    unsafe extern "system" fn get_error() -> i32 {
        EGL_BAD_ALLOC
    }

    unsafe extern "system" fn initialize(_display: isize, major: *mut i32, minor: *mut i32) -> u32 {
        // SAFETY: the interface passes valid pointers.
        unsafe {
            *major = 1;
            *minor = 5;
        }
        1
    }

    unsafe extern "system" fn bind_api(_api: i32) -> u32 {
        1
    }

    unsafe extern "system" fn choose_config(
        _display: isize,
        _attribs: *const i32,
        configs: *mut isize,
        config_size: i32,
        num_configs: *mut i32,
    ) -> u32 {
        // SAFETY: the interface passes a valid count pointer and a buffer of `config_size`
        // configurations or null.
        unsafe {
            if !configs.is_null() && config_size >= 1 {
                *configs = 11;
                if config_size >= 2 {
                    *configs.add(1) = 22;
                }
                *num_configs = config_size.min(2);
            } else {
                *num_configs = 2;
            }
        }
        1
    }

    unsafe extern "system" fn get_config_attrib(_display: isize, _config: isize, attr: i32, rv: *mut i32) -> u32 {
        // SAFETY: the interface passes a valid pointer.
        unsafe {
            *rv = if attr == EGL_SAMPLES { 4 } else { 8 };
        }
        1
    }

    unsafe extern "system" fn terminate(_display: isize) {
        TERMINATED.with(|count| count.set(count.get() + 1));
    }

    unsafe extern "system" fn create_window_surface(
        _display: isize,
        _config: isize,
        window: isize,
        _attrs: *const i32,
    ) -> isize {
        // The window 13 stands for one a surface cannot be created for.
        if window == 13 {
            0
        } else {
            77
        }
    }

    unsafe extern "system" fn destroy_surface(_display: isize, _surface: isize) {
        DESTROYED_SURFACES.with(|count| count.set(count.get() + 1));
    }

    unsafe extern "system" fn other() {}

    unsafe extern "system" fn query_api() -> i32 { EGL_NONE }
    unsafe extern "system" fn current_display() -> isize { if CURRENT_CONTEXT.with(Cell::get) == 0 { 0 } else { 5 } }
    unsafe extern "system" fn current_context() -> isize { CURRENT_CONTEXT.with(Cell::get) }
    unsafe extern "system" fn current_surface(_: i32) -> isize { 77 }
    unsafe extern "system" fn query_string(_: isize, _: i32) -> *const std::ffi::c_char { std::ptr::null() }
    unsafe extern "system" fn create_context(_: isize, _: isize, _: isize, _: *const i32) -> isize { 88 }
    unsafe extern "system" fn create_pbuffer(_: isize, _: isize, _: *const i32) -> isize { 77 }
    unsafe extern "system" fn make_current(_: isize, _: isize, _: isize, context: isize) -> u32 {
        if context == 88 { return 0; }
        CURRENT_CONTEXT.with(|c| c.set(context));
        1
    }
    unsafe extern "system" fn destroy_context(_: isize, _: isize) {
        DESTROYED_CONTEXTS.with(|n| n.set(n.get() + 1));
    }

    fn egl() -> Rc<EglInterface> {
        let loader: GetProcAddress = Rc::new(|name: &str| match name {
            "eglGetError" => get_error as *const c_void,
            "eglInitialize" => initialize as *const c_void,
            "eglBindAPI" => bind_api as *const c_void,
            "eglChooseConfig" => choose_config as *const c_void,
            "eglGetConfigAttrib" => get_config_attrib as *const c_void,
            "eglTerminate" => terminate as *const c_void,
            "eglCreateWindowSurface" => create_window_surface as *const c_void,
            "eglDestroySurface" => destroy_surface as *const c_void,
            "eglQueryAPI" => query_api as *const c_void,
            "eglQueryString" => query_string as *const c_void,
            "eglGetCurrentDisplay" => current_display as *const c_void,
            "eglGetCurrentContext" => current_context as *const c_void,
            "eglGetCurrentSurface" => current_surface as *const c_void,
            "eglCreateContext" => create_context as *const c_void,
            "eglCreatePbufferSurface" => create_pbuffer as *const c_void,
            "eglMakeCurrent" => make_current as *const c_void,
            "eglDestroyContext" => destroy_context as *const c_void,
            name if name.ends_with("EXT") || name.ends_with("KHR") => std::ptr::null(),
            _ => other as *const c_void,
        });
        // SAFETY: the loader returns functions of the declared signatures for the entry
        // points the tests call.
        Rc::new(unsafe { EglInterface::new(&loader) })
    }

    fn options() -> EglDisplayOptions {
        EglDisplayOptions { egl: Some(egl()), ..Default::default() }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn partial_presentation_needs_the_extension_and_its_entry_point() {
        let extensions = "EGL_KHR_image_base EGL_EXT_buffer_age EGL_KHR_partial_update EGL_EXT_swap_buffers_with_damage";
        let support = EglPartialPresentationSupport::from_extensions(extensions, true, true, false);
        assert!(support.buffer_age);
        assert!(support.partial_update);
        // The extension of the other vendor is not named; the one named has no entry point.
        assert!(!support.swap_buffers_with_damage_khr);
        assert!(!support.swap_buffers_with_damage_ext);
        assert_eq!(EglPartialPresentationSupport::from_extensions("", true, true, true), Default::default());
        // A name is matched whole.
        assert!(!EglPartialPresentationSupport::from_extensions("EGL_EXT_buffer_age2", true, true, true).buffer_age);
    }

    #[test]
    #[ignore = "requires a native EGL/GLES display"]
    fn native_current_context_is_unbound_on_disposal() {
        let display = EglDisplay::new_default().expect("native EGL display");
        let context = display.create_context(None).expect("native GLES context");
        let current = context.make_current_with_surface(None).unwrap();
        assert_eq!(display.egl_interface().get_current_context(), context.context());
        eprintln!("NATIVE_EGL_RENDERER {:?}", crate::IGlContext::gl_interface(&*context).renderer());
        context.dispose();
        assert_eq!(display.egl_interface().get_current_context(), 0);
        current.dispose();
        display.dispose();
        eprintln!("NATIVE_EGL_DISPOSAL_PASS current_context=unbound");
    }

    #[test]
    fn failed_context_initialization_releases_native_context_without_terminating_display() {
        let display = EglDisplay::new(5, options()).unwrap();
        let contexts = DESTROYED_CONTEXTS.with(Cell::get);
        let surfaces = DESTROYED_SURFACES.with(Cell::get);
        let terminated = TERMINATED.with(Cell::get);
        CURRENT_CONTEXT.with(|c| c.set(42));
        // eglCreateContext succeeds; its first eglMakeCurrent fails. No context
        // entered the display's owned list, and another wrapper could be active.
        assert!(display.create_context(None).is_err());
        assert_eq!(DESTROYED_CONTEXTS.with(Cell::get), contexts + 1);
        assert_eq!(DESTROYED_SURFACES.with(Cell::get), surfaces + 1);
        assert_eq!(CURRENT_CONTEXT.with(Cell::get), 42);
        assert_eq!(TERMINATED.with(Cell::get), terminated);
        display.dispose();
        assert_eq!(DESTROYED_CONTEXTS.with(Cell::get), contexts + 1);
        assert_eq!(DESTROYED_SURFACES.with(Cell::get), surfaces + 1);
        CURRENT_CONTEXT.with(|c| c.set(0));
    }

    #[test]
    fn externally_leased_display_does_not_terminate_another_wrappers_native_display() {
        let released = Rc::new(Cell::new(0));
        let r = released.clone();
        let display = EglDisplay::new(5, EglDisplayOptions {
            native_lifetime: Some(Disposable::create(move || r.set(r.get() + 1))), ..options()
        }).unwrap();
        let terminated = TERMINATED.with(Cell::get);
        display.dispose();
        display.dispose();
        assert_eq!(TERMINATED.with(Cell::get), terminated);
        assert_eq!(released.get(), 1);
    }
    #[test]
    fn the_first_matching_configuration_is_chosen_without_a_probe() {
        let display = EglDisplay::new(5, options()).expect("a display");

        assert_eq!(5, display.handle());
        assert_eq!(11, display.config());
        assert_eq!(EGL_OPENGL_ES_API, display.api());
        assert!(display.single_context());
        assert!(!display.supports_sharing());
    }

    #[test]
    fn the_probe_chooses_among_the_matching_configurations() {
        let probe: crate::egl::EglConfigProbeCallback = Rc::new(|_: &EglInterface, _: isize, configs: &[isize]| configs.last().copied());
        let display = EglDisplay::new(5, EglDisplayOptions { probe_config: Some(probe), ..options() }).expect("a display");

        assert_eq!(22, display.config());
    }

    #[test]
    fn a_display_is_lost_once_its_check_says_so_or_it_is_disposed() {
        let lost = Rc::new(Cell::new(false));
        let disposed = Rc::new(Cell::new(0));
        let (l, d) = (lost.clone(), disposed.clone());
        let display = EglDisplay::new(
            5,
            EglDisplayOptions {
                device_lost_check_callback: Some(Rc::new(move || l.get())),
                dispose_callback: Some(Rc::new(move || d.set(d.get() + 1))),
                ..options()
            },
        )
        .expect("a display");
        assert!(!display.is_lost());

        lost.set(true);
        assert!(display.is_lost());
        lost.set(false);
        assert!(display.is_lost());

        let terminated = TERMINATED.with(Cell::get);
        display.dispose();
        assert_eq!(terminated + 1, TERMINATED.with(Cell::get));
        assert_eq!(0, display.handle());
        assert_eq!(1, disposed.get());
    }

    #[test]
    fn window_surfaces_are_created_and_destroyed_once() {
        let display = EglDisplay::new(5, options()).expect("a display");

        assert_eq!("Window 0 is invalid.", display.create_window_surface(0).err().expect("an error").message());
        let failure = display.create_window_surface(13).err().expect("an error");
        assert_eq!(Some(EGL_BAD_ALLOC), failure.error_code());

        let surface = display.create_window_surface(3).expect("a surface");
        assert_eq!(77, surface.dangerous_get_handle());
        assert!(!surface.is_invalid());

        let destroyed = DESTROYED_SURFACES.with(Cell::get);
        surface.dispose();
        surface.dispose();
        drop(surface);
        assert_eq!(destroyed + 1, DESTROYED_SURFACES.with(Cell::get));
    }
}
