//! The platform settings: the colour scheme, the contrast preference and
//! the tint colour of the system, the preferred language of the user, and
//! the text size and display accessibility settings (Dynamic Type, bold
//! text, increase contrast, reduce motion, reduce transparency; #1831).
//!
//! The settings ask the system through [`ISystemSettings`], which the
//! tests replace with fixed values; on iOS the answers come from the
//! current trait collection, the preferred tint, the locale, the preferred
//! content size category with `UIFontMetrics`, and the accessibility
//! functions of UIKit.

use ferroui_windowing_contracts::input::platform::PlatformHotkeyConfiguration;
use ferroui_windowing_contracts::input::PointerType;
use ferroui_rendering_contracts::media::Color;
use ferroui_windowing_contracts::platform::{
    ColorContrastPreference, DefaultPlatformSettings, IPlatformAccessibilitySettings, IPlatformSettings,
    PlatformAccessibilityValues, PlatformColorValues, PlatformContrast,
    PlatformThemeVariant,
};
use ferroui_platform_core::IDisposable;
use ferroui_geometry::Size;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// What the system says of its colours.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SystemColors {
    /// Whether the user interface style of the current traits is dark.
    pub is_dark: bool,
    /// Whether the accessibility contrast of the current traits is high.
    pub is_high_contrast: bool,
    /// The preferred tint colour, as red, green, blue and alpha between 0
    /// and 1, when the system has one.
    pub tint_color: Option<[f64; 4]>,
}

/// What the system says of the display accessibility settings
/// (`UIAccessibility`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SystemAccessibility {
    /// Bold text (`UIAccessibilityIsBoldTextEnabled`).
    pub bold_text: bool,
    /// Increase contrast (`UIAccessibilityDarkerSystemColorsEnabled`).
    pub darker_system_colors: bool,
    /// Reduce motion (`UIAccessibilityIsReduceMotionEnabled`).
    pub reduce_motion: bool,
    /// Reduce transparency (`UIAccessibilityIsReduceTransparencyEnabled`).
    pub reduce_transparency: bool,
}

/// What the settings ask the system.
pub trait ISystemSettings {
    /// The colours of the current traits.
    fn colors(&self) -> SystemColors;

    /// The preferred languages of the user, the most preferred first.
    fn preferred_languages(&self) -> Vec<String>;

    /// The text styles of the system at the preferred content size category
    /// of the user: for each style, its size at the default category
    /// (`UIContentSizeCategoryLarge`) and the size it has at the user's
    /// (`UIFontMetrics`). Empty at the default category, where text keeps
    /// its size. The default answers empty.
    fn text_style_sizes(&self) -> Vec<(f64, f64)> {
        Vec::new()
    }

    /// The display accessibility settings. The default answers none on.
    fn accessibility(&self) -> SystemAccessibility {
        SystemAccessibility::default()
    }
}

/// The default size of the body text style of iOS (at
/// `UIContentSizeCategoryLarge`): the text scale factor is the scale of
/// this size.
pub const BODY_TEXT_SIZE: f64 = 17.0;

/// The text scale of a content size category: the sizes of the text styles
/// of the system at the default category and at the user's, joined by
/// straight lines. A size between two styles is scaled between theirs, a
/// size below the smallest or above the largest style in the proportion of
/// that style, so small text grows as the caption and footnote styles do
/// and large text as the title styles do (at the largest accessibility
/// size, the body style grows about three times, the large title less than
/// twice).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextScaleCurve {
    /// The default size and the scaled size of each style, by default
    /// size; at most one style per default size.
    points: Vec<(f64, f64)>,
}

impl TextScaleCurve {
    /// The curve through the sizes of the text styles. Sizes that are not
    /// finite and positive are left out; of two styles of one default
    /// size, the first is kept. No sizes is the identity.
    pub fn new(sizes: impl IntoIterator<Item = (f64, f64)>) -> Self {
        let mut points: Vec<(f64, f64)> = Vec::new();
        for (size, scaled) in sizes {
            let valid = |value: f64| value.is_finite() && value > 0.0;
            if valid(size) && valid(scaled) && !points.iter().any(|(existing, _)| *existing == size) {
                points.push((size, scaled));
            }
        }
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self { points }
    }

    /// Whether the curve leaves every size as it is.
    pub fn is_identity(&self) -> bool {
        self.points.iter().all(|(size, scaled)| (scaled - size).abs() < 1e-9)
    }

    /// The size text of `font_size` is drawn with.
    pub fn scale(&self, font_size: f64) -> f64 {
        let (Some(&first), Some(&last)) = (self.points.first(), self.points.last()) else {
            return font_size;
        };
        if font_size <= first.0 {
            return font_size * first.1 / first.0;
        }
        if font_size >= last.0 {
            return font_size * last.1 / last.0;
        }
        for pair in self.points.windows(2) {
            let ((size0, scaled0), (size1, scaled1)) = (pair[0], pair[1]);
            if font_size <= size1 {
                return scaled0 + (scaled1 - scaled0) * (font_size - size0) / (size1 - size0);
            }
        }
        font_size
    }

    /// The text scale factor: the scale of the body style, 1 at the
    /// default category.
    pub fn factor(&self) -> f64 {
        if self.is_identity() {
            return 1.0;
        }
        self.scale(BODY_TEXT_SIZE) / BODY_TEXT_SIZE
    }
}

/// The colour values of the framework for the colours of the system.
pub fn color_values(colors: SystemColors) -> PlatformColorValues {
    let theme_variant = if colors.is_dark { PlatformThemeVariant::Dark } else { PlatformThemeVariant::Light };

    let contrast_preference =
        if colors.is_high_contrast { ColorContrastPreference::High } else { ColorContrastPreference::NoPreference };

    let values = PlatformColorValues::new().with_theme_variant(theme_variant).with_contrast_preference(contrast_preference);

    if let Some([red, green, blue, alpha]) = colors.tint_color {
        if red != 0.0 && green != 0.0 && blue != 0.0 && alpha != 0.0 {
            return values.with_accent_color1(Color::from_argb(
                (alpha * 255.0) as u8,
                (red * 255.0) as u8,
                (green * 255.0) as u8,
                (blue * 255.0) as u8,
            ));
        }
    }

    values
}

// TODO: ideally should be created per view/activity.
/// The platform settings of iOS.
pub struct PlatformSettings {
    base: DefaultPlatformSettings,
    color_values: Cell<Option<PlatformColorValues>>,
    last_language: RefCell<Option<String>>,
    /// The text scale of the content size category, read when it is first
    /// asked for and again when the category changes.
    text_scale: RefCell<Option<TextScaleCurve>>,
    /// The bold text setting the text was last scaled with.
    last_bold_text: Cell<Option<bool>>,
    system: Box<dyn ISystemSettings>,
}

impl PlatformSettings {
    /// Creates the settings over what answers for the system.
    pub fn with_system(system: Box<dyn ISystemSettings>) -> Rc<Self> {
        Rc::new(Self {
            base: DefaultPlatformSettings::new(),
            color_values: Cell::new(None),
            last_language: RefCell::new(None),
            text_scale: RefCell::new(None),
            last_bold_text: Cell::new(None),
            system,
        })
    }

    /// The text scale of the current content size category.
    fn text_scale_curve(&self) -> std::cell::Ref<'_, TextScaleCurve> {
        if self.text_scale.borrow().is_none() {
            let curve = TextScaleCurve::new(self.system.text_style_sizes());
            *self.text_scale.borrow_mut() = Some(curve);
        }
        static IDENTITY: TextScaleCurve = TextScaleCurve { points: Vec::new() };
        std::cell::Ref::map(self.text_scale.borrow(), |curve| curve.as_ref().unwrap_or(&IDENTITY))
    }

    /// The preferred content size category changed
    /// (`UIContentSizeCategoryDidChangeNotification`): the text scale is
    /// read again, and [`IPlatformSettings::accessibility_settings_changed`]
    /// is raised when it changed.
    pub fn content_size_category_did_change(&self) {
        let curve = TextScaleCurve::new(self.system.text_style_sizes());
        let changed = match self.text_scale.borrow_mut().replace(curve.clone()) {
            Some(old) => old != curve,
            // Not read before: the text was laid out at the normal size.
            None => !curve.is_identity(),
        };
        if changed {
            self.base.on_accessibility_settings_changed();
        }
    }

    /// The bold text setting changed
    /// (`UIAccessibilityBoldTextStatusDidChangeNotification`): raises
    /// [`IPlatformSettings::accessibility_settings_changed`] when it changed.
    pub fn bold_text_status_did_change(&self) {
        let bold_text = self.system.accessibility().bold_text;
        if self.last_bold_text.replace(Some(bold_text)) != Some(bold_text) {
            self.base.on_accessibility_settings_changed();
        }
    }

    /// Increase contrast, reduce motion or reduce transparency changed:
    /// raises [`IPlatformSettings::accessibility_settings_changed`].
    pub fn accessibility_status_did_change(&self) {
        self.base.on_accessibility_settings_changed();
    }

    fn get_uncached_color_values(&self) -> PlatformColorValues {
        color_values(self.system.colors())
    }

    /// The traits of a view or its tint colour changed.
    pub fn trait_collection_did_change(&self) {
        let old_color_values = self.color_values.get();
        let color_values = self.get_uncached_color_values();

        if old_color_values != Some(color_values) {
            self.color_values.set(Some(color_values));
            self.base.on_color_values_changed(color_values);
        }
    }

    fn query_preferred_application_language(&self) -> String {
        match self.system.preferred_languages().into_iter().next() {
            Some(language) if !language.is_empty() => language,
            _ => self.base.preferred_application_language(),
        }
    }

    /// The current locale of the system changed.
    pub fn on_preferred_language_changed(&self) {
        let old_language = self.last_language.borrow_mut().take();

        if old_language != Some(self.preferred_application_language()) {
            self.base.on_preferred_application_language_changed();
        }
    }
}

impl IPlatformSettings for PlatformSettings {
    fn get_tap_size(&self, type_: PointerType) -> Size {
        self.base.get_tap_size(type_)
    }

    fn get_double_tap_size(&self, type_: PointerType) -> Size {
        self.base.get_double_tap_size(type_)
    }

    fn get_double_tap_time(&self, type_: PointerType) -> Duration {
        self.base.get_double_tap_time(type_)
    }

    fn hold_wait_duration(&self) -> Duration {
        self.base.hold_wait_duration()
    }

    fn hotkey_configuration(&self) -> Rc<PlatformHotkeyConfiguration> {
        self.base.hotkey_configuration()
    }

    fn preferred_application_language(&self) -> String {
        let last_language = self.last_language.borrow().clone();
        match last_language {
            Some(language) => language,
            None => {
                let language = self.query_preferred_application_language();
                *self.last_language.borrow_mut() = Some(language.clone());
                language
            }
        }
    }

    fn get_color_values(&self) -> PlatformColorValues {
        match self.color_values.get() {
            Some(color_values) => color_values,
            None => {
                let color_values = self.get_uncached_color_values();
                self.color_values.set(Some(color_values));
                color_values
            }
        }
    }

    fn color_values_changed(&self, handler: Rc<dyn Fn(&PlatformColorValues)>) -> Rc<dyn IDisposable> {
        self.base.color_values_changed(handler)
    }

    fn preferred_application_language_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.base.preferred_application_language_changed(handler)
    }

    fn energy_saver_enabled(&self) -> bool {
        #[cfg(target_os = "ios")]
        {
            use objc2::rc::Retained;
            use objc2::runtime::AnyObject;
            use objc2::{class, msg_send};
            // SAFETY: `NSProcessInfo.processInfo.isLowPowerModeEnabled` is available on iOS 9+.
            unsafe {
                let info: Option<Retained<AnyObject>> = msg_send![class!(NSProcessInfo), processInfo];
                match info {
                    Some(info) => {
                        let enabled: bool = msg_send![&*info, isLowPowerModeEnabled];
                        enabled
                    }
                    None => false,
                }
            }
        }
        #[cfg(not(target_os = "ios"))]
        {
            self.base.energy_saver_enabled()
        }
    }

    fn energy_saver_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.base.energy_saver_changed(handler)
    }

    fn thermal_state(&self) -> ferroui_platform_core::ThermalState {
        #[cfg(target_os = "ios")]
        {
            use objc2::rc::Retained;
            use objc2::runtime::AnyObject;
            use objc2::{class, msg_send};
            // SAFETY: `NSProcessInfo.processInfo.thermalState` returns `NSProcessInfoThermalState`
            // (`0 = Nominal, 1 = Fair, 2 = Serious, 3 = Critical`) on iOS 11+.
            let raw: isize = unsafe {
                let info: Option<Retained<AnyObject>> = msg_send![class!(NSProcessInfo), processInfo];
                match info {
                    Some(info) => msg_send![&*info, thermalState],
                    None => 0,
                }
            };
            return ferroui_platform_core::ThermalState::from_u8(raw.clamp(0, 3) as u8);
        }
        #[cfg(not(target_os = "ios"))]
        {
            self.base.thermal_state()
        }
    }

    fn thermal_state_changed(
        &self,
        handler: Rc<dyn Fn(ferroui_platform_core::ThermalState)>,
    ) -> Rc<dyn IDisposable> {
        self.base.thermal_state_changed(handler)
    }

    fn animations_enabled(&self) -> bool {
        !self.system.accessibility().reduce_motion
    }

    fn transparency_enabled(&self) -> bool {
        !self.system.accessibility().reduce_transparency
    }

    fn accessibility_settings_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.base.accessibility_settings_changed(handler)
    }
}

/// The accessibility settings of iOS, registered beside the platform settings (text scaling is on
/// for every iOS application, so they are always read).
impl IPlatformAccessibilitySettings for PlatformSettings {
    /// The scale of the body style at the preferred content size category
    /// (Dynamic Type), bold text, and the contrast: iOS has no forced
    /// colours; increase contrast (the darker system colours, which is also
    /// the high accessibility contrast of the traits) asks for more contrast in
    /// the application's own colours. iOS hides scroll indicators that are not
    /// used, as the default says.
    fn get_accessibility_values(&self) -> PlatformAccessibilityValues {
        let accessibility = self.system.accessibility();
        self.last_bold_text.set(Some(accessibility.bold_text));
        let high_contrast_traits = self.get_color_values().contrast_preference() == ColorContrastPreference::High;
        PlatformAccessibilityValues {
            text_scale_factor: self.text_scale_curve().factor(),
            bold_text_enabled: accessibility.bold_text,
            contrast: if high_contrast_traits || accessibility.darker_system_colors {
                PlatformContrast::More
            } else {
                PlatformContrast::Normal
            },
            ..PlatformAccessibilityValues::DEFAULT
        }
    }

    fn text_scale(&self, font_size: f64) -> f64 {
        self.text_scale_curve().scale(font_size)
    }
}

#[cfg(target_os = "ios")]
mod uikit {
    use super::{ISystemSettings, PlatformSettings, SystemAccessibility, SystemColors};
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::MainThreadMarker;
    use objc2_core_foundation::CGFloat;
    use objc2_foundation::{
        NSCurrentLocaleDidChangeNotification, NSLocale, NSNotification, NSNotificationCenter, NSNotificationName,
        NSOperationQueue,
    };
    use objc2_ui_kit::{
        UIAccessibilityBoldTextStatusDidChangeNotification, UIAccessibilityContrast,
        UIAccessibilityDarkerSystemColorsEnabled, UIAccessibilityDarkerSystemColorsStatusDidChangeNotification,
        UIAccessibilityIsBoldTextEnabled, UIAccessibilityIsReduceMotionEnabled,
        UIAccessibilityIsReduceTransparencyEnabled, UIAccessibilityReduceMotionStatusDidChangeNotification,
        UIAccessibilityReduceTransparencyStatusDidChangeNotification, UIApplication, UIColor,
        UIConfigurationColorTransformerPreferredTint, UIContentSizeCategoryDidChangeNotification,
        UIContentSizeCategoryLarge, UIContentSizeCategoryUnspecified, UIFontMetrics, UIFontTextStyle,
        UIFontTextStyleBody, UIFontTextStyleCallout, UIFontTextStyleCaption1, UIFontTextStyleCaption2,
        UIFontTextStyleFootnote, UIFontTextStyleLargeTitle, UIFontTextStyleSubheadline, UIFontTextStyleTitle1,
        UIFontTextStyleTitle2, UIFontTextStyleTitle3, UITraitCollection, UIUserInterfaceStyle,
    };
    use std::ptr::NonNull;
    use std::rc::Rc;

    /// The text styles of iOS and their sizes at the default content size
    /// category (`UIContentSizeCategoryLarge`), as Apple's Human Interface
    /// Guidelines list them. The headline style has the size of the body
    /// style and is left out.
    fn text_styles() -> [(&'static UIFontTextStyle, f64); 10] {
        // SAFETY: the names of the text styles are constant strings of
        // UIKit.
        unsafe {
            [
                (UIFontTextStyleCaption2, 11.0),
                (UIFontTextStyleCaption1, 12.0),
                (UIFontTextStyleFootnote, 13.0),
                (UIFontTextStyleSubheadline, 15.0),
                (UIFontTextStyleCallout, 16.0),
                (UIFontTextStyleBody, super::BODY_TEXT_SIZE),
                (UIFontTextStyleTitle3, 20.0),
                (UIFontTextStyleTitle2, 22.0),
                (UIFontTextStyleTitle1, 28.0),
                (UIFontTextStyleLargeTitle, 34.0),
            ]
        }
    }

    /// The settings of the system, read from UIKit and Foundation.
    struct SystemSettings;

    impl ISystemSettings for SystemSettings {
        fn colors(&self) -> SystemColors {
            // SAFETY: the current trait collection is a property of the
            // thread that asks; the settings are an object of the main
            // thread (they are not `Send`), where UIKit sets it.
            let (style, contrast) = unsafe {
                let traits = UITraitCollection::currentTraitCollection();
                (traits.userInterfaceStyle(), traits.accessibilityContrast())
            };

            let clear = UIColor::clearColor();
            // SAFETY: the transformer is a constant block of UIKit (iOS 14
            // and later, the minimum of the port) that takes a colour and
            // returns one that it does not hand over the ownership of, so
            // the result is retained here.
            let tint_color: Option<Retained<UIColor>> = unsafe {
                UIConfigurationColorTransformerPreferredTint
                    .as_ref()
                    .and_then(|transformer| Retained::retain(transformer.call((NonNull::from(&*clear),)).as_ptr()))
            };

            let tint_color = tint_color.map(|tint_color| {
                let (mut red, mut green, mut blue, mut alpha): (CGFloat, CGFloat, CGFloat, CGFloat) =
                    (0.0, 0.0, 0.0, 0.0);
                // SAFETY: the four pointers are to variables of this
                // function, which live for the call.
                unsafe {
                    tint_color.getRed_green_blue_alpha(&mut red, &mut green, &mut blue, &mut alpha);
                }
                [red, green, blue, alpha]
            });

            SystemColors {
                is_dark: style == UIUserInterfaceStyle::Dark,
                is_high_contrast: contrast == UIAccessibilityContrast::High,
                tint_color,
            }
        }

        fn preferred_languages(&self) -> Vec<String> {
            NSLocale::preferredLanguages().iter().map(|language| language.to_string()).collect()
        }

        fn text_style_sizes(&self) -> Vec<(f64, f64)> {
            // The category of the application, which the settings of the
            // system and of the application (iOS 15 and later) set; the
            // settings belong to the main thread.
            let Some(mtm) = MainThreadMarker::new() else {
                return Vec::new();
            };
            let category = UIApplication::sharedApplication(mtm).preferredContentSizeCategory();
            // SAFETY: the names of the categories are constant strings of
            // UIKit.
            let is_default = unsafe {
                category.isEqualToString(UIContentSizeCategoryLarge)
                    || category.isEqualToString(UIContentSizeCategoryUnspecified)
            };
            if is_default {
                return Vec::new();
            }
            let traits = UITraitCollection::traitCollectionWithPreferredContentSizeCategory(&category);
            text_styles()
                .into_iter()
                .map(|(style, size)| {
                    let metrics = UIFontMetrics::metricsForTextStyle(style);
                    (size, metrics.scaledValueForValue_compatibleWithTraitCollection(size, Some(&traits)))
                })
                .collect()
        }

        fn accessibility(&self) -> SystemAccessibility {
            SystemAccessibility {
                bold_text: UIAccessibilityIsBoldTextEnabled(),
                darker_system_colors: UIAccessibilityDarkerSystemColorsEnabled(),
                reduce_motion: UIAccessibilityIsReduceMotionEnabled(),
                reduce_transparency: UIAccessibilityIsReduceTransparencyEnabled(),
            }
        }
    }

    /// Calls `changed` on the settings, on the main queue, each time the
    /// notification `name` is posted, for as long as the process lives (the
    /// settings do).
    fn observe(name: &NSNotificationName, settings: &Rc<PlatformSettings>, changed: fn(&PlatformSettings)) {
        let weak = Rc::downgrade(settings);
        let block = RcBlock::new(move |_notification: NonNull<NSNotification>| {
            if let Some(settings) = weak.upgrade() {
                changed(&settings);
            }
        });
        // SAFETY: the block takes the one argument of a notification block
        // and is run on the main queue, which is the thread the settings
        // belong to, whichever thread posts the notification.
        let observer = unsafe {
            NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                Some(name),
                None,
                Some(&NSOperationQueue::mainQueue()),
                &block,
            )
        };
        // The settings live as long as the process, and so does the
        // subscription.
        std::mem::forget(observer);
    }

    impl PlatformSettings {
        /// Creates the settings of the system and observes the changes of
        /// its locale, of the content size category and of the display
        /// accessibility settings.
        pub fn new() -> Rc<Self> {
            let this = Self::with_system(Box::new(SystemSettings));

            // SAFETY: the names are constant strings of UIKit.
            unsafe {
                observe(UIContentSizeCategoryDidChangeNotification, &this, Self::content_size_category_did_change);
                observe(UIAccessibilityBoldTextStatusDidChangeNotification, &this, Self::bold_text_status_did_change);
                for name in [
                    UIAccessibilityDarkerSystemColorsStatusDidChangeNotification,
                    UIAccessibilityReduceMotionStatusDidChangeNotification,
                    UIAccessibilityReduceTransparencyStatusDidChangeNotification,
                ] {
                    observe(name, &this, Self::accessibility_status_did_change);
                }
            }

            let weak = Rc::downgrade(&this);
            let block = RcBlock::new(move |_notification: NonNull<NSNotification>| {
                if let Some(this) = weak.upgrade() {
                    this.on_preferred_language_changed();
                }
            });
            // SAFETY: the name is a constant of Foundation. The block
            // takes the one argument of a notification block and is run
            // on the main queue, which is the thread the settings belong
            // to, whichever thread posts the notification.
            let observer = unsafe {
                NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(
                    Some(NSCurrentLocaleDidChangeNotification),
                    None,
                    Some(&NSOperationQueue::mainQueue()),
                    &block,
                )
            };
            // The settings live as long as the process, and so does the
            // subscription (the reference does not remove it either).
            std::mem::forget(observer);

            this
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests of this file.
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct FakeSystemState {
        colors: Cell<SystemColors>,
        languages: RefCell<Vec<String>>,
        color_queries: Cell<u32>,
        language_queries: Cell<u32>,
        text_sizes: RefCell<Vec<(f64, f64)>>,
        text_size_queries: Cell<u32>,
        accessibility: Cell<SystemAccessibility>,
    }

    struct FakeSystem(Rc<FakeSystemState>);

    impl ISystemSettings for FakeSystem {
        fn colors(&self) -> SystemColors {
            self.0.color_queries.set(self.0.color_queries.get() + 1);
            self.0.colors.get()
        }

        fn preferred_languages(&self) -> Vec<String> {
            self.0.language_queries.set(self.0.language_queries.get() + 1);
            self.0.languages.borrow().clone()
        }

        fn text_style_sizes(&self) -> Vec<(f64, f64)> {
            self.0.text_size_queries.set(self.0.text_size_queries.get() + 1);
            self.0.text_sizes.borrow().clone()
        }

        fn accessibility(&self) -> SystemAccessibility {
            self.0.accessibility.get()
        }
    }

    /// The sizes of the text styles at the largest accessibility size of
    /// iOS (`UIContentSizeCategoryAccessibilityExtraExtraExtraLarge`).
    fn largest_accessibility_sizes() -> Vec<(f64, f64)> {
        vec![
            (11.0, 40.0),
            (12.0, 43.0),
            (13.0, 44.0),
            (15.0, 49.0),
            (16.0, 51.0),
            (17.0, 53.0),
            (20.0, 55.0),
            (22.0, 56.0),
            (28.0, 58.0),
            (34.0, 60.0),
        ]
    }

    /// The contrast as the accessibility settings answer it.
    fn contrast(settings: &PlatformSettings) -> PlatformContrast {
        (settings as &dyn IPlatformAccessibilitySettings).contrast()
    }

    fn counter() -> (Rc<Cell<u32>>, Rc<dyn Fn()>) {
        let count = Rc::new(Cell::new(0));
        let sink = count.clone();
        (count, Rc::new(move || sink.set(sink.get() + 1)))
    }

    #[test]
    fn at_the_default_category_text_keeps_its_size() {
        let (settings, _state) = settings();
        assert_eq!(1.0, settings.get_accessibility_values().text_scale_factor);
        assert_eq!(14.0, settings.text_scale(14.0));
        assert!(TextScaleCurve::new([(17.0, 17.0), (34.0, 34.0)]).is_identity());
        assert_eq!(1.0, TextScaleCurve::new([(17.0, 17.0), (34.0, 34.0)]).factor());
    }

    #[test]
    fn the_factor_is_the_scale_of_the_body_style() {
        let (settings, state) = settings();
        *state.text_sizes.borrow_mut() = largest_accessibility_sizes();
        assert_eq!(53.0 / 17.0, settings.get_accessibility_values().text_scale_factor);
        // The text scale is read once, until the category changes.
        settings.text_scale(14.0);
        assert_eq!(1, state.text_size_queries.get());
    }

    #[test]
    fn each_text_style_scales_on_its_own_and_sizes_between_them_in_between() {
        let curve = TextScaleCurve::new(largest_accessibility_sizes());
        assert_eq!(53.0, curve.scale(17.0));
        assert_eq!(60.0, curve.scale(34.0));
        assert_eq!(43.0, curve.scale(12.0));
        // Between the footnote (13) and the subheadline (15).
        assert!((curve.scale(14.0) - 46.5).abs() < 1e-9);
        // Below the smallest and above the largest style, in their proportion.
        assert!((curve.scale(5.5) - 20.0).abs() < 1e-9);
        assert!((curve.scale(68.0) - 120.0).abs() < 1e-9);
        // Larger text is never drawn smaller.
        let mut previous = 0.0;
        for tenth in 10..800 {
            let scaled = curve.scale(f64::from(tenth) / 10.0);
            assert!(scaled >= previous, "{tenth}");
            previous = scaled;
        }
    }

    #[test]
    fn the_curve_leaves_out_invalid_and_repeated_sizes() {
        let curve = TextScaleCurve::new([(34.0, 60.0), (17.0, 53.0), (17.0, 99.0), (0.0, 1.0), (f64::NAN, 3.0)]);
        assert_eq!(53.0, curve.scale(17.0));
        assert_eq!(60.0, curve.scale(34.0));
        assert_eq!(9.0, TextScaleCurve::default().scale(9.0));
    }

    #[test]
    fn a_change_of_the_category_is_raised_when_the_text_scale_changed() {
        let (settings, state) = settings();
        let (raised, handler) = counter();
        let _subscription = settings.accessibility_settings_changed(handler);
        assert_eq!(1.0, settings.get_accessibility_values().text_scale_factor);

        settings.content_size_category_did_change();
        assert_eq!(0, raised.get());

        *state.text_sizes.borrow_mut() = largest_accessibility_sizes();
        settings.content_size_category_did_change();
        assert_eq!(1, raised.get());
        assert_eq!(53.0 / 17.0, settings.get_accessibility_values().text_scale_factor);
        assert_eq!(53.0, settings.text_scale(17.0));
    }

    #[test]
    fn bold_text_is_read_and_its_change_raises_the_accessibility_settings_change() {
        let (settings, state) = settings();
        let (raised, handler) = counter();
        let _subscription = settings.accessibility_settings_changed(handler);
        assert!(!settings.get_accessibility_values().bold_text_enabled);

        settings.bold_text_status_did_change();
        assert_eq!(0, raised.get());

        state.accessibility.set(SystemAccessibility { bold_text: true, ..SystemAccessibility::default() });
        settings.bold_text_status_did_change();
        assert_eq!(1, raised.get());
        assert!(settings.get_accessibility_values().bold_text_enabled);
        settings.bold_text_status_did_change();
        assert_eq!(1, raised.get());
    }

    #[test]
    fn reduce_motion_and_transparency_turn_off_animations_and_materials() {
        let (settings, state) = settings();
        let (raised, handler) = counter();
        let _subscription = settings.accessibility_settings_changed(handler);
        assert!(settings.animations_enabled());
        assert!(settings.transparency_enabled());

        state.accessibility.set(SystemAccessibility {
            reduce_motion: true,
            reduce_transparency: true,
            ..SystemAccessibility::default()
        });
        settings.accessibility_status_did_change();
        assert_eq!(1, raised.get());
        assert!(!settings.animations_enabled());
        assert!(!settings.transparency_enabled());
    }

    #[test]
    fn increase_contrast_asks_for_more_contrast_not_forced_colours() {
        let (settings, state) = settings();
        assert_eq!(PlatformContrast::Normal, contrast(&settings));

        state.accessibility.set(SystemAccessibility { darker_system_colors: true, ..SystemAccessibility::default() });
        assert_eq!(PlatformContrast::More, contrast(&settings));

        // The high accessibility contrast of the traits is the same setting.
        state.accessibility.set(SystemAccessibility::default());
        state.colors.set(SystemColors { is_high_contrast: true, ..SystemColors::default() });
        settings.trait_collection_did_change();
        assert_eq!(PlatformContrast::More, contrast(&settings));
    }

    fn settings() -> (Rc<PlatformSettings>, Rc<FakeSystemState>) {
        let state = Rc::new(FakeSystemState::default());
        (PlatformSettings::with_system(Box::new(FakeSystem(state.clone()))), state)
    }

    #[test]
    fn the_style_and_the_contrast_of_the_traits_are_the_variant_and_the_preference() {
        let values = color_values(SystemColors::default());
        assert_eq!(PlatformThemeVariant::Light, values.theme_variant());
        assert_eq!(ColorContrastPreference::NoPreference, values.contrast_preference());
        assert_eq!(PlatformColorValues::new().accent_color1(), values.accent_color1());

        let values = color_values(SystemColors { is_dark: true, is_high_contrast: true, tint_color: None });
        assert_eq!(PlatformThemeVariant::Dark, values.theme_variant());
        assert_eq!(ColorContrastPreference::High, values.contrast_preference());
    }

    #[test]
    fn the_tint_colour_is_the_accent_colour() {
        let values =
            color_values(SystemColors { tint_color: Some([0.0, 0.478, 1.0, 1.0]), ..SystemColors::default() });
        // A colour with a component of zero is passed over, as in the
        // reference (the blue of the system has no red).
        assert_eq!(PlatformColorValues::new().accent_color1(), values.accent_color1());

        let values =
            color_values(SystemColors { tint_color: Some([1.0, 0.5, 0.25, 1.0]), ..SystemColors::default() });
        assert_eq!(Color::from_argb(255, 255, 127, 63), values.accent_color1());

        let values =
            color_values(SystemColors { tint_color: Some([1.0, 0.5, 0.25, 0.0]), ..SystemColors::default() });
        assert_eq!(PlatformColorValues::new().accent_color1(), values.accent_color1());
    }

    #[test]
    fn the_colour_values_are_asked_for_once_and_raised_when_they_change() {
        let (settings, state) = settings();
        let raised = Rc::new(RefCell::new(Vec::new()));
        let sink = raised.clone();
        let _subscription = settings
            .color_values_changed(Rc::new(move |values: &PlatformColorValues| sink.borrow_mut().push(*values)));

        assert_eq!(PlatformThemeVariant::Light, settings.get_color_values().theme_variant());
        assert_eq!(PlatformThemeVariant::Light, settings.get_color_values().theme_variant());
        assert_eq!(1, state.color_queries.get());

        // The same traits: nothing is raised.
        settings.trait_collection_did_change();
        assert!(raised.borrow().is_empty());

        state.colors.set(SystemColors { is_dark: true, ..SystemColors::default() });
        // The cached values answer until the view reports the change.
        assert_eq!(PlatformThemeVariant::Light, settings.get_color_values().theme_variant());
        settings.trait_collection_did_change();
        assert_eq!(1, raised.borrow().len());
        assert_eq!(PlatformThemeVariant::Dark, raised.borrow()[0].theme_variant());
        assert_eq!(PlatformThemeVariant::Dark, settings.get_color_values().theme_variant());

        settings.trait_collection_did_change();
        assert_eq!(1, raised.borrow().len());
    }

    #[test]
    fn a_change_of_the_traits_before_the_values_were_asked_for_is_raised() {
        let (settings, _state) = settings();
        let raised = Rc::new(Cell::new(0));
        let sink = raised.clone();
        let _subscription = settings.color_values_changed(Rc::new(move |_| sink.set(sink.get() + 1)));
        settings.trait_collection_did_change();
        assert_eq!(1, raised.get());
    }

    #[test]
    fn the_first_preferred_language_is_the_language_of_the_application() {
        let (settings, state) = settings();
        *state.languages.borrow_mut() = vec!["pl-PL".to_string(), "en-US".to_string()];
        assert_eq!("pl-PL", settings.preferred_application_language());
        assert_eq!("pl-PL", settings.preferred_application_language());
        assert_eq!(1, state.language_queries.get());
    }

    #[test]
    fn without_a_preferred_language_the_default_answers() {
        let (settings, state) = settings();
        let default = DefaultPlatformSettings::new().preferred_application_language();
        assert_eq!(default, settings.preferred_application_language());

        let (settings, state2) = (settings, state);
        *state2.languages.borrow_mut() = vec![String::new()];
        settings.on_preferred_language_changed();
        assert_eq!(default, settings.preferred_application_language());
    }

    #[test]
    fn a_change_of_the_locale_is_raised_when_the_language_changed() {
        let (settings, state) = settings();
        *state.languages.borrow_mut() = vec!["en-US".to_string()];
        let raised = Rc::new(Cell::new(0));
        let sink = raised.clone();
        let _subscription =
            settings.preferred_application_language_changed(Rc::new(move || sink.set(sink.get() + 1)));
        assert_eq!("en-US", settings.preferred_application_language());

        // The locale changed and the language did not.
        settings.on_preferred_language_changed();
        assert_eq!(0, raised.get());

        *state.languages.borrow_mut() = vec!["de-DE".to_string(), "en-US".to_string()];
        // The cached language answers until the notification.
        assert_eq!("en-US", settings.preferred_application_language());
        settings.on_preferred_language_changed();
        assert_eq!(1, raised.get());
        assert_eq!("de-DE", settings.preferred_application_language());
    }
}
