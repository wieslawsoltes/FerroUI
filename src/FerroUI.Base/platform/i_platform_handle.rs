use raw_window_handle::{
    AndroidDisplayHandle, AndroidNdkWindowHandle, AppKitDisplayHandle, AppKitWindowHandle,
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, UiKitDisplayHandle, UiKitWindowHandle, WaylandWindowHandle,
    WebDisplayHandle, WebWindowHandle, Win32WindowHandle, WindowsDisplayHandle, WindowHandle,
    XlibWindowHandle,
};
use std::any::Any;
use std::ffi::{c_ulong, c_void};
use std::num::NonZeroIsize;
use std::ptr::NonNull;

/// A native control handle that can be destroyed.
pub trait INativeControlHostDestroyableControlHandle: IPlatformHandle {
    /// Destroys the underlying native control handle.
    fn destroy(&self);
}

/// Represents a platform-specific handle with optional `raw-window-handle` 0.6 interop.
pub trait IPlatformHandle {
    /// Gets the handle (a native pointer or identifier).
    fn handle(&self) -> isize;

    /// Gets an optional string that describes what `handle` represents.
    fn handle_descriptor(&self) -> Option<&str>;

    /// Lets backends recover the concrete handle type.
    fn as_any(&self) -> &dyn Any;

    /// Whether this handle is equal to `other`.
    ///
    /// The default is identity: a handle is only equal to itself. Value-like
    /// handles (see [`PlatformHandle`](super::PlatformHandle)) compare their
    /// contents.
    fn equals(&self, other: &dyn IPlatformHandle) -> bool {
        std::ptr::addr_eq(self as *const Self, other as *const dyn IPlatformHandle)
    }

    /// The handle as the handle of a native control that can be destroyed,
    /// if it is one (C# `handle as INativeControlHostDestroyableControlHandle`).
    /// An implementation of that contract returns itself.
    fn as_native_control_host_destroyable_control_handle(
        &self,
    ) -> Option<&dyn INativeControlHostDestroyableControlHandle> {
        None
    }

    /// Returns a `raw-window-handle` 0.6 [`RawWindowHandle`] for this native handle when
    /// representable.
    ///
    /// Platform backends that carry richer metadata (e.g. X11 visual IDs, Win32 `HINSTANCE`,
    /// Wayland `wl_surface*`, or `CAMetalLayer`) may override this method; the default maps
    /// standard FerroUI handle descriptors (`"XID"`, `"HWND"`, `"NSView"`, `"UIView"`,
    /// `"ANativeWindow"`, `"wl_surface"`, `"Canvas"`).
    fn raw_window_handle(&self) -> Option<RawWindowHandle> {
        default_raw_window_handle(self.handle(), self.handle_descriptor())
    }

    /// Returns a `raw-window-handle` 0.6 [`RawDisplayHandle`] for this native handle when
    /// representable.
    ///
    /// Backends that own an explicit display connection pointer (X11 `Display*`, Wayland
    /// `wl_display*`, DRM fd, GBM device) override this method; stateless display targets
    /// (Windows, AppKit, UIKit, Android, Web) are derived automatically from the descriptor.
    fn raw_display_handle(&self) -> Option<RawDisplayHandle> {
        default_raw_display_handle(self.handle_descriptor())
    }
}

/// Derives a [`RawWindowHandle`] from a FerroUI `(handle, descriptor)` pair.
pub fn default_raw_window_handle(handle: isize, descriptor: Option<&str>) -> Option<RawWindowHandle> {
    if handle == 0 {
        return None;
    }
    match descriptor? {
        "XID" => Some(RawWindowHandle::Xlib(XlibWindowHandle::new(handle as usize as c_ulong))),
        "HWND" => NonZeroIsize::new(handle).map(|hwnd| RawWindowHandle::Win32(Win32WindowHandle::new(hwnd))),
        "NSView" => NonNull::new(handle as *mut c_void).map(|ptr| RawWindowHandle::AppKit(AppKitWindowHandle::new(ptr))),
        "UIView" => NonNull::new(handle as *mut c_void).map(|ptr| RawWindowHandle::UiKit(UiKitWindowHandle::new(ptr))),
        "ANativeWindow" => {
            NonNull::new(handle as *mut c_void).map(|ptr| RawWindowHandle::AndroidNdk(AndroidNdkWindowHandle::new(ptr)))
        }
        "wl_surface" => {
            NonNull::new(handle as *mut c_void).map(|ptr| RawWindowHandle::Wayland(WaylandWindowHandle::new(ptr)))
        }
        "Canvas" => Some(RawWindowHandle::Web(WebWindowHandle::new(handle as u32))),
        _ => None,
    }
}

/// Derives a stateless [`RawDisplayHandle`] from a FerroUI handle descriptor.
pub fn default_raw_display_handle(descriptor: Option<&str>) -> Option<RawDisplayHandle> {
    match descriptor? {
        "HWND" => Some(RawDisplayHandle::Windows(WindowsDisplayHandle::new())),
        "NSView" => Some(RawDisplayHandle::AppKit(AppKitDisplayHandle::new())),
        "UIView" => Some(RawDisplayHandle::UiKit(UiKitDisplayHandle::new())),
        "ANativeWindow" => Some(RawDisplayHandle::Android(AndroidDisplayHandle::new())),
        "Canvas" => Some(RawDisplayHandle::Web(WebDisplayHandle::new())),
        _ => None,
    }
}

/// Borrowed bridge adapting any [`IPlatformHandle`] to `raw-window-handle` 0.6
/// [`HasWindowHandle`] and [`HasDisplayHandle`].
pub struct PlatformRawHandle<'a>(pub &'a dyn IPlatformHandle);

impl HasWindowHandle for PlatformRawHandle<'_> {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = self.0.raw_window_handle().ok_or(HandleError::Unavailable)?;
        // SAFETY: the borrowed handle stays alive for at least `'a`, matching the returned
        // `WindowHandle<'_>` lifetime.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

impl HasDisplayHandle for PlatformRawHandle<'_> {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        let raw = self.0.raw_display_handle().ok_or(HandleError::Unavailable)?;
        // SAFETY: the borrowed display handle stays alive for at least `'a`.
        Ok(unsafe { DisplayHandle::borrow_raw(raw) })
    }
}
