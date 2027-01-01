//! The badge of an application on Windows (#1276).
//!
//! Not from upstream. `BadgeUpdateManager` shows the badge of `BadgeNotificationManager` on the
//! application's taskbar button and Start tile from the XML of a badge (`<badge value="5"/>`,
//! `<badge value="newMessage"/>`); Windows shows a count above 99 as 99+. Windows keeps badges
//! for applications with a package identity (an MSIX package, or a sparse package of an
//! unpackaged application). An application without one shows its badge as the overlay icon of the
//! taskbar buttons of its windows, which this module draws: the count, 99+ above 99, or for a
//! glyph a plain badge, with an exclamation mark for the ones that warn.

use ferroui_windowing_contracts::platform::notifications::BadgeNotificationGlyph;

/// The XML of a badge that shows `value` (a count, or the value of a glyph).
pub(crate) fn badge_payload(value: &str) -> String {
    format!("<badge value=\"{value}\"/>")
}

/// What an overlay icon shows for a count.
pub(crate) fn overlay_text(count: u32) -> String {
    if count > 99 {
        "99+".to_string()
    } else {
        count.to_string()
    }
}

/// What an overlay icon shows for a glyph: an exclamation mark for what the user has to look at,
/// and nothing on the badge for the others.
pub(crate) fn overlay_glyph_text(glyph: BadgeNotificationGlyph) -> &'static str {
    match glyph {
        BadgeNotificationGlyph::Alert | BadgeNotificationGlyph::Attention | BadgeNotificationGlyph::Error => "!",
        _ => "",
    }
}

/// How many times larger than the icon the badge is drawn: each pixel of the icon is the mean of
/// this many pixels squared, which smooths the edges.
pub(crate) const OVERLAY_SCALE: usize = 8;
/// The colour of the badge: blue, green, red.
const OVERLAY_COLOR: [u32; 3] = [0x1c, 0x2b, 0xc4];

/// The pixels of an overlay icon of `size` pixels squared (blue, green, red and alpha, not
/// premultiplied) from a drawing [`OVERLAY_SCALE`] times larger, whose pixels are 0 in the blue
/// channel outside of the badge and 255 in the green channel where the text is.
pub(crate) fn overlay_pixels(drawing: &[u8], size: usize) -> Vec<u8> {
    let row = size * OVERLAY_SCALE * 4;
    let mut pixels = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let (mut badge, mut text) = (0u32, 0u32);
            for line in 0..OVERLAY_SCALE {
                let start = (y * OVERLAY_SCALE + line) * row + x * OVERLAY_SCALE * 4;
                for pixel in drawing[start..start + OVERLAY_SCALE * 4].chunks_exact(4) {
                    badge += u32::from(pixel[0]);
                    text += u32::from(pixel[1]).min(u32::from(pixel[0]));
                }
            }
            for channel in OVERLAY_COLOR {
                // White where the text is, the colour of the badge on the rest of it.
                let value = if badge == 0 { channel } else { (channel * (badge - text) + 255 * text + badge / 2) / badge };
                pixels.push(value as u8);
            }
            pixels.push((badge / (OVERLAY_SCALE * OVERLAY_SCALE) as u32) as u8);
        }
    }
    pixels
}

#[cfg(windows)]
pub use imp::Win32BadgeNotificationManager;

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::interop::task_bar_list::TaskBarList;
    use crate::interop::unmanaged_methods::{
        create_bitmap, create_icon_indirect, delete_object, destroy_icon, get_module_handle, get_proc_address,
        get_system_metrics, register_window_message, SystemMetric,
    };
    use crate::interop::win32_icon::alpha_to_mask;
    use crate::jump_list::wide;
    use crate::win32_platform::Win32Platform;
    use crate::win_rt::{
        HStringInterop, IBadgeNotificationFactory, IBadgeUpdateManagerStatics, IBadgeUpdater, IXmlDocument,
        IXmlDocumentIO, NativeWinRTMethods,
    };
    use crate::window_impl::WindowImpl;
    use ferroui_microcom::{ComPtr, HResult};
    use ferroui_windowing_contracts::platform::notifications::IBadgeNotificationManagerImpl;
    use std::cell::{Cell, OnceCell};
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW,
        GdiFlush, GetStockObject, RoundRect, SelectObject, SetBkMode, SetTextColor, ANTIALIASED_QUALITY, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER, DT_NOCLIP, DT_SINGLELINE, DT_VCENTER,
        FW_SEMIBOLD, NULL_PEN, TRANSPARENT,
    };

    /// The badge service of Windows: the badge of the packaged application, or the overlay icon of
    /// the taskbar buttons of one without a package. Registered by
    /// `use_platform_badge_notifications()` of the desktop platform.
    #[derive(Default)]
    pub struct Win32BadgeNotificationManager {
        updater: OnceCell<Option<ComPtr<IBadgeUpdater>>>,
        /// The overlay icon the windows show; 0 for none.
        overlay_icon: Cell<isize>,
    }

    impl Win32BadgeNotificationManager {
        /// The service of the application.
        pub fn new() -> Self {
            Self::default()
        }

        /// Registers the badge of the application as its badge service.
        pub fn register() {
            ferroui_windowing_contracts::platform::notifications::register_badge_notification_manager_impl(std::rc::Rc::new(Self::new()));
        }

        /// The updater of the badge of the package; `None` for an application without one.
        fn updater(&self) -> Option<ComPtr<IBadgeUpdater>> {
            self.updater
                .get_or_init(|| {
                    if Win32Platform::windows_version().major < 10 || !has_package_identity() {
                        return None;
                    }
                    let statics = NativeWinRTMethods::create_activation_factory::<IBadgeUpdateManagerStatics>(
                        "Windows.UI.Notifications.BadgeUpdateManager",
                    )
                    .ok()?;
                    statics.create_badge_updater_for_application().ok().flatten()
                })
                .clone()
        }

        fn update(updater: &IBadgeUpdater, value: &str) {
            let _ = (|| -> Result<(), HResult> {
                let document = NativeWinRTMethods::create_instance::<IXmlDocumentIO>("Windows.Data.Xml.Dom.XmlDocument")?;
                let xml = HStringInterop::new(Some(&badge_payload(value)))?;
                document.load_xml(xml.handle())?;
                let document = document.cast::<IXmlDocument>()?;
                let factory = NativeWinRTMethods::create_activation_factory::<IBadgeNotificationFactory>(
                    "Windows.UI.Notifications.BadgeNotification",
                )?;
                let badge = factory.create_badge_notification(Some(&document))?.ok_or(HResult::POINTER)?;
                updater.update(Some(&badge))
            })();
        }

        /// Shows the badge with `text` on the taskbar buttons of the windows; `None` for no badge.
        /// `description` is what a screen reader reads.
        fn set_overlay(&self, text: Option<&str>, description: &str) {
            let icon = text.map_or(0, |text| {
                overlay_icon(text, get_system_metrics(SystemMetric::SM_CXSMICON).clamp(16, 64) as usize)
            });
            let badge = (icon != 0).then(|| (icon, description.to_string()));
            TaskBarList::set_badge(badge, register_window_message("TaskbarButtonCreated"));
            for hwnd in WindowImpl::window_handles() {
                TaskBarList::restore_overlay_icon(hwnd);
            }
            let old = self.overlay_icon.replace(icon);
            if old != 0 {
                destroy_icon(old);
            }
        }
    }

    /// The icon of a badge of `size` pixels that shows `text`, which the caller destroys; 0 when it
    /// cannot be made.
    fn overlay_icon(text: &str, size: usize) -> isize {
        let Some(drawing) = draw_overlay(text, size) else { return 0 };
        let pixels = overlay_pixels(&drawing, size);
        let side = size as i32;
        let color = create_bitmap(side, side, 1, 32, &pixels);
        let mask = create_bitmap(side, side, 1, 1, &alpha_to_mask(&pixels, size * 4, side, side));
        let icon = if color != 0 && mask != 0 { create_icon_indirect(true, 0, 0, mask, color) } else { 0 };
        // The icon has copies of the two.
        for bitmap in [color, mask] {
            if bitmap != 0 {
                delete_object(bitmap);
            }
        }
        icon
    }

    /// Draws the badge for [`overlay_pixels`]: blue where the badge is, white where the text is,
    /// black elsewhere.
    fn draw_overlay(text: &str, size: usize) -> Option<Vec<u8>> {
        let side = (size * OVERLAY_SCALE) as i32;
        // SAFETY: a memory device context, used on this thread and deleted below.
        let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
        if dc.is_null() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: side,
                // The first row is the top one.
                biHeight: -side,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..BITMAPINFOHEADER::default()
            },
            ..BITMAPINFO::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: the header describes a bitmap of `side` pixels squared, whose memory the system
        // owns and writes the address of to this frame.
        let bitmap = unsafe { CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0) };
        let mut drawing = None;
        if !bitmap.is_null() && !bits.is_null() {
            // One digit fills the badge, two and three are smaller.
            let height = side * [0, 12, 11, 8][text.chars().count().min(3)] / 16;
            let font_name = wide("Segoe UI");
            let mut rect = RECT { left: 0, top: -side / 32, right: side, bottom: side - side / 32 };
            let mut characters: Vec<u16> = text.encode_utf16().collect();
            // SAFETY: GDI calls on the device context of this function, with objects it makes and
            // deletes after they were selected out of it, and with text and a rectangle of this
            // frame.
            unsafe {
                let old_bitmap = SelectObject(dc, bitmap);
                let brush = CreateSolidBrush(0x00ff_0000);
                let old_brush = SelectObject(dc, brush);
                let old_pen = SelectObject(dc, GetStockObject(NULL_PEN));
                RoundRect(dc, 0, 0, side + 1, side + 1, side, side);
                if !characters.is_empty() {
                    let font = CreateFontW(
                        -height, 0, 0, 0, FW_SEMIBOLD as i32, 0, 0, 0, DEFAULT_CHARSET.into(), 0, 0,
                        ANTIALIASED_QUALITY.into(), 0, font_name.as_ptr(),
                    );
                    let old_font = SelectObject(dc, font);
                    SetBkMode(dc, TRANSPARENT as i32);
                    SetTextColor(dc, 0x00ff_ffff);
                    DrawTextW(
                        dc, characters.as_mut_ptr(), characters.len() as i32, &mut rect,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP,
                    );
                    SelectObject(dc, old_font);
                    DeleteObject(font);
                }
                GdiFlush();
                let length = (side * side * 4) as usize;
                drawing = Some(std::slice::from_raw_parts(bits.cast::<u8>().cast_const(), length).to_vec());
                SelectObject(dc, old_pen);
                SelectObject(dc, old_brush);
                SelectObject(dc, old_bitmap);
                DeleteObject(brush);
            }
        }
        // SAFETY: the bitmap and the device context of this function, which nothing uses any more.
        unsafe {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
        }
        drawing
    }

    /// Whether the process has a package identity: `GetCurrentPackageFullName` (Windows 8 and later,
    /// looked up so that the process starts on a system without it) answers with the size of the name
    /// instead of `APPMODEL_ERROR_NO_PACKAGE`.
    fn has_package_identity() -> bool {
        /// `ERROR_INSUFFICIENT_BUFFER`: the process has a package, whose name does not fit in 0
        /// characters.
        const ERROR_INSUFFICIENT_BUFFER: i32 = 122;
        type GetCurrentPackageFullName = unsafe extern "system" fn(length: *mut u32, name: *mut u16) -> i32;
        let Some(function) = get_proc_address(get_module_handle(Some("kernel32.dll")), c"GetCurrentPackageFullName") else {
            return false;
        };
        // SAFETY: the export of `kernel32.dll` has this signature.
        let function: GetCurrentPackageFullName = unsafe { std::mem::transmute(function) };
        let mut length = 0u32;
        // SAFETY: a length of 0 and no buffer: the function writes the length it needs.
        unsafe { function(&mut length, std::ptr::null_mut()) == ERROR_INSUFFICIENT_BUFFER }
    }

    impl IBadgeNotificationManagerImpl for Win32BadgeNotificationManager {
        fn is_supported(&self) -> bool {
            !has_package_identity() || self.updater().is_some()
        }

        fn set_count(&self, count: u32) {
            match self.updater() {
                Some(updater) => Self::update(&updater, &count.to_string()),
                None => self.set_overlay(Some(&overlay_text(count)), &count.to_string()),
            }
        }

        fn set_glyph(&self, glyph: BadgeNotificationGlyph) {
            match self.updater() {
                Some(updater) => Self::update(&updater, glyph.badge_value()),
                None => self.set_overlay(Some(overlay_glyph_text(glyph)), glyph.name()),
            }
        }

        fn clear(&self) {
            match self.updater() {
                Some(updater) => {
                    let _ = updater.clear();
                }
                None => self.set_overlay(None, ""),
            }
        }
    }

    impl Drop for Win32BadgeNotificationManager {
        fn drop(&mut self) {
            // The windows keep a copy of the icon.
            let icon = self.overlay_icon.take();
            if icon != 0 {
                TaskBarList::set_badge(None, 0);
                destroy_icon(icon);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// Against the system: a test process has no package identity, so the badge is the overlay
        /// icon of the taskbar buttons, of which a process without a window has none.
        #[test]
        fn a_process_without_a_package_has_the_overlay_icon() {
            let manager = Win32BadgeNotificationManager::new();
            assert!(!has_package_identity());
            assert!(manager.updater().is_none());
            assert!(manager.is_supported());
            manager.set_count(3);
            assert_ne!(manager.overlay_icon.get(), 0);
            manager.set_glyph(BadgeNotificationGlyph::Alert);
            assert_ne!(manager.overlay_icon.get(), 0);
            manager.clear();
            assert_eq!(manager.overlay_icon.get(), 0);
        }

        /// Against the system: GDI draws the badge with its text.
        #[test]
        fn the_drawing_has_the_badge_and_the_text() {
            let pixels = overlay_pixels(&draw_overlay("8", 16).unwrap(), 16);
            let pixel = |x: usize, y: usize| &pixels[(y * 16 + x) * 4..][..4];
            // Outside of the badge, and on it beside the text.
            assert_eq!(pixel(0, 0)[3], 0);
            assert_eq!(pixel(1, 8), [0x1c, 0x2b, 0xc4, 255]);
            // Some of the text is white.
            assert!(pixels.chunks_exact(4).any(|pixel| pixel[3] == 255 && pixel[0] > 200));
            let plain = overlay_pixels(&draw_overlay("", 16).unwrap(), 16);
            assert!(plain.chunks_exact(4).all(|pixel| pixel[..3] == [0x1c, 0x2b, 0xc4]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_payload_is_the_xml_of_a_badge() {
        assert_eq!(badge_payload("5"), "<badge value=\"5\"/>");
        assert_eq!(
            badge_payload(BadgeNotificationGlyph::NewMessage.badge_value()),
            "<badge value=\"newMessage\"/>"
        );
    }

    #[test]
    fn the_overlay_icon_shows_the_count_and_marks_what_warns() {
        assert_eq!(overlay_text(1), "1");
        assert_eq!(overlay_text(99), "99");
        assert_eq!(overlay_text(100), "99+");
        assert_eq!(overlay_glyph_text(BadgeNotificationGlyph::Error), "!");
        assert_eq!(overlay_glyph_text(BadgeNotificationGlyph::NewMessage), "");
    }

    #[test]
    fn the_pixels_are_the_mean_of_the_drawing() {
        // One pixel: a quarter outside of the badge, a quarter text, the rest the badge.
        let mut drawing = Vec::new();
        for index in 0..OVERLAY_SCALE * OVERLAY_SCALE {
            drawing.extend_from_slice(match index % 4 {
                0 => &[0, 0, 0, 0],
                1 => &[255, 255, 255, 0],
                _ => &[255, 0, 0, 0],
            });
        }
        let pixels = overlay_pixels(&drawing, 1);
        assert_eq!(pixels[3], 191);
        // A third of what is not transparent is white.
        assert_eq!(pixels[..3], [0x68, 0x72, 0xd8]);
        // Nothing of the drawing is transparent.
        assert_eq!(overlay_pixels(&vec![0; OVERLAY_SCALE * OVERLAY_SCALE * 4], 1)[3], 0);
    }
}
