//! Direct3D 11 and DXGI: the COM interfaces (generated from `directx.idl`
//! by the MicroCom generator in the build script of the crate), the
//! enumerations and structures the reference declares beside them, and the
//! two functions that create a factory and a device.
//!
//! The bindings are values and vtable calls, so they compile on every host;
//! the functions of the system are Windows only.

#![allow(non_camel_case_types)]

mod composition_swapchain_render_target;
mod direct_x_enums;
mod direct_x_structs;
#[cfg(windows)]
mod direct_x_unmanaged_methods;
mod dxgi_connection;
#[cfg(windows)]
mod dxgi_render_target;
#[cfg(windows)]
mod dxgi_swapchain_window;
mod hdr_swapchain;
mod i_direct3_d11_texture_platform_surface;

#[allow(
    clippy::all,
    non_snake_case,
    non_upper_case_globals,
    dead_code,
    missing_docs,
    unused_unsafe,
    unsafe_op_in_unsafe_fn
)]
mod directx {
    include!(concat!(env!("OUT_DIR"), "/directx.rs"));
}

pub use composition_swapchain_render_target::{
    inverse_scale_transform, DXGI_MATRIX_3X2_F, IDXGI_SWAP_CHAIN3_GUID, SET_MATRIX_TRANSFORM_SLOT,
};
#[cfg(windows)]
pub(crate) use composition_swapchain_render_target::CompositionSwapchainRenderTarget;
#[cfg(windows)]
pub use composition_swapchain_render_target::{CompositionSwapchainSurface, ISwapchainVisualHost};
pub use direct_x_enums::*;
pub use direct_x_structs::*;
#[cfg(windows)]
pub use direct_x_unmanaged_methods::DirectXUnmanagedMethods;
pub use directx::*;
#[cfg(windows)]
pub(crate) use dxgi_connection::DxgiConnection;
pub use hdr_swapchain::*;
pub use i_direct3_d11_texture_platform_surface::*;
