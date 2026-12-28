use super::egl_consts::*;
use super::EglInterface;

/// What is current on this thread: an API, a display, its context and the surfaces that
/// context draws to and reads from (the `RestoreContext` of the original).
#[doc(hidden)]
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EglCurrent {
    /// The API.
    pub api: i32,
    /// The display.
    pub display: isize,
    /// The context.
    pub context: isize,
    /// The surface it reads from.
    pub read: isize,
    /// The surface it draws to.
    pub draw: isize,
}

impl EglCurrent {
    /// What is current now. Without a display that is nothing on `default_display`: it's
    /// invalid to call `eglMakeCurrent` without a display.
    pub fn read(egl: &EglInterface, default_display: isize) -> Self {
        let api = egl.query_api();
        match egl.get_current_display() {
            0 => Self { api, display: default_display, context: 0, read: 0, draw: 0 },
            display => Self {
                api,
                display,
                context: egl.get_current_context(),
                read: egl.get_current_surface(EGL_READ),
                draw: egl.get_current_surface(EGL_DRAW),
            },
        }
    }

    /// Makes a context current with a surface, 0 for none, and gives what was before. Where
    /// EGL refuses, that is current again and the error is the one of `eglMakeCurrent`.
    pub fn switch(egl: &EglInterface, api: i32, display: isize, surface: isize, context: isize) -> Result<Self, i32> {
        let old = Self::read(egl, display);
        egl.bind_api(api);
        egl.make_current(display, 0, 0, 0);
        if egl.make_current(display, surface, surface, context) {
            return Ok(old);
        }
        let error = egl.get_error();
        // A failed switch must restore the context that was current before it was unbound,
        // just as the end of a successful switch does.
        old.restore(egl);
        Err(error)
    }

    /// Makes this current again.
    pub fn restore(&self, egl: &EglInterface) {
        egl.bind_api(self.api);
        egl.make_current(self.display, self.draw, self.read, self.context);
    }
}
