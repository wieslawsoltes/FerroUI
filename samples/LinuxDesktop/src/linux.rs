use crate::compositor::EmbeddedCompositorHost;
use crate::drm_host::{
    build_input_backend, install_shutdown_signal_handlers, open_drm_output, open_fbdev_output,
    shutdown_requested, EmbeddedOptions, ResolvedRenderer,
};
use crate::services::ApplicationCatalog;
use crate::session::{commands, wayland_commands, Session};
use crate::shell::appearance::{Appearance, ThemeController};
use crate::shell::{self, Scene};
use ferroui_base::platform::SurfaceOrientation;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_controls::application_lifetimes::{
    IControlledApplicationLifetime, ISingleViewApplicationLifetime,
};
use ferroui_controls::{AppBuilder, Application, Control, Window, WindowState};
use ferroui_platform_integration::{
    FerroWaylandPlatformExtensions, FerroX11PlatformExtensions, HarfBuzzApplicationExtensions,
    LinuxFramebufferPlatformExtensions, SkiaApplicationExtensions,
};
use ferroui_themes_material::MaterialAppBuilderExtension;
use ferroui_view::Owner;
use ferroui_wayland::{WaylandPlatformOptions, WaylandRenderingMode};
use ferroui_x11::{X11PlatformOptions, X11RenderingMode};
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

const HELP: &str = "Usage: ferro-desktop [--platform=wayland|x11|drm|fbdev|auto] [--session] [--compositor=ferro] [--socket=NAME] [--software] [--renderer=auto|skia|progpu|progpu-rust] [--theme=windows|macos|material] [--scene=desktop|applications|workspaces|notifications|settings|calendar] [DRM/KIOSK OPTIONS]

By default the shell opens a native window on the current Wayland or X11 display using Skia over Vulkan (Ganesh by default, or Graphite with --features graphite-vulkan).
On embedded Linux / KMS consoles, pass --platform=drm (or --platform=fbdev) for direct DRM/KMS atomic modesetting, hardware cursor planes, and fullscreen direct scanout.

Session & compositor options:
--session               Run desktop services and panels in a dedicated Sway or Openbox session.
--compositor=ferro      Compose native Wayland clients (wl_shm + zwp_linux_dmabuf_v1) and the shell in one output.
--socket=NAME           Name of the new private Wayland display (automatically allocated by default).
--software              Use CPU rasterization / mapped dumb scanout explicitly.
--renderer=ENGINE       Select renderer: auto, skia, progpu (--features progpu), or progpu-rust (--features progpu-rust).
--theme=NAME            Start with this appearance (otherwise use the saved preference).
--scene=NAME            Select the initial shell view.
--current-scene         Print the scene displayed by the running login session.
--show=SURFACE          Toggle applications|workspaces|settings|notifications in the running login session.

Embedded DRM/KMS & Kiosk options:
--card=PATH             DRM device (/dev/dri/card0) or fbdev device (/dev/fb0).
--mode=WxH              Preferred KMS video mode (e.g. 1920x1080).
--scale=FACTOR          Logical UI scale factor (0.25..=8.0, default 1.0).
--orientation=DEG       Display rotation: 0, 90, 180, or 270.
--atomic / --no-atomic  Enable (default) or force-disable DRM/KMS atomic modesetting.
--hw-cursor=POLICY      Hardware cursor plane policy: auto, on, touch-hide, or off.
--direct-scanout / --no-direct-scanout
                        Enable (default) or disable fullscreen KMS primary-plane direct scanout.
--vrr                   Request Variable Refresh Rate (VRR_ENABLED) on atomic CRTCs.
--async-flip            Request asynchronous low-latency page flips when supported.
--input=BACKEND         Raw input backend on DRM/fbdev: auto, libinput, evdev, or null.
--kiosk                 Lock down shell panels, wallpaper shortcuts, notifications, and hotkeys.
--kiosk-app=CMD         Launch CMD on the private Wayland display (implies --compositor=ferro).
--kiosk-restart         Automatically restart --kiosk-app if it exits unexpectedly.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Platform {
    X11,
    Wayland,
    Drm,
    Fbdev,
}

impl Platform {
    fn is_embedded(self) -> bool {
        matches!(self, Self::Drm | Self::Fbdev)
    }

    fn select(explicit: Option<&str>, wayland: bool, x11: bool) -> Result<Self, String> {
        match explicit.unwrap_or("auto") {
            "wayland" if wayland => Ok(Self::Wayland),
            "x11" if x11 => Ok(Self::X11),
            "drm" | "kms" => Ok(Self::Drm),
            "fbdev" => Ok(Self::Fbdev),
            "auto" if wayland => Ok(Self::Wayland),
            "auto" if x11 => Ok(Self::X11),
            "auto" | "wayland" | "x11" => Err(
                "No display for the selected platform. Set WAYLAND_DISPLAY or DISPLAY, or pass --platform=drm / --platform=fbdev."
                    .into(),
            ),
            name => Err(format!("Unknown platform '{name}'")),
        }
    }
}

struct Options {
    session: bool,
    compose: bool,
    socket: Option<String>,
    software: bool,
    scene: Scene,
    theme: Option<Appearance>,
    embedded: EmbeddedOptions,
}

impl Options {
    fn parse(args: &[String]) -> Result<Self, String> {
        let mut options = Self {
            session: false,
            compose: false,
            socket: None,
            software: false,
            scene: Scene::Desktop,
            theme: None,
            embedded: EmbeddedOptions::default(),
        };
        for arg in args {
            if let Some(id) = arg.strip_prefix("--theme=") {
                options.theme =
                    Some(Appearance::parse(id).ok_or_else(|| format!("Unknown theme '{id}'"))?);
            } else if let Some(name) = arg.strip_prefix("--socket=") {
                if name.is_empty() || options.socket.replace(name.to_owned()).is_some() {
                    return Err("Specify one nonempty private display name".into());
                }
            } else if let Some(parsed) = options.embedded.try_parse_arg(arg) {
                parsed?;
            } else {
                match arg.as_str() {
                    "--compositor=ferro" => options.compose = true,
                    "--session" => options.session = true,
                    "--software" => options.software = true,
                    "--scene=notifications" => options.scene = Scene::Notifications,
                    "--scene=settings" => options.scene = Scene::QuickSettings,
                    "--scene=calendar" => options.scene = Scene::Calendar,
                    "--scene=desktop" => options.scene = Scene::Desktop,
                    "--scene=applications" => options.scene = Scene::Applications,
                    "--scene=workspaces" => options.scene = Scene::Workspaces,
                    _ => return Err(format!("Unknown argument '{arg}'")),
                }
            }
        }
        if options.embedded.kiosk_app.is_some() {
            options.compose = true;
        }
        if options.socket.is_some() && !options.compose {
            return Err("--socket requires --compositor=ferro".into());
        }
        Ok(options)
    }
}

fn apply_renderer(builder: AppBuilder, renderer: ResolvedRenderer) -> AppBuilder {
    match renderer {
        ResolvedRenderer::Skia => builder.use_harfbuzz().use_skia(),
        #[cfg(feature = "progpu")]
        ResolvedRenderer::ProGpu => {
            use ferroui_progpu_integration::ProGpuApplicationExtensions;
            builder.use_progpu()
        }
        #[cfg(not(feature = "progpu"))]
        ResolvedRenderer::ProGpu => unreachable!("validated by resolve_renderer"),
        #[cfg(feature = "progpu-rust")]
        ResolvedRenderer::ProGpuRust => {
            use ferroui_progpu_integration::ProGpuRustApplicationExtensions;
            builder.use_progpu_rust()
        }
        #[cfg(not(feature = "progpu-rust"))]
        ResolvedRenderer::ProGpuRust => unreachable!("validated by resolve_renderer"),
    }
}

pub fn run() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args
        .iter()
        .any(|arg| matches!(arg.as_str(), "-h" | "--help"))
    {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let (selectors, args): (Vec<_>, Vec<_>) = args
        .into_iter()
        .partition(|arg| arg.starts_with("--platform="));
    if selectors.len() > 1 {
        eprintln!("Specify --platform once.");
        return ExitCode::from(2);
    }
    let present = |name| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    let platform = match Platform::select(
        selectors
            .first()
            .and_then(|s| s.strip_prefix("--platform=")),
        present("WAYLAND_DISPLAY") || present("WAYLAND_SOCKET"),
        present("DISPLAY"),
    ) {
        Ok(value) => value,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    if let [argument] = args.as_slice() {
        if argument == "--current-scene" {
            let scene = match platform {
                Platform::Wayland => wayland_commands::current_scene(),
                Platform::X11 => commands::current_scene(),
                Platform::Drm | Platform::Fbdev => Err(std::io::Error::other(
                    "--current-scene requires a Wayland or X11 login session",
                )),
            };
            return match scene {
                Ok(scene) => {
                    println!("{scene}");
                    ExitCode::SUCCESS
                }
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            };
        }
        if let Some(name) = argument.strip_prefix("--show=") {
            let Some(command) = commands::Command::parse(name) else {
                eprintln!("Unknown desktop command '{name}'");
                return ExitCode::from(2);
            };
            let sent = match platform {
                Platform::Wayland => wayland_commands::send(command),
                Platform::X11 => commands::send(command),
                Platform::Drm | Platform::Fbdev => Err(std::io::Error::other(
                    "--show requires a Wayland or X11 login session",
                )),
            };
            return match sent {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("{error}");
                    ExitCode::FAILURE
                }
            };
        }
    }
    let options = match Options::parse(&args) {
        Ok(options) => options,
        Err(error) => {
            eprintln!("{error}\n{HELP}");
            return ExitCode::from(2);
        }
    };
    let renderer = match options.embedded.resolve_renderer(platform == Platform::Drm) {
        Ok(r) => r,
        Err(error) => {
            eprintln!("{error}");
            return ExitCode::from(2);
        }
    };
    if options.session && platform.is_embedded() {
        eprintln!("--session is only for Wayland (Sway) or X11 (Openbox); DRM/fbdev runs standalone.");
        return ExitCode::from(2);
    }
    if options.compose && options.session && platform != Platform::Wayland {
        eprintln!("The managed FerroUI compositor requires a Wayland output host");
        return ExitCode::FAILURE;
    }
    let graphite_vulkan = cfg!(feature = "graphite-vulkan");
    let mut vulkan = ferroui_vulkan::VulkanOptions::default();
    vulkan.vulkan_instance_creation_options.application_name = Some("Ferro Desktop".into());
    if graphite_vulkan {
        // Graphite probes the two-plane 4:4:4 formats and chooses driver-specific workarounds.
        vulkan
            .vulkan_device_creation_options
            .device_extensions
            .extend([
                "VK_KHR_driver_properties".into(),
                "VK_EXT_ycbcr_2plane_444_formats".into(),
            ]);
    }

    if platform.is_embedded() {
        return run_embedded_platform(platform, &args, options, renderer, graphite_vulkan, &vulkan);
    }

    let wayland_lease = if platform == Platform::Wayland && options.session {
        match wayland_commands::DisplayLease::acquire() {
            Ok(lease) => Some(lease),
            Err(error) => {
                eprintln!("{error}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };
    let theme = options.theme.unwrap_or_else(Appearance::preferred);
    // Let GIO resolve the user's installed entries while the window system, Skia and the
    // initial theme load. No native application handles leave the worker.
    let applications = std::thread::spawn(ApplicationCatalog::discover);
    let exit_code = std::cell::Cell::new(ExitCode::SUCCESS);
    let result = &exit_code;
    let builder = AppBuilder::configure::<Application>();
    let builder = match platform {
        Platform::X11 => {
            let mut x11 = X11PlatformOptions::new();
            x11.wm_class = Some("FerroDesktop".into());
            x11.rendering_mode = vec![if options.software {
                X11RenderingMode::Software
            } else {
                X11RenderingMode::Vulkan
            }];
            builder.with(Rc::new(x11)).with(Rc::new(vulkan)).use_x11()
        }
        Platform::Wayland => {
            let wayland = WaylandPlatformOptions {
                capture_native_keyboard: options.compose,
                app_id: Some(
                    if options.compose {
                        "org.ferroui.Desktop.Compositor"
                    } else {
                        "org.ferroui.Desktop"
                    }
                    .into(),
                ),
                rendering_mode: vec![if options.software {
                    WaylandRenderingMode::Software
                } else {
                    WaylandRenderingMode::Vulkan
                }],
                ..Default::default()
            };
            builder.with(Rc::new(wayland)).with(Rc::new(vulkan)).use_wayland()
        }
        Platform::Drm | Platform::Fbdev => unreachable!("handled above"),
    };
    let builder = apply_renderer(builder, renderer);
    builder.with_material_fonts().start(
        move |app, _| {
            let session = if options.compose {
                None
            } else {
                match platform {
                    Platform::X11 => Session::connect(),
                    Platform::Wayland => match Session::connect_wayland() {
                        Ok(session) => Some(session),
                        Err(error) if options.session => {
                            eprintln!("Wayland login session: {error}");
                            result.set(ExitCode::FAILURE);
                            return;
                        }
                        Err(_) => None, // Ordinary xdg-shell clients do not need compositor IPC.
                    },
                    Platform::Drm | Platform::Fbdev => None,
                }
            };
            let mut lease = wayland_lease;
            if options.session && !options.compose {
                let Some(manager) = session.as_ref() else {
                    eprintln!("The session window manager is unavailable");
                    result.set(ExitCode::FAILURE);
                    return;
                };
                if let Err(error) = manager.claim_commands(lease.take()) {
                    eprintln!("{error}");
                    result.set(ExitCode::FAILURE);
                    return;
                }
            }
            let themes = ThemeController::install(app, theme);
            let catalog = Rc::new(applications.join().expect("application discovery worker"));
            let owner = Owner::new_root();
            eprintln!(
                "Ferro Desktop / {} / {} / {platform:?}{}",
                theme.name(),
                renderer.label(options.software, graphite_vulkan),
                if options.embedded.kiosk {
                    " / kiosk"
                } else {
                    ""
                }
            );
            if options.compose {
                if let Err(e) = owner.with(|| {
                    crate::compositor::run(
                        app,
                        options.scene,
                        catalog,
                        themes,
                        options.socket.as_deref(),
                        options.session,
                        options.embedded.kiosk,
                        options.embedded.kiosk_app.as_deref(),
                        options.embedded.kiosk_restart,
                        lease,
                    )
                }) {
                    eprintln!("FerroUI compositor: {e}");
                    result.set(ExitCode::FAILURE);
                }
            } else if platform == Platform::Wayland && options.session {
                let session = session.expect("managed Wayland session initialized");
                if let Err(e) = owner
                    .with(|| shell::wayland::run(app, options.scene, catalog, session, themes))
                {
                    eprintln!("Wayland desktop: {e}");
                    result.set(ExitCode::FAILURE);
                }
            } else {
                let window = Window::new();
                window.set_title(Some("Ferro Desktop".into()));
                window.set_width(1280.0);
                window.set_height(800.0);
                if options.embedded.kiosk {
                    window.set_window_state(WindowState::FullScreen);
                }
                if options.session {
                    session
                        .as_ref()
                        .expect("desktop session initialized")
                        .configure_desktop(&window);
                }
                let content = owner.with(|| {
                    shell::view_with_kiosk(
                        options.scene,
                        catalog,
                        session,
                        themes,
                        options.session,
                        options.embedded.kiosk,
                    )
                    .mount()
                });
                window.set_content(Some(Control::boxed(content)));
                app.run_window(window);
            }
            owner.dispose();
        },
        &args,
    );
    exit_code.get()
}

fn run_embedded_platform(
    platform: Platform,
    args: &[String],
    options: Options,
    renderer: ResolvedRenderer,
    graphite_vulkan: bool,
    vulkan: &ferroui_vulkan::VulkanOptions,
) -> ExitCode {
    install_shutdown_signal_handlers();
    let bundle = match platform {
        Platform::Drm => open_drm_output(&options.embedded, renderer, options.software, vulkan),
        Platform::Fbdev => open_fbdev_output(&options.embedded),
        _ => unreachable!(),
    };
    let bundle = match bundle {
        Ok(b) => b,
        Err(error) => {
            eprintln!("Failed to open {platform:?} output: {error}");
            return ExitCode::FAILURE;
        }
    };
    let input_backend = match build_input_backend(options.embedded.input) {
        Ok(input) => input,
        Err(error) => {
            eprintln!("Failed to initialize Linux input backend: {error}");
            return ExitCode::FAILURE;
        }
    };

    let theme = options.theme.unwrap_or_else(Appearance::preferred);
    let applications = std::thread::spawn(ApplicationCatalog::discover);
    let builder = apply_renderer(AppBuilder::configure::<Application>(), renderer)
        .with(Rc::new(vulkan.clone()))
        .with_material_fonts();
    let lifetime = builder.use_linux_framebuffer(bundle.backend, input_backend);
    builder.setup_with_lifetime(lifetime.clone());
    lifetime.start(args);
    let Some(app) = builder.instance() else {
        eprintln!("Failed to initialize FerroUI Application instance.");
        return ExitCode::FAILURE;
    };

    let signal_lifetime = lifetime.clone();
    let signal_timer = DispatcherTimer::run(
        move || {
            if shutdown_requested() {
                signal_lifetime.shutdown(0);
                return false;
            }
            true
        },
        Duration::from_millis(100),
        DispatcherPriority::BACKGROUND,
    );

    let themes = ThemeController::install(&app, theme);
    let catalog = Rc::new(applications.join().expect("application discovery worker"));
    let owner = Owner::new_root();
    eprintln!(
        "Ferro Desktop / {} / {} / {}{}",
        theme.name(),
        renderer.label(options.software, graphite_vulkan),
        bundle.description,
        if options.embedded.kiosk {
            " / kiosk"
        } else {
            ""
        }
    );

    let mut exit = ExitCode::SUCCESS;
    if options.compose {
        let embedded = EmbeddedCompositorHost {
            direct_scanout_output: bundle.direct_scanout_output,
            hardware_cursor: bundle.hardware_cursor,
            initial_size: bundle.initial_size,
            physical_size: bundle.physical_size,
            output_scale: bundle.output_scale,
            rotated: bundle.orientation != SurfaceOrientation::Rotation0,
            direct_scanout_enabled: options.embedded.direct_scanout,
            kiosk: options.embedded.kiosk,
            kiosk_app: options.embedded.kiosk_app,
            kiosk_restart: options.embedded.kiosk_restart,
        };
        if let Err(error) = owner.with(|| {
            crate::compositor::run_embedded(
                &app,
                &lifetime,
                options.scene,
                catalog,
                themes,
                options.socket.as_deref(),
                embedded,
            )
        }) {
            eprintln!("FerroUI embedded compositor: {error}");
            exit = ExitCode::FAILURE;
        }
    } else {
        let content = owner.with(|| {
            shell::view_with_kiosk(
                options.scene,
                catalog,
                None,
                themes,
                false,
                options.embedded.kiosk,
            )
            .mount()
        });
        lifetime.set_main_view(Some(content));
        app.run_with_token(&lifetime.token());
    }
    signal_timer.dispose();
    owner.dispose();
    if exit == ExitCode::SUCCESS && lifetime.exit_code() != 0 {
        ExitCode::from(lifetime.exit_code().clamp(1, 255) as u8)
    } else {
        exit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_wayland_wins_when_xwayland_is_also_available() {
        assert_eq!(Platform::select(None, true, true), Ok(Platform::Wayland));
        assert_eq!(Platform::select(Some("x11"), true, true), Ok(Platform::X11));
        assert_eq!(Platform::select(None, false, true), Ok(Platform::X11));
        assert_eq!(Platform::select(Some("drm"), false, false), Ok(Platform::Drm));
        assert_eq!(Platform::select(Some("kms"), false, false), Ok(Platform::Drm));
        assert_eq!(Platform::select(Some("fbdev"), false, false), Ok(Platform::Fbdev));
        assert!(Platform::select(Some("wayland"), false, true).is_err());
    }

    #[test]
    fn renderer_defaults_to_graphite_and_rejects_unknown_options() {
        assert!(!Options::parse(&[]).unwrap().software);
        let opts = Options::parse(&[
            "--software".into(),
            "--session".into(),
            "--theme=macos".into(),
            "--scene=applications".into(),
        ])
        .unwrap();
        assert!(opts.software && opts.session);
        assert_eq!(opts.scene, Scene::Applications);
        assert_eq!(opts.theme, Some(Appearance::MacOS));
        assert!(Options::parse(&["--theme=typo".into()]).is_err());
        assert!(Options::parse(&["--scene=typo".into()]).is_err());
    }

    #[test]
    fn kiosk_app_implies_embedded_compositor() {
        let opts = Options::parse(&[
            "--kiosk".into(),
            "--kiosk-app=weston-simple-shm".into(),
            "--kiosk-restart".into(),
            "--hw-cursor=touch-hide".into(),
            "--mode=1280x720".into(),
        ])
        .unwrap();
        assert!(opts.compose);
        assert!(opts.embedded.kiosk);
        assert!(opts.embedded.kiosk_restart);
        assert_eq!(opts.embedded.kiosk_app.as_deref(), Some("weston-simple-shm"));
    }
}
