use super::{buffers, ClientWindow, CursorState, DmaBufSurface, Input, Pixels, Scene, Surface};
use smithay::{
    backend::allocator::{dmabuf::Dmabuf, Buffer as AllocatorBuffer, Format, Fourcc, Modifier},
    delegate_compositor, delegate_cursor_shape, delegate_dmabuf, delegate_output, delegate_shm,
    delegate_xdg_decoration, delegate_xdg_shell,
    desktop::{PopupKind, PopupManager},
    input::{
        pointer::{CursorIcon, CursorImageStatus, CursorImageSurfaceData},
        Seat, SeatState,
    },
    output::{Mode, Output, PhysicalProperties, Scale, Subpixel},
    reexports::{
        wayland_protocols::xdg::shell::server::xdg_toplevel,
        wayland_server::{
            backend::{ClientData as WaylandClientData, ClientId, DisconnectReason},
            protocol::{
                wl_buffer::WlBuffer, wl_callback::WlCallback, wl_output::WlOutput, wl_seat::WlSeat,
                wl_surface::WlSurface,
            },
            Client, DisplayHandle, Resource,
        },
    },
    utils::{Logical, Point, Rectangle, Serial, Size, Transform, SERIAL_COUNTER},
    wayland::{
        buffer::BufferHandler,
        compositor::{
            with_states, with_surface_tree_upward, BufferAssignment, CompositorClientState,
            CompositorHandler, CompositorState, RectangleKind, RegionAttributes,
            SubsurfaceCachedState, SurfaceAttributes, TraversalAction,
        },
        cursor_shape::CursorShapeManagerState,
        dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier},
        output::{OutputHandler, OutputManagerState},
        selection::data_device::DataDeviceState,
        shell::xdg::{
            PopupSurface, PositionerState, SurfaceCachedState, ToplevelSurface, XdgShellHandler,
            XdgShellState, XdgToplevelSurfaceData,
        },
        shm::{ShmHandler, ShmState},
        tablet_manager::TabletSeatHandler,
    },
};
use smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as DecorationMode;
use smithay::wayland::shell::xdg::decoration::{XdgDecorationHandler, XdgDecorationState};
use std::{collections::HashMap, io, sync::Arc, time::Instant};

#[derive(Default)]
pub(super) struct ClientData {
    compositor: CompositorClientState,
}
impl WaylandClientData for ClientData {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}

struct Image {
    id: u64,
    source: Arc<Pixels>,
    shown: Arc<Pixels>,
    buffer_opaque: bool,
    opaque: bool,
    dmabuf: Option<Arc<DmaBufSurface>>,
    held_buffer: Option<WlBuffer>,
    transform: Transform,
    scale: i32,
}

fn region_covers_rect(region: &RegionAttributes, width: i32, height: i32) -> bool {
    if width <= 0 || height <= 0 {
        return false;
    }
    let mut covered = false;
    for (kind, rect) in &region.rects {
        let full = rect.loc.x <= 0
            && rect.loc.y <= 0
            && rect.loc.x.saturating_add(rect.size.w) >= width
            && rect.loc.y.saturating_add(rect.size.h) >= height;
        match kind {
            RectangleKind::Add if full => covered = true,
            RectangleKind::Subtract
                if rect.loc.x < width
                    && rect.loc.y < height
                    && rect.loc.x.saturating_add(rect.size.w) > 0
                    && rect.loc.y.saturating_add(rect.size.h) > 0 =>
            {
                covered = false;
            }
            _ => {}
        }
    }
    covered
}

pub(super) struct Window {
    pub role: ToplevelSurface,
    pub id: u64,
    pub location: Point<i32, Logical>,
    pub(super) saved: Option<Rectangle<i32, Logical>>,
    pub hidden: bool,
    last_activation: u64,
    pub fullscreen: bool,
    pub maximized: bool,
    pub above: bool,
    pub workspace: usize,
}

pub(super) struct Hit {
    pub wl: WlSurface,
    pub view: Surface,
}

struct PendingFrame {
    scene: u64,
    surface: WlSurface,
    callbacks: Vec<WlCallback>,
}

pub(super) struct State {
    pub display: DisplayHandle,
    pub running: bool,
    compositor: CompositorState,
    shm: ShmState,
    dmabuf: DmabufState,
    _dmabuf_global: DmabufGlobal,
    _cursor_shape: CursorShapeManagerState,
    shell: XdgShellState,
    pub(super) seats: SeatState<Self>,
    pub(super) seat: Seat<Self>,
    pub(super) selection: DataDeviceState,
    output: Output,
    mode: Mode,
    logical_size: Size<i32, Logical>,
    output_scale: i32,
    work_area: (i32, i32),
    current_workspace: usize,
    workspace_count: usize,
    pub(super) popups: PopupManager,
    images: HashMap<WlSurface, Image>,
    pub(super) windows: Vec<Window>,
    pub(super) hits: Vec<Hit>,
    pub(super) focused: Option<u64>,
    pub(super) pointer_at: Option<Point<f64, Logical>>,
    pub(super) pointer_target: Option<(WlSurface, Point<f64, Logical>)>,
    pub(super) drag: Option<super::seat::Drag>,
    pub(super) host_keyboard: super::seat::HostKeyboard,
    cursor_status: CursorImageStatus,
    cursor: CursorState,
    pending_frames: Vec<PendingFrame>,
    pending_releases: Vec<(u64, WlBuffer)>,
    visible_since: HashMap<WlSurface, u64>,
    pub(super) dirty: bool,
    serial: u64,
    activation: u64,
    next: u64,
    start: Instant,
}

impl State {
    pub fn new(
        dh: &DisplayHandle,
        width: i32,
        height: i32,
        scale: i32,
        extra_dmabuf_formats: &[(u32, u64)],
    ) -> io::Result<Self> {
        let mut seats = SeatState::new();
        let mut seat = seats.new_wl_seat(dh, "FerroUI");
        seat.add_keyboard(Default::default(), 400, 25)
            .map_err(io::Error::other)?;
        seat.add_pointer();
        seat.add_touch();
        let output = Output::new(
            "FERRO-1".into(),
            PhysicalProperties {
                size: (0, 0).into(),
                subpixel: Subpixel::Unknown,
                make: "FerroUI".into(),
                model: "Desktop output".into(),
            },
        );
        output.create_global::<Self>(dh);
        let _manager = OutputManagerState::new_with_xdg_output::<Self>(dh);
        XdgDecorationState::new::<Self>(dh);
        let cursor_shape = CursorShapeManagerState::new::<Self>(dh);
        let mut dmabuf = DmabufState::new();
        let supported_fourccs = [
            Fourcc::Xrgb8888,
            Fourcc::Argb8888,
            Fourcc::Xbgr8888,
            Fourcc::Abgr8888,
        ];
        let mut dmabuf_formats: Vec<Format> = Vec::new();
        let mut push_unique = |code: Fourcc, modifier: Modifier| {
            let entry = Format { code, modifier };
            if !dmabuf_formats.contains(&entry) {
                dmabuf_formats.push(entry);
            }
        };
        for &(fourcc, raw_modifier) in extra_dmabuf_formats {
            if let Ok(code) = Fourcc::try_from(fourcc) {
                if supported_fourccs.contains(&code) {
                    push_unique(code, Modifier::from(raw_modifier));
                }
            }
        }
        for code in supported_fourccs {
            push_unique(code, Modifier::Linear);
            push_unique(code, Modifier::Invalid);
        }
        let dmabuf_global = dmabuf.create_global::<Self>(dh, dmabuf_formats);
        let output_scale = scale.max(1);
        let logical_size: Size<i32, Logical> = (width, height).into();
        let mode = Mode {
            size: (
                width.saturating_mul(output_scale),
                height.saturating_mul(output_scale),
            )
                .into(),
            refresh: 60_000,
        };
        output.change_current_state(
            Some(mode),
            Some(Transform::Normal),
            Some(Scale::Integer(output_scale)),
            Some((0, 0).into()),
        );
        output.set_preferred(mode);
        Ok(Self {
            display: dh.clone(),
            running: true,
            compositor: CompositorState::new::<Self>(dh),
            shm: ShmState::new::<Self>(dh, vec![]),
            dmabuf,
            _dmabuf_global: dmabuf_global,
            _cursor_shape: cursor_shape,
            shell: XdgShellState::new::<Self>(dh),
            seats,
            seat,
            selection: DataDeviceState::new::<Self>(dh),
            output,
            mode,
            logical_size,
            output_scale,
            work_area: (0, 0),
            current_workspace: 0,
            workspace_count: super::INITIAL_WORKSPACES,
            popups: PopupManager::default(),
            images: HashMap::new(),
            windows: vec![],
            hits: vec![],
            focused: None,
            pointer_at: None,
            pointer_target: None,
            drag: None,
            host_keyboard: Default::default(),
            cursor_status: CursorImageStatus::default_named(),
            cursor: CursorState::Default,
            pending_frames: Vec::new(),
            pending_releases: Vec::new(),
            visible_since: HashMap::new(),
            dirty: false,
            serial: 0,
            activation: 0,
            next: 1,
            start: Instant::now(),
        })
    }

    pub(super) fn set_cursor_status(&mut self, status: CursorImageStatus) {
        self.cursor_status = status;
        self.refresh_cursor_state();
        self.dirty = true;
    }

    fn refresh_cursor_state(&mut self) {
        self.cursor = match &self.cursor_status {
            CursorImageStatus::Hidden => CursorState::Hidden,
            CursorImageStatus::Named(icon) => {
                if *icon == CursorIcon::Default {
                    CursorState::Default
                } else {
                    CursorState::Named(icon.name().to_owned())
                }
            }
            CursorImageStatus::Surface(wl) => {
                if !wl.is_alive() {
                    CursorState::Default
                } else if let Some(im) = self.images.get(wl) {
                    let hotspot = with_states(wl, |s| {
                        s.data_map
                            .get::<CursorImageSurfaceData>()
                            .map(|d| d.lock().unwrap().hotspot)
                            .unwrap_or_default()
                    });
                    CursorState::Surface {
                        pixels: im.shown.clone(),
                        hotspot_x: hotspot.x.saturating_mul(im.scale),
                        hotspot_y: hotspot.y.saturating_mul(im.scale),
                    }
                } else {
                    CursorState::Hidden
                }
            }
        };
    }

    fn id(&mut self) -> u64 {
        let id = self.next;
        self.next += 1;
        id
    }

    pub(super) fn geometry(&self, surface: &WlSurface) -> Rectangle<i32, Logical> {
        let declared = with_states(surface, |s| {
            s.cached_state
                .get::<SurfaceCachedState>()
                .current()
                .geometry
        });
        declared.unwrap_or_else(|| {
            let dims = self.images.get(surface).map_or((1, 1), |im| {
                (im.shown.width / im.scale, im.shown.height / im.scale)
            });
            Rectangle::from_size(dims.into())
        })
    }
    fn tree(
        &self,
        root: &WlSurface,
        window: u64,
        origin: Point<i32, Logical>,
        hits: &mut Vec<Hit>,
        frames: &mut Vec<PendingFrame>,
    ) {
        let position = |surface: &WlSurface,
                        states: &smithay::wayland::compositor::SurfaceData,
                        base: Point<i32, Logical>| {
            if surface == root {
                base
            } else {
                base + states
                    .cached_state
                    .get::<SubsurfaceCachedState>()
                    .current()
                    .location
            }
        };
        with_surface_tree_upward(
            root,
            origin,
            |surface, s, base| {
                if self.images.contains_key(surface) {
                    TraversalAction::DoChildren(position(surface, s, *base))
                } else {
                    TraversalAction::SkipChildren
                }
            },
            |surface, s, base| {
                let Some(im) = self.images.get(surface) else {
                    return;
                };
                let loc = position(surface, s, *base);
                let view = Surface {
                    id: im.id,
                    window,
                    x: loc.x,
                    y: loc.y,
                    width: im.shown.width / im.scale,
                    height: im.shown.height / im.scale,
                    opaque: im.opaque,
                    pixels: im.shown.clone(),
                    dmabuf: (im.transform == Transform::Normal)
                        .then(|| im.dmabuf.clone())
                        .flatten(),
                };
                let callbacks = std::mem::take(
                    &mut s
                        .cached_state
                        .get::<SurfaceAttributes>()
                        .current()
                        .frame_callbacks,
                );
                if !callbacks.is_empty() {
                    frames.push(PendingFrame {
                        scene: self.serial + 1,
                        surface: surface.clone(),
                        callbacks,
                    });
                }
                hits.push(Hit {
                    wl: surface.clone(),
                    view,
                });
            },
            |_, _, _| true,
        );
    }

    pub fn take_scene(&mut self) -> Option<Scene> {
        if !std::mem::take(&mut self.dirty) {
            return None;
        }
        self.popups.cleanup();
        let mut hits = vec![];
        let mut frames = vec![];
        let mut windows = vec![];
        for win in &self.windows {
            let surface = win.role.wl_surface();
            if !self.images.contains_key(surface) {
                continue;
            }
            let geometry = self.geometry(surface);
            let (title, app_id) = with_states(surface, |s| {
                let attrs = s
                    .data_map
                    .get::<XdgToplevelSurfaceData>()
                    .unwrap()
                    .lock()
                    .unwrap();
                (
                    attrs.title.clone().unwrap_or_default(),
                    attrs.app_id.clone().unwrap_or_default(),
                )
            });
            windows.push(ClientWindow {
                id: win.id,
                title,
                app_id,
                x: win.location.x,
                y: win.location.y,
                width: geometry.size.w,
                height: geometry.size.h,
                focused: self.focused == Some(win.id),
                last_activation: win.last_activation,
                minimized: win.hidden,
                maximized: win.maximized,
                fullscreen: win.fullscreen,
                workspace: win.workspace,
                above: win.above,
            });
            if win.hidden || win.workspace != self.current_workspace {
                continue;
            }
            self.tree(
                surface,
                win.id,
                win.location - geometry.loc,
                &mut hits,
                &mut frames,
            );
            let popups: Vec<_> = PopupManager::popups_for_surface(surface).collect();
            for (popup, offset) in popups.into_iter().rev() {
                self.tree(
                    popup.wl_surface(),
                    win.id,
                    win.location + offset - popup.geometry().loc,
                    &mut hits,
                    &mut frames,
                );
            }
        }
        self.serial += 1;
        self.pending_frames.extend(frames);
        let surfaces = hits.iter().map(|h| h.view.clone()).collect();
        let visible: std::collections::HashSet<_> = hits.iter().map(|h| &h.wl).collect();
        self.visible_since.retain(|surface, _| {
            if visible.contains(surface) {
                true
            } else {
                self.output.leave(surface);
                false
            }
        });
        for hit in &hits {
            self.visible_since.entry(hit.wl.clone()).or_insert_with(|| {
                self.output.enter(&hit.wl);
                self.serial
            });
        }
        self.hits = hits;
        self.refresh_pointer(self.start.elapsed().as_millis() as u32);
        Some(Scene {
            serial: self.serial,
            surfaces,
            windows,
            workspace_count: self.workspace_count,
            current_workspace: self.current_workspace,
            cursor: self.cursor.clone(),
        })
    }

    pub(super) fn area(&self) -> Rectangle<i32, Logical> {
        let (top, bottom) = self.work_area;
        Rectangle::new(
            (0, top).into(),
            (
                self.logical_size.w,
                (self.logical_size.h - top - bottom).max(1),
            )
                .into(),
        )
    }

    fn refit(&mut self) {
        let area = self.area();
        for win in self
            .windows
            .iter_mut()
            .filter(|w| w.maximized || w.fullscreen)
        {
            let rect = if win.fullscreen {
                Rectangle::from_size(self.logical_size)
            } else {
                area
            };
            win.location = rect.loc;
            win.role.with_pending_state(|s| s.size = Some(rect.size));
            win.role.send_pending_configure();
        }
        self.dirty = true;
    }

    fn maximize(&mut self, id: u64, value: bool, fullscreen: bool) {
        let area = self.area();
        let bounds = Rectangle::from_size(self.logical_size);
        let Some(idx) = self.windows.iter().position(|w| w.id == id) else {
            return;
        };
        let geometry = self
            .images
            .contains_key(self.windows[idx].role.wl_surface())
            .then(|| self.geometry(self.windows[idx].role.wl_surface()));
        let w = &mut self.windows[idx];
        if value && !w.maximized && !w.fullscreen {
            w.saved = geometry.map(|g| Rectangle::new(w.location, g.size));
        }
        if fullscreen {
            w.fullscreen = value;
        } else {
            w.maximized = value;
        }
        let frame = if w.fullscreen {
            Some(bounds)
        } else if w.maximized {
            Some(area)
        } else {
            w.saved.take()
        };
        if let Some(frame) = frame {
            w.location = frame.loc;
        }
        w.role.with_pending_state(|s| {
            s.size = frame.map(|r| r.size);
            s.states.unset(xdg_toplevel::State::Maximized);
            s.states.unset(xdg_toplevel::State::Fullscreen);
            if w.maximized {
                s.states.set(xdg_toplevel::State::Maximized);
            }
            if w.fullscreen {
                s.states.set(xdg_toplevel::State::Fullscreen);
            }
        });
        if w.role.is_initial_configure_sent() {
            w.role.send_pending_configure();
        }
        self.dirty = true;
    }

    /// Switch to floating in one configure. Moving a zoomed window reuses
    /// its saved client size; resizing one reuses its saved normal position.
    pub(super) fn normal_frame(
        &mut self,
        id: u64,
        position: Option<Point<i32, Logical>>,
        size: Option<Size<i32, Logical>>,
    ) {
        let Some(win) = self.windows.iter_mut().find(|w| w.id == id) else {
            return;
        };
        let was_zoomed = win.maximized || win.fullscreen;
        let saved = win.saved.take();
        win.maximized = false;
        win.fullscreen = false;
        if let Some(loc) = position.or(saved.map(|r| r.loc)) {
            win.location = loc;
        }
        if was_zoomed || size.is_some() {
            win.role.with_pending_state(|s| {
                s.states.unset(xdg_toplevel::State::Fullscreen);
                s.states.unset(xdg_toplevel::State::Maximized);
                s.size = size.or(saved.map(|r| r.size));
            });
            if win.role.is_initial_configure_sent() {
                win.role.send_pending_configure();
            }
        }
        self.dirty = true;
    }

    pub(super) fn minimize(&mut self, id: u64) {
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
            w.hidden = true;
            self.dirty = true;
        }
        self.hits.retain(|hit| hit.view.window != id);
        if self.focused == Some(id) {
            self.focus_last();
        }
    }

    fn focus_last(&mut self) {
        let top = self
            .windows
            .iter()
            .rev()
            .find(|w| {
                w.workspace == self.current_workspace
                    && !w.hidden
                    && self.images.contains_key(w.role.wl_surface())
            })
            .map(|w| w.id);
        self.focus(top);
    }

    fn raise(&mut self, id: u64) {
        let Some(idx) = self.windows.iter().position(|w| w.id == id) else {
            return;
        };
        let win = self.windows.remove(idx);
        let position = if win.above {
            self.windows.len()
        } else {
            self.windows.partition_point(|w| !w.above)
        };
        self.windows.insert(position, win);
        if idx != position {
            let order: HashMap<_, _> = self
                .windows
                .iter()
                .enumerate()
                .map(|(i, w)| (w.id, i))
                .collect();
            self.hits
                .sort_by_key(|h| order.get(&h.view.window).copied());
        }
    }

    pub(super) fn focus(&mut self, id: Option<u64>) {
        if self.focused != id {
            // A popup grab belongs to its toplevel and must not continue
            // capturing keys after switching desktop or minimizing that window.
            if let Some(root) = self
                .windows
                .iter()
                .find(|w| Some(w.id) == self.focused)
                .map(|w| w.role.wl_surface().clone())
            {
                let popups: Vec<_> = PopupManager::popups_for_surface(&root)
                    .map(|(p, _)| p)
                    .collect();
                if !popups.is_empty() {
                    for popup in popups {
                        let _ = PopupManager::dismiss_popup(&root, &popup);
                    }
                    if let Some(kbd) = self.seat.get_keyboard() {
                        kbd.unset_grab(self);
                    }
                    if let Some(ptr) = self.seat.get_pointer() {
                        ptr.unset_grab(
                            self,
                            SERIAL_COUNTER.next_serial(),
                            self.start.elapsed().as_millis() as u32,
                        );
                    }
                }
            }
        }
        if let Some(id) = id {
            let Some(w) = self.windows.iter_mut().find(|w| w.id == id) else {
                return;
            };
            if self.focused != Some(id) {
                self.activation = self.activation.saturating_add(1);
                w.last_activation = self.activation;
            }
            w.hidden = false;
            if self.current_workspace != w.workspace {
                self.hits.clear();
            }
            self.current_workspace = w.workspace;
            self.raise(id);
        }
        self.focused = id;
        for w in &self.windows {
            w.role.with_pending_state(|s| {
                if Some(w.id) == id {
                    s.states.set(xdg_toplevel::State::Activated);
                } else {
                    s.states.unset(xdg_toplevel::State::Activated);
                }
            });
            if w.role.is_initial_configure_sent() {
                w.role.send_pending_configure();
            }
        }
        if let Some(keyboard) = self.seat.get_keyboard() {
            let surface = id.and_then(|id| {
                self.windows
                    .iter()
                    .find(|w| w.id == id)
                    .map(|w| w.role.wl_surface().clone())
            });
            keyboard.set_focus(self, surface, SERIAL_COUNTER.next_serial());
        }
        self.dirty = true;
    }

    fn switch_workspace(&mut self, workspace: usize) {
        if workspace >= self.workspace_count || self.current_workspace == workspace {
            return;
        }
        self.current_workspace = workspace;
        self.drag = None;
        self.hits.clear();
        self.focus_last();
    }

    fn defer_or_release_buffer(&mut self, surface: &WlSurface, buffer: Option<WlBuffer>) {
        let Some(buf) = buffer else {
            return;
        };
        if !buf.is_alive() {
            return;
        }
        // Keep DMA-BUF buffers referenced until the replacing scene completes presentation
        // (e.g., KMS page flip off the previous buffer) to prevent client tearing/overwrite.
        if self.visible_since.contains_key(surface) {
            self.pending_releases.push((self.serial + 1, buf));
        } else {
            buf.release();
        }
    }

    pub fn input(&mut self, event: Input) {
        match event {
            Input::Presented(serial) => {
                let now = self.start.elapsed().as_millis() as u32;
                self.pending_frames.retain_mut(|batch| {
                    if !batch.surface.is_alive() {
                        return false;
                    }
                    // Several commits can coalesce into one composed frame. A
                    // hidden surface (or one just revealed in a newer scene)
                    // must not receive credit for an unrelated presentation.
                    if batch.scene <= serial
                        && self
                            .visible_since
                            .get(&batch.surface)
                            .is_some_and(|since| *since <= serial)
                    {
                        for callback in batch.callbacks.drain(..) {
                            callback.done(now);
                        }
                        false
                    } else {
                        true
                    }
                });
                self.pending_releases.retain(|(release_scene, buf)| {
                    if !buf.is_alive() {
                        return false;
                    }
                    if *release_scene <= serial {
                        buf.release();
                        false
                    } else {
                        true
                    }
                });
            }
            Input::Resize { width, height }
                if width > 0 && height > 0 && self.logical_size != (width, height).into() =>
            {
                let old = self.mode;
                self.logical_size = (width, height).into();
                self.mode.size = (
                    width.saturating_mul(self.output_scale),
                    height.saturating_mul(self.output_scale),
                )
                    .into();
                self.output
                    .change_current_state(Some(self.mode), None, None, None);
                self.output.set_preferred(self.mode);
                self.output.delete_mode(old);
                self.refit();
            }
            Input::Resize { .. } => {}
            Input::WorkArea { top, bottom } => {
                if self.work_area != (top, bottom) {
                    self.work_area = (top.max(0), bottom.max(0));
                    self.refit();
                }
            }
            Input::Activate(id) => self.focus(Some(id)),
            Input::Minimize(id) => self.minimize(id),
            Input::SwitchWorkspace(index) => self.switch_workspace(index),
            Input::AddWorkspace => {
                self.workspace_count += 1;
                self.switch_workspace(self.workspace_count - 1);
            }
            Input::RemoveWorkspace => {
                let last = self.workspace_count - 1;
                if last > 0 && !self.windows.iter().any(|w| w.workspace == last) {
                    if self.current_workspace == last {
                        self.switch_workspace(last - 1);
                    }
                    self.workspace_count -= 1;
                    self.dirty = true;
                }
            }
            Input::MoveToWorkspace { id, workspace } => {
                if workspace < self.workspace_count {
                    if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
                        w.workspace = workspace;
                        if workspace != self.current_workspace {
                            self.hits.retain(|h| h.view.window != id);
                            if self.focused == Some(id) {
                                self.focus_last();
                            }
                        }
                        self.dirty = true;
                    }
                }
            }
            Input::Fullscreen(id) => {
                if let Some(w) = self.windows.iter().find(|w| w.id == id) {
                    self.maximize(id, !w.fullscreen, true);
                }
            }
            Input::AlwaysOnTop(id) => {
                if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
                    w.above = !w.above;
                    self.raise(id);
                    self.dirty = true;
                }
            }
            Input::Maximize(id) => {
                if let Some(w) = self.windows.iter().find(|w| w.id == id) {
                    self.maximize(id, !w.maximized, false)
                }
            }
            Input::Close(id) => {
                if let Some(w) = self.windows.iter().find(|w| w.id == id) {
                    w.role.send_close();
                }
            }
            Input::Snap { id, right } => {
                let mut area = self.area();
                let split = area.size.w / 2;
                if right {
                    area.loc.x += split;
                    area.size.w -= split;
                } else {
                    area.size.w = split.max(1);
                }
                self.normal_frame(id, Some(area.loc), Some(area.size));
            }
            Input::Move { id, x, y } => self.normal_frame(id, Some((x, y).into()), None),
            Input::Configure { id, width, height } => {
                self.normal_frame(id, None, Some((width.max(1), height.max(1)).into()))
            }
            _ => self.seat_event(event),
        }
    }
}

impl BufferHandler for State {
    fn buffer_destroyed(&mut self, buf: &WlBuffer) {
        self.pending_releases.retain(|(_, pending)| pending != buf);
    }
}
impl OutputHandler for State {}
impl TabletSeatHandler for State {}
impl ShmHandler for State {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}
impl CompositorHandler for State {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.compositor
    }
    fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
        &client
            .get_data::<ClientData>()
            .expect("server-created client")
            .compositor
    }
    fn commit(&mut self, surface: &WlSurface) {
        self.popups.commit(surface);
        let (assignment, scale, transform, opaque_region) = with_states(surface, |s| {
            let mut cached = s.cached_state.get::<SurfaceAttributes>();
            let attrs = cached.current();
            attrs.damage.clear();
            attrs.buffer_delta.take();
            (
                attrs.buffer.take(),
                attrs.buffer_scale.max(1),
                Transform::from(attrs.buffer_transform),
                attrs.opaque_region.clone(),
            )
        });
        let previously_mapped = self.images.contains_key(surface);
        match assignment {
            Some(BufferAssignment::NewBuffer(buffer)) => {
                let revision = self.id();
                let imported = buffers::read(&buffer, revision);
                if let Some(imported) = imported {
                    let held_buffer = if imported.dmabuf.is_some() {
                        Some(buffer)
                    } else {
                        buffer.release();
                        None
                    };
                    let id = self.images.get(surface).map_or(revision, |s| s.id);
                    let shown = buffers::oriented(&imported.pixels, transform, revision);
                    let logical_w = (shown.width / scale).max(1);
                    let logical_h = (shown.height / scale).max(1);
                    let opaque = imported.opaque
                        || opaque_region
                            .as_ref()
                            .is_some_and(|r| region_covers_rect(r, logical_w, logical_h));
                    let prev = self.images.insert(
                        surface.clone(),
                        Image {
                            id,
                            source: imported.pixels,
                            shown,
                            buffer_opaque: imported.opaque,
                            opaque,
                            dmabuf: imported.dmabuf,
                            held_buffer,
                            transform,
                            scale,
                        },
                    );
                    if let Some(prev) = prev {
                        self.defer_or_release_buffer(surface, prev.held_buffer);
                    }
                } else {
                    buffer.release();
                }
            }
            Some(BufferAssignment::Removed) => {
                if let Some(prev) = self.images.remove(surface) {
                    self.defer_or_release_buffer(surface, prev.held_buffer);
                }
            }
            None => {
                let revision = self.id();
                if let Some(im) = self.images.get_mut(surface) {
                    im.scale = scale;
                    if im.transform != transform {
                        im.shown = buffers::oriented(&im.source, transform, revision);
                        im.transform = transform;
                    }
                    let logical_w = (im.shown.width / im.scale).max(1);
                    let logical_h = (im.shown.height / im.scale).max(1);
                    im.opaque = im.buffer_opaque
                        || opaque_region
                            .as_ref()
                            .is_some_and(|r| region_covers_rect(r, logical_w, logical_h));
                }
            }
        }
        let is_active_cursor = matches!(
            &self.cursor_status,
            CursorImageStatus::Surface(cursor_wl) if cursor_wl == surface
        );
        if is_active_cursor {
            self.refresh_cursor_state();
            self.dirty = true;
        }
        if let Some(w) = self.windows.iter().find(|w| w.role.wl_surface() == surface) {
            let mapped = self.images.contains_key(surface);
            let id = w.id;
            if !mapped && previously_mapped {
                w.role.reset_initial_configure_sent();
                if self.focused == Some(id) {
                    self.focus_last();
                }
            } else if mapped {
                if !w.role.ensure_configured() {
                    if let Some(prev) = self.images.remove(surface) {
                        if let Some(buf) = prev.held_buffer {
                            if buf.is_alive() {
                                buf.release();
                            }
                        }
                    }
                } else if !previously_mapped && w.workspace == self.current_workspace {
                    self.focus(Some(id));
                }
            } else if !w.role.is_initial_configure_sent() {
                w.role.send_configure();
            }
        } else if let Some(popup) = self
            .shell
            .popup_surfaces()
            .iter()
            .find(|p| p.wl_surface() == surface)
        {
            let mapped = self.images.contains_key(surface);
            if previously_mapped && !mapped {
                popup.reset_initial_configure_sent();
            } else if mapped {
                if !popup.ensure_configured() {
                    if let Some(prev) = self.images.remove(surface) {
                        if let Some(buf) = prev.held_buffer {
                            if buf.is_alive() {
                                buf.release();
                            }
                        }
                    }
                }
            } else if !popup.is_initial_configure_sent() {
                let _ = popup.send_configure();
            }
        }
        // Idle drag-icon clients do not invalidate the output. Active cursor
        // surfaces already set `dirty = true` above to refresh hardware cursors.
        if matches!(
            smithay::wayland::compositor::get_role(surface),
            Some(
                smithay::wayland::shell::xdg::XDG_TOPLEVEL_ROLE
                    | smithay::wayland::shell::xdg::XDG_POPUP_ROLE
                    | smithay::wayland::compositor::SUBSURFACE_ROLE
            )
        ) {
            self.dirty = true;
        }
    }
    fn destroyed(&mut self, surface: &WlSurface) {
        if let Some(prev) = self.images.remove(surface) {
            self.defer_or_release_buffer(surface, prev.held_buffer);
        }
        self.pending_frames.retain(|f| f.surface != *surface);
        if matches!(
            &self.cursor_status,
            CursorImageStatus::Surface(cursor_wl) if cursor_wl == surface
        ) {
            self.cursor_status = CursorImageStatus::default_named();
            self.refresh_cursor_state();
        }
        self.dirty = true;
    }
}

impl DmabufHandler for State {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf
    }

    fn dmabuf_imported(
        &mut self,
        _global: &DmabufGlobal,
        dmabuf: Dmabuf,
        notifier: ImportNotifier,
    ) {
        let size = dmabuf.size();
        let supported = matches!(
            dmabuf.format().code,
            Fourcc::Xrgb8888 | Fourcc::Argb8888 | Fourcc::Xbgr8888 | Fourcc::Abgr8888
        );
        if size.w > 0 && size.h > 0 && dmabuf.num_planes() >= 1 && supported {
            let _ = notifier.successful::<Self>();
        } else {
            notifier.failed();
        }
    }
}

impl XdgShellHandler for State {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.shell
    }
    fn new_toplevel(&mut self, role: ToplevelSurface) {
        let id = self.id();
        let n = (self.windows.len() % 7) as i32;
        let area = self.area();
        role.with_pending_state(|s| s.bounds = Some(area.size));
        let workspace = role
            .parent()
            .and_then(|surface| {
                self.windows
                    .iter()
                    .find(|w| *w.role.wl_surface() == surface)
            })
            .map_or(self.current_workspace, |w| w.workspace);
        let index = self.windows.partition_point(|w| !w.above);
        self.windows.insert(
            index,
            Window {
                role,
                id,
                location: (32 + 26 * n, area.loc.y + 36 + 26 * n).into(),
                saved: None,
                hidden: false,
                last_activation: 0,
                fullscreen: false,
                maximized: false,
                above: false,
                workspace,
            },
        );
    }
    fn toplevel_destroyed(&mut self, role: ToplevelSurface) {
        if let Some(i) = self.windows.iter().position(|w| w.role == role) {
            let w = self.windows.remove(i);
            if self.focused == Some(w.id) {
                self.focus_last();
            }
            self.dirty = true;
        }
    }
    fn title_changed(&mut self, _: ToplevelSurface) {
        self.dirty = true;
    }
    fn app_id_changed(&mut self, _: ToplevelSurface) {
        self.dirty = true;
    }
    fn new_popup(&mut self, role: PopupSurface, positioner: PositionerState) {
        self.position_popup(&role, positioner);
        let _ = self.popups.track_popup(PopupKind::Xdg(role));
    }
    fn popup_destroyed(&mut self, _: PopupSurface) {
        self.dirty = true;
    }
    fn reposition_request(&mut self, role: PopupSurface, positioner: PositionerState, token: u32) {
        self.position_popup(&role, positioner);
        role.send_repositioned(token);
        self.dirty = true;
    }
    fn grab(&mut self, role: PopupSurface, seat: WlSeat, serial: Serial) {
        self.grab_popup(role, seat, serial);
    }
    fn move_request(&mut self, role: ToplevelSurface, seat: WlSeat, serial: Serial) {
        self.begin_drag(role, seat, serial, None);
    }
    fn resize_request(
        &mut self,
        role: ToplevelSurface,
        seat: WlSeat,
        serial: Serial,
        edges: xdg_toplevel::ResizeEdge,
    ) {
        self.begin_drag(role, seat, serial, Some(edges));
    }
    fn maximize_request(&mut self, role: ToplevelSurface) {
        if let Some(w) = self.windows.iter().find(|w| w.role == role) {
            self.maximize(w.id, true, false)
        }
    }
    fn unmaximize_request(&mut self, role: ToplevelSurface) {
        if let Some(w) = self.windows.iter().find(|w| w.role == role) {
            self.maximize(w.id, false, false)
        }
    }
    fn fullscreen_request(&mut self, role: ToplevelSurface, _: Option<WlOutput>) {
        if let Some(w) = self.windows.iter().find(|w| w.role == role) {
            self.maximize(w.id, true, true)
        }
    }
    fn unfullscreen_request(&mut self, role: ToplevelSurface) {
        if let Some(w) = self.windows.iter().find(|w| w.role == role) {
            self.maximize(w.id, false, true)
        }
    }
    fn minimize_request(&mut self, role: ToplevelSurface) {
        if let Some(w) = self.windows.iter().find(|w| w.role == role) {
            self.minimize(w.id)
        }
    }
}
impl State {
    fn position_popup(&self, popup: &PopupSurface, positioner: PositionerState) {
        let parent_location = popup
            .get_parent_surface()
            .and_then(|wl| self.hits.iter().find(|h| h.wl == wl))
            .map(|h| Point::from((h.view.x, h.view.y)) + self.geometry(&h.wl).loc)
            .unwrap_or_default();
        let mut bounds = self.area();
        bounds.loc -= parent_location;
        let geometry = positioner.get_unconstrained_geometry(bounds);
        popup.with_pending_state(|s| {
            s.positioner = positioner;
            s.geometry = geometry;
        });
    }
}

impl XdgDecorationHandler for State {
    fn new_decoration(&mut self, role: ToplevelSurface) {
        self.unset_mode(role);
    }
    fn request_mode(&mut self, role: ToplevelSurface, _: DecorationMode) {
        self.unset_mode(role);
    }
    fn unset_mode(&mut self, role: ToplevelSurface) {
        // The client draws its frame; the FerroUI window overview provides
        // independent access to move, maximize, minimize and close.
        role.with_pending_state(|s| s.decoration_mode = Some(DecorationMode::ClientSide));
        if role.is_initial_configure_sent() {
            role.send_pending_configure();
        }
    }
}
delegate_xdg_decoration!(State);
delegate_compositor!(State);
delegate_cursor_shape!(State);
delegate_shm!(State);
delegate_dmabuf!(State);
delegate_output!(State);
delegate_xdg_shell!(State);
