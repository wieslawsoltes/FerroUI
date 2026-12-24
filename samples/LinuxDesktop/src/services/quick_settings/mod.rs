//! Reads and mutations performed off the UI thread. System-bus proxies are
//! short-lived and uncached. The closed panel owns no service subscriptions.
mod audio;
pub use audio::{Audio, Mixer};
use std::{fs, io, path::Path, time::Duration};
use zbus::connection::Builder;
use zbus::proxy::{Builder as ProxyBuilder, CacheProperties};
use zbus::{Connection, OwnedObjectPath, Proxy};

const NETWORK: &str = "org.freedesktop.NetworkManager";
const NETWORK_PATH: &str = "/org/freedesktop/NetworkManager";
const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const POWER: &str = "org.freedesktop.UPower";
const POWER_PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
const LOGIN: &str = "org.freedesktop.login1";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Wifi {
    pub enabled: bool,
    pub hardware_enabled: bool,
    pub connection: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Bluetooth {
    pub path: OwnedObjectPath,
    pub powered: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Backlight {
    pub device: String,
    pub percent: u8,
}

#[derive(Default, Clone, Debug, Eq, PartialEq)]
pub struct Snapshot {
    pub audio: Option<Audio>,
    pub wifi: Option<Wifi>,
    pub bluetooth: Option<Bluetooth>,
    pub battery: Option<String>,
    pub backlights: Vec<Backlight>,
    pub login_available: bool,
}

pub enum Change {
    Refresh,
    Mute(Mixer, bool),
    Volume(Mixer, bool),
    SetLevel(Mixer, u16),
    Wifi(bool),
    Bluetooth(OwnedObjectPath, bool),
    SetBrightness(String, u8),
}

async fn system_bus() -> zbus::Result<Connection> {
    Builder::system()
        .method_timeout(Duration::from_secs(3))
        .build()
        .await
}

async fn proxy<'a>(
    bus: &'a Connection,
    name: &'static str,
    path: &'a str,
    interface: &'static str,
) -> zbus::Result<Proxy<'a>> {
    ProxyBuilder::new(bus)
        .destination(name)
        .path(path)
        .interface(interface)
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

async fn wifi(bus: &Connection) -> Option<Wifi> {
    let nm = proxy(bus, NETWORK, NETWORK_PATH, NETWORK).await.ok()?;
    let enabled = nm.get_property("WirelessEnabled").await.ok()?;
    let hardware_enabled = nm.get_property("WirelessHardwareEnabled").await.ok()?;
    // The prioritized/default route can be Ethernet while Wi-Fi is connected.
    // Report the name of an activated wireless connection, even in that case.
    let mut connection = String::new();
    if enabled && hardware_enabled {
        let active_paths = nm
            .get_property::<Vec<OwnedObjectPath>>("ActiveConnections")
            .await
            .unwrap_or_default();
        for path in &active_paths {
            let Ok(active) = proxy(
                bus,
                NETWORK,
                path.as_str(),
                "org.freedesktop.NetworkManager.Connection.Active",
            )
            .await
            else {
                continue;
            };
            if active.get_property::<String>("Type").await.ok().as_deref()
                == Some("802-11-wireless")
                && active.get_property::<u32>("State").await.ok() == Some(2)
            {
                if let Ok(id) = active.get_property::<String>("Id").await {
                    connection = id;
                    break;
                }
            }
        }
    }
    Some(Wifi {
        enabled,
        hardware_enabled,
        connection,
    })
}

// BlueZ exposes adapters through ObjectManager. Use a stable adapter even
// when powering it off and prefer the first object path on multi-radio hosts.
async fn bluetooth(bus: &Connection) -> Option<Bluetooth> {
    let objects: zbus::fdo::ManagedObjects =
        proxy(bus, BLUEZ, "/", "org.freedesktop.DBus.ObjectManager")
            .await
            .ok()?
            .call("GetManagedObjects", &())
            .await
            .ok()?;
    objects
        .into_iter()
        .filter_map(|(path, interfaces)| {
            let (_, properties) = interfaces
                .iter()
                .find(|(name, _)| name.as_str() == ADAPTER)?;
            Some(Bluetooth {
                path,
                powered: bool::try_from(properties.get("Powered")?).ok()?,
            })
        })
        .min_by(|a, b| a.path.as_str().cmp(b.path.as_str()))
}

async fn battery(bus: &Connection) -> Option<String> {
    let device = proxy(bus, POWER, POWER_PATH, "org.freedesktop.UPower.Device")
        .await
        .ok()?;
    if !device.get_property::<bool>("IsPresent").await.ok()? {
        return None;
    }
    let percent: f64 = device.get_property("Percentage").await.ok()?;
    let state = match device.get_property::<u32>("State").await.ok()? {
        1 => "Charging",
        2 => "Discharging",
        3 => "Empty",
        4 => "Fully charged",
        5 => "Waiting to charge",
        6 => "Waiting to discharge",
        _ => "Battery",
    };
    Some(format!("{state} · {:.0}%", percent.clamp(0.0, 100.0)))
}

fn read_brightness(root: &Path, device: &str) -> Option<(u32, u32)> {
    if Path::new(device).file_name()?.to_str()? != device {
        return None;
    }
    let directory = root.join(device);
    let read = |name| {
        fs::read_to_string(directory.join(name))
            .ok()?
            .trim()
            .parse::<u32>()
            .ok()
    };
    let max = read("max_brightness")?;
    if max == 0 {
        return None;
    }
    Some((read("brightness")?.min(max), max))
}

fn backlights(root: &Path) -> Vec<Backlight> {
    let mut items: Vec<_> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let device = entry.file_name().into_string().ok()?;
            let (value, max) = read_brightness(root, &device)?;
            Some(Backlight {
                device,
                percent: ((u64::from(value) * 100 + u64::from(max) / 2) / u64::from(max)) as u8,
            })
        })
        .collect();
    items.sort_by(|a, b| a.device.cmp(&b.device));
    items
}

/// logind takes hardware units. Keep one unit of light available on displays
/// that turn completely off at zero, including devices with very small ranges.
fn brightness_level(maximum: u32, percent: u8) -> u32 {
    ((u64::from(maximum) * u64::from(percent.min(100)) + 50) / 100).max(1) as u32
}

pub fn update(change: Change) -> (Snapshot, Option<String>) {
    zbus::block_on(update_async(change))
}

async fn update_async(change: Change) -> (Snapshot, Option<String>) {
    let bus = system_bus().await.ok();
    let root = Path::new("/sys/class/backlight");
    let apply = async {
        let connected = || {
            bus.as_ref()
                .ok_or_else(|| io::Error::other("System bus is unavailable"))
        };
        match change {
            Change::Refresh => Ok(()),
            Change::Mute(mixer, value) => mixer.set_mute(value),
            Change::Volume(mixer, increase) => mixer.step(increase),
            Change::SetLevel(mixer, value) => mixer.set_level(value),
            Change::Wifi(value) => proxy(connected()?, NETWORK, NETWORK_PATH, NETWORK)
                .await
                .map_err(io::Error::other)?
                .set_property("WirelessEnabled", value)
                .await
                .map_err(io::Error::other),
            Change::Bluetooth(ref path, powered) => {
                proxy(connected()?, BLUEZ, path.as_str(), ADAPTER)
                    .await
                    .map_err(io::Error::other)?
                    .set_property("Powered", powered)
                    .await
                    .map_err(io::Error::other)
            }
            Change::SetBrightness(ref device, percent) => {
                let (_, max) = read_brightness(root, device)
                    .ok_or_else(|| io::Error::other("Backlight device disconnected"))?;
                let level = brightness_level(max, percent);
                proxy(
                    connected()?,
                    LOGIN,
                    "/org/freedesktop/login1/session/auto",
                    "org.freedesktop.login1.Session",
                )
                .await
                .map_err(io::Error::other)?
                .call::<_, _, ()>("SetBrightness", &("backlight", device.as_str(), level))
                .await
                .map_err(io::Error::other)
            }
        }
    };
    let error = apply.await.err().map(|e| e.to_string());
    let backlights = backlights(root);
    let wifi = match bus.as_ref() {
        Some(bus) => wifi(bus).await,
        None => None,
    };
    let bluetooth = match bus.as_ref() {
        Some(bus) => bluetooth(bus).await,
        None => None,
    };
    let battery = match bus.as_ref() {
        Some(bus) => battery(bus).await,
        None => None,
    };
    let login_available = if !backlights.is_empty() {
        if let Some(bus) = bus.as_ref() {
            match proxy(
                bus,
                LOGIN,
                "/org/freedesktop/login1/session/auto",
                "org.freedesktop.login1.Session",
            )
            .await
            {
                Ok(session) => session.get_property::<String>("Id").await.is_ok(),
                Err(_) => false,
            }
        } else {
            false
        }
    } else {
        false
    };
    let snapshot = Snapshot {
        wifi,
        bluetooth,
        battery,
        audio: audio::default_output(),
        login_available,
        backlights,
    };
    (snapshot, error)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absolute_brightness_preserves_light_and_hardware_resolution() {
        assert_eq!(brightness_level(2, 0), 1);
        assert_eq!(brightness_level(2, 75), 2);
        assert_eq!(brightness_level(255, 50), 128);
        assert_eq!(brightness_level(u32::MAX, 255), u32::MAX);
    }
    #[test]
    fn stale_or_relative_device_ids_cannot_escape_sysfs() {
        assert!(read_brightness(Path::new("/sys/class/backlight"), "../brightness").is_none());
    }
}
