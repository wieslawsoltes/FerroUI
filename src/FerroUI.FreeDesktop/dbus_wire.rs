//! Thin, non-generic Linux D-Bus wire protocol client (`dbus_wire`).
//!
//! Speaks the D-Bus 1.0 specification directly over a Unix domain socket
//! (`std::os::unix::net::UnixStream`) using SASL `EXTERNAL` authentication and a
//! single non-generic [`DBusVal`] enum — zero `zbus`, `zvariant`, `serde`,
//! `futures`, or async-executor monomorphizations.
//!
//! Used by [`ThinDBusPlatformSettings`] to query `org.freedesktop.portal.Settings`
//! (`color-scheme`, `accent-color`, `contrast`, `reduced-motion`) and listen for
//! `SettingChanged` signals when `ferroui-freedesktop` is built with `thin-dbus`
//! instead of `zbus`.

use ferroui_geometry::Size;
use ferroui_graphics_contracts::Color;
use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
use ferroui_platform_core::IDisposable;
use ferroui_windowing_contracts::input::platform::PlatformHotkeyConfiguration;
use ferroui_windowing_contracts::input::PointerType;
use ferroui_windowing_contracts::platform::{
    ColorContrastPreference, DefaultPlatformSettings, IPlatformSettings, PlatformColorValues,
    PlatformThemeVariant,
};
use std::cell::Cell;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const MSG_METHOD_CALL: u8 = 1;
const MSG_METHOD_RETURN: u8 = 2;
const MSG_ERROR: u8 = 3;
const MSG_SIGNAL: u8 = 4;

const HDR_PATH: u8 = 1;
const HDR_INTERFACE: u8 = 2;
const HDR_MEMBER: u8 = 3;
const HDR_ERROR_NAME: u8 = 4;
const HDR_REPLY_SERIAL: u8 = 5;
const HDR_DESTINATION: u8 = 6;
const HDR_SENDER: u8 = 7;
const HDR_SIGNATURE: u8 = 8;

const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS_IFACE: &str = "org.freedesktop.portal.Settings";
const APPEARANCE_NS: &str = "org.freedesktop.appearance";
const SETTING_CHANGED_RULE: &str =
    "type='signal',interface='org.freedesktop.portal.Settings',member='SettingChanged'";

/// A single non-generic D-Bus wire value (avoids per-type `zvariant` monomorphization).
#[derive(Clone, Debug, PartialEq)]
pub enum DBusVal {
    Byte(u8),
    Bool(bool),
    Int16(i16),
    Uint16(u16),
    Int32(i32),
    Uint32(u32),
    Int64(i64),
    Uint64(u64),
    Double(f64),
    String(String),
    ObjectPath(String),
    Signature(String),
    Variant(Box<DBusVal>),
    Array(Vec<DBusVal>),
    Struct(Vec<DBusVal>),
    DictEntry(Box<DBusVal>, Box<DBusVal>),
}

impl DBusVal {
    /// Unwraps any number of nested `Variant` wrappers.
    pub fn unwrap_variants(&self) -> &DBusVal {
        let mut cur = self;
        while let DBusVal::Variant(inner) = cur {
            cur = inner;
        }
        cur
    }
}

/// Decoded D-Bus message envelope.
#[derive(Clone, Debug, PartialEq)]
pub struct DBusMessage {
    pub msg_type: u8,
    pub serial: u32,
    pub reply_serial: Option<u32>,
    pub path: Option<String>,
    pub interface: Option<String>,
    pub member: Option<String>,
    pub error_name: Option<String>,
    pub destination: Option<String>,
    pub sender: Option<String>,
    pub signature: String,
    pub body: Vec<DBusVal>,
}

/// Parsed Unix domain socket address from `DBUS_SESSION_BUS_ADDRESS`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UnixBusAddress {
    Path(PathBuf),
    Abstract(Vec<u8>),
}

fn percent_decode(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    out
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Parses `DBUS_SESSION_BUS_ADDRESS` (or falls back to `$XDG_RUNTIME_DIR/bus`) into
/// candidate Unix socket addresses.
pub fn parse_bus_addresses(raw: &str) -> Vec<UnixBusAddress> {
    let mut result = Vec::new();
    for entry in raw.split(';') {
        let Some(rest) = entry.strip_prefix("unix:") else {
            continue;
        };
        for pair in rest.split(',') {
            if let Some(val) = pair.strip_prefix("path=") {
                let decoded = percent_decode(val);
                if let Ok(s) = String::from_utf8(decoded) {
                    result.push(UnixBusAddress::Path(PathBuf::from(s)));
                }
            } else if let Some(val) = pair.strip_prefix("abstract=") {
                result.push(UnixBusAddress::Abstract(percent_decode(val)));
            }
        }
    }
    result
}

fn session_bus_addresses() -> Vec<UnixBusAddress> {
    if let Ok(addr) = std::env::var("DBUS_SESSION_BUS_ADDRESS") {
        if !addr.is_empty() {
            return parse_bus_addresses(&addr);
        }
    }
    if let Ok(dir) = std::env::var("XDG_RUNTIME_DIR") {
        if !dir.is_empty() {
            return vec![UnixBusAddress::Path(PathBuf::from(dir).join("bus"))];
        }
    }
    Vec::new()
}

fn connect_unix_address(addr: &UnixBusAddress) -> io::Result<UnixStream> {
    match addr {
        UnixBusAddress::Path(path) => UnixStream::connect(path),
        #[cfg(target_os = "linux")]
        UnixBusAddress::Abstract(name) => {
            use std::os::linux::net::SocketAddrExt;
            use std::os::unix::net::SocketAddr;
            let sock = SocketAddr::from_abstract_name(name)?;
            UnixStream::connect_addr(&sock)
        }
        #[cfg(not(target_os = "linux"))]
        UnixBusAddress::Abstract(_) => {
            Err(io::Error::new(io::ErrorKind::Unsupported, "abstract unix sockets require Linux"))
        }
    }
}

fn current_uid() -> u32 {
    if let Ok(meta) = std::fs::metadata("/proc/self") {
        return meta.uid();
    }
    std::env::var("UID").ok().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0)
}

fn hex_encode_ascii(text: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(text.len() * 2);
    for &b in text.as_bytes() {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

// ---------------------------------------------------------------------------
// Wire marshaling (little-endian D-Bus 1.0)
// ---------------------------------------------------------------------------

fn pad_to(buf: &mut Vec<u8>, align: usize) {
    let rem = buf.len() % align;
    if rem != 0 {
        buf.resize(buf.len() + (align - rem), 0);
    }
}

fn write_u32_le(buf: &mut Vec<u8>, v: u32) {
    pad_to(buf, 4);
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_string(buf: &mut Vec<u8>, s: &str) {
    write_u32_le(buf, s.len() as u32);
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
}

fn write_signature(buf: &mut Vec<u8>, sig: &str) {
    buf.push(sig.len() as u8);
    buf.extend_from_slice(sig.as_bytes());
    buf.push(0);
}

fn write_header_field_str(fields: &mut Vec<u8>, code: u8, sig: &str, value: &str) {
    pad_to(fields, 8);
    fields.push(code);
    write_signature(fields, sig);
    if sig == "g" {
        write_signature(fields, value);
    } else {
        write_string(fields, value);
    }
}

#[cfg(test)]
fn write_header_field_u32(fields: &mut Vec<u8>, code: u8, value: u32) {
    pad_to(fields, 8);
    fields.push(code);
    write_signature(fields, "u");
    write_u32_le(fields, value);
}

/// Encodes a D-Bus `METHOD_CALL` with string/uint32/variant arguments (used by `Hello`,
/// `AddMatch`, `ReadOne`, `Read`).
pub fn encode_method_call(
    serial: u32,
    destination: &str,
    path: &str,
    interface: &str,
    member: &str,
    signature: &str,
    args: &[DBusVal],
) -> Vec<u8> {
    let mut body = Vec::new();
    for val in args {
        encode_value(&mut body, val);
    }

    let mut fields = Vec::new();
    write_header_field_str(&mut fields, HDR_PATH, "o", path);
    write_header_field_str(&mut fields, HDR_INTERFACE, "s", interface);
    write_header_field_str(&mut fields, HDR_MEMBER, "s", member);
    write_header_field_str(&mut fields, HDR_DESTINATION, "s", destination);
    if !signature.is_empty() {
        write_header_field_str(&mut fields, HDR_SIGNATURE, "g", signature);
    }

    let mut msg = Vec::with_capacity(16 + fields.len() + 8 + body.len());
    msg.push(b'l');
    msg.push(MSG_METHOD_CALL);
    msg.push(0); // flags
    msg.push(1); // version
    msg.extend_from_slice(&(body.len() as u32).to_le_bytes());
    msg.extend_from_slice(&serial.to_le_bytes());
    msg.extend_from_slice(&(fields.len() as u32).to_le_bytes());
    msg.extend_from_slice(&fields);
    pad_to(&mut msg, 8);
    msg.extend_from_slice(&body);
    msg
}

/// Encodes a D-Bus `METHOD_RETURN` or `SIGNAL` (used for tests and wire round-trips).
#[cfg(test)]
pub fn encode_reply_or_signal(
    msg_type: u8,
    serial: u32,
    reply_serial: Option<u32>,
    path: Option<&str>,
    interface: Option<&str>,
    member: Option<&str>,
    error_name: Option<&str>,
    signature: &str,
    args: &[DBusVal],
) -> Vec<u8> {
    let mut body = Vec::new();
    for val in args {
        encode_value(&mut body, val);
    }

    let mut fields = Vec::new();
    if let Some(p) = path {
        write_header_field_str(&mut fields, HDR_PATH, "o", p);
    }
    if let Some(i) = interface {
        write_header_field_str(&mut fields, HDR_INTERFACE, "s", i);
    }
    if let Some(m) = member {
        write_header_field_str(&mut fields, HDR_MEMBER, "s", m);
    }
    if let Some(e) = error_name {
        write_header_field_str(&mut fields, HDR_ERROR_NAME, "s", e);
    }
    if let Some(rs) = reply_serial {
        write_header_field_u32(&mut fields, HDR_REPLY_SERIAL, rs);
    }
    if !signature.is_empty() {
        write_header_field_str(&mut fields, HDR_SIGNATURE, "g", signature);
    }

    let mut msg = Vec::with_capacity(16 + fields.len() + 8 + body.len());
    msg.push(b'l');
    msg.push(msg_type);
    msg.push(0);
    msg.push(1);
    msg.extend_from_slice(&(body.len() as u32).to_le_bytes());
    msg.extend_from_slice(&serial.to_le_bytes());
    msg.extend_from_slice(&(fields.len() as u32).to_le_bytes());
    msg.extend_from_slice(&fields);
    pad_to(&mut msg, 8);
    msg.extend_from_slice(&body);
    msg
}

fn value_signature(val: &DBusVal) -> String {
    match val {
        DBusVal::Byte(_) => "y".into(),
        DBusVal::Bool(_) => "b".into(),
        DBusVal::Int16(_) => "n".into(),
        DBusVal::Uint16(_) => "q".into(),
        DBusVal::Int32(_) => "i".into(),
        DBusVal::Uint32(_) => "u".into(),
        DBusVal::Int64(_) => "x".into(),
        DBusVal::Uint64(_) => "t".into(),
        DBusVal::Double(_) => "d".into(),
        DBusVal::String(_) => "s".into(),
        DBusVal::ObjectPath(_) => "o".into(),
        DBusVal::Signature(_) => "g".into(),
        DBusVal::Variant(_) => "v".into(),
        DBusVal::Struct(fields) => {
            let mut s = String::from("(");
            for f in fields {
                s.push_str(&value_signature(f));
            }
            s.push(')');
            s
        }
        DBusVal::DictEntry(k, v) => format!("{{{}{}}}", value_signature(k), value_signature(v)),
        DBusVal::Array(items) => {
            let elem = items.first().map(value_signature).unwrap_or_else(|| "y".into());
            format!("a{elem}")
        }
    }
}

fn encode_value(buf: &mut Vec<u8>, val: &DBusVal) {
    match val {
        DBusVal::Byte(v) => buf.push(*v),
        DBusVal::Bool(v) => write_u32_le(buf, u32::from(*v)),
        DBusVal::Int16(v) => {
            pad_to(buf, 2);
            buf.extend_from_slice(&v.to_le_bytes());
        }
        DBusVal::Uint16(v) => {
            pad_to(buf, 2);
            buf.extend_from_slice(&v.to_le_bytes());
        }
        DBusVal::Int32(v) => {
            pad_to(buf, 4);
            buf.extend_from_slice(&v.to_le_bytes());
        }
        DBusVal::Uint32(v) => write_u32_le(buf, *v),
        DBusVal::Int64(v) => {
            pad_to(buf, 8);
            buf.extend_from_slice(&v.to_le_bytes());
        }
        DBusVal::Uint64(v) => {
            pad_to(buf, 8);
            buf.extend_from_slice(&v.to_le_bytes());
        }
        DBusVal::Double(v) => {
            pad_to(buf, 8);
            buf.extend_from_slice(&v.to_le_bytes());
        }
        DBusVal::String(s) | DBusVal::ObjectPath(s) => write_string(buf, s),
        DBusVal::Signature(s) => write_signature(buf, s),
        DBusVal::Variant(inner) => {
            let sig = value_signature(inner);
            write_signature(buf, &sig);
            encode_value(buf, inner);
        }
        DBusVal::Struct(fields) => {
            pad_to(buf, 8);
            for f in fields {
                encode_value(buf, f);
            }
        }
        DBusVal::DictEntry(k, v) => {
            pad_to(buf, 8);
            encode_value(buf, k);
            encode_value(buf, v);
        }
        DBusVal::Array(items) => {
            pad_to(buf, 4);
            let len_pos = buf.len();
            buf.extend_from_slice(&0u32.to_le_bytes());
            let elem_align = items.first().map(|v| sig_alignment(&value_signature(v))).unwrap_or(1);
            pad_to(buf, elem_align);
            let start = buf.len();
            for item in items {
                encode_value(buf, item);
            }
            let byte_len = (buf.len() - start) as u32;
            buf[len_pos..len_pos + 4].copy_from_slice(&byte_len.to_le_bytes());
        }
    }
}

// ---------------------------------------------------------------------------
// Wire unmarshaling (little-endian & big-endian)
// ---------------------------------------------------------------------------

fn sig_alignment(sig: &str) -> usize {
    match sig.as_bytes().first().copied() {
        Some(b'y' | b'g' | b'v') => 1,
        Some(b'n' | b'q') => 2,
        Some(b'b' | b'i' | b'u' | b's' | b'o' | b'a' | b'h') => 4,
        Some(b'x' | b't' | b'd' | b'(' | b'{') => 8,
        _ => 1,
    }
}

/// Splits the first complete D-Bus type signature from `sig`, returning `(head, rest)`.
fn split_complete_type(sig: &str) -> io::Result<(&str, &str)> {
    let bytes = sig.as_bytes();
    if bytes.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "empty D-Bus signature"));
    }
    let end = match bytes[0] {
        b'a' => {
            let (elem, _) = split_complete_type(&sig[1..])?;
            1 + elem.len()
        }
        b'(' => {
            let mut depth = 0usize;
            let mut idx = 0;
            while idx < bytes.len() {
                match bytes[idx] {
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 {
                            idx += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                idx += 1;
            }
            if depth != 0 {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "unclosed struct signature"));
            }
            idx
        }
        b'{' => {
            let mut depth = 0usize;
            let mut idx = 0;
            while idx < bytes.len() {
                match bytes[idx] {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            idx += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                idx += 1;
            }
            if depth != 0 {
                return Err(io::Error::new(io::ErrorKind::InvalidData, "unclosed dict entry signature"));
            }
            idx
        }
        _ => 1,
    };
    Ok((&sig[..end], &sig[end..]))
}

struct WireReader<'a> {
    buf: &'a [u8],
    pos: usize,
    le: bool,
}

/// Maximum total D-Bus wire message size accepted by [`read_message`] (16 MiB, well below
/// the 128 MiB D-Bus protocol cap and protective against OOM allocations on adversarial input).
const MAX_DBUS_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

impl<'a> WireReader<'a> {
    fn new(buf: &'a [u8], le: bool) -> Self {
        Self { buf, pos: 0, le }
    }

    fn align(&mut self, n: usize) -> io::Result<()> {
        let rem = self.pos % n;
        if rem != 0 {
            let next = self
                .pos
                .checked_add(n - rem)
                .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "D-Bus padding overflow"))?;
            if next > self.buf.len() {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated padding"));
            }
            self.pos = next;
        }
        Ok(())
    }

    fn take(&mut self, n: usize) -> io::Result<&'a [u8]> {
        let end = self
            .pos
            .checked_add(n)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "D-Bus field length overflow"))?;
        if end > self.buf.len() {
            return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "truncated D-Bus field"));
        }
        let slice = &self.buf[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn read_u8(&mut self) -> io::Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn read_u16(&mut self) -> io::Result<u16> {
        self.align(2)?;
        let b: [u8; 2] = self.take(2)?.try_into().unwrap();
        Ok(if self.le { u16::from_le_bytes(b) } else { u16::from_be_bytes(b) })
    }

    fn read_u32(&mut self) -> io::Result<u32> {
        self.align(4)?;
        let b: [u8; 4] = self.take(4)?.try_into().unwrap();
        Ok(if self.le { u32::from_le_bytes(b) } else { u32::from_be_bytes(b) })
    }

    fn read_u64(&mut self) -> io::Result<u64> {
        self.align(8)?;
        let b: [u8; 8] = self.take(8)?.try_into().unwrap();
        Ok(if self.le { u64::from_le_bytes(b) } else { u64::from_be_bytes(b) })
    }

    fn read_string(&mut self) -> io::Result<String> {
        let len = self.read_u32()? as usize;
        let bytes = self.take(len)?;
        let _nul = self.read_u8()?;
        String::from_utf8(bytes.to_vec())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    fn read_signature(&mut self) -> io::Result<String> {
        let len = self.read_u8()? as usize;
        let bytes = self.take(len)?;
        let _nul = self.read_u8()?;
        String::from_utf8(bytes.to_vec())
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
    }

    fn read_value(&mut self, sig: &str, depth: usize) -> io::Result<DBusVal> {
        if depth > 32 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "D-Bus nesting limit exceeded"));
        }
        let b = *sig
            .as_bytes()
            .first()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "empty signature"))?;
        match b {
            b'y' => Ok(DBusVal::Byte(self.read_u8()?)),
            b'b' => Ok(DBusVal::Bool(self.read_u32()? != 0)),
            b'n' => Ok(DBusVal::Int16(self.read_u16()? as i16)),
            b'q' => Ok(DBusVal::Uint16(self.read_u16()?)),
            b'i' | b'h' => Ok(DBusVal::Int32(self.read_u32()? as i32)),
            b'u' => Ok(DBusVal::Uint32(self.read_u32()?)),
            b'x' => Ok(DBusVal::Int64(self.read_u64()? as i64)),
            b't' => Ok(DBusVal::Uint64(self.read_u64()?)),
            b'd' => Ok(DBusVal::Double(f64::from_bits(self.read_u64()?))),
            b's' => Ok(DBusVal::String(self.read_string()?)),
            b'o' => Ok(DBusVal::ObjectPath(self.read_string()?)),
            b'g' => Ok(DBusVal::Signature(self.read_signature()?)),
            b'v' => {
                let inner_sig = self.read_signature()?;
                let val = self.read_value(&inner_sig, depth + 1)?;
                Ok(DBusVal::Variant(Box::new(val)))
            }
            b'a' => {
                let elem_sig = &sig[1..];
                let byte_len = self.read_u32()? as usize;
                self.align(sig_alignment(elem_sig))?;
                let end = self
                    .pos
                    .checked_add(byte_len)
                    .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "D-Bus array length overflow"))?;
                if end > self.buf.len() {
                    return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "array exceeds buffer"));
                }
                let mut items = Vec::new();
                while self.pos < end {
                    let before = self.pos;
                    items.push(self.read_value(elem_sig, depth + 1)?);
                    if self.pos <= before {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidData,
                            "zero-byte D-Bus array element made no progress",
                        ));
                    }
                }
                Ok(DBusVal::Array(items))
            }
            b'(' => {
                self.align(8)?;
                let mut inner = &sig[1..sig.len() - 1];
                let mut fields = Vec::new();
                while !inner.is_empty() {
                    let (head, rest) = split_complete_type(inner)?;
                    fields.push(self.read_value(head, depth + 1)?);
                    inner = rest;
                }
                Ok(DBusVal::Struct(fields))
            }
            b'{' => {
                self.align(8)?;
                let inner = &sig[1..sig.len() - 1];
                let (k_sig, v_sig) = split_complete_type(inner)?;
                let k = self.read_value(k_sig, depth + 1)?;
                let v = self.read_value(v_sig, depth + 1)?;
                Ok(DBusVal::DictEntry(Box::new(k), Box::new(v)))
            }
            _ => Err(io::Error::new(io::ErrorKind::InvalidData, "unsupported D-Bus type code")),
        }
    }
}

/// Reads and decodes one complete D-Bus message from `reader`.
pub fn read_message(reader: &mut impl Read) -> io::Result<DBusMessage> {
    let mut fixed = [0u8; 16];
    reader.read_exact(&mut fixed)?;
    let le = match fixed[0] {
        b'l' => true,
        b'B' => false,
        _ => return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid D-Bus endianness byte")),
    };
    let read_u32 = |bytes: [u8; 4]| if le { u32::from_le_bytes(bytes) } else { u32::from_be_bytes(bytes) };
    let msg_type = fixed[1];
    let body_len = read_u32(fixed[4..8].try_into().unwrap()) as usize;
    let serial = read_u32(fixed[8..12].try_into().unwrap());
    let fields_len = read_u32(fixed[12..16].try_into().unwrap()) as usize;

    let pad = (8 - (fields_len % 8)) % 8;
    let header_padded = fields_len
        .checked_add(pad)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "D-Bus header length overflow"))?;
    let total_payload = header_padded
        .checked_add(body_len)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "D-Bus message length overflow"))?;
    if total_payload > MAX_DBUS_MESSAGE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "D-Bus message exceeds maximum allowed size",
        ));
    }
    let mut fields_buf = vec![0u8; header_padded];
    reader.read_exact(&mut fields_buf)?;

    let mut body_buf = vec![0u8; body_len];
    reader.read_exact(&mut body_buf)?;

    let mut fr = WireReader::new(&fields_buf[..fields_len], le);
    let mut msg = DBusMessage {
        msg_type,
        serial,
        reply_serial: None,
        path: None,
        interface: None,
        member: None,
        error_name: None,
        destination: None,
        sender: None,
        signature: String::new(),
        body: Vec::new(),
    };
    while fr.pos < fields_len {
        fr.align(8)?;
        if fr.pos >= fields_len {
            break;
        }
        let code = fr.read_u8()?;
        let val = fr.read_value("v", 0)?;
        let inner = match val {
            DBusVal::Variant(v) => *v,
            other => other,
        };
        match (code, inner) {
            (HDR_PATH, DBusVal::ObjectPath(s)) => msg.path = Some(s),
            (HDR_INTERFACE, DBusVal::String(s)) => msg.interface = Some(s),
            (HDR_MEMBER, DBusVal::String(s)) => msg.member = Some(s),
            (HDR_ERROR_NAME, DBusVal::String(s)) => msg.error_name = Some(s),
            (HDR_REPLY_SERIAL, DBusVal::Uint32(n)) => msg.reply_serial = Some(n),
            (HDR_DESTINATION, DBusVal::String(s)) => msg.destination = Some(s),
            (HDR_SENDER, DBusVal::String(s)) => msg.sender = Some(s),
            (HDR_SIGNATURE, DBusVal::Signature(s)) => msg.signature = s,
            _ => {}
        }
    }

    if !msg.signature.is_empty() && !body_buf.is_empty() {
        let mut br = WireReader::new(&body_buf, le);
        let mut rest = msg.signature.as_str();
        while !rest.is_empty() {
            let (head, next) = split_complete_type(rest)?;
            msg.body.push(br.read_value(head, 0)?);
            rest = next;
        }
    }

    Ok(msg)
}

// ---------------------------------------------------------------------------
// Thin synchronous Unix-socket connection
// ---------------------------------------------------------------------------

/// Minimal non-generic D-Bus session bus client over a `UnixStream`.
pub struct ThinDBusConnection {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
    next_serial: u32,
}

impl ThinDBusConnection {
    /// Connects to the user's session D-Bus daemon, completes SASL auth and `Hello`.
    pub fn connect_session() -> io::Result<Self> {
        let mut last_err = io::Error::new(io::ErrorKind::NotFound, "no session D-Bus address");
        for addr in session_bus_addresses() {
            match connect_unix_address(&addr) {
                Ok(stream) => return Self::from_stream(stream),
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    /// Runs SASL `EXTERNAL` (with `ANONYMOUS` fallback) + `Hello` over an already-connected stream.
    pub fn from_stream(stream: UnixStream) -> io::Result<Self> {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
        let writer = stream.try_clone()?;
        let mut conn = Self { reader: BufReader::new(stream), writer, next_serial: 1 };
        conn.authenticate()?;
        let _ = conn.call(
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
            "Hello",
            "",
            &[],
        )?;
        Ok(conn)
    }

    fn authenticate(&mut self) -> io::Result<()> {
        let uid_str = current_uid().to_string();
        let uid_hex = hex_encode_ascii(&uid_str);
        self.writer.write_all(&[0u8])?;
        write!(self.writer, "AUTH EXTERNAL {uid_hex}\r\n")?;
        self.writer.flush()?;

        let mut line = String::new();
        self.reader.read_line(&mut line)?;
        if !line.starts_with("OK ") {
            line.clear();
            self.writer.write_all(b"AUTH ANONYMOUS\r\n")?;
            self.writer.flush()?;
            self.reader.read_line(&mut line)?;
            if !line.starts_with("OK ") {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "D-Bus SASL auth rejected"));
            }
        }
        self.writer.write_all(b"BEGIN\r\n")?;
        self.writer.flush()?;
        Ok(())
    }

    fn alloc_serial(&mut self) -> u32 {
        let s = self.next_serial;
        self.next_serial = self.next_serial.wrapping_add(1).max(1);
        s
    }

    /// Invokes a D-Bus method synchronously, returning the matching reply message (or error).
    pub fn call(
        &mut self,
        destination: &str,
        path: &str,
        interface: &str,
        member: &str,
        signature: &str,
        args: &[DBusVal],
    ) -> io::Result<DBusMessage> {
        let serial = self.alloc_serial();
        let raw = encode_method_call(serial, destination, path, interface, member, signature, args);
        self.writer.write_all(&raw)?;
        self.writer.flush()?;
        loop {
            let msg = read_message(&mut self.reader)?;
            if (msg.msg_type == MSG_METHOD_RETURN || msg.msg_type == MSG_ERROR)
                && msg.reply_serial == Some(serial)
            {
                return Ok(msg);
            }
        }
    }

    /// Reads the next message from the bus (used by the signal listener loop).
    pub fn read_message(&mut self) -> io::Result<DBusMessage> {
        read_message(&mut self.reader)
    }

    /// Clears the read timeout before entering the blocking signal loop.
    pub fn set_read_timeout(&self, timeout: Option<Duration>) -> io::Result<()> {
        self.reader.get_ref().set_read_timeout(timeout)
    }
}

// ---------------------------------------------------------------------------
// Portal appearance setting parsers (matching `dbus_platform_settings.rs`)
// ---------------------------------------------------------------------------

pub(crate) fn val_to_color_scheme(value: &DBusVal) -> Option<PlatformThemeVariant> {
    let DBusVal::Uint32(v) = value.unwrap_variants() else {
        return None;
    };
    Some(if *v == 1 { PlatformThemeVariant::Dark } else { PlatformThemeVariant::Light })
}

pub(crate) fn val_to_contrast(value: &DBusVal) -> Option<ColorContrastPreference> {
    let DBusVal::Uint32(v) = value.unwrap_variants() else {
        return None;
    };
    Some(if *v == 1 { ColorContrastPreference::High } else { ColorContrastPreference::NoPreference })
}

pub(crate) fn val_to_reduced_motion(value: &DBusVal) -> Option<bool> {
    let DBusVal::Uint32(v) = value.unwrap_variants() else {
        return None;
    };
    Some(*v == 1)
}

pub(crate) fn val_to_accent_color(value: &DBusVal) -> Option<Color> {
    let DBusVal::Struct(fields) = value.unwrap_variants() else {
        return None;
    };
    let comp = |idx: usize| match fields.get(idx).map(DBusVal::unwrap_variants) {
        Some(DBusVal::Double(c)) => Some(*c),
        _ => None,
    };
    let (r, g, b) = (comp(0)?, comp(1)?, comp(2)?);
    if !(0.0..=1.0).contains(&r) || !(0.0..=1.0).contains(&g) || !(0.0..=1.0).contains(&b) {
        return None;
    }
    Some(Color::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8))
}

fn build_color_values(
    theme: Option<PlatformThemeVariant>,
    accent: Option<Color>,
    contrast: Option<ColorContrastPreference>,
) -> PlatformColorValues {
    let contrast = contrast.unwrap_or_default();
    let values = match (theme, accent) {
        (Some(t), Some(a)) => PlatformColorValues::new().with_theme_variant(t).with_accent_color1(a),
        (Some(t), None) => PlatformColorValues::new().with_theme_variant(t),
        (None, Some(a)) => PlatformColorValues::new().with_accent_color1(a),
        (None, None) => PlatformColorValues::new().with_theme_variant(PlatformThemeVariant::Light),
    };
    values.with_contrast_preference(contrast)
}

/// Reads a single key from `org.freedesktop.portal.Settings` using `ReadOne` with `Read` fallback.
pub fn read_portal_setting(conn: &mut ThinDBusConnection, namespace: &str, key: &str) -> Option<DBusVal> {
    let args = [DBusVal::String(namespace.to_string()), DBusVal::String(key.to_string())];
    if let Ok(reply) = conn.call(PORTAL_DEST, PORTAL_PATH, SETTINGS_IFACE, "ReadOne", "ss", &args) {
        if reply.msg_type == MSG_METHOD_RETURN {
            return reply.body.into_iter().next();
        }
    }
    if let Ok(reply) = conn.call(PORTAL_DEST, PORTAL_PATH, SETTINGS_IFACE, "Read", "ss", &args) {
        if reply.msg_type == MSG_METHOD_RETURN {
            return reply.body.into_iter().next();
        }
    }
    None
}

/// Snapshot of desktop appearance preferences read from `org.freedesktop.portal.Settings`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PortalAppearanceSnapshot {
    pub theme_variant: Option<PlatformThemeVariant>,
    pub accent_color: Option<Color>,
    pub contrast: Option<ColorContrastPreference>,
    pub reduced_motion: Option<bool>,
}

/// Queries all four `org.freedesktop.appearance` keys from `conn`.
pub fn query_portal_appearance(conn: &mut ThinDBusConnection) -> PortalAppearanceSnapshot {
    PortalAppearanceSnapshot {
        theme_variant: read_portal_setting(conn, APPEARANCE_NS, "color-scheme")
            .as_ref()
            .and_then(val_to_color_scheme),
        accent_color: read_portal_setting(conn, APPEARANCE_NS, "accent-color")
            .as_ref()
            .and_then(val_to_accent_color),
        contrast: read_portal_setting(conn, APPEARANCE_NS, "contrast")
            .as_ref()
            .and_then(val_to_contrast),
        reduced_motion: read_portal_setting(conn, APPEARANCE_NS, "reduced-motion")
            .as_ref()
            .and_then(val_to_reduced_motion),
    }
}

/// Lightweight `IPlatformSettings` backed by [`ThinDBusConnection`] (zero `zbus` dependency).
pub struct ThinDBusPlatformSettings {
    id: u64,
    base: DefaultPlatformSettings,
    color_values: Cell<PlatformColorValues>,
    theme_variant: Cell<Option<PlatformThemeVariant>>,
    accent_color: Cell<Option<Color>>,
    contrast: Cell<Option<ColorContrastPreference>>,
    reduced_motion: Cell<Option<bool>>,
    stop: Arc<AtomicBool>,
}

ferroui_system::ferro_thread_local! {
    static UI_SETTINGS_LISTENERS: std::cell::RefCell<std::collections::HashMap<u64, std::rc::Weak<ThinDBusPlatformSettings>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

static NEXT_LISTENER_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn deliver_ui_update(id: u64, update: SettingUpdate) {
    let target = UI_SETTINGS_LISTENERS.with(|map| map.borrow().get(&id).and_then(std::rc::Weak::upgrade));
    if let Some(this) = target {
        match update {
            SettingUpdate::Initial(snap) => this.apply_initial(snap),
            SettingUpdate::Changed(ns, key, val) => this.apply_change(&ns, &key, &val),
        }
    }
}

impl Drop for ThinDBusPlatformSettings {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let id = self.id;
        let _ = UI_SETTINGS_LISTENERS.try_with(|map| {
            map.borrow_mut().remove(&id);
        });
    }
}

impl ThinDBusPlatformSettings {
    /// Connects to the Linux session bus on a lightweight worker thread to read
    /// `org.freedesktop.portal.Settings` and watch `SettingChanged` signals.
    pub fn new() -> Rc<Self> {
        let base = DefaultPlatformSettings::new();
        let color_values = base.get_color_values();
        let stop = Arc::new(AtomicBool::new(false));
        let id = NEXT_LISTENER_ID.fetch_add(1, Ordering::Relaxed);
        let this = Rc::new(Self {
            id,
            base,
            color_values: Cell::new(color_values),
            theme_variant: Cell::new(None),
            accent_color: Cell::new(None),
            contrast: Cell::new(None),
            reduced_motion: Cell::new(None),
            stop: stop.clone(),
        });

        let weak = Rc::downgrade(&this);
        UI_SETTINGS_LISTENERS.with(|map| {
            map.borrow_mut().insert(id, weak);
        });

        let _ = std::thread::Builder::new().name("ferroui-thin-dbus".into()).spawn(move || {
            let Ok(mut conn) = ThinDBusConnection::connect_session() else {
                return;
            };
            let _ = conn.call(
                "org.freedesktop.DBus",
                "/org/freedesktop/DBus",
                "org.freedesktop.DBus",
                "AddMatch",
                "s",
                &[DBusVal::String(SETTING_CHANGED_RULE.to_string())],
            );
            let snap = query_portal_appearance(&mut conn);
            Dispatcher::ui_thread().post(
                move || deliver_ui_update(id, SettingUpdate::Initial(snap)),
                DispatcherPriority::DEFAULT,
            );
            let _ = conn.set_read_timeout(Some(Duration::from_millis(500)));
            while !stop.load(Ordering::Relaxed) {
                match conn.read_message() {
                    Ok(msg)
                        if msg.msg_type == MSG_SIGNAL
                            && msg.interface.as_deref() == Some(SETTINGS_IFACE)
                            && msg.member.as_deref() == Some("SettingChanged") =>
                    {
                        if msg.body.len() >= 3 {
                            if let (DBusVal::String(ns), DBusVal::String(key)) = (&msg.body[0], &msg.body[1]) {
                                let update = SettingUpdate::Changed(ns.clone(), key.clone(), msg.body[2].clone());
                                Dispatcher::ui_thread().post(
                                    move || deliver_ui_update(id, update),
                                    DispatcherPriority::DEFAULT,
                                );
                            }
                        }
                    }
                    Ok(_) => {}
                    Err(e)
                        if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::TimedOut =>
                    {
                        continue;
                    }
                    Err(_) => break,
                }
            }
        });

        this
    }

    fn apply_initial(&self, snap: PortalAppearanceSnapshot) {
        self.theme_variant.set(snap.theme_variant);
        self.accent_color.set(snap.accent_color);
        self.contrast.set(snap.contrast);
        self.reduced_motion.set(snap.reduced_motion);
        self.update_color_values();
        if snap.contrast == Some(ColorContrastPreference::High) || snap.reduced_motion == Some(true) {
            self.base.on_accessibility_settings_changed();
        }
    }

    fn apply_change(&self, namespace: &str, key: &str, value: &DBusVal) {
        match (namespace, key) {
            (APPEARANCE_NS, "color-scheme") => {
                if let Some(theme) = val_to_color_scheme(value) {
                    self.theme_variant.set(Some(theme));
                    self.update_color_values();
                }
            }
            (APPEARANCE_NS, "accent-color") => {
                self.accent_color.set(val_to_accent_color(value));
                self.update_color_values();
            }
            (APPEARANCE_NS, "contrast") => {
                if let Some(contrast) = val_to_contrast(value) {
                    let old = self.contrast.replace(Some(contrast)).unwrap_or_default();
                    self.update_color_values();
                    if old != contrast {
                        self.base.on_accessibility_settings_changed();
                    }
                }
            }
            (APPEARANCE_NS, "reduced-motion") => {
                if let Some(rm) = val_to_reduced_motion(value) {
                    let old = self.reduced_motion.replace(Some(rm)).unwrap_or(false);
                    if old != rm {
                        self.base.on_accessibility_settings_changed();
                    }
                }
            }
            _ => {}
        }
    }

    fn update_color_values(&self) {
        let old = self.color_values.get();
        let next = build_color_values(self.theme_variant.get(), self.accent_color.get(), self.contrast.get());
        if old != next {
            self.color_values.set(next);
            self.base.on_color_values_changed(next);
        }
    }
}

enum SettingUpdate {
    Initial(PortalAppearanceSnapshot),
    Changed(String, String, DBusVal),
}

impl IPlatformSettings for ThinDBusPlatformSettings {
    fn get_tap_size(&self, type_: PointerType) -> Size {
        self.base.get_tap_size(type_)
    }

    fn get_double_tap_size(&self, type_: PointerType) -> Size {
        self.base.get_double_tap_size(type_)
    }

    fn get_double_tap_time(&self, type_: PointerType) -> Duration {
        self.base.get_double_tap_time(type_)
    }

    fn hold_wait_duration(&self) -> Duration {
        self.base.hold_wait_duration()
    }

    fn hotkey_configuration(&self) -> Rc<PlatformHotkeyConfiguration> {
        self.base.hotkey_configuration()
    }

    fn preferred_application_language(&self) -> String {
        self.base.preferred_application_language()
    }

    fn get_color_values(&self) -> PlatformColorValues {
        self.color_values.get()
    }

    fn color_values_changed(&self, handler: Rc<dyn Fn(&PlatformColorValues)>) -> Rc<dyn IDisposable> {
        self.base.color_values_changed(handler)
    }

    fn preferred_application_language_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.base.preferred_application_language_changed(handler)
    }

    fn animations_enabled(&self) -> bool {
        !self.reduced_motion.get().unwrap_or(false)
    }

    fn accessibility_settings_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.base.accessibility_settings_changed(handler)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_session_bus_addresses() {
        let addrs = parse_bus_addresses("unix:path=/run/user/1000/bus;unix:abstract=/tmp/dbus-abc%20def,guid=1234");
        assert_eq!(
            addrs,
            vec![
                UnixBusAddress::Path(PathBuf::from("/run/user/1000/bus")),
                UnixBusAddress::Abstract(b"/tmp/dbus-abc def".to_vec()),
            ]
        );
    }

    #[test]
    fn wire_round_trip_method_call_and_nested_variant_reply() {
        let call = encode_method_call(
            7,
            PORTAL_DEST,
            PORTAL_PATH,
            SETTINGS_IFACE,
            "ReadOne",
            "ss",
            &[DBusVal::String(APPEARANCE_NS.into()), DBusVal::String("accent-color".into())],
        );
        let decoded = read_message(&mut &call[..]).expect("decode call");
        assert_eq!(decoded.msg_type, MSG_METHOD_CALL);
        assert_eq!(decoded.serial, 7);
        assert_eq!(decoded.destination.as_deref(), Some(PORTAL_DEST));
        assert_eq!(decoded.path.as_deref(), Some(PORTAL_PATH));
        assert_eq!(decoded.interface.as_deref(), Some(SETTINGS_IFACE));
        assert_eq!(decoded.member.as_deref(), Some("ReadOne"));
        assert_eq!(
            decoded.body,
            vec![DBusVal::String(APPEARANCE_NS.into()), DBusVal::String("accent-color".into())]
        );

        // Nested Variant(Variant((0.2, 0.4, 0.6))) as returned by deprecated Settings.Read
        let nested = DBusVal::Variant(Box::new(DBusVal::Variant(Box::new(DBusVal::Struct(vec![
            DBusVal::Double(0.2),
            DBusVal::Double(0.4),
            DBusVal::Double(0.6),
        ])))));
        let reply = encode_reply_or_signal(
            MSG_METHOD_RETURN,
            42,
            Some(7),
            None,
            None,
            None,
            None,
            "v",
            &[nested],
        );
        let decoded_reply = read_message(&mut &reply[..]).expect("decode reply");
        assert_eq!(decoded_reply.reply_serial, Some(7));
        assert_eq!(val_to_accent_color(&decoded_reply.body[0]), Some(Color::from_rgb(51, 102, 153)));
    }

    #[test]
    fn parses_portal_appearance_values() {
        assert_eq!(val_to_color_scheme(&DBusVal::Uint32(0)), Some(PlatformThemeVariant::Light));
        assert_eq!(val_to_color_scheme(&DBusVal::Uint32(1)), Some(PlatformThemeVariant::Dark));
        assert_eq!(
            val_to_color_scheme(&DBusVal::Variant(Box::new(DBusVal::Uint32(1)))),
            Some(PlatformThemeVariant::Dark)
        );
        assert_eq!(val_to_color_scheme(&DBusVal::String("dark".into())), None);

        assert_eq!(val_to_contrast(&DBusVal::Uint32(1)), Some(ColorContrastPreference::High));
        assert_eq!(val_to_contrast(&DBusVal::Uint32(0)), Some(ColorContrastPreference::NoPreference));
        assert_eq!(val_to_reduced_motion(&DBusVal::Uint32(1)), Some(true));
        assert_eq!(val_to_reduced_motion(&DBusVal::Uint32(0)), Some(false));

        let bad_rgb = DBusVal::Struct(vec![DBusVal::Double(1.5), DBusVal::Double(0.2), DBusVal::Double(0.1)]);
        assert_eq!(val_to_accent_color(&bad_rgb), None);
    }

    #[test]
    fn unix_socket_pair_end_to_end_handshake_queries_and_signal() {
        let (client_sock, mut server_sock) = UnixStream::pair().expect("socket pair");
        let server = std::thread::spawn(move || {
            let mut srv_reader = BufReader::new(server_sock.try_clone().unwrap());
            // 1. NUL byte + SASL EXTERNAL
            let mut nul = [0u8; 1];
            srv_reader.read_exact(&mut nul).unwrap();
            assert_eq!(nul[0], 0);
            let mut line = String::new();
            srv_reader.read_line(&mut line).unwrap();
            assert!(line.starts_with("AUTH EXTERNAL "));
            server_sock.write_all(b"OK 0123456789abcdef\r\n").unwrap();
            line.clear();
            srv_reader.read_line(&mut line).unwrap();
            assert_eq!(line, "BEGIN\r\n");

            // 2. Hello
            let hello = read_message(&mut srv_reader).unwrap();
            assert_eq!(hello.member.as_deref(), Some("Hello"));
            let hello_reply = encode_reply_or_signal(
                MSG_METHOD_RETURN,
                100,
                Some(hello.serial),
                None,
                None,
                None,
                None,
                "s",
                &[DBusVal::String(":1.42".into())],
            );
            server_sock.write_all(&hello_reply).unwrap();

            // 3. Respond to color-scheme (ReadOne), accent-color (ReadOne -> Error -> fallback Read),
            //    contrast (ReadOne), reduced-motion (ReadOne).
            let mut serial = 101u32;
            for _ in 0..5 {
                let req = read_message(&mut srv_reader).unwrap();
                let key = match req.body.get(1) {
                    Some(DBusVal::String(k)) => k.as_str(),
                    _ => "",
                };
                let resp = match (req.member.as_deref(), key) {
                    (Some("ReadOne"), "color-scheme") => encode_reply_or_signal(
                        MSG_METHOD_RETURN,
                        serial,
                        Some(req.serial),
                        None,
                        None,
                        None,
                        None,
                        "v",
                        &[DBusVal::Variant(Box::new(DBusVal::Uint32(1)))],
                    ),
                    (Some("ReadOne"), "accent-color") => encode_reply_or_signal(
                        MSG_ERROR,
                        serial,
                        Some(req.serial),
                        None,
                        None,
                        None,
                        Some("org.freedesktop.DBus.Error.UnknownMethod"),
                        "",
                        &[],
                    ),
                    (Some("Read"), "accent-color") => encode_reply_or_signal(
                        MSG_METHOD_RETURN,
                        serial,
                        Some(req.serial),
                        None,
                        None,
                        None,
                        None,
                        "v",
                        &[DBusVal::Variant(Box::new(DBusVal::Variant(Box::new(DBusVal::Struct(vec![
                            DBusVal::Double(1.0),
                            DBusVal::Double(0.5),
                            DBusVal::Double(0.0),
                        ])))))],
                    ),
                    (Some("ReadOne"), "contrast") => encode_reply_or_signal(
                        MSG_METHOD_RETURN,
                        serial,
                        Some(req.serial),
                        None,
                        None,
                        None,
                        None,
                        "v",
                        &[DBusVal::Variant(Box::new(DBusVal::Uint32(1)))],
                    ),
                    (Some("ReadOne"), "reduced-motion") => encode_reply_or_signal(
                        MSG_METHOD_RETURN,
                        serial,
                        Some(req.serial),
                        None,
                        None,
                        None,
                        None,
                        "v",
                        &[DBusVal::Variant(Box::new(DBusVal::Uint32(1)))],
                    ),
                    other => panic!("unexpected portal request: {other:?}"),
                };
                serial += 1;
                server_sock.write_all(&resp).unwrap();
            }

            // 4. Emit a SettingChanged signal switching color-scheme back to Light (2).
            let sig = encode_reply_or_signal(
                MSG_SIGNAL,
                serial,
                None,
                Some(PORTAL_PATH),
                Some(SETTINGS_IFACE),
                Some("SettingChanged"),
                None,
                "ssv",
                &[
                    DBusVal::String(APPEARANCE_NS.into()),
                    DBusVal::String("color-scheme".into()),
                    DBusVal::Variant(Box::new(DBusVal::Uint32(2))),
                ],
            );
            server_sock.write_all(&sig).unwrap();
            server_sock.flush().unwrap();
        });

        let mut conn = ThinDBusConnection::from_stream(client_sock).expect("connect thin dbus");
        let snap = query_portal_appearance(&mut conn);
        assert_eq!(snap.theme_variant, Some(PlatformThemeVariant::Dark));
        assert_eq!(snap.accent_color, Some(Color::from_rgb(255, 127, 0)));
        assert_eq!(snap.contrast, Some(ColorContrastPreference::High));
        assert_eq!(snap.reduced_motion, Some(true));

        let sig = conn.read_message().expect("read signal");
        assert_eq!(sig.msg_type, MSG_SIGNAL);
        assert_eq!(sig.member.as_deref(), Some("SettingChanged"));
        assert_eq!(val_to_color_scheme(&sig.body[2]), Some(PlatformThemeVariant::Light));

        server.join().unwrap();
    }

    #[test]
    fn read_message_rejects_oversized_wire_lengths_without_oom() {
        // Adversarial header declaring 0xFFFF_FFF0 header bytes and 0xFFFF_FFF0 body bytes.
        let mut hdr = [0u8; 16];
        hdr[0] = b'l';
        hdr[1] = MSG_METHOD_RETURN;
        hdr[4..8].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        hdr[8..12].copy_from_slice(&1u32.to_le_bytes());
        hdr[12..16].copy_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
        let err = read_message(&mut &hdr[..]).expect_err("oversized frame must be rejected");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn wire_reader_rejects_integer_overflow_and_zero_byte_arrays() {
        let mut r = WireReader::new(&[0u8; 8], true);
        r.pos = usize::MAX - 2;
        assert_eq!(r.take(4).unwrap_err().kind(), io::ErrorKind::InvalidData);
        assert_eq!(r.align(8).unwrap_err().kind(), io::ErrorKind::InvalidData);

        // Array of empty struct `()` with non-zero byte length must fail instead of looping forever.
        let mut buf = Vec::new();
        buf.extend_from_slice(&8u32.to_le_bytes()); // byte_len = 8
        buf.extend_from_slice(&[0u8; 12]);
        let mut arr = WireReader::new(&buf, true);
        let err = arr.read_value("a()", 0).expect_err("zero-byte element must fail");
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }
}
