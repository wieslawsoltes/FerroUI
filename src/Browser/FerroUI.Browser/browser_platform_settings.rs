use crate::interop::dom_helper;
use crate::windowing_platform::BrowserWindowingPlatform;
use ferroui_base::input::platform::PlatformHotkeyConfiguration;
use ferroui_base::input::{PlatformScrolling, PointerType};
use ferroui_base::media::Color;
use ferroui_base::platform::{
    ColorContrastPreference, DefaultPlatformSettings, IPlatformSettings, PlatformColorValues, PlatformContrast,
    PlatformThemeVariant, SystemColors,
};
use ferroui_base::platform::{IPlatformAccessibilitySettings, PlatformAccessibilityValues};
use ferroui_base::{FerroLocator, LocatorExtensions};
use ferroui_base::reactive::IDisposable;
use ferroui_base::Size;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// What the page reports: the dark-mode and contrast media queries (`getDarkMode`: dark,
/// `forced-colors: active`, `prefers-contrast: more`), the system colours of forced colours, the
/// language of the browser and the reduced-motion media query. Replaced by fixed values in the
/// tests.
trait IPageSettings {
    fn get_dark_mode(&self) -> Vec<i32>;
    fn get_system_colors(&self) -> Vec<u32>;
    fn get_navigator_language(&self) -> Option<String>;
    fn animations_enabled(&self) -> bool;
    /// The platform of the user agent (`Caniuse.userAgentPlatform`): 1 Android, 2 iOS or
    /// iPadOS, 3 macOS, 0 anything else.
    fn user_agent_platform(&self) -> i32;
}

struct PageSettings;

impl IPageSettings for PageSettings {
    fn get_dark_mode(&self) -> Vec<i32> {
        dom_helper::get_dark_mode(&BrowserWindowingPlatform::global_this())
    }

    fn get_system_colors(&self) -> Vec<u32> {
        dom_helper::get_system_colors(&BrowserWindowingPlatform::global_this())
    }

    fn get_navigator_language(&self) -> Option<String> {
        dom_helper::get_navigator_language(&BrowserWindowingPlatform::global_this())
    }

    fn animations_enabled(&self) -> bool {
        dom_helper::get_animations_enabled(&BrowserWindowingPlatform::global_this())
    }

    fn user_agent_platform(&self) -> i32 {
        crate::interop::ferro_module::user_agent_platform()
    }
}

/// The platform a browser runs on, as far as scrolling goes (#1844).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UserAgentPlatform {
    Android,
    /// iOS and iPadOS.
    Ios,
    MacOs,
    Other,
}

impl UserAgentPlatform {
    fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Android,
            2 => Self::Ios,
            3 => Self::MacOs,
            _ => Self::Other,
        }
    }

    /// The scrolling of the platform, its row of the target table: the fling and the stretch of
    /// Android (Chrome draws the stretch on Android 12 and later, which reports itself as Android
    /// 10 in its reduced user agent, so the glow of older versions is not chosen), the
    /// deceleration and the rubber band of iOS, iPadOS and macOS, and the standard inertia
    /// without an effect elsewhere.
    fn scrolling(self) -> PlatformScrolling {
        match self {
            Self::Android => PlatformScrolling::ANDROID,
            Self::Ios | Self::MacOs => PlatformScrolling::APPLE,
            Self::Other => PlatformScrolling::STANDARD,
        }
    }
}

/// The system colours of the page from the ARGB colours of `getSystemColors`, in the order of
/// [`SystemColors`] (Canvas, CanvasText, ButtonFace, ButtonText, Highlight, HighlightText,
/// LinkText, GrayText); `None` for an answer of another shape (no forced colours).
fn to_system_colors(colors: &[u32]) -> Option<SystemColors> {
    let colors: [u32; 8] = colors.try_into().ok()?;
    let [window, window_text, button_face, button_text, highlight, highlight_text, hotlight, gray_text] =
        colors.map(Color::from_uint32);
    Some(
        SystemColors::new(window, window_text)
            .with_button_face(button_face)
            .with_button_text(button_text)
            .with_highlight(highlight)
            .with_highlight_text(highlight_text)
            .with_hotlight(hotlight)
            .with_gray_text(gray_text),
    )
}

/// The contrast the media queries of the page ask for (#1833): forced colours
/// (`forced-colors: active`) before more contrast (`prefers-contrast: more`).
fn contrast_of(forced_colors: bool, more_contrast: bool) -> PlatformContrast {
    if forced_colors {
        PlatformContrast::ForcedColors
    } else if more_contrast {
        PlatformContrast::More
    } else {
        PlatformContrast::Normal
    }
}

/// The platform settings of the browser: the colour scheme, the contrast
/// (forced colours, with the system colours of the page, #560, are the high contrast of the
/// theme; `prefers-contrast: more` is [`PlatformContrast::More`], #1833), reduced motion and the
/// language of the page.
pub struct BrowserPlatformSettings {
    base: DefaultPlatformSettings,
    is_dark_mode: Cell<bool>,
    /// `forced-colors: active`: the high contrast of the theme.
    is_high_contrast: Cell<bool>,
    /// `prefers-contrast: more` without forced colours.
    is_more_contrast: Cell<bool>,
    system_colors: Cell<Option<SystemColors>>,
    is_initialized: Cell<bool>,
    color_values: Cell<Option<PlatformColorValues>>,
    last_language: RefCell<Option<String>>,
    /// The platform of the user agent, asked when scrolling first needs it.
    user_agent_platform: Cell<Option<UserAgentPlatform>>,
    /// Cached result of `prefers-reduced-motion: reduce`, refreshed via `DomHelper_AnimationsEnabledChanged`.
    animations_enabled: Cell<Option<bool>>,
    page: Box<dyn IPageSettings>,
}

impl Default for BrowserPlatformSettings {
    fn default() -> Self {
        Self::with_page(Box::new(PageSettings))
    }
}

impl BrowserPlatformSettings {
    /// Creates the settings. The page is asked on first use.
    pub fn new() -> Rc<Self> {
        Rc::new(Self::default())
    }

    fn with_page(page: Box<dyn IPageSettings>) -> Self {
        Self {
            base: DefaultPlatformSettings::new(),
            is_dark_mode: Cell::new(false),
            is_high_contrast: Cell::new(false),
            is_more_contrast: Cell::new(false),
            system_colors: Cell::new(None),
            is_initialized: Cell::new(false),
            color_values: Cell::new(None),
            last_language: RefCell::new(None),
            user_agent_platform: Cell::new(None),
            animations_enabled: Cell::new(None),
            page,
        }
    }

    fn build_platform_color_values(
        is_dark_mode: bool,
        is_high_contrast: bool,
        system_colors: Option<SystemColors>,
    ) -> PlatformColorValues {
        PlatformColorValues::new()
            .with_theme_variant(if is_dark_mode { PlatformThemeVariant::Dark } else { PlatformThemeVariant::Light })
            .with_contrast_preference(if is_high_contrast {
                ColorContrastPreference::High
            } else {
                ColorContrastPreference::NoPreference
            })
            .with_system_colors(system_colors.filter(|_| is_high_contrast))
    }

    /// The system colours of the page while it is in high contrast (forced colours).
    fn read_system_colors(&self, is_high_contrast: bool) -> Option<SystemColors> {
        if is_high_contrast {
            to_system_colors(&self.page.get_system_colors())
        } else {
            None
        }
    }

    /// The page reported a change of its colour scheme or forced colours
    /// (`is_high_contrast`).
    pub fn on_color_values_changed(&self, is_dark_mode: bool, is_high_contrast: bool) {
        self.on_media_changed(is_dark_mode, is_high_contrast, self.is_more_contrast.get());
    }

    /// The page reported a change of its colour scheme, forced colours or
    /// `prefers-contrast: more`: the colour values change with the first two, and a change of
    /// the contrast raises [`IPlatformSettings::accessibility_settings_changed`] (#1833).
    pub fn on_media_changed(&self, is_dark_mode: bool, is_high_contrast: bool, is_more_contrast: bool) {
        let old_contrast = self.contrast_now();
        self.is_dark_mode.set(is_dark_mode);
        self.is_high_contrast.set(is_high_contrast);
        self.is_more_contrast.set(is_more_contrast);
        self.system_colors.set(self.read_system_colors(is_high_contrast));
        self.update_color_values();
        if self.contrast_now() != old_contrast {
            self.base.on_accessibility_settings_changed();
        }
    }

    fn contrast_now(&self) -> PlatformContrast {
        contrast_of(self.is_high_contrast.get(), self.is_more_contrast.get())
    }

    /// The page reported a change of its `prefers-reduced-motion` media query: animations read
    /// the new setting (`animations_enabled`), and a change of it raises
    /// [`IPlatformSettings::accessibility_settings_changed`] (#1833).
    pub fn on_animations_enabled_changed(&self, enabled: bool) {
        let changed = self.animations_enabled.get() != Some(enabled);
        self.animations_enabled.set(Some(enabled));
        if changed {
            self.base.on_accessibility_settings_changed();
        }
    }

    /// The page reported a change of the language of the browser.
    pub fn on_preferred_language_changed(&self, language: Option<&str>) {
        if let Some(language) = language {
            if self.last_language.borrow().as_deref() != Some(language) {
                *self.last_language.borrow_mut() = Some(language.to_string());
                self.base.on_preferred_application_language_changed();
            }
        }
    }

    fn ensure_settings(&self) {
        if !self.is_initialized.get() {
            // The module is initialized asynchronously. The page cannot be asked right away while
            // the components are registered.
            self.is_initialized.set(true);
            let values = self.page.get_dark_mode();
            if values.len() == 2 || values.len() == 3 {
                self.is_dark_mode.set(values[0] > 0);
                self.is_high_contrast.set(values[1] > 0);
                self.is_more_contrast.set(values.get(2).is_some_and(|more| *more > 0));
                self.system_colors.set(self.read_system_colors(values[1] > 0));
            }

            *self.last_language.borrow_mut() = self.page.get_navigator_language();
        }
    }

    fn user_agent_platform(&self) -> UserAgentPlatform {
        if let Some(platform) = self.user_agent_platform.get() {
            return platform;
        }
        let platform = UserAgentPlatform::from_code(self.page.user_agent_platform());
        self.user_agent_platform.set(Some(platform));
        platform
    }

    /// The scrolling of the platform the browser runs on (#1844), which the backend registers with
    /// the service locator for `ScrollViewer`'s `Platform` ([`PlatformScrolling`]): the target of a
    /// browser build says nothing of the system, so the user agent tells it, asked when scrolling
    /// first needs it. Not in the original.
    pub(crate) fn scrolling(&self) -> PlatformScrolling {
        self.user_agent_platform().scrolling()
    }

    fn update_color_values(&self) {
        let old_color_values = self.color_values.get();
        let color_values = Self::build_platform_color_values(
            self.is_dark_mode.get(),
            self.is_high_contrast.get(),
            self.system_colors.get(),
        );

        if old_color_values != Some(color_values) {
            self.color_values.set(Some(color_values));
            self.base.on_color_values_changed(color_values);
        }
    }
}

impl IPlatformSettings for BrowserPlatformSettings {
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
        self.ensure_settings();

        match self.last_language.borrow().clone() {
            Some(language) => language,
            None => self.base.preferred_application_language(),
        }
    }

    // Cached on first query and refreshed by `DomHelper_AnimationsEnabledChanged` (`dom.ts`)
    // to avoid crossing WASM->JS and allocating a MediaQueryList on every visual state transition.
    fn animations_enabled(&self) -> bool {
        if let Some(enabled) = self.animations_enabled.get() {
            return enabled;
        }
        let enabled = self.page.animations_enabled();
        self.animations_enabled.set(Some(enabled));
        enabled
    }

    fn get_color_values(&self) -> PlatformColorValues {
        if let Some(color_values) = self.color_values.get() {
            return color_values;
        }

        self.ensure_settings();
        let color_values = Self::build_platform_color_values(
            self.is_dark_mode.get(),
            self.is_high_contrast.get(),
            self.system_colors.get(),
        );
        self.color_values.set(Some(color_values));
        color_values
    }

    fn color_values_changed(&self, handler: Rc<dyn Fn(&PlatformColorValues)>) -> Rc<dyn IDisposable> {
        self.ensure_settings();
        self.base.color_values_changed(handler)
    }

    fn preferred_application_language_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.ensure_settings();
        self.base.preferred_application_language_changed(handler)
    }

    // Not in the original: raised for a change of `prefers-reduced-motion` and of the contrast
    // (#1833).
    fn accessibility_settings_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.ensure_settings();
        self.base.accessibility_settings_changed(handler)
    }
}

/// Registers the contrast of the page as the `IPlatformAccessibilitySettings` service, over the
/// platform settings of the browser; nothing before the platform is set up. Called by
/// `with_accessibility_settings` of [`BrowserAppBuilder`](crate::BrowserAppBuilder), which
/// `with_text_scaling` includes; nothing else names the accessibility settings, so an application
/// that makes neither call links none of them.
pub fn register_accessibility_settings() {
    let Some(settings) = FerroLocator::current().get_service::<BrowserPlatformSettings>() else { return };
    let settings: Rc<dyn IPlatformAccessibilitySettings> = settings;
    FerroLocator::current_mutable().bind::<dyn IPlatformAccessibilitySettings>().to_constant(settings);
}

/// The accessibility settings of the page, registered beside the platform settings by
/// [`register_accessibility_settings`].
impl IPlatformAccessibilitySettings for BrowserPlatformSettings {
    // Not in the original (#1833): the contrast, forced colours, then `prefers-contrast: more`.
    // The page has no text size of its own (the browser zooms the page) and its scroll bars are
    // the overlay of the framework, so the other values keep the defaults.
    fn get_accessibility_values(&self) -> PlatformAccessibilityValues {
        self.ensure_settings();
        PlatformAccessibilityValues { contrast: self.contrast_now(), ..PlatformAccessibilityValues::DEFAULT }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::input::{OverscrollEffect, ScrollPhysicsKind};

    /// The contrast the page reports, as the accessibility settings answer it: through
    /// `get_accessibility_values`, which asks the page first.
    fn contrast(settings: &BrowserPlatformSettings) -> PlatformContrast {
        settings.get_accessibility_values().contrast
    }

    struct FixedPage {
        dark_mode: Vec<i32>,
        system_colors: Vec<u32>,
        language: Option<&'static str>,
        queries: Rc<Cell<u32>>,
        animations: Rc<Cell<bool>>,
        platform: i32,
    }

    impl IPageSettings for FixedPage {
        fn get_dark_mode(&self) -> Vec<i32> {
            self.queries.set(self.queries.get() + 1);
            self.dark_mode.clone()
        }

        fn get_system_colors(&self) -> Vec<u32> {
            self.system_colors.clone()
        }

        fn get_navigator_language(&self) -> Option<String> {
            self.language.map(str::to_string)
        }

        fn animations_enabled(&self) -> bool {
            self.animations.get()
        }

        fn user_agent_platform(&self) -> i32 {
            self.queries.set(self.queries.get() + 100);
            self.platform
        }
    }

    fn settings(dark_mode: &[i32], language: Option<&'static str>) -> (BrowserPlatformSettings, Rc<Cell<u32>>) {
        let queries = Rc::new(Cell::new(0));
        let page = FixedPage {
            dark_mode: dark_mode.to_vec(),
            system_colors: Vec::new(),
            language,
            queries: queries.clone(),
            animations: Rc::new(Cell::new(true)),
            platform: 0,
        };
        (BrowserPlatformSettings::with_page(Box::new(page)), queries)
    }

    #[test]
    fn animation_preference_is_cached_and_updated_on_media_query_change() {
        let animations = Rc::new(Cell::new(false));
        let page = FixedPage {
            dark_mode: vec![0, 0],
            system_colors: Vec::new(),
            language: None,
            queries: Rc::new(Cell::new(0)),
            animations: animations.clone(),
            platform: 0,
        };
        let settings = BrowserPlatformSettings::with_page(Box::new(page));
        assert!(!settings.animations_enabled());
        // Cached until the host reports a prefers-reduced-motion media query change.
        animations.set(true);
        assert!(!settings.animations_enabled());
        settings.on_animations_enabled_changed(true);
        assert!(settings.animations_enabled());
        settings.on_animations_enabled_changed(false);
        assert!(!settings.animations_enabled());
    }

    #[test]
    fn the_page_is_asked_once_and_only_when_needed() {
        let (settings, queries) = settings(&[1, 0], Some("de-DE"));
        assert_eq!(0, queries.get());

        settings.get_color_values();
        settings.get_color_values();
        settings.preferred_application_language();

        assert_eq!(1, queries.get());
    }

    #[test]
    fn the_colour_values_follow_the_media_queries() {
        for (dark_mode, theme, contrast) in [
            ([0, 0], PlatformThemeVariant::Light, ColorContrastPreference::NoPreference),
            ([1, 0], PlatformThemeVariant::Dark, ColorContrastPreference::NoPreference),
            ([0, 1], PlatformThemeVariant::Light, ColorContrastPreference::High),
            ([1, 1], PlatformThemeVariant::Dark, ColorContrastPreference::High),
        ] {
            let (settings, _) = settings(&dark_mode, None);

            let values = settings.get_color_values();

            assert_eq!(theme, values.theme_variant());
            assert_eq!(contrast, values.contrast_preference());
        }
    }

    #[test]
    fn forced_colours_bring_the_system_colours_of_the_page() {
        // "High Contrast Black" as the CSS system colours of a page in forced colours.
        let black = vec![
            0xFF000000, 0xFFFFFFFF, 0xFF000000, 0xFFFFFFFF, 0xFF1AEBFF, 0xFF000000, 0xFFFFFF00, 0xFF3FF23F,
        ];
        let page = FixedPage {
            dark_mode: vec![1, 1],
            system_colors: black.clone(),
            language: None,
            queries: Rc::new(Cell::new(0)),
            animations: Rc::new(Cell::new(true)),
            platform: 0,
        };
        let settings = BrowserPlatformSettings::with_page(Box::new(page));
        let values = settings.get_color_values();
        assert!(values.is_high_contrast());
        assert_eq!(values.system_colors(), Some(SystemColors::high_contrast_black()));

        // High contrast off: no system colours.
        settings.on_color_values_changed(true, false);
        assert_eq!(settings.get_color_values().system_colors(), None);
        assert!(to_system_colors(&black[..7]).is_none());
        assert!(to_system_colors(&[]).is_none());
    }

    #[test]
    fn forced_colours_are_the_high_contrast_and_more_contrast_keeps_the_colours() {
        for (media, expected, preference) in [
            ([0, 0, 0], PlatformContrast::Normal, ColorContrastPreference::NoPreference),
            ([0, 0, 1], PlatformContrast::More, ColorContrastPreference::NoPreference),
            ([1, 1, 0], PlatformContrast::ForcedColors, ColorContrastPreference::High),
            ([0, 1, 1], PlatformContrast::ForcedColors, ColorContrastPreference::High),
        ] {
            let (settings, _) = settings(&media, None);
            assert_eq!(expected, contrast(&settings), "{media:?}");
            assert_eq!(preference, settings.get_color_values().contrast_preference(), "{media:?}");
        }
        // A page of the old shape reports no more contrast.
        let (settings, _) = settings(&[0, 1], None);
        assert_eq!(PlatformContrast::ForcedColors, contrast(&settings));
    }

    #[test]
    fn a_change_of_the_contrast_or_of_reduced_motion_is_an_accessibility_change() {
        let (settings, _) = settings(&[0, 0, 0], None);
        let count = Rc::new(Cell::new(0));
        let seen = count.clone();
        let colours = Rc::new(Cell::new(0));
        let seen_colours = colours.clone();
        let _accessibility = settings.accessibility_settings_changed(Rc::new(move || seen.set(seen.get() + 1)));
        let _colours = settings.color_values_changed(Rc::new(move |_| seen_colours.set(seen_colours.get() + 1)));
        settings.get_color_values();

        // More contrast: the colours stay, the contrast changes.
        settings.on_media_changed(false, false, true);
        assert_eq!((count.get(), colours.get()), (1, 0));
        assert_eq!(PlatformContrast::More, contrast(&settings));
        // The same again: nothing.
        settings.on_media_changed(false, false, true);
        assert_eq!(count.get(), 1);
        // Forced colours: both.
        settings.on_media_changed(false, true, true);
        assert_eq!((count.get(), colours.get()), (2, 1));
        // Dark mode alone changes the colours only.
        settings.on_media_changed(true, true, true);
        assert_eq!((count.get(), colours.get()), (2, 2));

        // Reduced motion: an accessibility change, once.
        settings.on_animations_enabled_changed(false);
        assert_eq!(count.get(), 3);
        settings.on_animations_enabled_changed(false);
        assert_eq!(count.get(), 3);
    }

    #[test]
    fn scrolling_follows_the_platform_of_the_user_agent_asked_once() {
        for (code, physics, effect) in [
            (1, ScrollPhysicsKind::Android, OverscrollEffect::Stretch),
            (2, ScrollPhysicsKind::Apple, OverscrollEffect::RubberBand),
            (3, ScrollPhysicsKind::Apple, OverscrollEffect::RubberBand),
            (0, ScrollPhysicsKind::Standard, OverscrollEffect::None),
            (9, ScrollPhysicsKind::Standard, OverscrollEffect::None),
        ] {
            let queries = Rc::new(Cell::new(0));
            let page = FixedPage {
                dark_mode: vec![0, 0],
                system_colors: Vec::new(),
                language: None,
                queries: queries.clone(),
                animations: Rc::new(Cell::new(true)),
                platform: code,
            };
            let settings = BrowserPlatformSettings::with_page(Box::new(page));
            assert_eq!(queries.get(), 0, "nothing is asked before scrolling needs it");
            let scrolling = settings.scrolling();
            assert_eq!((scrolling.physics, scrolling.overscroll_effect), (physics, effect), "{code}");
            assert_eq!(scrolling.fling_velocity_range, None, "{code}");
            assert_eq!(settings.scrolling(), scrolling, "{code}");
            assert_eq!(queries.get(), 100, "the platform is asked once");
        }
    }

    #[test]
    fn an_answer_of_the_wrong_shape_leaves_the_defaults() {
        let (settings, _) = settings(&[1], None);

        assert_eq!(PlatformThemeVariant::Light, settings.get_color_values().theme_variant());
    }

    #[test]
    fn a_change_of_the_colour_scheme_is_raised_once_per_change() {
        let (settings, _) = settings(&[0, 0], None);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        let subscription =
            settings.color_values_changed(Rc::new(move |values| log.borrow_mut().push(values.theme_variant())));
        settings.get_color_values();

        settings.on_color_values_changed(true, false);
        settings.on_color_values_changed(true, false);
        settings.on_color_values_changed(false, false);
        subscription.dispose();
        settings.on_color_values_changed(true, false);

        assert_eq!(vec![PlatformThemeVariant::Dark, PlatformThemeVariant::Light], *seen.borrow());
        assert_eq!(PlatformThemeVariant::Dark, settings.get_color_values().theme_variant());
    }

    #[test]
    fn the_language_of_the_browser_is_preferred() {
        let (settings, _) = settings(&[0, 0], Some("pl-PL"));

        assert_eq!("pl-PL", settings.preferred_application_language());
    }

    #[test]
    fn a_change_of_the_language_is_raised_once_per_change() {
        let (settings, _) = settings(&[0, 0], Some("en-US"));
        let count = Rc::new(Cell::new(0));
        let seen = count.clone();
        let _subscription = settings.preferred_application_language_changed(Rc::new(move || seen.set(seen.get() + 1)));

        settings.on_preferred_language_changed(Some("en-US"));
        settings.on_preferred_language_changed(None);
        settings.on_preferred_language_changed(Some("fr-FR"));
        settings.on_preferred_language_changed(Some("fr-FR"));

        assert_eq!(1, count.get());
        assert_eq!("fr-FR", settings.preferred_application_language());
    }
}
