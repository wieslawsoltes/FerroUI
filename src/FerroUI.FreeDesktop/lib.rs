//! ferroui-freedesktop
//!
//! The services of a FreeDesktop session that the Linux platforms of
//! FerroUI share: the input methods that are reached over D-Bus (IBus,
//! Fcitx), the platform settings of the settings portal, the mounted
//! volumes, the file chooser portal, the menu exporter, the tray icon, the notifications
//! (`org.freedesktop.Notifications`, and the notification portal in a sandbox; #1276, #1868), and
//! accessibility over AT-SPI (`at_spi`, `docs/porting/atspi.md`). `docs/porting/x11-platform.md` has the design (section 3 for
//! D-Bus) and the stages.
//!
//! D-Bus is spoken through `zbus`. A connection reads its socket on a
//! thread of its own; every call and every signal is awaited as a task of
//! the dispatcher of the UI thread, so the code of this crate runs on the
//! UI thread like the continuations of the reference.
//!
//! The crate builds on every Unix system and has only its event type
//! elsewhere.

pub mod event;

/// The environment variable that chooses the input method module of an application of this
/// framework, before the ones of the other toolkits.
pub const IM_MODULE_VARIABLE: &str = "FERROUI_IM_MODULE";

#[cfg(all(unix, feature = "zbus"))]
pub mod at_spi;
#[cfg(all(unix, feature = "zbus"))]
pub mod dbus_app_notification_manager;
#[cfg(all(unix, feature = "zbus"))]
pub mod dbus_badge_notification_manager;
#[cfg(all(unix, feature = "zbus"))]
pub mod dbus_call_queue;
#[cfg(all(unix, feature = "zbus"))]
pub mod dbus_helper;
#[cfg(all(unix, feature = "zbus"))]
pub mod dbus_ime;
#[cfg(all(unix, feature = "zbus"))]
pub mod dbus_menu_exporter;
#[cfg(all(unix, feature = "zbus"))]
pub mod dbus_platform_settings;
#[cfg(all(unix, feature = "zbus"))]
pub mod dbus_system_dialog;
#[cfg(all(unix, feature = "zbus"))]
pub mod dbus_tray_icon_impl;
#[cfg(unix)]
pub(crate) mod dbus_wire;
#[cfg(all(unix, feature = "zbus"))]
mod desktop_entry;
#[cfg(unix)]
pub mod i_portal_parent_lease;
#[cfg(unix)]
pub mod ix11_input_method;
#[cfg(unix)]
pub mod linux_mounted_volume_info_listener;
#[cfg(unix)]
pub mod linux_mounted_volume_info_provider;
#[cfg(unix)]
pub mod native_methods;
#[cfg(all(unix, feature = "zbus"))]
pub mod signal_watch;
#[cfg(all(unix, feature = "zbus"))]
pub mod ui_thread_object;

#[cfg(all(unix, feature = "zbus"))]
pub use dbus_app_notification_manager::DBusAppNotificationManager;
#[cfg(all(unix, feature = "zbus"))]
pub use dbus_badge_notification_manager::DBusBadgeNotificationManager;
#[cfg(all(unix, feature = "zbus"))]
pub use dbus_call_queue::{DBusCallError, DBusCallQueue, DBusResult};
#[cfg(all(unix, feature = "zbus"))]
pub use dbus_helper::DBusHelper;
#[cfg(all(unix, feature = "zbus"))]
pub use dbus_menu_exporter::{DBusMenuExporter, DBusMenuExporterImpl};
#[cfg(all(unix, feature = "zbus"))]
pub use dbus_platform_settings::DBusPlatformSettings;
#[cfg(all(unix, not(feature = "zbus")))]
pub use dbus_wire::ThinDBusPlatformSettings as DBusPlatformSettings;
#[cfg(all(unix, feature = "zbus"))]
pub use dbus_tray_icon_impl::DBusTrayIconImpl;
#[cfg(all(unix, feature = "zbus"))]
pub use dbus_system_dialog::DBusSystemDialog;
#[cfg(unix)]
pub use dbus_wire::ThinDBusPlatformSettings;
#[cfg(unix)]
pub use i_portal_parent_lease::{IPortalParentLease, IPortalParentWindow, TrivialPortalParentLease};
#[cfg(unix)]
pub use linux_mounted_volume_info_provider::LinuxMountedVolumeInfoProvider;
pub use event::Event;
#[cfg(unix)]
pub use ix11_input_method::{IX11InputMethodControl, IX11InputMethodFactory, X11InputMethodForwardedKey};

#[cfg(all(test, unix, feature = "zbus"))]
mod test_support;
