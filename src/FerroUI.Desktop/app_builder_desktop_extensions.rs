#[cfg(not(any(
    feature = "progpu",
    feature = "skia",
    feature = "vello",
    all(feature = "quartz", target_os = "macos"),
    all(feature = "direct2d", windows)
)))]
compile_error!("Select a desktop rendering backend: progpu, skia, vello, quartz on macOS, or direct2d on Windows");

#[cfg(all(windows, feature = "direct2d", feature = "skia"))]
compile_error!("Use --no-default-features --features direct2d to select the Windows native backend without bundled Skia/ANGLE");

#[cfg(all(windows, feature = "direct2d", feature = "progpu"))]
compile_error!("Use --no-default-features --features direct2d to select the Windows native backend without bundled ProGPU/wgpu-native");

use ferroui_controls::AppBuilder;

/// Selects the platform subsystems of a desktop application.
pub trait AppBuilderDesktopExtensions {
    /// Configures the application for the operating system it runs on:
    /// The native windowing backend with ProGPU for rendering and text shaping
    /// by default (zero Skia and zero HarfBuzz). Explicit opt-in features
    /// (`skia`, `vello`, `quartz` on macOS, `direct2d` on Windows) or the
    /// `FERROUI_RENDERER` environment variable select those backends when enabled.
    ///
    /// # Panics
    /// Panics on an operating system whose windowing backend is not
    /// supported yet (everything but macOS, Windows and Linux).
    fn use_platform_detect(&self) -> AppBuilder;

    /// Registers the spell checker of the operating system once the platform services are set
    /// up, so that a `TextBox` with `IsSpellCheckEnabled` underlines its misspelled words
    /// (#1261): `NSSpellChecker` on macOS, the spell checking API of Windows (Windows 8 and
    /// later). Linux has no spell checker of the platform: spell checking is not available
    /// there (`ferroui_base::platform::spell_checker()` is `None`), as without this call.
    fn use_platform_spell_checker(&self) -> AppBuilder;

    /// Registers the notification service of the operating system once the platform services
    /// are set up, so that `AppNotificationManager` shows the application's notifications in the
    /// notification center of the system (#1276): the UserNotifications framework on macOS (an
    /// application in a bundle), the toast notifications on Windows 10 and later (an application
    /// with an application user model id) and, on Linux, the notification server of the desktop
    /// over D-Bus, or the notification portal in a Flatpak or Snap sandbox (in a Flatpak,
    /// `AppNotificationManager::register` takes the application ID on the session bus, so that a
    /// notification starts the application). Without this call, or where the service cannot serve
    /// the application, `AppNotificationManager::is_supported()` is `false`.
    fn use_platform_app_notifications(&self) -> AppBuilder;

    /// Registers the badge service of the operating system once the platform services are set
    /// up, so that `BadgeNotificationManager` shows the badge of the application's icon (#1276):
    /// the badge of the Dock tile on macOS, on Windows the badge of the taskbar and the Start
    /// tile for a packaged application (one with a package identity) and the overlay icon of the
    /// taskbar buttons for another one, and on Linux the count on the icon of the application's
    /// desktop entry in the docks that show one (`com.canonical.Unity.LauncherEntry`). Without
    /// this call, or where the service cannot serve the application,
    /// `BadgeNotificationManager::is_supported()` is `false`.
    fn use_platform_badge_notifications(&self) -> AppBuilder;

    /// Registers the jump list service of the operating system once the platform services are
    /// set up, so that `JumpList` sets the shortcuts of the application's icon (#1276): the jump
    /// list of the taskbar button and the Start menu entry on Windows and the dock menu on macOS.
    /// Linux has no list an application changes while it runs (the actions of a desktop entry
    /// are static): nothing is registered there. Without this call `JumpList::is_supported()` is
    /// `false`.
    fn use_platform_jump_list(&self) -> AppBuilder;

    /// Makes the application follow the accessibility settings of the operating system (#1832):
    /// registers them (`IPlatformAccessibilitySettings`) once the platform services are set up, so
    /// that the scroll bars follow the scroll bar style of the system ("Show scroll bars" on
    /// macOS, "Always show scrollbars" on Windows) and `contrast()` reports its contrast setting.
    ///
    /// An application that does not call it (or [`with_text_scaling`](Self::with_text_scaling),
    /// which includes it) links none of it: the platform's part is named only here
    /// (docs/binary-size.md, section 10, rule 10), and the values are the defaults. macOS reports
    /// the contrast and the scroller style but no text size; Linux reports none of them.
    fn with_accessibility_settings(&self) -> AppBuilder;

    /// Makes the text of the application follow the text size and bold text settings of the
    /// system (WinUI's `UISettings.TextScaleFactor`, #1829): the accessibility settings of the
    /// operating system ([`with_accessibility_settings`](Self::with_accessibility_settings)), then
    /// the text scaling of the controls (`AppBuilder::with_controls_text_scaling`). Text is drawn
    /// at the size the platform scales it to where `IsTextScaleFactorEnabled` is `true` (the
    /// default).
    ///
    /// An application that does not call it links none of it. It applies to the windows made after
    /// the call, so it is made while the application is configured.
    fn with_text_scaling(&self) -> AppBuilder;
}

impl AppBuilderDesktopExtensions for AppBuilder {
    fn use_platform_detect(&self) -> AppBuilder {
        #[cfg(target_os = "macos")]
        {
            load_ferro_native(self);
            if !try_select_env_renderer(self) {
                #[cfg(feature = "quartz")]
                load_quartz(self);
                #[cfg(all(feature = "skia", not(feature = "quartz")))]
                load_skia(self);
                #[cfg(all(feature = "vello", not(feature = "skia"), not(feature = "quartz")))]
                load_vello(self);
                #[cfg(all(
                    feature = "progpu",
                    not(feature = "skia"),
                    not(feature = "vello"),
                    not(feature = "quartz")
                ))]
                load_progpu(self);
            }
        }

        #[cfg(windows)]
        {
            load_win32(self);
            if !try_select_env_renderer(self) {
                #[cfg(feature = "direct2d")]
                load_direct2d(self);
                #[cfg(all(feature = "skia", not(feature = "direct2d")))]
                load_skia(self);
                #[cfg(all(feature = "vello", not(feature = "skia"), not(feature = "direct2d")))]
                load_vello(self);
                #[cfg(all(
                    feature = "progpu",
                    not(feature = "skia"),
                    not(feature = "vello"),
                    not(feature = "direct2d")
                ))]
                load_progpu(self);
            }
        }

        #[cfg(target_os = "linux")]
        {
            load_x11(self);
            if !try_select_env_renderer(self) {
                #[cfg(feature = "skia")]
                load_skia(self);
                #[cfg(all(feature = "vello", not(feature = "skia")))]
                load_vello(self);
                #[cfg(all(feature = "progpu", not(feature = "skia"), not(feature = "vello")))]
                load_progpu(self);
            }
        }

        #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
        {
            panic!(
                "use_platform_detect: the windowing backend for this operating system ({}) is not supported yet; \
                 only macOS, Windows and Linux are.",
                std::env::consts::OS
            );
        }

        #[cfg(any(target_os = "macos", windows, target_os = "linux"))]
        self.clone()
    }

    fn use_platform_spell_checker(&self) -> AppBuilder {
        self.after_platform_services_setup(|_| register_spell_checker())
    }

    fn use_platform_app_notifications(&self) -> AppBuilder {
        self.after_platform_services_setup(|_| register_app_notifications())
    }

    fn use_platform_badge_notifications(&self) -> AppBuilder {
        self.after_platform_services_setup(|_| register_badge_notifications())
    }

    fn use_platform_jump_list(&self) -> AppBuilder {
        self.after_platform_services_setup(|_| register_jump_list())
    }

    fn with_accessibility_settings(&self) -> AppBuilder {
        self.after_platform_services_setup(|_| register_accessibility_settings())
    }

    fn with_text_scaling(&self) -> AppBuilder {
        self.with_accessibility_settings().with_controls_text_scaling()
    }
}

#[cfg(target_os = "macos")]
fn register_accessibility_settings() {
    ferroui_native::register_accessibility_settings();
}

#[cfg(windows)]
fn register_accessibility_settings() {
    ferroui_win32::register_accessibility_settings();
}

/// The other systems register no accessibility settings: their values are the defaults.
#[cfg(not(any(target_os = "macos", windows)))]
fn register_accessibility_settings() {}

#[cfg(target_os = "macos")]
fn register_spell_checker() {
    ferroui_native::MacOSSpellChecker::register();
}

#[cfg(windows)]
fn register_spell_checker() {
    ferroui_win32::Win32SpellChecker::register();
}

#[cfg(not(any(target_os = "macos", windows)))]
fn register_spell_checker() {}

/// Registers the notification service of the operating system as
/// [`AppBuilderDesktopExtensions::use_platform_app_notifications`] does, for an application that sets
/// notifications up after its start (the C ABI's `ferro_notifications_register`). Call it on the UI
/// thread once the platform is set up.
pub fn register_platform_app_notifications() {
    register_app_notifications();
}

#[cfg(target_os = "macos")]
fn register_app_notifications() {
    ferroui_native::MacOSAppNotificationManager::register();
}

#[cfg(windows)]
fn register_app_notifications() {
    ferroui_win32::Win32AppNotificationManager::register();
}

#[cfg(all(target_os = "linux", feature = "linux-dbus"))]
fn register_app_notifications() {
    ferroui_freedesktop::DBusAppNotificationManager::register();
}

#[cfg(not(any(target_os = "macos", windows, all(target_os = "linux", feature = "linux-dbus"))))]
fn register_app_notifications() {}

#[cfg(target_os = "macos")]
fn register_badge_notifications() {
    ferroui_native::MacOSBadgeNotificationManager::register();
}

#[cfg(windows)]
fn register_badge_notifications() {
    ferroui_win32::Win32BadgeNotificationManager::register();
}

#[cfg(all(target_os = "linux", feature = "linux-dbus"))]
fn register_badge_notifications() {
    ferroui_freedesktop::DBusBadgeNotificationManager::register();
}

#[cfg(not(any(target_os = "macos", windows, all(target_os = "linux", feature = "linux-dbus"))))]
fn register_badge_notifications() {}

#[cfg(target_os = "macos")]
fn register_jump_list() {
    ferroui_native::MacOSJumpList::register();
}

#[cfg(windows)]
fn register_jump_list() {
    ferroui_win32::Win32JumpList::register();
}

/// Linux has no jump list an application changes while it runs: the actions of a desktop entry
/// are read from its file.
#[cfg(not(any(target_os = "macos", windows)))]
fn register_jump_list() {}

#[cfg(target_os = "macos")]
fn load_ferro_native(builder: &AppBuilder) {
    use ferroui_platform_integration::FerroNativePlatformExtensions;
    builder.use_ferro_native();
}

#[cfg(windows)]
fn load_win32(builder: &AppBuilder) {
    use ferroui_platform_integration::Win32ApplicationExtensions;
    builder.use_win32();
}

#[cfg(target_os = "linux")]
fn load_x11(builder: &AppBuilder) {
    use ferroui_platform_integration::FerroX11PlatformExtensions;
    builder.use_x11();
}

#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
fn try_select_env_renderer(builder: &AppBuilder) -> bool {
    std::env::var("FERROUI_RENDERER")
        .ok()
        .is_some_and(|raw| try_select_named_renderer(builder, &raw))
}

#[cfg(any(target_os = "macos", windows, target_os = "linux"))]
fn try_select_named_renderer(builder: &AppBuilder, raw: &str) -> bool {
    match raw.trim().to_ascii_lowercase().as_str() {
        #[cfg(feature = "progpu")]
        "progpu" => {
            load_progpu(builder);
            true
        }
        #[cfg(feature = "skia")]
        "skia" => {
            load_skia(builder);
            true
        }
        #[cfg(feature = "vello")]
        "vello" | "vello-cpu" | "vello-hybrid" | "vello-gpu" => {
            load_vello(builder);
            true
        }
        #[cfg(all(target_os = "macos", feature = "quartz"))]
        "quartz" | "quartz-metal" => {
            load_quartz(builder);
            true
        }
        #[cfg(all(windows, feature = "direct2d"))]
        "direct2d" => {
            load_direct2d(builder);
            true
        }
        _ => false,
    }
}

#[cfg(all(feature = "progpu", any(target_os = "macos", windows, target_os = "linux")))]
fn load_progpu(builder: &AppBuilder) {
    let _ = builder
        .use_rendering_subsystem(ferroui_progpu::initialize, "ProGPU")
        .use_text_shaping_subsystem(ferroui_progpu::initialize_text_shaping, "ProGPU");
    #[cfg(feature = "simulated-typefaces")]
    ferroui_base::media::register_typeface_simulator(ferroui_progpu::ProGpuFontManager::typeface_simulator_of);
}

#[cfg(all(target_os = "macos", feature = "quartz"))]
fn load_quartz(builder: &AppBuilder) {
    use ferroui_platform_integration::QuartzApplicationExtensions;
    builder.use_quartz();
    #[cfg(feature = "simulated-typefaces")]
    ferroui_base::media::register_typeface_simulator(ferroui_quartz::typeface_simulator_of);
}

#[cfg(all(windows, feature = "direct2d"))]
fn load_direct2d(builder: &AppBuilder) {
    use ferroui_platform_integration::Direct2DApplicationExtensions;
    builder.use_direct2d();
    #[cfg(feature = "simulated-typefaces")]
    ferroui_base::media::register_typeface_simulator(ferroui_direct2d::typeface_simulator_of);
}

#[cfg(all(feature = "skia", any(target_os = "macos", windows, target_os = "linux")))]
fn load_skia(builder: &AppBuilder) {
    use ferroui_platform_integration::SkiaApplicationExtensions;
    load_harf_buzz(builder);
    builder.use_skia();
    #[cfg(feature = "simulated-typefaces")]
    ferroui_base::media::register_typeface_simulator(ferroui_skia::typeface_simulator_of);
}

#[cfg(all(feature = "vello", any(target_os = "macos", windows, target_os = "linux")))]
fn load_vello(builder: &AppBuilder) {
    use ferroui_platform_integration::VelloApplicationExtensions;
    load_harf_buzz(builder);
    builder.use_vello();
    #[cfg(feature = "simulated-typefaces")]
    ferroui_base::media::register_typeface_simulator(ferroui_vello::typeface_simulator_of);
}

#[cfg(all(any(feature = "skia", feature = "vello"), any(target_os = "macos", windows, target_os = "linux")))]
fn load_harf_buzz(builder: &AppBuilder) {
    use ferroui_platform_integration::HarfBuzzApplicationExtensions;
    builder.use_harfbuzz();
}

#[cfg(all(test, target_os = "macos", feature = "progpu", not(feature = "skia"), not(feature = "vello"), not(feature = "quartz")))]
mod progpu_macos_tests {
    use super::*;
    use ferroui_controls::Application;

    #[test]
    fn platform_detect_selects_progpu_on_macos_without_skia_or_harfbuzz() {
        let builder = AppBuilder::configure::<Application>().use_platform_detect();

        assert_eq!(builder.text_shaping_subsystem_name().as_deref(), Some("ProGPU"));
        assert_eq!(builder.rendering_subsystem_name().as_deref(), Some("ProGPU"));
        assert_eq!(builder.windowing_subsystem_name().as_deref(), Some("FerroNative"));
        assert_eq!(builder.runtime_platform_services_name().as_deref(), Some("StandardRuntimePlatform"));
        assert!(builder.text_shaping_subsystem_initializer().is_some());
        assert!(builder.rendering_subsystem_initializer().is_some());
        assert!(builder.windowing_subsystem_initializer().is_some());
        assert!(builder.runtime_platform_services_initializer().is_some());
        assert!(builder.instance().is_none());
    }
}

#[cfg(all(test, target_os = "macos", feature = "skia", not(feature = "quartz")))]
mod tests {
    use super::*;
    use ferroui_controls::Application;

    #[test]
    fn platform_detect_selects_the_mac_os_subsystems() {
        let builder = AppBuilder::configure::<Application>().use_platform_detect();

        assert_eq!(builder.text_shaping_subsystem_name().as_deref(), Some("HarfBuzz"));
        assert_eq!(builder.rendering_subsystem_name().as_deref(), Some("Skia"));
        assert_eq!(builder.windowing_subsystem_name().as_deref(), Some("FerroNative"));
        assert_eq!(builder.runtime_platform_services_name().as_deref(), Some("StandardRuntimePlatform"));
        assert!(builder.text_shaping_subsystem_initializer().is_some());
        assert!(builder.rendering_subsystem_initializer().is_some());
        assert!(builder.windowing_subsystem_initializer().is_some());
        assert!(builder.runtime_platform_services_initializer().is_some());
        // Nothing is initialized until the application is set up.
        assert!(builder.instance().is_none());
    }
}

#[cfg(all(test, target_os = "linux", feature = "progpu", not(feature = "skia"), not(feature = "vello")))]
mod progpu_linux_tests {
    use super::*;
    use ferroui_controls::Application;

    #[test]
    fn platform_detect_selects_progpu_on_linux_without_skia_or_harfbuzz() {
        let builder = AppBuilder::configure::<Application>().use_platform_detect();

        assert_eq!(builder.text_shaping_subsystem_name().as_deref(), Some("ProGPU"));
        assert_eq!(builder.rendering_subsystem_name().as_deref(), Some("ProGPU"));
        assert_eq!(builder.windowing_subsystem_name().as_deref(), Some("X11"));
        assert_eq!(builder.runtime_platform_services_name().as_deref(), Some("StandardRuntimePlatform"));
        // Nothing is initialized until the application is set up: no connection to a server is made.
        assert!(builder.instance().is_none());
    }
}

#[cfg(all(test, target_os = "linux", feature = "skia"))]
mod linux_tests {
    use super::*;
    use ferroui_controls::Application;

    // Not from the reference, whose platform detection has no test.
    #[test]
    fn platform_detect_selects_the_linux_subsystems() {
        let builder = AppBuilder::configure::<Application>().use_platform_detect();

        assert_eq!(builder.text_shaping_subsystem_name().as_deref(), Some("HarfBuzz"));
        assert_eq!(builder.rendering_subsystem_name().as_deref(), Some("Skia"));
        assert_eq!(builder.windowing_subsystem_name().as_deref(), Some("X11"));
        assert_eq!(builder.runtime_platform_services_name().as_deref(), Some("StandardRuntimePlatform"));
        // Nothing is initialized until the application is set up: no connection to a server is made.
        assert!(builder.instance().is_none());
    }
}

#[cfg(all(test, windows, feature = "progpu", not(feature = "skia"), not(feature = "vello"), not(feature = "direct2d")))]
mod progpu_windows_tests {
    use super::*;
    use ferroui_controls::Application;

    #[test]
    fn platform_detect_selects_progpu_on_windows_without_skia_or_harfbuzz() {
        let builder = AppBuilder::configure::<Application>().use_platform_detect();

        assert_eq!(builder.text_shaping_subsystem_name().as_deref(), Some("ProGPU"));
        assert_eq!(builder.rendering_subsystem_name().as_deref(), Some("ProGPU"));
        assert_eq!(builder.windowing_subsystem_name().as_deref(), Some("Win32"));
        assert_eq!(builder.runtime_platform_services_name().as_deref(), Some("StandardRuntimePlatform"));
        assert!(builder.text_shaping_subsystem_initializer().is_some());
        assert!(builder.rendering_subsystem_initializer().is_some());
        assert!(builder.windowing_subsystem_initializer().is_some());
        assert!(builder.runtime_platform_services_initializer().is_some());
        assert!(builder.instance().is_none());
    }
}

#[cfg(all(test, windows, feature = "skia", not(feature = "direct2d")))]
mod windows_tests {
    use super::*;
    use ferroui_controls::Application;

    #[test]
    fn platform_detect_selects_the_windows_subsystems() {
        let builder = AppBuilder::configure::<Application>().use_platform_detect();

        assert_eq!(builder.text_shaping_subsystem_name().as_deref(), Some("HarfBuzz"));
        assert_eq!(builder.rendering_subsystem_name().as_deref(), Some("Skia"));
        assert_eq!(builder.windowing_subsystem_name().as_deref(), Some("Win32"));
        assert_eq!(builder.runtime_platform_services_name().as_deref(), Some("StandardRuntimePlatform"));
        assert!(builder.text_shaping_subsystem_initializer().is_some());
        assert!(builder.rendering_subsystem_initializer().is_some());
        assert!(builder.windowing_subsystem_initializer().is_some());
        assert!(builder.runtime_platform_services_initializer().is_some());
        // Nothing is initialized until the application is set up.
        assert!(builder.instance().is_none());
    }
}

#[cfg(all(test, windows, feature = "direct2d"))]
mod direct2d_tests {
    use super::*;
    use ferroui_controls::Application;
    #[test]
    fn native_platform_detection_selects_directwrite_without_harfbuzz() {
        let builder = AppBuilder::configure::<Application>().use_platform_detect();
        assert_eq!(builder.text_shaping_subsystem_name().as_deref(), Some("DirectWrite"));
        assert_eq!(builder.rendering_subsystem_name().as_deref(), Some("Direct2D"));
        assert_eq!(builder.windowing_subsystem_name().as_deref(), Some("Win32"));
    }
}

#[cfg(all(test, target_os = "macos", feature = "vello", not(feature = "skia"), not(feature = "quartz")))]
mod vello_tests {
    // Not from upstream (#306).
    use super::*;
    use ferroui_controls::Application;

    #[test]
    fn platform_detect_selects_vello_without_skia() {
        let builder = AppBuilder::configure::<Application>().use_platform_detect();

        assert_eq!(builder.text_shaping_subsystem_name().as_deref(), Some("HarfBuzz"));
        assert_eq!(builder.rendering_subsystem_name().as_deref(), Some("Vello"));
        assert_eq!(builder.windowing_subsystem_name().as_deref(), Some("FerroNative"));
        assert!(builder.instance().is_none());
    }
}

#[cfg(all(test, feature = "progpu", any(target_os = "macos", windows, target_os = "linux")))]
mod named_renderer_override_tests {
    use super::*;
    use ferroui_controls::Application;

    #[test]
    fn named_progpu_override_selects_progpu_subsystems() {
        let builder = AppBuilder::configure::<Application>();
        assert!(try_select_named_renderer(&builder, "ProGPU"));
        assert_eq!(builder.rendering_subsystem_name().as_deref(), Some("ProGPU"));
        assert_eq!(builder.text_shaping_subsystem_name().as_deref(), Some("ProGPU"));
        assert!(!try_select_named_renderer(&builder, "nonexistent-backend"));
    }
}
