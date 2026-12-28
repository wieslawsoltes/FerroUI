//! The clipboards of a window that has a platform in .NET: the controls of FerroUI cut, copy and paste with those, as the ones of .NET do. What is
//! asked of one goes to .NET with its number (`FERRO_ASKS_*`), and the answer comes as that for the value of a format
//! ([`crate::managed_services::ferro_avalonia_data_answer`]).

use crate::managed::{for_call, peer_data};
use crate::managed_services::{
    data_for_net, Question, Told, FERRO_ASKS_CLEAR, FERRO_ASKS_FLUSH, FERRO_ASKS_SET_DATA, FERRO_ASKS_TRY_GET_DATA, FERRO_ASKS_TRY_GET_IN_PROCESS_DATA,
};
use ferroui_base::input::platform::{ClipboardError, ClipboardType, IClipboard, IPlatformClipboardManagerImpl};
use ferroui_base::input::{IAsyncDataTransfer, LocalBoxFuture};
use ferroui_base::interactivity::IRoutedEventArgs;
use ferroui_base::{Upcast, Visual, WeakRef};
use ferroui_capi::shim;
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_controls::{PastingFromClipboardEventArgs, TopLevel};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::OnceLock;

/// What .NET does with the clipboards of a window.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ClipboardCalls {
    /// Whether the window has a clipboard of a type.
    pub has: unsafe extern "C" fn(*mut c_void, i32) -> bool,
    /// Has the clipboard of a type do what `FERRO_ASKS_*` says, and answers the question at once or later: the window, the type, what is asked, the
    /// number of the data with the formats of its items and their length, and the question.
    pub ask: unsafe extern "C" fn(*mut c_void, i32, i32, i64, *const u8, i64, i64),
}

static CALLS: OnceLock<ClipboardCalls> = OnceLock::new();

/// Sets what .NET does with the clipboards of a window. Once, before the first such window.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_clipboard_calls(calls: *const ClipboardCalls) {
    // SAFETY: the caller's.
    let _ = CALLS.set(unsafe { *calls });
}

/// The window has a platform in .NET, whose clipboards take the place of those of its platform in FerroUI. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_own_clipboards(window: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let window = shim::object::<TopLevel>(window)?;
        let of = |type_| Rc::new(ManagedClipboard { window: window.downgrade(), type_ });
        window.set_given_clipboards(Rc::new(ManagedClipboards([of(ClipboardType::Default), of(ClipboardType::PrimarySelection)])));
        Ok(())
    })
}

/// Whether the platform of the window has a clipboard of a type. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_has_clipboard(window: FerroHandle, kind: i32) -> bool {
    let type_ = if kind == ClipboardType::Default as i32 { ClipboardType::Default } else { ClipboardType::PrimarySelection };
    shim::object::<TopLevel>(window).is_ok_and(|window| window.try_get_clipboard(type_).is_some())
}

/// Which clipboard somebody pastes from, for .NET: 1 for that of the window, 2 for the primary selection, 0 for none.
pub(crate) fn pasted_from(args: &PastingFromClipboardEventArgs) -> i32 {
    let Some(clipboard) = args.clipboard() else { return 0 };
    let source = args.as_routed_event_args().source().and_then(|source| source.cast::<Visual>());
    let window = TopLevel::get_top_level(source.as_deref());
    let primary = window.and_then(|window| window.try_get_clipboard(ClipboardType::PrimarySelection));
    if primary.is_some_and(|primary| std::ptr::addr_eq(Rc::as_ptr(&primary), Rc::as_ptr(&clipboard))) { 2 } else { 1 }
}

/// The clipboards of a window, each with its type as the place. One is there as long as .NET has it.
struct ManagedClipboards([Rc<ManagedClipboard>; 2]);

impl IPlatformClipboardManagerImpl for ManagedClipboards {
    fn try_get_clipboard(&self, type_: ClipboardType) -> Option<Rc<dyn IClipboard>> {
        let clipboard = &self.0[type_ as usize];
        clipboard.owner().map(|_| clipboard.clone() as Rc<dyn IClipboard>)
    }
}

/// A clipboard of an application.
struct ManagedClipboard {
    window: WeakRef<TopLevel>,
    type_: ClipboardType,
}

impl ManagedClipboard {
    /// What .NET does, and the window there, when that has such a clipboard.
    fn owner(&self) -> Option<(&'static ClipboardCalls, *mut c_void)> {
        let (calls, window) = (for_call(CALLS.get())?, self.window.upgrade()?);
        let owner = peer_data((*window).upcast())?;
        // SAFETY: .NET gave the function, and the handle is there as long as the window.
        unsafe { (calls.has)(owner, self.type_ as i32) }.then_some((calls, owner))
    }

    fn ask(&self, asked: i32, data: Option<Rc<dyn IAsyncDataTransfer>>) -> LocalBoxFuture<Told> {
        let asked = self.owner().ok_or_else(|| ClipboardError::canceled("the window is closed")).and_then(|(calls, owner)| {
            let (number, formats) = data.map_or_else(|| Ok(Default::default()), data_for_net)?;
            // SAFETY: as above; the formats live through the call.
            Ok(Question::ask(|question| unsafe { (calls.ask)(owner, self.type_ as i32, asked, number, formats.as_ptr(), formats.len() as i64, question) }))
        });
        Box::pin(async move { asked?.answer().await })
    }

    /// Has the clipboard do something that gives nothing.
    fn run(&self, asked: i32, data: Option<Rc<dyn IAsyncDataTransfer>>) -> LocalBoxFuture<Result<(), ClipboardError>> {
        let told = self.ask(asked, data);
        Box::pin(async move { told.await.map(drop) })
    }

    fn get(&self, asked: i32) -> LocalBoxFuture<Result<Option<Rc<dyn IAsyncDataTransfer>>, ClipboardError>> {
        let told = self.ask(asked, None);
        Box::pin(async move { Ok(told.await?.and_then(|data| data.downcast_ref::<Rc<dyn IAsyncDataTransfer>>().cloned())) })
    }
}

impl IClipboard for ManagedClipboard {
    fn clear_async(&self) -> LocalBoxFuture<Result<(), ClipboardError>> {
        self.run(FERRO_ASKS_CLEAR, None)
    }

    fn set_data_async(&self, data_transfer: Option<Rc<dyn IAsyncDataTransfer>>) -> LocalBoxFuture<Result<(), ClipboardError>> {
        self.run(if data_transfer.is_some() { FERRO_ASKS_SET_DATA } else { FERRO_ASKS_CLEAR }, data_transfer)
    }

    fn flush_async(&self) -> LocalBoxFuture<Result<(), ClipboardError>> {
        self.run(FERRO_ASKS_FLUSH, None)
    }

    fn try_get_data_async(&self) -> LocalBoxFuture<Result<Option<Rc<dyn IAsyncDataTransfer>>, ClipboardError>> {
        self.get(FERRO_ASKS_TRY_GET_DATA)
    }

    fn try_get_in_process_data_async(&self) -> LocalBoxFuture<Result<Option<Rc<dyn IAsyncDataTransfer>>, ClipboardError>> {
        self.get(FERRO_ASKS_TRY_GET_IN_PROCESS_DATA)
    }
}
