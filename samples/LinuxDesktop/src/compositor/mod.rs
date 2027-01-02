//! Scene host for the FerroUI-composited desktop. Protocol dispatch runs on
//! its own thread. Only the UI dispatcher touches controls and composition visuals.
pub mod direct_scanout;
pub mod scene;

use crate::compositor::direct_scanout::{
    DirectScanoutDecision, DirectScanoutPlanner, DirectScanoutTelemetry,
};
use crate::compositor_server::{CursorState, Input, Scene, Server, ServerConfig};
use crate::drm_host::KioskAppSupervisor;
use crate::session::{ClientWindow, Session, SnapSide, Snapshot};
use crate::shell::appearance::ThemeController;
use crate::{services::ApplicationCatalog, shell};
use ferroui_base::input::StandardCursorType;
use ferroui_base::platform::surfaces::DirectScanoutPresentOutcome;
use ferroui_base::rendering::composition::CompositionVisual;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::Ref;
use ferroui_controls::application_lifetimes::ISingleViewApplicationLifetime;
use ferroui_controls::{Application, Control, Window, WindowState};
use ferroui_freedesktop::ui_thread_object::UiThreadHandle;
use ferroui_linuxframebuffer::{
    CursorImageData, DrmHardwareCursorController, ExternalDmaBufDescriptor, ProGpuDrmOutput,
};
use ferroui_platform_integration::LinuxFramebufferLifetime;
use ferroui_view::Element;
use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::io;
use std::os::fd::AsRawFd;
use std::rc::{Rc, Weak};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
use std::time::Duration;

/// Embedded DRM/KMS or fbdev compositor host configuration passed to [`run_embedded`].
pub struct EmbeddedCompositorHost {
    pub direct_scanout_output: Option<Arc<ProGpuDrmOutput>>,
    pub hardware_cursor: Option<Arc<DrmHardwareCursorController>>,
    pub initial_size: (i32, i32),
    pub physical_size: (i32, i32),
    pub output_scale: i32,
    pub rotated: bool,
    pub direct_scanout_enabled: bool,
    pub kiosk: bool,
    pub kiosk_app: Option<String>,
    pub kiosk_restart: bool,
}

fn collect_primary_plane_dmabuf_formats(drm: &ProGpuDrmOutput) -> Vec<(u32, u64)> {
    let mut pairs = Vec::new();
    if let Some(primary) = drm.atomic_controller().primary_plane() {
        for &fourcc in primary.format_modifiers.formats() {
            let modifiers = primary.format_modifiers.modifiers_for(fourcc);
            if modifiers.is_empty() {
                pairs.push((fourcc, 0));
            } else {
                for &modifier in modifiers {
                    pairs.push((fourcc, modifier));
                }
            }
        }
    }
    pairs
}

struct KioskWatchdog {
    _supervisor: Rc<RefCell<KioskAppSupervisor>>,
    timer: Option<ferroui_system::Subscription>,
}

impl KioskWatchdog {
    fn start(
        command: Option<&str>,
        socket: &std::ffi::OsStr,
        auto_restart: bool,
    ) -> io::Result<Option<Self>> {
        let Some(cmd) = command else {
            return Ok(None);
        };
        let supervisor = Rc::new(RefCell::new(KioskAppSupervisor::spawn(
            cmd,
            socket,
            auto_restart,
        )?));
        let timer = if auto_restart {
            let sup = supervisor.clone();
            Some(DispatcherTimer::run(
                move || {
                    sup.borrow_mut().poll();
                    true
                },
                Duration::from_secs(1),
                DispatcherPriority::BACKGROUND,
            ))
        } else {
            None
        };
        Ok(Some(Self {
            _supervisor: supervisor,
            timer,
        }))
    }
}

impl Drop for KioskWatchdog {
    fn drop(&mut self) {
        if let Some(timer) = self.timer.take() {
            timer.dispose();
        }
    }
}

pub struct Desktop {
    server: Rc<Server>,
    scene: Rc<scene::ClientScene>,
    windows: RefCell<Snapshot>,
    changed: RefCell<Option<Rc<dyn Fn()>>>,
    extent: Cell<(i32, i32)>,
    physical_extent: Cell<(i32, i32)>,
    work_area: Cell<(i32, i32)>,
    direct_scanout_output: Option<Arc<ProGpuDrmOutput>>,
    hardware_cursor: Option<Arc<DrmHardwareCursorController>>,
    rotated: bool,
    overlay_visible: Cell<bool>,
    planner: RefCell<DirectScanoutPlanner>,
    last_cursor: RefCell<CursorState>,
}

impl Desktop {
    fn update(&self) {
        let frame = self.server.snapshot();
        self.apply_cursor(&frame.cursor);
        self.update_windows(&frame);
        if !self.try_direct_scanout(&frame) {
            self.scene.refresh(&frame);
        }
    }

    fn apply_cursor(&self, cursor: &CursorState) {
        if self.last_cursor.borrow().same_visual(cursor) {
            return;
        }
        *self.last_cursor.borrow_mut() = cursor.clone();
        self.scene.apply_cursor(cursor);
        if let Some(hw) = &self.hardware_cursor {
            match cursor {
                CursorState::Default => hw.set_standard_cursor(StandardCursorType::Arrow),
                CursorState::Hidden => hw.set_standard_cursor(StandardCursorType::None),
                CursorState::Named(name) => {
                    hw.set_standard_cursor(scene::standard_cursor_from_wayland_name(name));
                }
                CursorState::Surface {
                    pixels,
                    hotspot_x,
                    hotspot_y,
                } => {
                    if pixels.width > 0 && pixels.height > 0 {
                        let image = CursorImageData::from_bgra8888(
                            pixels.width as u32,
                            pixels.height as u32,
                            *hotspot_x,
                            *hotspot_y,
                            &pixels.bytes,
                            true,
                        );
                        hw.set_custom_cursor(image);
                    } else {
                        hw.set_standard_cursor(StandardCursorType::None);
                    }
                }
            }
        }
    }

    fn try_direct_scanout(&self, frame: &Scene) -> bool {
        let physical_size = self.direct_scanout_output.as_ref().map_or_else(
            || self.physical_extent.get(),
            |drm| {
                let px = drm.physical_resolution();
                (px.width, px.height)
            },
        );
        let decision = self.planner.borrow().evaluate(
            frame,
            self.extent.get(),
            physical_size,
            self.overlay_visible.get(),
            self.rotated,
            self.direct_scanout_output.is_some(),
        );
        let presented = match (&self.direct_scanout_output, decision) {
            (Some(drm), DirectScanoutDecision::ScanoutDmaBuf { .. }) => {
                if let Some(dmabuf) = frame.surfaces.first().and_then(|s| s.dmabuf.as_ref()) {
                    let desc = ExternalDmaBufDescriptor {
                        fd: dmabuf.fd.as_raw_fd(),
                        width: dmabuf.width,
                        height: dmabuf.height,
                        stride: dmabuf.stride,
                        offset: dmabuf.offset,
                        drm_format: dmabuf.drm_format,
                        modifier: dmabuf.modifier,
                    };
                    matches!(
                        drm.present_external_dmabuf(&desc),
                        Ok(DirectScanoutPresentOutcome::Presented)
                    )
                } else {
                    false
                }
            }
            (Some(drm), DirectScanoutDecision::ScanoutShm { .. }) => {
                if let Some(surface) = frame.surfaces.first() {
                    let p = &surface.pixels;
                    p.width > 0
                        && p.height > 0
                        && matches!(
                            drm.present_external_bgra8888(
                                p.width as u32,
                                p.height as u32,
                                &p.bytes
                            ),
                            Ok(DirectScanoutPresentOutcome::Presented)
                        )
                } else {
                    false
                }
            }
            _ => false,
        };

        if !presented {
            if let Some(drm) = &self.direct_scanout_output {
                drm.end_external_scanout();
            }
        }
        self.planner
            .borrow_mut()
            .record_outcome(decision, presented);

        if presented {
            let serial = frame.serial;
            (self.server.present_callback())(serial);
        }
        presented
    }

    /// Notifies the compositor whether any shell overlay (launcher, quick settings,
    /// workspace overview, notification center, or notification banner) is visible above clients.
    ///
    /// When an overlay appears during fullscreen direct scanout, the output immediately
    /// drops back to FerroUI UI composition.
    pub fn set_overlay_visible(&self, visible: bool) {
        if self.overlay_visible.replace(visible) == visible {
            return;
        }
        if visible && self.planner.borrow().is_active() {
            if let Some(drm) = &self.direct_scanout_output {
                drm.end_external_scanout();
            }
        }
        self.update();
    }

    /// Returns live direct-scanout eligibility and transition telemetry.
    pub fn direct_scanout_telemetry(&self) -> DirectScanoutTelemetry {
        self.planner.borrow().telemetry()
    }

    // Pixel commits should not rebuild taskbar buttons or workspace controls.
    fn update_windows(&self, frame: &Scene) {
        let mut model = self.windows.borrow_mut();
        let matching = model.current_workspace == frame.current_workspace
            && model.workspace_names.len() == frame.workspace_count
            && model.windows.len() == frame.windows.len()
            && model.windows.iter().zip(&frame.windows).all(|(a, b)| {
                u64::from(a.id) == b.id
                    && a.title == b.title
                    && a.app_id == b.app_id
                    && a.last_activation == b.last_activation
                    && a.active == b.focused
                    && a.minimized == b.minimized
                    && a.maximized == b.maximized
                    && a.fullscreen == b.fullscreen
                    && a.above == b.above
                    && a.workspace == Some(b.workspace)
            });
        if matching {
            return;
        }
        model.current_workspace = frame.current_workspace;
        if model.workspace_names.len() != frame.workspace_count {
            model.workspace_names = (1..=frame.workspace_count)
                .map(|i| format!("Workspace {i}"))
                .collect();
        }
        model.windows = frame
            .windows
            .iter()
            .filter_map(|w| {
                Some(ClientWindow {
                    id: u32::try_from(w.id).ok()?,
                    title: w.title.clone(),
                    app_id: w.app_id.clone(),
                    workspace: Some(w.workspace),
                    active: w.focused,
                    minimized: w.minimized,
                    maximized: w.maximized,
                    partially_maximized: false,
                    fullscreen: w.fullscreen,
                    can_fullscreen: true,
                    above: w.above,
                    can_raise: true,
                    last_activation: w.last_activation,
                    can_maximize: true,
                    can_snap: true,
                    can_move_workspace: true,
                    can_minimize: true,
                    can_close: true,
                })
            })
            .collect();
        drop(model);
        if let Some(changed) = self.changed.borrow().clone() {
            changed();
        }
    }

    pub fn element(&self) -> Element {
        self.scene.element()
    }
    pub fn window_visual(&self, window: u32) -> Option<Rc<CompositionVisual>> {
        self.scene.window_visual(window)
    }

    /// Normalized client frames in stacking order for the workspace strip.
    /// Read geometry on overview navigation, independently of client pixel commits.
    pub fn workspace_outlines(&self) -> Vec<Vec<ferroui_base::Rect>> {
        let scene = self.server.snapshot();
        let (w, h) = self.extent.get();
        let (w, h) = (f64::from(w.max(1)), f64::from(h.max(1)));
        let mut spaces = vec![Vec::new(); scene.workspace_count];
        for win in scene.windows.iter().filter(|w| !w.minimized) {
            if let Some(space) = spaces.get_mut(win.workspace) {
                space.push(ferroui_base::Rect::new(
                    f64::from(win.x) / w, f64::from(win.y) / h,
                    f64::from(win.width) / w, f64::from(win.height) / h,
                ));
            }
        }
        spaces
    }

    pub fn client_has_focus(&self) -> bool {
        self.scene.has_keyboard_focus()
    }
    pub fn focus_client(&self) {
        self.scene.focus();
    }
    pub fn display(&self) -> OsString {
        self.server.socket_name().into()
    }
    pub fn snapshot(&self) -> Snapshot {
        self.windows.borrow().clone()
    }
    pub fn subscribe(&self, f: impl Fn() + 'static) {
        self.changed.replace(Some(Rc::new(f)));
    }

    fn request(&self, id: u32, command: impl FnOnce(u64) -> Input) -> bool {
        if !self.windows.borrow().windows.iter().any(|w| w.id == id) {
            return false;
        }
        self.server.send(command(id.into()));
        true
    }
    pub fn close(&self, id: u32) -> bool {
        self.request(id, Input::Close)
    }
    pub fn activate(&self, id: u32) -> bool {
        self.request(id, Input::Activate)
    }
    pub fn minimize(&self, id: u32) -> bool {
        self.request(id, Input::Minimize)
    }
    pub fn toggle_maximized(&self, id: u32) -> bool {
        self.request(id, Input::Maximize)
    }

    pub fn toggle_fullscreen(&self, id: u32) -> bool {
        self.request(id, Input::Fullscreen)
    }
    pub fn toggle_above(&self, id: u32) -> bool {
        self.request(id, Input::AlwaysOnTop)
    }
    pub fn add_workspace(&self) -> bool {
        if self.windows.borrow().workspace_names.len() >= 256 {
            return false;
        }
        self.server.send(Input::AddWorkspace);
        true
    }
    pub fn can_remove_last(&self) -> bool {
        let model = self.windows.borrow();
        model.workspace_names.len() > 1
            && !model
                .windows
                .iter()
                .any(|w| w.workspace == Some(model.workspace_names.len() - 1))
    }
    pub fn remove_empty_last_workspace(&self) -> bool {
        if !self.can_remove_last() {
            return false;
        }
        self.server.send(Input::RemoveWorkspace);
        true
    }
    pub fn switch_workspace(&self, i: usize) -> bool {
        if i >= self.windows.borrow().workspace_names.len() {
            return false;
        }
        self.server.send(Input::SwitchWorkspace(i));
        true
    }
    pub fn move_to_workspace(&self, id: u32, workspace: usize) -> bool {
        if workspace >= self.windows.borrow().workspace_names.len() {
            return false;
        }
        self.request(id, |id| Input::MoveToWorkspace { id, workspace })
    }

    pub fn resize(&self, width: i32, height: i32) {
        let size = (width.max(1), height.max(1));
        if self.extent.replace(size) != size {
            self.server.send(Input::Resize {
                width: size.0,
                height: size.1,
            });
        }
    }
    pub fn set_panel_insets(&self, top: f64, bottom: f64) {
        let insets = (top.round() as i32, bottom.round() as i32);
        if self.work_area.replace(insets) != insets {
            self.server.send(Input::WorkArea {
                top: insets.0,
                bottom: insets.1,
            });
        }
    }
    pub fn snap(&self, id: u32, side: SnapSide) -> bool {
        self.request(id, |id| Input::Snap {
            id,
            right: side == SnapSide::Right,
        })
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    app: &Ref<Application>,
    initial: shell::Scene,
    catalog: Rc<ApplicationCatalog>,
    themes: Rc<ThemeController>,
    socket: Option<&str>,
    managed: bool,
    kiosk: bool,
    kiosk_app: Option<&str>,
    kiosk_restart: bool,
    lease: Option<crate::session::wayland_commands::DisplayLease>,
) -> io::Result<()> {
    // Publishing a frame replaces the previous snapshot. Multiple protocol
    // commits before the UI tick require only one dispatch and one reconciliation.
    let recipient = Rc::new(RefCell::new(Weak::<Desktop>::new()));
    let handle = UiThreadHandle::register(recipient.clone());
    struct Registration(UiThreadHandle<RefCell<Weak<Desktop>>>);
    impl Drop for Registration {
        fn drop(&mut self) {
            self.0.unregister();
        }
    }
    let _registration = Registration(handle.clone());
    let queued = Arc::new(AtomicBool::new(false));
    let server = Rc::new(Server::start(1280, 800, socket, move || {
        if queued.swap(true, Ordering::AcqRel) {
            return;
        }
        let queued = queued.clone();
        drop(handle.call(move |slot| {
            queued.store(false, Ordering::Release);
            if let Some(host) = slot.borrow().upgrade() {
                host.update();
            }
        }));
    })?);
    let host = Rc::new(Desktop {
        scene: scene::ClientScene::new(server.clone()),
        server,
        windows: RefCell::default(),
        changed: RefCell::default(),
        extent: Cell::new((1280, 800)),
        physical_extent: Cell::new((1280, 800)),
        work_area: Cell::default(),
        direct_scanout_output: None,
        hardware_cursor: None,
        rotated: false,
        overlay_visible: Cell::new(initial != shell::Scene::Desktop && !kiosk),
        planner: RefCell::new(DirectScanoutPlanner::new(false)),
        last_cursor: RefCell::new(CursorState::Default),
    });
    recipient.replace(Rc::downgrade(&host));
    let session = Session::composed(host.clone());
    if let Some(lease) = lease {
        lease.include_child(host.server.socket_name())?;
        session.claim_commands(Some(lease))?;
        if std::env::var_os("FERRO_DESKTOP_CHILD_DISPLAY").as_deref()
            == Some(host.server.socket_name())
        {
            let status = std::process::Command::new("ferro-desktop-wayland")
                .arg("--publish-client-display")
                .status()?;
            if !status.success() {
                return Err(io::Error::other(
                    "Could not publish the compositor display for D-Bus activation",
                ));
            }
        }
    }
    let window = Window::new();
    window.set_title(Some("Ferro Desktop — FerroUI compositor".into()));
    window.set_width(1280.0);
    window.set_height(800.0);
    if managed || kiosk {
        window.set_window_state(WindowState::FullScreen);
    }
    let view = shell::view_with_kiosk(initial, catalog, Some(session), themes, managed, kiosk).mount();
    window.set_content(Some(Control::boxed(view)));
    host.update();
    let _kiosk_watchdog = KioskWatchdog::start(kiosk_app, host.server.socket_name(), kiosk_restart)?;
    eprintln!(
        "FerroUI compositor ready. WAYLAND_DISPLAY={}",
        host.server.socket_name().to_string_lossy()
    );
    app.run_window(window);
    Ok(())
}

/// Runs the FerroUI Wayland compositor directly on a fullscreen Linux DRM/KMS or fbdev
/// [`LinuxFramebufferLifetime`] with hardware cursor forwarding, fullscreen direct scanout,
/// and optional `--kiosk` / `--kiosk-app` / `--kiosk-restart` supervision.
pub(crate) fn run_embedded(
    app: &Ref<Application>,
    lifetime: &Rc<LinuxFramebufferLifetime>,
    initial: shell::Scene,
    catalog: Rc<ApplicationCatalog>,
    themes: Rc<ThemeController>,
    socket: Option<&str>,
    embedded: EmbeddedCompositorHost,
) -> io::Result<()> {
    let (init_w, init_h) = (embedded.initial_size.0.max(1), embedded.initial_size.1.max(1));
    let (phys_w, phys_h) = (
        embedded.physical_size.0.max(1),
        embedded.physical_size.1.max(1),
    );
    let dmabuf_formats = embedded
        .direct_scanout_output
        .as_ref()
        .map(|drm| collect_primary_plane_dmabuf_formats(drm))
        .unwrap_or_default();
    let recipient = Rc::new(RefCell::new(Weak::<Desktop>::new()));
    let handle = UiThreadHandle::register(recipient.clone());
    struct Registration(UiThreadHandle<RefCell<Weak<Desktop>>>);
    impl Drop for Registration {
        fn drop(&mut self) {
            self.0.unregister();
        }
    }
    let _registration = Registration(handle.clone());
    let queued = Arc::new(AtomicBool::new(false));
    let server = Rc::new(Server::start_with_config(
        ServerConfig {
            width: init_w,
            height: init_h,
            scale: embedded.output_scale.max(1),
            dmabuf_formats,
        },
        socket,
        move || {
            if queued.swap(true, Ordering::AcqRel) {
                return;
            }
            let queued = queued.clone();
            drop(handle.call(move |slot| {
                queued.store(false, Ordering::Release);
                if let Some(host) = slot.borrow().upgrade() {
                    host.update();
                }
            }));
        },
    )?);
    let host = Rc::new(Desktop {
        scene: scene::ClientScene::new(server.clone()),
        server,
        windows: RefCell::default(),
        changed: RefCell::default(),
        extent: Cell::new((init_w, init_h)),
        physical_extent: Cell::new((phys_w, phys_h)),
        work_area: Cell::default(),
        direct_scanout_output: embedded.direct_scanout_output,
        hardware_cursor: embedded.hardware_cursor,
        rotated: embedded.rotated,
        overlay_visible: Cell::new(initial != shell::Scene::Desktop && !embedded.kiosk),
        planner: RefCell::new(DirectScanoutPlanner::new(embedded.direct_scanout_enabled)),
        last_cursor: RefCell::new(CursorState::Default),
    });
    recipient.replace(Rc::downgrade(&host));
    let session = Session::composed(host.clone());
    let view = shell::view_with_kiosk(
        initial,
        catalog,
        Some(session),
        themes,
        false,
        embedded.kiosk,
    )
    .mount();
    lifetime.set_main_view(Some(view));
    host.update();
    let _kiosk_watchdog = KioskWatchdog::start(
        embedded.kiosk_app.as_deref(),
        host.server.socket_name(),
        embedded.kiosk_restart,
    )?;
    eprintln!(
        "FerroUI DRM compositor ready ({}x{} logical, {}x{} physical, scale={}x, kiosk={}, direct-scanout={}). WAYLAND_DISPLAY={}",
        init_w,
        init_h,
        phys_w,
        phys_h,
        embedded.output_scale.max(1),
        embedded.kiosk,
        embedded.direct_scanout_enabled,
        host.server.socket_name().to_string_lossy()
    );
    app.run_with_token(&lifetime.token());
    let stats = host.direct_scanout_telemetry();
    if stats.dmabuf_scanout_frames > 0 || stats.shm_scanout_frames > 0 {
        eprintln!(
            "Direct scanout summary: dmabuf_frames={}, shm_frames={}, composed_frames={}, atomic_rejections={}",
            stats.dmabuf_scanout_frames,
            stats.shm_scanout_frames,
            stats.composed_frames,
            stats.atomic_rejections
        );
    }
    Ok(())
}
