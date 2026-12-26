//! The functions behind the members of `SkiaSharp` that the first table does not answer.
//!
//! `scripts/generate_skia_members.py` reads the names and the types of the functions in [`members!`] and writes the
//! C# side of them: the table `FerroSkiaMembers.g.cs` and the body of every member that one of them answers. So a
//! name says which member a function belongs to (`region_contains_rect` is `SKRegion.Contains(SKRectI)`), and a type
//! says how the value crosses the boundary:
//!
//! * `Option<&T>` and `Option<&mut T>`: an object or a value of the caller; null is `None`,
//! * `Option<Box<T>>`: a new object, which the caller owns from now on; null for none,
//! * `name: *const T, name_count: usize`: a list that goes in,
//! * `name: *mut T, name_capacity: usize`: the room for a list that comes out; the function returns the length of the
//!   whole list, or -1 for none, and writes as many elements as there is room for,
//! * `text: *const u8, text_size: usize, encoding: i32`: a text, its size in bytes and an `SKTextEncoding`,
//! * `release: Release` or `TextureRelease`, then `*mut c_void`: a delegate of the caller and what it is called with,
//! * `x, x_pixels, x_row_bytes`: the description, the address and the bytes of a row of a pixmap.
//!
//! Skia does the work everywhere. What stands here checks the values of the caller first, because a panic does not
//! cross the boundary.

#![allow(
    deprecated,
    improper_ctypes,
    improper_ctypes_definitions,
    clippy::too_many_arguments
)]

use crate::effects_v4::encode_pixmap_to_data;
use crate::ops::{checked_pixel_bytes, font_style_from_i32, with_font_mgr};
use crate::types::*;
use skia_bindings as sb;
use skia_safe::{self as sk, wrapper::PointerWrapper, wrapper::RefWrapper, EncodedText};
use std::ffi::c_void;

/// What the functions of Skia need that neither `skia-safe` nor `skia-bindings` names. They are called by the names that
/// the C++ compiler gives them, with its two rules for an object `sk_sp<T>`.
mod cpp {
    use super::{c_void, PointerWrapper};
    use std::mem::MaybeUninit;

    /// The function that is called with its context when nobody uses a texture any longer.
    pub type TextureRelease = Option<unsafe extern "C" fn(*mut c_void)>;

    /// An object that comes back. The places behind it are never written; they make the compiler of Rust give an address to the function, as the one
    /// of C++ does for an object with a destructor.
    #[repr(C)]
    #[allow(dead_code)]
    pub struct Returned<N>(pub *mut N, [MaybeUninit<*mut N>; 2]);

    /// Gives an object to a parameter. The function gets the address of a temporary and takes out of it what it keeps; the rest is released by the
    /// caller, and with the compiler of Microsoft by the function itself.
    pub fn lend<N, W: PointerWrapper<N>, R>(
        object: Option<W>,
        call: impl FnOnce(*mut *mut N) -> R,
    ) -> R {
        let mut given = object.map_or(std::ptr::null_mut(), W::unwrap);
        let answer = call(&mut given);
        if cfg!(not(target_env = "msvc")) {
            drop(W::wrap(given));
        }
        answer
    }

    /// Without an image or a surface the texture is free at once.
    pub fn unused<T>(release: TextureRelease, context: *mut c_void) -> Option<T> {
        if let Some(release) = release {
            unsafe { release(context) }
        }
        None
    }
}
pub use cpp::TextureRelease;

/// Functions of Skia that return an object `sk_sp<T>`, as Rust functions that return the object of `skia-safe`. The function writes to a place of
/// the caller: the compiler of Microsoft gives its address before the parameters, the others as they do for a large value.
#[allow(unused_macros)]
macro_rules! made_by_skia {
    ($($(#[$link:meta])* fn $name:ident($($arg:ident: $kind:ty),* $(,)?) -> $object:ty;)*) => {$(
        #[cfg(target_env = "msvc")]
        unsafe fn $name<W: PointerWrapper<$object>>($($arg: $kind),*) -> Option<W> {
            extern "C" {
                $(#[$link])*
                fn $name(made: *mut *mut $object, $($arg: $kind),*) -> *mut *mut $object;
            }
            let mut made = std::ptr::null_mut();
            $name(&mut made, $($arg),*);
            W::wrap(made)
        }

        #[cfg(not(target_env = "msvc"))]
        unsafe fn $name<W: PointerWrapper<$object>>($($arg: $kind),*) -> Option<W> {
            extern "C" {
                $(#[$link])*
                fn $name($($arg: $kind),*) -> super::cpp::Returned<$object>;
            }
            W::wrap($name($($arg),*).0)
        }
    )*};
}

/// The objects of Ganesh, and what the functions need of them.
#[cfg(any(
    target_os = "linux",
    target_os = "windows",
    target_os = "android",
    target_os = "emscripten",
    all(target_vendor = "apple", ferro_skia_apple_ganesh)
))]
mod ganesh {
    use super::cpp::{lend, TextureRelease};
    use super::{c_void, sb, sk, PointerWrapper};
    use sk::gpu::ganesh::surface_ganesh;
    pub use sk::gpu::gl::Interface;
    pub use sk::gpu::{BackendRenderTarget, BackendTexture, DirectContext};

    fn origin(bottom_left: bool) -> sk::gpu::SurfaceOrigin {
        if bottom_left {
            sk::gpu::SurfaceOrigin::BottomLeft
        } else {
            sk::gpu::SurfaceOrigin::TopLeft
        }
    }

    pub fn surface(
        context: &mut DirectContext,
        budgeted: bool,
        info: &sk::ImageInfo,
        samples: Option<usize>,
        bottom_left: bool,
        mipmapped: bool,
        props: &sk::SurfaceProps,
    ) -> Option<sk::Surface> {
        let budgeted = if budgeted {
            sk::gpu::Budgeted::Yes
        } else {
            sk::gpu::Budgeted::No
        };
        surface_ganesh::render_target(
            context,
            budgeted,
            info,
            samples,
            origin(bottom_left),
            Some(props),
            mipmapped,
            false,
        )
    }

    pub fn surface_of_target(
        context: &mut DirectContext,
        target: &BackendRenderTarget,
        bottom_left: bool,
        color_type: sk::ColorType,
        color_space: Option<sk::ColorSpace>,
        props: &sk::SurfaceProps,
    ) -> Option<sk::Surface> {
        surface_ganesh::wrap_backend_render_target(
            context,
            target,
            origin(bottom_left),
            color_type,
            color_space,
            Some(props),
        )
    }

    pub fn surface_of_texture(
        context: &mut DirectContext,
        texture: &BackendTexture,
        bottom_left: bool,
        samples: Option<usize>,
        color_type: sk::ColorType,
        color_space: Option<sk::ColorSpace>,
        props: &sk::SurfaceProps,
    ) -> Option<sk::Surface> {
        surface_ganesh::wrap_backend_texture(
            context,
            texture,
            origin(bottom_left),
            samples,
            color_type,
            color_space,
            Some(props),
        )
    }

    pub fn max_texture_size(context: &DirectContext) -> i32 {
        context.max_texture_size()
    }

    pub fn max_render_target_size(context: &DirectContext) -> i32 {
        context.max_render_target_size()
    }

    fn wait(synchronous: bool) -> sk::gpu::SyncCpu {
        if synchronous {
            sk::gpu::SyncCpu::Yes
        } else {
            sk::gpu::SyncCpu::No
        }
    }

    pub fn flush(context: &mut DirectContext, submit: bool, synchronous: bool) {
        context.flush(&sk::gpu::FlushInfo::default());
        if submit {
            context.submit(wait(synchronous));
        }
    }

    pub fn submit(context: &mut DirectContext, synchronous: bool) {
        context.submit(wait(synchronous));
    }

    pub fn flush_surface(surface: &mut sk::Surface, submit: bool, synchronous: bool) {
        if let Some(mut context) = surface.direct_context() {
            if submit {
                context.flush_and_submit_surface(surface, wait(synchronous));
            } else {
                context.flush_surface(surface);
            }
        }
    }

    pub fn abandon(context: &mut DirectContext, release: bool) {
        if release {
            context.release_resources_and_abandon();
        } else {
            context.abandon();
        }
    }

    pub fn free_resources(context: &mut DirectContext) {
        context.free_gpu_resources();
    }

    pub fn purge(context: &mut DirectContext, scratch_only: bool) {
        context.purge_unlocked_resources(if scratch_only {
            sk::gpu::PurgeResourceOptions::ScratchResourcesOnly
        } else {
            sk::gpu::PurgeResourceOptions::AllResources
        });
    }

    pub fn purge_bytes(context: &mut DirectContext, bytes: usize, prefer_scratch: bool) {
        context.purge_unlocked_resource_bytes(bytes, prefer_scratch);
    }

    /// The options of a context that .NET knows; the others are those of Skia.
    pub struct Options {
        pub avoid_stencil_buffers: bool,
        pub runtime_program_cache_size: i32,
        pub glyph_cache_texture_maximum_bytes: usize,
        pub allow_path_mask_caching: bool,
        pub do_manual_mipmapping: bool,
        pub buffer_map_threshold: i32,
    }

    pub fn context(interface: Option<&Interface>, options: &Options) -> Option<DirectContext> {
        let interface = match interface {
            Some(interface) => interface.clone(),
            None => Interface::new_native()?,
        };
        sk::gpu::ganesh::gl::direct_contexts::make_gl(interface, Some(&options.all()))
    }

    impl Options {
        pub fn all(&self) -> sk::gpu::ContextOptions {
            let mut all = sk::gpu::ContextOptions::default();
            all.avoid_stencil_buffers = self.avoid_stencil_buffers;
            all.runtime_program_cache_size = self.runtime_program_cache_size;
            all.glyph_cache_texture_maximum_bytes = self.glyph_cache_texture_maximum_bytes;
            all.allow_path_mask_caching = self.allow_path_mask_caching;
            all.do_manual_mipmapping = self.do_manual_mipmapping;
            all.buffer_map_threshold = self.buffer_map_threshold;
            all
        }
    }

    pub fn subset(
        image: &sk::Image,
        context: &mut DirectContext,
        subset: &sk::IRect,
    ) -> Option<sk::Image> {
        image.make_subset(
            Some(context.as_recorder()),
            subset,
            sk::image::RequiredProperties::default(),
        )
    }

    pub fn samples(context: &DirectContext, color_type: sk::ColorType) -> i32 {
        i32::try_from(context.max_surface_sample_count_for_color_type(color_type)).unwrap_or(0)
    }

    pub fn is_valid(image: &sk::Image, context: &mut DirectContext) -> bool {
        image.is_valid(Some(context.as_recorder()))
    }

    pub fn adopt(
        context: &mut DirectContext,
        texture: &BackendTexture,
        bottom_left: bool,
        color_type: sk::ColorType,
        alpha: sk::AlphaType,
        color_space: Option<sk::ColorSpace>,
    ) -> Option<sk::Image> {
        sk::gpu::ganesh::images::adopt_texture_from(
            context,
            texture,
            origin(bottom_left),
            color_type,
            alpha,
            color_space,
        )
    }

    made_by_skia! {
        #[cfg_attr(
            target_env = "msvc",
            link_name = "\u{1}?BorrowTextureFrom@SkImages@@YA?AV?$sk_sp@VSkImage@@@@PEAVGrRecordingContext@@AEBVGrBackendTexture@@W4GrSurfaceOrigin@@W4SkColorType@@W4SkAlphaType@@V?$sk_sp@VSkColorSpace@@@@P6AXPEAX@Z6@Z"
        )]
        #[cfg_attr(
            not(target_env = "msvc"),
            link_name = "_ZN8SkImages17BorrowTextureFromEP18GrRecordingContextRK16GrBackendTexture15GrSurfaceOrigin11SkColorType11SkAlphaType5sk_spI12SkColorSpaceEPFvPvESB_"
        )]
        fn borrow_texture(
            context: *mut sb::GrRecordingContext,
            texture: *const sb::GrBackendTexture,
            origin: sk::gpu::SurfaceOrigin,
            color_type: sk::ColorType,
            alpha: sk::AlphaType,
            color_space: *mut *mut sb::SkColorSpace,
            release: TextureRelease,
            release_context: *mut c_void,
        ) -> sb::SkImage;

        #[cfg_attr(
            target_env = "msvc",
            link_name = "\u{1}?MakeWithFilter@SkImages@@YA?AV?$sk_sp@VSkImage@@@@PEAVGrRecordingContext@@V2@PEBVSkImageFilter@@AEBUSkIRect@@3PEAU5@PEAUSkIPoint@@@Z"
        )]
        #[cfg_attr(
            not(target_env = "msvc"),
            link_name = "_ZN8SkImages14MakeWithFilterEP18GrRecordingContext5sk_spI7SkImageEPK13SkImageFilterRK7SkIRectSA_PS8_P8SkIPoint"
        )]
        fn make_with_filter(
            context: *mut sb::GrRecordingContext,
            image: *mut *mut sb::SkImage,
            filter: *const sb::SkImageFilter,
            subset: *const sk::IRect,
            clip_bounds: *const sk::IRect,
            out_subset: *mut sk::IRect,
            out_offset: *mut sk::IPoint,
        ) -> sb::SkImage;
    }

    /// The context as its first base class.
    fn recording(context: &mut DirectContext) -> *mut sb::GrRecordingContext {
        let context: *mut sb::GrDirectContext = PointerWrapper::inner_mut(context);
        context.cast()
    }

    /// An image of a texture that stays the caller's. Skia calls `release` once: when it has drawn the image for the last time, or at once without
    /// an image.
    pub fn borrow(
        context: &mut DirectContext,
        texture: &BackendTexture,
        bottom_left: bool,
        color_type: sk::ColorType,
        alpha: sk::AlphaType,
        color_space: Option<sk::ColorSpace>,
        release: TextureRelease,
        release_context: *mut c_void,
    ) -> Option<sk::Image> {
        let context = recording(context);
        lend(color_space, |color_space| unsafe {
            borrow_texture(
                context,
                PointerWrapper::inner(texture),
                origin(bottom_left),
                color_type,
                alpha,
                color_space,
                release,
                release_context,
            )
        })
    }

    /// The image through a filter, in the memory of the GPU.
    pub fn filtered(
        context: &mut DirectContext,
        image: &sk::Image,
        filter: &sk::ImageFilter,
        subset: &sk::IRect,
        clip_bounds: &sk::IRect,
        out_subset: &mut sk::IRect,
        out_offset: &mut sk::IPoint,
    ) -> Option<sk::Image> {
        let context = recording(context);
        lend(Some(image.clone()), |image| unsafe {
            make_with_filter(
                context,
                image,
                PointerWrapper::inner(filter),
                subset,
                clip_bounds,
                out_subset,
                out_offset,
            )
        })
    }

    pub fn upload(
        image: &sk::Image,
        context: &mut DirectContext,
        mipmapped: bool,
        budgeted: bool,
    ) -> Option<sk::Image> {
        let mipmapped = if mipmapped {
            sk::gpu::Mipmapped::Yes
        } else {
            sk::gpu::Mipmapped::No
        };
        let budgeted = if budgeted {
            sk::gpu::Budgeted::Yes
        } else {
            sk::gpu::Budgeted::No
        };
        image.new_texture_image_budgeted(context, mipmapped, budgeted)
    }
}

/// A library without Ganesh: there is no object of it, so nothing here is called.
#[cfg(not(any(
    target_os = "linux",
    target_os = "windows",
    target_os = "android",
    target_os = "emscripten",
    all(target_vendor = "apple", ferro_skia_apple_ganesh)
)))]
mod ganesh {
    use super::{c_void, sk, TextureRelease};

    pub enum BackendRenderTarget {}
    pub enum BackendTexture {}
    pub enum DirectContext {}
    pub enum Interface {}

    pub fn surface(
        context: &mut DirectContext,
        _: bool,
        _: &sk::ImageInfo,
        _: Option<usize>,
        _: bool,
        _: bool,
        _: &sk::SurfaceProps,
    ) -> Option<sk::Surface> {
        match *context {}
    }

    pub fn surface_of_target(
        context: &mut DirectContext,
        _: &BackendRenderTarget,
        _: bool,
        _: sk::ColorType,
        _: Option<sk::ColorSpace>,
        _: &sk::SurfaceProps,
    ) -> Option<sk::Surface> {
        match *context {}
    }

    pub fn surface_of_texture(
        context: &mut DirectContext,
        _: &BackendTexture,
        _: bool,
        _: Option<usize>,
        _: sk::ColorType,
        _: Option<sk::ColorSpace>,
        _: &sk::SurfaceProps,
    ) -> Option<sk::Surface> {
        match *context {}
    }

    pub fn max_texture_size(context: &DirectContext) -> i32 {
        match *context {}
    }

    pub fn max_render_target_size(context: &DirectContext) -> i32 {
        match *context {}
    }

    pub fn flush(context: &mut DirectContext, _: bool, _: bool) {
        match *context {}
    }

    pub fn submit(context: &mut DirectContext, _: bool) {
        match *context {}
    }

    pub fn flush_surface(_: &mut sk::Surface, _: bool, _: bool) {}

    pub fn borrow(
        context: &mut DirectContext,
        _: &BackendTexture,
        _: bool,
        _: sk::ColorType,
        _: sk::AlphaType,
        _: Option<sk::ColorSpace>,
        _: TextureRelease,
        _: *mut c_void,
    ) -> Option<sk::Image> {
        match *context {}
    }

    pub fn filtered(
        context: &mut DirectContext,
        _: &sk::Image,
        _: &sk::ImageFilter,
        _: &sk::IRect,
        _: &sk::IRect,
        _: &mut sk::IRect,
        _: &mut sk::IPoint,
    ) -> Option<sk::Image> {
        match *context {}
    }

    pub fn abandon(context: &mut DirectContext, _: bool) {
        match *context {}
    }

    pub fn free_resources(context: &mut DirectContext) {
        match *context {}
    }

    pub fn purge(context: &mut DirectContext, _: bool) {
        match *context {}
    }

    pub fn purge_bytes(context: &mut DirectContext, _: usize, _: bool) {
        match *context {}
    }

    pub fn subset(_: &sk::Image, context: &mut DirectContext, _: &sk::IRect) -> Option<sk::Image> {
        match *context {}
    }

    /// The options of a context, which nothing reads here.
    #[allow(dead_code)]
    pub struct Options {
        pub avoid_stencil_buffers: bool,
        pub runtime_program_cache_size: i32,
        pub glyph_cache_texture_maximum_bytes: usize,
        pub allow_path_mask_caching: bool,
        pub do_manual_mipmapping: bool,
        pub buffer_map_threshold: i32,
    }

    pub fn context(_: Option<&Interface>, _: &Options) -> Option<DirectContext> {
        None
    }

    pub fn samples(context: &DirectContext, _: sk::ColorType) -> i32 {
        match *context {}
    }

    pub fn is_valid(_: &sk::Image, context: &mut DirectContext) -> bool {
        match *context {}
    }

    pub fn adopt(
        context: &mut DirectContext,
        _: &BackendTexture,
        _: bool,
        _: sk::ColorType,
        _: sk::AlphaType,
        _: Option<sk::ColorSpace>,
    ) -> Option<sk::Image> {
        match *context {}
    }

    pub fn upload(
        _: &sk::Image,
        context: &mut DirectContext,
        _: bool,
        _: bool,
    ) -> Option<sk::Image> {
        match *context {}
    }
}
use ganesh::{BackendRenderTarget, BackendTexture, DirectContext, Interface};

/// The objects of Graphite, and what the functions need of them.
#[cfg(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
))]
mod graphite {
    use super::cpp::{lend, TextureRelease};
    use super::{c_void, sb, sk, PointerWrapper, RefWrapper};
    use sk::gpu::graphite::surfaces;
    pub use sk::gpu::graphite::{BackendTexture as Texture, Context, Recorder};

    pub fn surface(
        recorder: &mut Recorder,
        info: &sk::ImageInfo,
        mipmapped: bool,
        props: &sk::SurfaceProps,
    ) -> Option<sk::Surface> {
        let mipmapped = if mipmapped {
            sk::gpu::Mipmapped::Yes
        } else {
            sk::gpu::Mipmapped::No
        };
        surfaces::render_target(recorder, info, mipmapped, Some(props), None)
    }

    /// A `std::string_view` without text.
    #[repr(C)]
    #[allow(dead_code)]
    struct NoLabel([usize; 2]);

    made_by_skia! {
        #[cfg_attr(
            target_vendor = "apple",
            link_name = "_ZN8SkImages11WrapTextureEPN5skgpu8graphite8RecorderERKNS1_14BackendTextureE11SkColorType11SkAlphaType5sk_spI12SkColorSpaceEPFvPvESC_NSt3__117basic_string_viewIcNSF_11char_traitsIcEEEE"
        )]
        #[cfg_attr(
            target_os = "android",
            link_name = "_ZN8SkImages11WrapTextureEPN5skgpu8graphite8RecorderERKNS1_14BackendTextureE11SkColorType11SkAlphaType5sk_spI12SkColorSpaceEPFvPvESC_NSt6__ndk117basic_string_viewIcNSF_11char_traitsIcEEEE"
        )]
        #[cfg_attr(
            target_os = "emscripten",
            link_name = "_ZN8SkImages11WrapTextureEPN5skgpu8graphite8RecorderERKNS1_14BackendTextureE11SkColorType11SkAlphaType5sk_spI12SkColorSpaceEPFvPvESC_NSt3__217basic_string_viewIcNSF_11char_traitsIcEEEE"
        )]
        #[cfg_attr(
            target_env = "msvc",
            link_name = "\u{1}?WrapTexture@SkImages@@YA?AV?$sk_sp@VSkImage@@@@PEAVRecorder@graphite@skgpu@@AEBVBackendTexture@45@W4SkColorType@@W4SkAlphaType@@V?$sk_sp@VSkColorSpace@@@@P6AXPEAX@Z5V?$basic_string_view@DU?$char_traits@D@std@@@std@@@Z"
        )]
        #[cfg_attr(
            target_os = "linux",
            link_name = "_ZN8SkImages11WrapTextureEPN5skgpu8graphite8RecorderERKNS1_14BackendTextureE11SkColorType11SkAlphaType5sk_spI12SkColorSpaceEPFvPvESC_St17basic_string_viewIcSt11char_traitsIcEE"
        )]
        fn wrap_texture(
            recorder: *mut sb::skgpu_graphite_Recorder,
            texture: *const sb::skgpu_graphite_BackendTexture,
            color_type: sk::ColorType,
            alpha: sk::AlphaType,
            color_space: *mut *mut sb::SkColorSpace,
            release: TextureRelease,
            release_context: *mut c_void,
            label: NoLabel,
        ) -> sb::SkImage;

        #[cfg_attr(
            target_vendor = "apple",
            link_name = "_ZN10SkSurfaces18WrapBackendTextureEPN5skgpu8graphite8RecorderERKNS1_14BackendTextureE11SkColorType5sk_spI12SkColorSpaceEPK14SkSurfacePropsPFvPvESE_NSt3__117basic_string_viewIcNSH_11char_traitsIcEEEE"
        )]
        #[cfg_attr(
            target_os = "android",
            link_name = "_ZN10SkSurfaces18WrapBackendTextureEPN5skgpu8graphite8RecorderERKNS1_14BackendTextureE11SkColorType5sk_spI12SkColorSpaceEPK14SkSurfacePropsPFvPvESE_NSt6__ndk117basic_string_viewIcNSH_11char_traitsIcEEEE"
        )]
        #[cfg_attr(
            target_os = "emscripten",
            link_name = "_ZN10SkSurfaces18WrapBackendTextureEPN5skgpu8graphite8RecorderERKNS1_14BackendTextureE11SkColorType5sk_spI12SkColorSpaceEPK14SkSurfacePropsPFvPvESE_NSt3__217basic_string_viewIcNSH_11char_traitsIcEEEE"
        )]
        #[cfg_attr(
            target_env = "msvc",
            link_name = "\u{1}?WrapBackendTexture@SkSurfaces@@YA?AV?$sk_sp@VSkSurface@@@@PEAVRecorder@graphite@skgpu@@AEBVBackendTexture@45@W4SkColorType@@V?$sk_sp@VSkColorSpace@@@@PEBVSkSurfaceProps@@P6AXPEAX@Z5V?$basic_string_view@DU?$char_traits@D@std@@@std@@@Z"
        )]
        #[cfg_attr(
            target_os = "linux",
            link_name = "_ZN10SkSurfaces18WrapBackendTextureEPN5skgpu8graphite8RecorderERKNS1_14BackendTextureE11SkColorType5sk_spI12SkColorSpaceEPK14SkSurfacePropsPFvPvESE_St17basic_string_viewIcSt11char_traitsIcEE"
        )]
        fn wrap_backend_texture(
            recorder: *mut sb::skgpu_graphite_Recorder,
            texture: *const sb::skgpu_graphite_BackendTexture,
            color_type: sk::ColorType,
            color_space: *mut *mut sb::SkColorSpace,
            props: *const sk::SurfaceProps,
            release: TextureRelease,
            release_context: *mut c_void,
            label: NoLabel,
        ) -> sb::SkSurface;
    }

    /// An image of a texture that stays the caller's. Skia calls `release` once: when it has drawn the image for the last time, or at once without
    /// an image.
    pub fn image_of_texture(
        recorder: &mut Recorder,
        texture: &Texture,
        color_type: sk::ColorType,
        alpha: sk::AlphaType,
        color_space: Option<sk::ColorSpace>,
        release: TextureRelease,
        release_context: *mut c_void,
    ) -> Option<sk::Image> {
        lend(color_space, |color_space| unsafe {
            wrap_texture(
                PointerWrapper::inner_mut(recorder),
                RefWrapper::inner(texture),
                color_type,
                alpha,
                color_space,
                release,
                release_context,
                NoLabel([0; 2]),
            )
        })
    }

    /// A surface over a texture that stays the caller's, with a release as above.
    pub fn surface_of_texture(
        recorder: &mut Recorder,
        texture: &Texture,
        color_type: sk::ColorType,
        color_space: Option<sk::ColorSpace>,
        props: &sk::SurfaceProps,
        release: TextureRelease,
        release_context: *mut c_void,
    ) -> Option<sk::Surface> {
        lend(color_space, |color_space| unsafe {
            wrap_backend_texture(
                PointerWrapper::inner_mut(recorder),
                RefWrapper::inner(texture),
                color_type,
                color_space,
                props,
                release,
                release_context,
                NoLabel([0; 2]),
            )
        })
    }

    // `skia-safe` has no names for the functions below; they are methods of the C++ objects.

    pub fn max_texture_size(context: &Context) -> i32 {
        unsafe { PointerWrapper::inner(context).maxTextureSize() }
    }

    pub fn supports_protected_content(context: &Context) -> bool {
        unsafe { PointerWrapper::inner(context).supportsProtectedContent() }
    }

    pub fn current_budgeted_bytes(context: &Context) -> usize {
        unsafe { PointerWrapper::inner(context).currentBudgetedBytes() }
    }

    pub fn max_budgeted_bytes(context: &Context) -> usize {
        unsafe { PointerWrapper::inner(context).maxBudgetedBytes() }
    }

    pub fn set_max_budgeted_bytes(context: &mut Context, bytes: usize) {
        unsafe { PointerWrapper::inner_mut(context).setMaxBudgetedBytes(bytes) }
    }

    pub fn free_resources(context: &mut Context) {
        unsafe { PointerWrapper::inner_mut(context).freeGpuResources() }
    }

    pub fn max_texture_size_of_recorder(recorder: &Recorder) -> i32 {
        unsafe { PointerWrapper::inner(recorder).maxTextureSize() }
    }

    /// The texture of an image, which the recorder uploads. `skia-safe` has no name for one with mipmaps: they are of a copy of a surface with the texture.
    pub fn texture_of(
        recorder: &mut Recorder,
        image: &sk::Image,
        mipmapped: bool,
    ) -> Option<sk::Image> {
        let texture = if image.is_texture_backed() {
            image.clone()
        } else {
            sk::gpu::graphite::images::texture_from_image(recorder, image)?
        };
        if !mipmapped || texture.has_mipmaps() {
            return Some(texture);
        }
        let mut surface = surface(
            recorder,
            texture.image_info(),
            false,
            &sk::SurfaceProps::default(),
        )?;
        let mut paint = sk::Paint::default();
        paint.set_blend_mode(sk::BlendMode::Src);
        surface
            .canvas()
            .draw_image(&texture, (0.0, 0.0), Some(&paint));
        surfaces::as_image_copy(&surface, None, sk::gpu::Mipmapped::Yes)
    }

    pub fn delete_texture(recorder: &mut Recorder, texture: &Texture) {
        unsafe {
            PointerWrapper::inner_mut(recorder).deleteBackendTexture(RefWrapper::inner(texture))
        }
    }
}

/// A library without Graphite: there is no object of it, so nothing here is called.
#[cfg(not(any(
    all(target_vendor = "apple", not(ferro_skia_apple_ganesh)),
    feature = "graphite-vulkan",
    feature = "graphite-dawn"
)))]
mod graphite {
    use super::{c_void, sk, TextureRelease};

    pub enum Context {}
    pub enum Texture {}
    pub enum Recorder {}

    pub fn surface(
        recorder: &mut Recorder,
        _: &sk::ImageInfo,
        _: bool,
        _: &sk::SurfaceProps,
    ) -> Option<sk::Surface> {
        match *recorder {}
    }

    pub fn surface_of_texture(
        recorder: &mut Recorder,
        _: &Texture,
        _: sk::ColorType,
        _: Option<sk::ColorSpace>,
        _: &sk::SurfaceProps,
        _: TextureRelease,
        _: *mut c_void,
    ) -> Option<sk::Surface> {
        match *recorder {}
    }

    pub fn image_of_texture(
        recorder: &mut Recorder,
        _: &Texture,
        _: sk::ColorType,
        _: sk::AlphaType,
        _: Option<sk::ColorSpace>,
        _: TextureRelease,
        _: *mut c_void,
    ) -> Option<sk::Image> {
        match *recorder {}
    }

    pub fn max_texture_size(context: &Context) -> i32 {
        match *context {}
    }

    pub fn supports_protected_content(context: &Context) -> bool {
        match *context {}
    }

    pub fn current_budgeted_bytes(context: &Context) -> usize {
        match *context {}
    }

    pub fn max_budgeted_bytes(context: &Context) -> usize {
        match *context {}
    }

    pub fn set_max_budgeted_bytes(context: &mut Context, _: usize) {
        match *context {}
    }

    pub fn free_resources(context: &mut Context) {
        match *context {}
    }

    pub fn max_texture_size_of_recorder(recorder: &Recorder) -> i32 {
        match *recorder {}
    }

    pub fn texture_of(recorder: &mut Recorder, _: &sk::Image, _: bool) -> Option<sk::Image> {
        match *recorder {}
    }

    pub fn delete_texture(recorder: &mut Recorder, _: &Texture) {
        match *recorder {}
    }
}
use graphite::{Context as GraphiteContext, Recorder, Texture};

/// A device of Vulkan, as .NET describes it.
#[repr(C)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct VulkanDevice {
    pub instance: *mut c_void,
    pub physical_device: *mut c_void,
    pub device: *mut c_void,
    pub queue: *mut c_void,
    /// Gives the address of a function of Vulkan: of the context, its name, the instance and the device.
    pub get_proc: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *const std::ffi::c_char,
            *mut c_void,
            *mut c_void,
        ) -> *const c_void,
    >,
    pub get_proc_context: *mut c_void,
    /// The names of the extensions that are switched on, with a zero between two of them.
    pub instance_extensions: *const u8,
    pub instance_extensions_size: usize,
    pub device_extensions: *const u8,
    pub device_extensions_size: usize,
    pub queue_index: u32,
    pub max_api_version: u32,
    pub protected: u32,
}

/// An image of Vulkan, as .NET describes it: numbers of the API of Vulkan.
#[repr(C)]
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub struct VulkanImage {
    pub image: u64,
    pub memory: u64,
    pub memory_offset: u64,
    pub memory_size: u64,
    pub backend_memory: isize,
    pub external_format: u64,
    pub memory_flags: u32,
    pub tiling: u32,
    pub layout: u32,
    pub format: u32,
    pub usage: u32,
    pub sample_count: u32,
    pub level_count: u32,
    pub queue_family: u32,
    pub protected: u32,
    pub sharing_mode: u32,
    pub ycbcr_format: u32,
    pub ycbcr_model: u32,
    pub ycbcr_range: u32,
    pub x_chroma_offset: u32,
    pub y_chroma_offset: u32,
    pub chroma_filter: u32,
    pub force_explicit_reconstruction: u32,
    pub components: [u32; 4],
    pub must_match_chroma_filter: u32,
    pub supports_linear_filter: u32,
}

/// What Skia makes of a device of Vulkan. Ganesh has it on Linux, Graphite where it is built with it.
mod vulkan {
    pub use images::*;
    #[cfg(any(target_os = "linux", feature = "graphite-vulkan"))]
    use {super::sk::gpu::vk, super::*};

    /// The names in a text, with a zero between two of them.
    #[cfg(any(target_os = "linux", feature = "graphite-vulkan"))]
    unsafe fn names<'a>(text: *const u8, size: usize) -> Vec<&'a str> {
        let text = std::str::from_utf8(list(text, size)).unwrap_or_default();
        text.split('\0').filter(|name| !name.is_empty()).collect()
    }

    /// Describes the device to Skia, which asks it for its functions until `make` is done.
    #[cfg(any(target_os = "linux", feature = "graphite-vulkan"))]
    pub unsafe fn with<T>(
        device: &VulkanDevice,
        make: impl FnOnce(&vk::BackendContext) -> Option<T>,
    ) -> Option<T> {
        let get_proc = device.get_proc?;
        let context = device.get_proc_context;
        let none = std::ptr::null_mut();
        let resolve = move |wanted: vk::GetProcOf| match wanted {
            vk::GetProcOf::Instance(instance, name) => {
                get_proc(context, name, instance.cast(), none)
            }
            vk::GetProcOf::Device(device, name) => get_proc(context, name, none, device.cast()),
        };
        let version = (device.max_api_version != 0).then(|| device.max_api_version.into());
        let described = vk::BackendContext::new_builder(
            device.instance.cast(),
            device.physical_device.cast(),
            device.device.cast(),
            (device.queue.cast(), device.queue_index as usize),
            &resolve,
            version,
        )
        .with_extensions(
            &names(device.instance_extensions, device.instance_extensions_size),
            &names(device.device_extensions, device.device_extensions_size),
        )
        .with_protected_context(if device.protected != 0 {
            sk::gpu::Protected::Yes
        } else {
            sk::gpu::Protected::No
        })
        .build();
        make(&described)
    }

    #[cfg(target_os = "linux")]
    mod images {
        use super::*;
        use std::mem::{transmute, MaybeUninit};
        use std::ptr::addr_of_mut;

        pub unsafe fn context(
            device: &VulkanDevice,
            options: &ganesh::Options,
        ) -> Option<DirectContext> {
            with(device, |described| {
                sk::gpu::direct_contexts::make_vulkan(described, Some(&options.all()))
            })
        }

        /// The description for Skia. The numbers are written as they are: a value that this version of Skia has no
        /// name for is none of the Rust type.
        unsafe fn described(image: &VulkanImage) -> MaybeUninit<sb::GrVkImageInfo> {
            let mut made = MaybeUninit::new(transmute::<vk::ImageInfo, sb::GrVkImageInfo>(
                vk::ImageInfo::default(),
            ));
            let all = made.as_mut_ptr();
            addr_of_mut!((*all).fImage).cast::<u64>().write(image.image);
            let alloc = addr_of_mut!((*all).fAlloc);
            addr_of_mut!((*alloc).fMemory)
                .cast::<u64>()
                .write(image.memory);
            (*alloc).fOffset = image.memory_offset;
            (*alloc).fSize = image.memory_size;
            (*alloc).fFlags = image.memory_flags;
            (*alloc).fBackendMemory = image.backend_memory as _;
            addr_of_mut!((*all).fImageTiling)
                .cast::<u32>()
                .write(image.tiling);
            addr_of_mut!((*all).fImageLayout)
                .cast::<u32>()
                .write(image.layout);
            addr_of_mut!((*all).fFormat)
                .cast::<u32>()
                .write(image.format);
            (*all).fImageUsageFlags = image.usage;
            (*all).fSampleCount = image.sample_count;
            (*all).fLevelCount = image.level_count;
            (*all).fCurrentQueueFamily = image.queue_family;
            (*all).fProtected = if image.protected != 0 {
                sk::gpu::Protected::Yes
            } else {
                sk::gpu::Protected::No
            };
            addr_of_mut!((*all).fSharingMode)
                .cast::<u32>()
                .write(image.sharing_mode);
            let info = addr_of_mut!((*all).fYcbcrConversionInfo);
            addr_of_mut!((*info).fFormat)
                .cast::<u32>()
                .write(image.ycbcr_format);
            (*info).fExternalFormat = image.external_format;
            addr_of_mut!((*info).fYcbcrModel)
                .cast::<u32>()
                .write(image.ycbcr_model);
            addr_of_mut!((*info).fYcbcrRange)
                .cast::<u32>()
                .write(image.ycbcr_range);
            addr_of_mut!((*info).fXChromaOffset)
                .cast::<u32>()
                .write(image.x_chroma_offset);
            addr_of_mut!((*info).fYChromaOffset)
                .cast::<u32>()
                .write(image.y_chroma_offset);
            addr_of_mut!((*info).fChromaFilter)
                .cast::<u32>()
                .write(image.chroma_filter);
            (*info).fForceExplicitReconstruction = image.force_explicit_reconstruction;
            addr_of_mut!((*info).fComponents)
                .cast::<[u32; 4]>()
                .write(image.components);
            (*info).fSamplerFilterMustMatchChromaFilter = image.must_match_chroma_filter != 0;
            (*info).fSupportsLinearFilter = image.supports_linear_filter != 0;
            made
        }

        pub unsafe fn texture(
            width: i32,
            height: i32,
            image: &VulkanImage,
        ) -> Option<BackendTexture> {
            let label = c"".as_ptr();
            let made =
                sb::C_GrBackendTexture_newVk(width, height, described(image).as_ptr(), label, 0);
            PointerWrapper::wrap(made)
        }

        pub unsafe fn target(
            width: i32,
            height: i32,
            image: &VulkanImage,
        ) -> Option<BackendRenderTarget> {
            let mut made = MaybeUninit::<sb::GrBackendRenderTarget>::uninit();
            let image = described(image);
            sb::C_GrBackendRenderTargets_ConstructVk(
                made.as_mut_ptr(),
                width,
                height,
                image.as_ptr(),
            );
            let made = made.assume_init();
            let is_valid = made.fIsValid;
            // The Rust type is the C++ object and nothing else, and destroys it.
            let made = transmute::<sb::GrBackendRenderTarget, BackendRenderTarget>(made);
            is_valid.then_some(made)
        }
    }

    #[cfg(not(target_os = "linux"))]
    mod images {
        use super::super::{ganesh, BackendRenderTarget, BackendTexture, DirectContext};
        use super::super::{VulkanDevice, VulkanImage};

        pub unsafe fn context(_: &VulkanDevice, _: &ganesh::Options) -> Option<DirectContext> {
            None
        }

        pub unsafe fn texture(_: i32, _: i32, _: &VulkanImage) -> Option<BackendTexture> {
            None
        }

        pub unsafe fn target(_: i32, _: i32, _: &VulkanImage) -> Option<BackendRenderTarget> {
            None
        }
    }
    #[cfg(feature = "graphite-vulkan")]
    pub unsafe fn graphite_context(
        device: &VulkanDevice,
        options: Option<&FerroSkiaGraphiteContextOptions>,
    ) -> Option<GraphiteContext> {
        let options = options.map_or(std::ptr::null(), |options| options as *const _);
        let options = crate::gpu_graphite::make_context_options(options);
        with(device, |described| {
            sk::gpu::graphite::vk::context_factory::make_vulkan(described, Some(&options))
        })
    }

    #[cfg(not(feature = "graphite-vulkan"))]
    pub unsafe fn graphite_context(
        _: &super::VulkanDevice,
        _: Option<&crate::types::FerroSkiaGraphiteContextOptions>,
    ) -> Option<super::GraphiteContext> {
        None
    }
}

// The colour functions of Skia, which `skia-bindings` has no names for.
extern "C" {
    fn skcms_TransferFunction_eval(function: *const TransferFn, x: f32) -> f32;
    fn skcms_TransferFunction_invert(function: *const TransferFn, inverse: *mut TransferFn)
        -> bool;
}

// The one of a path that `skia-bindings` leaves out, because it is private in C++.
extern "C" {
    #[cfg_attr(
        target_env = "msvc",
        link_name = "\u{1}?privateReverseAddPath@SkPathBuilder@@AEAAAEAV1@AEBVSkPath@@@Z"
    )]
    #[cfg_attr(
        not(target_env = "msvc"),
        link_name = "_ZN13SkPathBuilder21privateReverseAddPathERK6SkPath"
    )]
    fn reverse_add_path(
        builder: *mut sb::SkPathBuilder,
        path: *const sb::SkPath,
    ) -> *mut sb::SkPathBuilder;
}

/// The image through a filter, in memory. The function of `skia-safe` calls Skia and answers nothing, whatever comes back.
pub(crate) fn filtered(
    image: &sk::Image,
    filter: &sk::ImageFilter,
    subset: &sk::IRect,
    clip_bounds: &sk::IRect,
    out_subset: &mut sk::IRect,
    out_offset: &mut sk::IPoint,
) -> Option<sk::Image> {
    unsafe {
        PointerWrapper::wrap(sb::C_SkImages_MakeWithFilter(
            PointerWrapper::unwrap(image.clone()),
            PointerWrapper::inner(filter),
            std::ptr::from_ref(subset).cast(),
            std::ptr::from_ref(clip_bounds).cast(),
            std::ptr::from_mut(out_subset).cast(),
            std::ptr::from_mut(out_offset).cast(),
        ))
    }
}

/// A codec over data that it owns.
pub type Codec = sk::Codec<'static>;

/// A 3 x 3 matrix, row by row.
type Matrix9 = [f32; 9];

/// The seven numbers of a transfer function: g, a, b, c, d, e, f.
type TransferFn = [f32; 7];

/// The places of red, green, blue and white, x and y of each.
type Primaries = [f32; 8];

/// The weight, the width and the slant of a font.
type Style = [i32; 3];

/// The iterator of a path, which keeps the path that it reads.
pub struct PathIterator {
    iterator: sk::path::Iter<'static>,
    _path: Box<sk::Path>,
}

/// The iterator over the verbs of a path as they are stored.
pub struct PathRawIterator {
    iterator: sk::path::RawIter<'static>,
    _path: Box<sk::Path>,
}

/// The iterator over the rectangles of a region.
pub struct RegionRectIterator {
    iterator: sk::region::Iterator<'static>,
    _region: Box<sk::Region>,
}

/// The iterator over the rectangles of a region inside of a rectangle.
pub struct RegionClipIterator {
    iterator: sk::region::Cliperator<'static>,
    _region: Box<sk::Region>,
}

/// The iterator over the spans of a region in one line.
pub struct RegionSpanIterator {
    iterator: sk::region::Spanerator<'static>,
    _region: Box<sk::Region>,
}

/// One frame of a codec, in the layout of `SKCodecFrameInfo`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FrameInfo {
    pub alpha_type: i32,
    pub blend: i32,
    pub disposal_method: i32,
    pub duration: i32,
    pub frame_rect: sk::IRect,
    pub fully_received: bool,
    pub has_alpha_within_bounds: bool,
    pub required_frame: i32,
}

impl From<sk::codec::FrameInfo> for FrameInfo {
    fn from(info: sk::codec::FrameInfo) -> Self {
        Self {
            alpha_type: alpha_type_to_i32(info.alpha_type),
            blend: info.blend as i32,
            disposal_method: info.disposal_method as i32,
            duration: info.duration,
            frame_rect: info.rect,
            fully_received: info.fully_received,
            has_alpha_within_bounds: info.has_alpha_within_bounds,
            required_frame: info.required_frame,
        }
    }
}

/// The elements behind a pointer; none for a null pointer.
unsafe fn list<'a, T>(first: *const T, count: usize) -> &'a [T] {
    if first.is_null() || count == 0 {
        &[]
    } else {
        std::slice::from_raw_parts(first, count)
    }
}

/// The room of the caller; none for a null pointer.
unsafe fn room<'a, T>(first: *mut T, capacity: usize) -> &'a mut [T] {
    if first.is_null() || capacity == 0 {
        &mut []
    } else {
        std::slice::from_raw_parts_mut(first, capacity)
    }
}

/// Writes a list into the room of the caller, as much as fits; the answer is the length of the whole list.
unsafe fn give<T: Copy>(values: &[T], first: *mut T, capacity: usize) -> i32 {
    let room = room(first, capacity);
    let count = values.len().min(room.len());
    room[..count].copy_from_slice(&values[..count]);
    i32::try_from(values.len()).unwrap_or(i32::MAX)
}

/// Writes one value where the caller asked for it.
fn set<T>(place: Option<&mut T>, value: T) {
    if let Some(place) = place {
        *place = value;
    }
}

/// A string of .NET.
unsafe fn string(first: *const u16, count: usize) -> String {
    String::from_utf16_lossy(list(first, count))
}

/// A string of .NET for a function of C: up to its first zero.
unsafe fn name(first: *const u16, count: usize) -> String {
    let mut text = string(first, count);
    text.truncate(text.find('\0').unwrap_or(text.len()));
    text
}

/// A text of the caller: its bytes and what they mean.
struct Text<'a> {
    bytes: &'a [u8],
    encoding: sk::TextEncoding,
}

impl EncodedText for Text<'_> {
    fn as_raw(&self) -> (*const c_void, usize, sk::TextEncoding) {
        (self.bytes.as_ptr().cast(), self.bytes.len(), self.encoding)
    }
}

impl<'a> Text<'a> {
    unsafe fn new(text: *const u8, size: usize, encoding: i32) -> Self {
        let (encoding, unit) = match encoding {
            1 => (sk::TextEncoding::UTF16, 2),
            2 => (sk::TextEncoding::UTF32, 4),
            3 => (sk::TextEncoding::GlyphId, 2),
            _ => (sk::TextEncoding::UTF8, 1),
        };
        Self {
            bytes: list(text, size - size % unit),
            encoding,
        }
    }

    fn glyphs(&self, font: &sk::Font) -> Vec<sk::GlyphId> {
        font.text_to_glyphs_vec(self)
    }

    /// The bytes of the character at `at`.
    fn step(&self, at: usize) -> usize {
        let rest = &self.bytes[at..];
        let size = match self.encoding {
            sk::TextEncoding::UTF8 => match rest[0] {
                0..=0xBF => 1,
                0xC0..=0xDF => 2,
                0xE0..=0xEF => 3,
                _ => 4,
            },
            sk::TextEncoding::UTF16
                if matches!(u16::from_ne_bytes([rest[0], rest[1]]), 0xD800..=0xDBFF) =>
            {
                4
            }
            sk::TextEncoding::UTF32 => 4,
            _ => 2,
        };
        size.min(rest.len())
    }
}

/// The advances of glyphs.
fn widths(font: &sk::Font, glyphs: &[sk::GlyphId], paint: Option<&sk::Paint>) -> Vec<f32> {
    let mut widths = vec![0.0; glyphs.len()];
    font.get_widths_bounds(glyphs, Some(&mut widths), None, paint);
    widths
}

/// The positions of glyphs that follow one another.
fn positions(
    font: &sk::Font,
    glyphs: &[sk::GlyphId],
    origin: Option<&sk::Point>,
) -> Vec<sk::Point> {
    let mut positions = vec![sk::Point::default(); glyphs.len()];
    font.get_pos(glyphs, &mut positions, origin.copied());
    positions
}

/// Glyphs along the first contour of a path.
struct Along {
    measure: sk::PathMeasure,
    length: f32,
    /// Where the text begins on the contour.
    start: f32,
}

impl Along {
    fn new(path: &sk::Path, widths: &[f32], positions: &[sk::Point], align: i32) -> Option<Self> {
        let (first, last, width) = (positions.first()?, positions.last()?, widths.last()?);
        let mut measure = sk::PathMeasure::new(path, false, None);
        let length = measure.length();
        let start = first.x + (length - (last.x + width)) * align as f32 * 0.5;
        Some(Self {
            measure,
            length,
            start,
        })
    }

    /// A point that is `point.x` along the contour and `point.y` beside it.
    fn place(&mut self, point: sk::Point) -> sk::Point {
        let (position, tangent) = self.measure.pos_tan(point.x).unwrap_or_default();
        sk::Point::new(
            position.x - tangent.y * point.y,
            position.y + tangent.x * point.y,
        )
    }
}

/// The outlines of glyphs, bent along a path.
fn bent(
    font: &sk::Font,
    glyphs: &[sk::GlyphId],
    widths: &[f32],
    positions: &[sk::Point],
    path: &sk::Path,
    align: i32,
) -> sk::Path {
    let mut bent = sk::PathBuilder::new();
    let Some(mut along) = Along::new(path, widths, positions, align) else {
        return bent.detach();
    };
    for ((glyph, width), position) in glyphs.iter().zip(widths).zip(positions) {
        let left = along.start + position.x;
        if left + width < 0.0 || left > along.length {
            continue;
        }
        let Some(outline) = font.get_path(*glyph) else {
            continue;
        };
        let mut place =
            |point: sk::Point| along.place(sk::Point::new(point.x + left, point.y + position.y));
        let mut verbs = sk::path::Iter::new(&outline, false);
        while let Some((verb, points)) = verbs.next() {
            match (verb, points.as_slice()) {
                (sk::path::Verb::Move, [point, ..]) => {
                    bent.move_to(place(*point));
                }
                (sk::path::Verb::Line, [from, to, ..]) => {
                    let middle = sk::Point::new((from.x + to.x) * 0.5, (from.y + to.y) * 0.5);
                    bent.quad_to(place(middle), place(*to));
                }
                (sk::path::Verb::Quad, [_, control, to, ..]) => {
                    bent.quad_to(place(*control), place(*to));
                }
                (sk::path::Verb::Conic, [_, control, to, ..]) => {
                    bent.conic_to(
                        place(*control),
                        place(*to),
                        verbs.conic_weight().unwrap_or(1.0),
                    );
                }
                (sk::path::Verb::Cubic, [_, first, second, to, ..]) => {
                    bent.cubic_to(place(*first), place(*second), place(*to));
                }
                (sk::path::Verb::Close, _) => {
                    bent.close();
                }
                _ => {}
            }
        }
    }
    bent.detach()
}

/// The glyphs whose middle is on a path, turned by its direction: the first of them and their transforms.
fn turned(
    widths: &[f32],
    positions: &[sk::Point],
    path: &sk::Path,
    align: i32,
) -> Option<(usize, Vec<sk::RSXform>)> {
    let mut along = Along::new(path, widths, positions, align)?;
    let (mut first, mut transforms) = (0, Vec::with_capacity(positions.len()));
    for (index, (width, offset)) in widths.iter().zip(positions).enumerate() {
        let half = width * 0.5;
        let middle = along.start + offset.x + half;
        if !(0.0..along.length).contains(&middle) {
            continue;
        }
        let Some((position, tangent)) = along.measure.pos_tan(middle) else {
            continue;
        };
        if transforms.is_empty() {
            first = index;
        }
        transforms.push(sk::RSXform {
            scos: tangent.x,
            ssin: tangent.y,
            tx: position.x - tangent.x * half - offset.y * tangent.y,
            ty: position.y - tangent.y * half + offset.y * tangent.x,
        });
    }
    (!transforms.is_empty()).then_some((first, transforms))
}

/// A text blob of one run of glyphs, turned along a path.
fn turned_blob(
    font: &sk::Font,
    glyphs: &[sk::GlyphId],
    origin: Option<&sk::Point>,
    path: &sk::Path,
    align: i32,
) -> Option<sk::TextBlob> {
    let (first, transforms) = turned(
        &widths(font, glyphs, None),
        &positions(font, glyphs, origin),
        path,
        align,
    )?;
    let glyphs = glyphs.get(first..first + transforms.len())?;
    sk::TextBlob::from_rsxform(glyphs, &transforms, font)
}

/// The four lists of a run of a text blob builder, the count of its glyphs and the bytes of its text.
type Run = [isize; 6];

/// Tells the caller where the lists of a new run are.
unsafe fn describe(
    run: Option<&mut Run>,
    buffer: *const sb::SkTextBlobBuilder_RunBuffer,
    count: i32,
    text: i32,
) {
    let Some(run) = run else { return };
    *run = match buffer.as_ref() {
        Some(buffer) if !buffer.glyphs.is_null() => [
            buffer.glyphs as isize,
            buffer.pos as isize,
            buffer.utf8text as isize,
            buffer.clusters as isize,
            count as isize,
            text as isize,
        ],
        _ => [0; 6],
    };
}

/// Writes the glyphs and their positions into a new run.
unsafe fn fill<T: Copy>(
    buffer: *const sb::SkTextBlobBuilder_RunBuffer,
    glyphs: &[sk::GlyphId],
    positions: &[T],
) {
    let Some(buffer) = buffer.as_ref().filter(|buffer| !buffer.glyphs.is_null()) else {
        return;
    };
    std::ptr::copy_nonoverlapping(glyphs.as_ptr(), buffer.glyphs, glyphs.len());
    std::ptr::copy_nonoverlapping(positions.as_ptr(), buffer.pos.cast::<T>(), positions.len());
}

/// A new run of glyphs with a place for each of them.
unsafe fn add_positioned(
    builder: Option<&mut sk::TextBlobBuilder>,
    font: Option<&sk::Font>,
    glyphs: &[sk::GlyphId],
    positions: &[sk::Point],
) {
    let count = i32::try_from(glyphs.len()).unwrap_or(0);
    let Some(positions) = positions.get(..glyphs.len()) else {
        return;
    };
    if let Some((builder, font, bounds)) = run(builder, font, None, count, 0) {
        fill(
            builder.allocRunTextPos(font, count, 0, bounds),
            glyphs,
            positions,
        );
    }
}

/// A new run of glyphs with a transform for each of them.
unsafe fn add_turned(
    builder: Option<&mut sk::TextBlobBuilder>,
    font: Option<&sk::Font>,
    glyphs: &[sk::GlyphId],
    transforms: &[sk::RSXform],
) {
    let count = i32::try_from(glyphs.len()).unwrap_or(0);
    let Some(transforms) = transforms.get(..glyphs.len()) else {
        return;
    };
    if let Some((builder, font, bounds)) = run(builder, font, None, count, 0) {
        fill(
            builder.allocRunTextRSXform(font, count, 0, bounds),
            glyphs,
            transforms,
        );
    }
}

/// A text whose glyphs have places on one line; none without a place for every glyph.
fn horizontal(font: &sk::Font, text: &Text, places: &[f32], y: f32) -> Option<sk::TextBlob> {
    let glyphs = text.glyphs(font);
    sk::TextBlob::from_pos_text_h(glyphs.as_slice(), places.get(..glyphs.len())?, y, font)
}

/// A text whose glyphs have positions; none without a position for every glyph.
fn positioned(font: &sk::Font, text: &Text, positions: &[sk::Point]) -> Option<sk::TextBlob> {
    let glyphs = text.glyphs(font);
    sk::TextBlob::from_pos_text(glyphs.as_slice(), positions.get(..glyphs.len())?, font)
}

/// The style at a place of a list, and its name.
fn style_at(
    set: Option<&mut sk::FontStyleSet>,
    index: i32,
) -> Option<(sk::FontStyle, Option<String>)> {
    let set = set?;
    let index = usize::try_from(index)
        .ok()
        .filter(|index| *index < set.count())?;
    Some(set.style(index))
}

/// How the glyph after each of these moves, one less than there are glyphs.
fn kerning(typeface: Option<&sk::Typeface>, glyphs: &[sk::GlyphId]) -> Option<Vec<i32>> {
    let mut adjustments = vec![0; glyphs.len().saturating_sub(1)];
    typeface?
        .get_kerning_pair_adjustments(glyphs, &mut adjustments)
        .then_some(adjustments)
}

/// Colours that are multiplied by their opacity, divided by it again.
fn un_pre_multiplied(colors: &[u32]) -> Vec<u32> {
    let mut made = vec![0_u32; colors.len()];
    let mut source: Vec<u8> = colors
        .iter()
        .flat_map(|color| color.to_ne_bytes())
        .collect();
    let row = source.len();
    if let Ok(width) = i32::try_from(colors.len()) {
        let from = sk::ImageInfo::new((width, 1), sk::ColorType::N32, sk::AlphaType::Premul, None);
        let to = sk::ImageInfo::new(
            (width, 1),
            sk::ColorType::BGRA8888,
            sk::AlphaType::Unpremul,
            None,
        );
        if let Some(pixmap) = sk::Pixmap::new(&from, &mut source, row) {
            pixmap.read_pixels(&to, &mut made, row, (0, 0));
        }
    }
    made
}

/// The intervals that a band of a text blob covers.
fn intercepts(
    blob: Option<sk::TextBlob>,
    upper: f32,
    lower: f32,
    paint: Option<&sk::Paint>,
) -> Vec<f32> {
    blob.map(|blob| blob.get_intercepts([upper, lower], paint))
        .unwrap_or_default()
}

/// The parts of a new run: the builder, the font and the bounds for the functions of Skia.
fn run<'a>(
    builder: Option<&'a mut sk::TextBlobBuilder>,
    font: Option<&'a sk::Font>,
    bounds: Option<&'a sk::Rect>,
    count: i32,
    text: i32,
) -> Option<(
    &'a mut sb::SkTextBlobBuilder,
    &'a sb::SkFont,
    *const sb::SkRect,
)> {
    let (builder, font) = (builder?, font?);
    if count <= 0 || text < 0 {
        return None;
    }
    let bounds = bounds.map_or(std::ptr::null(), |bounds| std::ptr::from_ref(bounds).cast());
    Some((
        RefWrapper::inner_mut(builder),
        RefWrapper::inner(font),
        bounds,
    ))
}

/// The matrix of nine numbers as one of four rows, which Skia multiplies and inverts without treating the last row of
/// the nine as a perspective.
fn wide(m: &Matrix9) -> sk::M44 {
    sk::M44::row_major(&[
        m[0], m[1], m[2], 0.0, m[3], m[4], m[5], 0.0, m[6], m[7], m[8], 0.0, 0.0, 0.0, 0.0, 1.0,
    ])
}

fn narrow(m: &sk::M44) -> Matrix9 {
    std::array::from_fn(|index| m.rc(index / 3, index % 3))
}

/// The rectangle and the four radii of a round rectangle.
type RoundRect = [f32; 12];

fn round_rect(value: &RoundRect) -> sk::RRect {
    let radii =
        std::array::from_fn(|corner| sk::Vector::new(value[4 + corner * 2], value[5 + corner * 2]));
    sk::RRect::new_rect_radii(
        sk::Rect::new(value[0], value[1], value[2], value[3]),
        &radii,
    )
}

fn round_rect_values(value: &sk::RRect) -> RoundRect {
    let (rect, radii) = (value.rect(), value.radii_ref());
    std::array::from_fn(|index| match index {
        0 => rect.left,
        1 => rect.top,
        2 => rect.right,
        3 => rect.bottom,
        _ if index % 2 == 0 => radii[index / 2 - 2].x,
        _ => radii[index / 2 - 2].y,
    })
}

/// The pixmap over memory of the caller, if there is enough of it for its description.
unsafe fn pixmap<'a>(
    info: Option<&FerroSkiaImageInfo>,
    pixels: *mut c_void,
    row_bytes: usize,
) -> Option<sk::Pixmap<'a>> {
    let info = image_info_from_c(info?);
    let size = checked_pixel_bytes(&info, row_bytes)?;
    if pixels.is_null() {
        return None;
    }
    sk::Pixmap::new(
        &info,
        std::slice::from_raw_parts_mut(pixels.cast(), size),
        row_bytes,
    )
}

/// The pixmap over memory of the caller and a place in it, if there is a picture element at this place.
unsafe fn element<'a>(
    info: Option<&FerroSkiaImageInfo>,
    pixels: *mut c_void,
    row_bytes: usize,
    x: i32,
    y: i32,
) -> Option<(sk::Pixmap<'a>, sk::IPoint)> {
    let pixmap = pixmap(info, pixels, row_bytes)?;
    let inside = (0..pixmap.width()).contains(&x) && (0..pixmap.height()).contains(&y);
    inside.then(|| (pixmap, sk::IPoint::new(x, y)))
}

/// The function that is called with the address and the context when nobody uses the memory any longer.
pub type Release = Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>;

/// Puts memory of the caller under a bitmap. Skia calls `release` once: when the last user of the pixels is gone, or
/// at once when the description does not fit.
unsafe fn install(
    bitmap: &mut sk::Bitmap,
    info: Option<&FerroSkiaImageInfo>,
    pixels: *mut c_void,
    row_bytes: usize,
    release: Release,
    context: *mut c_void,
) -> bool {
    let info = image_info_from_c(info.unwrap_or(&FerroSkiaImageInfo::default()));
    RefWrapper::inner_mut(bitmap).installPixels(
        RefWrapper::inner(&info),
        pixels,
        row_bytes,
        release,
        context,
    )
}

/// The image of a new bitmap that nobody else can write into: it shares the pixels.
fn image_of(mut bitmap: sk::Bitmap) -> Option<Box<sk::Image>> {
    bitmap.set_immutable();
    sk::images::raster_from_bitmap(&bitmap).map(Box::new)
}

fn codec_result(result: sk::codec::Result) -> i32 {
    match result {
        sk::codec::Result::Success => 0,
        sk::codec::Result::IncompleteInput => 1,
        sk::codec::Result::ErrorInInput => 2,
        sk::codec::Result::InvalidConversion => 3,
        sk::codec::Result::InvalidScale => 4,
        sk::codec::Result::InvalidParameters => 5,
        sk::codec::Result::InvalidInput => 6,
        sk::codec::Result::CouldNotRewind => 7,
        sk::codec::Result::Unimplemented => 9,
        _ => 8,
    }
}

fn codec_options(
    zero_initialized: i32,
    subset: Option<&sk::IRect>,
    frame_index: i32,
    prior_frame: i32,
) -> sk::codec::Options {
    sk::codec::Options {
        zero_initialized: if zero_initialized == 0 {
            sk::codec::ZeroInitialized::Yes
        } else {
            sk::codec::ZeroInitialized::No
        },
        subset: subset.copied(),
        frame_index: usize::try_from(frame_index).unwrap_or(0),
        prior_frame: usize::try_from(prior_frame).ok(),
        max_decode_memory: None,
    }
}

/// What the text and the pixels of a surface are made for: the bits of `SKSurfacePropsFlags`, and how the parts of a pixel lie.
fn surface_props(flags: u32, pixel_geometry: i32) -> sk::SurfaceProps {
    let geometry = match pixel_geometry {
        1 => sk::PixelGeometry::RGBH,
        2 => sk::PixelGeometry::BGRH,
        3 => sk::PixelGeometry::RGBV,
        4 => sk::PixelGeometry::BGRV,
        _ => sk::PixelGeometry::Unknown,
    };
    sk::SurfaceProps::new(sk::SurfacePropsFlags::from_bits_truncate(flags), geometry)
}

fn path_direction(value: i32) -> sk::PathDirection {
    if value == 1 {
        sk::PathDirection::CCW
    } else {
        sk::PathDirection::CW
    }
}

/// The number of samples of a surface; none for one that is not multisampled.
fn samples_of(count: i32) -> Option<usize> {
    usize::try_from(count).ok().filter(|count| *count > 0)
}

fn filter_mode_of(value: i32) -> sk::FilterMode {
    if value == 1 {
        sk::FilterMode::Linear
    } else {
        sk::FilterMode::Nearest
    }
}

fn sampling_of(value: Option<&FerroSkiaSampling>) -> sk::SamplingOptions {
    value.map(FerroSkiaSampling::to_sk).unwrap_or_default()
}

fn crop(rect: Option<&sk::Rect>) -> sk::image_filters::CropRect {
    rect.map(sk::image_filters::CropRect::from)
        .unwrap_or_default()
}

fn boxed<T>(value: Option<T>) -> Option<Box<T>> {
    value.map(Box::new)
}

/// A shader of colours in a space, made by `make`; none without colours or without a place for every colour.
fn gradient(
    colors: &[sk::Color4f],
    space: Option<&sk::ColorSpace>,
    places: &[f32],
    tile_mode: i32,
    matrix: Option<&Matrix9>,
    make: impl FnOnce(&sk::gradient::Gradient<'_>, Option<&sk::Matrix>) -> Option<sk::Shader>,
) -> Option<Box<sk::Shader>> {
    if colors.is_empty() || !places.is_empty() && places.len() != colors.len() {
        return None;
    }
    let colors = sk::gradient::Colors::new(
        colors,
        (!places.is_empty()).then_some(places),
        tile_mode_from_i32(tile_mode),
        space.cloned(),
    );
    let matrix = matrix.map(matrix_from_f32_9);
    let gradient = sk::gradient::Gradient::new(colors, sk::gradient::Interpolation::default());
    boxed(make(&gradient, matrix.as_ref()))
}

/// A rectangle with the shape of `size` around the middle of `around`: as large as fits, or as small as covers it.
fn aspect(around: &sk::Rect, size: &sk::Size, fit: bool) -> sk::Rect {
    let (x, y) = (
        (around.left + around.right) * 0.5,
        (around.top + around.bottom) * 0.5,
    );
    let (width, height) = (around.width(), around.height());
    if size.width == 0.0 || size.height == 0.0 || width == 0.0 || height == 0.0 {
        return sk::Rect::new(x, y, x, y);
    }
    let (across, down) = (width / size.width, height / size.height);
    let scale = if fit {
        across.min(down)
    } else {
        across.max(down)
    };
    let (width, height) = (size.width * scale, size.height * scale);
    let (left, top) = (x - width * 0.5, y - height * 0.5);
    sk::Rect::new(left, top, left + width, top + height)
}

/// The same for whole numbers.
fn aspect_i(around: &sk::IRect, size: &sk::ISize, fit: bool) -> sk::IRect {
    let size = sk::Size::new(size.width as f32, size.height as f32);
    let around = sk::Rect::new(
        around.left as f32,
        around.top as f32,
        around.right as f32,
        around.bottom as f32,
    );
    let rect = aspect(&around, &size, fit);
    sk::IRect::new(
        rect.left as i32,
        rect.top as i32,
        rect.right as i32,
        rect.bottom as i32,
    )
}

/// The text of an annotation, which ends with a zero.
unsafe fn annotation(text: *const u16, count: usize) -> sk::Data {
    let mut bytes = string(text, count).into_bytes();
    bytes.push(0);
    sk::Data::new_copy(&bytes)
}

/// One function of the table; only the caller reads the address.
#[repr(transparent)]
struct Member(#[allow(dead_code)] *const c_void);

// SAFETY: the address of a function is the same for every thread.
unsafe impl Sync for Member {}

/// FNV-1a over the letters of the names and the types; white space does not count.
const fn signature(text: &str) -> u64 {
    let bytes = text.as_bytes();
    let (mut hash, mut index) = (0xCBF2_9CE4_8422_2325_u64, 0);
    while index < bytes.len() {
        if !bytes[index].is_ascii_whitespace() {
            hash = (hash ^ bytes[index] as u64).wrapping_mul(0x0100_0000_01B3);
        }
        index += 1;
    }
    hash
}

/// Writes the functions, their table and the number that stands for all names and types together.
macro_rules! members {
    ($($(#[$doc:meta])* fn $name:ident($($arg:ident: $kind:ty),* $(,)?) $(-> $ret:ty)? $body:block)*) => {
        $(
            $(#[$doc])*
            ///
            /// # Safety
            ///
            /// Every pointer is null, or points to what its type says, for as long as the module describes; an object
            /// comes from this library and is not used by another thread at the same time.
            pub unsafe extern "C" fn $name($($arg: $kind),*) $(-> $ret)? $body
        )*

        static MEMBERS: &[Member] = &[$(Member($name as *const c_void)),*];

        /// The names and the types of all functions as one number.
        const SIGNATURES: u64 = signature(concat!(
            $(stringify!($name), "(", $(stringify!($arg), ":", stringify!($kind), ",",)* ")", $(stringify!($ret),)? ";",)*
        ));
    };
}

/// The functions of this module, in the order in which they are written, or null when the caller was made for another
/// list of them.
pub extern "C" fn members(signatures: u64) -> *const *const c_void {
    if signatures == SIGNATURES {
        MEMBERS.as_ptr().cast()
    } else {
        std::ptr::null()
    }
}

members! {
    /// The largest side of a texture.
    fn gr_recording_context_max_texture_size(this: Option<&mut DirectContext>) -> i32 {
        this.map_or(0, |context| ganesh::max_texture_size(context))
    }

    /// The largest side of a target that can be drawn into.
    fn gr_recording_context_max_render_target_size(this: Option<&mut DirectContext>) -> i32 {
        this.map_or(0, |context| ganesh::max_render_target_size(context))
    }

    /// The most samples that a surface with this colour type can have.
    fn gr_recording_context_get_max_surface_sample_count(
        this: Option<&mut DirectContext>,
        color_type: i32,
    ) -> i32 {
        this.map_or(0, |context| {
            ganesh::samples(context, color_type_from_i32(color_type))
        })
    }

    /// A context over OpenGL with options.
    fn gr_context_create_gl(
        backend_context: Option<&Interface>,
        avoid_stencil_buffers: bool,
        runtime_program_cache_size: i32,
        glyph_cache_texture_maximum_bytes: usize,
        allow_path_mask_caching: bool,
        do_manual_mipmapping: bool,
        buffer_map_threshold: i32,
    ) -> Option<Box<DirectContext>> {
        boxed(ganesh::context(
            backend_context,
            &ganesh::Options {
                avoid_stencil_buffers,
                runtime_program_cache_size,
                glyph_cache_texture_maximum_bytes,
                allow_path_mask_caching,
                do_manual_mipmapping,
                buffer_map_threshold,
            },
        ))
    }

    /// Whether Ganesh draws with Vulkan in this library.
    fn gr_context_has_vulkan() -> bool {
        cfg!(target_os = "linux")
    }

    /// A context over a device of Vulkan with options.
    fn gr_context_create_vulkan(
        backend_context: Option<&VulkanDevice>,
        avoid_stencil_buffers: bool,
        runtime_program_cache_size: i32,
        glyph_cache_texture_maximum_bytes: usize,
        allow_path_mask_caching: bool,
        do_manual_mipmapping: bool,
        buffer_map_threshold: i32,
    ) -> Option<Box<DirectContext>> {
        boxed(vulkan::context(
            backend_context?,
            &ganesh::Options {
                avoid_stencil_buffers,
                runtime_program_cache_size,
                glyph_cache_texture_maximum_bytes,
                allow_path_mask_caching,
                do_manual_mipmapping,
                buffer_map_threshold,
            },
        ))
    }

    /// The texture that an image of Vulkan is.
    fn gr_backend_texture_create_vulkan(
        width: i32,
        height: i32,
        image: Option<&VulkanImage>,
    ) -> Option<Box<BackendTexture>> {
        boxed(vulkan::texture(width, height, image?))
    }

    /// The target that an image of Vulkan is.
    fn gr_backend_render_target_create_vulkan(
        width: i32,
        height: i32,
        image: Option<&VulkanImage>,
    ) -> Option<Box<BackendRenderTarget>> {
        boxed(vulkan::target(width, height, image?))
    }

    /// Hands what was drawn to the API of the GPU, and the API to the GPU.
    fn gr_context_flush(this: Option<&mut DirectContext>, submit: bool, synchronous: bool) {
        if let Some(context) = this {
            ganesh::flush(context, submit, synchronous);
        }
    }

    /// Hands what was flushed to the GPU.
    fn gr_context_submit(this: Option<&mut DirectContext>, synchronous: bool) {
        if let Some(context) = this {
            ganesh::submit(context, synchronous);
        }
    }

    /// Lets go of the API of the GPU, with or without giving its memory back.
    fn gr_context_abandon_context(this: Option<&mut DirectContext>, release_resources: bool) {
        if let Some(context) = this {
            ganesh::abandon(context, release_resources);
        }
    }

    /// Gives all memory of the GPU back that nothing uses.
    fn gr_context_purge_resources(this: Option<&mut DirectContext>) {
        if let Some(context) = this {
            ganesh::free_resources(context);
        }
    }

    /// Gives memory of the GPU back that nothing uses, all of it or only what has no content.
    fn gr_context_purge_unlocked_resources(
        this: Option<&mut DirectContext>,
        scratch_resources_only: bool,
    ) {
        if let Some(context) = this {
            ganesh::purge(context, scratch_resources_only);
        }
    }

    /// Gives as much memory of the GPU back, first what has no content if that is asked for.
    fn gr_context_purge_unlocked_resources_bytes(
        this: Option<&mut DirectContext>,
        bytes_to_purge: usize,
        prefer_scratch_resources: bool,
    ) {
        if let Some(context) = this {
            ganesh::purge_bytes(context, bytes_to_purge, prefer_scratch_resources);
        }
    }

    /// The most samples that a surface with this colour type can have.
    fn gr_context_get_max_surface_sample_count(
        this: Option<&mut DirectContext>,
        color_type: i32,
    ) -> i32 {
        this.map_or(0, |context| {
            ganesh::samples(context, color_type_from_i32(color_type))
        })
    }

    // ---- bitmaps

    /// The colour space of the picture elements.
    fn bitmap_color_space(this: Option<&sk::Bitmap>) -> Option<Box<sk::ColorSpace>> {
        boxed(this?.color_space())
    }

    /// Whether nothing is drawn with the bitmap: it has no size or no memory.
    fn bitmap_draws_nothing(this: Option<&sk::Bitmap>) -> bool {
        this.is_none_or(sk::Bitmap::draws_nothing)
    }

    /// Whether the picture elements do not change any more.
    fn bitmap_is_immutable(this: Option<&sk::Bitmap>) -> bool {
        this.is_some_and(sk::Bitmap::is_immutable)
    }

    /// From now on the picture elements do not change.
    fn bitmap_set_immutable(this: Option<&mut sk::Bitmap>) {
        if let Some(bitmap) = this {
            bitmap.set_immutable();
        }
    }

    /// Lets go of the memory; the bitmap is empty after it.
    fn bitmap_reset(this: Option<&mut sk::Bitmap>) {
        if let Some(bitmap) = this {
            bitmap.reset();
        }
    }

    /// Somebody wrote into the memory: what was made of it before is out of date.
    fn bitmap_notify_pixels_changed(this: Option<&sk::Bitmap>) {
        if let Some(bitmap) = this {
            bitmap.notify_pixels_changed();
        }
    }

    /// Fills a rectangle with a colour.
    fn bitmap_erase(this: Option<&mut sk::Bitmap>, color: u32, rect: Option<&sk::IRect>) {
        let Some(bitmap) = this.filter(|bitmap| !bitmap.draws_nothing()) else {
            return;
        };
        match rect {
            Some(rect) => bitmap.erase(sk::Color::new(color), rect),
            None => bitmap.erase_color(sk::Color::new(color)),
        }
    }

    /// The opacity of the bitmap, or of what a paint makes of it, as a bitmap of its own.
    fn bitmap_extract_alpha(
        this: Option<&sk::Bitmap>,
        destination: Option<&mut sk::Bitmap>,
        paint: Option<&sk::Paint>,
        offset: Option<&mut sk::IPoint>,
    ) -> bool {
        let (Some(bitmap), Some(destination)) = (this, destination) else {
            return false;
        };
        let place = bitmap.extract_alpha(destination, paint);
        set(offset, place.unwrap_or_default());
        place.is_some()
    }

    /// A part of the bitmap over the same memory.
    fn bitmap_extract_subset(
        this: Option<&sk::Bitmap>,
        destination: Option<&mut sk::Bitmap>,
        subset: Option<&sk::IRect>,
    ) -> bool {
        match (this, destination, subset) {
            (Some(bitmap), Some(destination), Some(subset)) => {
                bitmap.extract_subset(destination, subset)
            }
            _ => false,
        }
    }

    /// The colours of all picture elements, line by line, as many as there is room for.
    fn bitmap_get_pixel_colors(this: Option<&sk::Bitmap>, colors: *mut u32, count: usize) {
        let Some(bitmap) = this.filter(|bitmap| !bitmap.draws_nothing()) else {
            return;
        };
        let places = (0..bitmap.height())
            .flat_map(|y| (0..bitmap.width()).map(move |x| sk::IPoint::new(x, y)));
        for (place, color) in places.zip(room(colors, count)) {
            let found = bitmap.get_color(place);
            *color = u32::from_be_bytes([found.a(), found.r(), found.g(), found.b()]);
        }
    }

    /// The address of a picture element.
    fn bitmap_get_address(this: Option<&sk::Bitmap>, x: i32, y: i32) -> isize {
        match this {
            Some(bitmap) if !bitmap.draws_nothing() => bitmap.get_addr((x, y)) as isize,
            _ => 0,
        }
    }

    /// Puts memory of the caller under the bitmap.
    fn bitmap_install_pixels(
        this: Option<&mut sk::Bitmap>,
        pixmap: Option<&FerroSkiaImageInfo>,
        pixmap_pixels: *mut c_void,
        pixmap_row_bytes: usize,
        release: Release,
        context: *mut c_void,
    ) -> bool {
        match this {
            Some(bitmap) => install(
                bitmap,
                pixmap,
                pixmap_pixels,
                pixmap_row_bytes,
                release,
                context,
            ),
            None => false,
        }
    }

    /// Puts memory of the caller under the bitmap, which keeps its description.
    fn bitmap_set_pixels(this: Option<&mut sk::Bitmap>, pixels: *mut c_void) {
        if let Some(bitmap) = this {
            RefWrapper::inner_mut(bitmap).setPixels(pixels);
        }
    }

    /// Reads the picture of a codec into a new bitmap. Without a description it is that of the codec, with the colour
    /// multiplied by the opacity and without a colour space.
    fn bitmap_decode(
        codec: Option<&mut Codec>,
        bitmap_info: Option<&FerroSkiaImageInfo>,
    ) -> Option<Box<sk::Bitmap>> {
        let codec = codec?;
        let info = match bitmap_info {
            Some(info) => image_info_from_c(info),
            None => {
                let info = codec.info();
                let alpha = match info.alpha_type() {
                    sk::AlphaType::Unpremul => sk::AlphaType::Premul,
                    other => other,
                };
                sk::ImageInfo::new(info.dimensions(), info.color_type(), alpha, None)
            }
        };
        let mut bitmap = sk::Bitmap::new();
        if !bitmap.try_alloc_pixels_flags(&info) {
            return None;
        }
        let (row_bytes, pixels) = (bitmap.row_bytes(), bitmap.pixels());
        let size = checked_pixel_bytes(&info, row_bytes).filter(|_| !pixels.is_null())?;
        let pixels = std::slice::from_raw_parts_mut(pixels.cast::<u8>(), size);
        let result = codec.get_pixels_with_options(&info, pixels, row_bytes, None);
        matches!(
            result,
            sk::codec::Result::Success | sk::codec::Result::IncompleteInput
        )
        .then(|| Box::new(bitmap))
    }

    // ---- canvases

    /// Begins a layer over what is there, which `backdrop` filters into it.
    fn canvas_save_layer(
        this: Option<&sk::Canvas>,
        bounds: Option<&sk::Rect>,
        paint: Option<&sk::Paint>,
        backdrop: Option<&sk::ImageFilter>,
        flags: u32,
    ) {
        let Some(canvas) = this else { return };
        let mut layer = sk::canvas::SaveLayerRec::default()
            .flags(sk::canvas::SaveLayerFlags::from_bits_truncate(flags));
        if let Some(bounds) = bounds {
            layer = layer.bounds(bounds);
        }
        if let Some(paint) = paint {
            layer = layer.paint(paint);
        }
        if let Some(backdrop) = backdrop {
            layer = layer.backdrop(backdrop);
        }
        canvas.save_layer(&layer);
    }

    /// Attaches a value to a rectangle of a document.
    fn canvas_draw_annotation(
        this: Option<&mut sk::Canvas>,
        rect: Option<&sk::Rect>,
        key: *const u16,
        key_count: usize,
        value: Option<&sk::Data>,
    ) {
        if let (Some(canvas), Some(rect), Some(value)) = (this, rect, value) {
            canvas.draw_annotation(rect, &name(key, key_count), value);
        }
    }

    /// A rectangle that opens an address.
    fn canvas_draw_url_annotation(
        this: Option<&mut sk::Canvas>,
        rect: Option<&sk::Rect>,
        value: Option<&sk::Data>,
    ) {
        if let (Some(canvas), Some(rect), Some(value)) = (this, rect, value) {
            canvas.annotate_rect_with_url(rect, value);
        }
    }

    /// The same with the address as a text.
    fn canvas_draw_url_annotation_text(
        this: Option<&mut sk::Canvas>,
        rect: Option<&sk::Rect>,
        value: *const u16,
        value_count: usize,
    ) -> Option<Box<sk::Data>> {
        let value = annotation(value, value_count);
        this?.annotate_rect_with_url(rect?, &value);
        Some(Box::new(value))
    }

    /// A place with a name.
    fn canvas_draw_named_destination_annotation(
        this: Option<&mut sk::Canvas>,
        point: Option<&sk::Point>,
        value: Option<&sk::Data>,
    ) {
        if let (Some(canvas), Some(point), Some(value)) = (this, point, value) {
            canvas.annotate_named_destination(*point, value);
        }
    }

    /// The same with the name as a text.
    fn canvas_draw_named_destination_annotation_text(
        this: Option<&mut sk::Canvas>,
        point: Option<&sk::Point>,
        value: *const u16,
        value_count: usize,
    ) -> Option<Box<sk::Data>> {
        let value = annotation(value, value_count);
        this?.annotate_named_destination(*point?, &value);
        Some(Box::new(value))
    }

    /// A rectangle that goes to a place with a name.
    fn canvas_draw_link_destination_annotation(
        this: Option<&mut sk::Canvas>,
        rect: Option<&sk::Rect>,
        value: Option<&sk::Data>,
    ) {
        if let (Some(canvas), Some(rect), Some(value)) = (this, rect, value) {
            canvas.annotate_link_to_destination(rect, value);
        }
    }

    /// The same with the name as a text.
    fn canvas_draw_link_destination_annotation_text(
        this: Option<&mut sk::Canvas>,
        rect: Option<&sk::Rect>,
        value: *const u16,
        value_count: usize,
    ) -> Option<Box<sk::Data>> {
        let value = annotation(value, value_count);
        this?.annotate_link_to_destination(rect?, &value);
        Some(Box::new(value))
    }

    /// An image cut into cells, of which some grow and some do not.
    fn canvas_draw_image_lattice(
        this: Option<&mut sk::Canvas>,
        image: Option<&sk::Image>,
        x_divs: *const i32,
        x_divs_count: usize,
        y_divs: *const i32,
        y_divs_count: usize,
        rect_types: *const i32,
        rect_types_count: usize,
        bounds: Option<&sk::IRect>,
        colors: *const u32,
        colors_count: usize,
        dst: Option<&sk::Rect>,
        filter_mode: i32,
        paint: Option<&sk::Paint>,
    ) {
        use sk::canvas::lattice::{Lattice, RectType};
        let (Some(canvas), Some(image), Some(dst)) = (this, image, dst) else {
            return;
        };
        let (x_divs, y_divs) = (list(x_divs, x_divs_count), list(y_divs, y_divs_count));
        let cells = (x_divs.len() + 1) * (y_divs.len() + 1);
        let mut types: Vec<RectType> = list(rect_types, rect_types_count)
            .iter()
            .map(|kind| match kind {
                1 => RectType::Transparent,
                2 => RectType::FixedColor,
                _ => RectType::Default,
            })
            .collect();
        let mut colors: Vec<sk::Color> = list(colors, colors_count)
            .iter()
            .map(|color| sk::Color::new(*color))
            .collect();
        let typed = !types.is_empty();
        types.resize(cells, RectType::Default);
        colors.resize(cells, sk::Color::TRANSPARENT);
        let lattice = Lattice {
            x_divs,
            y_divs,
            rect_types: typed.then_some(types.as_slice()),
            bounds: bounds.copied(),
            colors: typed.then_some(colors.as_slice()),
        };
        canvas.draw_image_lattice(image, &lattice, dst, filter_mode_of(filter_mode), paint);
    }

    /// An image of which only the middle grows.
    fn canvas_draw_image_nine_patch(
        this: Option<&mut sk::Canvas>,
        image: Option<&sk::Image>,
        center: Option<&sk::IRect>,
        dst: Option<&sk::Rect>,
        filter_mode: i32,
        paint: Option<&sk::Paint>,
    ) {
        if let (Some(canvas), Some(image), Some(center), Some(dst)) = (this, image, center, dst) {
            canvas.draw_image_nine(image, center, dst, filter_mode_of(filter_mode), paint);
        }
    }

    /// A text along a path: with outlines that follow it, or with glyphs that are turned.
    fn canvas_draw_text_on_path(
        this: Option<&mut sk::Canvas>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        path: Option<&sk::Path>,
        offset: Option<&sk::Point>,
        warp_glyphs: bool,
        text_align: i32,
        font: Option<&sk::Font>,
        paint: Option<&sk::Paint>,
    ) {
        let (Some(canvas), Some(path), Some(font), Some(paint)) = (this, path, font, paint) else {
            return;
        };
        let glyphs = Text::new(text, text_size, encoding).glyphs(font);
        if warp_glyphs {
            let (widths, positions) = (
                widths(font, &glyphs, None),
                positions(font, &glyphs, offset),
            );
            canvas.draw_path(
                &bent(font, &glyphs, &widths, &positions, path, text_align),
                paint,
            );
        } else if let Some(blob) = turned_blob(font, &glyphs, offset, path, text_align) {
            canvas.draw_text_blob(&blob, (0, 0), paint);
        }
    }

    // ---- codecs

    /// All frames.
    fn codec_frame_info(
        this: Option<&mut Codec>,
        frame_info: *mut FrameInfo,
        frame_info_capacity: usize,
    ) -> i32 {
        let Some(codec) = this else { return 0 };
        let count = codec.get_frame_count();
        for (index, place) in room(frame_info, frame_info_capacity)
            .iter_mut()
            .enumerate()
            .take(count)
        {
            if let Some(info) = codec.get_frame_info(index) {
                *place = info.into();
            }
        }
        i32::try_from(count).unwrap_or(i32::MAX)
    }

    /// One frame.
    fn codec_get_frame_info(
        this: Option<&mut Codec>,
        index: i32,
        frame_info: Option<&mut FrameInfo>,
    ) -> bool {
        let info = this
            .zip(usize::try_from(index).ok())
            .and_then(|(codec, index)| {
                (index < codec.get_frame_count())
                    .then(|| codec.get_frame_info(index))
                    .flatten()
            });
        let found = info.is_some();
        if let (Some(place), Some(info)) = (frame_info, info) {
            *place = info.into();
        }
        found
    }

    /// The line that is read next.
    fn codec_next_scanline(this: Option<&Codec>) -> i32 {
        this.map_or(-1, |codec| codec.next_scanline())
    }

    /// The order in which lines are read.
    fn codec_scanline_order(this: Option<&Codec>) -> i32 {
        this.map_or(0, |codec| codec.scanline_order() as i32)
    }

    /// The line of the picture for a line of the file.
    fn codec_get_output_scanline(this: Option<&Codec>, input_scanline: i32) -> i32 {
        this.map_or(-1, |codec| codec.outbound_scanline(input_scanline))
    }

    /// Reads lines into the memory of the caller.
    fn codec_get_scanlines(
        this: Option<&mut Codec>,
        dst: *mut c_void,
        count_lines: i32,
        row_bytes: i32,
    ) -> i32 {
        let (Some(codec), Ok(count), Ok(row_bytes)) = (
            this,
            usize::try_from(count_lines),
            usize::try_from(row_bytes),
        ) else {
            return 0;
        };
        let Some(size) = count.checked_mul(row_bytes).filter(|_| !dst.is_null()) else {
            return 0;
        };
        let dst = std::slice::from_raw_parts_mut(dst.cast::<u8>(), size);
        i32::try_from(codec.get_scanlines(dst, count, row_bytes)).unwrap_or(0)
    }

    /// The next part that can be read, around the one that is wanted.
    fn codec_get_valid_subset(
        this: Option<&Codec>,
        desired_subset: Option<&mut sk::IRect>,
    ) -> bool {
        let (Some(codec), Some(desired)) = (this, desired_subset) else {
            return false;
        };
        match codec.valid_subset(*desired) {
            Some(subset) => {
                *desired = subset;
                true
            }
            None => false,
        }
    }

    /// Goes over lines without reading them.
    fn codec_skip_scanlines(this: Option<&mut Codec>, count_lines: i32) -> bool {
        this.zip(usize::try_from(count_lines).ok())
            .is_some_and(|(codec, count)| codec.skip_scanlines(count))
    }

    /// Begins to read line by line.
    fn codec_start_scanline_decode(
        this: Option<&mut Codec>,
        info: Option<&FerroSkiaImageInfo>,
        zero_initialized: i32,
        subset: Option<&sk::IRect>,
        frame_index: i32,
        prior_frame: i32,
    ) -> i32 {
        let (Some(codec), Some(info)) = (this, info) else {
            return codec_result(sk::codec::Result::InvalidParameters);
        };
        let options = codec_options(zero_initialized, subset, frame_index, prior_frame);
        codec_result(codec.start_scanline_decode(&image_info_from_c(info), &options))
    }

    /// Begins to read as far as the data goes.
    fn codec_start_incremental_decode(
        this: Option<&mut Codec>,
        dst: Option<&FerroSkiaImageInfo>,
        dst_pixels: *mut c_void,
        dst_row_bytes: usize,
        zero_initialized: i32,
        subset: Option<&sk::IRect>,
        frame_index: i32,
        prior_frame: i32,
    ) -> i32 {
        let invalid = codec_result(sk::codec::Result::InvalidParameters);
        let (Some(codec), Some(info)) = (this, dst) else {
            return invalid;
        };
        let info = image_info_from_c(info);
        let Some(size) =
            checked_pixel_bytes(&info, dst_row_bytes).filter(|_| !dst_pixels.is_null())
        else {
            return invalid;
        };
        let pixels = std::slice::from_raw_parts_mut(dst_pixels.cast::<u8>(), size);
        let options = codec_options(zero_initialized, subset, frame_index, prior_frame);
        codec_result(codec.start_incremental_decode(&info, pixels, dst_row_bytes, &options))
    }

    /// Reads the picture, a part of it, or one of its frames.
    fn codec_get_pixels(
        this: Option<&mut Codec>,
        info: Option<&FerroSkiaImageInfo>,
        info_pixels: *mut c_void,
        info_row_bytes: usize,
        zero_initialized: i32,
        subset: Option<&sk::IRect>,
        frame_index: i32,
        prior_frame: i32,
    ) -> i32 {
        let invalid = codec_result(sk::codec::Result::InvalidParameters);
        let (Some(codec), Some(info)) = (this, info) else {
            return invalid;
        };
        let info = image_info_from_c(info);
        let Some(size) =
            checked_pixel_bytes(&info, info_row_bytes).filter(|_| !info_pixels.is_null())
        else {
            return invalid;
        };
        let pixels = std::slice::from_raw_parts_mut(info_pixels.cast::<u8>(), size);
        let options = codec_options(zero_initialized, subset, frame_index, prior_frame);
        codec_result(codec.get_pixels_with_options(&info, pixels, info_row_bytes, Some(&options)))
    }

    /// Reads on with the data that came since.
    fn codec_incremental_decode(this: Option<&mut Codec>, rows_decoded: Option<&mut i32>) -> i32 {
        let Some(codec) = this else {
            return codec_result(sk::codec::Result::InvalidParameters);
        };
        let (result, rows) = codec.incremental_decode();
        set(
            rows_decoded,
            rows.and_then(|rows| i32::try_from(rows).ok()).unwrap_or(0),
        );
        codec_result(result)
    }

    // ---- colours

    /// A colour filter with a matrix for hue, saturation and lightness.
    fn color_filter_create_hsla_color_matrix(
        matrix: *const f32,
        matrix_count: usize,
    ) -> Option<Box<sk::ColorFilter>> {
        let matrix: &[f32; 20] = list(matrix, matrix_count).try_into().ok()?;
        Some(Box::new(sk::color_filters::hsla_matrix(matrix)))
    }

    /// The colour space of a transfer function and a matrix.
    fn color_space_create_rgb(
        transfer_fn: Option<&TransferFn>,
        to_xyz_d50: Option<&Matrix9>,
    ) -> Option<Box<sk::ColorSpace>> {
        // The form in which Skia writes a colour space: four bytes of its version, the function, the matrix.
        let form = sk::ColorSpace::new_srgb().serialize();
        let mut bytes = form.as_bytes().get(..4)?.to_vec();
        bytes.extend(
            transfer_fn?
                .iter()
                .chain(to_xyz_d50?)
                .flat_map(|value| value.to_ne_bytes()),
        );
        let made = sb::C_SkColorSpace_Deserialize(bytes.as_ptr().cast(), bytes.len());
        boxed(<sk::ColorSpace as PointerWrapper<_>>::wrap(made))
    }

    /// The matrix of a colour space.
    fn color_space_to_color_space_xyz(
        this: Option<&sk::ColorSpace>,
        to_xyz_d50: Option<&mut Matrix9>,
    ) -> bool {
        let mut matrix = sb::skcms_Matrix3x3 {
            vals: [[0.0; 3]; 3],
        };
        let found = this.is_some_and(|space| PointerWrapper::inner(space).toXYZD50(&mut matrix));
        set(
            to_xyz_d50,
            std::array::from_fn(|index| matrix.vals[index / 3][index % 3]),
        );
        found
    }

    /// The matrix of three colours and a white point.
    fn color_space_primaries_to_color_space_xyz(
        this: Option<&Primaries>,
        to_xyz_d50: Option<&mut Matrix9>,
    ) -> bool {
        let mut matrix = sb::skcms_Matrix3x3 {
            vals: [[0.0; 3]; 3],
        };
        let found = this.is_some_and(|primaries| {
            let primaries = std::ptr::from_ref(primaries).cast::<sb::SkColorSpacePrimaries>();
            (*primaries).toXYZD50(&mut matrix)
        });
        set(
            to_xyz_d50,
            std::array::from_fn(|index| matrix.vals[index / 3][index % 3]),
        );
        found
    }

    /// The value that a transfer function gives.
    fn color_space_transfer_fn_transform(this: Option<&TransferFn>, x: f32) -> f32 {
        this.map_or(0.0, |function| skcms_TransferFunction_eval(function, x))
    }

    /// The transfer function that goes back; false when there is none.
    fn color_space_transfer_fn_invert(
        this: Option<&TransferFn>,
        value: Option<&mut TransferFn>,
    ) -> bool {
        this.zip(value)
            .is_some_and(|(function, inverse)| skcms_TransferFunction_invert(function, inverse))
    }

    /// The product of two matrices.
    fn color_space_xyz_concat(
        a: Option<&Matrix9>,
        b: Option<&Matrix9>,
        value: Option<&mut Matrix9>,
    ) {
        if let (Some(a), Some(b)) = (a, b) {
            set(value, narrow(&sk::M44::concat(&wide(a), &wide(b))));
        }
    }

    /// The inverse of a matrix, zero for one without.
    fn color_space_xyz_invert(this: Option<&Matrix9>, value: Option<&mut Matrix9>) {
        set(
            value,
            this.and_then(|matrix| wide(matrix).invert())
                .map_or([0.0; 9], |matrix| narrow(&matrix)),
        );
    }

    /// Multiplies a colour by its opacity.
    fn pm_color_pre_multiply(color: u32) -> u32 {
        sk::pre_multiply_color(sk::Color::new(color))
    }

    /// Multiplies colours by their opacity.
    fn pm_color_pre_multiply_all(
        colors: *const u32,
        colors_count: usize,
        pmcolors: *mut u32,
        pmcolors_capacity: usize,
    ) -> i32 {
        let colors: Vec<u32> = list(colors, colors_count)
            .iter()
            .map(|color| sk::pre_multiply_color(sk::Color::new(*color)))
            .collect();
        give(&colors, pmcolors, pmcolors_capacity)
    }

    /// Divides a colour by its opacity.
    fn pm_color_un_pre_multiply(pmcolor: u32) -> u32 {
        un_pre_multiplied(&[pmcolor])[0]
    }

    /// Divides colours by their opacity.
    fn pm_color_un_pre_multiply_all(
        pmcolors: *const u32,
        pmcolors_count: usize,
        colors: *mut u32,
        colors_capacity: usize,
    ) -> i32 {
        give(
            &un_pre_multiplied(list(pmcolors, pmcolors_count)),
            colors,
            colors_capacity,
        )
    }

    /// Exchanges red and blue of picture elements with four bytes.
    fn swizzle_swap_red_blue(dest: *mut c_void, src: *mut c_void, count: i32) {
        if count > 0 && !dest.is_null() && !src.is_null() {
            sb::SkSwapRB(dest.cast::<u32>(), src.cast::<u32>(), count);
        }
    }

    /// The same for lists of bytes.
    fn swizzle_swap_red_blue_bytes(
        dest: *const u8,
        dest_count: usize,
        src: *const u8,
        src_count: usize,
        count: i32,
    ) {
        let count = usize::try_from(count)
            .unwrap_or(0)
            .min(dest_count / 4)
            .min(src_count / 4);
        if count > 0 && !dest.is_null() && !src.is_null() {
            sb::SkSwapRB(
                dest.cast_mut().cast::<u32>(),
                src.cast::<u32>(),
                i32::try_from(count).unwrap_or(0),
            );
        }
    }

    /// The format of OpenGL for a colour type, zero for none.
    fn skia_extensions_to_gl_sized_format(color_type: i32) -> u32 {
        use sk::ColorType::*;
        match color_type_from_i32(color_type) {
            Alpha8 => 0x803C,
            RGB565 => 0x8D62,
            ARGB4444 => 0x8056,
            RGBA8888 => 0x8058,
            RGB888x => 0x8051,
            BGRA8888 => 0x93A1,
            RGBA1010102 => 0x8059,
            Gray8 => 0x8040,
            RGBAF16Norm | RGBAF16 => 0x881A,
            R8G8UNorm => 0x822B,
            A16Float => 0x822D,
            R16G16Float => 0x822F,
            A16UNorm => 0x822A,
            R16G16UNorm => 0x822C,
            R16G16B16A16UNorm => 0x805B,
            SRGBA8888 => 0x8C43,
            R8UNorm => 0x8229,
            _ => 0,
        }
    }

    // ---- data and streams

    /// The bytes of a number in the packed form.
    fn w_stream_get_size_of_packed_u_int32(value: u32) -> i32 {
        sb::SkWStream_SizeOfPackedUInt(value as usize)
    }

    /// A number in the packed form.
    fn w_stream_write_packed_u_int32(value: u32) -> Option<Box<sk::Data>> {
        let mut stream = std::mem::MaybeUninit::<sb::SkDynamicMemoryWStream>::uninit();
        sb::C_SkDynamicMemoryWStream_Construct(stream.as_mut_ptr());
        let written = sb::SkWStream_writePackedUInt(stream.as_mut_ptr().cast(), value as usize);
        let data = sb::C_SkDynamicMemoryWStream_detachAsData(stream.as_mut_ptr());
        sb::SkDynamicMemoryWStream_SkDynamicMemoryWStream_destructor(stream.as_mut_ptr());
        boxed(<sk::Data as PointerWrapper<_>>::wrap(data)).filter(|_| written)
    }

    // ---- fonts

    /// Whether the baseline goes to whole picture elements, whether pictures in the font are used, and whether
    /// hinting is always that of Skia: bits 0, 1 and 2.
    fn font_set_flags(this: Option<&mut sk::Font>, flags: u32) {
        if let Some(font) = this {
            font.set_baseline_snap(flags & 1 != 0);
            font.set_embedded_bitmaps(flags & 2 != 0);
            font.set_force_auto_hinting(flags & 4 != 0);
        }
    }

    /// How many glyphs a text has.
    fn font_count_glyphs(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
    ) -> i32 {
        let Some(font) = this else { return 0 };
        i32::try_from(font.count_text(Text::new(text, text_size, encoding))).unwrap_or(0)
    }

    /// Whether the font has a glyph for every character.
    fn font_contains_glyphs(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
    ) -> bool {
        this.is_some_and(|font| {
            Text::new(text, text_size, encoding)
                .glyphs(font)
                .iter()
                .all(|glyph| *glyph != 0)
        })
    }

    /// The glyph of a character, zero for none.
    fn font_get_glyph(this: Option<&sk::Font>, codepoint: i32) -> u16 {
        this.map_or(0, |font| font.unichar_to_glyph(codepoint))
    }

    /// The glyphs of a text.
    fn font_get_glyphs(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        glyphs: *mut u16,
        glyphs_capacity: usize,
    ) -> i32 {
        let Some(font) = this else { return 0 };
        give(
            &Text::new(text, text_size, encoding).glyphs(font),
            glyphs,
            glyphs_capacity,
        )
    }

    /// The bytes of the text that fit into a width.
    fn font_break_text(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        max_width: f32,
        measured_width: Option<&mut f32>,
        paint: Option<&sk::Paint>,
    ) -> i32 {
        let Some(font) = this else { return 0 };
        let text = Text::new(text, text_size, encoding);
        let (mut at, mut width) = (0, 0.0);
        for advance in widths(font, &text.glyphs(font), paint) {
            if width + advance > max_width || at >= text.bytes.len() {
                break;
            }
            width += advance;
            at += text.step(at);
        }
        set(measured_width, width);
        i32::try_from(at).unwrap_or(i32::MAX)
    }

    /// Where every glyph of a text begins.
    fn font_get_glyph_offsets(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        offsets: *mut f32,
        offsets_capacity: usize,
        origin: f32,
    ) -> i32 {
        let Some(font) = this else { return 0 };
        let glyphs = Text::new(text, text_size, encoding).glyphs(font);
        let mut places = vec![0.0; glyphs.len()];
        font.get_x_pos(&glyphs, &mut places, Some(origin));
        give(&places, offsets, offsets_capacity)
    }

    /// The position of every glyph of a text.
    fn font_get_glyph_positions(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        offsets: *mut sk::Point,
        offsets_capacity: usize,
        origin: Option<&sk::Point>,
    ) -> i32 {
        let Some(font) = this else { return 0 };
        give(
            &positions(
                font,
                &Text::new(text, text_size, encoding).glyphs(font),
                origin,
            ),
            offsets,
            offsets_capacity,
        )
    }

    /// The advance and the bounds of every glyph of a text.
    fn font_get_glyph_widths(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        widths: *mut f32,
        widths_capacity: usize,
        bounds: *mut sk::Rect,
        bounds_capacity: usize,
        paint: Option<&sk::Paint>,
    ) -> i32 {
        let Some(font) = this else { return 0 };
        let glyphs = Text::new(text, text_size, encoding).glyphs(font);
        let mut advances = vec![0.0; glyphs.len()];
        let mut boxes = vec![sk::Rect::default(); if bounds.is_null() { 0 } else { glyphs.len() }];
        let all = (!boxes.is_empty()).then_some(boxes.as_mut_slice());
        font.get_widths_bounds(&glyphs, Some(&mut advances), all, paint);
        give(&boxes, bounds, bounds_capacity);
        give(&advances, widths, widths_capacity)
    }

    /// The width of a text, and its bounds.
    fn font_measure_text(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        bounds: Option<&mut sk::Rect>,
        paint: Option<&sk::Paint>,
    ) -> f32 {
        let Some(font) = this else { return 0.0 };
        let (width, around) = font.measure_text(Text::new(text, text_size, encoding), paint);
        set(bounds, around);
        width
    }

    /// The outlines of a text.
    fn font_get_text_path(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        origin: Option<&sk::Point>,
    ) -> Option<Box<sk::Path>> {
        let text = Text::new(text, text_size, encoding);
        Some(Box::new(sk::utils::text_utils::get_path(
            text,
            origin.copied().unwrap_or_default(),
            this?,
        )))
    }

    /// The outlines of a text whose glyphs have positions.
    fn font_get_text_path_positioned(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        positions: *const sk::Point,
        positions_count: usize,
    ) -> Option<Box<sk::Path>> {
        let font = this?;
        let mut path = sk::PathBuilder::new();
        let glyphs = Text::new(text, text_size, encoding).glyphs(font);
        for (glyph, position) in glyphs.iter().zip(list(positions, positions_count)) {
            if let Some(outline) = font.get_path(*glyph) {
                path.add_path_with_offset(&outline, *position, sk::path::AddPathMode::Append);
            }
        }
        Some(Box::new(path.detach()))
    }

    /// The outlines of a text, bent along a path.
    fn font_get_text_path_on_path(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        path: Option<&sk::Path>,
        text_align: i32,
        origin: Option<&sk::Point>,
    ) -> Option<Box<sk::Path>> {
        let (font, path) = (this?, path?);
        let glyphs = Text::new(text, text_size, encoding).glyphs(font);
        let (widths, positions) = (
            widths(font, &glyphs, None),
            positions(font, &glyphs, origin),
        );
        Some(Box::new(bent(
            font, &glyphs, &widths, &positions, path, text_align,
        )))
    }

    /// The outlines of glyphs with widths and positions of the caller, bent along a path.
    fn font_get_text_path_on_path_glyphs(
        this: Option<&sk::Font>,
        glyphs: *const u16,
        glyphs_count: usize,
        glyph_widths: *const f32,
        glyph_widths_count: usize,
        glyph_positions: *const sk::Point,
        glyph_positions_count: usize,
        path: Option<&sk::Path>,
        text_align: i32,
    ) -> Option<Box<sk::Path>> {
        let glyphs = list(glyphs, glyphs_count);
        let widths = list(glyph_widths, glyph_widths_count).get(..glyphs.len())?;
        let positions = list(glyph_positions, glyph_positions_count).get(..glyphs.len())?;
        Some(Box::new(bent(
            this?, glyphs, widths, positions, path?, text_align,
        )))
    }

    /// The parts of a band that a text covers.
    fn font_get_text_intercepts(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        origin: Option<&sk::Point>,
        upper_bounds: f32,
        lower_bounds: f32,
        paint: Option<&sk::Paint>,
        intervals: *mut f32,
        intervals_capacity: usize,
    ) -> i32 {
        let Some(font) = this else { return 0 };
        let glyphs = Text::new(text, text_size, encoding).glyphs(font);
        let blob =
            sk::TextBlob::from_pos_text(glyphs.as_slice(), &positions(font, &glyphs, origin), font);
        give(
            &intercepts(blob, upper_bounds, lower_bounds, paint),
            intervals,
            intervals_capacity,
        )
    }

    /// The same for glyphs with a place of their own on one line.
    fn font_get_horizontal_text_intercepts(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        xpositions: *const f32,
        xpositions_count: usize,
        y: f32,
        upper_bounds: f32,
        lower_bounds: f32,
        paint: Option<&sk::Paint>,
        intervals: *mut f32,
        intervals_capacity: usize,
    ) -> i32 {
        let Some(font) = this else { return 0 };
        let blob = horizontal(
            font,
            &Text::new(text, text_size, encoding),
            list(xpositions, xpositions_count),
            y,
        );
        give(
            &intercepts(blob, upper_bounds, lower_bounds, paint),
            intervals,
            intervals_capacity,
        )
    }

    /// The same for glyphs with a position of their own.
    fn font_get_positioned_text_intercepts(
        this: Option<&sk::Font>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        positions: *const sk::Point,
        positions_count: usize,
        upper_bounds: f32,
        lower_bounds: f32,
        paint: Option<&sk::Paint>,
        intervals: *mut f32,
        intervals_capacity: usize,
    ) -> i32 {
        let Some(font) = this else { return 0 };
        let blob = positioned(
            font,
            &Text::new(text, text_size, encoding),
            list(positions, positions_count),
        );
        give(
            &intercepts(blob, upper_bounds, lower_bounds, paint),
            intervals,
            intervals_capacity,
        )
    }

    /// The styles of the family at a place of the list.
    fn font_manager_get_font_styles(index: i32) -> Option<Box<sk::FontStyleSet>> {
        with_font_mgr(|manager| {
            let index = usize::try_from(index)
                .ok()
                .filter(|index| *index < manager.count_families())?;
            Some(Box::new(manager.new_style_set(index)))
        })
    }

    /// The styles of a family.
    fn font_manager_get_font_styles_name(
        family_name: *const u16,
        family_name_count: usize,
    ) -> Option<Box<sk::FontStyleSet>> {
        let family = name(family_name, family_name_count);
        Some(Box::new(with_font_mgr(|manager| {
            manager.match_family(&family)
        })))
    }

    /// The typeface that has a character, as close as possible to a family, a style and languages.
    fn font_manager_match_character(
        family_name: *const u16,
        family_name_count: usize,
        weight: i32,
        width: i32,
        slant: i32,
        bcp47: *const u16,
        bcp47_count: usize,
        character: i32,
    ) -> Option<Box<sk::Typeface>> {
        let (family, languages) = (
            name(family_name, family_name_count),
            string(bcp47, bcp47_count),
        );
        let languages: Vec<&str> = languages
            .split('\0')
            .filter(|language| !language.is_empty())
            .collect();
        let style = font_style_from_i32(weight, width, slant);
        boxed(with_font_mgr(|manager| {
            manager.match_family_style_character(&family, style, &languages, character)
        }))
    }

    /// A list of styles without any.
    fn font_style_set_new() -> Option<Box<sk::FontStyleSet>> {
        Some(Box::new(sk::FontStyleSet::new_empty()))
    }

    /// Lets go of the list.
    fn font_style_set_destroy(this: Option<Box<sk::FontStyleSet>>) {
        drop(this);
    }

    /// How many styles there are.
    fn font_style_set_count(this: Option<&mut sk::FontStyleSet>) -> i32 {
        this.map_or(0, |set| i32::try_from(set.count()).unwrap_or(0))
    }

    /// The weight, the width and the slant of a style.
    fn font_style_set_style(
        this: Option<&mut sk::FontStyleSet>,
        index: i32,
        style: Option<&mut Style>,
    ) -> bool {
        let found = style_at(this, index);
        if let (Some(place), Some((found, _))) = (style, &found) {
            *place = [*found.weight(), *found.width(), found.slant() as i32];
        }
        found.is_some()
    }

    /// The name of a style.
    fn font_style_set_get_style_name(
        this: Option<&mut sk::FontStyleSet>,
        index: i32,
        name: *mut u8,
        name_capacity: usize,
    ) -> i32 {
        let found = style_at(this, index)
            .and_then(|(_, name)| name)
            .unwrap_or_default();
        give(found.as_bytes(), name, name_capacity)
    }

    /// The typeface of a style.
    fn font_style_set_create_typeface(
        this: Option<&mut sk::FontStyleSet>,
        index: i32,
    ) -> Option<Box<sk::Typeface>> {
        let set = this?;
        let index = usize::try_from(index)
            .ok()
            .filter(|index| *index < set.count())?;
        boxed(set.new_typeface(index))
    }

    /// The typeface of the style that is closest.
    fn font_style_set_create_typeface_style(
        this: Option<&mut sk::FontStyleSet>,
        weight: i32,
        width: i32,
        slant: i32,
    ) -> Option<Box<sk::Typeface>> {
        boxed(this?.match_style(font_style_from_i32(weight, width, slant)))
    }

    /// The name of the typeface in PostScript.
    fn typeface_post_script_name(
        this: Option<&sk::Typeface>,
        name: *mut u8,
        name_capacity: usize,
    ) -> i32 {
        match this.and_then(sk::Typeface::post_script_name) {
            Some(found) => give(found.as_bytes(), name, name_capacity),
            None => -1,
        }
    }

    /// Whether the typeface can tell how pairs of glyphs move.
    fn typeface_has_get_kerning_pair_adjustments(this: Option<&sk::Typeface>) -> bool {
        this.is_some_and(|typeface| typeface.get_kerning_pair_adjustments(&[], &mut []))
    }

    /// How pairs of glyphs move, in the units of the typeface.
    fn typeface_get_kerning_pair_adjustments(
        this: Option<&sk::Typeface>,
        glyphs: *const u16,
        glyphs_count: usize,
        adjustments: *mut i32,
        adjustments_capacity: usize,
    ) -> bool {
        let glyphs = list(glyphs, glyphs_count);
        kerning(this, glyphs).is_some_and(|found| {
            let room = room(adjustments, adjustments_capacity);
            let count = found.len().min(room.len());
            room[..count].copy_from_slice(&found[..count]);
            true
        })
    }

    /// The same as a list with one number for every glyph.
    fn typeface_get_kerning_pair_adjustments_all(
        this: Option<&sk::Typeface>,
        glyphs: *const u16,
        glyphs_count: usize,
        adjustments: *mut i32,
        adjustments_capacity: usize,
    ) -> i32 {
        let glyphs = list(glyphs, glyphs_count);
        let mut found = kerning(this, glyphs).unwrap_or_default();
        found.resize(glyphs.len(), 0);
        give(&found, adjustments, adjustments_capacity)
    }

    /// Whether the typeface has a glyph for every character.
    fn typeface_contains_glyphs(
        this: Option<&sk::Typeface>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
    ) -> bool {
        this.is_some_and(|typeface| {
            let text = Text::new(text, text_size, encoding);
            text.glyphs(&sk::Font::from_typeface(typeface.clone(), None))
                .iter()
                .all(|glyph| *glyph != 0)
        })
    }

    /// How many glyphs a text has.
    fn typeface_count_glyphs(
        this: Option<&sk::Typeface>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
    ) -> i32 {
        this.map_or(0, |typeface| {
            let text = Text::new(text, text_size, encoding);
            i32::try_from(sk::Font::from_typeface(typeface.clone(), None).count_text(text))
                .unwrap_or(0)
        })
    }

    /// The glyphs of a text.
    fn typeface_get_glyphs(
        this: Option<&sk::Typeface>,
        text: *const u8,
        text_size: usize,
        encoding: i32,
        glyphs: *mut u16,
        glyphs_capacity: usize,
    ) -> i32 {
        let Some(typeface) = this else { return 0 };
        let text = Text::new(text, text_size, encoding);
        give(
            &text.glyphs(&sk::Font::from_typeface(typeface.clone(), None)),
            glyphs,
            glyphs_capacity,
        )
    }

    /// The file of the typeface, and the place of the typeface in it.
    fn typeface_open_stream(
        this: Option<&sk::Typeface>,
        ttc_index: Option<&mut i32>,
    ) -> Option<Box<sk::Data>> {
        let (bytes, index) = this?.to_font_bytes()?;
        set(ttc_index, i32::try_from(index).unwrap_or(0));
        Some(Box::new(sk::Data::new_copy(&bytes)))
    }

    // ---- images

    /// Whether the image is made when it is used first.
    fn image_is_lazy_generated(this: Option<&sk::Image>) -> bool {
        this.is_some_and(sk::Image::is_lazy_generated)
    }

    /// Whether the image is in the memory of the GPU.
    fn image_is_texture_backed(this: Option<&sk::Image>) -> bool {
        this.is_some_and(sk::Image::is_texture_backed)
    }

    /// A number that no other image has.
    fn image_unique_id(this: Option<&sk::Image>) -> u32 {
        this.map_or(0, sk::Image::unique_id)
    }

    /// The colour space of the image.
    fn image_color_space(this: Option<&sk::Image>) -> Option<Box<sk::ColorSpace>> {
        boxed(this?.color_space())
    }

    /// Whether the image can be drawn with a context, or without one.
    fn image_is_valid(this: Option<&sk::Image>, context: Option<&mut DirectContext>) -> bool {
        match (this, context) {
            (Some(image), Some(context)) => ganesh::is_valid(image, context),
            (Some(image), None) => image.is_valid(None),
            _ => false,
        }
    }

    /// A shader that gives the numbers of the image without a change of the colour space.
    fn image_to_raw_shader(
        this: Option<&sk::Image>,
        tile_x: i32,
        tile_y: i32,
        sampling: Option<&FerroSkiaSampling>,
        local_matrix: Option<&Matrix9>,
    ) -> Option<Box<sk::Shader>> {
        let tiles = (tile_mode_from_i32(tile_x), tile_mode_from_i32(tile_y));
        let matrix = local_matrix.map(matrix_from_f32_9);
        boxed(this?.to_raw_shader(Some(tiles), sampling_of(sampling), matrix.as_ref()))
    }

    /// An image of a size, all zero.
    fn image_create(info: Option<&FerroSkiaImageInfo>) -> Option<Box<sk::Image>> {
        let mut bitmap = sk::Bitmap::new();
        if !bitmap.try_alloc_pixels_flags(&image_info_from_c(info?)) {
            return None;
        }
        image_of(bitmap)
    }

    /// An image over memory of the caller.
    fn image_from_pixels(
        pixmap: Option<&FerroSkiaImageInfo>,
        pixmap_pixels: *mut c_void,
        pixmap_row_bytes: usize,
        release: Release,
        context: *mut c_void,
    ) -> Option<Box<sk::Image>> {
        let mut bitmap = sk::Bitmap::new();
        if !install(
            &mut bitmap,
            pixmap,
            pixmap_pixels,
            pixmap_row_bytes,
            release,
            context,
        ) {
            return None;
        }
        image_of(bitmap)
    }

    /// An image over a texture, which it owns from now on.
    fn image_from_adopted_texture(
        context: Option<&mut DirectContext>,
        texture: Option<&BackendTexture>,
        origin: i32,
        color_type: i32,
        alpha: i32,
        colorspace: Option<&sk::ColorSpace>,
    ) -> Option<Box<sk::Image>> {
        let (color_type, alpha) = (color_type_from_i32(color_type), alpha_type_from_i32(alpha));
        boxed(ganesh::adopt(
            context?,
            texture?,
            origin == 1,
            color_type,
            alpha,
            colorspace.cloned(),
        ))
    }

    /// An image of a texture that stays the caller's. `release_proc` is called when nobody uses the texture any longer.
    fn image_from_texture(
        context: Option<&mut DirectContext>,
        texture: Option<&BackendTexture>,
        origin: i32,
        color_type: i32,
        alpha: i32,
        colorspace: Option<&sk::ColorSpace>,
        release_proc: TextureRelease,
        release_context: *mut c_void,
    ) -> Option<Box<sk::Image>> {
        let Some((context, texture)) = context.zip(texture) else {
            return cpp::unused(release_proc, release_context);
        };
        let (color_type, alpha) = (color_type_from_i32(color_type), alpha_type_from_i32(alpha));
        boxed(ganesh::borrow(
            context,
            texture,
            origin == 1,
            color_type,
            alpha,
            colorspace.cloned(),
            release_proc,
            release_context,
        ))
    }

    /// The same of a recorder of Graphite.
    fn image_from_graphite_texture(
        recorder: Option<&mut Recorder>,
        backend_texture: Option<&Texture>,
        color_type: i32,
        alpha_type: i32,
        color_space: Option<&sk::ColorSpace>,
        release_proc: TextureRelease,
        release_context: *mut c_void,
    ) -> Option<Box<sk::Image>> {
        let Some((recorder, texture)) = recorder.zip(backend_texture) else {
            return cpp::unused(release_proc, release_context);
        };
        boxed(graphite::image_of_texture(
            recorder,
            texture,
            color_type_from_i32(color_type),
            alpha_type_from_i32(alpha_type),
            color_space.cloned(),
            release_proc,
            release_context,
        ))
    }

    /// The image through a filter: in the memory of the GPU with a context, else in memory.
    fn image_apply_image_filter(
        this: Option<&sk::Image>,
        context: Option<&mut DirectContext>,
        filter: Option<&sk::ImageFilter>,
        subset: Option<&sk::IRect>,
        clip_bounds: Option<&sk::IRect>,
        out_subset: Option<&mut sk::IRect>,
        out_offset: Option<&mut sk::IPoint>,
    ) -> Option<Box<sk::Image>> {
        let (image, filter, subset, clip_bounds) = (this?, filter?, subset?, clip_bounds?);
        let (out_subset, out_offset) = (out_subset?, out_offset?);
        boxed(match context {
            Some(context) => ganesh::filtered(
                context,
                image,
                filter,
                subset,
                clip_bounds,
                out_subset,
                out_offset,
            ),
            None => filtered(image, filter, subset, clip_bounds, out_subset, out_offset),
        })
    }

    /// A part of the image, in the memory of the GPU where the image is.
    fn image_subset(
        this: Option<&sk::Image>,
        context: Option<&mut DirectContext>,
        subset: Option<&sk::IRect>,
    ) -> Option<Box<sk::Image>> {
        let (image, part) = (this?, subset?);
        boxed(match context {
            Some(context) => ganesh::subset(image, context, part),
            None => image.make_subset(None, part, sk::image::RequiredProperties::default()),
        })
    }

    /// The image in the memory of the GPU.
    fn image_to_texture_image(
        this: Option<&sk::Image>,
        context: Option<&mut DirectContext>,
        mipmapped: bool,
        budgeted: bool,
    ) -> Option<Box<sk::Image>> {
        boxed(ganesh::upload(this?, context?, mipmapped, budgeted))
    }

    /// A number that no other picture has.
    fn picture_unique_id(this: Option<&sk::Picture>) -> u32 {
        this.map_or(0, sk::Picture::unique_id)
    }

    // ---- colours with all their bits

    /// The colour that a paint has now; one in a colour space is changed to sRGB first.
    fn paint_set_color_f(
        this: Option<&mut sk::Paint>,
        color: Option<&sk::Color4f>,
        color_space: Option<&sk::ColorSpace>,
        result: Option<&mut sk::Color4f>,
    ) {
        if let (Some(paint), Some(color)) = (this, color) {
            paint.set_color4f(color, color_space);
            set(result, paint.color4f());
        }
    }

    /// A shader with one colour.
    fn shader_create_color(
        color: Option<&sk::Color4f>,
        colorspace: Option<&sk::ColorSpace>,
    ) -> Option<Box<sk::Shader>> {
        let color = color.filter(|color| color.as_array().iter().all(|part| part.is_finite()))?;
        let space = colorspace.cloned().unwrap_or_else(sk::ColorSpace::new_srgb);
        Some(Box::new(sk::shaders::color_in_space(color, space)))
    }

    /// A gradient along a line.
    fn shader_create_linear_gradient(
        start: Option<&sk::Point>,
        end: Option<&sk::Point>,
        colors: *const sk::Color4f,
        colors_count: usize,
        colorspace: Option<&sk::ColorSpace>,
        color_pos: *const f32,
        color_pos_count: usize,
        mode: i32,
        local_matrix: Option<&Matrix9>,
    ) -> Option<Box<sk::Shader>> {
        let (start, end) = (*start?, *end?);
        let colors = list(colors, colors_count);
        let places = list(color_pos, color_pos_count);
        gradient(
            colors,
            colorspace,
            places,
            mode,
            local_matrix,
            |gradient, matrix| {
                sk::gradient::shaders::linear_gradient((start, end), gradient, matrix)
            },
        )
    }

    /// A gradient from a point to a circle around it.
    fn shader_create_radial_gradient(
        center: Option<&sk::Point>,
        radius: f32,
        colors: *const sk::Color4f,
        colors_count: usize,
        colorspace: Option<&sk::ColorSpace>,
        color_pos: *const f32,
        color_pos_count: usize,
        mode: i32,
        local_matrix: Option<&Matrix9>,
    ) -> Option<Box<sk::Shader>> {
        let center = *center?;
        let colors = list(colors, colors_count);
        let places = list(color_pos, color_pos_count);
        gradient(
            colors,
            colorspace,
            places,
            mode,
            local_matrix,
            |gradient, matrix| {
                sk::gradient::shaders::radial_gradient((center, radius), gradient, matrix)
            },
        )
    }

    /// A gradient around a point.
    fn shader_create_sweep_gradient(
        center: Option<&sk::Point>,
        colors: *const sk::Color4f,
        colors_count: usize,
        colorspace: Option<&sk::ColorSpace>,
        color_pos: *const f32,
        color_pos_count: usize,
        tile_mode: i32,
        start_angle: f32,
        end_angle: f32,
        local_matrix: Option<&Matrix9>,
    ) -> Option<Box<sk::Shader>> {
        let center = *center?;
        let colors = list(colors, colors_count);
        let places = list(color_pos, color_pos_count);
        gradient(
            colors,
            colorspace,
            places,
            tile_mode,
            local_matrix,
            |gradient, matrix| {
                sk::gradient::shaders::sweep_gradient(
                    center,
                    (start_angle, end_angle),
                    gradient,
                    matrix,
                )
            },
        )
    }

    /// A gradient between two circles.
    fn shader_create_two_point_conical_gradient(
        start: Option<&sk::Point>,
        start_radius: f32,
        end: Option<&sk::Point>,
        end_radius: f32,
        colors: *const sk::Color4f,
        colors_count: usize,
        colorspace: Option<&sk::ColorSpace>,
        color_pos: *const f32,
        color_pos_count: usize,
        mode: i32,
        local_matrix: Option<&Matrix9>,
    ) -> Option<Box<sk::Shader>> {
        let circles = ((*start?, start_radius), (*end?, end_radius));
        let colors = list(colors, colors_count);
        let places = list(color_pos, color_pos_count);
        gradient(
            colors,
            colorspace,
            places,
            mode,
            local_matrix,
            |gradient, matrix| {
                sk::gradient::shaders::two_point_conical_gradient(
                    circles.0, circles.1, gradient, matrix,
                )
            },
        )
    }

    // ---- image filters and mask filters

    /// Mixes two images with a blender.
    fn image_filter_create_blend_mode(
        blender: Option<&sk::Blender>,
        background: Option<&sk::ImageFilter>,
        foreground: Option<&sk::ImageFilter>,
        crop_rect: Option<&sk::Rect>,
    ) -> Option<Box<sk::ImageFilter>> {
        let (background, foreground) = (background.cloned(), foreground.cloned());
        boxed(sk::image_filters::blend(
            blender?.clone(),
            background,
            foreground,
            crop(crop_rect),
        ))
    }

    /// Light from far away on a surface without a shine.
    fn image_filter_create_distant_lit_diffuse(
        direction: Option<&sk::Point3>,
        light_color: u32,
        surface_scale: f32,
        kd: f32,
        input: Option<&sk::ImageFilter>,
        crop_rect: Option<&sk::Rect>,
    ) -> Option<Box<sk::ImageFilter>> {
        let (color, input) = (sk::Color::new(light_color), input.cloned());
        boxed(sk::image_filters::distant_lit_diffuse(
            *direction?,
            color,
            surface_scale,
            kd,
            input,
            crop(crop_rect),
        ))
    }

    /// Light from a point on a surface without a shine.
    fn image_filter_create_point_lit_diffuse(
        location: Option<&sk::Point3>,
        light_color: u32,
        surface_scale: f32,
        kd: f32,
        input: Option<&sk::ImageFilter>,
        crop_rect: Option<&sk::Rect>,
    ) -> Option<Box<sk::ImageFilter>> {
        let (color, input) = (sk::Color::new(light_color), input.cloned());
        boxed(sk::image_filters::point_lit_diffuse(
            *location?,
            color,
            surface_scale,
            kd,
            input,
            crop(crop_rect),
        ))
    }

    /// A cone of light on a surface without a shine.
    fn image_filter_create_spot_lit_diffuse(
        location: Option<&sk::Point3>,
        target: Option<&sk::Point3>,
        specular_exponent: f32,
        cutoff_angle: f32,
        light_color: u32,
        surface_scale: f32,
        kd: f32,
        input: Option<&sk::ImageFilter>,
        crop_rect: Option<&sk::Rect>,
    ) -> Option<Box<sk::ImageFilter>> {
        boxed(sk::image_filters::spot_lit_diffuse(
            *location?,
            *target?,
            specular_exponent,
            cutoff_angle,
            sk::Color::new(light_color),
            surface_scale,
            kd,
            input.cloned(),
            crop(crop_rect),
        ))
    }

    /// Light from far away on a surface with a shine.
    fn image_filter_create_distant_lit_specular(
        direction: Option<&sk::Point3>,
        light_color: u32,
        surface_scale: f32,
        ks: f32,
        shininess: f32,
        input: Option<&sk::ImageFilter>,
        crop_rect: Option<&sk::Rect>,
    ) -> Option<Box<sk::ImageFilter>> {
        boxed(sk::image_filters::distant_lit_specular(
            *direction?,
            sk::Color::new(light_color),
            surface_scale,
            ks,
            shininess,
            input.cloned(),
            crop(crop_rect),
        ))
    }

    /// Light from a point on a surface with a shine.
    fn image_filter_create_point_lit_specular(
        location: Option<&sk::Point3>,
        light_color: u32,
        surface_scale: f32,
        ks: f32,
        shininess: f32,
        input: Option<&sk::ImageFilter>,
        crop_rect: Option<&sk::Rect>,
    ) -> Option<Box<sk::ImageFilter>> {
        boxed(sk::image_filters::point_lit_specular(
            *location?,
            sk::Color::new(light_color),
            surface_scale,
            ks,
            shininess,
            input.cloned(),
            crop(crop_rect),
        ))
    }

    /// A cone of light on a surface with a shine.
    fn image_filter_create_spot_lit_specular(
        location: Option<&sk::Point3>,
        target: Option<&sk::Point3>,
        specular_exponent: f32,
        cutoff_angle: f32,
        light_color: u32,
        surface_scale: f32,
        ks: f32,
        shininess: f32,
        input: Option<&sk::ImageFilter>,
        crop_rect: Option<&sk::Rect>,
    ) -> Option<Box<sk::ImageFilter>> {
        boxed(sk::image_filters::spot_lit_specular(
            *location?,
            *target?,
            specular_exponent,
            cutoff_angle,
            sk::Color::new(light_color),
            surface_scale,
            ks,
            shininess,
            input.cloned(),
            crop(crop_rect),
        ))
    }

    /// A lens that makes what is under it larger.
    fn image_filter_create_magnifier(
        lens_bounds: Option<&sk::Rect>,
        zoom_amount: f32,
        inset: f32,
        sampling: Option<&FerroSkiaSampling>,
        input: Option<&sk::ImageFilter>,
        crop_rect: Option<&sk::Rect>,
    ) -> Option<Box<sk::ImageFilter>> {
        let (sampling, input) = (sampling_of(sampling), input.cloned());
        boxed(sk::image_filters::magnifier(
            lens_bounds?,
            zoom_amount,
            inset,
            sampling,
            input,
            crop(crop_rect),
        ))
    }

    /// Moves, turns and scales an image.
    fn image_filter_create_matrix(
        matrix: Option<&Matrix9>,
        sampling: Option<&FerroSkiaSampling>,
        input: Option<&sk::ImageFilter>,
    ) -> Option<Box<sk::ImageFilter>> {
        let matrix = matrix_from_f32_9(matrix?);
        boxed(sk::image_filters::matrix_transform(
            &matrix,
            sampling_of(sampling),
            input.cloned(),
        ))
    }

    /// Draws images over one another.
    fn image_filter_create_merge(
        filters: *const Option<&sk::ImageFilter>,
        filters_count: usize,
        crop_rect: Option<&sk::Rect>,
    ) -> Option<Box<sk::ImageFilter>> {
        let filters: Vec<Option<sk::ImageFilter>> = list(filters, filters_count)
            .iter()
            .map(|filter| filter.cloned())
            .collect();
        boxed(sk::image_filters::merge(filters, crop(crop_rect)))
    }

    /// Keeps the opacity between two bounds.
    fn mask_filter_create_clip(min: u8, max: u8) -> Option<Box<sk::MaskFilter>> {
        Some(Box::new(sk::MaskFilter::clip(min, max)))
    }

    /// Bends the opacity.
    fn mask_filter_create_gamma(gamma: f32) -> Option<Box<sk::MaskFilter>> {
        Some(Box::new(sk::MaskFilter::gamma(gamma)))
    }

    /// Looks the opacity up in a table.
    fn mask_filter_create_table(
        table: *const u8,
        table_count: usize,
    ) -> Option<Box<sk::MaskFilter>> {
        let table: &[u8; 256] = list(table, table_count).try_into().ok()?;
        Some(Box::new(sk::MaskFilter::table(table)))
    }

    // ---- paints and paths

    /// The outline of what a paint draws of a path; false when it is a line without a width.
    fn paint_get_fill_path(
        this: Option<&sk::Paint>,
        src: Option<&sk::Path>,
        dst: Option<&mut sk::Path>,
        cull_rect: Option<&sk::Rect>,
        matrix: Option<&Matrix9>,
    ) -> bool {
        let (Some(paint), Some(src), Some(dst)) = (this, src, dst) else {
            return false;
        };
        let mut path = sk::PathBuilder::new();
        let filled = sk::path_utils::fill_path_with_paint(
            src,
            paint,
            &mut path,
            cull_rect,
            matrix.map(matrix_from_f32_9),
        );
        *dst = path.detach();
        filled
    }

    /// Whether the path is one line.
    fn path_is_line(this: Option<&sk::Path>) -> bool {
        this.is_some_and(|path| path.is_line().is_some())
    }

    /// The ends of the line.
    fn path_get_line(this: Option<&sk::Path>, line: *mut sk::Point, line_capacity: usize) -> i32 {
        match this.and_then(sk::Path::is_line) {
            Some((from, to)) => give(&[from, to], line, line_capacity),
            None => -1,
        }
    }

    /// Whether the path is one round rectangle.
    fn path_is_round_rect(this: Option<&sk::Path>) -> bool {
        this.is_some_and(|path| path.is_rrect().is_some())
    }

    /// The round rectangle.
    fn path_get_round_rect(this: Option<&sk::Path>, value: Option<&mut RoundRect>) -> bool {
        let found = this.and_then(sk::Path::is_rrect);
        if let (Some(place), Some(found)) = (value, &found) {
            *place = round_rect_values(found);
        }
        found.is_some()
    }

    /// The rectangle that the path is, whether it is closed, and its direction.
    fn path_get_rect(
        this: Option<&sk::Path>,
        is_closed: Option<&mut bool>,
        direction: Option<&mut i32>,
        value: Option<&mut sk::Rect>,
    ) -> bool {
        let Some((rect, closed, way)) = this.and_then(sk::Path::is_rect) else {
            return false;
        };
        set(is_closed, closed);
        set(direction, i32::from(way == sk::PathDirection::CCW));
        set(value, rect);
        true
    }

    /// Adds a rectangle that begins at one of its corners, 0 to 3, clockwise from the upper left one.
    fn path_add_rect(
        this: Option<&mut sk::Path>,
        rect: Option<&sk::Rect>,
        direction: i32,
        start_index: u32,
    ) {
        if let Some((path, rect)) = this.zip(rect) {
            let mut builder = sk::PathBuilder::new_path(path);
            builder.add_rect(rect, path_direction(direction), start_index as usize & 3);
            *path = builder.detach();
        }
    }

    /// Adds the contours of a path from their end to their beginning.
    fn path_add_path_reverse(this: Option<&mut sk::Path>, other: Option<&sk::Path>) {
        if let Some((path, other)) = this.zip(other) {
            let mut builder = sk::PathBuilder::new_path(path);
            reverse_add_path(
                PointerWrapper::inner_mut(&mut builder),
                RefWrapper::inner(other),
            );
            *path = builder.detach();
        }
    }

    /// Adds a rounded rectangle that begins at one of the eight points where a corner begins or ends.
    fn path_add_round_rect(
        this: Option<&mut sk::Path>,
        rect: Option<&RoundRect>,
        direction: i32,
        start_index: u32,
    ) {
        if let Some((path, rect)) = this.zip(rect) {
            let mut builder = sk::PathBuilder::new_path(path);
            let start = start_index as usize & 7;
            builder.add_rrect(round_rect(rect), path_direction(direction), start);
            *path = builder.detach();
        }
    }

    /// The kinds of the segments, one bit for each.
    fn path_segment_masks(this: Option<&sk::Path>) -> i32 {
        this.map_or(0, |path| path.segment_masks().bits() as i32)
    }

    /// Whether the path is convex (1) or not (2).
    fn path_convexity(this: Option<&sk::Path>) -> i32 {
        this.map_or(0, |path| if path.is_convex() { 1 } else { 2 })
    }

    /// The quadratic curves for a conic one; the answer is how many.
    fn path_convert_conic_to_quads(
        p0: Option<&sk::Point>,
        p1: Option<&sk::Point>,
        p2: Option<&sk::Point>,
        w: f32,
        pts: *mut sk::Point,
        pts_capacity: usize,
        pow2: i32,
    ) -> i32 {
        let (Some(p0), Some(p1), Some(p2), Ok(pow2 @ 0..=16)) = (p0, p1, p2, usize::try_from(pow2))
        else {
            return -1;
        };
        let mut points = vec![sk::Point::default(); 1 + 2 * (1 << pow2)];
        let Some(count) = sk::Path::convert_conic_to_quads(*p0, *p1, *p2, w, &mut points, pow2)
        else {
            return -1;
        };
        points.truncate(1 + 2 * count);
        give(&points, pts, pts_capacity);
        i32::try_from(count).unwrap_or(-1)
    }

    /// Reads the path verb by verb.
    fn path_create_iterator(
        this: Option<&sk::Path>,
        force_close: bool,
    ) -> Option<Box<PathIterator>> {
        let path = Box::new(this?.clone());
        let iterator = sk::path::Iter::new(&*std::ptr::from_ref(&*path), force_close);
        Some(Box::new(PathIterator {
            iterator,
            _path: path,
        }))
    }

    /// Reads the verbs of the path as they are stored.
    fn path_create_raw_iterator(this: Option<&sk::Path>) -> Option<Box<PathRawIterator>> {
        let path = Box::new(this?.clone());
        let iterator = sk::path::RawIter::new(&*std::ptr::from_ref(&*path));
        Some(Box::new(PathRawIterator {
            iterator,
            _path: path,
        }))
    }

    /// Lets go of the iterator.
    fn path_iterator_destroy(this: Option<Box<PathIterator>>) {
        drop(this);
    }

    /// The next verb and its points.
    fn path_iterator_next(
        this: Option<&mut PathIterator>,
        points: *mut sk::Point,
        points_capacity: usize,
    ) -> i32 {
        match this.and_then(|path| path.iterator.next()) {
            Some((verb, found)) => {
                give(&found, points, points_capacity);
                verb as i32
            }
            None => sk::path::Verb::Done as i32,
        }
    }

    /// The weight of the conic curve that came last.
    fn path_iterator_conic_weight(this: Option<&PathIterator>) -> f32 {
        this.and_then(|path| path.iterator.conic_weight())
            .unwrap_or(0.0)
    }

    /// Whether the line that came last closes a contour.
    fn path_iterator_is_close_line(this: Option<&PathIterator>) -> bool {
        this.is_some_and(|path| path.iterator.is_close_line())
    }

    /// Whether the contour that is read is closed.
    fn path_iterator_is_close_contour(this: Option<&PathIterator>) -> bool {
        this.is_some_and(|path| path.iterator.is_closed_contour())
    }

    /// Lets go of the iterator.
    fn path_raw_iterator_destroy(this: Option<Box<PathRawIterator>>) {
        drop(this);
    }

    /// The next verb and its points.
    fn path_raw_iterator_next(
        this: Option<&mut PathRawIterator>,
        points: *mut sk::Point,
        points_capacity: usize,
    ) -> i32 {
        match this.and_then(|path| path.iterator.next()) {
            Some((verb, found)) => {
                give(&found, points, points_capacity);
                verb as i32
            }
            None => sk::path::Verb::Done as i32,
        }
    }

    /// The verb that comes next.
    fn path_raw_iterator_peek(this: Option<&PathRawIterator>) -> i32 {
        this.map_or(sk::path::Verb::Done, |path| path.iterator.peek()) as i32
    }

    /// The weight of the conic curve that came last.
    fn path_raw_iterator_conic_weight(this: Option<&PathRawIterator>) -> f32 {
        this.map_or(0.0, |path| path.iterator.conic_weight())
    }

    /// Joins many paths at once.
    fn path_op_builder_new() -> Option<Box<sk::OpBuilder>> {
        Some(Box::default())
    }

    /// Lets go of the paths.
    fn path_op_builder_destroy(this: Option<Box<sk::OpBuilder>>) {
        drop(this);
    }

    /// One more path, and what is done with it.
    fn path_op_builder_add(this: Option<&mut sk::OpBuilder>, path: Option<&sk::Path>, op: i32) {
        if let (Some(builder), Some(path)) = (this, path) {
            builder.add(path, path_op_from_i32(op));
        }
    }

    /// The path of all of them.
    fn path_op_builder_resolve(
        this: Option<&mut sk::OpBuilder>,
        result: Option<&mut sk::Path>,
    ) -> bool {
        match this
            .zip(result)
            .and_then(|(builder, result)| Some((builder.resolve()?, result)))
        {
            Some((path, result)) => {
                *result = path;
                true
            }
            None => false,
        }
    }

    // ---- pixmaps

    /// Whether every picture element is opaque.
    fn pixmap_compute_is_opaque(
        this_info: Option<&FerroSkiaImageInfo>,
        this_pixels: *mut c_void,
        this_row_bytes: usize,
    ) -> bool {
        pixmap(this_info, this_pixels, this_row_bytes)
            .is_some_and(|pixmap| pixmap.compute_is_opaque())
    }

    /// Fills a part, or all, with a colour.
    fn pixmap_erase(
        this_info: Option<&FerroSkiaImageInfo>,
        this_pixels: *mut c_void,
        this_row_bytes: usize,
        color: u32,
        subset: Option<&sk::IRect>,
    ) -> bool {
        pixmap(this_info, this_pixels, this_row_bytes)
            .is_some_and(|mut pixmap| pixmap.erase(sk::Color::new(color), subset))
    }

    /// The same with a colour of four floating point numbers.
    fn pixmap_erase_f(
        this_info: Option<&FerroSkiaImageInfo>,
        this_pixels: *mut c_void,
        this_row_bytes: usize,
        color: Option<&sk::Color4f>,
        subset: Option<&sk::IRect>,
    ) -> bool {
        let Some(color) = color else { return false };
        pixmap(this_info, this_pixels, this_row_bytes)
            .is_some_and(|mut pixmap| pixmap.erase_4f(color, subset))
    }

    /// The colour of a picture element, not multiplied by its opacity.
    fn pixmap_get_pixel_color(
        this_info: Option<&FerroSkiaImageInfo>,
        this_pixels: *mut c_void,
        this_row_bytes: usize,
        x: i32,
        y: i32,
    ) -> u32 {
        element(this_info, this_pixels, this_row_bytes, x, y).map_or(0, |(pixmap, place)| {
            let color = pixmap.get_color(place);
            u32::from_be_bytes([color.a(), color.r(), color.g(), color.b()])
        })
    }

    /// The colour of a picture element with all that its format has, not multiplied by its opacity.
    fn pixmap_get_pixel_color_f(
        this_info: Option<&FerroSkiaImageInfo>,
        this_pixels: *mut c_void,
        this_row_bytes: usize,
        x: i32,
        y: i32,
        color: Option<&mut sk::Color4f>,
    ) {
        let found = element(this_info, this_pixels, this_row_bytes, x, y);
        set(
            color,
            found.map_or(sk::Color4f::new(0.0, 0.0, 0.0, 0.0), |(pixmap, place)| {
                pixmap.get_color_4f(place)
            }),
        );
    }

    /// The opacity of a picture element.
    fn pixmap_get_pixel_alpha(
        this_info: Option<&FerroSkiaImageInfo>,
        this_pixels: *mut c_void,
        this_row_bytes: usize,
        x: i32,
        y: i32,
    ) -> f32 {
        element(this_info, this_pixels, this_row_bytes, x, y)
            .map_or(0.0, |(pixmap, place)| pixmap.get_alpha_f(place))
    }

    /// A file in the PNG format.
    fn pixmap_encode_png(
        this_info: Option<&FerroSkiaImageInfo>,
        this_pixels: *mut c_void,
        this_row_bytes: usize,
        filter_flags: i32,
        z_lib_level: i32,
    ) -> Option<Box<sk::Data>> {
        let mut options = sk::png_encoder::Options::default();
        options.filter_flags = sk::png_encoder::FilterFlag::from_bits_truncate(filter_flags as _);
        options.z_lib_level = z_lib_level;
        boxed(sk::png_encoder::encode_pixmap(
            &pixmap(this_info, this_pixels, this_row_bytes)?,
            &options,
        ))
    }

    /// A file in the JPEG format.
    fn pixmap_encode_jpeg(
        this_info: Option<&FerroSkiaImageInfo>,
        this_pixels: *mut c_void,
        this_row_bytes: usize,
        quality: i32,
        downsample: i32,
        alpha_option: i32,
    ) -> Option<Box<sk::Data>> {
        use sk::jpeg_encoder::{AlphaOption, Downsample, Options};
        let options = Options {
            quality: quality.clamp(0, 100) as u32,
            downsample: match downsample {
                1 => Downsample::Horizontal,
                2 => Downsample::No,
                _ => Downsample::BothDirections,
            },
            alpha_option: if alpha_option == 1 {
                AlphaOption::BlendOnBlack
            } else {
                AlphaOption::Ignore
            },
            ..Default::default()
        };
        boxed(sk::jpeg_encoder::encode_pixmap(
            &pixmap(this_info, this_pixels, this_row_bytes)?,
            &options,
        ))
    }

    /// A file in the WebP format.
    fn pixmap_encode_webp(
        this_info: Option<&FerroSkiaImageInfo>,
        this_pixels: *mut c_void,
        this_row_bytes: usize,
        compression: i32,
        quality: f32,
    ) -> Option<Box<sk::Data>> {
        let quality = if compression == 1 {
            100
        } else {
            (quality as i32).clamp(0, 99)
        };
        boxed(encode_pixmap_to_data(
            &pixmap(this_info, this_pixels, this_row_bytes)?,
            6,
            quality,
        ))
    }

    // ---- rectangles

    /// The largest rectangle of a shape inside of this one.
    fn rect_aspect_fit(
        this: Option<&sk::Rect>,
        size: Option<&sk::Size>,
        value: Option<&mut sk::Rect>,
    ) {
        if let (Some(rect), Some(size)) = (this, size) {
            set(value, aspect(rect, size, true));
        }
    }

    /// The smallest rectangle of a shape around this one.
    fn rect_aspect_fill(
        this: Option<&sk::Rect>,
        size: Option<&sk::Size>,
        value: Option<&mut sk::Rect>,
    ) {
        if let (Some(rect), Some(size)) = (this, size) {
            set(value, aspect(rect, size, false));
        }
    }

    /// The largest rectangle of a shape inside of this one, in whole numbers.
    fn rect_i_aspect_fit(
        this: Option<&sk::IRect>,
        size: Option<&sk::ISize>,
        value: Option<&mut sk::IRect>,
    ) {
        if let (Some(rect), Some(size)) = (this, size) {
            set(value, aspect_i(rect, size, true));
        }
    }

    /// The smallest rectangle of a shape around this one, in whole numbers.
    fn rect_i_aspect_fill(
        this: Option<&sk::IRect>,
        size: Option<&sk::ISize>,
        value: Option<&mut sk::IRect>,
    ) {
        if let (Some(rect), Some(size)) = (this, size) {
            set(value, aspect_i(rect, size, false));
        }
    }

    /// The shape of a round rectangle: empty, rectangle, oval, simple, nine patch, complex.
    fn round_rect_type(this: Option<&RoundRect>) -> i32 {
        this.map_or(0, |value| round_rect(value).get_type() as i32)
    }

    /// Whether every corner is a part of a circle, within a tolerance.
    fn round_rect_check_all_corners_circular(this: Option<&RoundRect>, tolerance: f32) -> bool {
        this.is_some_and(|value| {
            round_rect(value)
                .radii_ref()
                .iter()
                .all(|radius| (radius.x - radius.y).abs() <= tolerance)
        })
    }

    /// Whether a rectangle is inside.
    fn round_rect_contains(this: Option<&RoundRect>, rect: Option<&sk::Rect>) -> bool {
        this.zip(rect)
            .is_some_and(|(value, rect)| round_rect(value).contains(rect))
    }

    /// One radius for every side.
    fn round_rect_set_nine_patch(
        this: Option<&mut RoundRect>,
        rect: Option<&sk::Rect>,
        left_radius: f32,
        top_radius: f32,
        right_radius: f32,
        bottom_radius: f32,
    ) {
        if let (Some(value), Some(rect)) = (this, rect) {
            let mut made = sk::RRect::default();
            made.set_nine_patch(rect, left_radius, top_radius, right_radius, bottom_radius);
            *value = round_rect_values(&made);
        }
    }

    /// Moves and scales the round rectangle; false for a matrix that turns it.
    fn round_rect_try_transform(
        this: Option<&RoundRect>,
        matrix: Option<&Matrix9>,
        transformed: Option<&mut RoundRect>,
    ) -> bool {
        let made = this
            .zip(matrix)
            .and_then(|(value, matrix)| round_rect(value).transform(&matrix_from_f32_9(matrix)));
        if let (Some(place), Some(made)) = (transformed, &made) {
            *place = round_rect_values(made);
        }
        made.is_some()
    }

    // ---- regions

    /// Whether the region is more than one rectangle.
    fn region_is_complex(this: Option<&sk::Region>) -> bool {
        this.is_some_and(sk::Region::is_complex)
    }

    /// Whether the region is one rectangle.
    fn region_is_rect(this: Option<&sk::Region>) -> bool {
        this.is_some_and(sk::Region::is_rect)
    }

    /// Whether another region is inside.
    fn region_contains_region(this: Option<&sk::Region>, src: Option<&sk::Region>) -> bool {
        this.zip(src)
            .is_some_and(|(region, other)| region.contains_region(other))
    }

    /// Whether a rectangle is inside.
    fn region_contains_rect(this: Option<&sk::Region>, rect: Option<&sk::IRect>) -> bool {
        this.zip(rect)
            .is_some_and(|(region, rect)| region.contains_rect(rect))
    }

    /// Whether two regions have a part in common.
    fn region_intersects_region(this: Option<&sk::Region>, region: Option<&sk::Region>) -> bool {
        this.zip(region)
            .is_some_and(|(region, other)| region.intersects_region(other))
    }

    /// Whether the region and a rectangle have a part in common.
    fn region_intersects_rect(this: Option<&sk::Region>, rect: Option<&sk::IRect>) -> bool {
        this.zip(rect)
            .is_some_and(|(region, rect)| region.intersects_rect(rect))
    }

    /// Whether a rectangle is inside of a region that is one rectangle.
    fn region_quick_contains(this: Option<&sk::Region>, rect: Option<&sk::IRect>) -> bool {
        this.zip(rect)
            .is_some_and(|(region, rect)| region.quick_contains(rect))
    }

    /// Whether the bounds have nothing in common with a rectangle.
    fn region_quick_reject_rect(this: Option<&sk::Region>, rect: Option<&sk::IRect>) -> bool {
        this.zip(rect)
            .is_none_or(|(region, rect)| region.quick_reject_rect(rect))
    }

    /// Whether the bounds have nothing in common with those of another region.
    fn region_quick_reject_region(this: Option<&sk::Region>, region: Option<&sk::Region>) -> bool {
        this.zip(region)
            .is_none_or(|(region, other)| region.quick_reject_region(other))
    }

    /// The region of many rectangles.
    fn region_set_rects(
        this: Option<&mut sk::Region>,
        rects: *const sk::IRect,
        rects_count: usize,
    ) -> bool {
        this.is_some_and(|region| region.set_rects(list(rects, rects_count)))
    }

    /// Moves the region.
    fn region_translate(this: Option<&mut sk::Region>, x: i32, y: i32) {
        if let Some(region) = this {
            region.translate((x, y));
        }
    }

    /// The outline of the region.
    fn region_get_boundary_path(this: Option<&sk::Region>) -> Option<Box<sk::Path>> {
        boxed(this?.boundary_path())
    }

    /// Goes over the rectangles of the region.
    fn region_create_rect_iterator(this: Option<&sk::Region>) -> Option<Box<RegionRectIterator>> {
        let region = Box::new(this?.clone());
        let iterator = sk::region::Iterator::new(&*std::ptr::from_ref(&*region));
        Some(Box::new(RegionRectIterator {
            iterator,
            _region: region,
        }))
    }

    /// Goes over the rectangles inside of a rectangle.
    fn region_create_clip_iterator(
        this: Option<&sk::Region>,
        clip: Option<&sk::IRect>,
    ) -> Option<Box<RegionClipIterator>> {
        let region = Box::new(this?.clone());
        let iterator = sk::region::Cliperator::new(&*std::ptr::from_ref(&*region), clip?);
        Some(Box::new(RegionClipIterator {
            iterator,
            _region: region,
        }))
    }

    /// Goes over the parts of a line.
    fn region_create_span_iterator(
        this: Option<&sk::Region>,
        y: i32,
        left: i32,
        right: i32,
    ) -> Option<Box<RegionSpanIterator>> {
        let region = Box::new(this?.clone());
        let iterator = sk::region::Spanerator::new(&*std::ptr::from_ref(&*region), y, left, right);
        Some(Box::new(RegionSpanIterator {
            iterator,
            _region: region,
        }))
    }

    /// Lets go of the iterator.
    fn region_rect_iterator_destroy(this: Option<Box<RegionRectIterator>>) {
        drop(this);
    }

    /// The next rectangle.
    fn region_rect_iterator_next(
        this: Option<&mut RegionRectIterator>,
        rect: Option<&mut sk::IRect>,
    ) -> bool {
        let next = this.and_then(|region| std::iter::Iterator::next(&mut region.iterator));
        set(rect, next.unwrap_or_default());
        next.is_some()
    }

    /// Lets go of the iterator.
    fn region_clip_iterator_destroy(this: Option<Box<RegionClipIterator>>) {
        drop(this);
    }

    /// The next rectangle.
    fn region_clip_iterator_next(
        this: Option<&mut RegionClipIterator>,
        rect: Option<&mut sk::IRect>,
    ) -> bool {
        let next = this.and_then(|region| std::iter::Iterator::next(&mut region.iterator));
        set(rect, next.unwrap_or_default());
        next.is_some()
    }

    /// Lets go of the iterator.
    fn region_span_iterator_destroy(this: Option<Box<RegionSpanIterator>>) {
        drop(this);
    }

    /// The next part of the line.
    fn region_span_iterator_next(
        this: Option<&mut RegionSpanIterator>,
        left: Option<&mut i32>,
        right: Option<&mut i32>,
    ) -> bool {
        let next = this.and_then(|region| region.iterator.next());
        let (from, to) = next.unwrap_or_default();
        set(left, from);
        set(right, to);
        next.is_some()
    }

    // ---- surfaces

    /// A surface with properties, in memory of its own or of the caller.
    fn surface_create(
        info: Option<&FerroSkiaImageInfo>,
        info_pixels: *mut c_void,
        info_row_bytes: usize,
        flags: u32,
        pixel_geometry: i32,
    ) -> Option<Box<sk::Surface>> {
        let info = image_info_from_c(info?);
        let props = surface_props(flags, pixel_geometry);
        if info_pixels.is_null() {
            let row_bytes = (info_row_bytes != 0).then_some(info_row_bytes);
            return boxed(sk::surfaces::raster(&info, row_bytes, Some(&props)));
        }
        let size = checked_pixel_bytes(&info, info_row_bytes)?;
        let pixels = std::slice::from_raw_parts_mut(info_pixels.cast::<u8>(), size);
        sk::surfaces::wrap_pixels(&info, pixels, info_row_bytes, Some(&props))
            .map(|surface| Box::new(surface.release()))
    }

    /// Hands what was drawn into the surface to the API of the GPU, and the API to the GPU. A surface in memory has
    /// nothing to hand over.
    fn surface_flush(this: Option<&mut sk::Surface>, submit: bool, synchronous: bool) {
        if let Some(surface) = this {
            ganesh::flush_surface(surface, submit, synchronous);
        }
    }

    /// A surface in memory of the GPU, with properties.
    fn surface_create_budgeted(
        context: Option<&mut DirectContext>,
        budgeted: bool,
        info: Option<&FerroSkiaImageInfo>,
        sample_count: i32,
        origin: i32,
        mipmapped: bool,
        flags: u32,
        pixel_geometry: i32,
    ) -> Option<Box<sk::Surface>> {
        boxed(ganesh::surface(
            context?,
            budgeted,
            &image_info_from_c(info?),
            samples_of(sample_count),
            origin == 1,
            mipmapped,
            &surface_props(flags, pixel_geometry),
        ))
    }

    /// A surface over a render target of the caller, with properties.
    fn surface_create_target(
        context: Option<&mut DirectContext>,
        target: Option<&BackendRenderTarget>,
        origin: i32,
        color_type: i32,
        color_space: Option<&sk::ColorSpace>,
        flags: u32,
        pixel_geometry: i32,
    ) -> Option<Box<sk::Surface>> {
        boxed(ganesh::surface_of_target(
            context?,
            target?,
            origin == 1,
            color_type_from_i32(color_type),
            color_space.cloned(),
            &surface_props(flags, pixel_geometry),
        ))
    }

    /// A surface over a texture of the caller, with properties.
    fn surface_create_texture(
        context: Option<&mut DirectContext>,
        texture: Option<&BackendTexture>,
        origin: i32,
        sample_count: i32,
        color_type: i32,
        color_space: Option<&sk::ColorSpace>,
        flags: u32,
        pixel_geometry: i32,
    ) -> Option<Box<sk::Surface>> {
        boxed(ganesh::surface_of_texture(
            context?,
            texture?,
            origin == 1,
            samples_of(sample_count),
            color_type_from_i32(color_type),
            color_space.cloned(),
            &surface_props(flags, pixel_geometry),
        ))
    }

    /// A surface of a recorder of Graphite, with properties.
    fn surface_create_graphite(
        recorder: Option<&mut Recorder>,
        info: Option<&FerroSkiaImageInfo>,
        mipmapped: bool,
        flags: u32,
        pixel_geometry: i32,
    ) -> Option<Box<sk::Surface>> {
        boxed(graphite::surface(
            recorder?,
            &image_info_from_c(info?),
            mipmapped,
            &surface_props(flags, pixel_geometry),
        ))
    }

    /// A surface of a recorder of Graphite over a texture of the caller, with properties.
    fn surface_create_graphite_texture(
        recorder: Option<&mut Recorder>,
        texture: Option<&Texture>,
        color_type: i32,
        color_space: Option<&sk::ColorSpace>,
        flags: u32,
        pixel_geometry: i32,
        release: TextureRelease,
        release_context: *mut c_void,
    ) -> Option<Box<sk::Surface>> {
        let Some((recorder, texture)) = recorder.zip(texture) else {
            return cpp::unused(release, release_context);
        };
        boxed(graphite::surface_of_texture(
            recorder,
            texture,
            color_type_from_i32(color_type),
            color_space.cloned(),
            &surface_props(flags, pixel_geometry),
            release,
            release_context,
        ))
    }

    // ---- the contexts of Graphite

    /// A context over a device of Vulkan.
    fn graphite_context_create_vulkan(
        backend_context: Option<&VulkanDevice>,
        options: Option<&FerroSkiaGraphiteContextOptions>,
    ) -> Option<Box<GraphiteContext>> {
        boxed(vulkan::graphite_context(backend_context?, options))
    }

    /// The longest side of a texture of the device.
    fn graphite_context_max_texture_size(this: Option<&GraphiteContext>) -> i32 {
        this.map_or(0, graphite::max_texture_size)
    }

    /// Whether the context can draw into protected memory.
    fn graphite_context_supports_protected_content(this: Option<&GraphiteContext>) -> bool {
        this.is_some_and(graphite::supports_protected_content)
    }

    /// The bytes of the budget that are in use.
    fn graphite_context_current_budgeted_bytes(this: Option<&GraphiteContext>) -> i64 {
        this.map_or(0, graphite::current_budgeted_bytes) as i64
    }

    /// The budget for what the context keeps on the GPU, in bytes.
    fn graphite_context_max_budgeted_bytes(this: Option<&GraphiteContext>) -> i64 {
        this.map_or(0, graphite::max_budgeted_bytes) as i64
    }

    /// Sets the budget; the context gives back what is over it.
    fn graphite_context_set_max_budgeted_bytes(this: Option<&mut GraphiteContext>, bytes: i64) {
        if let Some(context) = this {
            graphite::set_max_budgeted_bytes(context, bytes.max(0) as usize);
        }
    }

    /// Gives back what the context keeps on the GPU and does not use now.
    fn graphite_context_free_gpu_resources(this: Option<&mut GraphiteContext>) {
        if let Some(context) = this {
            graphite::free_resources(context);
        }
    }

    /// The longest side of a texture of the device.
    fn graphite_recorder_max_texture_size(this: Option<&Recorder>) -> i32 {
        this.map_or(0, graphite::max_texture_size_of_recorder)
    }

    /// The texture of an image on the recorder, with mipmaps where they are asked for.
    fn graphite_recorder_texture_of_image(
        this: Option<&mut Recorder>,
        image: Option<&sk::Image>,
        mipmapped: bool,
    ) -> Option<Box<sk::Image>> {
        boxed(graphite::texture_of(this?, image?, mipmapped))
    }

    /// Deletes a texture that the recorder made.
    fn graphite_recorder_delete_backend_texture(
        this: Option<&mut Recorder>,
        backend_texture: Option<&Texture>,
    ) {
        if let (Some(recorder), Some(texture)) = (this, backend_texture) {
            graphite::delete_texture(recorder, texture);
        }
    }

    // ---- text blobs

    /// A number that no other text blob has.
    fn text_blob_unique_id(this: Option<&sk::TextBlob>) -> u32 {
        this.map_or(0, sk::TextBlob::unique_id)
    }

    /// How many numbers describe the parts of a band that the text covers.
    fn text_blob_count_intercepts(
        this: Option<&sk::TextBlob>,
        upper_bounds: f32,
        lower_bounds: f32,
        paint: Option<&sk::Paint>,
    ) -> i32 {
        i32::try_from(intercepts(this.cloned(), upper_bounds, lower_bounds, paint).len())
            .unwrap_or(0)
    }

    /// The parts of a band that the text covers.
    fn text_blob_get_intercepts(
        this: Option<&sk::TextBlob>,
        upper_bounds: f32,
        lower_bounds: f32,
        intervals: *mut f32,
        intervals_capacity: usize,
        paint: Option<&sk::Paint>,
    ) -> i32 {
        give(
            &intercepts(this.cloned(), upper_bounds, lower_bounds, paint),
            intervals,
            intervals_capacity,
        )
    }

    /// A text whose glyphs follow one another.
    fn text_blob_create(
        text: *const u8,
        text_size: usize,
        encoding: i32,
        font: Option<&sk::Font>,
        origin: Option<&sk::Point>,
    ) -> Option<Box<sk::TextBlob>> {
        let font = font?;
        let glyphs = Text::new(text, text_size, encoding).glyphs(font);
        let positions = positions(font, &glyphs, origin);
        boxed(sk::TextBlob::from_pos_text(
            glyphs.as_slice(),
            &positions,
            font,
        ))
    }

    /// A text whose glyphs have places on one line.
    fn text_blob_create_horizontal(
        text: *const u8,
        text_size: usize,
        encoding: i32,
        font: Option<&sk::Font>,
        positions: *const f32,
        positions_count: usize,
        y: f32,
    ) -> Option<Box<sk::TextBlob>> {
        boxed(horizontal(
            font?,
            &Text::new(text, text_size, encoding),
            list(positions, positions_count),
            y,
        ))
    }

    /// A text whose glyphs have positions.
    fn text_blob_create_positioned(
        text: *const u8,
        text_size: usize,
        encoding: i32,
        font: Option<&sk::Font>,
        positions: *const sk::Point,
        positions_count: usize,
    ) -> Option<Box<sk::TextBlob>> {
        boxed(positioned(
            font?,
            &Text::new(text, text_size, encoding),
            list(positions, positions_count),
        ))
    }

    /// A text whose glyphs have transforms.
    fn text_blob_create_rotation_scale(
        text: *const u8,
        text_size: usize,
        encoding: i32,
        font: Option<&sk::Font>,
        positions: *const sk::RSXform,
        positions_count: usize,
    ) -> Option<Box<sk::TextBlob>> {
        let font = font?;
        let glyphs = Text::new(text, text_size, encoding).glyphs(font);
        let transforms = list(positions, positions_count).get(..glyphs.len())?;
        boxed(sk::TextBlob::from_rsxform(
            glyphs.as_slice(),
            transforms,
            font,
        ))
    }

    /// A text whose glyphs are turned along a path.
    fn text_blob_create_path_positioned(
        text: *const u8,
        text_size: usize,
        encoding: i32,
        font: Option<&sk::Font>,
        path: Option<&sk::Path>,
        text_align: i32,
        origin: Option<&sk::Point>,
    ) -> Option<Box<sk::TextBlob>> {
        let font = font?;
        let glyphs = Text::new(text, text_size, encoding).glyphs(font);
        boxed(turned_blob(font, &glyphs, origin, path?, text_align))
    }

    /// Makes a text blob run by run.
    fn text_blob_builder_new() -> Option<Box<sk::TextBlobBuilder>> {
        Some(Box::new(sk::TextBlobBuilder::new()))
    }

    /// Lets go of the runs.
    fn text_blob_builder_destroy(this: Option<Box<sk::TextBlobBuilder>>) {
        drop(this);
    }

    /// The text blob of all runs; the builder is empty after it.
    fn text_blob_builder_build(
        this: Option<&mut sk::TextBlobBuilder>,
    ) -> Option<Box<sk::TextBlob>> {
        boxed(this?.make())
    }

    /// Room for glyphs that follow one another.
    fn text_blob_builder_allocate_run(
        this: Option<&mut sk::TextBlobBuilder>,
        font: Option<&sk::Font>,
        count: i32,
        x: f32,
        y: f32,
        text_byte_count: i32,
        bounds: Option<&sk::Rect>,
        value: Option<&mut Run>,
    ) {
        let buffer =
            run(this, font, bounds, count, text_byte_count).map(|(builder, font, bounds)| {
                builder.allocRunText(font, count, x, y, text_byte_count, bounds)
            });
        describe(
            value,
            buffer.unwrap_or(std::ptr::null()),
            count,
            text_byte_count,
        );
    }

    /// Room for glyphs with places on one line.
    fn text_blob_builder_allocate_horizontal_run(
        this: Option<&mut sk::TextBlobBuilder>,
        font: Option<&sk::Font>,
        count: i32,
        y: f32,
        text_byte_count: i32,
        bounds: Option<&sk::Rect>,
        value: Option<&mut Run>,
    ) {
        let buffer =
            run(this, font, bounds, count, text_byte_count).map(|(builder, font, bounds)| {
                builder.allocRunTextPosH(font, count, y, text_byte_count, bounds)
            });
        describe(
            value,
            buffer.unwrap_or(std::ptr::null()),
            count,
            text_byte_count,
        );
    }

    /// Room for glyphs with positions.
    fn text_blob_builder_allocate_positioned_run(
        this: Option<&mut sk::TextBlobBuilder>,
        font: Option<&sk::Font>,
        count: i32,
        text_byte_count: i32,
        bounds: Option<&sk::Rect>,
        value: Option<&mut Run>,
    ) {
        let buffer =
            run(this, font, bounds, count, text_byte_count).map(|(builder, font, bounds)| {
                builder.allocRunTextPos(font, count, text_byte_count, bounds)
            });
        describe(
            value,
            buffer.unwrap_or(std::ptr::null()),
            count,
            text_byte_count,
        );
    }

    /// Room for glyphs with transforms.
    fn text_blob_builder_allocate_rotation_scale_run(
        this: Option<&mut sk::TextBlobBuilder>,
        font: Option<&sk::Font>,
        count: i32,
        text_byte_count: i32,
        bounds: Option<&sk::Rect>,
        value: Option<&mut Run>,
    ) {
        let buffer =
            run(this, font, bounds, count, text_byte_count).map(|(builder, font, bounds)| {
                builder.allocRunTextRSXform(font, count, text_byte_count, bounds)
            });
        describe(
            value,
            buffer.unwrap_or(std::ptr::null()),
            count,
            text_byte_count,
        );
    }

    /// Glyphs that follow one another.
    fn text_blob_builder_add_run(
        this: Option<&mut sk::TextBlobBuilder>,
        glyphs: *const u16,
        glyphs_count: usize,
        font: Option<&sk::Font>,
        origin: Option<&sk::Point>,
    ) {
        let glyphs = list(glyphs, glyphs_count);
        let places = font
            .map(|font| positions(font, glyphs, origin))
            .unwrap_or_default();
        add_positioned(this, font, glyphs, &places);
    }

    /// Glyphs with places on one line.
    fn text_blob_builder_add_horizontal_run(
        this: Option<&mut sk::TextBlobBuilder>,
        glyphs: *const u16,
        glyphs_count: usize,
        font: Option<&sk::Font>,
        positions: *const f32,
        positions_count: usize,
        y: f32,
    ) {
        let (glyphs, positions) = (list(glyphs, glyphs_count), list(positions, positions_count));
        let count = i32::try_from(glyphs.len()).unwrap_or(0);
        let Some(positions) = positions.get(..glyphs.len()) else {
            return;
        };
        if let Some((builder, font, bounds)) = run(this, font, None, count, 0) {
            fill(
                builder.allocRunTextPosH(font, count, y, 0, bounds),
                glyphs,
                positions,
            );
        }
    }

    /// Glyphs with positions.
    fn text_blob_builder_add_positioned_run(
        this: Option<&mut sk::TextBlobBuilder>,
        glyphs: *const u16,
        glyphs_count: usize,
        font: Option<&sk::Font>,
        positions: *const sk::Point,
        positions_count: usize,
    ) {
        add_positioned(
            this,
            font,
            list(glyphs, glyphs_count),
            list(positions, positions_count),
        );
    }

    /// Glyphs with transforms.
    fn text_blob_builder_add_rotation_scale_run(
        this: Option<&mut sk::TextBlobBuilder>,
        glyphs: *const u16,
        glyphs_count: usize,
        font: Option<&sk::Font>,
        positions: *const sk::RSXform,
        positions_count: usize,
    ) {
        add_turned(
            this,
            font,
            list(glyphs, glyphs_count),
            list(positions, positions_count),
        );
    }

    /// Glyphs that are turned along a path.
    fn text_blob_builder_add_path_positioned_run(
        this: Option<&mut sk::TextBlobBuilder>,
        glyphs: *const u16,
        glyphs_count: usize,
        font: Option<&sk::Font>,
        glyph_widths: *const f32,
        glyph_widths_count: usize,
        glyph_offsets: *const sk::Point,
        glyph_offsets_count: usize,
        path: Option<&sk::Path>,
        text_align: i32,
    ) {
        let (widths, offsets) = (
            list(glyph_widths, glyph_widths_count),
            list(glyph_offsets, glyph_offsets_count),
        );
        let Some(path) = path else { return };
        if let Some((first, transforms)) = turned(widths, offsets, path, text_align) {
            if let Some(glyphs) = list(glyphs, glyphs_count).get(first..first + transforms.len()) {
                add_turned(this, font, glyphs, &transforms);
            }
        }
    }
}
