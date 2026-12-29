//! What the host needs around the bindings to call the Windows Runtime:
//! string handles, activation, the `boolean` of the ABI and a pointer to an
//! agile object that may be handed to another thread. The functions are
//! those of the WinUI integration (`ferroui-winui`, `interop/win_rt.rs`),
//! over the same functions of the Windows backend.

use ferroui_microcom::{ComPtr, HResult, Interface};

/// A value of the ABI's `boolean` (one byte, zero or one).
pub(crate) fn to_abi(value: bool) -> u8 {
    u8::from(value)
}

/// The value of a `boolean` of the ABI: anything but zero is true.
pub(crate) fn from_abi(value: u8) -> bool {
    value != 0
}

/// A counted reference to an object of the Windows Runtime that is agile
/// (`CoreDispatcher`, the deferral of a suspension): such an object may be
/// called, and released, on any thread, so the reference may be moved to
/// and shared with another thread.
pub(crate) struct AgileComPtr<T: Interface>(ComPtr<T>);

// SAFETY: the constructor's contract: the object is agile, so its methods
// and its reference count may be used from any thread.
unsafe impl<T: Interface> Send for AgileComPtr<T> {}
// SAFETY: as above.
unsafe impl<T: Interface> Sync for AgileComPtr<T> {}

impl<T: Interface> AgileComPtr<T> {
    /// # Safety
    /// The object must be agile: callable and releasable on any thread.
    pub(crate) unsafe fn new(pointer: ComPtr<T>) -> AgileComPtr<T> {
        AgileComPtr(pointer)
    }

    pub(crate) fn get(&self) -> &ComPtr<T> {
        &self.0
    }
}

impl<T: Interface> Clone for AgileComPtr<T> {
    fn clone(&self) -> Self {
        AgileComPtr(self.0.clone())
    }
}

#[cfg(windows)]
pub(crate) use imp::*;

#[cfg(windows)]
mod imp {
    use ferroui_microcom::{ComPtr, Guid, HResult, Interface};
    use ferroui_win32::win_rt::{HStringInterop, NativeWinRTMethods};

    /// The text of a string handle a method returned, whose ownership is the
    /// caller's: the handle is deleted.
    pub(crate) fn take_string(handle: isize) -> String {
        HStringInterop::from_handle(handle, true)
            .value()
            .unwrap_or_default()
    }

    /// The text of a string handle the system hands to a method of an
    /// object of the host: the caller's, which is not deleted.
    pub(crate) fn borrowed_string(handle: isize) -> Option<String> {
        if handle == 0 {
            return None;
        }
        HStringInterop::from_handle(handle, false).value()
    }

    #[cfg_attr(not(target_arch = "x86"), link(name = "api-ms-win-core-winrt-l1-1-0", kind = "raw-dylib"))]
    #[cfg_attr(
        target_arch = "x86",
        link(name = "api-ms-win-core-winrt-l1-1-0", kind = "raw-dylib", import_name_type = "undecorated")
    )]
    extern "system" {
        fn RoGetActivationFactory(
            activatable_class_id: isize,
            iid: *const Guid,
            factory: *mut *mut std::ffi::c_void,
        ) -> i32;
        fn RoActivateInstance(
            activatable_class_id: isize,
            instance: *mut *mut std::ffi::c_void,
        ) -> i32;
    }

    /// Activates a default-constructible Windows Runtime class on this thread's apartment via
    /// `api-ms-win-core-winrt-l1-1-0!RoActivateInstance` (avoiding a `combase.dll` import).
    pub(crate) fn activate_instance<T: Interface>(class_name: &str) -> Result<ComPtr<T>, HResult> {
        let name = HStringInterop::new(Some(class_name))?;
        let mut pointer = std::ptr::null_mut();
        // SAFETY: `name` lives through the call and `pointer` is a valid out pointer.
        let result = unsafe { RoActivateInstance(name.handle(), &mut pointer) };
        if result < 0 {
            return Err(HResult(result as u32));
        }
        // SAFETY: `RoActivateInstance` returned an owning `IInspectable*` reference.
        let inspectable = unsafe { ComPtr::<ferroui_microcom::IUnknown>::from_raw(pointer.cast()) }
            .ok_or(HResult::POINTER)?;
        inspectable.cast::<T>()
    }

    /// The activation factory, or the interface of the static members, of
    /// the runtime class of the name.
    ///
    /// The thread is not initialised here, unlike
    /// `NativeWinRTMethods::create_activation_factory` of the Windows
    /// backend, which initialises a thread without an apartment as a
    /// single-threaded one when it is the UI thread: every thread of the host
    /// has its apartment already (the main thread is initialised by
    /// `run_app`, the thread of the view by the system, as an
    /// application single-threaded apartment, and the threads of the pool
    /// are in the implicit multithreaded one).
    pub(crate) fn factory<T: Interface>(class_name: &str) -> Result<ComPtr<T>, HResult> {
        let name = HStringInterop::new(Some(class_name))?;
        let iid = T::IID;
        let mut pointer = std::ptr::null_mut();
        // SAFETY: a string handle that lives through the call, an identifier
        // of this frame and the place of one pointer.
        let result = unsafe { RoGetActivationFactory(name.handle(), &iid, &mut pointer) };
        if result < 0 {
            return Err(HResult(result as u32));
        }
        // SAFETY: the call succeeded, so the pointer is the factory as the
        // interface asked for, whose reference this function owns.
        unsafe { ComPtr::<T>::from_raw(pointer.cast()) }.ok_or(HResult::POINTER)
    }

    /// What an object of the host answers to `IInspectable::GetIids`: the
    /// identifiers of its interfaces, in memory of the COM allocator, which
    /// the caller frees.
    ///
    /// # Safety
    /// Non-null output pointers must be valid for writes.
    pub(crate) unsafe fn iids(
        interfaces: &[Guid],
        iid_count: *mut u32,
        iids: *mut *mut Guid,
    ) -> Result<(), HResult> {
        use windows_sys::Win32::System::Com::CoTaskMemAlloc;
        if iid_count.is_null() || iids.is_null() {
            return Err(HResult::POINTER);
        }
        let size = std::mem::size_of_val(interfaces);
        // SAFETY: an allocation of the size of the identifiers.
        let memory = unsafe { CoTaskMemAlloc(size.max(1)) }.cast::<Guid>();
        if memory.is_null() {
            return Err(HResult(0x8007_000E)); // E_OUTOFMEMORY
        }
        // SAFETY: the block has room for every identifier and the output
        // pointers are valid for writes by the contract of this function.
        unsafe {
            std::ptr::copy_nonoverlapping(interfaces.as_ptr(), memory, interfaces.len());
            iid_count.write(interfaces.len() as u32);
            iids.write(memory);
        }
        Ok(())
    }

    /// What an object of the host answers to
    /// `IInspectable::GetRuntimeClassName`.
    pub(crate) fn runtime_class_name(name: &str) -> Result<isize, HResult> {
        NativeWinRTMethods::windows_create_string(name)
    }
}

/// The result of a call that returns a `boolean`, false on a failure.
pub(crate) fn flag(result: Result<u8, HResult>) -> bool {
    result.map(from_abi).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_boolean_of_the_abi() {
        assert_eq!(1, to_abi(true));
        assert_eq!(0, to_abi(false));
        assert!(from_abi(1));
        assert!(from_abi(0xFF));
        assert!(!from_abi(0));
        assert!(flag(Ok(1)));
        assert!(!flag(Err(HResult(0x8000_4005))));
    }
}
