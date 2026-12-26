//! The textures of images that somebody else draws with the recorder.
//!
//! Not from upstream, and only for the binding of another language. FerroUI itself gives Graphite
//! textures ([`drawable_image`](ferroui_skia_core::gpu::ISkiaGrContext::drawable_image)). Who draws
//! on a canvas that was lent to him (`ISkiaApiLease::lent_canvas`) gives it what he has: a bitmap in
//! memory, a shader of one, a picture with a hundred of them. Graphite asks the provider of the
//! recorder for the texture of each, and draws nothing without one. The context answers from the
//! images it uploaded, so that an image is on the GPU once, whoever draws it.

use super::graphite_gr_context::GraphiteGrContext;
use skia_safe::gpu::graphite;
use skia_safe::Image;
use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::{Rc, Weak};

type Find = unsafe extern "C" fn(*mut c_void, *mut c_void, *const c_void, bool) -> *mut c_void;
type Gone = unsafe extern "C" fn(*mut c_void);

unsafe extern "C" {
    /// `image_provider.cpp`: a provider with one reference, which has `images` until it calls `gone`.
    fn ferroui_skia_image_provider_new(images: *mut c_void, find: Find, gone: Gone) -> *mut c_void;
}

/// Whose images the recorder draws: none until the context is where it stays ([`Images::are_of`]).
#[derive(Default)]
pub(super) struct Images(Rc<RefCell<Weak<GraphiteGrContext>>>);

impl Images {
    /// The options of a recorder that asks these images.
    pub(super) fn recorder_options(&self) -> graphite::RecorderOptions {
        // `RecorderOptions` is a struct of the one native field: of the same size, the field is at
        // offset 0.
        const _: () = assert!(
            std::mem::size_of::<graphite::RecorderOptions>()
                == std::mem::size_of::<skia_bindings::skgpu_graphite_RecorderOptions>()
        );
        let mut options = graphite::RecorderOptions::new();
        let images = Rc::into_raw(self.0.clone()).cast_mut().cast();
        // SAFETY: by the assertion the value is the native structure, whose provider is none yet: it
        // takes the one reference of this one. The provider gives the reference to the images back
        // with `gone`.
        unsafe {
            let native =
                &mut *(&raw mut options).cast::<skia_bindings::skgpu_graphite_RecorderOptions>();
            native.fImageProvider.fPtr = ferroui_skia_image_provider_new(images, find, gone).cast();
        }
        options
    }

    /// The images are those of `context` from now on.
    pub(super) fn are_of(&self, context: &Rc<GraphiteGrContext>) {
        *self.0.borrow_mut() = Rc::downgrade(context);
    }
}

/// The texture of `image` on `recorder`: the one the context has or makes, else one for this draw
/// alone.
///
/// # Safety
/// `images` is of [`Images::recorder_options`]; `recorder` and `image` are the native objects, alive
/// for the call, on the thread of the recorder.
unsafe extern "C" fn find(
    images: *mut c_void,
    mut recorder: *mut c_void,
    image: *const c_void,
    mipmapped: bool,
) -> *mut c_void {
    // SAFETY: the provider has a reference to the images, and handles are `repr(transparent)` over
    // the pointer to their native objects. These two are not dropped.
    let (images, recorder, image) = unsafe {
        (
            &*images.cast::<RefCell<Weak<GraphiteGrContext>>>(),
            &mut *(&raw mut recorder).cast::<graphite::Recorder>(),
            &*(&raw const image).cast::<Image>(),
        )
    };
    let context = images.borrow().upgrade();
    let texture = context
        .and_then(|context| context.texture_of(image, mipmapped))
        .or_else(|| graphite::images::texture_from_image(recorder, image));
    texture.map_or(std::ptr::null_mut(), |texture| {
        // SAFETY: a handle is its pointer and one reference to the object, which goes to the caller.
        unsafe { std::mem::transmute::<Image, *mut c_void>(texture) }
    })
}

/// Gives the reference of a provider back.
///
/// # Safety
/// `images` is of [`Images::recorder_options`], and is not used again.
unsafe extern "C" fn gone(images: *mut c_void) {
    // SAFETY: the reference `recorder_options` gave to the provider. The recorder, and the provider
    // with it, ends on the thread of the context.
    let images = images.cast_const().cast::<RefCell<Weak<GraphiteGrContext>>>();
    drop(unsafe { Rc::from_raw(images) });
}
