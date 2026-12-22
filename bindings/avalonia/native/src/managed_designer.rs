//! The transport of the previewer over a web page for .NET: FerroUI.DesignerSupport has the page, its server, the frames and the input. The
//! connection to the designer is an object of .NET, which gets what the transport has to say there; the messages it has for the application go
//! past this.

use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus};
use ferroui_capi_base::opaque;
use ferroui_designer_support::remote::html_transport::HtmlWebSocketTransport;
use ferroui_remote_protocol::metsys_bson::{BinaryReader, Deserializer, Serializer, Type, Value, ValueRef};
use ferroui_remote_protocol::viewport::FrameMessage;
use ferroui_remote_protocol::{message_handler, DefaultMessageTypeResolver, Delegate, ExceptionHandler, HandlerToken, IFerroRemoteTransportConnection, IMessageTypeResolver, Message, MessageHandler, Task, Uuid};
use std::ffi::{c_char, c_void};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

/// What hears a message: the object of .NET, whether the message is for the designer and not for the application, its class (the 16 bytes of
/// the `Guid`), and its BSON. Any thread.
type Hear = unsafe extern "C" fn(owner: *mut c_void, is_for_designer: bool, class: *const u8, document: *const u8, length: i64);

/// The object of .NET that hears the messages.
#[derive(Clone, Copy)]
struct Heard(Hear, *mut c_void);

// SAFETY: a function and the handle .NET gave with it, which it takes on every thread.
unsafe impl Send for Heard {}
// SAFETY: as above.
unsafe impl Sync for Heard {}

/// The identifiers of the classes of the messages.
static CLASSES: LazyLock<DefaultMessageTypeResolver> = LazyLock::new(|| DefaultMessageTypeResolver::new(&[]));

impl Heard {
    fn tell(self, is_for_designer: bool, message: &Message) {
        let Some((class, document)) = written(message) else { return };
        // SAFETY: the class and the document live until the call returns, and .NET keeps the object for the time of the transport.
        unsafe { (self.0)(self.1, is_for_designer, class.as_ptr(), document.as_ptr(), document.len() as i64) };
    }
}

/// The class of a message, the 16 bytes of the `Guid`, and its BSON. None for one no other side can read.
pub(crate) fn written(message: &Message) -> Option<([u8; 16], Vec<u8>)> {
    let class = CLASSES.get_guid(message.get_type()).ok()?;
    Some((class.to_bytes_le(), Serializer::serialize_object(ValueRef::Object(&**message)).ok()?))
}

/// The message that was [`written`]; none where its class is one of the application.
pub(crate) fn read(class: &[u8], document: &[u8]) -> Outcome<Option<Message>> {
    let class = Uuid::from_slice_le(class).map_err(|error| shim::failed_display(&error))?;
    let Ok(class) = CLASSES.get_by_guid(class) else { return Ok(None) };
    let message = Deserializer::deserialize_type(&mut BinaryReader::new(document), &Type::Class(class), None).map_err(|error| shim::failed_display(&error))?;
    Ok(if let Value::Object(message) = message { Some(Arc::from(message)) } else { None })
}

/// The connection to the designer, which is an object of .NET: that starts it, and hears what comes from there itself.
pub(crate) struct Designer {
    send: Box<dyn Fn(&Message) + Send + Sync>,
    messages: Mutex<Delegate<Message>>,
}

impl Designer {
    /// The connection whose object of .NET sends a message with `send`.
    pub(crate) fn new(send: impl Fn(&Message) + Send + Sync + 'static) -> Arc<Self> {
        Arc::new(Self { send: Box::new(send), messages: Mutex::default() })
    }

    /// Tells FerroUI of a message from there. Any thread.
    pub(crate) fn hear(&self, message: &Message) {
        let handlers = self.messages.lock().unwrap_or_else(PoisonError::into_inner).snapshot();
        for handler in handlers {
            handler(self, message);
        }
    }
}

impl IFerroRemoteTransportConnection for Designer {
    fn dispose(&self) {}

    fn send(&self, data: Message) -> Task {
        (self.send)(&data);
        Task::completed()
    }

    fn on_message(&self, handler: MessageHandler) -> HandlerToken {
        self.messages.lock().unwrap_or_else(PoisonError::into_inner).add(handler)
    }

    fn remove_on_message(&self, token: HandlerToken) {
        self.messages.lock().unwrap_or_else(PoisonError::into_inner).remove(token);
    }

    fn on_exception(&self, _handler: ExceptionHandler) -> HandlerToken {
        // An error of the connection is an exception of .NET, which the application gets from there. The token is one nobody removes.
        self.on_message(message_handler(|_, _| {}))
    }

    fn remove_on_exception(&self, token: HandlerToken) {
        self.remove_on_message(token);
    }

    fn start(&self) {}
}

/// Serves the page of the previewer at an address, and tells `hear` where once it does. Any thread.
///
/// # Safety
/// `address` has `length` bytes of UTF-8, and `hear` takes `owner` on every thread for as long as the transport is there.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_html_transport(address: *const c_char, length: i64, hear: Hear, owner: *mut c_void, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (address, out) = unsafe { (shim::text(address, length)?, shim::out(out)?) };
        let heard = Heard(hear, owner);
        let designer = Designer::new(move |message| heard.tell(true, message));
        let transport = HtmlWebSocketTransport::new(designer, &shim::parsed(address)?).map_err(|error| shim::failed_display(&error))?;
        transport.on_message(message_handler(move |_, message| heard.tell(false, message)));
        out.set(opaque::insert_value::<Arc<HtmlWebSocketTransport>>(transport));
        Ok(())
    })
}

/// The next frame of the page. Any thread.
///
/// # Safety
/// `data` has `data_length` bytes.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_avalonia_html_transport_frame(
    transport: FerroHandle,
    sequence_id: i64,
    width: i32,
    height: i32,
    stride: i32,
    dpi_x: f64,
    dpi_y: f64,
    data: *const u8,
    data_length: i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let data = unsafe { shim::slice(data, data_length) }?;
        let frame = FrameMessage { sequence_id, data: Some(data.to_vec()), width, height, stride, dpi_x, dpi_y, ..FrameMessage::default() };
        opaque::with::<Arc<HtmlWebSocketTransport>, _>(transport, |transport| {
            transport.send(Arc::new(frame));
            Ok(())
        })
    })
}

/// Tells the application what the page takes, or ends the server and its socket. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_html_transport_run(transport: FerroHandle, is_on: bool) -> FerroStatus {
    shim::run(|| {
        opaque::with::<Arc<HtmlWebSocketTransport>, _>(transport, |transport| {
            if is_on {
                transport.start();
            } else {
                transport.dispose();
            }
            Ok(())
        })
    })
}
