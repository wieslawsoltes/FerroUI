//! The previewer of an application of .NET: .NET loads the application and the document, and FerroUI has the window it is shown in
//! (`ferroui_designer_support::remote::PreviewerWindowingPlatform`). What the window has to say to the designer, its frames before all, goes
//! over a connection that is an object of .NET, and what the designer says comes from there.

use crate::managed_designer::{read, written, Designer};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_capi_base::opaque;
use ferroui_controls::AppBuilder;
use ferroui_designer_support::remote::PreviewerWindowingPlatform;
use ferroui_remote_protocol::viewport::{ClientRenderInfoMessage, ClientSupportedPixelFormatsMessage, ClientViewportAllocatedMessage, FrameMessage};
use ferroui_remote_protocol::Message;
use std::ffi::c_void;
use std::sync::Arc;

/// What sends a message to the designer: the connection, the class of the message (the 16 bytes of the `Guid`), and its BSON. UI thread.
type Say = unsafe extern "C" fn(owner: *mut c_void, class: *const u8, document: *const u8, length: i64);

/// What sends a frame to the designer: the connection, and the members of the message with the pixels as they are. UI thread.
type Show = unsafe extern "C" fn(owner: *mut c_void, sequence_id: i64, format: i32, width: i32, height: i32, stride: i32, dpi_x: f64, dpi_y: f64, data: *const u8, length: i64);

/// The connection of .NET.
#[derive(Clone, Copy)]
struct Heard(Say, Show, *mut c_void);

// SAFETY: functions and the handle .NET gave with them, which they take on every thread.
unsafe impl Send for Heard {}
// SAFETY: as above.
unsafe impl Sync for Heard {}

impl Heard {
    fn tell(self, message: &Message) {
        let Self(say, show, owner) = self;
        if let Some(frame) = message.downcast_ref::<FrameMessage>() {
            let data = frame.data.as_deref().unwrap_or_default();
            // SAFETY: the pixels live until the call returns, and .NET keeps the connection.
            unsafe { show(owner, frame.sequence_id, frame.format as i32, frame.width, frame.height, frame.stride, frame.dpi_x, frame.dpi_y, data.as_ptr(), data.len() as i64) };
        } else if let Some((class, document)) = written(message) {
            // SAFETY: the class and the document live until the call returns, and .NET keeps the connection.
            unsafe { say(owner, class.as_ptr(), document.as_ptr(), document.len() as i64) };
        }
    }
}

/// The connection of a previewer, which its platform is started with (`FERRO_WINDOWING_PREVIEWER`). Any thread.
///
/// # Safety
/// `say` and `show` take `owner` on every thread until the process ends.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_previewer(say: Say, show: Show, owner: *mut c_void, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        let heard = Heard(say, show, owner);
        out.set(opaque::insert_value::<Arc<Designer>>(Designer::new(move |message| heard.tell(message))));
        Ok(())
    })
}

/// Tells the window of a message from the designer, by its class (the 16 bytes of the `Guid`) and its BSON. What says how the designer shows
/// the window goes to the next ones as well. Any thread.
///
/// # Safety
/// `class` has `class_length` bytes, and `document` has `document_length`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_previewer_message(
    previewer: FerroHandle,
    class: *const u8,
    class_length: i64,
    document: *const u8,
    document_length: i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (class, document) = unsafe { (shim::slice(class, class_length)?, shim::slice(document, document_length)?) };
        let designer = opaque::with::<Arc<Designer>, _>(previewer, |designer| Ok(designer.clone()))?;
        let Some(message) = read(class, document)? else { return Ok(()) };
        if message.is::<ClientSupportedPixelFormatsMessage>() || message.is::<ClientRenderInfoMessage>() || message.is::<ClientViewportAllocatedMessage>() {
            let message = message.clone();
            Dispatcher::ui_thread().post(move || PreviewerWindowingPlatform::set_pre_flight_message(message), DispatcherPriority::DEFAULT);
        }
        designer.hear(&message);
        Ok(())
    })
}

/// Gives the window of the document that is previewed its scaling, before the designer says one. Nothing happens where there is none. UI thread
/// only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_previewer_render_scaling(scaling: f64) -> FerroStatus {
    shim::run(|| {
        PreviewerWindowingPlatform::set_render_scaling(scaling);
        Ok(())
    })
}

/// The platform of the previewer whose connection `previewer` is the handle of.
pub(crate) fn used_by(builder: AppBuilder, previewer: FerroHandle) -> Outcome<AppBuilder> {
    let designer = opaque::with::<Arc<Designer>, _>(previewer, |designer| Ok(designer.clone()))?;
    Ok(builder.use_windowing_subsystem(move || PreviewerWindowingPlatform::initialize(designer.clone()), ""))
}
