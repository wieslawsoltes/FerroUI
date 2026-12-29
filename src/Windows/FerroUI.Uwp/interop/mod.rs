//! The interfaces of the Windows Runtime the host calls and implements
//! (`uwp.idl`), and what it needs around them: string handles and
//! activation (`win_rt`), the delegates it hands to the system
//! (`delegates`).
//!
//! The bindings are generated from `uwp.idl` by the MicroCom generator in
//! the build script of the crate, as those of the WinUI integration are
//! (docs/porting/winui.md, section 3.1). They are values and vtable calls,
//! so they compile on every host; what calls the system is Windows only.

#![allow(non_camel_case_types)]

#[allow(
    clippy::all,
    non_snake_case,
    non_upper_case_globals,
    dead_code,
    missing_docs,
    unused_unsafe,
    unsafe_op_in_unsafe_fn
)]
mod uwp {
    include!(concat!(env!("OUT_DIR"), "/uwp.rs"));
}

#[cfg_attr(not(windows), allow(unused_imports))]
pub use uwp::*;

/// What an object of the host answers as an `IInspectable`: the
/// identifiers of the interfaces it names, its class name, base trust.
#[cfg(windows)]
macro_rules! inspectable {
    ($type:ty, $class_name:expr, [$($interface:ty),* $(,)?]) => {
        impl $crate::interop::IInspectableImpl for $type {
            fn get_iids(
                &self,
                iid_count: *mut u32,
                iids: *mut *mut ::ferroui_microcom::Guid,
            ) -> Result<(), ::ferroui_microcom::HResult> {
                // SAFETY: these are the out parameters of the WinRT call.
                unsafe {
                    $crate::interop::win_rt::iids(
                        &[$(<$interface as ::ferroui_microcom::Interface>::IID),*],
                        iid_count,
                        iids,
                    )
                }
            }

            fn get_runtime_class_name(&self) -> Result<isize, ::ferroui_microcom::HResult> {
                $crate::interop::win_rt::runtime_class_name($class_name)
            }

            fn get_trust_level(&self) -> Result<$crate::interop::TrustLevel, ::ferroui_microcom::HResult> {
                Ok($crate::interop::TrustLevel::BaseTrust)
            }
        }
    };
}

#[cfg(windows)]
pub(crate) mod delegates;
pub(crate) mod win_rt;

#[cfg(test)]
mod interop_tests;
