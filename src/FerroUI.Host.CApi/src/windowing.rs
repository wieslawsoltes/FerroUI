//! Multi-backend windowing, `'FHE1'` zero-allocation binary event ring encoder,
//! raw-window-handle 0.6 extraction, screens enumeration, and clipboard bridge.

use crate::abi::*;
use crate::renderer::HostRenderer;
use crate::store::set_last_error;
use ferroui_geometry::{PixelPoint, Rect, Size};
use ferroui_window::{
    BackendKind, ElementState, Event, EventLoop, EventLoopOptions, ImeEvent, InputDeviceKind, MouseButton,
    PlatformThemeVariant, StandardCursorType, TouchPhase, Window, WindowBuilder, WindowDecorations,
    WindowEvent, WindowId, WindowState,
};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
use rustc_hash::FxHashMap;
use std::collections::VecDeque;
use std::mem::size_of;
use std::ptr;
use std::time::Duration;

/// Custom user event payload posted thread-safely via `ferro_host_event_loop_post_user_event`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostUserEvent {
    pub tag: u64,
    pub payload: u64,
}

pub struct HostEventLoop {
    pub event_loop: EventLoop<HostUserEvent>,
    pub window_id_to_handle: FxHashMap<WindowId, FerroHostHandle>,
    pub pending_events: VecDeque<FerroHostEventRecord>,
    pub focus_updates: Vec<(FerroHostHandle, bool)>,
    pub pointer_entered_window: Option<FerroHostHandle>,
    pub fallback_clipboard: String,
}

pub struct HostWindow {
    pub loop_handle: FerroHostHandle,
    pub window: Window,
    pub visible: bool,
    pub focused: bool,
    pub is_headless: bool,
    pub non_activating: bool,
}

impl HostEventLoop {
    pub fn create(window_backend: u32) -> Result<Self, FerroHostStatus> {
        let backend = map_window_backend(window_backend)?;
        let options = EventLoopOptions {
            backend,
            allow_headless_fallback: backend == BackendKind::Auto,
            headless_draw_bitmap: true,
        };
        let event_loop = EventLoop::with_options(options).map_err(|err| {
            let msg = format!("{err}");
            let code = match err {
                ferroui_window::WindowError::Unsupported(_) => FERRO_HOST_ERR_UNSUPPORTED,
                _ => FERRO_HOST_ERR_BACKEND_ERROR,
            };
            set_last_error(msg);
            code
        })?;
        Ok(Self {
            event_loop,
            window_id_to_handle: FxHashMap::default(),
            pending_events: VecDeque::with_capacity(64),
            focus_updates: Vec::with_capacity(8),
            pointer_entered_window: None,
            fallback_clipboard: String::new(),
        })
    }

    pub fn register_window(&mut self, id: WindowId, handle: FerroHostHandle) {
        self.window_id_to_handle.insert(id, handle);
    }

    pub fn unregister_window(&mut self, id: WindowId) {
        if let Some(removed) = self.window_id_to_handle.remove(&id) {
            if self.pointer_entered_window == Some(removed) {
                self.pointer_entered_window = None;
            }
        }
    }

    pub fn push_synthetic_event(&mut self, rec: FerroHostEventRecord) {
        self.pending_events.push_back(rec);
    }

    /// Pumps the underlying `ferroui-window` event loop and writes an `'FHE1'` binary ring
    /// directly into `out_ring[0..ring_capacity]`. Overflow events remain buffered in
    /// `pending_events` for the next pump call so zero events are ever lost.
    pub fn pump_into_ring(
        &mut self,
        timeout_ms: u32,
        out_ring: *mut u8,
        ring_capacity: u32,
        out_bytes_written: *mut u32,
    ) -> FerroHostStatus {
        let header_size = size_of::<FerroHostEventRingHeader>();
        let record_size = size_of::<FerroHostEventRecord>();

        let timeout = if self.pending_events.is_empty() {
            Some(Duration::from_millis(timeout_ms as u64))
        } else {
            Some(Duration::ZERO)
        };

        let raw_events = self.event_loop.pump_events_collect(timeout);
        for ev in raw_events {
            self.encode_event(ev);
        }

        let needed_bytes = header_size + self.pending_events.len() * record_size;
        if out_ring.is_null() || (ring_capacity as usize) < header_size {
            if !out_bytes_written.is_null() {
                // SAFETY: Caller supplied writable `out_bytes_written` pointer.
                unsafe { *out_bytes_written = needed_bytes.min(u32::MAX as usize) as u32 };
            }
            set_last_error("event ring buffer smaller than 16-byte FHE1 header");
            return FERRO_HOST_ERR_BUFFER_TOO_SMALL;
        }

        let max_records = ((ring_capacity as usize) - header_size) / record_size;
        if max_records == 0 && !self.pending_events.is_empty() {
            if !out_bytes_written.is_null() {
                unsafe { *out_bytes_written = needed_bytes.min(u32::MAX as usize) as u32 };
            }
            set_last_error("event ring buffer cannot fit a single FerroHostEventRecord");
            return FERRO_HOST_ERR_BUFFER_TOO_SMALL;
        }

        let emit_count = self.pending_events.len().min(max_records);
        let total_bytes = header_size + emit_count * record_size;

        let header = FerroHostEventRingHeader {
            magic: FERRO_HOST_EVENT_RING_MAGIC,
            version: FERRO_HOST_EVENT_RING_VERSION,
            event_count: emit_count as u32,
            total_bytes: total_bytes as u32,
        };

        // SAFETY: Verified `ring_capacity >= total_bytes` and `out_ring` is non-null.
        // `write_unaligned` handles arbitrary caller buffer alignment safely.
        unsafe {
            ptr::write_unaligned(out_ring as *mut FerroHostEventRingHeader, header);
            let mut cursor = out_ring.add(header_size);
            for _ in 0..emit_count {
                if let Some(rec) = self.pending_events.pop_front() {
                    ptr::write_unaligned(cursor as *mut FerroHostEventRecord, rec);
                    cursor = cursor.add(record_size);
                }
            }
            if !out_bytes_written.is_null() {
                *out_bytes_written = total_bytes as u32;
            }
        }

        FERRO_HOST_OK
    }

    fn encode_event(&mut self, event: Event<HostUserEvent>) {
        match event {
            Event::Resumed => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_RESUMED,
                    ..Default::default()
                });
            }
            Event::Exiting => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_EXITING,
                    ..Default::default()
                });
            }
            Event::UserEvent(user) => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_USER_EVENT,
                    u64_0: user.tag,
                    u64_1: user.payload,
                    ..Default::default()
                });
            }
            Event::WindowEvent { window_id, event } => {
                let win_handle = self
                    .window_id_to_handle
                    .get(&window_id)
                    .copied()
                    .unwrap_or(FERRO_HOST_HANDLE_NULL);
                self.encode_window_event(win_handle, event);
            }
            Event::Suspended => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_SUSPENDED,
                    ..Default::default()
                });
            }
            Event::MemoryWarning => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_MEMORY_WARNING,
                    ..Default::default()
                });
            }
            Event::AboutToWait => {}
        }
    }

    fn encode_window_event(&mut self, window: FerroHostHandle, event: WindowEvent) {
        match event {
            WindowEvent::Resized { size, physical_size, reason } => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_RESIZED,
                    flags: reason as i32 as u32,
                    window,
                    f32_0: size.width as f32,
                    f32_1: size.height as f32,
                    i32_0: physical_size.width,
                    i32_1: physical_size.height,
                    ..Default::default()
                });
            }
            WindowEvent::Moved(pos) => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_MOVED,
                    window,
                    i32_0: pos.x,
                    i32_1: pos.y,
                    ..Default::default()
                });
            }
            WindowEvent::ScaleFactorChanged { scale_factor, new_inner_size } => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_SCALE_FACTOR_CHANGED,
                    window,
                    u64_0: scale_factor.to_bits(),
                    f32_0: new_inner_size.width as f32,
                    f32_1: new_inner_size.height as f32,
                    f32_2: scale_factor as f32,
                    ..Default::default()
                });
            }
            WindowEvent::Focused(focused) => {
                if window != FERRO_HOST_HANDLE_NULL {
                    self.focus_updates.push((window, focused));
                }
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_FOCUSED,
                    flags: u32::from(focused),
                    window,
                    ..Default::default()
                });
            }
            WindowEvent::CloseRequested { reason } => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_CLOSE_REQUESTED,
                    flags: reason as i32 as u32,
                    window,
                    ..Default::default()
                });
            }
            WindowEvent::Destroyed => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_DESTROYED,
                    window,
                    ..Default::default()
                });
            }
            WindowEvent::RedrawRequested { dirty_rect } => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_REDRAW_REQUESTED,
                    window,
                    f32_0: dirty_rect.x as f32,
                    f32_1: dirty_rect.y as f32,
                    f32_2: dirty_rect.width as f32,
                    f32_3: dirty_rect.height as f32,
                    ..Default::default()
                });
            }
            WindowEvent::Occluded(occluded) => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_WINDOW_STATE_CHANGED,
                    flags: if occluded {
                        FERRO_HOST_WINDOW_STATE_MINIMIZED
                    } else {
                        FERRO_HOST_WINDOW_STATE_NORMAL
                    },
                    window,
                    i32_0: i32::from(occluded),
                    ..Default::default()
                });
            }
            WindowEvent::KeyboardInput(k) => {
                let state_bit = match k.state {
                    ElementState::Pressed => 1u32,
                    ElementState::Released => 0u32,
                };
                let mods = (k.modifiers.bits() as u32) & 0x0FFF_FFFF;
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_KEY,
                    flags: state_bit | (mods << 4),
                    window,
                    timestamp_ms: k.timestamp,
                    u64_1: k.device_id.raw(),
                    i32_0: k.key as i32,
                    i32_1: k.physical_key as i32,
                    ..Default::default()
                });
            }
            WindowEvent::TextInput(t) => {
                push_chunked_text_events(
                    &mut self.pending_events,
                    FERRO_HOST_EVT_TEXT_INPUT,
                    u32::from(t.from_input_method),
                    window,
                    t.timestamp,
                    0,
                    0,
                    &t.text,
                );
            }
            WindowEvent::PointerMoved(p) => {
                if p.left_window {
                    // `ferroui-window` emits `WindowEvent::PointerLeft` alongside leave events;
                    // clear tracking here so only one `POINTER_LEFT` record is written.
                    if self.pointer_entered_window == Some(window) {
                        self.pointer_entered_window = None;
                    }
                    return;
                }
                let mods = p.modifiers.bits() as u32;
                let device_kind = map_input_device_kind(p.device_kind);
                if self.pointer_entered_window != Some(window) {
                    self.pointer_entered_window = Some(window);
                    self.pending_events.push_back(FerroHostEventRecord {
                        kind: FERRO_HOST_EVT_POINTER_ENTERED,
                        flags: mods,
                        window,
                        timestamp_ms: p.timestamp,
                        u64_0: p.pointer_id as u64,
                        f32_0: p.position.x as f32,
                        f32_1: p.position.y as f32,
                        i32_0: device_kind,
                        ..Default::default()
                    });
                }
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_POINTER_MOVED,
                    flags: mods,
                    window,
                    timestamp_ms: p.timestamp,
                    u64_0: p.pointer_id as u64,
                    f32_0: p.position.x as f32,
                    f32_1: p.position.y as f32,
                    i32_0: device_kind,
                    ..Default::default()
                });
            }
            WindowEvent::PointerEntered {
                position,
                pointer_id,
                device_kind,
                timestamp,
                ..
            } => {
                self.pointer_entered_window = Some(window);
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_POINTER_ENTERED,
                    window,
                    timestamp_ms: timestamp,
                    u64_0: pointer_id as u64,
                    f32_0: position.x as f32,
                    f32_1: position.y as f32,
                    i32_0: map_input_device_kind(device_kind),
                    ..Default::default()
                });
            }
            WindowEvent::PointerLeft {
                position,
                pointer_id,
                device_kind,
                timestamp,
                ..
            } => {
                if self.pointer_entered_window == Some(window) {
                    self.pointer_entered_window = None;
                }
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_POINTER_LEFT,
                    window,
                    timestamp_ms: timestamp,
                    u64_0: pointer_id as u64,
                    f32_0: position.x as f32,
                    f32_1: position.y as f32,
                    i32_0: map_input_device_kind(device_kind),
                    ..Default::default()
                });
            }
            WindowEvent::WindowStateChanged(state) => {
                let state_code = match state {
                    WindowState::Minimized => FERRO_HOST_WINDOW_STATE_MINIMIZED,
                    WindowState::Maximized => FERRO_HOST_WINDOW_STATE_MAXIMIZED,
                    WindowState::FullScreen => FERRO_HOST_WINDOW_STATE_FULLSCREEN,
                    _ => FERRO_HOST_WINDOW_STATE_NORMAL,
                };
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_WINDOW_STATE_CHANGED,
                    flags: state_code,
                    window,
                    i32_0: i32::from(matches!(state, WindowState::Minimized)),
                    ..Default::default()
                });
            }
            WindowEvent::UserEvent(tag, payload) => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_USER_EVENT,
                    window,
                    u64_0: tag,
                    u64_1: payload,
                    ..Default::default()
                });
            }
            WindowEvent::PointerButton(b) => {
                let state_bit = match b.state {
                    ElementState::Pressed => 1u32,
                    ElementState::Released => 0u32,
                };
                let mods = (b.modifiers.bits() as u32) & 0x0FFF_FFFF;
                let button_code = match b.button {
                    MouseButton::Left => 0,
                    MouseButton::Right => 1,
                    MouseButton::Middle => 2,
                    MouseButton::Back => 3,
                    MouseButton::Forward => 4,
                    MouseButton::Other(n) => 5 + i32::from(n),
                };
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_POINTER_BUTTON,
                    flags: state_bit | (mods << 4),
                    window,
                    timestamp_ms: b.timestamp,
                    u64_0: b.pointer_id as u64,
                    f32_0: b.position.x as f32,
                    f32_1: b.position.y as f32,
                    i32_0: button_code,
                    ..Default::default()
                });
            }
            WindowEvent::PointerWheel(w) => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_POINTER_WHEEL,
                    flags: w.modifiers.bits() as u32,
                    window,
                    timestamp_ms: w.timestamp,
                    u64_0: w.pointer_id as u64,
                    f32_0: w.position.x as f32,
                    f32_1: w.position.y as f32,
                    f32_2: w.delta.x as f32,
                    f32_3: w.delta.y as f32,
                    ..Default::default()
                });
            }
            WindowEvent::Ime(ime) => match ime {
                ImeEvent::Enabled => {
                    self.pending_events.push_back(FerroHostEventRecord {
                        kind: FERRO_HOST_EVT_IME,
                        flags: FERRO_HOST_IME_ENABLED,
                        window,
                        ..Default::default()
                    });
                }
                ImeEvent::Disabled => {
                    self.pending_events.push_back(FerroHostEventRecord {
                        kind: FERRO_HOST_EVT_IME,
                        flags: FERRO_HOST_IME_DISABLED,
                        window,
                        ..Default::default()
                    });
                }
                ImeEvent::Preedit { text, cursor } => {
                    let (c0, c1) = cursor.map(|(a, b)| (a as i32, b as i32)).unwrap_or((-1, -1));
                    push_chunked_text_events(
                        &mut self.pending_events,
                        FERRO_HOST_EVT_IME,
                        FERRO_HOST_IME_PREEDIT,
                        window,
                        0,
                        c0,
                        c1,
                        &text,
                    );
                }
                ImeEvent::Commit(text) => {
                    push_chunked_text_events(
                        &mut self.pending_events,
                        FERRO_HOST_EVT_IME,
                        FERRO_HOST_IME_COMMIT,
                        window,
                        0,
                        -1,
                        -1,
                        &text,
                    );
                }
            },
            WindowEvent::Touch(t) => {
                let phase_code: u32 = match t.phase {
                    TouchPhase::Started => 0,
                    TouchPhase::Moved => 1,
                    TouchPhase::Ended => 2,
                    TouchPhase::Cancelled => 3,
                };
                let mods = (t.modifiers.bits() as u32) & 0x0FFF_FFFF;
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_TOUCH,
                    flags: phase_code | (mods << 4),
                    window,
                    timestamp_ms: t.timestamp,
                    u64_0: t.pointer_id as u64,
                    f32_0: t.position.x as f32,
                    f32_1: t.position.y as f32,
                    f32_2: t.point.pressure,
                    i32_0: 2, // InputDeviceKind::Touch
                    ..Default::default()
                });
            }
            WindowEvent::PinchGesture(g) => {
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_PINCH_GESTURE,
                    flags: g.modifiers.bits() as u32,
                    window,
                    timestamp_ms: g.timestamp,
                    f32_0: g.position.x as f32,
                    f32_1: g.position.y as f32,
                    f32_2: g.delta.x as f32,
                    f32_3: g.delta.y as f32,
                    i32_0: g.kind as i32,
                    ..Default::default()
                });
            }
            WindowEvent::ThemeChanged(variant) => {
                let theme_flag = match variant {
                    PlatformThemeVariant::Dark => 1u32,
                    PlatformThemeVariant::Light => 0u32,
                };
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_THEME_CHANGED,
                    flags: theme_flag,
                    window,
                    ..Default::default()
                });
            }
            WindowEvent::DragDrop(_) => {}
        }
    }

    pub fn create_window(
        &mut self,
        loop_handle: FerroHostHandle,
        desc: Option<&FerroHostWindowDesc>,
    ) -> Result<HostWindow, FerroHostStatus> {
        let mut builder = WindowBuilder::new();
        let mut visible = true;

        if let Some(d) = desc {
            if !d.title_utf8.is_null() && d.title_len > 0 {
                // SAFETY: Caller provides a valid readable buffer of `title_len` bytes.
                let bytes = unsafe { std::slice::from_raw_parts(d.title_utf8, d.title_len as usize) };
                if let Ok(title) = std::str::from_utf8(bytes) {
                    builder = builder.with_title(title);
                } else {
                    builder = builder.with_title(String::from_utf8_lossy(bytes).into_owned());
                }
            }
            let w = if d.width > 0.0 { d.width as f64 } else { 800.0 };
            let h = if d.height > 0.0 { d.height as f64 } else { 600.0 };
            builder = builder.with_inner_size(Size::new(w, h));

            if d.min_width > 0.0 || d.min_height > 0.0 {
                builder = builder.with_min_inner_size(Size::new(
                    d.min_width.max(0.0) as f64,
                    d.min_height.max(0.0) as f64,
                ));
            }
            if d.max_width > 0.0 || d.max_height > 0.0 {
                builder = builder.with_max_inner_size(Size::new(
                    if d.max_width > 0.0 { d.max_width as f64 } else { f64::INFINITY },
                    if d.max_height > 0.0 { d.max_height as f64 } else { f64::INFINITY },
                ));
            }

            let flags = d.flags;
            let is_popup = (flags & FERRO_HOST_WINDOW_FLAG_POPUP) != 0;
            let non_activating = (flags & FERRO_HOST_WINDOW_FLAG_NON_ACTIVATING) != 0 || is_popup;
            if flags != 0 {
                builder = builder
                    .with_resizable(flags & FERRO_HOST_WINDOW_FLAG_RESIZABLE != 0)
                    .with_minimizable(flags & FERRO_HOST_WINDOW_FLAG_MINIMIZABLE != 0)
                    .with_maximizable(flags & FERRO_HOST_WINDOW_FLAG_MAXIMIZABLE != 0)
                    .with_visible(flags & FERRO_HOST_WINDOW_FLAG_VISIBLE != 0)
                    .with_topmost((flags & FERRO_HOST_WINDOW_FLAG_TOPMOST != 0) || is_popup)
                    .with_show_in_taskbar(
                        (flags & FERRO_HOST_WINDOW_FLAG_SHOW_IN_TASKBAR != 0) && !is_popup,
                    )
                    .with_extend_client_area(flags & FERRO_HOST_WINDOW_FLAG_EXTEND_CLIENT_AREA != 0);
                visible = flags & FERRO_HOST_WINDOW_FLAG_VISIBLE != 0;
                if flags & FERRO_HOST_WINDOW_FLAG_HAS_POSITION != 0 {
                    builder = builder.with_position(PixelPoint::new(d.x, d.y));
                }
            }

            let effective_decorations = if is_popup {
                WindowDecorations::None
            } else {
                map_decorations(d.decorations)
            };
            builder = builder
                .with_decorations(effective_decorations)
                .with_window_state(map_window_state(d.initial_state));

            let window = self.event_loop.active().create_window(builder).map_err(|err| {
                set_last_error(format!("{err}"));
                FERRO_HOST_ERR_BACKEND_ERROR
            })?;
            if (flags & FERRO_HOST_WINDOW_FLAG_TRANSPARENT) != 0 {
                window.set_transparency_levels(&[
                    ferroui_window::WindowTransparencyLevel::transparent(),
                    ferroui_window::WindowTransparencyLevel::none(),
                ]);
            }
            let is_headless = matches!(
                self.event_loop.backend_kind(),
                BackendKind::Headless | BackendKind::Vnc
            );
            return Ok(HostWindow {
                loop_handle,
                window,
                visible,
                focused: false,
                is_headless,
                non_activating,
            });
        }

        let window = self.event_loop.active().create_window(builder).map_err(|err| {
            set_last_error(format!("{err}"));
            FERRO_HOST_ERR_BACKEND_ERROR
        })?;
        let is_headless = matches!(
            self.event_loop.backend_kind(),
            BackendKind::Headless | BackendKind::Vnc
        );
        Ok(HostWindow {
            loop_handle,
            window,
            visible,
            focused: false,
            is_headless,
            non_activating: false,
        })
    }

    pub fn enumerate_screens(
        &self,
        out_screens: *mut FerroHostScreenInfo,
        cap: u32,
        out_count: *mut u32,
    ) -> FerroHostStatus {
        let screens = self.event_loop.active().screens().all();
        let total = screens.len().min(u32::MAX as usize) as u32;
        if !out_count.is_null() {
            // SAFETY: Caller provides writable `out_count`.
            unsafe { *out_count = total };
        }
        if !out_screens.is_null() && cap > 0 {
            let n = screens.len().min(cap as usize);
            for (i, s) in screens.iter().take(n).enumerate() {
                let b = s.bounds();
                let w = s.working_area();
                let info = FerroHostScreenInfo {
                    bounds_x: b.x,
                    bounds_y: b.y,
                    bounds_w: b.width,
                    bounds_h: b.height,
                    work_x: w.x,
                    work_y: w.y,
                    work_w: w.width,
                    work_h: w.height,
                    scaling: s.scaling() as f32,
                    is_primary: u32::from(s.is_primary()),
                    orientation: s.current_orientation() as i32 as u32,
                    _pad: 0,
                };
                // SAFETY: `i < cap` and caller guarantees `out_screens` has `cap` elements.
                unsafe { out_screens.add(i).write(info) };
            }
        }
        FERRO_HOST_OK
    }

    pub fn clipboard_get_text_utf8(
        &self,
        out_buf: *mut u8,
        cap: u32,
        out_len: *mut u32,
    ) -> FerroHostStatus {
        let text = if let Some(cb) = self.event_loop.active().clipboard() {
            match futures_executor::block_on(cb.get_text_async()) {
                Ok(Some(s)) => s,
                Ok(None) => self.fallback_clipboard.clone(),
                Err(_) => self.fallback_clipboard.clone(),
            }
        } else {
            self.fallback_clipboard.clone()
        };

        let bytes = text.as_bytes();
        let needed = bytes.len().min(u32::MAX as usize) as u32;
        if !out_len.is_null() {
            unsafe { *out_len = needed };
        }
        if out_buf.is_null() || (cap as usize) < bytes.len() {
            if bytes.is_empty() {
                return FERRO_HOST_OK;
            }
            return FERRO_HOST_ERR_BUFFER_TOO_SMALL;
        }
        if !bytes.is_empty() {
            unsafe {
                ptr::copy_nonoverlapping(bytes.as_ptr(), out_buf, bytes.len());
                if (cap as usize) > bytes.len() {
                    out_buf.add(bytes.len()).write(0);
                }
            }
        }
        FERRO_HOST_OK
    }

    pub fn clipboard_set_text_utf8(&mut self, text: &str) -> FerroHostStatus {
        self.fallback_clipboard.clear();
        self.fallback_clipboard.push_str(text);
        if let Some(cb) = self.event_loop.active().clipboard() {
            let _ = futures_executor::block_on(cb.set_text_async(Some(text)));
        }
        FERRO_HOST_OK
    }
}

impl HostWindow {
    pub fn metrics(&self) -> FerroHostWindowMetrics {
        let logical = self.window.inner_size();
        let physical = self.window.physical_size();
        let pos = self.window.position();
        let mut flags = 0u32;
        if self.visible {
            flags |= 1 << 0;
        }
        if self.focused {
            flags |= 1 << 1;
        }
        FerroHostWindowMetrics {
            logical_width: logical.width as f32,
            logical_height: logical.height as f32,
            physical_width: physical.width.max(0) as u32,
            physical_height: physical.height.max(0) as u32,
            scale_factor: self.window.scale_factor() as f32,
            desktop_scaling: self.window.desktop_scaling() as f32,
            pos_x: pos.x,
            pos_y: pos.y,
            window_state: self.window.window_state() as i32 as u32,
            flags,
        }
    }

    pub fn raw_handles(&self) -> FerroHostRawHandles {
        let mut out = FerroHostRawHandles::default();
        if let Ok(raw_win) = self.window.raw_window_handle_06() {
            match raw_win {
                RawWindowHandle::Win32(h) => {
                    out.window_kind = FERRO_HOST_RAW_WIN_WIN32;
                    out.window_ptr = h.hwnd.get() as usize as u64;
                    out.extra_ptr = h.hinstance.map(|v| v.get() as usize as u64).unwrap_or(0);
                }
                RawWindowHandle::AppKit(h) => {
                    out.window_kind = FERRO_HOST_RAW_WIN_APPKIT;
                    out.window_ptr = h.ns_view.as_ptr() as usize as u64;
                }
                RawWindowHandle::UiKit(h) => {
                    out.window_kind = FERRO_HOST_RAW_WIN_UIKIT;
                    out.window_ptr = h.ui_view.as_ptr() as usize as u64;
                    out.extra_ptr = h
                        .ui_view_controller
                        .map(|p| p.as_ptr() as usize as u64)
                        .unwrap_or(0);
                }
                RawWindowHandle::Wayland(h) => {
                    out.window_kind = FERRO_HOST_RAW_WIN_WAYLAND;
                    out.window_ptr = h.surface.as_ptr() as usize as u64;
                }
                RawWindowHandle::Xlib(h) => {
                    out.window_kind = FERRO_HOST_RAW_WIN_XLIB;
                    out.window_ptr = h.window as u64;
                    out.extra_ptr = h.visual_id as u64;
                }
                RawWindowHandle::Xcb(h) => {
                    out.window_kind = FERRO_HOST_RAW_WIN_XCB;
                    out.window_ptr = u64::from(h.window.get());
                    out.extra_ptr = h.visual_id.map(|v| u64::from(v.get())).unwrap_or(0);
                }
                RawWindowHandle::AndroidNdk(h) => {
                    out.window_kind = FERRO_HOST_RAW_WIN_ANDROID_NDK;
                    out.window_ptr = h.a_native_window.as_ptr() as usize as u64;
                }
                RawWindowHandle::Web(h) => {
                    out.window_kind = FERRO_HOST_RAW_WIN_WEB_CANVAS;
                    out.window_ptr = u64::from(h.id);
                }
                RawWindowHandle::WebCanvas(h) => {
                    out.window_kind = FERRO_HOST_RAW_WIN_WEB_CANVAS;
                    out.window_ptr = h.obj.as_ptr() as usize as u64;
                }
                RawWindowHandle::Drm(h) => {
                    out.window_kind = FERRO_HOST_RAW_WIN_DRM_GBM;
                    out.window_ptr = u64::from(h.plane);
                }
                _ => {}
            }
        }
        if let Ok(raw_disp) = self.window.raw_display_handle_06() {
            match raw_disp {
                RawDisplayHandle::Windows(_) => {
                    out.display_kind = FERRO_HOST_RAW_DISP_WINDOWS;
                }
                RawDisplayHandle::AppKit(_) => {
                    out.display_kind = FERRO_HOST_RAW_DISP_APPKIT;
                }
                RawDisplayHandle::UiKit(_) => {
                    out.display_kind = FERRO_HOST_RAW_DISP_UIKIT;
                }
                RawDisplayHandle::Wayland(h) => {
                    out.display_kind = FERRO_HOST_RAW_DISP_WAYLAND;
                    out.display_ptr = h.display.as_ptr() as usize as u64;
                }
                RawDisplayHandle::Xlib(h) => {
                    out.display_kind = FERRO_HOST_RAW_DISP_XLIB;
                    out.display_ptr = h.display.map(|p| p.as_ptr() as usize as u64).unwrap_or(0);
                }
                RawDisplayHandle::Xcb(h) => {
                    out.display_kind = FERRO_HOST_RAW_DISP_XCB;
                    out.display_ptr = h.connection.map(|p| p.as_ptr() as usize as u64).unwrap_or(0);
                }
                RawDisplayHandle::Android(_) => {
                    out.display_kind = FERRO_HOST_RAW_DISP_ANDROID;
                }
                RawDisplayHandle::Web(_) => {
                    out.display_kind = FERRO_HOST_RAW_DISP_WEB;
                }
                RawDisplayHandle::Drm(h) => {
                    out.display_kind = FERRO_HOST_RAW_DISP_DRM;
                    out.display_ptr = h.fd as i64 as u64;
                }
                _ => {}
            }
        }
        out
    }

    pub fn set_ime_rect(&self, x: f32, y: f32, w: f32, h: f32) {
        self.window
            .set_ime_cursor_rect(Rect::new(x as f64, y as f64, w as f64, h as f64));
    }

    pub fn set_custom_cursor_rgba(
        &self,
        event_loop: &HostEventLoop,
        width: u32,
        height: u32,
        hotspot_x: i32,
        hotspot_y: i32,
        rgba: &[u8],
    ) -> FerroHostStatus {
        let stride = (width as usize).saturating_mul(4);
        if width == 0 || height == 0 || rgba.len() < stride.saturating_mul(height as usize) {
            set_last_error("RGBA cursor pixel buffer too small or zero dimensions");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        match event_loop
            .event_loop
            .active()
            .create_cursor_from_rgba(rgba, width, height, hotspot_x, hotspot_y)
        {
            Ok(cursor) => {
                self.window.set_cursor(Some(&cursor));
                FERRO_HOST_OK
            }
            Err(ferroui_window::WindowError::InvalidArgument(msg)) => {
                set_last_error(msg);
                FERRO_HOST_ERR_INVALID_ARG
            }
            Err(err) => {
                set_last_error(format!("{err}"));
                FERRO_HOST_ERR_UNSUPPORTED
            }
        }
    }

    pub fn set_icon_rgba(
        &self,
        event_loop: &HostEventLoop,
        width: u32,
        height: u32,
        rgba: &[u8],
        renderer: Option<&HostRenderer>,
    ) -> FerroHostStatus {
        let stride = (width as usize).saturating_mul(4);
        if width == 0 || height == 0 || rgba.len() < stride.saturating_mul(height as usize) {
            set_last_error("invalid RGBA icon dimensions or buffer length");
            return FERRO_HOST_ERR_INVALID_ARG;
        }
        let Some(loader) = event_loop.event_loop.active().icon_loader() else {
            // Headless and some platforms have no OS icon loader; treat gracefully as unsupported.
            return FERRO_HOST_ERR_UNSUPPORTED;
        };
        let Some(renderer) = renderer else {
            set_last_error("RGBA window icon requires an active renderer to upload bitmap pixels");
            return FERRO_HOST_ERR_UNSUPPORTED;
        };
        let shared_bmp = renderer.load_rgba_bitmap(width, height, stride as u32, rgba);
        let icon = loader.load_icon_from_bitmap(shared_bmp);
        self.window.set_icon(Some(icon));
        FERRO_HOST_OK
    }
}

fn map_input_device_kind(kind: InputDeviceKind) -> i32 {
    match kind {
        InputDeviceKind::Mouse => 0,
        InputDeviceKind::Keyboard => 1,
        InputDeviceKind::Touch => 2,
        InputDeviceKind::Pen => 3,
        InputDeviceKind::DragDrop => 4,
    }
}

pub fn map_window_backend(code: u32) -> Result<BackendKind, FerroHostStatus> {
    match code {
        FERRO_HOST_WIN_AUTO => Ok(BackendKind::Auto),
        FERRO_HOST_WIN_HEADLESS => Ok(BackendKind::Headless),
        FERRO_HOST_WIN_WIN32 => Ok(BackendKind::Win32),
        FERRO_HOST_WIN_MACOS => Ok(BackendKind::MacOS),
        FERRO_HOST_WIN_WAYLAND => Ok(BackendKind::Wayland),
        FERRO_HOST_WIN_X11 => Ok(BackendKind::X11),
        FERRO_HOST_WIN_VNC => Ok(BackendKind::Vnc),
        FERRO_HOST_WIN_LINUXFB => Ok(BackendKind::LinuxFramebuffer),
        FERRO_HOST_WIN_IOS => Ok(BackendKind::Ios),
        FERRO_HOST_WIN_ANDROID => Ok(BackendKind::Android),
        FERRO_HOST_WIN_BROWSER => Ok(BackendKind::Browser),
        _ => {
            set_last_error(format!("unknown window backend id: {code}"));
            Err(FERRO_HOST_ERR_INVALID_ARG)
        }
    }
}

pub fn map_window_state(code: u32) -> WindowState {
    match code {
        FERRO_HOST_WINDOW_STATE_MINIMIZED => WindowState::Minimized,
        FERRO_HOST_WINDOW_STATE_MAXIMIZED => WindowState::Maximized,
        FERRO_HOST_WINDOW_STATE_FULLSCREEN => WindowState::FullScreen,
        _ => WindowState::Normal,
    }
}

pub fn map_decorations(code: u32) -> WindowDecorations {
    match code {
        FERRO_HOST_DECORATIONS_NONE => WindowDecorations::None,
        FERRO_HOST_DECORATIONS_BORDER_ONLY => WindowDecorations::BorderOnly,
        _ => WindowDecorations::Full,
    }
}

pub fn map_standard_cursor(code: u32) -> Option<StandardCursorType> {
    Some(match code {
        0 => StandardCursorType::Arrow,
        1 => StandardCursorType::Ibeam,
        2 => StandardCursorType::Wait,
        3 => StandardCursorType::Cross,
        4 => StandardCursorType::UpArrow,
        5 => StandardCursorType::SizeWestEast,
        6 => StandardCursorType::SizeNorthSouth,
        7 => StandardCursorType::SizeAll,
        8 => StandardCursorType::No,
        9 => StandardCursorType::Hand,
        10 => StandardCursorType::AppStarting,
        11 => StandardCursorType::Help,
        12 => StandardCursorType::TopSide,
        13 => StandardCursorType::BottomSide,
        14 => StandardCursorType::LeftSide,
        15 => StandardCursorType::RightSide,
        16 => StandardCursorType::TopLeftCorner,
        17 => StandardCursorType::TopRightCorner,
        18 => StandardCursorType::BottomLeftCorner,
        19 => StandardCursorType::BottomRightCorner,
        20 => StandardCursorType::DragMove,
        21 => StandardCursorType::DragCopy,
        22 => StandardCursorType::DragLink,
        23 => StandardCursorType::None,
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments)]
fn push_chunked_text_events(
    queue: &mut VecDeque<FerroHostEventRecord>,
    kind: u32,
    flags: u32,
    window: FerroHostHandle,
    timestamp_ms: u64,
    i32_0: i32,
    i32_1: i32,
    text: &str,
) {
    const MAX_INLINE: usize = 28;
    if text.is_empty() {
        queue.push_back(FerroHostEventRecord {
            kind,
            flags,
            window,
            timestamp_ms,
            i32_0,
            i32_1,
            text_len: 0,
            ..Default::default()
        });
        return;
    }

    let mut remaining = text;
    while !remaining.is_empty() {
        let mut split = remaining.len().min(MAX_INLINE);
        while split > 0 && !remaining.is_char_boundary(split) {
            split -= 1;
        }
        if split == 0 {
            // Single UTF-8 scalar > MAX_INLINE is impossible (max 4 bytes), guard defensively.
            break;
        }
        let chunk = &remaining.as_bytes()[..split];
        let mut buf = [0u8; MAX_INLINE];
        buf[..split].copy_from_slice(chunk);
        queue.push_back(FerroHostEventRecord {
            kind,
            flags,
            window,
            timestamp_ms,
            i32_0,
            i32_1,
            text_len: split as u32,
            text_utf8: buf,
            ..Default::default()
        });
        remaining = &remaining[split..];
    }
}
