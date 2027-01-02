//! Native DRM/KMS & fbdev host configuration, output/input bring-up, and kiosk
//! client supervision for Ferro Desktop on embedded Linux, industrial HMIs, and
//! automotive clusters.

use ferroui_base::platform::SurfaceOrientation;
use ferroui_base::PixelSize;
use ferroui_linuxframebuffer::input::ev_dev::EvDevBackend;
use ferroui_linuxframebuffer::input::lib_input::LibInputBackend;
use ferroui_linuxframebuffer::input::null_input::NullInputBackend;
use ferroui_linuxframebuffer::input::IInputBackend;
use ferroui_linuxframebuffer::output::{
    DrmOutput, FbDevOutputOptions, FbdevOutput, IOutputBackend, VulkanDrmOutput,
    VulkanDrmOutputOptions,
};
use ferroui_linuxframebuffer::{
    DrmHardwareCursorController, DrmOutputOptions, HardwareCursorPolicy, ProGpuDrmOutput,
    ProGpuDrmOutputOptions, ProGpuScanoutAllocationMode,
};
use std::ffi::{OsStr, OsString};
use std::io;
use std::process::{Child, Command};
use std::rc::Rc;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::{Duration, Instant};

static SHUTDOWN_REQUESTED: AtomicBool = AtomicBool::new(false);

extern "C" fn handle_shutdown_signal(_sig: libc::c_int) {
    SHUTDOWN_REQUESTED.store(true, Ordering::SeqCst);
}

/// Installs async-signal-safe `SIGINT` and `SIGTERM` handlers so embedded DRM/KMS
/// and fbdev sessions run clean `Drop` teardown (disabling cursor planes, draining
/// pending KMS flips, and sending `SIGTERM` to `--kiosk-app`).
pub fn install_shutdown_signal_handlers() {
    SHUTDOWN_REQUESTED.store(false, Ordering::SeqCst);
    // SAFETY: `handle_shutdown_signal` performs only an async-signal-safe atomic store.
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = handle_shutdown_signal as *const () as usize;
        libc::sigemptyset(&mut action.sa_mask);
        action.sa_flags = libc::SA_RESTART;
        libc::sigaction(libc::SIGINT, &action, std::ptr::null_mut());
        libc::sigaction(libc::SIGTERM, &action, std::ptr::null_mut());
    }
}

/// Returns whether a graceful termination signal (`SIGINT` or `SIGTERM`) was received.
pub fn shutdown_requested() -> bool {
    SHUTDOWN_REQUESTED.load(Ordering::Acquire)
}

/// Requested rendering backend (`--renderer=...`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RendererChoice {
    #[default]
    Auto,
    Skia,
    ProGpu,
    ProGpuRust,
}

/// Resolved concrete rendering backend after checking compile-time features and platform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResolvedRenderer {
    Skia,
    ProGpu,
    ProGpuRust,
}

impl ResolvedRenderer {
    pub fn label(self, software: bool, graphite_vulkan: bool) -> &'static str {
        match self {
            Self::Skia if software => "Skia CPU raster",
            Self::Skia if graphite_vulkan => "Skia Graphite Vulkan",
            Self::Skia => "Skia Ganesh Vulkan",
            Self::ProGpu => "ProGPU (native wgpu/direct-scanout)",
            Self::ProGpuRust => "ProGPU.Rust (Vulkan DMA-BUF direct-scanout)",
        }
    }
}

/// Requested Linux raw input backend (`--input=...`) for DRM/KMS and fbdev platforms.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputBackendChoice {
    #[default]
    Auto,
    LibInput,
    EvDev,
    Null,
}

/// Embedded Linux, DRM/KMS, hardware cursor, direct scanout, and kiosk options.
#[derive(Clone, Debug, PartialEq)]
pub struct EmbeddedOptions {
    /// Explicit DRM card path (`/dev/dri/card0`) or fbdev path (`/dev/fb0`).
    pub card: Option<String>,
    /// Requested output video mode (`WxH`), e.g. `1920x1080`.
    pub mode: Option<PixelSize>,
    /// Logical UI scale factor (default `1.0`).
    pub scaling: f64,
    /// Panel orientation relative to scanout memory (`0`, `90`, `180`, `270`).
    pub orientation: SurfaceOrientation,
    /// Whether to negotiate DRM/KMS atomic modesetting (default `true`).
    pub atomic: bool,
    /// Hardware cursor plane visibility policy (default `Auto`).
    pub hardware_cursor: HardwareCursorPolicy,
    /// Whether fullscreen clients may bypass composition directly onto KMS primary plane (default `true`).
    pub direct_scanout: bool,
    /// Request Variable Refresh Rate (`VRR_ENABLED`) on atomic CRTCs (default `false`).
    pub vrr: bool,
    /// Request async/tearing low-latency page flips when supported (default `false`).
    pub async_flip: bool,
    /// Suppress desktop panels, wallpaper shortcuts, notifications, and shell hotkeys.
    pub kiosk: bool,
    /// Optional client shell command launched automatically on the private Wayland display.
    pub kiosk_app: Option<String>,
    /// Automatically restart `--kiosk-app` if it exits unexpectedly (industrial appliance watchdog).
    pub kiosk_restart: bool,
    /// Requested rendering engine (`auto`, `skia`, `progpu`, `progpu-rust`).
    pub renderer: RendererChoice,
    /// Input backend for DRM/KMS and fbdev sessions (`auto`, `libinput`, `evdev`, `null`).
    pub input: InputBackendChoice,
}

impl Default for EmbeddedOptions {
    fn default() -> Self {
        Self {
            card: None,
            mode: None,
            scaling: 1.0,
            orientation: SurfaceOrientation::Rotation0,
            atomic: true,
            hardware_cursor: HardwareCursorPolicy::Auto,
            direct_scanout: true,
            vrr: false,
            async_flip: false,
            kiosk: false,
            kiosk_app: None,
            kiosk_restart: false,
            renderer: RendererChoice::Auto,
            input: InputBackendChoice::Auto,
        }
    }
}

impl EmbeddedOptions {
    /// Attempts to consume a single CLI argument belonging to DRM/KMS, kiosk, or renderer options.
    /// Returns `None` if `arg` is not recognized by this module.
    pub fn try_parse_arg(&mut self, arg: &str) -> Option<Result<(), String>> {
        if let Some(card) = arg.strip_prefix("--card=") {
            if card.is_empty() {
                return Some(Err("--card requires a device path such as /dev/dri/card0".into()));
            }
            self.card = Some(card.to_owned());
            return Some(Ok(()));
        }
        if let Some(mode) = arg.strip_prefix("--mode=") {
            return Some(parse_mode(mode).map(|size| self.mode = Some(size)));
        }
        if let Some(scale) = arg.strip_prefix("--scale=") {
            return Some(parse_scale(scale).map(|s| self.scaling = s));
        }
        if let Some(orient) = arg.strip_prefix("--orientation=") {
            return Some(parse_orientation(orient).map(|o| self.orientation = o));
        }
        if let Some(policy) = arg.strip_prefix("--hw-cursor=") {
            return Some(parse_hw_cursor(policy).map(|p| self.hardware_cursor = p));
        }
        if let Some(renderer) = arg.strip_prefix("--renderer=") {
            return Some(parse_renderer(renderer).map(|r| self.renderer = r));
        }
        if let Some(input) = arg.strip_prefix("--input=") {
            return Some(parse_input(input).map(|i| self.input = i));
        }
        if let Some(cmd) = arg.strip_prefix("--kiosk-app=") {
            if cmd.trim().is_empty() {
                return Some(Err("--kiosk-app requires a non-empty command".into()));
            }
            self.kiosk_app = Some(cmd.to_owned());
            return Some(Ok(()));
        }
        match arg {
            "--atomic" => {
                self.atomic = true;
                Some(Ok(()))
            }
            "--no-atomic" => {
                self.atomic = false;
                Some(Ok(()))
            }
            "--direct-scanout" => {
                self.direct_scanout = true;
                Some(Ok(()))
            }
            "--no-direct-scanout" => {
                self.direct_scanout = false;
                Some(Ok(()))
            }
            "--vrr" => {
                self.vrr = true;
                Some(Ok(()))
            }
            "--async-flip" => {
                self.async_flip = true;
                Some(Ok(()))
            }
            "--kiosk" => {
                self.kiosk = true;
                Some(Ok(()))
            }
            "--kiosk-restart" => {
                self.kiosk_restart = true;
                Some(Ok(()))
            }
            _ => None,
        }
    }

    /// Resolves the concrete renderer, verifying required Cargo features are compiled in.
    pub fn resolve_renderer(&self, is_drm_platform: bool) -> Result<ResolvedRenderer, String> {
        match self.renderer {
            RendererChoice::Auto => {
                if is_drm_platform && cfg!(feature = "progpu-rust") {
                    Ok(ResolvedRenderer::ProGpuRust)
                } else {
                    Ok(ResolvedRenderer::Skia)
                }
            }
            RendererChoice::Skia => Ok(ResolvedRenderer::Skia),
            RendererChoice::ProGpu => {
                if cfg!(feature = "progpu") {
                    Ok(ResolvedRenderer::ProGpu)
                } else {
                    Err("Renderer 'progpu' requires building ferro-desktop with --features progpu".into())
                }
            }
            RendererChoice::ProGpuRust => {
                if cfg!(feature = "progpu-rust") {
                    Ok(ResolvedRenderer::ProGpuRust)
                } else {
                    Err("Renderer 'progpu-rust' requires building ferro-desktop with --features progpu-rust".into())
                }
            }
        }
    }

    /// Builds [`DrmOutputOptions`] from the parsed embedded CLI options.
    pub fn to_drm_options(&self) -> DrmOutputOptions {
        DrmOutputOptions {
            scaling: self.scaling,
            orientation: self.orientation,
            video_mode: self.mode,
            use_atomic_modesetting: Some(self.atomic),
            enable_hardware_cursor: self.hardware_cursor != HardwareCursorPolicy::Disabled,
            cursor_policy: self.hardware_cursor,
            enable_vrr: self.vrr,
            allow_async_flip: self.async_flip,
            ..DrmOutputOptions::default()
        }
    }
}

fn parse_mode(value: &str) -> Result<PixelSize, String> {
    let (w, h) = value
        .split_once('x')
        .or_else(|| value.split_once('X'))
        .ok_or_else(|| format!("Invalid --mode '{value}', expected WxH (e.g. 1920x1080)"))?;
    let width: i32 = w
        .parse()
        .map_err(|_| format!("Invalid mode width in '{value}'"))?;
    let height: i32 = h
        .parse()
        .map_err(|_| format!("Invalid mode height in '{value}'"))?;
    if width <= 0 || height <= 0 {
        return Err(format!("Mode dimensions must be positive in '{value}'"));
    }
    Ok(PixelSize::new(width, height))
}

fn parse_scale(value: &str) -> Result<f64, String> {
    let scale: f64 = value
        .parse()
        .map_err(|_| format!("Invalid --scale '{value}'"))?;
    if !scale.is_finite() || !(0.25..=8.0).contains(&scale) {
        return Err(format!("--scale must be between 0.25 and 8.0, got '{value}'"));
    }
    Ok(scale)
}

fn parse_orientation(value: &str) -> Result<SurfaceOrientation, String> {
    match value {
        "0" | "normal" => Ok(SurfaceOrientation::Rotation0),
        "90" => Ok(SurfaceOrientation::Rotation90),
        "180" => Ok(SurfaceOrientation::Rotation180),
        "270" => Ok(SurfaceOrientation::Rotation270),
        _ => Err(format!(
            "Unknown --orientation '{value}', expected 0, 90, 180, or 270"
        )),
    }
}

fn parse_hw_cursor(value: &str) -> Result<HardwareCursorPolicy, String> {
    match value {
        "auto" => Ok(HardwareCursorPolicy::Auto),
        "on" | "always" => Ok(HardwareCursorPolicy::AlwaysVisible),
        "touch-hide" | "auto-hide-on-touch" => Ok(HardwareCursorPolicy::AutoHideOnTouch),
        "off" | "disabled" => Ok(HardwareCursorPolicy::Disabled),
        _ => Err(format!(
            "Unknown --hw-cursor policy '{value}', expected auto, on, touch-hide, or off"
        )),
    }
}

fn parse_renderer(value: &str) -> Result<RendererChoice, String> {
    match value {
        "auto" => Ok(RendererChoice::Auto),
        "skia" => Ok(RendererChoice::Skia),
        "progpu" => Ok(RendererChoice::ProGpu),
        "progpu-rust" => Ok(RendererChoice::ProGpuRust),
        _ => Err(format!(
            "Unknown --renderer '{value}', expected auto, skia, progpu, or progpu-rust"
        )),
    }
}

fn parse_input(value: &str) -> Result<InputBackendChoice, String> {
    match value {
        "auto" => Ok(InputBackendChoice::Auto),
        "libinput" => Ok(InputBackendChoice::LibInput),
        "evdev" => Ok(InputBackendChoice::EvDev),
        "null" => Ok(InputBackendChoice::Null),
        _ => Err(format!(
            "Unknown --input '{value}', expected auto, libinput, evdev, or null"
        )),
    }
}

/// Constructed Linux DRM/KMS or fbdev output backend along with optional direct-scanout
/// and hardware cursor plane handles for Ferro Desktop's compositor.
pub struct DrmOutputBundle {
    pub backend: Arc<dyn IOutputBackend>,
    pub direct_scanout_output: Option<Arc<ProGpuDrmOutput>>,
    pub hardware_cursor: Option<Arc<DrmHardwareCursorController>>,
    pub initial_size: (i32, i32),
    pub physical_size: (i32, i32),
    pub output_scale: i32,
    pub orientation: SurfaceOrientation,
    pub description: String,
}

/// Opens the requested DRM/KMS output backend with atomic modesetting, hardware cursor planes,
/// and ProGPU direct-scanout surface support when selected.
pub fn open_drm_output(
    opts: &EmbeddedOptions,
    renderer: ResolvedRenderer,
    software: bool,
    vulkan: &ferroui_vulkan::VulkanOptions,
) -> io::Result<DrmOutputBundle> {
    let drm_options = opts.to_drm_options();
    let card = opts.card.as_deref();

    if matches!(renderer, ResolvedRenderer::ProGpu | ResolvedRenderer::ProGpuRust) {
        let pg_opts = ProGpuDrmOutputOptions {
            drm_options,
            allocation_mode: if software {
                ProGpuScanoutAllocationMode::MappedDumbOnly
            } else {
                ProGpuScanoutAllocationMode::Auto
            },
            ..ProGpuDrmOutputOptions::default()
        };
        let output = ProGpuDrmOutput::new(card, false, Some(pg_opts))?;
        let scale = output.scaling().max(0.25);
        let px = output.pixel_size();
        let initial_size = (
            ((px.width as f64) / scale).round().max(1.0) as i32,
            ((px.height as f64) / scale).round().max(1.0) as i32,
        );
        let output_scale = scale.ceil().max(1.0) as i32;
        let atomic = output.atomic_controller().is_atomic();
        let hw_cursor = output.hardware_cursor().cloned();
        let description = format!(
            "DRM/KMS ProGPU direct-scanout ({}x{}, scale {:.2}, atomic={}, hw-cursor={})",
            px.width,
            px.height,
            scale,
            if atomic { "on" } else { "legacy" },
            if hw_cursor.is_some() { "on" } else { "off" }
        );
        return Ok(DrmOutputBundle {
            direct_scanout_output: Some(output.clone()),
            hardware_cursor: hw_cursor,
            backend: output,
            initial_size,
            physical_size: (px.width, px.height),
            output_scale,
            orientation: opts.orientation,
            description,
        });
    }

    // Skia on DRM/KMS: prefer Vulkan DRM/KMS (atomic + hw cursor) when hardware rendering is enabled,
    // falling back cleanly to EGL/GBM DrmOutput (also atomic + hw cursor).
    let backend: Arc<dyn IOutputBackend> = if !software {
        let vk_opts = VulkanDrmOutputOptions {
            drm_options: drm_options.clone(),
            vulkan_options: Some(vulkan.clone()),
            ..VulkanDrmOutputOptions::default()
        };
        match VulkanDrmOutput::new(card, false, Some(vk_opts)) {
            Ok(vk_out) => vk_out,
            Err(vk_err) => {
                eprintln!("Vulkan DRM/KMS unavailable ({vk_err}); falling back to DRM EGL/GBM.");
                DrmOutput::new(card, false, Some(drm_options))?
            }
        }
    } else {
        DrmOutput::new(card, false, Some(drm_options))?
    };

    let scale = backend.scaling().max(0.25);
    let px = backend.pixel_size();
    let initial_size = (
        ((px.width as f64) / scale).round().max(1.0) as i32,
        ((px.height as f64) / scale).round().max(1.0) as i32,
    );
    let output_scale = scale.ceil().max(1.0) as i32;
    let atomic = backend.atomic_controller().is_some_and(|a| a.is_atomic());
    let hw_cursor = backend.hardware_cursor();
    let description = format!(
        "DRM/KMS ({}x{}, scale {:.2}, atomic={}, hw-cursor={})",
        px.width,
        px.height,
        scale,
        if atomic { "on" } else { "legacy" },
        if hw_cursor.is_some() { "on" } else { "off" }
    );
    Ok(DrmOutputBundle {
        backend,
        direct_scanout_output: None,
        hardware_cursor: hw_cursor,
        initial_size,
        physical_size: (px.width, px.height),
        output_scale,
        orientation: opts.orientation,
        description,
    })
}

/// Opens a legacy Linux `/dev/fbN` framebuffer output backend.
pub fn open_fbdev_output(opts: &EmbeddedOptions) -> io::Result<DrmOutputBundle> {
    let fb_opts = FbDevOutputOptions {
        file_name: opts.card.clone(),
        scaling: opts.scaling,
        ..FbDevOutputOptions::default()
    };
    let output = FbdevOutput::with_options(fb_opts)?;
    let scale = output.scaling().max(0.25);
    let px = output.pixel_size();
    let initial_size = (
        ((px.width as f64) / scale).round().max(1.0) as i32,
        ((px.height as f64) / scale).round().max(1.0) as i32,
    );
    let output_scale = scale.ceil().max(1.0) as i32;
    let description = format!("fbdev ({}x{}, scale {:.2})", px.width, px.height, scale);
    Ok(DrmOutputBundle {
        backend: output,
        direct_scanout_output: None,
        hardware_cursor: None,
        initial_size,
        physical_size: (px.width, px.height),
        output_scale,
        orientation: SurfaceOrientation::Rotation0,
        description,
    })
}

/// Builds the selected input backend for DRM/KMS and fbdev sessions.
pub fn build_input_backend(choice: InputBackendChoice) -> io::Result<Option<Rc<dyn IInputBackend>>> {
    match choice {
        InputBackendChoice::Auto => Ok(None),
        InputBackendChoice::LibInput => Ok(Some(Rc::new(LibInputBackend::new()))),
        InputBackendChoice::EvDev => Ok(Some(Rc::new(
            EvDevBackend::create_from_environment().map_err(io::Error::other)?,
        ))),
        InputBackendChoice::Null => Ok(Some(Rc::new(NullInputBackend::new()))),
    }
}

/// Launches, optionally auto-restarts (`--kiosk-restart`), and gracefully terminates
/// a `--kiosk-app` child bound to Ferro Desktop's private Wayland compositor socket.
pub struct KioskAppSupervisor {
    command: String,
    wayland_socket: OsString,
    auto_restart: bool,
    restart_backoff: Duration,
    last_spawn: Instant,
    restart_count: u32,
    child: Option<Child>,
}

impl KioskAppSupervisor {
    pub fn spawn(command: &str, wayland_socket: &OsStr, auto_restart: bool) -> io::Result<Self> {
        let child = Self::launch_child(command, wayland_socket)?;
        eprintln!(
            "Kiosk app started (pid={}, auto-restart={}) on WAYLAND_DISPLAY={}",
            child.id(),
            auto_restart,
            wayland_socket.to_string_lossy()
        );
        Ok(Self {
            command: command.to_owned(),
            wayland_socket: wayland_socket.to_os_string(),
            auto_restart,
            restart_backoff: Duration::from_secs(1),
            last_spawn: Instant::now(),
            restart_count: 0,
            child: Some(child),
        })
    }

    fn launch_child(command: &str, wayland_socket: &OsStr) -> io::Result<Child> {
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c")
            .arg(command)
            .env("WAYLAND_DISPLAY", wayland_socket)
            .env("XDG_SESSION_TYPE", "wayland")
            .env_remove("DISPLAY");
        cmd.spawn()
    }

    /// Checks whether the supervised kiosk child has exited, and respawns it when
    /// `auto_restart` is enabled (rate-limited by `restart_backoff`).
    pub fn poll(&mut self) -> bool {
        if let Some(child) = self.child.as_mut() {
            match child.try_wait() {
                Ok(Some(status)) => {
                    eprintln!("Kiosk app exited with status {status}");
                    self.child = None;
                }
                Ok(None) => return false,
                Err(_) => {
                    self.child = None;
                }
            }
        }
        if !self.auto_restart || self.child.is_some() {
            return false;
        }
        if self.last_spawn.elapsed() < self.restart_backoff {
            return false;
        }
        self.last_spawn = Instant::now();
        match Self::launch_child(&self.command, &self.wayland_socket) {
            Ok(child) => {
                self.restart_count = self.restart_count.saturating_add(1);
                eprintln!(
                    "Kiosk app restarted (attempt {}, pid={}) on WAYLAND_DISPLAY={}",
                    self.restart_count,
                    child.id(),
                    self.wayland_socket.to_string_lossy()
                );
                self.child = Some(child);
                true
            }
            Err(error) => {
                eprintln!("Failed to restart kiosk app: {error}");
                false
            }
        }
    }

    /// Gracefully sends `SIGTERM`, waits briefly for clean exit, and falls back to `SIGKILL`.
    pub fn terminate(&mut self) {
        let Some(mut child) = self.child.take() else {
            return;
        };
        if matches!(child.try_wait(), Ok(Some(_))) {
            return;
        }
        let pid = child.id() as libc::pid_t;
        if pid > 0 {
            // SAFETY: `pid` is the live child process owned by this supervisor.
            unsafe {
                let _ = libc::kill(pid, libc::SIGTERM);
            }
            let deadline = Instant::now() + Duration::from_millis(500);
            while Instant::now() < deadline {
                if matches!(child.try_wait(), Ok(Some(_))) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    }
}

impl Drop for KioskAppSupervisor {
    fn drop(&mut self) {
        self.terminate();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_embedded_drm_cursor_kiosk_and_renderer_options() {
        let mut opts = EmbeddedOptions::default();
        let args = [
            "--card=/dev/dri/card1",
            "--mode=1920x1080",
            "--scale=1.5",
            "--orientation=90",
            "--no-atomic",
            "--hw-cursor=touch-hide",
            "--no-direct-scanout",
            "--vrr",
            "--async-flip",
            "--kiosk",
            "--kiosk-app=foot --fullscreen",
            "--kiosk-restart",
            "--renderer=skia",
            "--input=null",
        ];
        for arg in args {
            assert_eq!(opts.try_parse_arg(arg), Some(Ok(())));
        }

        assert_eq!(opts.card.as_deref(), Some("/dev/dri/card1"));
        assert_eq!(opts.mode, Some(PixelSize::new(1920, 1080)));
        assert_eq!(opts.scaling, 1.5);
        assert_eq!(opts.orientation, SurfaceOrientation::Rotation90);
        assert!(!opts.atomic);
        assert_eq!(opts.hardware_cursor, HardwareCursorPolicy::AutoHideOnTouch);
        assert!(!opts.direct_scanout);
        assert!(opts.vrr);
        assert!(opts.async_flip);
        assert!(opts.kiosk);
        assert_eq!(opts.kiosk_app.as_deref(), Some("foot --fullscreen"));
        assert!(opts.kiosk_restart);
        assert_eq!(opts.renderer, RendererChoice::Skia);
        assert_eq!(opts.input, InputBackendChoice::Null);

        let drm = opts.to_drm_options();
        assert_eq!(drm.scaling, 1.5);
        assert_eq!(drm.orientation, SurfaceOrientation::Rotation90);
        assert_eq!(drm.video_mode, Some(PixelSize::new(1920, 1080)));
        assert_eq!(drm.use_atomic_modesetting, Some(false));
        assert!(drm.enable_hardware_cursor);
        assert_eq!(drm.cursor_policy, HardwareCursorPolicy::AutoHideOnTouch);
        assert!(drm.enable_vrr);
        assert!(drm.allow_async_flip);
    }

    #[test]
    fn disabled_hw_cursor_propagates_to_drm_options_and_rejects_invalid_flags() {
        let mut opts = EmbeddedOptions::default();
        assert_eq!(opts.try_parse_arg("--hw-cursor=off"), Some(Ok(())));
        let drm = opts.to_drm_options();
        assert!(!drm.enable_hardware_cursor);
        assert_eq!(drm.cursor_policy, HardwareCursorPolicy::Disabled);

        assert!(opts.try_parse_arg("--mode=1920").unwrap().is_err());
        assert!(opts.try_parse_arg("--mode=0x1080").unwrap().is_err());
        assert!(opts.try_parse_arg("--scale=0").unwrap().is_err());
        assert!(opts.try_parse_arg("--orientation=45").unwrap().is_err());
        assert!(opts.try_parse_arg("--hw-cursor=bogus").unwrap().is_err());
        assert!(opts.try_parse_arg("--renderer=bogus").unwrap().is_err());
        assert!(opts.try_parse_arg("--input=bogus").unwrap().is_err());
        assert!(opts.try_parse_arg("--kiosk-app=").unwrap().is_err());
        assert!(opts.try_parse_arg("--unrelated").is_none());
    }

    #[test]
    fn kiosk_supervisor_restarts_exited_child_and_terminates_cleanly() {
        let mut sup = KioskAppSupervisor::spawn("exit 0", OsStr::new("ferro-test-0"), true)
            .expect("spawn kiosk child");
        sup.restart_backoff = Duration::from_millis(10);
        // Wait for the short-lived child to exit and observe one automatic restart.
        let deadline = Instant::now() + Duration::from_secs(2);
        let mut restarted = false;
        while Instant::now() < deadline {
            if sup.poll() {
                restarted = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(restarted, "kiosk supervisor should restart exited child when --kiosk-restart is enabled");
        assert!(sup.restart_count >= 1);
        sup.terminate();
        assert!(sup.child.is_none());
    }
}
