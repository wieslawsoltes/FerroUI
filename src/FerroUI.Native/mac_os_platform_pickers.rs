//! The color and font panels of macOS as the color and font pickers of the framework (#1855,
//! docs/porting/native-os-integration.md, section 3.7): the shared `NSColorPanel` and the font
//! panel of `NSFontManager`, through the native top level (`IFrnPickerPanels`,
//! FrnPickerPanels.mm). They are an option: `is_default` is `false`, so the controls keep their
//! drawn flyouts unless `PlatformPicker.UseSystemPicker` is `True`, and an application can ask for
//! the font panel itself. A panel changes its value live and stays open beside the window; the
//! picker gets the last value when the user closes it. macOS has no date, time or item picker
//! apart from the controls the theme draws.

use crate::frn_string::to_c_string;
use crate::interop::*;
use ferroui_graphics_contracts::Color;
use ferroui_windowing_contracts::platform::{ColorPickRequest, FontPickRequest, IPlatformPickerImpl, PickedFont, PlatformPickerKind};
use ferroui_microcom::ComPtr;
use std::cell::{Cell, RefCell};
use std::ffi::CStr;
use std::rc::{Rc, Weak};

/// The `completed` of the open picker.
enum Pending {
    Color(Box<dyn FnOnce(Option<Color>)>),
    Font(Box<dyn FnOnce(Option<PickedFont>)>),
}

impl Pending {
    fn dismiss(self) {
        match self {
            Pending::Color(completed) => completed(None),
            Pending::Font(completed) => completed(None),
        }
    }
}

/// What the pickers ask of the native top level.
pub(crate) trait INativePickerPanels {
    fn show_color(&self, argb: u32, shows_alpha: bool, generation: u64) -> bool;
    fn show_font(&self, family_name: Option<&str>, size: f64, generation: u64) -> bool;
    /// Closes the panel without its event.
    fn close(&self);
}

/// The value a font panel closed with: the family and size of the last font, when one was
/// picked.
pub(crate) fn picked_font(changed: bool, family_name: Option<String>, size: f64) -> Option<PickedFont> {
    let family_name = family_name.filter(|name| changed && !name.is_empty())?;
    Some(PickedFont { family_name, size: (size.is_finite() && size > 0.0).then_some(size) })
}

/// The color and font pickers of a macOS top level.
pub(crate) struct MacPlatformPickers {
    native: Box<dyn INativePickerPanels>,
    pending: RefCell<Option<Pending>>,
    /// The number of the last picker shown: the events of an older one are dropped.
    generation: Cell<u64>,
}

impl MacPlatformPickers {
    pub(crate) fn new(native: impl FnOnce(Weak<MacPlatformPickers>) -> Box<dyn INativePickerPanels>) -> Rc<Self> {
        Rc::new_cyclic(|weak| Self {
            native: native(weak.clone()),
            pending: RefCell::new(None),
            generation: Cell::new(0),
        })
    }

    /// The pickers over the native panels of a top level.
    pub(crate) fn for_native(native: ComPtr<IFrnPickerPanels>) -> Rc<Self> {
        Self::new(|pickers| Box::new(NativePickerPanels { native, pickers }))
    }

    /// Starts the picker of a new generation: an open one is dismissed first.
    fn begin(&self) -> u64 {
        let previous = self.pending.borrow_mut().take();
        if let Some(previous) = previous {
            self.native.close();
            previous.dismiss();
        }
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        generation
    }

    /// The pending picker of `generation`, taken.
    fn take(&self, generation: u64) -> Option<Pending> {
        if generation != self.generation.get() {
            return None;
        }
        self.pending.borrow_mut().take()
    }

    /// The color panel of `generation` closed.
    pub(crate) fn color_panel_closed(&self, generation: u64, changed: bool, argb: u32) {
        match self.take(generation) {
            Some(Pending::Color(completed)) => completed(changed.then(|| Color::from_uint32(argb))),
            Some(other) => other.dismiss(),
            None => {}
        }
    }

    /// The font panel of `generation` closed.
    pub(crate) fn font_panel_closed(&self, generation: u64, changed: bool, family_name: Option<String>, size: f64) {
        match self.take(generation) {
            Some(Pending::Font(completed)) => completed(picked_font(changed, family_name, size)),
            Some(other) => other.dismiss(),
            None => {}
        }
    }
}

impl IPlatformPickerImpl for MacPlatformPickers {
    fn is_supported(&self, kind: PlatformPickerKind) -> bool {
        matches!(kind, PlatformPickerKind::Color | PlatformPickerKind::Font)
    }

    /// The panels are an option on macOS: the theme draws pickers that look as the system's.
    fn is_default(&self, _kind: PlatformPickerKind) -> bool {
        false
    }

    fn pick_color(&self, request: ColorPickRequest) -> bool {
        let generation = self.begin();
        if !self.native.show_color(request.color.to_uint32(), request.is_alpha_enabled, generation) {
            return false;
        }
        *self.pending.borrow_mut() = Some(Pending::Color(request.completed));
        true
    }

    fn pick_font(&self, request: FontPickRequest) -> bool {
        let generation = self.begin();
        let size = request.size.filter(|size| size.is_finite() && *size > 0.0).unwrap_or(0.0);
        if !self.native.show_font(request.family_name.as_deref(), size, generation) {
            return false;
        }
        *self.pending.borrow_mut() = Some(Pending::Font(request.completed));
        true
    }

    fn dismiss(&self) {
        let pending = self.pending.borrow_mut().take();
        if let Some(pending) = pending {
            self.generation.set(self.generation.get() + 1);
            self.native.close();
            pending.dismiss();
        }
    }

    fn is_open(&self) -> bool {
        self.pending.borrow().is_some()
    }
}

/// The native panels of a top level (`IFrnPickerPanels`).
struct NativePickerPanels {
    native: ComPtr<IFrnPickerPanels>,
    pickers: Weak<MacPlatformPickers>,
}

impl NativePickerPanels {
    fn events(&self, generation: u64) -> ComPtr<IFrnPickerPanelEvents> {
        IFrnPickerPanelEvents::from_impl(PickerPanelEvents { pickers: self.pickers.clone(), generation })
    }
}

impl INativePickerPanels for NativePickerPanels {
    fn show_color(&self, argb: u32, shows_alpha: bool, generation: u64) -> bool {
        self.native.show_color_panel(argb, shows_alpha, Some(&self.events(generation))).is_ok()
    }

    fn show_font(&self, family_name: Option<&str>, size: f64, generation: u64) -> bool {
        let family_name = family_name.map(to_c_string);
        self.native.show_font_panel(family_name.as_deref(), size, Some(&self.events(generation))).is_ok()
    }

    fn close(&self) {
        self.native.close_picker_panel();
    }
}

/// Receives the close of one panel.
struct PickerPanelEvents {
    pickers: Weak<MacPlatformPickers>,
    generation: u64,
}

impl IFrnPickerPanelEventsImpl for PickerPanelEvents {
    fn color_panel_closed(&self, changed: bool, argb: u32) {
        crate::callback_base::guard((), || {
            if let Some(pickers) = self.pickers.upgrade() {
                pickers.color_panel_closed(self.generation, changed, argb);
            }
        })
    }

    fn font_panel_closed(&self, changed: bool, family_name: Option<&CStr>, size: f64) {
        crate::callback_base::guard((), || {
            if let Some(pickers) = self.pickers.upgrade() {
                let family_name = family_name.map(|name| name.to_string_lossy().into_owned());
                pickers.font_panel_closed(self.generation, changed, family_name, size);
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_geometry::Rect;

    type Log = Rc<RefCell<Vec<String>>>;

    struct Native(Log, bool);

    impl INativePickerPanels for Native {
        fn show_color(&self, argb: u32, shows_alpha: bool, generation: u64) -> bool {
            self.0.borrow_mut().push(format!("color {argb:08X} alpha={shows_alpha} #{generation}"));
            self.1
        }
        fn show_font(&self, family_name: Option<&str>, size: f64, generation: u64) -> bool {
            self.0.borrow_mut().push(format!("font {family_name:?} {size} #{generation}"));
            self.1
        }
        fn close(&self) {
            self.0.borrow_mut().push("close".into());
        }
    }

    fn pickers(log: &Log, shows: bool) -> Rc<MacPlatformPickers> {
        let log = log.clone();
        MacPlatformPickers::new(move |_| Box::new(Native(log, shows)))
    }

    fn color_request(log: &Log, color: u32) -> ColorPickRequest {
        let log = log.clone();
        ColorPickRequest {
            anchor: Rect::default(),
            color: Color::from_uint32(color),
            is_alpha_enabled: true,
            completed: Box::new(move |color| log.borrow_mut().push(format!("picked {:?}", color.map(|c| c.to_uint32())))),
        }
    }

    fn font_request(log: &Log, family: Option<&str>, size: Option<f64>) -> FontPickRequest {
        let log = log.clone();
        FontPickRequest {
            anchor: Rect::default(),
            family_name: family.map(str::to_owned),
            size,
            completed: Box::new(move |font| log.borrow_mut().push(format!("font picked {font:?}"))),
        }
    }

    #[test]
    fn the_panels_are_the_color_and_font_pickers_and_an_option() {
        let log = Log::default();
        let target = pickers(&log, true);
        for kind in [PlatformPickerKind::Color, PlatformPickerKind::Font] {
            assert!(target.is_supported(kind));
            assert!(!target.is_default(kind));
        }
        for kind in [PlatformPickerKind::Date, PlatformPickerKind::Time, PlatformPickerKind::Item] {
            assert!(!target.is_supported(kind));
        }
    }

    #[test]
    fn the_color_panel_reports_the_last_color_when_it_closes() {
        let log = Log::default();
        let target = pickers(&log, true);
        assert!(target.pick_color(color_request(&log, 0xFF336699)));
        assert!(target.is_open());
        target.color_panel_closed(1, true, 0x80FF0000);
        assert!(!target.is_open());
        // Closed without a change: dismissed.
        assert!(target.pick_color(color_request(&log, 0xFF000000)));
        target.color_panel_closed(2, false, 0xFF000000);
        // A late event of an old panel.
        target.color_panel_closed(1, true, 0xFF00FF00);
        assert_eq!(
            *log.borrow(),
            ["color FF336699 alpha=true #1", "picked Some(2164195328)", "color FF000000 alpha=true #2", "picked None"]
        );
    }

    #[test]
    fn the_font_panel_reports_the_family_and_size() {
        let log = Log::default();
        let target = pickers(&log, true);
        assert!(target.pick_font(font_request(&log, Some("Helvetica"), Some(13.0))));
        target.font_panel_closed(1, true, Some("Menlo".into()), 15.0);
        // No size given: the panel starts at the system size.
        assert!(target.pick_font(font_request(&log, None, None)));
        target.font_panel_closed(2, false, Some("Helvetica".into()), 13.0);
        assert_eq!(
            *log.borrow(),
            [
                "font Some(\"Helvetica\") 13 #1",
                "font picked Some(PickedFont { family_name: \"Menlo\", size: Some(15.0) })",
                "font None 0 #2",
                "font picked None",
            ]
        );
        assert_eq!(picked_font(true, Some(String::new()), 12.0), None);
        assert_eq!(picked_font(true, Some("A".into()), f64::NAN), Some(PickedFont { family_name: "A".into(), size: None }));
    }

    #[test]
    fn a_new_picker_or_a_dismiss_dismisses_the_open_one_once() {
        let log = Log::default();
        let target = pickers(&log, true);
        assert!(target.pick_color(color_request(&log, 0xFF000000)));
        assert!(target.pick_font(font_request(&log, Some("Menlo"), Some(12.0))));
        target.dismiss();
        target.dismiss();
        // The panels' late events change nothing.
        target.color_panel_closed(1, true, 0xFFFFFFFF);
        target.font_panel_closed(2, true, Some("Menlo".into()), 12.0);
        assert!(!target.is_open());
        assert_eq!(
            *log.borrow(),
            [
                "color FF000000 alpha=true #1",
                "close",
                "picked None",
                "font Some(\"Menlo\") 12 #2",
                "close",
                "font picked None",
            ]
        );

        // A panel that cannot show leaves the drawn picker to the control.
        let refused = pickers(&log, false);
        assert!(!refused.pick_color(color_request(&log, 0xFF000000)));
        assert!(!refused.is_open());
    }
}
