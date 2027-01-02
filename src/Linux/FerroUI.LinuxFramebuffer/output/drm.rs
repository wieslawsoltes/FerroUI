//! The declarations of `libdrm` and `libgbm` the DRM output uses (the port
//! of `Output/Drm.cs`).
//!
//! The structures are those of `xf86drmMode.h`, `xf86drm.h` and `gbm.h`,
//! declared `#[repr(C)]` and tested for their sizes and the offsets of
//! their fields. The reference declares platform invokes of `libdrm.so.2`
//! and `libgbm.so.1`; here both libraries are opened at run time and their
//! functions resolved into a table ([`lib_drm::LibDrm`]), as the `libinput`
//! backend does (`native_library.rs`).

#![allow(non_camel_case_types)]

/// The state of a connector (`drmModeConnection`).
///
/// A value of the library, which may be one this declaration does not
/// name: a number with the known values as constants.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DrmModeConnection(pub u32);

impl DrmModeConnection {
    pub const DRM_MODE_CONNECTED: Self = Self(1);
    pub const DRM_MODE_DISCONNECTED: Self = Self(2);
    pub const DRM_MODE_UNKNOWNCONNECTION: Self = Self(3);
}

/// The order of the subpixels of a connector (`drmModeSubPixel`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct DrmModeSubPixel(pub u32);

impl DrmModeSubPixel {
    pub const DRM_MODE_SUBPIXEL_UNKNOWN: Self = Self(1);
    pub const DRM_MODE_SUBPIXEL_HORIZONTAL_RGB: Self = Self(2);
    pub const DRM_MODE_SUBPIXEL_HORIZONTAL_BGR: Self = Self(3);
    pub const DRM_MODE_SUBPIXEL_VERTICAL_RGB: Self = Self(4);
    pub const DRM_MODE_SUBPIXEL_VERTICAL_BGR: Self = Self(5);
    pub const DRM_MODE_SUBPIXEL_NONE: Self = Self(6);
}

/// The functions and structures of the two libraries (the static class
/// `LibDrm` of the reference).
pub mod lib_drm {
    use super::{DrmModeConnection, DrmModeSubPixel};
    use ferroui_geometry::PixelSize;
    use std::ffi::{c_char, c_int, c_uint, c_void};

    /// The handler of a vertical blank event.
    pub type DrmEventVBlankHandlerDelegate =
        unsafe extern "C" fn(fd: c_int, sequence: c_uint, tv_sec: c_uint, tv_usec: c_uint, user_data: *mut c_void);

    /// The handler of a page flip event.
    pub type DrmEventPageFlipHandlerDelegate =
        unsafe extern "C" fn(fd: c_int, sequence: c_uint, tv_sec: c_uint, tv_usec: c_uint, user_data: *mut c_void);

    /// The handler of a page flip event that names the CRTC. (The
    /// reference declares a pointer as its result; the C function returns
    /// nothing.)
    pub type DrmEventPageFlipHandler2Delegate = unsafe extern "C" fn(
        fd: c_int,
        sequence: c_uint,
        tv_sec: c_uint,
        tv_usec: c_uint,
        crtc_id: c_uint,
        user_data: *mut c_void,
    );

    /// The handler of a sequence event.
    pub type DrmEventSequenceHandlerDelegate = unsafe extern "C" fn(fd: c_int, sequence: u64, ns: u64, user_data: u64);

    /// `drmEventContext`: the handlers `drmHandleEvent` calls.
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct DrmEventContext {
        /// 4: the version of the structure with every handler below.
        pub version: c_int,
        pub vblank_handler: Option<DrmEventVBlankHandlerDelegate>,
        pub page_flip_handler: Option<DrmEventPageFlipHandlerDelegate>,
        pub page_flip_handler2: Option<DrmEventPageFlipHandler2Delegate>,
        pub sequence_handler: Option<DrmEventSequenceHandlerDelegate>,
    }

    /// `drmModeRes`: the resources of a card.
    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub struct drmModeRes {
        pub count_fbs: c_int,
        pub fbs: *mut u32,

        pub count_crtcs: c_int,
        pub crtcs: *mut u32,

        pub count_connectors: c_int,
        pub connectors: *mut u32,

        pub count_encoders: c_int,
        pub encoders: *mut u32,

        pub(crate) min_width: u32,
        pub(crate) max_width: u32,
        pub(crate) min_height: u32,
        pub(crate) max_height: u32,
    }

    /// The kind of a mode (`DRM_MODE_TYPE_*`), a set of flags.
    #[repr(transparent)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct DrmModeType(pub u32);

    impl DrmModeType {
        pub const DRM_MODE_TYPE_BUILTIN: Self = Self(1 << 0);
        pub const DRM_MODE_TYPE_CLOCK_C: Self = Self((1 << 1) | Self::DRM_MODE_TYPE_BUILTIN.0);
        pub const DRM_MODE_TYPE_CRTC_C: Self = Self((1 << 2) | Self::DRM_MODE_TYPE_BUILTIN.0);
        pub const DRM_MODE_TYPE_PREFERRED: Self = Self(1 << 3);
        pub const DRM_MODE_TYPE_DEFAULT: Self = Self(1 << 4);
        pub const DRM_MODE_TYPE_USERDEF: Self = Self(1 << 5);
        pub const DRM_MODE_TYPE_DRIVER: Self = Self(1 << 6);

        /// Whether every flag of `flags` is set (`HasAllFlags`).
        pub const fn has_all_flags(self, flags: Self) -> bool {
            self.0 & flags.0 == flags.0
        }
    }

    impl std::ops::BitOr for DrmModeType {
        type Output = Self;

        fn bitor(self, rhs: Self) -> Self {
            Self(self.0 | rhs.0)
        }
    }

    /// `drmModeModeInfo`: a display mode.
    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub struct drmModeModeInfo {
        pub clock: u32,
        pub hdisplay: u16,
        pub hsync_start: u16,
        pub hsync_end: u16,
        pub htotal: u16,
        pub hskew: u16,
        pub vdisplay: u16,
        pub vsync_start: u16,
        pub vsync_end: u16,
        pub vtotal: u16,
        pub vscan: u16,

        pub vrefresh: u32,

        pub flags: u32,
        pub type_: DrmModeType,
        pub name: [c_char; 32],
    }

    impl Default for drmModeModeInfo {
        fn default() -> Self {
            Self {
                clock: 0,
                hdisplay: 0,
                hsync_start: 0,
                hsync_end: 0,
                htotal: 0,
                hskew: 0,
                vdisplay: 0,
                vsync_start: 0,
                vsync_end: 0,
                vtotal: 0,
                vscan: 0,
                vrefresh: 0,
                flags: 0,
                type_: DrmModeType::default(),
                name: [0; 32],
            }
        }
    }

    impl drmModeModeInfo {
        pub fn resolution(&self) -> PixelSize {
            PixelSize::new(self.hdisplay as i32, self.vdisplay as i32)
        }
    }

    /// `drmModeConnector`: a connector and its modes.
    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub struct drmModeConnector {
        pub connector_id: u32,
        /// Encoder currently connected to
        pub encoder_id: u32,
        pub connector_type: u32,
        pub connector_type_id: u32,
        pub connection: DrmModeConnection,
        /// HxW in millimeters
        pub mm_width: u32,
        pub mm_height: u32,
        pub subpixel: DrmModeSubPixel,

        pub count_modes: c_int,
        pub modes: *mut drmModeModeInfo,

        pub count_props: c_int,
        /// List of property ids
        pub props: *mut u32,
        /// List of property values
        pub prop_values: *mut u64,

        pub count_encoders: c_int,
        /// List of encoder ids
        pub encoders: *mut u32,
    }

    /// `drmModeEncoder`.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct drmModeEncoder {
        pub encoder_id: u32,
        pub encoder_type: u32,
        pub crtc_id: u32,
        pub possible_crtcs: u32,
        pub possible_clones: u32,
    }

    /// `drmModeCrtc`.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default)]
    pub struct drmModeCrtc {
        pub crtc_id: u32,
        /// FB id to connect to 0 = disconnect
        pub buffer_id: u32,

        /// Position on the framebuffer
        pub x: u32,
        pub y: u32,
        pub width: u32,
        pub height: u32,
        pub mode_valid: c_int,
        pub mode: drmModeModeInfo,

        /// Number of gamma stops
        pub gamma_size: c_int,
    }

    /// The flags of `drmModePageFlip` (`DRM_MODE_PAGE_FLIP_*`).
    #[repr(transparent)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct DrmModePageFlip(pub u32);

    impl DrmModePageFlip {
        pub const EVENT: Self = Self(1);
        pub const ASYNC: Self = Self(2);
        pub const ABSOLUTE: Self = Self(4);
        pub const RELATIVE: Self = Self(8);
    }

    /// The uses of a buffer object (`enum gbm_bo_flags`), a set of flags.
    #[repr(transparent)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct GbmBoFlags(pub u32);

    impl GbmBoFlags {
        /// Buffer is going to be presented to the screen using an API such as KMS
        pub const GBM_BO_USE_SCANOUT: Self = Self(1 << 0);
        /// Buffer is going to be used as cursor
        pub const GBM_BO_USE_CURSOR: Self = Self(1 << 1);
        /// Deprecated
        pub const GBM_BO_USE_CURSOR_64X64: Self = Self::GBM_BO_USE_CURSOR;
        /// Buffer is to be used for rendering - for example it is going to be used
        /// as the storage for a color buffer
        pub const GBM_BO_USE_RENDERING: Self = Self(1 << 2);
        /// Buffer can be used for gbm_bo_write.  This is guaranteed to work
        /// with GBM_BO_USE_CURSOR, but may not work for other combinations.
        pub const GBM_BO_USE_WRITE: Self = Self(1 << 3);
        /// Buffer is linear, i.e. not tiled.
        pub const GBM_BO_USE_LINEAR: Self = Self(1 << 4);
    }

    impl std::ops::BitOr for GbmBoFlags {
        type Output = Self;

        fn bitor(self, rhs: Self) -> Self {
            Self(self.0 | rhs.0)
        }
    }

    /// Called by `libgbm` when a buffer object with user data is destroyed.
    pub type GbmBoUserDataDestroyCallbackDelegate = unsafe extern "C" fn(bo: *mut c_void, data: *mut c_void);

    /// `union gbm_bo_handle`: the handle of a buffer object.
    #[repr(C)]
    #[derive(Clone, Copy)]
    pub union GbmBoHandle {
        pub ptr: *mut c_void,
        pub s32: i32,
        pub u32: u32,
        pub s64: i64,
        pub u64: u64,
    }

    /// The pixel formats of buffers (`GBM_FORMAT_*` / `DRM_FORMAT_*`).
    pub mod gbm_color_formats {
        /// The code of a format: four characters, the first in the low byte.
        pub const fn four_cc(a: u8, b: u8, c: u8, d: u8) -> u32 {
            (a as u32) | (b as u32) << 8 | (c as u32) << 16 | (d as u32) << 24
        }

        pub const GBM_FORMAT_XRGB8888: u32 = four_cc(b'X', b'R', b'2', b'4');
        pub const GBM_FORMAT_ARGB8888: u32 = four_cc(b'A', b'R', b'2', b'4');
        pub const GBM_FORMAT_XBGR8888: u32 = four_cc(b'X', b'B', b'2', b'4');
        pub const GBM_FORMAT_ABGR8888: u32 = four_cc(b'A', b'B', b'2', b'4');
        pub const GBM_FORMAT_XRGB2101010: u32 = four_cc(b'X', b'R', b'3', b'0');
        pub const GBM_FORMAT_ARGB2101010: u32 = four_cc(b'A', b'R', b'3', b'0');
    }

    /// DRM client capabilities passed to `drmSetClientCap` (`DRM_CLIENT_CAP_*`).
    pub mod drm_client_cap {
        pub const DRM_CLIENT_CAP_STEREO_3D: u64 = 1;
        pub const DRM_CLIENT_CAP_UNIVERSAL_PLANES: u64 = 2;
        pub const DRM_CLIENT_CAP_ATOMIC: u64 = 3;
        pub const DRM_CLIENT_CAP_ASPECT_RATIO: u64 = 4;
        pub const DRM_CLIENT_CAP_WRITEBACK_CONNECTORS: u64 = 5;
        pub const DRM_CLIENT_CAP_CURSOR_PLANE_HOTSPOT: u64 = 6;
    }

    /// DRM device capabilities queried with `drmGetCap` (`DRM_CAP_*`).
    pub mod drm_cap {
        pub const DRM_CAP_DUMB_BUFFER: u64 = 0x1;
        pub const DRM_CAP_PRIME: u64 = 0x5;
        pub const DRM_CAP_TIMESTAMP_MONOTONIC: u64 = 0x6;
        pub const DRM_CAP_ASYNC_PAGE_FLIP: u64 = 0x7;
        pub const DRM_CAP_CURSOR_WIDTH: u64 = 0x8;
        pub const DRM_CAP_CURSOR_HEIGHT: u64 = 0x9;
        pub const DRM_CAP_ADDFB2_MODIFIERS: u64 = 0x10;
        pub const DRM_CAP_CRTC_IN_VBLANK_EVENT: u64 = 0x12;
        pub const DRM_CAP_ATOMIC_ASYNC_PAGE_FLIP: u64 = 0x15;
    }

    /// DRM mode object type tags passed to `drmModeObjectGetProperties` (`DRM_MODE_OBJECT_*`).
    pub mod drm_mode_object {
        pub const DRM_MODE_OBJECT_CRTC: u32 = 0xcccc_cccc;
        pub const DRM_MODE_OBJECT_CONNECTOR: u32 = 0xc0c0_c0c0;
        pub const DRM_MODE_OBJECT_ENCODER: u32 = 0xe0e0_e0e0;
        pub const DRM_MODE_OBJECT_MODE: u32 = 0xdede_dede;
        pub const DRM_MODE_OBJECT_PROPERTY: u32 = 0xb0b0_b0b0;
        pub const DRM_MODE_OBJECT_FB: u32 = 0xfbfb_fbfb;
        pub const DRM_MODE_OBJECT_BLOB: u32 = 0xbbbb_bbbb;
        pub const DRM_MODE_OBJECT_PLANE: u32 = 0xeeee_eeee;
    }

    /// DRM universal plane type values (`DRM_PLANE_TYPE_*`).
    pub mod drm_plane_type {
        pub const DRM_PLANE_TYPE_OVERLAY: u64 = 0;
        pub const DRM_PLANE_TYPE_PRIMARY: u64 = 1;
        pub const DRM_PLANE_TYPE_CURSOR: u64 = 2;
    }

    /// DRM atomic commit flags (`DRM_MODE_ATOMIC_*` and `DRM_MODE_PAGE_FLIP_*`).
    pub mod drm_atomic_flags {
        pub const DRM_MODE_PAGE_FLIP_EVENT: u32 = 0x01;
        pub const DRM_MODE_PAGE_FLIP_ASYNC: u32 = 0x02;
        pub const DRM_MODE_ATOMIC_TEST_ONLY: u32 = 0x0100;
        pub const DRM_MODE_ATOMIC_NONBLOCK: u32 = 0x0200;
        pub const DRM_MODE_ATOMIC_ALLOW_MODESET: u32 = 0x0400;
    }

    /// DRM plane rotation property bitmask (`DRM_MODE_ROTATE_*`).
    pub mod drm_rotation {
        pub const DRM_MODE_ROTATE_0: u64 = 1 << 0;
        pub const DRM_MODE_ROTATE_90: u64 = 1 << 1;
        pub const DRM_MODE_ROTATE_180: u64 = 1 << 2;
        pub const DRM_MODE_ROTATE_270: u64 = 1 << 3;
        pub const DRM_MODE_REFLECT_X: u64 = 1 << 4;
        pub const DRM_MODE_REFLECT_Y: u64 = 1 << 5;
    }

    /// DRM DPMS power levels (`DRM_MODE_DPMS_*`).
    pub mod drm_dpms {
        pub const DRM_MODE_DPMS_ON: u64 = 0;
        pub const DRM_MODE_DPMS_STANDBY: u64 = 1;
        pub const DRM_MODE_DPMS_SUSPEND: u64 = 2;
        pub const DRM_MODE_DPMS_OFF: u64 = 3;
    }

    /// `drmModePlaneRes`: list of plane IDs exposed by `drmModeGetPlaneResources`.
    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub struct drmModePlaneRes {
        pub count_planes: u32,
        pub planes: *mut u32,
    }

    /// `drmModePlane`: plane descriptor returned by `drmModeGetPlane`.
    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub struct drmModePlane {
        pub count_formats: u32,
        pub formats: *mut u32,
        pub plane_id: u32,
        pub crtc_id: u32,
        pub fb_id: u32,
        pub crtc_x: u32,
        pub crtc_y: u32,
        pub x: u32,
        pub y: u32,
        pub possible_crtcs: u32,
        pub gamma_size: u32,
    }

    /// `drmModeObjectProperties`: property IDs and current values of a CRTC, connector, or plane.
    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub struct drmModeObjectProperties {
        pub count_props: u32,
        pub props: *mut u32,
        pub prop_values: *mut u64,
    }

    /// `struct drm_mode_property_enum`: name/value pair for enum and bitmask properties.
    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub struct drm_mode_property_enum {
        pub value: u64,
        pub name: [c_char; 32],
    }

    /// `drmModePropertyRes`: metadata for a single KMS property.
    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub struct drmModePropertyRes {
        pub prop_id: u32,
        pub flags: u32,
        pub name: [c_char; 32],
        pub count_values: c_int,
        pub values: *mut u64,
        pub count_enums: c_int,
        pub enums: *mut drm_mode_property_enum,
        pub count_blobs: c_int,
        pub blob_ids: *mut u32,
    }

    /// `drmModePropertyBlobRes`: contents of a KMS property blob (e.g. `IN_FORMATS`, `MODE_ID`).
    #[repr(C)]
    #[derive(Clone, Copy, Debug)]
    pub struct drmModePropertyBlobRes {
        pub id: u32,
        pub length: u32,
        pub data: *mut c_void,
    }

    /// `struct drm_mode_rect`: 2D damage clip rectangle for `FB_DAMAGE_CLIPS` (`drm_mode.h`).
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct drm_mode_rect {
        pub x1: i32,
        pub y1: i32,
        pub x2: i32,
        pub y2: i32,
    }

    /// `struct drm_mode_create_dumb`: kernel ioctl struct for creating a KMS dumb buffer.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct drm_mode_create_dumb {
        pub height: u32,
        pub width: u32,
        pub bpp: u32,
        pub flags: u32,
        pub handle: u32,
        pub pitch: u32,
        pub size: u64,
    }

    /// `struct drm_mode_destroy_dumb`: kernel ioctl struct for destroying a KMS dumb buffer.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct drm_mode_destroy_dumb {
        pub handle: u32,
    }

    /// `struct drm_format_modifier_blob`: header of a plane's `IN_FORMATS` property blob.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct drm_format_modifier_blob {
        pub version: u32,
        pub flags: u32,
        pub count_formats: u32,
        pub formats_offset: u32,
        pub count_modifiers: u32,
        pub modifiers_offset: u32,
    }

    /// `struct drm_format_modifier`: entry inside a plane's `IN_FORMATS` property blob.
    #[repr(C)]
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct drm_format_modifier {
        pub formats: u64,
        pub offset: u32,
        pub pad: u32,
        pub modifier: u64,
    }

    /// Opaque handle to a `drmModeAtomicReq`.
    #[repr(C)]
    pub struct drmModeAtomicReq {
        _private: [u8; 0],
    }

    /// Kernel ioctl number for `DRM_IOCTL_MODE_CREATE_DUMB`.
    pub const DRM_IOCTL_MODE_CREATE_DUMB: u32 = crate::native_unsafe_methods::ioc(
        crate::native_unsafe_methods::IOC_READ | crate::native_unsafe_methods::IOC_WRITE,
        b'd',
        0xB2,
        std::mem::size_of::<drm_mode_create_dumb>(),
    );

    /// Kernel ioctl number for `DRM_IOCTL_MODE_DESTROY_DUMB`.
    pub const DRM_IOCTL_MODE_DESTROY_DUMB: u32 = crate::native_unsafe_methods::ioc(
        crate::native_unsafe_methods::IOC_READ | crate::native_unsafe_methods::IOC_WRITE,
        b'd',
        0xB4,
        std::mem::size_of::<drm_mode_destroy_dumb>(),
    );

    #[cfg(target_os = "linux")]
    pub(crate) use imp::LibDrm;

    #[cfg(target_os = "linux")]
    mod imp {
        use super::*;
        use crate::native_library::load_library;
        use std::ffi::CStr;
        use std::io;
        use std::sync::OnceLock;

        ferroui_platform_core::native_functions! {
            /// The functions of `libdrm` the output calls.
            pub struct LibDrmFunctions(lib) {
                lib::drmModeGetResources: unsafe extern "C" fn(c_int) -> *mut drmModeRes;
                lib::drmModeFreeResources: unsafe extern "C" fn(*mut drmModeRes);
                lib::drmModeGetConnector: unsafe extern "C" fn(c_int, u32) -> *mut drmModeConnector;
                lib::drmModeGetConnectorCurrent: unsafe extern "C" fn(c_int, u32) -> *mut drmModeConnector;
                lib::drmModeFreeConnector: unsafe extern "C" fn(*mut drmModeConnector);
                lib::drmModeGetEncoder: unsafe extern "C" fn(c_int, u32) -> *mut drmModeEncoder;
                lib::drmModeFreeEncoder: unsafe extern "C" fn(*mut drmModeEncoder);
                lib::drmModeGetCrtc: unsafe extern "C" fn(c_int, u32) -> *mut drmModeCrtc;
                lib::drmModeFreeCrtc: unsafe extern "C" fn(*mut drmModeCrtc);
                lib::drmModeAddFB: unsafe extern "C" fn(c_int, u32, u32, u8, u8, u32, u32, *mut u32) -> c_int;
                lib::drmModeAddFB2: unsafe extern "C" fn(c_int, u32, u32, u32, *const u32, *const u32, *const u32, *mut u32, u32) -> c_int;
                lib::drmModeSetCrtc: unsafe extern "C" fn(c_int, u32, u32, u32, u32, *mut u32, c_int, *mut drmModeModeInfo) -> c_int;
                lib::drmModeRmFB: unsafe extern "C" fn(c_int, u32) -> c_int;
                lib::drmModePageFlip: unsafe extern "C" fn(c_int, u32, u32, u32, *mut c_void) -> c_int;
                lib::drmHandleEvent: unsafe extern "C" fn(c_int, *mut DrmEventContext) -> c_int;
            }
        }

        ferroui_platform_core::native_functions! {
            /// The functions of `libgbm` the output calls.
            pub struct LibGbmFunctions(lib) {
                lib::gbm_create_device: unsafe extern "C" fn(c_int) -> *mut c_void;
                lib::gbm_surface_create: unsafe extern "C" fn(*mut c_void, u32, u32, u32, u32) -> *mut c_void;
                lib::gbm_surface_lock_front_buffer: unsafe extern "C" fn(*mut c_void) -> *mut c_void;
                lib::gbm_surface_release_buffer: unsafe extern "C" fn(*mut c_void, *mut c_void);
                lib::gbm_surface_has_free_buffers: unsafe extern "C" fn(*mut c_void) -> c_int;
                lib::gbm_bo_get_user_data: unsafe extern "C" fn(*mut c_void) -> *mut c_void;
                lib::gbm_bo_set_user_data: unsafe extern "C" fn(*mut c_void, *mut c_void, Option<GbmBoUserDataDestroyCallbackDelegate>);
                lib::gbm_bo_get_width: unsafe extern "C" fn(*mut c_void) -> u32;
                lib::gbm_bo_get_height: unsafe extern "C" fn(*mut c_void) -> u32;
                lib::gbm_bo_get_stride: unsafe extern "C" fn(*mut c_void) -> u32;
                lib::gbm_bo_get_format: unsafe extern "C" fn(*mut c_void) -> u32;
                lib::gbm_bo_get_handle: unsafe extern "C" fn(*mut c_void) -> GbmBoHandle;
            }
        }

        /// Optional atomic KMS, universal plane, property, PRIME, and cursor symbols from `libdrm.so.2`.
        ///
        /// Resolved opportunistically via `dlsym` so older `libdrm` deployments fall back cleanly
        /// to legacy KMS without failing library initialization.
        #[allow(clippy::type_complexity)]
        pub(crate) struct LibDrmAtomicFunctions {
            pub(crate) drm_set_client_cap: Option<unsafe extern "C" fn(c_int, u64, u64) -> c_int>,
            pub(crate) drm_get_cap: Option<unsafe extern "C" fn(c_int, u64, *mut u64) -> c_int>,
            pub(crate) drm_prime_fd_to_handle: Option<unsafe extern "C" fn(c_int, c_int, *mut u32) -> c_int>,
            pub(crate) drm_prime_handle_to_fd: Option<unsafe extern "C" fn(c_int, u32, u32, *mut c_int) -> c_int>,
            pub(crate) drm_mode_add_fb2_with_modifiers: Option<
                unsafe extern "C" fn(
                    c_int,
                    u32,
                    u32,
                    u32,
                    *const u32,
                    *const u32,
                    *const u32,
                    *const u64,
                    *mut u32,
                    u32,
                ) -> c_int,
            >,
            pub(crate) drm_mode_get_plane_resources: Option<unsafe extern "C" fn(c_int) -> *mut drmModePlaneRes>,
            pub(crate) drm_mode_free_plane_resources: Option<unsafe extern "C" fn(*mut drmModePlaneRes)>,
            pub(crate) drm_mode_get_plane: Option<unsafe extern "C" fn(c_int, u32) -> *mut drmModePlane>,
            pub(crate) drm_mode_free_plane: Option<unsafe extern "C" fn(*mut drmModePlane)>,
            pub(crate) drm_mode_object_get_properties:
                Option<unsafe extern "C" fn(c_int, u32, u32) -> *mut drmModeObjectProperties>,
            pub(crate) drm_mode_free_object_properties: Option<unsafe extern "C" fn(*mut drmModeObjectProperties)>,
            pub(crate) drm_mode_get_property: Option<unsafe extern "C" fn(c_int, u32) -> *mut drmModePropertyRes>,
            pub(crate) drm_mode_free_property: Option<unsafe extern "C" fn(*mut drmModePropertyRes)>,
            pub(crate) drm_mode_get_property_blob:
                Option<unsafe extern "C" fn(c_int, u32) -> *mut drmModePropertyBlobRes>,
            pub(crate) drm_mode_free_property_blob: Option<unsafe extern "C" fn(*mut drmModePropertyBlobRes)>,
            pub(crate) drm_mode_create_property_blob:
                Option<unsafe extern "C" fn(c_int, *const c_void, usize, *mut u32) -> c_int>,
            pub(crate) drm_mode_destroy_property_blob: Option<unsafe extern "C" fn(c_int, u32) -> c_int>,
            pub(crate) drm_mode_atomic_alloc: Option<unsafe extern "C" fn() -> *mut drmModeAtomicReq>,
            pub(crate) drm_mode_atomic_free: Option<unsafe extern "C" fn(*mut drmModeAtomicReq)>,
            pub(crate) drm_mode_atomic_add_property:
                Option<unsafe extern "C" fn(*mut drmModeAtomicReq, u32, u32, u64) -> c_int>,
            pub(crate) drm_mode_atomic_commit:
                Option<unsafe extern "C" fn(c_int, *const drmModeAtomicReq, u32, *mut c_void) -> c_int>,
            pub(crate) drm_mode_set_cursor: Option<unsafe extern "C" fn(c_int, u32, u32, u32, u32) -> c_int>,
            pub(crate) drm_mode_set_cursor2:
                Option<unsafe extern "C" fn(c_int, u32, u32, u32, u32, i32, i32) -> c_int>,
            pub(crate) drm_mode_move_cursor: Option<unsafe extern "C" fn(c_int, u32, c_int, c_int) -> c_int>,
            pub(crate) drm_mode_connector_set_property: Option<unsafe extern "C" fn(c_int, u32, u32, u64) -> c_int>,
        }

        /// Optional extended `libgbm.so.1` symbols for scanout BO allocation, DMA-BUF export, and cursor BOs.
        pub(crate) struct LibGbmExtraFunctions {
            pub(crate) gbm_bo_create: Option<unsafe extern "C" fn(*mut c_void, u32, u32, u32, u32) -> *mut c_void>,
            pub(crate) gbm_bo_destroy: Option<unsafe extern "C" fn(*mut c_void)>,
            pub(crate) gbm_bo_write: Option<unsafe extern "C" fn(*mut c_void, *const c_void, usize) -> c_int>,
            pub(crate) gbm_bo_get_fd: Option<unsafe extern "C" fn(*mut c_void) -> c_int>,
            pub(crate) gbm_bo_get_modifier: Option<unsafe extern "C" fn(*mut c_void) -> u64>,
            pub(crate) gbm_bo_get_offset: Option<unsafe extern "C" fn(*mut c_void, c_int) -> u32>,
            pub(crate) gbm_surface_destroy: Option<unsafe extern "C" fn(*mut c_void)>,
            pub(crate) gbm_device_destroy: Option<unsafe extern "C" fn(*mut c_void)>,
        }

        /// Resolves a single optional C symbol from an open `dlopen` handle.
        ///
        /// # Safety
        /// `handle` must be a live handle returned by `libc::dlopen` and `T` must match the C signature.
        unsafe fn opt_sym<T: Copy>(handle: *mut c_void, name: &CStr) -> Option<T> {
            if handle.is_null() {
                return None;
            }
            // SAFETY: caller guarantees `handle` is live and `name` is NUL-terminated.
            let ptr = unsafe { libc::dlsym(handle, name.as_ptr()) };
            if ptr.is_null() {
                None
            } else {
                // SAFETY: caller guarantees `T` is a function pointer matching the C symbol.
                Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&ptr) })
            }
        }

        impl LibDrmAtomicFunctions {
            fn load() -> Self {
                // SAFETY: opening `libdrm.so.2` with `RTLD_NOW | RTLD_LOCAL` for the life of the process.
                let lib = unsafe { libc::dlopen(c"libdrm.so.2".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
                // SAFETY: `lib` is either null (handled by `opt_sym`) or a live handle to `libdrm.so.2`.
                unsafe {
                    Self {
                        drm_set_client_cap: opt_sym(lib, c"drmSetClientCap"),
                        drm_get_cap: opt_sym(lib, c"drmGetCap"),
                        drm_prime_fd_to_handle: opt_sym(lib, c"drmPrimeFDToHandle"),
                        drm_prime_handle_to_fd: opt_sym(lib, c"drmPrimeHandleToFD"),
                        drm_mode_add_fb2_with_modifiers: opt_sym(lib, c"drmModeAddFB2WithModifiers"),
                        drm_mode_get_plane_resources: opt_sym(lib, c"drmModeGetPlaneResources"),
                        drm_mode_free_plane_resources: opt_sym(lib, c"drmModeFreePlaneResources"),
                        drm_mode_get_plane: opt_sym(lib, c"drmModeGetPlane"),
                        drm_mode_free_plane: opt_sym(lib, c"drmModeFreePlane"),
                        drm_mode_object_get_properties: opt_sym(lib, c"drmModeObjectGetProperties"),
                        drm_mode_free_object_properties: opt_sym(lib, c"drmModeFreeObjectProperties"),
                        drm_mode_get_property: opt_sym(lib, c"drmModeGetProperty"),
                        drm_mode_free_property: opt_sym(lib, c"drmModeFreeProperty"),
                        drm_mode_get_property_blob: opt_sym(lib, c"drmModeGetPropertyBlob"),
                        drm_mode_free_property_blob: opt_sym(lib, c"drmModeFreePropertyBlob"),
                        drm_mode_create_property_blob: opt_sym(lib, c"drmModeCreatePropertyBlob"),
                        drm_mode_destroy_property_blob: opt_sym(lib, c"drmModeDestroyPropertyBlob"),
                        drm_mode_atomic_alloc: opt_sym(lib, c"drmModeAtomicAlloc"),
                        drm_mode_atomic_free: opt_sym(lib, c"drmModeAtomicFree"),
                        drm_mode_atomic_add_property: opt_sym(lib, c"drmModeAtomicAddProperty"),
                        drm_mode_atomic_commit: opt_sym(lib, c"drmModeAtomicCommit"),
                        drm_mode_set_cursor: opt_sym(lib, c"drmModeSetCursor"),
                        drm_mode_set_cursor2: opt_sym(lib, c"drmModeSetCursor2"),
                        drm_mode_move_cursor: opt_sym(lib, c"drmModeMoveCursor"),
                        drm_mode_connector_set_property: opt_sym(lib, c"drmModeConnectorSetProperty"),
                    }
                }
            }

            pub(crate) fn has_atomic_symbols(&self) -> bool {
                self.drm_set_client_cap.is_some()
                    && self.drm_mode_get_plane_resources.is_some()
                    && self.drm_mode_free_plane_resources.is_some()
                    && self.drm_mode_get_plane.is_some()
                    && self.drm_mode_free_plane.is_some()
                    && self.drm_mode_object_get_properties.is_some()
                    && self.drm_mode_free_object_properties.is_some()
                    && self.drm_mode_get_property.is_some()
                    && self.drm_mode_free_property.is_some()
                    && self.drm_mode_create_property_blob.is_some()
                    && self.drm_mode_destroy_property_blob.is_some()
                    && self.drm_mode_atomic_alloc.is_some()
                    && self.drm_mode_atomic_free.is_some()
                    && self.drm_mode_atomic_add_property.is_some()
                    && self.drm_mode_atomic_commit.is_some()
            }
        }

        impl LibGbmExtraFunctions {
            fn load() -> Self {
                // SAFETY: opening `libgbm.so.1` with `RTLD_NOW | RTLD_LOCAL` for the life of the process.
                let lib = unsafe { libc::dlopen(c"libgbm.so.1".as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
                // SAFETY: `lib` is either null or a live handle to `libgbm.so.1`.
                unsafe {
                    Self {
                        gbm_bo_create: opt_sym(lib, c"gbm_bo_create"),
                        gbm_bo_destroy: opt_sym(lib, c"gbm_bo_destroy"),
                        gbm_bo_write: opt_sym(lib, c"gbm_bo_write"),
                        gbm_bo_get_fd: opt_sym(lib, c"gbm_bo_get_fd"),
                        gbm_bo_get_modifier: opt_sym(lib, c"gbm_bo_get_modifier"),
                        gbm_bo_get_offset: opt_sym(lib, c"gbm_bo_get_offset"),
                        gbm_surface_destroy: opt_sym(lib, c"gbm_surface_destroy"),
                        gbm_device_destroy: opt_sym(lib, c"gbm_device_destroy"),
                    }
                }
            }
        }

        /// The two libraries, opened once for the process.
        pub(crate) struct LibDrm {
            pub(crate) drm: LibDrmFunctions,
            pub(crate) gbm: LibGbmFunctions,
            pub(crate) atomic: LibDrmAtomicFunctions,
            pub(crate) gbm_extra: LibGbmExtraFunctions,
        }

        impl LibDrm {
            /// The libraries; an error that names the library or the
            /// function that is missing.
            pub(crate) fn get() -> io::Result<&'static LibDrm> {
                static LIBRARIES: OnceLock<Result<LibDrm, String>> = OnceLock::new();
                LIBRARIES
                    .get_or_init(|| {
                        Ok(LibDrm {
                            drm: load_library(c"libdrm.so.2", LibDrmFunctions::load)?,
                            gbm: load_library(c"libgbm.so.1", LibGbmFunctions::load)?,
                            atomic: LibDrmAtomicFunctions::load(),
                            gbm_extra: LibGbmExtraFunctions::load(),
                        })
                    })
                    .as_ref()
                    .map_err(|error| io::Error::new(io::ErrorKind::NotFound, error.clone()))
            }
        }

        // The functions of the reference's class, each a call of the table of its library.
        //
        // # Safety (of every function below)
        // The arguments satisfy the contract of the C function of the same name: a descriptor of
        // an open card, objects of the library that are alive, pointers to as many elements as
        // the function reads or writes.
        #[allow(clippy::missing_safety_doc, clippy::too_many_arguments, dead_code)]
        impl LibDrm {
            pub(crate) unsafe fn drm_mode_get_resources(&self, fd: c_int) -> *mut drmModeRes {
                unsafe { (self.drm.drmModeGetResources)(fd) }
            }

            pub(crate) unsafe fn drm_mode_free_resources(&self, res: *mut drmModeRes) {
                unsafe { (self.drm.drmModeFreeResources)(res) }
            }

            pub(crate) unsafe fn drm_mode_get_connector(&self, fd: c_int, connector: u32) -> *mut drmModeConnector {
                unsafe { (self.drm.drmModeGetConnector)(fd, connector) }
            }

            pub(crate) unsafe fn drm_mode_get_connector_current(&self, fd: c_int, connector: u32) -> *mut drmModeConnector {
                unsafe { (self.drm.drmModeGetConnectorCurrent)(fd, connector) }
            }

            pub(crate) unsafe fn drm_mode_free_connector(&self, res: *mut drmModeConnector) {
                unsafe { (self.drm.drmModeFreeConnector)(res) }
            }

            pub(crate) unsafe fn drm_mode_get_encoder(&self, fd: c_int, id: u32) -> *mut drmModeEncoder {
                unsafe { (self.drm.drmModeGetEncoder)(fd, id) }
            }

            pub(crate) unsafe fn drm_mode_free_encoder(&self, enc: *mut drmModeEncoder) {
                unsafe { (self.drm.drmModeFreeEncoder)(enc) }
            }

            pub(crate) unsafe fn drm_mode_get_crtc(&self, fd: c_int, id: u32) -> *mut drmModeCrtc {
                unsafe { (self.drm.drmModeGetCrtc)(fd, id) }
            }

            pub(crate) unsafe fn drm_mode_free_crtc(&self, enc: *mut drmModeCrtc) {
                unsafe { (self.drm.drmModeFreeCrtc)(enc) }
            }

            pub(crate) unsafe fn drm_mode_add_fb(
                &self,
                fd: c_int,
                width: u32,
                height: u32,
                depth: u8,
                bpp: u8,
                pitch: u32,
                bo_handle: u32,
                buf_id: &mut u32,
            ) -> c_int {
                unsafe { (self.drm.drmModeAddFB)(fd, width, height, depth, bpp, pitch, bo_handle, buf_id) }
            }

            pub(crate) unsafe fn drm_mode_add_fb2(
                &self,
                fd: c_int,
                width: u32,
                height: u32,
                pixel_format: u32,
                bo_handles: &[u32; 4],
                pitches: &[u32; 4],
                offsets: &[u32; 4],
                buf_id: &mut u32,
                flags: u32,
            ) -> c_int {
                unsafe {
                    (self.drm.drmModeAddFB2)(
                        fd,
                        width,
                        height,
                        pixel_format,
                        bo_handles.as_ptr(),
                        pitches.as_ptr(),
                        offsets.as_ptr(),
                        buf_id,
                        flags,
                    )
                }
            }

            pub(crate) unsafe fn drm_mode_add_fb2_with_modifiers(
                &self,
                fd: c_int,
                width: u32,
                height: u32,
                pixel_format: u32,
                bo_handles: &[u32; 4],
                pitches: &[u32; 4],
                offsets: &[u32; 4],
                modifiers: &[u64; 4],
                buf_id: &mut u32,
                flags: u32,
            ) -> Option<c_int> {
                let f = self.atomic.drm_mode_add_fb2_with_modifiers?;
                Some(unsafe {
                    f(
                        fd,
                        width,
                        height,
                        pixel_format,
                        bo_handles.as_ptr(),
                        pitches.as_ptr(),
                        offsets.as_ptr(),
                        modifiers.as_ptr(),
                        buf_id,
                        flags,
                    )
                })
            }

            pub(crate) unsafe fn drm_mode_set_crtc(
                &self,
                fd: c_int,
                crtc_id: u32,
                buffer_id: u32,
                x: u32,
                y: u32,
                connectors: *mut u32,
                count: c_int,
                mode: *mut drmModeModeInfo,
            ) -> c_int {
                unsafe { (self.drm.drmModeSetCrtc)(fd, crtc_id, buffer_id, x, y, connectors, count, mode) }
            }

            pub(crate) unsafe fn drm_mode_rm_fb(&self, fd: c_int, id: u32) -> c_int {
                unsafe { (self.drm.drmModeRmFB)(fd, id) }
            }

            pub(crate) unsafe fn drm_mode_page_flip(
                &self,
                fd: c_int,
                crtc_id: u32,
                fb_id: u32,
                flags: DrmModePageFlip,
                user_data: *mut c_void,
            ) -> c_int {
                unsafe { (self.drm.drmModePageFlip)(fd, crtc_id, fb_id, flags.0, user_data) }
            }

            pub(crate) unsafe fn drm_handle_event(&self, fd: c_int, context: *mut DrmEventContext) -> c_int {
                unsafe { (self.drm.drmHandleEvent)(fd, context) }
            }

            pub(crate) unsafe fn drm_set_client_cap(&self, fd: c_int, cap: u64, value: u64) -> c_int {
                match self.atomic.drm_set_client_cap {
                    Some(f) => unsafe { f(fd, cap, value) },
                    None => -libc::ENOSYS,
                }
            }

            pub(crate) unsafe fn drm_get_cap(&self, fd: c_int, cap: u64, value: &mut u64) -> c_int {
                match self.atomic.drm_get_cap {
                    Some(f) => unsafe { f(fd, cap, value) },
                    None => -libc::ENOSYS,
                }
            }

            pub(crate) unsafe fn drm_prime_fd_to_handle(&self, fd: c_int, prime_fd: c_int, handle: &mut u32) -> c_int {
                match self.atomic.drm_prime_fd_to_handle {
                    Some(f) => unsafe { f(fd, prime_fd, handle) },
                    None => -libc::ENOSYS,
                }
            }

            pub(crate) unsafe fn drm_prime_handle_to_fd(
                &self,
                fd: c_int,
                handle: u32,
                flags: u32,
                prime_fd: &mut c_int,
            ) -> c_int {
                match self.atomic.drm_prime_handle_to_fd {
                    Some(f) => unsafe { f(fd, handle, flags, prime_fd) },
                    None => -libc::ENOSYS,
                }
            }

            pub(crate) unsafe fn drm_mode_set_cursor2(
                &self,
                fd: c_int,
                crtc_id: u32,
                bo_handle: u32,
                width: u32,
                height: u32,
                hot_x: i32,
                hot_y: i32,
            ) -> c_int {
                if let Some(f) = self.atomic.drm_mode_set_cursor2 {
                    return unsafe { f(fd, crtc_id, bo_handle, width, height, hot_x, hot_y) };
                }
                if let Some(f) = self.atomic.drm_mode_set_cursor {
                    return unsafe { f(fd, crtc_id, bo_handle, width, height) };
                }
                -libc::ENOSYS
            }

            pub(crate) unsafe fn drm_mode_move_cursor(&self, fd: c_int, crtc_id: u32, x: c_int, y: c_int) -> c_int {
                match self.atomic.drm_mode_move_cursor {
                    Some(f) => unsafe { f(fd, crtc_id, x, y) },
                    None => -libc::ENOSYS,
                }
            }

            pub(crate) unsafe fn drm_mode_connector_set_property(
                &self,
                fd: c_int,
                connector_id: u32,
                property_id: u32,
                value: u64,
            ) -> c_int {
                match self.atomic.drm_mode_connector_set_property {
                    Some(f) => unsafe { f(fd, connector_id, property_id, value) },
                    None => -libc::ENOSYS,
                }
            }

            pub(crate) unsafe fn gbm_create_device(&self, fd: c_int) -> *mut c_void {
                unsafe { (self.gbm.gbm_create_device)(fd) }
            }

            pub(crate) unsafe fn gbm_device_destroy(&self, device: *mut c_void) {
                if let Some(f) = self.gbm_extra.gbm_device_destroy {
                    unsafe { f(device) };
                }
            }

            pub(crate) unsafe fn gbm_surface_create(
                &self,
                device: *mut c_void,
                width: u32,
                height: u32,
                format: u32,
                flags: GbmBoFlags,
            ) -> *mut c_void {
                unsafe { (self.gbm.gbm_surface_create)(device, width, height, format, flags.0) }
            }

            pub(crate) unsafe fn gbm_surface_destroy(&self, surface: *mut c_void) {
                if let Some(f) = self.gbm_extra.gbm_surface_destroy {
                    unsafe { f(surface) };
                }
            }

            pub(crate) unsafe fn gbm_surface_lock_front_buffer(&self, surface: *mut c_void) -> *mut c_void {
                unsafe { (self.gbm.gbm_surface_lock_front_buffer)(surface) }
            }

            pub(crate) unsafe fn gbm_surface_release_buffer(&self, surface: *mut c_void, bo: *mut c_void) {
                unsafe { (self.gbm.gbm_surface_release_buffer)(surface, bo) }
            }

            pub(crate) unsafe fn gbm_surface_has_free_buffers(&self, surface: *mut c_void) -> c_int {
                unsafe { (self.gbm.gbm_surface_has_free_buffers)(surface) }
            }

            pub(crate) unsafe fn gbm_bo_create(
                &self,
                device: *mut c_void,
                width: u32,
                height: u32,
                format: u32,
                flags: GbmBoFlags,
            ) -> *mut c_void {
                match self.gbm_extra.gbm_bo_create {
                    Some(f) => unsafe { f(device, width, height, format, flags.0) },
                    None => std::ptr::null_mut(),
                }
            }

            pub(crate) unsafe fn gbm_bo_destroy(&self, bo: *mut c_void) {
                if let Some(f) = self.gbm_extra.gbm_bo_destroy {
                    unsafe { f(bo) };
                }
            }

            pub(crate) unsafe fn gbm_bo_write(&self, bo: *mut c_void, buf: *const c_void, count: usize) -> c_int {
                match self.gbm_extra.gbm_bo_write {
                    Some(f) => unsafe { f(bo, buf, count) },
                    None => -libc::ENOSYS,
                }
            }

            pub(crate) unsafe fn gbm_bo_get_fd(&self, bo: *mut c_void) -> c_int {
                match self.gbm_extra.gbm_bo_get_fd {
                    Some(f) => unsafe { f(bo) },
                    None => -1,
                }
            }

            pub(crate) unsafe fn gbm_bo_get_modifier(&self, bo: *mut c_void) -> Option<u64> {
                let f = self.gbm_extra.gbm_bo_get_modifier?;
                Some(unsafe { f(bo) })
            }

            pub(crate) unsafe fn gbm_bo_get_offset(&self, bo: *mut c_void, plane: c_int) -> u32 {
                match self.gbm_extra.gbm_bo_get_offset {
                    Some(f) => unsafe { f(bo, plane) },
                    None => 0,
                }
            }

            pub(crate) unsafe fn gbm_bo_get_user_data(&self, bo: *mut c_void) -> *mut c_void {
                unsafe { (self.gbm.gbm_bo_get_user_data)(bo) }
            }

            pub(crate) unsafe fn gbm_bo_set_user_data(
                &self,
                bo: *mut c_void,
                user_data: *mut c_void,
                on_free: Option<GbmBoUserDataDestroyCallbackDelegate>,
            ) {
                unsafe { (self.gbm.gbm_bo_set_user_data)(bo, user_data, on_free) }
            }

            pub(crate) unsafe fn gbm_bo_get_width(&self, bo: *mut c_void) -> u32 {
                unsafe { (self.gbm.gbm_bo_get_width)(bo) }
            }

            pub(crate) unsafe fn gbm_bo_get_height(&self, bo: *mut c_void) -> u32 {
                unsafe { (self.gbm.gbm_bo_get_height)(bo) }
            }

            pub(crate) unsafe fn gbm_bo_get_stride(&self, bo: *mut c_void) -> u32 {
                unsafe { (self.gbm.gbm_bo_get_stride)(bo) }
            }

            pub(crate) unsafe fn gbm_bo_get_format(&self, bo: *mut c_void) -> u32 {
                unsafe { (self.gbm.gbm_bo_get_format)(bo) }
            }

            pub(crate) unsafe fn gbm_bo_get_handle(&self, bo: *mut c_void) -> GbmBoHandle {
                unsafe { (self.gbm.gbm_bo_get_handle)(bo) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests for this file. The sizes
    // and offsets are those of the C declarations (xf86drmMode.h,
    // xf86drm.h, gbm.h) on the architectures the platform runs on.
    use super::lib_drm::*;
    use super::*;
    use std::mem::{offset_of, size_of};

    #[test]
    fn the_mode_info_is_the_kernels_mode_info_of_68_bytes() {
        assert_eq!(size_of::<drmModeModeInfo>(), 68);
        assert_eq!(offset_of!(drmModeModeInfo, hdisplay), 4);
        assert_eq!(offset_of!(drmModeModeInfo, vdisplay), 14);
        assert_eq!(offset_of!(drmModeModeInfo, vscan), 22);
        assert_eq!(offset_of!(drmModeModeInfo, vrefresh), 24);
        assert_eq!(offset_of!(drmModeModeInfo, flags), 28);
        assert_eq!(offset_of!(drmModeModeInfo, type_), 32);
        assert_eq!(offset_of!(drmModeModeInfo, name), 36);
    }

    #[test]
    fn the_encoder_and_the_crtc_have_the_layout_of_the_library() {
        assert_eq!(size_of::<drmModeEncoder>(), 20);
        assert_eq!(offset_of!(drmModeEncoder, possible_crtcs), 12);
        assert_eq!(size_of::<drmModeCrtc>(), 100);
        assert_eq!(offset_of!(drmModeCrtc, mode_valid), 24);
        assert_eq!(offset_of!(drmModeCrtc, mode), 28);
        assert_eq!(offset_of!(drmModeCrtc, gamma_size), 96);
    }

    #[test]
    fn atomic_dumb_rect_and_format_modifier_structures_match_kernel_abi() {
        assert_eq!(size_of::<drm_mode_property_enum>(), 40);
        assert_eq!(offset_of!(drm_mode_property_enum, name), 8);
        assert_eq!(size_of::<drm_mode_create_dumb>(), 32);
        assert_eq!(offset_of!(drm_mode_create_dumb, handle), 16);
        assert_eq!(offset_of!(drm_mode_create_dumb, size), 24);
        assert_eq!(size_of::<drm_mode_destroy_dumb>(), 4);
        assert_eq!(size_of::<drm_mode_rect>(), 16);
        assert_eq!(size_of::<drm_format_modifier_blob>(), 24);
        assert_eq!(offset_of!(drm_format_modifier_blob, modifiers_offset), 20);
        assert_eq!(size_of::<drm_format_modifier>(), 24);
        assert_eq!(offset_of!(drm_format_modifier, modifier), 16);
        assert_eq!(DRM_IOCTL_MODE_CREATE_DUMB, 0xC020_64B2);
        assert_eq!(DRM_IOCTL_MODE_DESTROY_DUMB, 0xC004_64B4);
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn the_structures_with_pointers_have_the_layout_of_the_library_on_64_bits() {
        assert_eq!(size_of::<drmModeRes>(), 80);
        assert_eq!(offset_of!(drmModeRes, crtcs), 24);
        assert_eq!(offset_of!(drmModeRes, count_connectors), 32);
        assert_eq!(offset_of!(drmModeRes, connectors), 40);
        assert_eq!(offset_of!(drmModeRes, count_encoders), 48);
        assert_eq!(offset_of!(drmModeRes, encoders), 56);
        assert_eq!(offset_of!(drmModeRes, min_width), 64);
        assert_eq!(offset_of!(drmModeRes, max_height), 76);

        assert_eq!(size_of::<drmModeConnector>(), 88);
        assert_eq!(offset_of!(drmModeConnector, connection), 16);
        assert_eq!(offset_of!(drmModeConnector, subpixel), 28);
        assert_eq!(offset_of!(drmModeConnector, count_modes), 32);
        assert_eq!(offset_of!(drmModeConnector, modes), 40);
        assert_eq!(offset_of!(drmModeConnector, count_props), 48);
        assert_eq!(offset_of!(drmModeConnector, props), 56);
        assert_eq!(offset_of!(drmModeConnector, prop_values), 64);
        assert_eq!(offset_of!(drmModeConnector, count_encoders), 72);
        assert_eq!(offset_of!(drmModeConnector, encoders), 80);

        assert_eq!(size_of::<DrmEventContext>(), 40);
        assert_eq!(offset_of!(DrmEventContext, vblank_handler), 8);
        assert_eq!(offset_of!(DrmEventContext, page_flip_handler), 16);
        assert_eq!(offset_of!(DrmEventContext, page_flip_handler2), 24);
        assert_eq!(offset_of!(DrmEventContext, sequence_handler), 32);

        assert_eq!(size_of::<drmModePlaneRes>(), 16);
        assert_eq!(offset_of!(drmModePlaneRes, planes), 8);
        assert_eq!(size_of::<drmModePlane>(), 56);
        assert_eq!(offset_of!(drmModePlane, formats), 8);
        assert_eq!(offset_of!(drmModePlane, plane_id), 16);
        assert_eq!(offset_of!(drmModePlane, possible_crtcs), 44);
        assert_eq!(size_of::<drmModeObjectProperties>(), 24);
        assert_eq!(offset_of!(drmModeObjectProperties, props), 8);
        assert_eq!(offset_of!(drmModeObjectProperties, prop_values), 16);
        assert_eq!(size_of::<drmModePropertyRes>(), 88);
        assert_eq!(offset_of!(drmModePropertyRes, name), 8);
        assert_eq!(offset_of!(drmModePropertyRes, count_values), 40);
        assert_eq!(offset_of!(drmModePropertyRes, values), 48);
        assert_eq!(offset_of!(drmModePropertyRes, enums), 64);
        assert_eq!(offset_of!(drmModePropertyRes, blob_ids), 80);
        assert_eq!(size_of::<drmModePropertyBlobRes>(), 16);
        assert_eq!(offset_of!(drmModePropertyBlobRes, length), 4);
        assert_eq!(offset_of!(drmModePropertyBlobRes, data), 8);
    }

    #[cfg(target_pointer_width = "32")]
    #[test]
    fn the_structures_with_pointers_have_the_layout_of_the_library_on_32_bits() {
        assert_eq!(size_of::<drmModeRes>(), 48);
        assert_eq!(offset_of!(drmModeRes, connectors), 20);
        assert_eq!(offset_of!(drmModeRes, min_width), 32);
        assert_eq!(size_of::<drmModeConnector>(), 60);
        assert_eq!(offset_of!(drmModeConnector, modes), 36);
        assert_eq!(offset_of!(drmModeConnector, encoders), 56);
        assert_eq!(size_of::<DrmEventContext>(), 20);
        assert_eq!(size_of::<drmModePlaneRes>(), 8);
        assert_eq!(size_of::<drmModePlane>(), 44);
        assert_eq!(size_of::<drmModeObjectProperties>(), 12);
        assert_eq!(size_of::<drmModePropertyBlobRes>(), 12);
    }

    #[test]
    fn the_handle_of_a_buffer_object_is_a_union_of_eight_bytes() {
        assert_eq!(size_of::<GbmBoHandle>(), 8);
        let handle = GbmBoHandle { u64: 0x1_0000_0007 };
        // SAFETY: every field of the union is plain data of the same storage.
        assert_eq!(unsafe { handle.u32 }, 7);
    }

    #[test]
    fn the_flags_and_the_format_have_the_values_of_the_headers() {
        // GBM_FORMAT_XRGB8888 of gbm.h: __gbm_fourcc_code('X', 'R', '2', '4').
        assert_eq!(gbm_color_formats::GBM_FORMAT_XRGB8888, 0x3432_5258);
        assert_eq!(gbm_color_formats::GBM_FORMAT_ARGB8888, 0x3432_5241);
        assert_eq!(gbm_color_formats::GBM_FORMAT_XBGR8888, 0x3432_4258);
        assert_eq!(gbm_color_formats::GBM_FORMAT_ABGR8888, 0x3432_4241);
        assert_eq!((GbmBoFlags::GBM_BO_USE_SCANOUT | GbmBoFlags::GBM_BO_USE_RENDERING).0, 5);
        assert_eq!(GbmBoFlags::GBM_BO_USE_CURSOR_64X64, GbmBoFlags::GBM_BO_USE_CURSOR);
        assert_eq!(DrmModePageFlip::EVENT.0, 1);
        assert_eq!(DrmModeType::DRM_MODE_TYPE_CLOCK_C.0, 3);
        assert!((DrmModeType::DRM_MODE_TYPE_PREFERRED | DrmModeType::DRM_MODE_TYPE_DRIVER)
            .has_all_flags(DrmModeType::DRM_MODE_TYPE_PREFERRED));
        assert!(!DrmModeType::DRM_MODE_TYPE_DRIVER.has_all_flags(DrmModeType::DRM_MODE_TYPE_PREFERRED));
        assert_eq!(DrmModeConnection::DRM_MODE_CONNECTED.0, 1);
        assert_eq!(DrmModeSubPixel::DRM_MODE_SUBPIXEL_NONE.0, 6);
        assert_eq!(drm_client_cap::DRM_CLIENT_CAP_UNIVERSAL_PLANES, 2);
        assert_eq!(drm_client_cap::DRM_CLIENT_CAP_ATOMIC, 3);
        assert_eq!(drm_atomic_flags::DRM_MODE_ATOMIC_TEST_ONLY, 0x0100);
        assert_eq!(drm_atomic_flags::DRM_MODE_ATOMIC_NONBLOCK, 0x0200);
        assert_eq!(drm_atomic_flags::DRM_MODE_ATOMIC_ALLOW_MODESET, 0x0400);
        assert_eq!(drm_plane_type::DRM_PLANE_TYPE_PRIMARY, 1);
        assert_eq!(drm_plane_type::DRM_PLANE_TYPE_CURSOR, 2);
    }
}
