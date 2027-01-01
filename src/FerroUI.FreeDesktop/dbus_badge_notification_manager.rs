//! The badge of an application on a FreeDesktop session.
//!
//! Not from upstream. There is no badge in a specification of freedesktop.org; the docks that show
//! one (Plasma's task manager, the Ubuntu dock and Dash to Dock, Plank and others) listen for the
//! `Update` signal of `com.canonical.Unity.LauncherEntry`, which names the desktop entry of the
//! application and the count. The signal goes out without an answer, so a desktop without such a
//! dock shows nothing, and the dock removes the badge when the process leaves the bus.
//!
//! The badge is a count: a glyph shows none, and the ones that warn (`Alert`, `Attention`,
//! `Error`) mark the icon as urgent, as a dock shows an application that asks for attention.

use crate::dbus_call_queue::{DBusCallError, DBusCallQueue};
use crate::dbus_helper::DBusHelper;
use crate::desktop_entry::desktop_entry_of_process;
use ferroui_platform_core::logging::{LogEventLevel, Logger};
use ferroui_windowing_contracts::platform::notifications::{BadgeNotificationGlyph, IBadgeNotificationManagerImpl};
use std::collections::HashMap;
use std::rc::Rc;
use zbus::{Connection, Variant};

const INTERFACE: &str = "com.canonical.Unity.LauncherEntry";
const PATH: &str = "/com/canonical/unity/launcherentry/ferroui";

/// What a dock shows on the icon of the application.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LauncherBadge {
    /// The count; `None` for no count.
    pub(crate) count: Option<u32>,
    /// The application asks for attention.
    pub(crate) urgent: bool,
}

impl LauncherBadge {
    /// The badge of a glyph.
    pub(crate) fn of_glyph(glyph: BadgeNotificationGlyph) -> Self {
        let urgent = matches!(
            glyph,
            BadgeNotificationGlyph::Alert | BadgeNotificationGlyph::Attention | BadgeNotificationGlyph::Error
        );
        Self { count: None, urgent }
    }

    /// The `a{sv}` of `Update`.
    pub(crate) fn properties(self) -> HashMap<&'static str, Variant<'static>> {
        HashMap::from([
            ("count", Variant::I64(i64::from(self.count.unwrap_or(0)))),
            ("count-visible", Variant::Bool(self.count.is_some())),
            ("urgent", Variant::Bool(self.urgent)),
        ])
    }
}

/// The badge service of a FreeDesktop session: the count on the icon of the application's desktop
/// entry in the docks that show one. Registered by `use_platform_badge_notifications()` of the
/// Linux platform.
pub struct DBusBadgeNotificationManager {
    connection: Option<Connection>,
    /// The name of the desktop entry, without `.desktop`.
    desktop_entry: Option<String>,
    queue: DBusCallQueue,
}

impl DBusBadgeNotificationManager {
    /// The service over the default connection of the process, for the desktop entry of the
    /// process: the application ID of a Flatpak, the entry the process was started from, or the
    /// installed entry with the name of the executable.
    pub fn new() -> Self {
        Self::with_connection(DBusHelper::default_connection(), desktop_entry_of_process())
    }

    /// The service over `connection` for the desktop entry `desktop_entry` (its name without
    /// `.desktop`).
    pub fn with_connection(connection: Option<Connection>, desktop_entry: Option<String>) -> Self {
        Self {
            connection,
            desktop_entry,
            queue: DBusCallQueue::new(|error: DBusCallError| {
                Box::pin(async move {
                    if let Some(logger) = Logger::try_get(LogEventLevel::Warning, "DBUS") {
                        logger.log(None, &format!("The badge could not be sent: {error}"));
                    }
                })
            }),
        }
    }

    /// Registers the badge of the session as the badge service of the application.
    pub fn register() {
        ferroui_windowing_contracts::platform::notifications::register_badge_notification_manager_impl(Rc::new(Self::new()));
    }

    fn update(&self, badge: LauncherBadge) {
        let (Some(connection), Some(desktop_entry)) = (self.connection.clone(), self.desktop_entry.as_deref()) else {
            return;
        };
        let application = format!("application://{desktop_entry}.desktop");
        self.queue.enqueue(move || async move {
            let body = (application, badge.properties());
            connection.emit_signal(None::<&str>, PATH, INTERFACE, "Update", &body).await?;
            Ok(())
        });
    }
}

impl Default for DBusBadgeNotificationManager {
    fn default() -> Self {
        Self::new()
    }
}

impl IBadgeNotificationManagerImpl for DBusBadgeNotificationManager {
    fn is_supported(&self) -> bool {
        self.connection.is_some() && self.desktop_entry.is_some()
    }

    fn set_count(&self, count: u32) {
        self.update(LauncherBadge { count: Some(count), urgent: false });
    }

    fn set_glyph(&self, glyph: BadgeNotificationGlyph) {
        self.update(LauncherBadge::of_glyph(glyph));
    }

    fn clear(&self) {
        self.update(LauncherBadge::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{pump_until, scope, show, TestConnections, BUS_NAME};
    use futures_util::StreamExt;
    use std::sync::{Arc, Mutex};

    /// An object of the other end, for the connections of the tests.
    struct Dock;

    #[zbus::interface(name = "org.example.Dock")]
    impl Dock {}

    /// The `Update` signals the other end received, each as the application and the sorted
    /// properties.
    fn updates(connections: &TestConnections) -> Arc<Mutex<Vec<String>>> {
        let received = Arc::new(Mutex::new(Vec::new()));
        let mut stream = if crate::test_support::on_session_bus() {
            let rule = zbus::MatchRule::builder()
                .msg_type(zbus::message::Type::Signal)
                .interface(INTERFACE)
                .build()
                .unwrap();
            zbus::block_on(zbus::MessageStream::for_match_rule(rule, &connections.service, None)).unwrap()
        } else {
            zbus::MessageStream::from(&connections.service)
        };
        let log = received.clone();
        std::thread::spawn(move || {
            zbus::block_on(async move {
                while let Some(Ok(message)) = stream.next().await {
                    let header = message.header();
                    if header.interface().is_none_or(|interface| interface.as_str() != INTERFACE) {
                        continue;
                    }
                    assert_eq!(header.member().unwrap().as_str(), "Update");
                    let body = message.body();
                    let (application, properties): (String, HashMap<String, zbus::OwnedVariant>) =
                        body.deserialize().unwrap();
                    let mut properties: Vec<String> =
                        properties.iter().map(|(key, value)| format!("{key}={}", show(value))).collect();
                    properties.sort();
                    log.lock().unwrap().push(format!("{application} {}", properties.join(" ")));
                }
            });
        });
        received
    }

    #[test]
    fn a_glyph_has_no_count_and_the_ones_that_warn_are_urgent() {
        assert_eq!(
            LauncherBadge::of_glyph(BadgeNotificationGlyph::NewMessage),
            LauncherBadge { count: None, urgent: false }
        );
        for glyph in [BadgeNotificationGlyph::Alert, BadgeNotificationGlyph::Attention, BadgeNotificationGlyph::Error] {
            assert_eq!(LauncherBadge::of_glyph(glyph), LauncherBadge { count: None, urgent: true });
        }
    }

    #[test]
    fn the_badge_needs_a_bus_and_a_desktop_entry() {
        let _scope = scope();
        assert!(!DBusBadgeNotificationManager::with_connection(None, Some("chat".into())).is_supported());
        let connections = TestConnections::new("/dock", |builder| builder.serve_at("/dock", Dock));
        let without_entry = DBusBadgeNotificationManager::with_connection(Some(connections.client.clone()), None);
        assert!(!without_entry.is_supported());
        // Nothing is sent, and nothing fails.
        without_entry.set_count(3);
        without_entry.clear();
    }

    #[test]
    fn the_dock_is_told_the_count_and_that_there_is_none() {
        let _scope = scope();
        let connections = TestConnections::new("/dock", |builder| builder.serve_at("/dock", Dock));
        connections.start(BUS_NAME);
        let received = updates(&connections);
        let manager =
            DBusBadgeNotificationManager::with_connection(Some(connections.client.clone()), Some("org.example.Chat".into()));
        assert!(manager.is_supported());
        manager.set_count(3);
        manager.set_glyph(BadgeNotificationGlyph::Alert);
        manager.clear();
        pump_until(|| received.lock().unwrap().len() == 3);
        let update = |count: u32, visible: bool, urgent: bool| {
            format!(
                "application://org.example.Chat.desktop count-visible={} count={} urgent={}",
                show(&Variant::Bool(visible)),
                show(&Variant::I64(i64::from(count))),
                show(&Variant::Bool(urgent))
            )
        };
        assert_eq!(*received.lock().unwrap(), [update(3, true, false), update(0, false, true), update(0, false, false)]);
    }
}
