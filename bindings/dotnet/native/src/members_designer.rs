//! The page of the previewer for .NET: the small server of FerroUI.DesignerSupport with its web sockets, by the rules of [`crate::members`].
//!
//! Its objects belong to no thread. Every call waits for the network where the one of the original is a task: .NET calls from a thread of its
//! pool.

use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT};
use ferroui_capi_base::opaque;
use ferroui_designer_support::remote::html_transport::{SimpleWebSocket, SimpleWebSocketHttpRequest, SimpleWebSocketHttpServer, SimpleWebSocketMessage};
use ferroui_remote_protocol::Error;
use std::collections::HashMap;
use std::ffi::c_char;
use std::net::TcpStream;
use std::sync::{Mutex, MutexGuard, PoisonError};

/// A message can be changed by the application that has it.
type Received = Mutex<SimpleWebSocketMessage>;

/// Calls a member of an object.
fn call<T: Send + Sync + 'static>(this: FerroHandle, body: impl FnOnce(&T) -> Result<(), Error>) -> FerroStatus {
    shim::run(|| opaque::with::<T, _>(this, |this| body(this).map_err(|error| shim::failed_display(&error))))
}

/// Makes an object, or finds that there is none.
///
/// # Safety
/// `out` can be written.
unsafe fn make<T: Send + Sync + 'static>(out: *mut FerroHandle, body: impl FnOnce() -> Outcome<Option<T>>) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(opaque::optional_insert_value(body()?));
        Ok(())
    })
}

/// The server at an address, which does not listen yet. Any thread.
///
/// # Safety
/// `address` has `address_length` bytes of UTF-8, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_http_server_new(address: *const c_char, address_length: i64, port: i32, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's, for both.
    unsafe {
        make(out, || {
            let address = shim::parsed(shim::text(address, address_length)?)?;
            let port = u16::try_from(port).map_err(|_| shim::fault(FERRO_INVALID_ARGUMENT, "there is no such port"))?;
            Ok(Some(SimpleWebSocketHttpServer::new(address, port)))
        })
    }
}

/// Listens. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_simple_web_socket_http_server_listen(this: FerroHandle) -> FerroStatus {
    call(this, SimpleWebSocketHttpServer::listen)
}

/// Waits for the next request. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_http_server_accept(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { make(out, || opaque::with::<SimpleWebSocketHttpServer, _>(this, |server| server.accept().map(Some).map_err(|error| shim::failed_display(&error)))) }
}

/// Stops, and ends the call that waits. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_simple_web_socket_http_server_dispose(this: FerroHandle) -> FerroStatus {
    call(this, |server: &SimpleWebSocketHttpServer| {
        server.dispose();
        Ok(())
    })
}

/// A request that came over the connection of a socket of the caller, whose headers are names and values with a zero after each. Any thread.
///
/// # Safety
/// `stream` is a socket the caller has open, and the texts have the lengths given. `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_http_request_new(
    stream: FerroHandle, path: *const c_char, path_length: i64, headers: *const c_char, headers_length: i64, out: *mut FerroHandle,
) -> FerroStatus {
    // SAFETY: the caller's, for all.
    unsafe {
        make(out, || {
            let (path, headers) = (shim::text(path, path_length)?, shim::text(headers, headers_length)?);
            let mut texts = headers.split('\0').map(str::to_owned);
            let headers: HashMap<_, _> = std::iter::from_fn(|| Some((texts.next()?, texts.next()?))).collect();
            let stream = shared(stream).map_err(|error| shim::failed_display(&error))?;
            Ok(Some(SimpleWebSocketHttpRequest::new(stream, path.to_owned(), headers)))
        })
    }
}

/// The connection of a socket somebody else has open: a socket of our own for it.
///
/// # Safety
/// The socket is open for as long as this takes.
#[cfg(unix)]
unsafe fn shared(socket: FerroHandle) -> std::io::Result<TcpStream> {
    // SAFETY: the caller's.
    unsafe { std::os::fd::BorrowedFd::borrow_raw(socket as i32) }.try_clone_to_owned().map(TcpStream::from)
}

/// The connection of a socket somebody else has open: a socket of our own for it.
///
/// # Safety
/// The socket is open for as long as this takes.
#[cfg(windows)]
unsafe fn shared(socket: FerroHandle) -> std::io::Result<TcpStream> {
    // SAFETY: the caller's.
    unsafe { std::os::windows::io::BorrowedSocket::borrow_raw(socket) }.try_clone_to_owned().map(TcpStream::from)
}

/// Nobody has a socket here.
///
/// # Safety
/// None is needed.
#[cfg(not(any(unix, windows)))]
unsafe fn shared(_socket: FerroHandle) -> std::io::Result<TcpStream> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// The headers of a request: names and values with a zero between. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_http_request_headers(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let buffer = unsafe { shim::text_out(buffer, capacity, length) }?;
        opaque::with::<SimpleWebSocketHttpRequest, _>(this, |request| {
            let texts: Vec<&str> = request.headers().iter().flat_map(|(name, value)| [name.as_str(), value.as_str()]).collect();
            buffer.set(&texts.join("\0"))
        })
    })
}

/// What a request asks for. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_http_request_path(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let buffer = unsafe { shim::text_out(buffer, capacity, length) }?;
        opaque::with::<SimpleWebSocketHttpRequest, _>(this, |request| buffer.set(request.path()))
    })
}

/// Whether a request wants a web socket. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_http_request_is_websocket_request(this: FerroHandle, out: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(opaque::with::<SimpleWebSocketHttpRequest, _>(this, |request| Ok(request.is_websocket_request()))?);
        Ok(())
    })
}

/// The protocols a request for a web socket offers, with a zero between; none are present for another one. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` bytes; `length` and `present` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_http_request_web_socket_protocols(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64, present: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (buffer, present) = unsafe { (shim::text_out(buffer, capacity, length)?, shim::out(present)?) };
        opaque::with::<SimpleWebSocketHttpRequest, _>(this, |request| {
            let protocols = request.web_socket_protocols();
            present.set(protocols.is_some());
            buffer.set(&protocols.unwrap_or_default().join("\0"))
        })
    })
}

/// Answers a request and ends its connection. Any thread.
///
/// # Safety
/// `data` has `data_count` bytes, and `content_type` has `content_type_length` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_http_request_respond(
    this: FerroHandle, code: i32, data: *const u8, data_count: i64, content_type: *const c_char, content_type_length: i64,
) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's, for both.
        let (data, content_type) = unsafe { (shim::slice(data, data_count)?, shim::text(content_type, content_type_length)?) };
        opaque::with::<SimpleWebSocketHttpRequest, _>(this, |request| request.respond(code, data, content_type).map_err(|error| shim::failed_display(&error)))
    })
}

/// Makes the connection of a request a web socket. Any thread.
///
/// # Safety
/// `protocol` has `protocol_length` bytes of UTF-8 where there is one, and `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_http_request_accept_web_socket(this: FerroHandle, has_protocol: bool, protocol: *const c_char, protocol_length: i64, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's, for both.
    unsafe {
        make(out, || {
            let protocol = if has_protocol { Some(shim::text(protocol, protocol_length)?) } else { None };
            opaque::with::<SimpleWebSocketHttpRequest, _>(this, |request| request.accept_web_socket(protocol).map(Some).map_err(|error| shim::failed_display(&error)))
        })
    }
}

/// Ends the connection of a request that has it still. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_simple_web_socket_http_request_dispose(this: FerroHandle) -> FerroStatus {
    call(this, |request: &SimpleWebSocketHttpRequest| {
        request.dispose();
        Ok(())
    })
}

/// Ends a web socket, and the call that waits for a message of it. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_simple_web_socket_dispose(this: FerroHandle) -> FerroStatus {
    call(this, |socket: &SimpleWebSocket| {
        socket.dispose();
        Ok(())
    })
}

/// Sends a text. Any thread.
///
/// # Safety
/// `text` has `text_length` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_send_message_text(this: FerroHandle, text: *const c_char, text_length: i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let text = unsafe { shim::text(text, text_length) }?;
        opaque::with::<SimpleWebSocket, _>(this, |socket| socket.send_message_text(text).map_err(|error| shim::failed_display(&error)))
    })
}

/// Sends bytes. Any thread.
///
/// # Safety
/// `data` has `data_count` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_send_message(this: FerroHandle, is_text: bool, data: *const u8, data_count: i64) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { ferro_avalonia_simple_web_socket_send_message_part(this, is_text, data, data_count, 0, i32::try_from(data_count).unwrap_or(i32::MAX)) }
}

/// Sends some of the bytes. Any thread.
///
/// # Safety
/// `data` has `data_count` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_send_message_part(this: FerroHandle, is_text: bool, data: *const u8, data_count: i64, offset: i32, length: i32) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let data = unsafe { shim::slice(data, data_count) }?;
        let part = usize::try_from(offset).ok().zip(usize::try_from(length).ok()).and_then(|(offset, length)| data.get(offset..)?.get(..length));
        let part = part.ok_or_else(|| shim::fault(FERRO_INVALID_ARGUMENT, "the part is not inside the data"))?;
        opaque::with::<SimpleWebSocket, _>(this, |socket| socket.send_message(is_text, part).map_err(|error| shim::failed_display(&error)))
    })
}

/// Waits for the next message; there is none when the socket has ended. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_receive_message(this: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { make(out, || opaque::with::<SimpleWebSocket, _>(this, |socket| socket.receive_message().map(|message| message.map(Mutex::new)).map_err(|error| shim::failed_display(&error)))) }
}

/// The message behind a handle.
fn message(message: &Received) -> MutexGuard<'_, SimpleWebSocketMessage> {
    message.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An empty message. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_message_new(out: *mut FerroHandle) -> FerroStatus {
    // SAFETY: the caller's.
    unsafe { make(out, || Ok(Some(Received::default()))) }
}

/// Whether a message is a text. Any thread.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_message_is_text(this: FerroHandle, out: *mut bool) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(opaque::with::<Received, _>(this, |one| Ok(message(one).is_text))?);
        Ok(())
    })
}

/// Says whether a message is a text. Any thread.
#[no_mangle]
pub extern "C" fn ferro_avalonia_simple_web_socket_message_set_is_text(this: FerroHandle, value: bool) -> FerroStatus {
    call(this, |one: &Received| {
        message(one).is_text = value;
        Ok(())
    })
}

/// The bytes of a message. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `count` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_message_data(this: FerroHandle, buffer: *mut u8, capacity: i64, count: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let buffer = unsafe { shim::slice_out(buffer, capacity, count) }?;
        opaque::with::<Received, _>(this, |one| buffer.copy(&message(one).data))
    })
}

/// Gives a message other bytes. Any thread.
///
/// # Safety
/// `value` has `value_count` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_message_set_data(this: FerroHandle, value: *const u8, value_count: i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let value = unsafe { shim::slice(value, value_count) }?.to_vec();
        opaque::with::<Received, _>(this, |one| {
            message(one).data = value;
            Ok(())
        })
    })
}

/// A message as a text. Any thread.
///
/// # Safety
/// `buffer` has room for `capacity` bytes, and `length` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_simple_web_socket_message_as_string(this: FerroHandle, buffer: *mut c_char, capacity: i64, length: *mut i64) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let buffer = unsafe { shim::text_out(buffer, capacity, length) }?;
        opaque::with::<Received, _>(this, |one| buffer.set(&message(one).as_string()))
    })
}
