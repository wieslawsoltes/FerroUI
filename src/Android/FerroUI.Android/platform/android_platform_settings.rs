//! The settings of the platform: the theme, the accent colours and the
//! contrast of the system, the sizes and times of taps, the language, the
//! size and weight of text, whether animations play, and the physics and
//! the edge effect of touch scrolling.
//!
//! The reference reads the values from the application context; here the
//! context is behind [`ISettingsContext`], which the Java layer answers
//! with the numbers (`PlatformHelper`), so that what is made of them is a
//! function of values.

use ferroui_geometry::Size;
use ferroui_graphics_contracts::Color;
use ferroui_platform_core::IDisposable;
use ferroui_windowing_contracts::input::platform::PlatformHotkeyConfiguration;
use ferroui_windowing_contracts::input::PointerType;
use ferroui_windowing_contracts::platform::{
    ColorContrastPreference, DefaultPlatformSettings, IPlatformAccessibilitySettings, IPlatformSettings,
    PlatformAccessibilityValues, PlatformColorValues, PlatformContrast, PlatformThemeVariant,
};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

/// The edge overscroll effect for Android scrolling views.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AndroidOverscrollEffect {
    None,
    Glow,
    Stretch,
}

/// Standalone scrolling metadata exposed by [`AndroidPlatformSettings::scrolling_info`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AndroidScrollingInfo {
    pub has_context: bool,
    pub overscroll_effect: AndroidOverscrollEffect,
    pub fling_velocity_range: Option<(f64, f64)>,
}

/// The accent colours a context has, as ARGB numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AccentColors {
    /// The three accent palettes of the system at tone 500 (API 31).
    System(u32, u32, u32),
    /// The accent colour of the theme of the context.
    Theme(u32),
    /// None could be read.
    None,
}

/// What the reference reads of a context for the colour values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ColorInputs {
    /// Whether the night mode of the configuration is "yes".
    pub night: bool,
    /// Whether the high contrast text of the system is on.
    pub high_contrast: bool,
    pub accents: AccentColors,
}

/// What the reference reads of the view configuration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct InputConfig {
    /// `ViewConfiguration.getLongPressTimeout`, in milliseconds.
    pub long_press_timeout: i32,
    /// `ViewConfiguration.getMultiPressTimeout` (API 31), in milliseconds.
    pub multi_press_timeout: Option<i32>,
    /// The scaled double tap slop and the scaled touch slop of the view
    /// configuration of the context, in pixels; `None` without one.
    pub slops: Option<(i32, i32)>,
    /// The density of the display metrics of the context.
    pub density: f32,
    /// `getScaledMinimumFlingVelocity` and `getScaledMaximumFlingVelocity` of the view
    /// configuration of the context, in pixels per second; `None` without one.
    pub fling_velocities: Option<(i32, i32)>,
}

/// What the settings read of the configuration for the size and the weight of text, and of the
/// animators (#1830).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextSettings {
    /// `Configuration.fontScale`: 1 for the normal text size, from 0.85 to 2 in the system
    /// settings.
    pub font_scale: f32,
    /// `Configuration.fontWeightAdjustment` (API 31): 300 while bold text is on; 0 when it is
    /// undefined or the level is older.
    pub font_weight_adjustment: i32,
    /// Whether the font scale curve of the system is non-linear (API 34 and later): the size text
    /// is drawn with is then asked of the system ([`ISettingsContext::scale_text_size`]) instead of
    /// being the size times the font scale.
    pub nonlinear_font_scale: bool,
    /// `ValueAnimator.areAnimatorsEnabled()`: the animator duration scale is not 0 ("remove
    /// animations" is off).
    pub animators_enabled: bool,
}

impl Default for TextSettings {
    fn default() -> Self {
        Self { font_scale: 1.0, font_weight_adjustment: 0, nonlinear_font_scale: false, animators_enabled: true }
    }
}

impl TextSettings {
    /// The settings that change the size or the weight of text.
    fn same_text(&self, other: &TextSettings) -> bool {
        self.font_scale == other.font_scale
            && self.font_weight_adjustment == other.font_weight_adjustment
            && self.nonlinear_font_scale == other.nonlinear_font_scale
    }
}

/// The number of sizes the curve of the font scale keeps; more distinct sizes (an animated font
/// size) start the cache again rather than grow it.
const TEXT_SIZE_CACHE_LIMIT: usize = 256;

/// `Build.VERSION_CODES.S`: the stretch replaces the glow at the edges of scrolling views.
const API_STRETCH_OVERSCROLL: i32 = 31;

/// The application context, as far as the settings read it.
pub(crate) trait ISettingsContext {
    fn color_inputs(&self) -> ColorInputs;
    fn input_config(&self) -> InputConfig;
    /// The font scale, the font weight adjustment and the animators (#1830).
    fn text_settings(&self) -> TextSettings;
    /// `TypedValue.applyDimension(COMPLEX_UNIT_SP, size, metrics) / metrics.density`: the size,
    /// in device-independent pixels, text of `size` scaled pixels is drawn with on the curve of
    /// the system. Asked only on API 34 and later, once for each size.
    fn scale_text_size(&self, size: f32) -> f32;
    /// The language tag of the first locale of the configuration.
    fn preferred_application_language(&self) -> Option<String>;
    /// Registers the receiver of the configuration changes
    /// (`Intent.ACTION_CONFIGURATION_CHANGED`), which calls
    /// [`AndroidPlatformSettings::on_receive`].
    fn register_configuration_changed_receiver(&self);
    /// `Build.VERSION.SDK_INT`.
    fn api_level(&self) -> i32;
}

ferroui_platform_core::ferro_thread_local! {
    static INSTANCE: RefCell<Option<Rc<AndroidPlatformSettings>>> = const { RefCell::new(None) };
}

pub struct AndroidPlatformSettings {
    base: DefaultPlatformSettings,
    context: Option<Box<dyn ISettingsContext>>,
    color_values: Cell<PlatformColorValues>,
    hold_wait_duration: Cell<Duration>,
    double_tap_time: Cell<Duration>,
    double_tap_size: Cell<Size>,
    tap_size: Cell<Size>,
    latest_language: RefCell<Option<String>>,
    text_settings: Cell<TextSettings>,
    /// The sizes text is drawn with on the non-linear curve of the font scale, by the bits of the
    /// font size; emptied when the font scale changes.
    text_sizes: RefCell<HashMap<u64, f64>>,
    /// The fling velocities of the view configuration, in device-independent pixels per second.
    fling_velocity_range: Cell<Option<(f64, f64)>>,
    /// `Build.VERSION.SDK_INT`; 0 without a context.
    api_level: i32,
}

impl AndroidPlatformSettings {
    /// The settings read from `context`; `None` is a process without an
    /// application context, which has the default values.
    pub(crate) fn new(context: Option<Box<dyn ISettingsContext>>) -> Rc<AndroidPlatformSettings> {
        let base = DefaultPlatformSettings::new();
        let api_level = context.as_ref().map_or(0, |context| context.api_level());
        let this = AndroidPlatformSettings {
            color_values: Cell::new(base.get_color_values()),
            base,
            context,
            hold_wait_duration: Cell::new(Duration::from_millis(300)),
            double_tap_time: Cell::new(Duration::from_millis(500)),
            double_tap_size: Cell::new(Size::new(16.0, 16.0)),
            tap_size: Cell::new(Size::new(10.0, 10.0)),
            latest_language: RefCell::new(None),
            text_settings: Cell::new(TextSettings::default()),
            text_sizes: RefCell::new(HashMap::new()),
            fling_velocity_range: Cell::new(None),
            api_level,
        };

        if let Some(context) = &this.context {
            this.update_input_config_values(context.as_ref());
            this.color_values.set(Self::get_color_values_from_context(context.as_ref()));
            *this.latest_language.borrow_mut() = Self::query_preferred_application_language(Some(context.as_ref()));
            this.text_settings.set(context.text_settings());

            context.register_configuration_changed_receiver();
        }

        let this = Rc::new(this);
        // The receiver of the Java layer finds the settings here.
        INSTANCE.with(|instance| *instance.borrow_mut() = Some(this.clone()));
        this
    }

    /// Reads the colour values again; answers whether the contrast changed.
    fn update_color_values(&self, context: &dyn ISettingsContext) -> bool {
        let old_color_values = self.color_values.get();
        let color_values = Self::get_color_values_from_context(context);

        if old_color_values != color_values {
            self.color_values.set(color_values);
            self.base.on_color_values_changed(color_values);
        }
        old_color_values.contrast_preference() != color_values.contrast_preference()
    }

    /// Reads the text settings again and answers whether the size or the weight of text changed
    /// or the animators were turned on or off: the accessibility settings the platform raises a
    /// change for.
    fn update_text_settings(&self, context: &dyn ISettingsContext) -> bool {
        let old = self.text_settings.get();
        let new = context.text_settings();
        self.text_settings.set(new);

        let text_changed = !old.same_text(&new);
        if text_changed {
            self.text_sizes.borrow_mut().clear();
        }
        text_changed || old.animators_enabled != new.animators_enabled
    }

    /// `Configuration.fontScale`, 1 where the configuration has none.
    fn font_scale(&self) -> f64 {
        let font_scale = self.text_settings.get().font_scale;
        if font_scale > 0.0 {
            f64::from(font_scale)
        } else {
            1.0
        }
    }

    fn update_preferred_application_language(&self, context: &dyn ISettingsContext) {
        let old_language = self.latest_language.borrow().clone();
        let language = Self::query_preferred_application_language(Some(context));

        if old_language != language {
            *self.latest_language.borrow_mut() = language;
            self.base.on_preferred_application_language_changed();
        }
    }

    pub(crate) fn get_color_values_from_context(context: &dyn ISettingsContext) -> PlatformColorValues {
        let inputs = context.color_inputs();
        let system_theme = if inputs.night { PlatformThemeVariant::Dark } else { PlatformThemeVariant::Light };
        let contrast_preference =
            if inputs.high_contrast { ColorContrastPreference::High } else { ColorContrastPreference::NoPreference };

        let values =
            PlatformColorValues::new().with_theme_variant(system_theme).with_contrast_preference(contrast_preference);
        match inputs.accents {
            AccentColors::System(accent1, accent2, accent3) => values
                .with_accent_color1(Color::from_uint32(accent1))
                .with_accent_color2(Color::from_uint32(accent2))
                .with_accent_color3(Color::from_uint32(accent3)),
            AccentColors::Theme(accent) => values.with_accent_color1(Color::from_uint32(accent)),
            AccentColors::None => values,
        }
    }

    fn update_input_config_values(&self, context: &dyn ISettingsContext) {
        let config = context.input_config();
        self.hold_wait_duration.set(Duration::from_millis(u64::try_from(config.long_press_timeout).unwrap_or(0)));

        if let Some(multi_press_timeout) = config.multi_press_timeout {
            self.double_tap_time.set(Duration::from_millis(u64::try_from(multi_press_timeout).unwrap_or(0)));
        }
        let scaling = config.density;
        if let Some((scaled_double_tap_slop, scaled_touch_slop)) = config.slops {
            // The arithmetic of the reference: an integer doubled, divided by the density
            // as a single precision number.
            let size = f64::from((scaled_double_tap_slop * 2) as f32 / scaling);
            self.double_tap_size.set(Size::new(size, size));
            let size = f64::from((scaled_touch_slop * 2) as f32 / scaling);
            self.tap_size.set(Size::new(size, size));
        }
        if let Some((minimum, maximum)) = config.fling_velocities {
            let to_dips = |pixels: i32| f64::from(pixels) / f64::from(scaling);
            let range = (to_dips(minimum), to_dips(maximum));
            let valid = scaling > 0.0 && range.0 >= 0.0 && range.1 > 0.0 && range.1 >= range.0;
            self.fling_velocity_range.set(valid.then_some(range));
        }
    }

    fn query_preferred_application_language(context: Option<&dyn ISettingsContext>) -> Option<String> {
        context?.preferred_application_language().filter(|tag| !tag.is_empty())
    }

    /// The receiver of the configuration changes was called.
    pub(crate) fn on_receive() {
        let Some(settings) = INSTANCE.with(|instance| instance.borrow().clone()) else {
            return;
        };
        settings.schedule_update();
    }

    #[cfg(target_os = "android")]
    fn schedule_update(self: &Rc<Self>) {
        use ferroui_platform_core::threading::{DispatcherPriority, DispatcherTimer};

        // The context might still have the old values at this point because they haven't been processed yet.
        // Postpone the update 100ms arbitrarily. Not an ideal solution, but sufficient.
        let settings = self.clone();
        DispatcherTimer::run_once(move || settings.update(), Duration::from_millis(100), DispatcherPriority::NORMAL)
            .detach();
    }

    #[cfg(not(target_os = "android"))]
    fn schedule_update(self: &Rc<Self>) {
        // No dispatcher of the platform on another system: the tests call `update`.
        self.update();
    }

    /// Reads the context again and raises what changed.
    pub(crate) fn update(&self) {
        if let Some(context) = &self.context {
            self.update_input_config_values(context.as_ref());
            let contrast_changed = self.update_color_values(context.as_ref());
            self.update_preferred_application_language(context.as_ref());
            let text_or_motion_changed = self.update_text_settings(context.as_ref());
            if contrast_changed || text_or_motion_changed {
                self.base.on_accessibility_settings_changed();
            }
        }
    }

    /// The scrolling metadata of the device (#1841): the stretch from API 31 (Android 12) and the
    /// glow before, and the scaled fling velocities of the view configuration divided by the density.
    pub fn scrolling_info(&self) -> AndroidScrollingInfo {
        if self.context.is_none() {
            return AndroidScrollingInfo {
                has_context: false,
                overscroll_effect: AndroidOverscrollEffect::None,
                fling_velocity_range: None,
            };
        }
        AndroidScrollingInfo {
            has_context: true,
            overscroll_effect: overscroll_effect_of(Some(self.api_level)),
            fling_velocity_range: self.fling_velocity_range.get(),
        }
    }
}

impl IPlatformSettings for AndroidPlatformSettings {
    fn get_tap_size(&self, type_: PointerType) -> Size {
        if type_ == PointerType::Mouse {
            self.base.get_tap_size(type_)
        } else {
            self.tap_size.get()
        }
    }

    fn get_double_tap_size(&self, type_: PointerType) -> Size {
        if type_ == PointerType::Mouse {
            self.base.get_double_tap_size(type_)
        } else {
            self.double_tap_size.get()
        }
    }

    fn get_double_tap_time(&self, type_: PointerType) -> Duration {
        if type_ == PointerType::Mouse {
            self.base.get_double_tap_time(type_)
        } else {
            self.double_tap_time.get()
        }
    }

    fn hold_wait_duration(&self) -> Duration {
        self.hold_wait_duration.get()
    }

    fn hotkey_configuration(&self) -> Rc<PlatformHotkeyConfiguration> {
        self.base.hotkey_configuration()
    }

    fn preferred_application_language(&self) -> String {
        match &*self.latest_language.borrow() {
            Some(language) => language.clone(),
            None => self.base.preferred_application_language(),
        }
    }

    fn get_color_values(&self) -> PlatformColorValues {
        self.color_values.get()
    }

    fn color_values_changed(&self, handler: Rc<dyn Fn(&PlatformColorValues)>) -> Rc<dyn IDisposable> {
        self.base.color_values_changed(handler)
    }

    fn preferred_application_language_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.base.preferred_application_language_changed(handler)
    }

    /// `ValueAnimator.areAnimatorsEnabled()`, read again when the animator duration scale changes.
    fn animations_enabled(&self) -> bool {
        self.text_settings.get().animators_enabled
    }

    fn accessibility_settings_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.base.accessibility_settings_changed(handler)
    }
}

/// The accessibility settings of Android, registered beside the platform settings (text scaling
/// is on for every Android application, so they are always read).
impl IPlatformAccessibilitySettings for AndroidPlatformSettings {
    /// The font scale (`Configuration.fontScale`), bold text (a positive font weight adjustment,
    /// API 31) and the high contrast text of the system, which asks for more contrast in the
    /// colours of the application (Android has no forced colours). Android hides scroll bars that
    /// are not used, as the default says.
    fn get_accessibility_values(&self) -> PlatformAccessibilityValues {
        PlatformAccessibilityValues {
            text_scale_factor: self.font_scale(),
            bold_text_enabled: self.text_settings.get().font_weight_adjustment > 0,
            contrast: match self.color_values.get().contrast_preference() {
                ColorContrastPreference::High => PlatformContrast::More,
                ColorContrastPreference::NoPreference => PlatformContrast::Normal,
            },
            ..PlatformAccessibilityValues::DEFAULT
        }
    }

    /// The size times the font scale; on API 34 and later the size the system draws text of
    /// `font_size` scaled pixels with (the non-linear curve, which grows large text less than
    /// small text), asked once for each size.
    fn text_scale(&self, font_size: f64) -> f64 {
        let settings = self.text_settings.get();
        let factor = self.font_scale();
        let context = match &self.context {
            Some(context) if settings.nonlinear_font_scale && factor != 1.0 && font_size > 0.0 => context,
            _ => return font_size * factor,
        };
        let key = font_size.to_bits();
        if let Some(size) = self.text_sizes.borrow().get(&key) {
            return *size;
        }
        let scaled = f64::from(context.scale_text_size(font_size as f32));
        // A size the system cannot scale keeps the linear curve.
        let scaled = if scaled.is_finite() && scaled > 0.0 { scaled } else { font_size * factor };
        let mut sizes = self.text_sizes.borrow_mut();
        if sizes.len() >= TEXT_SIZE_CACHE_LIMIT {
            sizes.clear();
        }
        sizes.insert(key, scaled);
        scaled
    }
}

/// The edge effect of the scrolling views of the system on the API level `api_level`; `None` is
/// a process without a context, which shows none.
pub(crate) fn overscroll_effect_of(api_level: Option<i32>) -> AndroidOverscrollEffect {
    match api_level {
        Some(level) if level >= API_STRETCH_OVERSCROLL => AndroidOverscrollEffect::Stretch,
        Some(_) => AndroidOverscrollEffect::Glow,
        None => AndroidOverscrollEffect::None,
    }
}

/// The application context of the system.
#[cfg(target_os = "android")]
pub(crate) struct ApplicationSettingsContext {
    context: crate::interop::java::JavaObject,
}

#[cfg(target_os = "android")]
impl ApplicationSettingsContext {
    pub fn new(context: crate::interop::java::JavaObject) -> Self {
        Self { context }
    }

    fn helper() -> crate::interop::java::JavaClass {
        crate::interop::java::JavaClass::find(crate::interop::natives::PLATFORM_HELPER)
    }
}

#[cfg(target_os = "android")]
impl ISettingsContext for ApplicationSettingsContext {
    fn color_inputs(&self) -> ColorInputs {
        use crate::interop::java::{call_static_object, int_array_of, JavaValue};

        let values = call_static_object(
            &Self::helper(),
            "getColorValues",
            "(Landroid/content/Context;)[I",
            &[JavaValue::Object(Some(&self.context))],
        )
        .map(|values| int_array_of(&values))
        .unwrap_or_default();
        color_inputs_from_values(&values)
    }

    fn input_config(&self) -> InputConfig {
        use crate::interop::java::{call_static_object, float_array_of, JavaValue};

        let values = call_static_object(
            &Self::helper(),
            "getInputConfigValues",
            "(Landroid/content/Context;)[F",
            &[JavaValue::Object(Some(&self.context))],
        )
        .map(|values| float_array_of(&values))
        .unwrap_or_default();
        input_config_from_values(&values)
    }

    fn preferred_application_language(&self) -> Option<String> {
        use crate::interop::java::{call_static_object, string_of, JavaValue};

        call_static_object(
            &Self::helper(),
            "getPreferredApplicationLanguage",
            "(Landroid/content/Context;)Ljava/lang/String;",
            &[JavaValue::Object(Some(&self.context))],
        )
        .map(|tag| string_of(&tag))
    }

    fn text_settings(&self) -> TextSettings {
        use crate::interop::java::{call_static_object, float_array_of, JavaValue};

        let values = call_static_object(
            &Self::helper(),
            "getTextSettingsValues",
            "(Landroid/content/Context;)[F",
            &[JavaValue::Object(Some(&self.context))],
        )
        .map(|values| float_array_of(&values))
        .unwrap_or_default();
        text_settings_from_values(&values)
    }

    fn scale_text_size(&self, size: f32) -> f32 {
        use crate::interop::java::{call_static_float, JavaValue};

        call_static_float(
            &Self::helper(),
            "scaleTextSize",
            "(Landroid/content/Context;F)F",
            &[JavaValue::Object(Some(&self.context)), JavaValue::Float(size)],
        )
    }

    fn api_level(&self) -> i32 {
        crate::interop::natives::sdk_int()
    }

    fn register_configuration_changed_receiver(&self) {
        use crate::interop::java::{call_static_void, JavaClass, JavaValue};

        call_static_void(
            &JavaClass::find(crate::interop::natives::CONFIGURATION_CHANGED_RECEIVER),
            "register",
            "(Landroid/content/Context;)V",
            &[JavaValue::Object(Some(&self.context))],
        );
    }
}

/// Reads what `PlatformHelper.getColorValues` answers: whether the night
/// mode is on, whether the high contrast text is on, the number of accent
/// colours (three of the system, one of the theme, or none) and the
/// colours.
pub(crate) fn color_inputs_from_values(values: &[i32]) -> ColorInputs {
    let at = |index: usize| values.get(index).copied().unwrap_or(0);
    let color = |index: usize| at(index) as u32;
    ColorInputs {
        night: at(0) != 0,
        high_contrast: at(1) != 0,
        accents: match at(2) {
            3 => AccentColors::System(color(3), color(4), color(5)),
            1 => AccentColors::Theme(color(3)),
            _ => AccentColors::None,
        },
    }
}

/// Reads what `PlatformHelper.getInputConfigValues` answers: the long press
/// timeout, the multi press timeout or a negative number, whether the
/// context has a view configuration, its scaled double tap slop and scaled
/// touch slop, the density of the display metrics, and the scaled minimum
/// and maximum fling velocities.
pub(crate) fn input_config_from_values(values: &[f32]) -> InputConfig {
    let at = |index: usize| values.get(index).copied().unwrap_or(0.0);
    let has_config = at(2) != 0.0;
    InputConfig {
        long_press_timeout: at(0) as i32,
        multi_press_timeout: (at(1) >= 0.0).then_some(at(1) as i32),
        slops: has_config.then_some((at(3) as i32, at(4) as i32)),
        density: if values.len() > 5 { at(5) } else { 1.0 },
        fling_velocities: (has_config && values.len() > 7).then_some((at(6) as i32, at(7) as i32)),
    }
}

/// Reads what `PlatformHelper.getTextSettingsValues` answers: the font scale, the font weight
/// adjustment, whether the font scale curve is non-linear, and whether animators play. Without an
/// answer the text is normal and animations play.
pub(crate) fn text_settings_from_values(values: &[f32]) -> TextSettings {
    if values.len() < 4 {
        return TextSettings::default();
    }
    TextSettings {
        font_scale: if values[0] > 0.0 { values[0] } else { 1.0 },
        font_weight_adjustment: values[1] as i32,
        nonlinear_font_scale: values[2] != 0.0,
        animators_enabled: values[3] != 0.0,
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests of the settings.
    use super::*;

    struct TestContext {
        colors: Rc<Cell<ColorInputs>>,
        input: Rc<Cell<InputConfig>>,
        language: Rc<RefCell<Option<String>>>,
        registered: Rc<Cell<u32>>,
        text: Rc<Cell<TextSettings>>,
        scaled: Rc<RefCell<Vec<f32>>>,
    }

    struct Fixture {
        colors: Rc<Cell<ColorInputs>>,
        input: Rc<Cell<InputConfig>>,
        language: Rc<RefCell<Option<String>>>,
        registered: Rc<Cell<u32>>,
        text: Rc<Cell<TextSettings>>,
        /// The sizes the system was asked to scale.
        scaled: Rc<RefCell<Vec<f32>>>,
        settings: Rc<AndroidPlatformSettings>,
    }

    /// The curve of the system in the test: the font scale up to 12 scaled pixels, then half of
    /// the growth (a stand-in for the non-linear tables of API 34).
    fn test_curve(size: f32, font_scale: f32) -> f32 {
        if size <= 12.0 {
            size * font_scale
        } else {
            12.0 * font_scale + (size - 12.0) * (1.0 + (font_scale - 1.0) / 2.0)
        }
    }

    impl ISettingsContext for TestContext {
        fn color_inputs(&self) -> ColorInputs {
            self.colors.get()
        }

        fn input_config(&self) -> InputConfig {
            self.input.get()
        }

        fn preferred_application_language(&self) -> Option<String> {
            self.language.borrow().clone()
        }

        fn register_configuration_changed_receiver(&self) {
            self.registered.set(self.registered.get() + 1);
        }

        fn text_settings(&self) -> TextSettings {
            self.text.get()
        }

        fn scale_text_size(&self, size: f32) -> f32 {
            self.scaled.borrow_mut().push(size);
            test_curve(size, self.text.get().font_scale)
        }

        fn api_level(&self) -> i32 {
            34
        }
    }

    fn fixture() -> Fixture {
        let colors = Rc::new(Cell::new(ColorInputs {
            night: false,
            high_contrast: false,
            accents: AccentColors::System(0xff11_2233, 0xff44_5566, 0xff77_8899),
        }));
        let input = Rc::new(Cell::new(InputConfig {
            long_press_timeout: 400,
            multi_press_timeout: Some(300),
            slops: Some((262, 21)),
            density: 2.625,
            fling_velocities: Some((131, 21000)),
        }));
        let language = Rc::new(RefCell::new(Some("pl-PL".to_string())));
        let registered = Rc::new(Cell::new(0));
        let text = Rc::new(Cell::new(TextSettings::default()));
        let scaled = Rc::new(RefCell::new(Vec::new()));
        let settings = AndroidPlatformSettings::new(Some(Box::new(TestContext {
            colors: colors.clone(),
            input: input.clone(),
            language: language.clone(),
            registered: registered.clone(),
            text: text.clone(),
            scaled: scaled.clone(),
        })));
        Fixture { colors, input, language, registered, text, scaled, settings }
    }

    /// The contrast as the accessibility settings answer it.
    fn contrast(settings: &AndroidPlatformSettings) -> PlatformContrast {
        (settings as &dyn IPlatformAccessibilitySettings).contrast()
    }

    fn counter() -> (Rc<Cell<u32>>, Rc<dyn Fn()>) {
        let count = Rc::new(Cell::new(0));
        let handler: Rc<dyn Fn()> = Rc::new({
            let count = count.clone();
            move || count.set(count.get() + 1)
        });
        (count, handler)
    }

    #[test]
    fn without_a_context_the_settings_are_the_defaults() {
        let settings = AndroidPlatformSettings::new(None);
        let base = DefaultPlatformSettings::new();
        assert_eq!(settings.get_color_values(), base.get_color_values());
        assert_eq!(settings.hold_wait_duration(), Duration::from_millis(300));
        assert_eq!(settings.get_double_tap_time(PointerType::Touch), Duration::from_millis(500));
        assert_eq!(settings.get_double_tap_size(PointerType::Touch), Size::new(16.0, 16.0));
        assert_eq!(settings.get_tap_size(PointerType::Pen), Size::new(10.0, 10.0));
        assert_eq!(settings.preferred_application_language(), base.preferred_application_language());
    }

    #[test]
    fn the_values_of_the_context_are_read_and_the_receiver_is_registered() {
        let f = fixture();
        assert_eq!(f.registered.get(), 1);

        let colors = f.settings.get_color_values();
        assert_eq!(colors.theme_variant(), PlatformThemeVariant::Light);
        assert_eq!(colors.contrast_preference(), ColorContrastPreference::NoPreference);
        assert_eq!(colors.accent_color1(), Color::from_argb(0xff, 0x11, 0x22, 0x33));
        assert_eq!(colors.accent_color2(), Color::from_argb(0xff, 0x44, 0x55, 0x66));
        assert_eq!(colors.accent_color3(), Color::from_argb(0xff, 0x77, 0x88, 0x99));

        assert_eq!(f.settings.hold_wait_duration(), Duration::from_millis(400));
        assert_eq!(f.settings.get_double_tap_time(PointerType::Touch), Duration::from_millis(300));
        let double_tap = f64::from(524.0f32 / 2.625f32);
        assert_eq!(f.settings.get_double_tap_size(PointerType::Touch), Size::new(double_tap, double_tap));
        let tap = f64::from(42.0f32 / 2.625f32);
        assert_eq!(f.settings.get_tap_size(PointerType::Touch), Size::new(tap, tap));
        assert_eq!(f.settings.preferred_application_language(), "pl-PL");
    }

    #[test]
    fn a_mouse_has_the_values_of_the_framework() {
        let f = fixture();
        let base = DefaultPlatformSettings::new();
        assert_eq!(f.settings.get_tap_size(PointerType::Mouse), base.get_tap_size(PointerType::Mouse));
        assert_eq!(f.settings.get_double_tap_size(PointerType::Mouse), base.get_double_tap_size(PointerType::Mouse));
        assert_eq!(f.settings.get_double_tap_time(PointerType::Mouse), base.get_double_tap_time(PointerType::Mouse));
    }

    #[test]
    fn a_configuration_change_raises_what_changed_and_only_that() {
        let f = fixture();
        let color_changes = Rc::new(RefCell::new(Vec::new()));
        let language_changes = Rc::new(Cell::new(0));
        let _colors = f.settings.color_values_changed(Rc::new({
            let color_changes = color_changes.clone();
            move |values: &PlatformColorValues| color_changes.borrow_mut().push(*values)
        }));
        let _language = f.settings.preferred_application_language_changed(Rc::new({
            let language_changes = language_changes.clone();
            move || language_changes.set(language_changes.get() + 1)
        }));

        // Nothing changed.
        AndroidPlatformSettings::on_receive();
        assert!(color_changes.borrow().is_empty());
        assert_eq!(language_changes.get(), 0);

        // Night mode and high contrast.
        f.colors.set(ColorInputs { night: true, high_contrast: true, accents: AccentColors::Theme(0xff00_ff00) });
        AndroidPlatformSettings::on_receive();
        assert_eq!(color_changes.borrow().len(), 1);
        let colors = f.settings.get_color_values();
        assert_eq!(colors, color_changes.borrow()[0]);
        assert_eq!(colors.theme_variant(), PlatformThemeVariant::Dark);
        assert_eq!(colors.contrast_preference(), ColorContrastPreference::High);
        assert_eq!(colors.accent_color1(), Color::from_argb(0xff, 0, 0xff, 0));
        // Without a second and a third accent they follow the first.
        assert_eq!(colors.accent_color2(), colors.accent_color1());
        assert_eq!(language_changes.get(), 0);

        // The language, and the density (a display change).
        *f.language.borrow_mut() = Some("de-DE".to_string());
        f.input.set(InputConfig {
            long_press_timeout: 500,
            multi_press_timeout: None,
            slops: None,
            density: 1.0,
            fling_velocities: None,
        });
        AndroidPlatformSettings::on_receive();
        assert_eq!(language_changes.get(), 1);
        assert_eq!(f.settings.preferred_application_language(), "de-DE");
        assert_eq!(f.settings.hold_wait_duration(), Duration::from_millis(500));
        // No multi press timeout below API 31 and no view configuration: the values stay.
        assert_eq!(f.settings.get_double_tap_time(PointerType::Touch), Duration::from_millis(300));
        assert_eq!(color_changes.borrow().len(), 1);

        // An empty language tag is no language: the language of the framework.
        *f.language.borrow_mut() = Some(String::new());
        AndroidPlatformSettings::on_receive();
        assert_eq!(language_changes.get(), 2);
        assert_eq!(
            f.settings.preferred_application_language(),
            DefaultPlatformSettings::new().preferred_application_language()
        );
    }

    #[test]
    fn the_answers_of_the_java_layer_are_read() {
        assert_eq!(
            color_inputs_from_values(&[1, 0, 3, 0xff11_2233u32 as i32, 0xff44_5566u32 as i32, 0xff77_8899u32 as i32]),
            ColorInputs {
                night: true,
                high_contrast: false,
                accents: AccentColors::System(0xff11_2233, 0xff44_5566, 0xff77_8899),
            }
        );
        assert_eq!(
            color_inputs_from_values(&[0, 1, 1, 0xff00_ff00u32 as i32, 0, 0]),
            ColorInputs { night: false, high_contrast: true, accents: AccentColors::Theme(0xff00_ff00) }
        );
        assert_eq!(
            color_inputs_from_values(&[]),
            ColorInputs { night: false, high_contrast: false, accents: AccentColors::None }
        );

        assert_eq!(
            input_config_from_values(&[400.0, 300.0, 1.0, 262.0, 21.0, 2.625]),
            InputConfig {
                long_press_timeout: 400,
                multi_press_timeout: Some(300),
                slops: Some((262, 21)),
                density: 2.625,
                fling_velocities: None,
            }
        );
        assert_eq!(
            input_config_from_values(&[400.0, -1.0, 0.0, 0.0, 0.0, 1.5]),
            InputConfig {
                long_press_timeout: 400,
                multi_press_timeout: None,
                slops: None,
                density: 1.5,
                fling_velocities: None,
            }
        );
        assert_eq!(
            input_config_from_values(&[400.0, 300.0, 1.0, 262.0, 21.0, 2.625, 131.0, 21000.0]),
            InputConfig {
                long_press_timeout: 400,
                multi_press_timeout: Some(300),
                slops: Some((262, 21)),
                density: 2.625,
                fling_velocities: Some((131, 21000)),
            }
        );
        // Without a view configuration there are no fling velocities.
        assert_eq!(input_config_from_values(&[400.0, 300.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0]).fling_velocities, None);
    }

    #[test]
    fn scrolling_has_the_physics_of_the_system_and_its_edge_effect() {
        let f = fixture();
        let scrolling = f.settings.scrolling_info();
        assert!(scrolling.has_context);
        assert_eq!(scrolling.overscroll_effect, AndroidOverscrollEffect::Stretch);

        let settings = AndroidPlatformSettings::new(None);
        assert_eq!(
            settings.scrolling_info(),
            AndroidScrollingInfo {
                has_context: false,
                overscroll_effect: AndroidOverscrollEffect::None,
                fling_velocity_range: None,
            }
        );
    }

    #[test]
    fn the_stretch_replaces_the_glow_on_api_31() {
        assert_eq!(overscroll_effect_of(Some(26)), AndroidOverscrollEffect::Glow);
        assert_eq!(overscroll_effect_of(Some(30)), AndroidOverscrollEffect::Glow);
        assert_eq!(overscroll_effect_of(Some(31)), AndroidOverscrollEffect::Stretch);
        assert_eq!(overscroll_effect_of(Some(36)), AndroidOverscrollEffect::Stretch);
        assert_eq!(overscroll_effect_of(None), AndroidOverscrollEffect::None);
    }

    #[test]
    fn the_fling_velocities_are_in_device_independent_pixels() {
        let f = fixture();
        // 50 and 8000 dp per second at a density of 2.625, as the view configuration scales them.
        let (minimum, maximum) = f.settings.scrolling_info().fling_velocity_range.expect("a view configuration");
        assert!((minimum - 131.0 / 2.625).abs() < 1e-9, "{minimum}");
        assert!((maximum - 8000.0).abs() < 1e-9, "{maximum}");

        // A range whose maximum is below its minimum is no range.
        f.input.set(InputConfig { fling_velocities: Some((900, 100)), ..f.input.get() });
        AndroidPlatformSettings::on_receive();
        assert_eq!(f.settings.scrolling_info().fling_velocity_range, None);
        f.input.set(InputConfig { fling_velocities: Some((100, 16000)), density: 2.0, ..f.input.get() });
        AndroidPlatformSettings::on_receive();
        assert_eq!(f.settings.scrolling_info().fling_velocity_range, Some((50.0, 8000.0)));
    }

    #[test]
    fn normal_text_is_not_scaled_and_animations_play() {
        let f = fixture();
        assert_eq!(f.settings.get_accessibility_values().text_scale_factor, 1.0);
        assert!(!f.settings.get_accessibility_values().bold_text_enabled);
        assert!(f.settings.animations_enabled());
        assert_eq!(contrast(&f.settings), PlatformContrast::Normal);

        let settings = AndroidPlatformSettings::new(None);
        assert_eq!(settings.get_accessibility_values().text_scale_factor, 1.0);
        assert_eq!(settings.text_scale(14.0), 14.0);
        assert!(settings.animations_enabled());
    }

    #[test]
    fn below_api_34_text_grows_by_the_font_scale() {
        let f = fixture();
        f.text.set(TextSettings { font_scale: 1.3, ..TextSettings::default() });
        AndroidPlatformSettings::on_receive();

        assert_eq!(f.settings.get_accessibility_values().text_scale_factor, f64::from(1.3f32));
        assert_eq!(f.settings.text_scale(10.0), 10.0 * f64::from(1.3f32));
        assert_eq!(f.settings.text_scale(40.0), 40.0 * f64::from(1.3f32));
        assert!(f.scaled.borrow().is_empty(), "the linear curve asks nothing of the system");
    }

    #[test]
    fn from_api_34_the_curve_of_the_system_is_asked_once_for_each_size() {
        let f = fixture();
        f.text.set(TextSettings { font_scale: 2.0, nonlinear_font_scale: true, ..TextSettings::default() });
        AndroidPlatformSettings::on_receive();

        assert_eq!(f.settings.get_accessibility_values().text_scale_factor, 2.0);
        assert_eq!(f.settings.text_scale(10.0), 20.0);
        // Large text grows less than small text.
        assert_eq!(f.settings.text_scale(32.0), 24.0 + 20.0 * 1.5);
        assert!(f.settings.text_scale(32.0) / 32.0 < f.settings.text_scale(10.0) / 10.0);
        assert_eq!(f.settings.text_scale(10.0), 20.0);
        assert_eq!(*f.scaled.borrow(), [10.0, 32.0]);

        // A new font scale empties the cache.
        f.text.set(TextSettings { font_scale: 1.5, nonlinear_font_scale: true, ..TextSettings::default() });
        AndroidPlatformSettings::on_receive();
        assert_eq!(f.settings.text_scale(10.0), 15.0);
        assert_eq!(*f.scaled.borrow(), [10.0, 32.0, 10.0]);

        // Sizes of 0 or less are not asked for.
        assert_eq!(f.settings.text_scale(0.0), 0.0);
        assert_eq!(f.scaled.borrow().len(), 3);
    }

    #[test]
    fn the_cache_of_the_curve_is_bounded() {
        let f = fixture();
        f.text.set(TextSettings { font_scale: 2.0, nonlinear_font_scale: true, ..TextSettings::default() });
        AndroidPlatformSettings::on_receive();
        for size in 1..=TEXT_SIZE_CACHE_LIMIT + 10 {
            f.settings.text_scale(size as f64);
        }
        assert!(f.settings.text_sizes.borrow().len() <= TEXT_SIZE_CACHE_LIMIT);
        assert_eq!(f.scaled.borrow().len(), TEXT_SIZE_CACHE_LIMIT + 10);
    }

    #[test]
    fn the_font_scale_and_bold_text_raise_the_accessibility_settings_change() {
        let f = fixture();
        let (accessibility_changes, handler) = counter();
        let _accessibility = f.settings.accessibility_settings_changed(handler);

        AndroidPlatformSettings::on_receive();
        assert_eq!(accessibility_changes.get(), 0);

        f.text.set(TextSettings { font_scale: 1.15, ..TextSettings::default() });
        AndroidPlatformSettings::on_receive();
        assert_eq!(accessibility_changes.get(), 1);

        // Bold text: the font weight adjustment of the configuration (API 31).
        f.text.set(TextSettings { font_scale: 1.15, font_weight_adjustment: 300, ..TextSettings::default() });
        AndroidPlatformSettings::on_receive();
        assert_eq!(accessibility_changes.get(), 2);
        assert!(f.settings.get_accessibility_values().bold_text_enabled);

        // The same settings again raise nothing.
        AndroidPlatformSettings::on_receive();
        assert_eq!(accessibility_changes.get(), 2);

        // A negative adjustment (lighter text) is not bold text.
        f.text.set(TextSettings { font_scale: 1.15, font_weight_adjustment: -100, ..TextSettings::default() });
        AndroidPlatformSettings::on_receive();
        assert_eq!(accessibility_changes.get(), 3);
        assert!(!f.settings.get_accessibility_values().bold_text_enabled);
    }

    #[test]
    fn removing_animations_raises_the_accessibility_settings_change() {
        let f = fixture();
        let (accessibility_changes, handler) = counter();
        let _accessibility = f.settings.accessibility_settings_changed(handler);

        f.text.set(TextSettings { animators_enabled: false, ..TextSettings::default() });
        AndroidPlatformSettings::on_receive();
        assert!(!f.settings.animations_enabled());
        assert_eq!(accessibility_changes.get(), 1);
        assert_eq!(f.settings.get_accessibility_values().text_scale_factor, 1.0);

        f.text.set(TextSettings::default());
        AndroidPlatformSettings::on_receive();
        assert!(f.settings.animations_enabled());
        assert_eq!(accessibility_changes.get(), 2);
    }

    #[test]
    fn high_contrast_text_is_more_contrast() {
        let f = fixture();
        let (accessibility_changes, handler) = counter();
        let _accessibility = f.settings.accessibility_settings_changed(handler);

        f.colors.set(ColorInputs { high_contrast: true, ..f.colors.get() });
        AndroidPlatformSettings::on_receive();
        assert_eq!(contrast(&f.settings), PlatformContrast::More);
        assert_eq!(accessibility_changes.get(), 1);

        // A change of another colour value alone is no contrast change.
        f.colors.set(ColorInputs { night: true, ..f.colors.get() });
        AndroidPlatformSettings::on_receive();
        assert_eq!(accessibility_changes.get(), 1);

        f.colors.set(ColorInputs { high_contrast: false, ..f.colors.get() });
        AndroidPlatformSettings::on_receive();
        assert_eq!(contrast(&f.settings), PlatformContrast::Normal);
        assert_eq!(accessibility_changes.get(), 2);
    }

    #[test]
    fn the_text_settings_of_the_java_layer_are_read() {
        assert_eq!(
            text_settings_from_values(&[1.3, 300.0, 1.0, 0.0]),
            TextSettings {
                font_scale: 1.3,
                font_weight_adjustment: 300,
                nonlinear_font_scale: true,
                animators_enabled: false,
            }
        );
        assert_eq!(
            text_settings_from_values(&[0.85, 0.0, 0.0, 1.0]),
            TextSettings {
                font_scale: 0.85,
                font_weight_adjustment: 0,
                nonlinear_font_scale: false,
                animators_enabled: true,
            }
        );
        assert_eq!(text_settings_from_values(&[]), TextSettings::default());
        assert_eq!(text_settings_from_values(&[0.0, 0.0, 0.0, 1.0]).font_scale, 1.0);
    }
}
