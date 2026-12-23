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

#[cfg(unix)]
pub mod at_spi;
#[cfg(unix)]
pub mod dbus_app_notification_manager;
#[cfg(unix)]
pub mod dbus_call_queue;
#[cfg(unix)]
pub mod dbus_helper;
#[cfg(unix)]
pub mod dbus_ime;
#[cfg(unix)]
pub mod dbus_menu_exporter;
#[cfg(unix)]
pub mod dbus_platform_settings;
#[cfg(unix)]
pub mod dbus_system_dialog;
#[cfg(unix)]
pub mod dbus_tray_icon_impl;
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
// Printing through the print portal (#1891), with the feature `printing`: the mappings on every
// host, the D-Bus calls on Unix.
#[cfg(feature = "printing")]
mod portal_print_mapping;
#[cfg(all(unix, feature = "printing"))]
mod portal_print_provider;
#[cfg(unix)]
pub mod signal_watch;
#[cfg(unix)]
pub mod ui_thread_object;

#[cfg(unix)]
pub use dbus_app_notification_manager::DBusAppNotificationManager;
#[cfg(unix)]
pub use dbus_call_queue::{DBusCallError, DBusCallQueue, DBusResult};
#[cfg(unix)]
pub use dbus_helper::DBusHelper;
#[cfg(unix)]
pub use dbus_menu_exporter::{DBusMenuExporter, DBusMenuExporterImpl};
#[cfg(unix)]
pub use dbus_platform_settings::DBusPlatformSettings;
#[cfg(unix)]
pub use dbus_tray_icon_impl::DBusTrayIconImpl;
#[cfg(unix)]
pub use dbus_system_dialog::DBusSystemDialog;
#[cfg(unix)]
pub use i_portal_parent_lease::{IPortalParentLease, IPortalParentWindow, TrivialPortalParentLease};
#[cfg(unix)]
pub use linux_mounted_volume_info_provider::LinuxMountedVolumeInfoProvider;
#[cfg(all(unix, feature = "printing"))]
pub use portal_print_provider::PortalPrintProvider;
pub use event::Event;
#[cfg(unix)]
pub use ix11_input_method::{IX11InputMethodControl, IX11InputMethodFactory, X11InputMethodForwardedKey};

#[cfg(all(test, unix))]
mod test_support;
