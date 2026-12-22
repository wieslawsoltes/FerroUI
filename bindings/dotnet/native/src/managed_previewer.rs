//! The previewer of an application of .NET. FerroUI reads what the designer starts it with, has the connection to the designer, the page of the `html` method
//! and the window without a screen (`ferroui_designer_support::remote`), so that no message and no frame passes .NET. .NET loads the application and each
//! document, as both are its own, and says how that went.

use crate::managed::for_call;
use crate::managed_media::{give, guarded};
use ferroui_base::threading::{Dispatcher, DispatcherPriority};
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT};
use ferroui_capi_base::memory::FerroSlice;
use ferroui_capi_base::opaque;
use ferroui_controls::{AppBuilder, Window};
use ferroui_designer_support::remote::{methods, usage, CommandLineArgs, PreviewerWindowingPlatform, TransportError};
use ferroui_designer_support::{set_render_scaling, size_to_content};
use ferroui_remote_protocol::designer::{ExceptionDetails, StartDesignerSessionMessage, UpdateXamlMessage, UpdateXamlResultMessage};
use ferroui_remote_protocol::viewport::{ClientRenderInfoMessage, ClientSupportedPixelFormatsMessage, ClientViewportAllocatedMessage};
use ferroui_remote_protocol::{exception_handler, message_handler, IFerroRemoteTransportConnection, Message};
use std::ffi::c_char;
use std::sync::{Arc, OnceLock};

/// What a designer calls the method that sends it frames, which FerroUI has its own name for.
const FRAMES: &str = "avalonia-remote";

/// What the previewer has .NET do.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PreviewerCalls {
    /// Shows a document in the place of the one before: its text, the path of the assembly it is from, and its path in the project, each with its length;
    /// what the designer does not say is null. UI thread.
    pub show: unsafe extern "C" fn(*const u8, i64, *const u8, i64, *const u8, i64),
    /// Ends the program, as the connection to the designer has: the text of the error, and its length. Any thread.
    pub end: unsafe extern "C" fn(*const u8, i64),
}

static CALLS: OnceLock<PreviewerCalls> = OnceLock::new();

/// Sets what the previewer has .NET do. Once, before it starts.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_previewer_calls(calls: *const PreviewerCalls) {
    // SAFETY: the caller's.
    let _ = CALLS.set(unsafe { *calls });
}

/// What the designer started the program with, and the connection to it.
struct Previewer {
    arguments: CommandLineArgs,
    transport: Arc<dyn IFerroRemoteTransportConnection>,
}

impl Previewer {
    /// Connects to the designer the arguments name. The error is what a user reads.
    fn new(arguments: &[String]) -> Result<Self, String> {
        let refused = || usage().replace(methods::FERRO_REMOTE, FRAMES).replace("FerroUI.Remote.Protocol", "Avalonia.Remote.Protocol");
        let mut arguments = CommandLineArgs::parse(arguments).map_err(|_| refused())?;
        let mut transport = arguments.connect().map_err(|error| match error {
            TransportError::Usage => refused(),
            TransportError::Failed(error) => error,
        })?;
        if arguments.method == FRAMES {
            arguments.method = methods::FERRO_REMOTE.to_owned();
        }
        if arguments.method == methods::HTML {
            transport = arguments.html_transport(transport)?;
        }
        Ok(Self { arguments, transport })
    }
}

/// The previewer a designer starts with these arguments, which have a zero after each, with its connection to the designer; 0 where they are not those of a
/// previewer or there is no connection, which the error output says. Any thread.
///
/// # Safety
/// `arguments` has `arguments_length` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_previewer(arguments: *const c_char, arguments_length: i64) -> FerroHandle {
    // SAFETY: the caller's.
    let Ok(arguments) = (unsafe { shim::text(arguments, arguments_length) }) else { return 0 };
    guarded(0, || {
        let mut arguments: Vec<String> = arguments.split('\0').map(str::to_owned).collect();
        arguments.pop();
        Previewer::new(&arguments).map_or_else(
            |error| {
                eprintln!("{error}");
                0
            },
            opaque::insert_value,
        )
    })
}

/// The path of the application a previewer shows documents of. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_previewer_program(previewer: FerroHandle, out: *mut FerroSlice) -> FerroStatus {
    let mut path = Vec::new();
    let status = shim::run(|| {
        path = opaque::with::<Previewer, _>(previewer, |previewer| Ok(previewer.arguments.app_path.clone().unwrap_or_default()))?.into_bytes();
        Ok(())
    });
    if status < 0 {
        return status;
    }
    // SAFETY: the caller's.
    unsafe { give(path, out) }
}

/// Whether a previewer shows its documents in windows of Windows, which the designer places itself, and not as frames. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_previewer_has_windows(previewer: FerroHandle) -> bool {
    opaque::with::<Previewer, _>(previewer, |previewer| Ok(previewer.arguments.method == methods::WIN32)).unwrap_or(false)
}

/// Listens to the designer from now on, and tells it that the application is there, whose platform is set up. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_previewer_start(previewer: FerroHandle) -> FerroStatus {
    shim::run(|| {
        shim::ui()?;
        let calls = *for_call(CALLS.get()).ok_or_else(|| shim::fault(FERRO_INVALID_ARGUMENT, "nobody shows the documents of the previewer"))?;
        let (transport, session_id) =
            opaque::with::<Previewer, _>(previewer, |previewer| Ok((previewer.transport.clone(), previewer.arguments.session_id.clone())))?;
        let dispatcher = Dispatcher::ui_thread();
        transport.on_message(message_handler(move |_, message| {
            let message = message.clone();
            dispatcher.post(move || heard(calls, &message), DispatcherPriority::DEFAULT);
        }));
        transport.on_exception(exception_handler(move |_, error| {
            let error = error.to_string();
            // SAFETY: the text lives until the call returns.
            unsafe { (calls.end)(error.as_ptr(), error.len() as i64) };
        }));
        transport.start();
        println!("Sending StartDesignerSessionMessage");
        transport.send(Arc::new(StartDesignerSessionMessage { session_id: Some(session_id) }));
        Ok(())
    })
}

/// What the designer says: what tells how it shows a window goes to every window that is made from then on, and .NET shows a document. The window that is
/// there hears its connection itself.
fn heard(calls: PreviewerCalls, message: &Message) {
    if message.is::<ClientSupportedPixelFormatsMessage>() || message.is::<ClientRenderInfoMessage>() || message.is::<ClientViewportAllocatedMessage>() {
        PreviewerWindowingPlatform::set_pre_flight_message(message.clone());
    } else if let Some(document) = message.downcast_ref::<UpdateXamlMessage>() {
        let of = |text: &Option<String>| text.as_ref().map_or((std::ptr::null(), 0), |text| (text.as_ptr(), text.len() as i64));
        let (xaml, assembly, path) = (of(&document.xaml), of(&document.assembly_path), of(&document.xaml_file_project_path));
        // SAFETY: the texts live until the call returns.
        unsafe { (calls.show)(xaml.0, xaml.1, assembly.0, assembly.1, path.0, path.1) };
    }
}

/// Tells the designer how the last document went: the handle of the window that shows it, or the text of the error, with the class and the message of the
/// exception and the line and the position it names, which are negative where it names none. Any thread.
///
/// # Safety
/// Each text has the bytes of UTF-8 its length says, or is null.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_avalonia_previewer_answer(
    previewer: FerroHandle, window: *const c_char, window_length: i64, error: *const c_char, error_length: i64, exception: *const c_char, exception_length: i64,
    message: *const c_char, message_length: i64, line_number: i32, line_position: i32,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for each.
        let of = |text: *const c_char, length| (!text.is_null()).then(|| unsafe { shim::text(text, length) }.map(str::to_owned)).transpose();
        let error = of(error, error_length)?;
        let exception = error.is_some().then_some(ExceptionDetails {
            exception_type: of(exception, exception_length)?,
            message: of(message, message_length)?,
            line_number: Some(line_number).filter(|line| *line >= 0),
            line_position: Some(line_position).filter(|position| *position >= 0),
        });
        let answer = UpdateXamlResultMessage { error, handle: of(window, window_length)?, exception };
        let transport = opaque::with::<Previewer, _>(previewer, |previewer| Ok(previewer.transport.clone()))?;
        transport.send(Arc::new(answer));
        Ok(())
    })
}

/// Gives the window of a document what it has before it is shown: the scaling of the one before, until the designer says another, and the size of its content
/// where the document gives it none. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_previewed_window(window: FerroHandle, scaling: f64) -> FerroStatus {
    shim::run(|| {
        let window = shim::object::<Window>(window)?;
        set_render_scaling(&window, scaling);
        size_to_content(&window);
        Ok(())
    })
}

/// The platform of the previewer `previewer` is the handle of: the window whose frames go to the designer, or none for a method there is not.
pub(crate) fn used_by(builder: AppBuilder, previewer: FerroHandle) -> Outcome<AppBuilder> {
    let transport = opaque::with::<Previewer, _>(previewer, |previewer| {
        Ok([methods::FERRO_REMOTE, methods::HTML].contains(&previewer.arguments.method.as_str()).then(|| previewer.transport.clone()))
    })?;
    Ok(match transport {
        Some(transport) => builder.use_windowing_subsystem(move || PreviewerWindowingPlatform::initialize(transport.clone()), ""),
        None => builder,
    })
}
