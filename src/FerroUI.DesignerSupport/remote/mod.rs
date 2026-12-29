//! The previewer that talks to an IDE over the remote protocol
//! (`FerroUI.DesignerSupport.Remote`).

#[cfg(feature = "previewer-platform")]
mod command_line_args;
#[cfg(feature = "previewer-platform")]
pub(crate) mod detachable_transport_connection;
#[cfg(feature = "previewer-platform")]
pub(crate) mod file_watcher_transport;
#[cfg(feature = "previewer")]
mod hosted_animation;
#[cfg(feature = "previewer")]
mod hosted_keyboard;
#[cfg(feature = "previewer")]
mod hosted_layout_sample;
#[cfg(feature = "previewer")]
mod hosted_sources;
#[cfg(feature = "previewer")]
mod hosted_templates;
#[cfg(feature = "previewer")]
mod hosted_palette;
#[cfg(feature = "previewer")]
mod hosted_keyframes;
pub mod html_transport;
#[cfg(feature = "previewer-platform")]
pub(crate) mod previewer_window_impl;
#[cfg(feature = "previewer-platform")]
pub(crate) mod previewer_windowing_platform;
#[cfg(feature = "previewer")]
pub(crate) mod remote_designer_entry_point;
#[cfg(feature = "previewer-platform")]
pub(crate) mod stubs;

#[cfg(all(test, feature = "previewer"))]
mod remote_rendering_tests;
#[cfg(all(test, feature = "previewer"))]
pub(crate) mod test_connection;

#[cfg(feature = "previewer-platform")]
pub use command_line_args::{methods, CommandLineArgs, UsageError};
/// For a host with a previewer of its own (the .NET binding).
#[cfg(feature = "previewer-platform")]
#[doc(hidden)]
pub use command_line_args::{usage, TransportError};
#[cfg(feature = "previewer-platform")]
pub(crate) use previewer_window_impl::PreviewerWindowImpl;
/// For a host with a previewer of its own (the .NET binding).
#[cfg(feature = "previewer-platform")]
#[doc(hidden)]
pub use previewer_windowing_platform::PreviewerWindowingPlatform;
#[cfg(feature = "previewer")]
pub use remote_designer_entry_point::RemoteDesignerEntryPoint;

/// `Guid.NewGuid()`: a random identifier of version four, from the random
/// generator of the system.
pub(crate) fn new_guid() -> uuid::Uuid {
    uuid::Uuid::new_v4()
}

/// `Uri.Host` and `Uri.Port` of a URL with an authority; `default_port` is
/// the port of the scheme, for a URL that names none (the URL standard drops
/// the port of a special scheme that is its default, `http://host:80`).
/// An IPv6 host is its address, without the brackets.
pub(crate) fn host_and_port_or(uri: &url::Url, default_port: Option<u16>) -> Option<(String, u16)> {
    let host = match uri.host()? {
        // `[::1]:30243`
        url::Host::Ipv6(address) => address.to_string(),
        host => host.to_string(),
    };
    let port = uri.port().or(default_port)?;
    Some((host, port))
}
