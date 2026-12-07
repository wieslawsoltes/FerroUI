//! IPP: the protocol of CUPS and of driverless (IPP Everywhere) printers, with a minimal HTTP/1.1
//! client of the crate's own, and the spooler of macOS and Linux over it.

pub(crate) mod http;
pub(crate) mod mapping;
pub(crate) mod message;
pub(crate) mod pwg_raster;
#[cfg(all(unix, not(any(target_os = "android", target_os = "ios"))))]
pub(crate) mod spooler;
