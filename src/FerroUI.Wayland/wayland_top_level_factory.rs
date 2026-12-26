//! The windowing platform of the backend (the port of
//! `WaylandTopLevelFactory.cs`).

use crate::server::wayland_worker_client::WaylandWorkerClient;
use crate::window_impl::WindowImpl;
use ferroui_freedesktop::DBusTrayIconImpl;
use ferroui_linux_common::x11_icon_loader::X11IconData;
use ferroui_platform_core::IDisposable;
use ferroui_windowing_contracts::platform::{ITopLevelImpl, ITrayIconImpl, IWindowIconImpl, IWindowImpl, IWindowingPlatform};
use std::rc::Rc;

pub struct WaylandTopLevelFactory {
    client: Rc<WaylandWorkerClient>,
}

impl WaylandTopLevelFactory {
    /// Creates a top-level window factory backed by `client`.
    pub fn new(client: Rc<WaylandWorkerClient>) -> Self {
        Self { client }
    }

    pub(crate) fn create_layer_window(&self, role: crate::layer_shell::LayerRole) -> Result<Rc<WindowImpl>, String> {
        WindowImpl::try_new(self.client.clone(), Some(role))
    }

    pub fn client(&self) -> &Rc<WaylandWorkerClient> {
        &self.client
    }
}

/// The data of an icon as the tray icon sends it: the items of `_NET_WM_ICON` (width, height,
/// pixels), which the icon loader of `ferroui-linux-common`, shared by both backends, produces.
fn icon_converter(icon: Option<&Rc<dyn IWindowIconImpl>>) -> Vec<u32> {
    let Some(icon_data) = icon.and_then(|icon| X11IconData::from_icon_impl(icon).ok()) else {
        return Vec::new();
    };
    icon_data.data().iter().map(|item| *item as u32).collect()
}

impl IWindowingPlatform for WaylandTopLevelFactory {
    fn create_window(&self) -> Rc<dyn IWindowImpl> {
        WindowImpl::new(self.client.clone())
    }

    /// # Panics
    /// Always (the `NotSupportedException` of the reference).
    fn create_embeddable_top_level(&self) -> Rc<dyn ITopLevelImpl> {
        panic!("Specified method is not supported.");
    }

    /// # Panics
    /// Always (the `NotSupportedException` of the reference).
    fn create_embeddable_window(&self) -> Rc<dyn IWindowImpl> {
        panic!("Specified method is not supported.");
    }

    fn create_tray_icon(&self) -> Option<Rc<dyn ITrayIconImpl>> {
        // org.kde.StatusNotifierItem (works on KDE; on GNOME via the
        // AppIndicator extension). No XEmbed fallback — XEmbed is X11-only,
        // and there is no Wayland-native systray protocol. If the watcher
        // service is not on the bus we return None and the framework falls
        // back to its own no-op handling.
        let dbus_tray_icon = DBusTrayIconImpl::new();
        if !dbus_tray_icon.is_active() {
            IDisposable::dispose(&*dbus_tray_icon);
            return None;
        }

        dbus_tray_icon.set_icon_converter_delegate(Some(Rc::new(icon_converter)));
        Some(dbus_tray_icon)
    }

    fn get_windows_z_order(&self, _windows: &[Rc<dyn IWindowImpl>], z_order: &mut [i64]) {
        // Z-order querying isn't supported on Wayland; zero the output so callers
        // get a deterministic result instead of whatever the span previously held.
        z_order.fill(0);
    }
}
