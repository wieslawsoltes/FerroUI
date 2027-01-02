//! Multi-backend windowing, `'FHE1'` zero-allocation binary event ring encoder,
//! raw-window-handle 0.6 extraction, screens enumeration, and clipboard bridge.

use crate::abi::*;
use crate::renderer::HostRenderer;
use crate::store::set_last_error;
use ferroui_geometry::{PixelPoint, Rect, Size};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use ferroui_window::{
    BackendKind, DragDropEventKind, ElementState, Event, EventLoop, EventLoopOptions, ImeEvent,
    InputDeviceKind, MouseButton, PlatformThemeVariant, StandardCursorType, TouchPhase, Window,
    WindowBuilder, WindowDecorations, WindowEvent, WindowId, WindowState,
};
use ferroui_windowing_contracts::input::text_input::{
    TextInputContentType, TextInputOptionsData, TextInputReturnKeyType,
};
use ferroui_windowing_contracts::platform::{
    FeedbackAction, FeedbackType, IInputPane, IPlatformAccessibilitySettings, IPlatformSettings,
    ISystemNavigationManagerImpl, InputPaneState, PlatformContrast,
};
use ferroui_windowing_contracts::storage::{FilePickerFileType, ILauncher, IStorageProvider};
#[cfg(not(target_arch = "wasm32"))]
use ferroui_windowing_contracts::storage::{
    FilePickerOpenOptions, FilePickerSaveOptions, FolderPickerOpenOptions,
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
    pub async_results: FxHashMap<u64, Vec<u8>>,
    pub next_async_id: u64,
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
            async_results: FxHashMap::default(),
            next_async_id: 1,
        })
    }

    pub fn inject_events(&mut self, events: &[FerroHostEventRecord]) {
        self.pending_events.reserve(events.len());
        for &ev in events {
            self.pending_events.push_back(ev);
        }
    }

    #[allow(dead_code)]
    pub fn store_async_result(&mut self, request_id: u64, status: FerroHostStatus, payload: Vec<u8>) {
        let byte_len = payload.len().min(i32::MAX as usize) as i32;
        self.async_results.insert(request_id, payload);
        self.pending_events.push_back(FerroHostEventRecord {
            kind: FERRO_HOST_EVT_ASYNC_RESULT,
            u64_0: request_id,
            i32_0: status,
            i32_1: byte_len,
            ..Default::default()
        });
    }

    pub fn read_async_result(
        &mut self,
        request_id: u64,
        out_buf: *mut u8,
        cap: u32,
        out_len: *mut u32,
    ) -> FerroHostStatus {
        let Some(bytes) = self.async_results.get(&request_id) else {
            set_last_error(format!("unknown or already-consumed async request id {request_id}"));
            return FERRO_HOST_ERR_INVALID_HANDLE;
        };
        let needed = bytes.len().min(u32::MAX as usize) as u32;
        if !out_len.is_null() {
            unsafe { *out_len = needed };
        }
        if out_buf.is_null() || (cap as usize) < bytes.len() {
            if bytes.is_empty() {
                self.async_results.remove(&request_id);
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
        self.async_results.remove(&request_id);
        FERRO_HOST_OK
    }

    pub fn get_theme(&self) -> FerroHostThemeInfo {
        let mut info = FerroHostThemeInfo {
            struct_size: size_of::<FerroHostThemeInfo>() as u32,
            flags: FERRO_HOST_THEME_FLAG_TRANSPARENCY_ENABLED | FERRO_HOST_THEME_FLAG_AUTO_HIDE_SCROLLBARS,
            accent_rgba8: pack_rgba8(0, 120, 215, 255),
            accent2_rgba8: pack_rgba8(0, 120, 215, 255),
            accent3_rgba8: pack_rgba8(0, 120, 215, 255),
            text_scale_factor: 1.0,
            contrast_level: 0,
            _reserved: 0,
        };
        if let Some(settings) = FerroLocator::current().get_service::<dyn IPlatformSettings>() {
            let colors = settings.get_color_values();
            let mut flags = 0u32;
            if colors.theme_variant() == PlatformThemeVariant::Dark {
                flags |= FERRO_HOST_THEME_FLAG_DARK;
            }
            if colors.is_high_contrast() {
                flags |= FERRO_HOST_THEME_FLAG_HIGH_CONTRAST;
            }
            if !settings.animations_enabled() {
                flags |= FERRO_HOST_THEME_FLAG_REDUCED_MOTION;
            }
            if settings.transparency_enabled() {
                flags |= FERRO_HOST_THEME_FLAG_TRANSPARENCY_ENABLED;
            }
            if settings.energy_saver_enabled() {
                flags |= FERRO_HOST_THEME_FLAG_ENERGY_SAVER;
            }
            let a1 = colors.accent_color1();
            let a2 = colors.accent_color2();
            let a3 = colors.accent_color3();
            info.accent_rgba8 = pack_rgba8(a1.r, a1.g, a1.b, a1.a);
            info.accent2_rgba8 = pack_rgba8(a2.r, a2.g, a2.b, a2.a);
            info.accent3_rgba8 = pack_rgba8(a3.r, a3.g, a3.b, a3.a);
            info.contrast_level = match settings.contrast() {
                PlatformContrast::Normal => 0,
                PlatformContrast::More => 1,
                PlatformContrast::ForcedColors => 2,
            };
            if let Some(a11y) = <dyn IPlatformAccessibilitySettings>::current() {
                let vals = a11y.get_accessibility_values();
                info.text_scale_factor = vals.text_scale_factor.max(0.25) as f32;
                if vals.bold_text_enabled {
                    flags |= FERRO_HOST_THEME_FLAG_BOLD_TEXT;
                }
                if vals.auto_hide_scroll_bars {
                    flags |= FERRO_HOST_THEME_FLAG_AUTO_HIDE_SCROLLBARS;
                }
            } else {
                flags |= FERRO_HOST_THEME_FLAG_AUTO_HIDE_SCROLLBARS;
            }
            info.flags = flags;
        }
        info
    }

    pub fn launch_uri_utf8(&self, uri_str: &str) -> FerroHostStatus {
        let parsed = match url::Url::parse(uri_str) {
            Ok(u) => u,
            Err(err) => {
                set_last_error(format!("invalid URI '{uri_str}': {err}"));
                return FERRO_HOST_ERR_INVALID_ARG;
            }
        };
        if let Some(launcher) = FerroLocator::current().get_service::<dyn ILauncher>() {
            #[cfg(not(target_arch = "wasm32"))]
            {
                let launched = futures_executor::block_on(launcher.launch_uri_async(&parsed));
                return if launched { FERRO_HOST_OK } else { FERRO_HOST_ERR_UNSUPPORTED };
            }
            #[cfg(target_arch = "wasm32")]
            {
                let _ = (launcher, parsed);
                return FERRO_HOST_ERR_UNSUPPORTED;
            }
        }
        set_last_error("platform URI launcher service is unavailable on the active backend");
        FERRO_HOST_ERR_UNSUPPORTED
    }

    pub fn open_file_dialog_async(
        &mut self,
        provider_override: Option<std::rc::Rc<dyn IStorageProvider>>,
        desc: Option<&FerroHostFileDialogDesc>,
    ) -> Result<u64, FerroHostStatus> {
        let provider = provider_override
            .or_else(|| FerroLocator::current().get_service::<dyn IStorageProvider>());
        let Some(provider) = provider else {
            set_last_error("platform file dialog provider is unavailable on the active backend");
            return Err(FERRO_HOST_ERR_UNSUPPORTED);
        };

        let request_id = self.next_async_id;
        self.next_async_id = self.next_async_id.wrapping_add(1).max(1);

        let kind = desc.map(|d| d.kind).unwrap_or(FERRO_HOST_FILE_DIALOG_OPEN_FILE);
        let flags = desc.map(|d| d.flags).unwrap_or(0);
        let title = desc.and_then(|d| {
            if d.title_utf8.is_null() || d.title_len == 0 {
                None
            } else {
                let slice = unsafe { std::slice::from_raw_parts(d.title_utf8, d.title_len as usize) };
                Some(String::from_utf8_lossy(slice).into_owned())
            }
        });
        let suggested_name = desc.and_then(|d| {
            if d.suggested_name_utf8.is_null() || d.suggested_name_len == 0 {
                None
            } else {
                let slice = unsafe {
                    std::slice::from_raw_parts(d.suggested_name_utf8, d.suggested_name_len as usize)
                };
                Some(String::from_utf8_lossy(slice).into_owned())
            }
        });
        let filters = desc.and_then(|d| {
            if d.filters_utf8.is_null() || d.filters_len == 0 {
                None
            } else {
                let slice = unsafe { std::slice::from_raw_parts(d.filters_utf8, d.filters_len as usize) };
                let text = String::from_utf8_lossy(slice);
                let mut out = Vec::new();
                for line in text.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let (name, pats) = match trimmed.split_once('|') {
                        Some((n, p)) => (n.trim(), p.trim()),
                        None => (trimmed, "*.*"),
                    };
                    let ft = FilePickerFileType::new(Some(name));
                    ft.set_patterns(Some(
                        pats.split([';', ','])
                            .map(|p| p.trim().to_string())
                            .filter(|p| !p.is_empty())
                            .collect(),
                    ));
                    out.push(ft);
                }
                (!out.is_empty()).then_some(out)
            }
        });

        #[cfg(target_arch = "wasm32")]
        {
            let _ = (request_id, provider, kind, flags, title, suggested_name, filters);
            set_last_error("synchronous file picker execution is handled by the browser host");
            return Err(FERRO_HOST_ERR_UNSUPPORTED);
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            let (status, payload) = match kind {
                FERRO_HOST_FILE_DIALOG_OPEN_FILE | FERRO_HOST_FILE_DIALOG_OPEN_FILES => {
                    if !provider.can_open() {
                        return Err(FERRO_HOST_ERR_UNSUPPORTED);
                    }
                    let mut opts = FilePickerOpenOptions::default();
                    opts.set_title(title);
                    opts.set_allow_multiple(
                        kind == FERRO_HOST_FILE_DIALOG_OPEN_FILES || (flags & 1) != 0,
                    );
                    opts.set_file_type_filter(filters);
                    match futures_executor::block_on(provider.open_file_picker_async(opts)) {
                        Ok(files) => {
                            let joined = files
                                .into_iter()
                                .map(|f| f.path().to_string())
                                .collect::<Vec<_>>()
                                .join("\n");
                            (FERRO_HOST_OK, joined.into_bytes())
                        }
                        Err(_) => (FERRO_HOST_ERR_BACKEND_ERROR, Vec::new()),
                    }
                }
                FERRO_HOST_FILE_DIALOG_SAVE_FILE => {
                    if !provider.can_save() {
                        return Err(FERRO_HOST_ERR_UNSUPPORTED);
                    }
                    let mut opts = FilePickerSaveOptions::default();
                    opts.set_title(title);
                    opts.set_suggested_file_name(suggested_name);
                    opts.set_file_type_choices(filters);
                    match futures_executor::block_on(provider.save_file_picker_async(opts)) {
                        Ok(Some(file)) => (FERRO_HOST_OK, file.path().to_string().into_bytes()),
                        Ok(None) => (FERRO_HOST_OK, Vec::new()),
                        Err(_) => (FERRO_HOST_ERR_BACKEND_ERROR, Vec::new()),
                    }
                }
                FERRO_HOST_FILE_DIALOG_PICK_FOLDER => {
                    if !provider.can_pick_folder() {
                        return Err(FERRO_HOST_ERR_UNSUPPORTED);
                    }
                    let mut opts = FolderPickerOpenOptions::default();
                    opts.set_title(title);
                    opts.set_allow_multiple((flags & 1) != 0);
                    match futures_executor::block_on(provider.open_folder_picker_async(opts)) {
                        Ok(folders) => {
                            let joined = folders
                                .into_iter()
                                .map(|f| f.path().to_string())
                                .collect::<Vec<_>>()
                                .join("\n");
                            (FERRO_HOST_OK, joined.into_bytes())
                        }
                        Err(_) => (FERRO_HOST_ERR_BACKEND_ERROR, Vec::new()),
                    }
                }
                _ => {
                    set_last_error(format!("unknown file dialog kind: {kind}"));
                    return Err(FERRO_HOST_ERR_INVALID_ARG);
                }
            };
            self.store_async_result(request_id, status, payload);
            Ok(request_id)
        }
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
            WindowEvent::DragDrop(d) => {
                let kind_code: u32 = match d.kind {
                    DragDropEventKind::Entered => 0,
                    DragDropEventKind::Moved => 1,
                    DragDropEventKind::Left => 2,
                    DragDropEventKind::Dropped => 3,
                };
                let effects_bits = (d.effects.bits() as u32) & 0x0FFF_FFFF;
                self.pending_events.push_back(FerroHostEventRecord {
                    kind: FERRO_HOST_EVT_DRAG_DROP,
                    flags: kind_code | (effects_bits << 4),
                    window,
                    timestamp_ms: d.timestamp,
                    f32_0: d.position.x as f32,
                    f32_1: d.position.y as f32,
                    i32_0: d.modifiers.bits() as i32,
                    ..Default::default()
                });
            }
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

    /// Polls a UI-thread platform async operation (such as X11/Wayland clipboard selection
    /// exchange) while pumping OS events into `pending_events` so single-threaded backends
    /// that resolve futures via event-loop callbacks never deadlock, bounded by `timeout`.
    #[cfg(not(target_arch = "wasm32"))]
    fn poll_future_with_pump<F: std::future::Future>(
        &mut self,
        future: F,
        timeout: Duration,
    ) -> Option<F::Output> {
        let mut future = std::pin::pin!(future);
        let waker = std::task::Waker::noop();
        let mut cx = std::task::Context::from_waker(waker);
        if let std::task::Poll::Ready(val) = future.as_mut().poll(&mut cx) {
            return Some(val);
        }
        let deadline = std::time::Instant::now() + timeout;
        while std::time::Instant::now() < deadline {
            let raw_events = self.event_loop.pump_events_collect(Some(Duration::from_millis(2)));
            for ev in raw_events {
                self.encode_event(ev);
            }
            if let std::task::Poll::Ready(val) = future.as_mut().poll(&mut cx) {
                return Some(val);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        None
    }

    pub fn clipboard_get_text_utf8(
        &mut self,
        out_buf: *mut u8,
        cap: u32,
        out_len: *mut u32,
    ) -> FerroHostStatus {
        let text = {
            #[cfg(not(target_arch = "wasm32"))]
            {
                if let Some(cb) = self.event_loop.active().clipboard() {
                    let fut = cb.get_text_async();
                    match self.poll_future_with_pump(fut, Duration::from_millis(250)) {
                        Some(Ok(Some(s))) => s,
                        Some(Ok(None)) | Some(Err(_)) | None => self.fallback_clipboard.clone(),
                    }
                } else {
                    self.fallback_clipboard.clone()
                }
            }
            #[cfg(target_arch = "wasm32")]
            {
                self.fallback_clipboard.clone()
            }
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
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(cb) = self.event_loop.active().clipboard() {
            let fut = cb.set_text_async(Some(text));
            let _ = self.poll_future_with_pump(fut, Duration::from_millis(250));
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

    pub fn get_insets(&self) -> FerroHostInsets {
        let mut out = FerroHostInsets {
            struct_size: size_of::<FerroHostInsets>() as u32,
            ..Default::default()
        };
        if let Some(insets) = self.window.safe_area_insets() {
            let pad = insets.padding();
            out.safe_left = pad.left as f32;
            out.safe_top = pad.top as f32;
            out.safe_right = pad.right as f32;
            out.safe_bottom = pad.bottom as f32;
            if insets.displays_edge_to_edge() {
                out.flags |= FERRO_HOST_INSETS_FLAG_EDGE_TO_EDGE;
            }
            if insets.is_system_bar_visible() == Some(true) {
                out.flags |= FERRO_HOST_INSETS_FLAG_SYSTEM_BAR_VISIBLE;
            }
            if let Some(c) = insets.system_bar_color() {
                out.system_bar_rgba8 = pack_rgba8(c.r, c.g, c.b, c.a);
            }
        }
        if let Some(pane) = self.window.try_get_feature::<dyn IInputPane>() {
            if pane.state() == InputPaneState::Open {
                out.flags |= FERRO_HOST_INSETS_FLAG_INPUT_PANE_OPEN;
            }
            let r = pane.occluded_rect();
            out.ime_x = r.x as f32;
            out.ime_y = r.y as f32;
            out.ime_width = r.width as f32;
            out.ime_height = r.height as f32;
        }
        out
    }

    pub fn set_text_input_options(&self, opts: &FerroHostTextInputOptions) {
        let content_type = map_text_input_content_type(opts.content_type);
        let return_key_type = map_text_input_return_key(opts.return_key_type);
        let show_suggestions = if (opts.flags & FERRO_HOST_TEXT_INPUT_FLAG_HAS_SUGGESTIONS) != 0 {
            Some((opts.flags & FERRO_HOST_TEXT_INPUT_FLAG_SHOW_SUGGESTIONS) != 0)
        } else {
            None
        };
        let data = TextInputOptionsData {
            content_type,
            return_key_type,
            multiline: (opts.flags & FERRO_HOST_TEXT_INPUT_FLAG_MULTILINE) != 0,
            lowercase: (opts.flags & FERRO_HOST_TEXT_INPUT_FLAG_LOWERCASE) != 0,
            uppercase: (opts.flags & FERRO_HOST_TEXT_INPUT_FLAG_UPPERCASE) != 0,
            auto_capitalization: (opts.flags & FERRO_HOST_TEXT_INPUT_FLAG_AUTO_CAP) != 0,
            is_sensitive: (opts.flags & FERRO_HOST_TEXT_INPUT_FLAG_SENSITIVE) != 0,
            show_suggestions,
            locale_hints: None,
            input_scope_names: None,
        };
        self.window.set_ime_options(&data);
        if opts.caret_w > 0.0 || opts.caret_h > 0.0 {
            self.set_ime_rect(opts.caret_x, opts.caret_y, opts.caret_w, opts.caret_h);
        }
    }

    pub fn set_back_handled(&self, can_go_back: bool) -> FerroHostStatus {
        if let Some(nav) = self
            .window
            .try_get_feature::<dyn ISystemNavigationManagerImpl>()
            .or_else(|| FerroLocator::current().get_service::<dyn ISystemNavigationManagerImpl>())
        {
            nav.set_can_go_back(can_go_back);
        }
        FERRO_HOST_OK
    }

    pub fn haptic_feedback(&self, action_code: u32, feedback_type: u32) -> FerroHostStatus {
        let action = map_feedback_action(action_code);
        let kind = map_feedback_type(feedback_type);
        if let Some(haptics) = self.window.haptics() {
            let _ = haptics.perform(action, kind);
        }
        FERRO_HOST_OK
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

fn map_text_input_content_type(code: u32) -> TextInputContentType {
    match code {
        1 => TextInputContentType::Alpha,
        2 => TextInputContentType::Digits,
        3 => TextInputContentType::Pin,
        4 => TextInputContentType::Number,
        5 => TextInputContentType::Email,
        6 => TextInputContentType::Url,
        7 => TextInputContentType::Name,
        8 => TextInputContentType::Password,
        9 => TextInputContentType::Social,
        10 => TextInputContentType::Search,
        11 => TextInputContentType::UserName,
        12 => TextInputContentType::NewPassword,
        13 => TextInputContentType::OneTimeCode,
        14 => TextInputContentType::TelephoneNumber,
        15 => TextInputContentType::GivenName,
        16 => TextInputContentType::MiddleName,
        17 => TextInputContentType::FamilyName,
        18 => TextInputContentType::StreetAddress,
        19 => TextInputContentType::AddressLine1,
        20 => TextInputContentType::AddressLine2,
        21 => TextInputContentType::AddressCity,
        22 => TextInputContentType::AddressState,
        23 => TextInputContentType::PostalCode,
        24 => TextInputContentType::CountryName,
        _ => TextInputContentType::Normal,
    }
}

fn map_text_input_return_key(code: u32) -> TextInputReturnKeyType {
    match code {
        1 => TextInputReturnKeyType::Return,
        2 => TextInputReturnKeyType::Done,
        3 => TextInputReturnKeyType::Go,
        4 => TextInputReturnKeyType::Send,
        5 => TextInputReturnKeyType::Search,
        6 => TextInputReturnKeyType::Next,
        7 => TextInputReturnKeyType::Previous,
        _ => TextInputReturnKeyType::Default,
    }
}

fn map_feedback_action(code: u32) -> FeedbackAction {
    match code {
        1 => FeedbackAction::hold(),
        2 => FeedbackAction::selection_changed(),
        3 => FeedbackAction::toggle_on(),
        4 => FeedbackAction::toggle_off(),
        5 => FeedbackAction::confirm(),
        6 => FeedbackAction::reject(),
        7 => FeedbackAction::threshold_reached(),
        8 => FeedbackAction::alignment(),
        9 => FeedbackAction::level_changed(),
        10 => FeedbackAction::text_handle_move(),
        _ => FeedbackAction::click(),
    }
}

fn map_feedback_type(code: u32) -> FeedbackType {
    match code {
        0 => FeedbackType::None,
        1 => FeedbackType::Auto,
        2 => FeedbackType::Sound,
        _ => FeedbackType::Haptic,
    }
}
