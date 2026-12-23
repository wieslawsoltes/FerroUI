//! A minimal HTTP/1.1 client for IPP: one `POST` of `application/ipp` per connection, over TCP
//! (the CUPS server on `localhost:631`, a driverless printer on the network) or over the Unix
//! socket of the CUPS server. No TLS: `ipps` printers are reached through the local CUPS server,
//! which speaks TLS to them. The standard library alone: no new dependency.

#![allow(dead_code)]

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
#[cfg(unix)]
use std::path::PathBuf;
use std::time::Duration;

/// Where IPP requests go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum IppEndpoint {
    /// A host and a port (631 for IPP).
    Tcp { host: String, port: u16 },
    /// The Unix socket of the CUPS server.
    #[cfg(unix)]
    Unix(PathBuf),
}

/// How long a request waits for its connection and its answer.
const TIMEOUT: Duration = Duration::from_secs(60);

impl IppEndpoint {
    /// The endpoint of an `ipp://` or `http://` URI (and the path of the resource), or `None`
    /// for another scheme.
    pub(crate) fn from_uri(uri: &str) -> Option<(Self, String)> {
        let (scheme, rest) = uri.split_once("://")?;
        let default_port = match scheme.to_ascii_lowercase().as_str() {
            "ipp" => 631,
            "http" => 80,
            _ => return None,
        };
        let (authority, path) = match rest.find('/') {
            Some(at) => (&rest[..at], rest[at..].to_string()),
            None => (rest, "/".to_string()),
        };
        let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
            // An IPv6 address: `[::1]:631`.
            let (host, rest) = bracketed.split_once(']')?;
            let port = match rest.strip_prefix(':') {
                Some(port) => port.parse().ok()?,
                None => default_port,
            };
            (host.to_string(), port)
        } else {
            match authority.rsplit_once(':') {
                Some((host, port)) => (host.to_string(), port.parse().ok()?),
                None => (authority.to_string(), default_port),
            }
        };
        Some((IppEndpoint::Tcp { host, port }, path))
    }

    /// The local CUPS server: its Unix socket where there is one, else `localhost:631`.
    pub(crate) fn local_cups() -> Self {
        #[cfg(unix)]
        for path in ["/run/cups/cups.sock", "/var/run/cups/cups.sock", "/private/var/run/cupsd"] {
            if std::path::Path::new(path).exists() {
                return IppEndpoint::Unix(PathBuf::from(path));
            }
        }
        IppEndpoint::Tcp { host: "localhost".to_string(), port: 631 }
    }

    /// Posts an IPP request to `path` and returns the body of the answer.
    pub(crate) fn post(&self, path: &str, body: &[u8]) -> io::Result<Vec<u8>> {
        match self {
            IppEndpoint::Tcp { host, port } => {
                let stream = TcpStream::connect((host.as_str(), *port))?;
                stream.set_read_timeout(Some(TIMEOUT))?;
                stream.set_write_timeout(Some(TIMEOUT))?;
                exchange(stream, host, *port, path, body)
            }
            #[cfg(unix)]
            IppEndpoint::Unix(socket) => {
                let stream = std::os::unix::net::UnixStream::connect(socket)?;
                stream.set_read_timeout(Some(TIMEOUT))?;
                stream.set_write_timeout(Some(TIMEOUT))?;
                exchange(stream, "localhost", 631, path, body)
            }
        }
    }
}

/// The request of a `POST` of `body` to `path`.
pub(crate) fn request_bytes(host: &str, port: u16, path: &str, body: &[u8]) -> Vec<u8> {
    let mut request = format!(
        "POST {path} HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Type: application/ipp\r\nContent-Length: {}\r\nConnection: close\r\nUser-Agent: FerroUI\r\n\r\n",
        body.len()
    )
    .into_bytes();
    request.extend_from_slice(body);
    request
}

fn exchange<S: Read + Write>(mut stream: S, host: &str, port: u16, path: &str, body: &[u8]) -> io::Result<Vec<u8>> {
    stream.write_all(&request_bytes(host, port, path, body))?;
    stream.flush()?;
    read_response(BufReader::new(stream))
}

/// Reads an HTTP response: the status line, the headers, and the body by its length, its chunks,
/// or to the end of the connection. A status other than 200 is an error.
pub(crate) fn read_response<R: BufRead>(mut reader: R) -> io::Result<Vec<u8>> {
    let mut line = String::new();
    // A `100 Continue` comes before the answer.
    let status = loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the server closed the connection"));
        }
        let status: u16 = line.split_whitespace().nth(1).and_then(|code| code.parse().ok()).unwrap_or(0);
        if status == 100 {
            // The blank line after it.
            let mut blank = String::new();
            reader.read_line(&mut blank)?;
            continue;
        }
        break status;
    };
    let mut length: Option<usize> = None;
    let mut chunked = false;
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 || line.trim_end().is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            let value = value.trim();
            if name.eq_ignore_ascii_case("content-length") {
                length = value.parse().ok();
            } else if name.eq_ignore_ascii_case("transfer-encoding") && value.to_ascii_lowercase().contains("chunked") {
                chunked = true;
            }
        }
    }
    let mut body = Vec::new();
    if chunked {
        loop {
            line.clear();
            reader.read_line(&mut line)?;
            let size = usize::from_str_radix(line.trim().split(';').next().unwrap_or("0"), 16)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "a bad chunk size"))?;
            if size == 0 {
                break;
            }
            let start = body.len();
            body.resize(start + size, 0);
            reader.read_exact(&mut body[start..])?;
            line.clear();
            reader.read_line(&mut line)?;
        }
    } else if let Some(length) = length {
        body.resize(length, 0);
        reader.read_exact(&mut body)?;
    } else {
        reader.read_to_end(&mut body)?;
    }
    if status != 200 {
        return Err(io::Error::other(format!("the IPP server answered HTTP {status}")));
    }
    Ok(body)
}
