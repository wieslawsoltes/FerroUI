//! First-class ergonomic wrappers over FerroUI's built-in desktop & mobile OS extras:
//! `Screens`, `Clipboard`, `DragAndDrop`, `FileDialog`, `TrayIcon`, `NativeMenu`,
//! `Cursor`, `SystemBackdrop`, `SafeAreaInsets`, and `Haptics`.

use crate::error::{Result as WindowResult, WindowError};
use ferroui_geometry::{PixelPoint, PixelRect, PixelSize, Thickness, Vector};
use ferroui_graphics_contracts::platform::imaging::BitmapEncoderOptions;
use ferroui_graphics_contracts::platform::{IBitmapImpl, ILockedFramebuffer, IReadableBitmapImpl, SharedBitmapImpl};
use ferroui_graphics_contracts::{AlphaFormat, Color, PixelFormat};
use ferroui_platform_core::{FerroLocator, IDisposable, LocatorExtensions};
use ferroui_windowing_contracts::input::platform::{ClipboardError, ClipboardExtensions, IClipboard, IPlatformDragSource};
use ferroui_windowing_contracts::input::{
    DragDropEffects, IDataTransfer, KeyGesture, LocalBoxFuture, StandardCursorType, WindowDragTrigger,
};
use ferroui_windowing_contracts::menu::{
    INativeMenuExporter, INativeMenuModel, ITopLevelNativeMenuExporter, MenuItemToggleType, NativeMenuItemModel,
    NativeMenuModel,
};
use ferroui_windowing_contracts::platform::{
    FeedbackAction, FeedbackType, ICursorFactory, ICursorImpl, IInsetsManager, IPlatformFeedback, IPlatformHandle,
    IScreenImpl, ITopLevelImpl, ITrayIconImpl, IWindowBaseImpl, IWindowIconImpl, SafeAreaChangedArgs, Screen,
};
use ferroui_windowing_contracts::rendering::media::imaging::Bitmap;
use ferroui_windowing_contracts::storage::{
    FilePickerOpenOptions, FilePickerSaveOptions, FolderPickerOpenOptions, IStorageFile, IStorageFolder,
    IStorageProvider, OpenFilePickerResult, SaveFilePickerResult, WellKnownFolder,
};
use ferroui_windowing_contracts::system_backdrops::{
    DesktopAcrylicKind, MicaKind, PlatformSystemBackdrop, PlatformSystemBackdropKind,
};
use std::any::Any;
use std::cell::RefCell;
use std::io::Write;
use std::rc::Rc;
use std::sync::Arc;

/// Ergonomic handle to system screen/monitor enumeration.
#[derive(Clone)]
pub struct Screens {
    inner: Option<Rc<dyn IScreenImpl>>,
}

impl Screens {
    pub(crate) fn new(inner: Option<Rc<dyn IScreenImpl>>) -> Self {
        Self { inner }
    }

    /// Returns all currently attached screens.
    pub fn all(&self) -> Vec<Rc<Screen>> {
        self.inner.as_ref().map(|s| s.all_screens()).unwrap_or_default()
    }

    /// Returns the number of available screens.
    pub fn count(&self) -> usize {
        self.inner.as_ref().map(|s| s.screen_count().max(0) as usize).unwrap_or(0)
    }

    /// Returns the primary monitor, if reported by the platform.
    pub fn primary(&self) -> Option<Rc<Screen>> {
        self.all().into_iter().find(|s| s.is_primary()).or_else(|| self.all().into_iter().next())
    }

    /// Returns the screen containing `point` in physical desktop coordinates.
    pub fn from_point(&self, point: PixelPoint) -> Option<Rc<Screen>> {
        self.inner.as_ref()?.screen_from_point(point)
    }

    /// Returns the screen intersecting the largest portion of `rect`.
    pub fn from_rect(&self, rect: PixelRect) -> Option<Rc<Screen>> {
        self.inner.as_ref()?.screen_from_rect(rect)
    }

    /// Returns the screen hosting `window`.
    pub fn from_window(&self, window: &dyn IWindowBaseImpl) -> Option<Rc<Screen>> {
        self.inner.as_ref()?.screen_from_window(window)
    }

    /// Underlying [`IScreenImpl`] contract.
    pub fn raw(&self) -> Option<&Rc<dyn IScreenImpl>> {
        self.inner.as_ref()
    }
}

/// Ergonomic wrapper over the system [`IClipboard`].
#[derive(Clone)]
pub struct Clipboard {
    inner: Rc<dyn IClipboard>,
}

impl Clipboard {
    pub(crate) fn new(inner: Rc<dyn IClipboard>) -> Self {
        Self { inner }
    }

    /// Reads plain UTF-8 text from the clipboard, if present.
    pub fn get_text_async(&self) -> LocalBoxFuture<Result<Option<String>, ClipboardError>> {
        self.inner.try_get_text_async()
    }

    /// Writes plain UTF-8 text to the clipboard (`None` clears it).
    pub fn set_text_async(&self, text: Option<&str>) -> LocalBoxFuture<Result<(), ClipboardError>> {
        self.inner.set_text_async(text)
    }

    /// Clears the clipboard.
    pub fn clear_async(&self) -> LocalBoxFuture<Result<(), ClipboardError>> {
        self.inner.clear_async()
    }

    /// Flushes lazy clipboard data so it persists after exit (Windows).
    pub fn flush_async(&self) -> LocalBoxFuture<Result<(), ClipboardError>> {
        self.inner.flush_async()
    }

    /// Underlying [`IClipboard`] contract.
    pub fn raw(&self) -> &Rc<dyn IClipboard> {
        &self.inner
    }
}

/// Ergonomic wrapper over the platform drag-and-drop initiator ([`IPlatformDragSource`]).
#[derive(Clone)]
pub struct DragAndDrop {
    inner: Rc<dyn IPlatformDragSource>,
}

impl DragAndDrop {
    pub(crate) fn new(inner: Rc<dyn IPlatformDragSource>) -> Self {
        Self { inner }
    }

    /// Starts an OS drag-and-drop session originating from `top_level`.
    pub fn begin_drag(
        &self,
        top_level: Option<&dyn ITopLevelImpl>,
        trigger: &WindowDragTrigger,
        data: Rc<dyn IDataTransfer>,
        allowed_effects: DragDropEffects,
    ) -> LocalBoxFuture<DragDropEffects> {
        self.inner.do_drag_drop_async(top_level, trigger, data, allowed_effects)
    }

    /// Underlying [`IPlatformDragSource`] contract.
    pub fn raw(&self) -> &Rc<dyn IPlatformDragSource> {
        &self.inner
    }
}

/// Ergonomic wrapper over the native OS file/folder dialog provider ([`IStorageProvider`]).
#[derive(Clone)]
pub struct FileDialog {
    inner: Rc<dyn IStorageProvider>,
}

impl FileDialog {
    pub(crate) fn new(inner: Rc<dyn IStorageProvider>) -> Self {
        Self { inner }
    }

    pub fn can_open(&self) -> bool {
        self.inner.can_open()
    }

    pub fn can_save(&self) -> bool {
        self.inner.can_save()
    }

    pub fn can_pick_folder(&self) -> bool {
        self.inner.can_pick_folder()
    }

    pub fn open_files_async(&self, options: FilePickerOpenOptions) -> LocalBoxFuture<std::io::Result<Vec<Rc<dyn IStorageFile>>>> {
        self.inner.open_file_picker_async(options)
    }

    pub fn open_files_with_result_async(
        &self,
        options: FilePickerOpenOptions,
    ) -> LocalBoxFuture<std::io::Result<OpenFilePickerResult>> {
        self.inner.open_file_picker_with_result_async(options)
    }

    pub fn save_file_async(
        &self,
        options: FilePickerSaveOptions,
    ) -> LocalBoxFuture<std::io::Result<Option<Rc<dyn IStorageFile>>>> {
        self.inner.save_file_picker_async(options)
    }

    pub fn save_file_with_result_async(
        &self,
        options: FilePickerSaveOptions,
    ) -> LocalBoxFuture<std::io::Result<SaveFilePickerResult>> {
        self.inner.save_file_picker_with_result_async(options)
    }

    pub fn open_folders_async(
        &self,
        options: FolderPickerOpenOptions,
    ) -> LocalBoxFuture<std::io::Result<Vec<Rc<dyn IStorageFolder>>>> {
        self.inner.open_folder_picker_async(options)
    }

    pub fn well_known_folder_async(&self, folder: WellKnownFolder) -> LocalBoxFuture<Option<Rc<dyn IStorageFolder>>> {
        self.inner.try_get_well_known_folder_async(folder)
    }

    /// Underlying [`IStorageProvider`] contract.
    pub fn raw(&self) -> &Rc<dyn IStorageProvider> {
        &self.inner
    }
}

/// Ergonomic handle to a native OS system-tray / menu-bar status icon ([`ITrayIconImpl`]).
pub struct TrayIcon {
    inner: Rc<dyn ITrayIconImpl>,
}

impl TrayIcon {
    pub(crate) fn new(inner: Rc<dyn ITrayIconImpl>) -> Self {
        Self { inner }
    }

    pub fn set_icon(&self, icon: Option<Rc<dyn IWindowIconImpl>>) {
        self.inner.set_icon(icon);
    }

    pub fn set_tooltip(&self, tooltip: Option<&str>) {
        self.inner.set_tool_tip_text(tooltip);
    }

    pub fn set_visible(&self, visible: bool) {
        self.inner.set_is_visible(visible);
    }

    pub fn set_is_template_icon(&self, template: bool) {
        if let Some(t) = self.inner.as_tray_icon_with_is_template_impl() {
            t.set_is_template_icon(template);
        }
    }

    pub fn set_menu(&self, menu: Option<&NativeMenu>) {
        if let Some(exporter) = self.inner.menu_exporter() {
            exporter.set_native_menu(menu.map(|m| m.as_model()));
        }
    }

    pub fn on_clicked(&self, callback: impl Fn() + 'static) {
        self.inner.set_on_clicked(Some(Rc::new(callback)));
    }

    pub fn menu_exporter(&self) -> Option<Rc<dyn INativeMenuExporter>> {
        self.inner.menu_exporter()
    }

    /// Underlying [`ITrayIconImpl`] contract.
    pub fn raw(&self) -> &Rc<dyn ITrayIconImpl> {
        &self.inner
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        self.inner.dispose();
    }
}

/// Ergonomic builder/wrapper for a native OS menu ([`NativeMenuModel`]).
#[derive(Clone)]
pub struct NativeMenu {
    model: Rc<NativeMenuModel>,
}

impl Default for NativeMenu {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeMenu {
    pub fn new() -> Self {
        Self { model: Rc::new(NativeMenuModel::new()) }
    }

    pub fn add_item(&self, item: &NativeMenuItem) -> &Self {
        self.model.add_item(item.model.clone());
        self
    }

    pub fn add_separator(&self) -> &Self {
        self.model.add_item(Rc::new(NativeMenuItemModel::separator()));
        self
    }

    pub fn clear(&self) {
        self.model.clear();
    }

    pub fn as_model(&self) -> Rc<dyn INativeMenuModel> {
        self.model.clone()
    }

    /// Exports this menu onto a window's native menu exporter (macOS/D-Bus/iOS).
    pub fn export_to(&self, exporter: &dyn ITopLevelNativeMenuExporter) {
        exporter.set_native_menu(Some(self.as_model()));
    }
}

/// Ergonomic builder/wrapper for a native OS menu item ([`NativeMenuItemModel`]).
#[derive(Clone)]
pub struct NativeMenuItem {
    model: Rc<NativeMenuItemModel>,
}

impl NativeMenuItem {
    pub fn new(label: impl Into<String>) -> Self {
        Self { model: Rc::new(NativeMenuItemModel::new(label)) }
    }

    pub fn separator() -> Self {
        Self { model: Rc::new(NativeMenuItemModel::separator()) }
    }

    pub fn with_enabled(self, enabled: bool) -> Self {
        self.model.set_is_enabled(enabled);
        self
    }

    pub fn with_checked(self, checked: bool) -> Self {
        self.model.set_is_checked(checked);
        self
    }

    pub fn with_toggle_type(self, toggle_type: MenuItemToggleType) -> Self {
        self.model.set_toggle_type(toggle_type);
        self
    }

    pub fn with_shortcut(self, gesture: KeyGesture) -> Self {
        self.model.set_gesture(Some(gesture));
        self
    }

    pub fn with_submenu(self, submenu: &NativeMenu) -> Self {
        self.model.set_submenu(Some(submenu.as_model()));
        self
    }

    pub fn on_click(self, callback: impl Fn() + 'static) -> Self {
        self.model.set_on_click(Some(Rc::new(callback)));
        self
    }

    pub fn model(&self) -> &Rc<NativeMenuItemModel> {
        &self.model
    }
}

/// Ergonomic handle to an OS mouse cursor ([`ICursorImpl`]).
#[derive(Clone)]
pub struct Cursor {
    inner: Rc<dyn ICursorImpl>,
}

impl Cursor {
    /// Wraps a raw [`ICursorImpl`] platform cursor handle.
    pub fn from_raw(inner: Rc<dyn ICursorImpl>) -> Self {
        Self { inner }
    }

    /// Creates a standard OS cursor from a [`ICursorFactory`].
    pub fn from_standard(factory: &dyn ICursorFactory, kind: StandardCursorType) -> Self {
        Self { inner: factory.get_cursor(kind) }
    }

    /// Creates a custom OS cursor from tightly-packed straight RGBA8888 pixel data
    /// (`rgba.len() >= width * height * 4`) using the active platform's [`ICursorFactory`].
    pub fn from_rgba(
        rgba: &[u8],
        width: u32,
        height: u32,
        hotspot_x: i32,
        hotspot_y: i32,
    ) -> WindowResult<Self> {
        let factory = FerroLocator::current()
            .get_service::<dyn ICursorFactory>()
            .or_else(crate::backend::active_cursor_factory)
            .ok_or(WindowError::Unsupported("cursor factory is unavailable for the active backend"))?;
        Self::from_rgba_with_factory(&*factory, rgba, width, height, hotspot_x, hotspot_y)
    }

    /// Creates a custom OS cursor from straight RGBA8888 pixel data using an explicit [`ICursorFactory`].
    pub fn from_rgba_with_factory(
        factory: &dyn ICursorFactory,
        rgba: &[u8],
        width: u32,
        height: u32,
        hotspot_x: i32,
        hotspot_y: i32,
    ) -> WindowResult<Self> {
        if width == 0 || height == 0 {
            return Err(WindowError::InvalidArgument(
                "cursor width and height must both be greater than zero".to_string(),
            ));
        }
        let width_i32 = i32::try_from(width)
            .map_err(|_| WindowError::InvalidArgument(format!("cursor width {width} exceeds i32::MAX")))?;
        let height_i32 = i32::try_from(height)
            .map_err(|_| WindowError::InvalidArgument(format!("cursor height {height} exceeds i32::MAX")))?;
        let row_bytes_usize = (width as usize)
            .checked_mul(4)
            .ok_or_else(|| WindowError::InvalidArgument("cursor row size overflow".to_string()))?;
        let row_bytes = i32::try_from(row_bytes_usize)
            .map_err(|_| WindowError::InvalidArgument("cursor stride exceeds i32::MAX".to_string()))?;
        let expected_len = row_bytes_usize
            .checked_mul(height as usize)
            .ok_or_else(|| WindowError::InvalidArgument("cursor pixel buffer size overflow".to_string()))?;
        if rgba.len() < expected_len {
            return Err(WindowError::InvalidArgument(format!(
                "cursor RGBA buffer too small: expected at least {expected_len} bytes, got {}",
                rgba.len()
            )));
        }

        let bitmap_impl: Arc<SharedBitmapImpl> = Arc::new(InMemoryRgbaBitmap {
            pixels: rgba[..expected_len].to_vec(),
            size: PixelSize::new(width_i32, height_i32),
            row_bytes,
        });
        let bitmap = Bitmap::from_impl(bitmap_impl);
        let hot_spot = PixelPoint::new(hotspot_x, hotspot_y);
        let cursor = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            factory.create_cursor(&bitmap, hot_spot)
        }))
        .map_err(|_| WindowError::Unsupported("custom RGBA cursors are not supported by this backend"))?;
        Ok(Self { inner: cursor })
    }

    /// Underlying [`ICursorImpl`] contract.
    pub fn raw(&self) -> &Rc<dyn ICursorImpl> {
        &self.inner
    }
}

struct InMemoryRgbaBitmap {
    pixels: Vec<u8>,
    size: PixelSize,
    row_bytes: i32,
}

struct InMemoryRgbaFramebuffer {
    pixels: RefCell<Vec<u8>>,
    size: PixelSize,
    row_bytes: i32,
}

impl ILockedFramebuffer for InMemoryRgbaFramebuffer {
    fn address(&self) -> *mut u8 {
        self.pixels.borrow_mut().as_mut_ptr()
    }

    fn with_data(&self, access: &mut dyn FnMut(&mut [u8])) {
        let mut data = self.pixels.borrow_mut();
        access(&mut data);
    }

    fn size(&self) -> PixelSize {
        self.size
    }

    fn row_bytes(&self) -> i32 {
        self.row_bytes
    }

    fn dpi(&self) -> Vector {
        Vector::new(96.0, 96.0)
    }

    fn format(&self) -> PixelFormat {
        PixelFormat::RGBA8888
    }

    fn alpha_format(&self) -> AlphaFormat {
        AlphaFormat::Unpremul
    }

    fn dispose(&self) {}
}

impl IBitmapImpl for InMemoryRgbaBitmap {
    fn dpi(&self) -> Vector {
        Vector::new(96.0, 96.0)
    }

    fn pixel_size(&self) -> PixelSize {
        self.size
    }

    fn version(&self) -> i32 {
        1
    }

    fn save(&self, stream: &mut dyn Write, options: &BitmapEncoderOptions) -> std::io::Result<()> {
        match options {
            BitmapEncoderOptions::Png(_) => {
                encode_uncompressed_png_rgba(stream, self.size.width as u32, self.size.height as u32, &self.pixels)
            }
            BitmapEncoderOptions::Jpeg(_) => Err(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "JPEG encoding is not supported for in-memory cursor bitmaps",
            )),
        }
    }

    fn dispose(&self) {}

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_readable_bitmap(&self) -> Option<&dyn IReadableBitmapImpl> {
        Some(self)
    }
}

impl IReadableBitmapImpl for InMemoryRgbaBitmap {
    fn format(&self) -> Option<PixelFormat> {
        Some(PixelFormat::RGBA8888)
    }

    fn alpha_format(&self) -> Option<AlphaFormat> {
        Some(AlphaFormat::Unpremul)
    }

    fn lock(&self) -> Rc<dyn ILockedFramebuffer> {
        Rc::new(InMemoryRgbaFramebuffer {
            pixels: RefCell::new(self.pixels.clone()),
            size: self.size,
            row_bytes: self.row_bytes,
        })
    }
}

fn encode_uncompressed_png_rgba(out: &mut dyn Write, width: u32, height: u32, rgba: &[u8]) -> std::io::Result<()> {
    fn crc32(tag: &[u8; 4], data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &byte in tag.iter().chain(data.iter()) {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            }
        }
        !crc
    }

    fn write_chunk(out: &mut dyn Write, tag: &[u8; 4], data: &[u8]) -> std::io::Result<()> {
        out.write_all(&(data.len() as u32).to_be_bytes())?;
        out.write_all(tag)?;
        out.write_all(data)?;
        out.write_all(&crc32(tag, data).to_be_bytes())
    }

    // PNG file signature.
    out.write_all(b"\x89PNG\r\n\x1a\n")?;

    // IHDR: 8-bit truecolor with alpha (color type 6).
    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8;
    ihdr[9] = 6;
    write_chunk(out, b"IHDR", &ihdr)?;

    // Build filtered scanlines (filter type 0 = None per row).
    let row_len = (width as usize) * 4;
    let mut raw = Vec::with_capacity((row_len + 1) * (height as usize));
    for y in 0..(height as usize) {
        raw.push(0u8);
        raw.extend_from_slice(&rgba[y * row_len..(y + 1) * row_len]);
    }

    // Wrap raw scanlines in a valid zlib stream using uncompressed DEFLATE blocks.
    let mut zlib = Vec::with_capacity(raw.len() + 16);
    zlib.extend_from_slice(&[0x78, 0x01]);
    let mut offset = 0usize;
    while offset < raw.len() {
        let chunk_len = (raw.len() - offset).min(65535);
        let is_final = offset + chunk_len == raw.len();
        zlib.push(if is_final { 0x01 } else { 0x00 });
        let len_u16 = chunk_len as u16;
        zlib.extend_from_slice(&len_u16.to_le_bytes());
        zlib.extend_from_slice(&(!len_u16).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + chunk_len]);
        offset += chunk_len;
    }
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in &raw {
        s1 = (s1 + u32::from(b)) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    zlib.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    write_chunk(out, b"IDAT", &zlib)?;
    write_chunk(out, b"IEND", &[])
}

/// Ergonomic specification for OS translucent window backdrops (Mica, Acrylic, Vibrancy).
#[derive(Clone, Debug, PartialEq)]
pub struct SystemBackdrop {
    inner: PlatformSystemBackdrop,
}

impl SystemBackdrop {
    /// Windows 11 Mica backdrop (`MicaKind::Base` or `MicaKind::BaseAlt`).
    pub fn mica(kind: MicaKind) -> Self {
        use ferroui_windowing_contracts::system_backdrops::SystemBackdropTheme;
        Self {
            inner: PlatformSystemBackdrop {
                kind: PlatformSystemBackdropKind::Mica(kind),
                theme: SystemBackdropTheme::Light,
                tint_color: Color::from_rgb(0xF3, 0xF3, 0xF3),
                tint_opacity: 0.5,
                luminosity_opacity: 1.0,
                fallback_color: Color::from_rgb(0xF3, 0xF3, 0xF3),
            },
        }
    }

    /// Windows / macOS Desktop Acrylic backdrop.
    pub fn acrylic(kind: DesktopAcrylicKind) -> Self {
        use ferroui_windowing_contracts::system_backdrops::SystemBackdropTheme;
        Self {
            inner: PlatformSystemBackdrop {
                kind: PlatformSystemBackdropKind::DesktopAcrylic(kind),
                theme: SystemBackdropTheme::Light,
                tint_color: Color::from_rgb(0xFC, 0xFC, 0xFC),
                tint_opacity: 0.0,
                luminosity_opacity: 0.85,
                fallback_color: Color::from_rgb(0xF9, 0xF9, 0xF9),
            },
        }
    }

    /// Sets the theme variant (`Light` or `Dark`) for this backdrop.
    pub fn with_theme(mut self, theme: ferroui_windowing_contracts::system_backdrops::SystemBackdropTheme) -> Self {
        self.inner.theme = theme;
        self
    }

    /// Sets the tint color and opacity for this backdrop.
    pub fn with_tint(mut self, color: Color, opacity: f32) -> Self {
        self.inner.tint_color = color;
        self.inner.tint_opacity = opacity;
        self
    }

    /// Sets the fallback solid color when transparency is unavailable.
    pub fn with_fallback_color(mut self, color: Color) -> Self {
        self.inner.fallback_color = color;
        self
    }

    /// Wraps a raw [`PlatformSystemBackdrop`] contract value.
    pub fn from_raw(inner: PlatformSystemBackdrop) -> Self {
        Self { inner }
    }

    /// Returns the underlying [`PlatformSystemBackdrop`].
    pub fn as_raw(&self) -> &PlatformSystemBackdrop {
        &self.inner
    }
}

pub use ferroui_windowing_contracts::system_backdrops::{
    DesktopAcrylicKind as AcrylicKind, MicaKind as BackdropMicaKind, SystemBackdropSupport as BackdropSupport,
};

/// Ergonomic accessor for mobile/desktop safe-area insets and system bars ([`IInsetsManager`]).
#[derive(Clone)]
pub struct SafeAreaInsets {
    inner: Rc<dyn IInsetsManager>,
}

impl SafeAreaInsets {
    pub(crate) fn new(inner: Rc<dyn IInsetsManager>) -> Self {
        Self { inner }
    }

    /// Current safe-area padding (notches, rounded corners, status/nav bars) in logical DIPs.
    pub fn padding(&self) -> Thickness {
        self.inner.safe_area_padding()
    }

    /// Current system gesture exclusion insets in logical DIPs.
    pub fn system_gesture_insets(&self) -> Thickness {
        self.inner.system_gesture_insets()
    }

    pub fn displays_edge_to_edge(&self) -> bool {
        self.inner.displays_edge_to_edge()
    }

    pub fn set_edge_to_edge(&self, enabled: bool) {
        self.inner.set_display_edge_to_edge_preference(enabled);
    }

    pub fn is_system_bar_visible(&self) -> Option<bool> {
        self.inner.is_system_bar_visible()
    }

    pub fn set_system_bar_visible(&self, visible: Option<bool>) {
        self.inner.set_is_system_bar_visible(visible);
    }

    pub fn system_bar_color(&self) -> Option<Color> {
        self.inner.system_bar_color()
    }

    pub fn set_system_bar_color(&self, color: Option<Color>) {
        self.inner.set_system_bar_color(color);
    }

    pub fn on_changed(&self, handler: impl Fn(&SafeAreaChangedArgs) + 'static) -> Rc<dyn IDisposable> {
        self.inner.safe_area_changed(Rc::new(handler))
    }

    /// Underlying [`IInsetsManager`] contract.
    pub fn raw(&self) -> &Rc<dyn IInsetsManager> {
        &self.inner
    }
}

/// Ergonomic accessor for OS haptic / tactile / audio feedback ([`IPlatformFeedback`]).
#[derive(Clone)]
pub struct Haptics {
    inner: Rc<dyn IPlatformFeedback>,
}

impl Haptics {
    pub(crate) fn new(inner: Rc<dyn IPlatformFeedback>) -> Self {
        Self { inner }
    }

    /// Performs the requested feedback action (returns `true` if supported and triggered).
    pub fn perform(&self, action: FeedbackAction, kind: FeedbackType) -> bool {
        self.inner.perform(action, kind)
    }

    /// Triggers a standard haptic feedback pulse for `action`.
    pub fn trigger_haptic(&self, action: FeedbackAction) -> bool {
        self.inner.perform(action, FeedbackType::Haptic)
    }

    /// Underlying [`IPlatformFeedback`] contract.
    pub fn raw(&self) -> &Rc<dyn IPlatformFeedback> {
        &self.inner
    }
}

/// Re-export of native handle abstraction for escape-hatch callers.
pub type NativeHandle = Rc<dyn IPlatformHandle>;
