//! The standalone VNC (RFB) server of the headless platform.
//!
//! Works directly with [`ferroui_headless::HeadlessWindowImpl`] via [`HeadlessVncServer`]
//! and [`StandaloneVncFramebufferSource`] with zero `ferroui-base`, `ferroui-controls`,
//! or rendering-backend dependencies.
//!
//! For FerroUI `AppBuilder` and `Window` integration (`HeadlessVncPlatformExtensions` and
//! `HeadlessVncFramebufferSource`), use `ferroui-platform-integration` with the `headless-vnc`
//! feature.
//!
//! The RFB server is [`remote_viewing`], a port of the parts of the .NET
//! library RemoteViewing that the original builds on (`NOTICE.md` of this
//! crate; `docs/porting/headless-vnc.md` of the repository says why it was
//! ported and what differs).

mod ferro_vnc_logger;
mod headless_vnc_server;
pub mod remote_viewing;

pub use ferro_vnc_logger::FerroVncLogger;
pub use headless_vnc_server::{
    translate_key, HeadlessVncServer, HeadlessVncServerOptions, StandaloneVncFramebufferSource,
};
