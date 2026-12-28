//! [`BloodTheme`]: WinUI 3 control styles layered with the official Blood programming language
//! (`https://blood-lang.org/`) colour palette, sharp industrial radii, brand style classes, and
//! bundled WOFF2 web typography.

use crate::fonts::{
    register_blood_fonts, BLOOD_HEADING_FONT_FAMILY, BLOOD_MONO_FONT_FAMILY, BLOOD_UI_FONT_FAMILY,
    BLOOD_WORDMARK_FONT_FAMILY,
};
use crate::palette::{BloodPalette, BLOOD_DROP_ICON_PATH_DATA, BLOOD_DROP_PATH_DATA};
use ferroui_base::controls::{
    IResourceNode, IResourceProvider, ResourceDictionary, ResourceHostRef, ResourceKey, ResourceValue,
    ResourcesChangedEventArgs,
};
use ferroui_base::media::{Color, FontFamily, FontManager, FontWeight, SolidColorBrush};
use ferroui_base::metadata::into_markup_value;
use ferroui_base::reactive::IDisposable;
use ferroui_base::styling::{IStyle, Selectors, Setter, Style, Styles, ThemeVariant};
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_properties, instantiate, BoxedValue, CornerRadius, DirectProperty,
    FerroLocator, FerroObject, FerroObjectImpl, FerroObjectImplExt, FerroProperty, FerroPropertyChangedEventArgs,
    LocatorExtensions, Ref, Thickness,
};
use ferroui_controls::{Application, Border, Decorator, TextBlock};
use ferroui_themes_winui::{DensityStyle, WinUITheme};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// WinUI 3 theme styled after the official Blood programming language (`blood-lang.org`).
///
/// Wraps [`WinUITheme`] (inheriting every WinUI 3 control template, state transition, focus
/// adorner, and density mode) and layers Blood's Dark (`Obsidian Ink`), Light (`Archival Paper`),
/// and `HighContrast` theme dictionaries plus Blood's exact WOFF2 web typography (`Anton`,
/// `OpenMono Cond`, `OpenMono Kinky`, `Open Mono`, and `IBM Plex Mono`).
#[repr(C)]
pub struct BloodTheme {
    base: Styles,
    winui: Ref<WinUITheme>,
    overrides: Ref<ResourceDictionary>,
    accent_override: Cell<Option<Color>>,
    dark_dict: RefCell<Ref<ResourceDictionary>>,
    light_dict: RefCell<Ref<ResourceDictionary>>,
    hc_dict: RefCell<Ref<ResourceDictionary>>,
}

ferro_class!(BloodTheme: Styles);
ferro_class_info!(BloodTheme {
    new: BloodTheme::new,
    interfaces: [
        Rc<dyn IStyle> => BloodTheme::style_of,
        Rc<dyn IResourceProvider> => BloodTheme::resource_provider_of,
    ],
});

impl FerroObjectImpl for BloodTheme {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        if change.property() == Self::density_style_property().as_property() {
            if let Some(owner) = this.owner() {
                owner.notify_hosted_resources_changed(ResourcesChangedEventArgs::create());
            }
        }
    }
}

ferro_properties! {
    impl BloodTheme {
        /// Defines the `DensityStyle` property forwarded to the underlying [`WinUITheme`].
        pub fn density_style_property() -> DirectProperty<BloodTheme, DensityStyle> {
            FerroProperty::register_direct::<BloodTheme, _>(
                "DensityStyle",
                |o| o.density_style(),
                Some(|o, v| o.set_density_style(v)),
                DensityStyle::Normal,
            )
        }
    }
}

fn boxed_color(color: Color) -> ResourceValue {
    into_markup_value(color)
}

fn boxed_brush(color: Color) -> ResourceValue {
    let brush: Ref<FerroObject> = SolidColorBrush::with_color(color).upcast();
    Some(Rc::new(brush) as BoxedValue)
}

fn boxed_brush_opacity(color: Color, opacity: f64) -> ResourceValue {
    let brush: Ref<FerroObject> = SolidColorBrush::with_color_and_opacity(color, opacity).upcast();
    Some(Rc::new(brush) as BoxedValue)
}

fn set_color_and_brush(dict: &ResourceDictionary, base_key: &str, color: Color) {
    dict.set(base_key, boxed_color(color));
    dict.set(format!("{base_key}Brush"), boxed_brush(color));
}

fn populate_variant_dictionary(dict: &ResourceDictionary, p: &BloodPalette, accent_override: Option<Color>) {
    let (accent, accent_l1, accent_l2, accent_l3, accent_d1, accent_d2, accent_d3) = match accent_override {
        Some(custom) => {
            let (d1, d2, d3, l1, l2, l3) = ferroui_themes_winui::accents::SystemAccentColors::calculate_accent_shades(custom);
            (custom, l1, l2, l3, d1, d2, d3)
        }
        None => (
            p.accent,
            p.accent_light1,
            p.accent_light2,
            p.accent_light3,
            p.accent_dark1,
            p.accent_dark2,
            p.accent_dark3,
        ),
    };

    // --- System accent shades (override WinUI SystemAccentColors) ---
    dict.set("SystemAccentColor", boxed_color(accent));
    dict.set("SystemAccentColorLight1", boxed_color(accent_l1));
    dict.set("SystemAccentColorLight2", boxed_color(accent_l2));
    dict.set("SystemAccentColorLight3", boxed_color(accent_l3));
    dict.set("SystemAccentColorDark1", boxed_color(accent_d1));
    dict.set("SystemAccentColorDark2", boxed_color(accent_d2));
    dict.set("SystemAccentColorDark3", boxed_color(accent_d3));

    // --- Blood semantic brand tokens ---
    dict.set("BloodGroundColor", boxed_color(p.ground));
    dict.set("BloodGroundBrush", boxed_brush(p.ground));
    dict.set("BloodSurfaceColor", boxed_color(p.surface));
    dict.set("BloodSurfaceBrush", boxed_brush(p.surface));
    dict.set("BloodElevatedSurfaceColor", boxed_color(p.surface_elevated));
    dict.set("BloodElevatedSurfaceBrush", boxed_brush(p.surface_elevated));
    dict.set("BloodAccentColor", boxed_color(accent));
    dict.set("BloodAccentBrush", boxed_brush(accent));
    dict.set("BloodAccentHoverBrush", boxed_brush(accent_l1));
    dict.set("BloodAccentPressedBrush", boxed_brush(accent_d1));
    dict.set("BloodAccentSubtleBrush", boxed_brush(p.accent_subtle_bg));
    dict.set("BloodDangerColor", boxed_color(p.danger));
    dict.set("BloodDangerBrush", boxed_brush(p.danger));
    dict.set("BloodRuleColor", boxed_color(p.border_default));
    dict.set("BloodRuleBrush", boxed_brush(p.border_default));
    dict.set("BloodStrongRuleBrush", boxed_brush(p.border_strong));
    dict.set("BloodInkColor", boxed_color(p.text_primary));
    dict.set("BloodInkBrush", boxed_brush(p.text_primary));
    dict.set("BloodInkMutedBrush", boxed_brush(p.text_secondary));
    dict.set("BloodInkSubtleBrush", boxed_brush(p.text_tertiary));
    dict.set("BloodStampBackgroundBrush", boxed_brush(accent));
    dict.set("BloodStampForegroundBrush", boxed_brush(p.stamp_foreground));

    // --- WinUI 3 Page & Surface Foundation ---
    set_color_and_brush(dict, "SolidBackgroundFillColorBase", p.ground);
    set_color_and_brush(dict, "SolidBackgroundFillColorSecondary", p.ground_secondary);
    set_color_and_brush(dict, "SolidBackgroundFillColorTertiary", p.surface);
    set_color_and_brush(dict, "SolidBackgroundFillColorQuarternary", p.surface_elevated);
    set_color_and_brush(dict, "SolidBackgroundFillColorQuinary", p.control_fill);
    set_color_and_brush(dict, "SolidBackgroundFillColorSenary", p.control_fill_hover);
    set_color_and_brush(dict, "SolidBackgroundFillColorBaseAlt", p.ground_alt);
    dict.set("ApplicationPageBackgroundThemeBrush", boxed_brush(p.ground));

    set_color_and_brush(dict, "CardBackgroundFillColorDefault", p.surface);
    set_color_and_brush(dict, "CardBackgroundFillColorSecondary", p.ground_secondary);
    set_color_and_brush(dict, "CardBackgroundFillColorTertiary", p.surface_elevated);
    set_color_and_brush(dict, "LayerFillColorDefault", p.surface);
    set_color_and_brush(dict, "LayerFillColorAlt", p.surface_elevated);
    set_color_and_brush(dict, "LayerOnAcrylicFillColorDefault", p.surface);
    set_color_and_brush(dict, "LayerOnMicaBaseAltFillColorDefault", p.surface);
    set_color_and_brush(dict, "LayerOnMicaBaseAltFillColorSecondary", p.control_fill);
    set_color_and_brush(dict, "LayerOnMicaBaseAltFillColorTertiary", p.surface_elevated);
    dict.set("AcrylicInAppFillColorDefaultBrush", boxed_brush(p.surface_elevated));
    dict.set("AcrylicBackgroundFillColorDefaultBrush", boxed_brush(p.surface_elevated));

    // --- WinUI 3 Typography & Ink ---
    set_color_and_brush(dict, "TextFillColorPrimary", p.text_primary);
    set_color_and_brush(dict, "TextFillColorSecondary", p.text_secondary);
    set_color_and_brush(dict, "TextFillColorTertiary", p.text_tertiary);
    set_color_and_brush(dict, "TextFillColorDisabled", p.text_disabled);
    set_color_and_brush(dict, "TextFillColorInverse", p.text_inverse);
    dict.set("DefaultTextForegroundThemeBrush", boxed_brush(p.text_primary));
    dict.set("AccentTextFillColorPrimaryBrush", boxed_brush(accent_l2));
    dict.set("AccentTextFillColorSecondaryBrush", boxed_brush(accent_l3));
    dict.set("AccentTextFillColorTertiaryBrush", boxed_brush(accent_l1));
    set_color_and_brush(dict, "AccentTextFillColorDisabled", p.text_disabled);
    set_color_and_brush(dict, "TextOnAccentFillColorPrimary", p.text_on_accent);
    set_color_and_brush(dict, "TextOnAccentFillColorSecondary", p.text_on_accent_secondary);
    set_color_and_brush(dict, "TextOnAccentFillColorDisabled", p.text_on_accent_disabled);
    set_color_and_brush(dict, "TextOnAccentFillColorSelectedText", p.text_on_accent);

    // --- WinUI 3 Control Fills ---
    set_color_and_brush(dict, "ControlFillColorDefault", p.control_fill);
    set_color_and_brush(dict, "ControlFillColorSecondary", p.control_fill_hover);
    set_color_and_brush(dict, "ControlFillColorTertiary", p.control_fill_pressed);
    set_color_and_brush(dict, "ControlFillColorQuarternary", p.control_fill);
    set_color_and_brush(dict, "ControlFillColorDisabled", p.control_fill_disabled);
    set_color_and_brush(dict, "ControlFillColorInputActive", p.input_active);
    set_color_and_brush(dict, "ControlSolidFillColorDefault", p.control_solid);
    set_color_and_brush(dict, "ControlStrongFillColorDefault", p.control_strong);
    set_color_and_brush(dict, "ControlStrongFillColorDisabled", p.control_strong_disabled);
    set_color_and_brush(dict, "SubtleFillColorSecondary", p.subtle_hover);
    set_color_and_brush(dict, "SubtleFillColorTertiary", p.subtle_pressed);
    set_color_and_brush(dict, "ControlAltFillColorSecondary", p.surface);
    set_color_and_brush(dict, "ControlAltFillColorTertiary", p.control_fill_hover);
    set_color_and_brush(dict, "ControlAltFillColorQuarternary", p.control_fill_pressed);

    // --- WinUI 3 Accent Fills ---
    dict.set("AccentFillColorDefaultBrush", boxed_brush(accent));
    dict.set("AccentFillColorSecondaryBrush", boxed_brush(accent_l1));
    dict.set("AccentFillColorTertiaryBrush", boxed_brush(accent_d1));
    dict.set("AccentFillColorSelectedTextBackgroundBrush", boxed_brush(accent));
    set_color_and_brush(dict, "AccentFillColorDisabled", p.control_fill_disabled);
    dict.set("SystemControlHighlightAccentBrush", boxed_brush(accent));
    dict.set("SystemControlBackgroundAccentBrush", boxed_brush(accent));
    dict.set("SystemControlHighlightListAccentVeryHighBrush", boxed_brush_opacity(accent, 0.9));
    dict.set("SystemControlHighlightListAccentMediumLowBrush", boxed_brush_opacity(accent, 0.75));

    // --- WinUI 3 Borders, Strokes & Focus Visuals ---
    set_color_and_brush(dict, "ControlStrokeColorDefault", p.border_default);
    set_color_and_brush(dict, "ControlStrokeColorSecondary", p.border_secondary);
    set_color_and_brush(dict, "ControlStrokeColorOnAccentDefault", accent_l1);
    set_color_and_brush(dict, "ControlStrokeColorOnAccentSecondary", accent_d1);
    set_color_and_brush(dict, "ControlStrokeColorOnAccentTertiary", accent_d2);
    set_color_and_brush(dict, "ControlStrokeColorOnAccentDisabled", p.border_default);
    set_color_and_brush(dict, "ControlStrongStrokeColorDefault", p.border_strong);
    set_color_and_brush(dict, "ControlStrongStrokeColorDisabled", p.control_strong_disabled);
    set_color_and_brush(dict, "CardStrokeColorDefault", p.card_stroke);
    set_color_and_brush(dict, "CardStrokeColorDefaultSolid", p.card_stroke);
    set_color_and_brush(dict, "SurfaceStrokeColorDefault", p.border_default);
    set_color_and_brush(dict, "SurfaceStrokeColorFlyout", p.border_secondary);
    set_color_and_brush(dict, "DividerStrokeColorDefault", p.divider);
    set_color_and_brush(dict, "FocusStrokeColorOuter", p.focus_outer);
    set_color_and_brush(dict, "FocusStrokeColorInner", p.focus_inner);
    dict.set("SystemControlFocusVisualPrimaryBrush", boxed_brush(p.focus_outer));
    dict.set("SystemControlFocusVisualSecondaryBrush", boxed_brush(p.focus_inner));
    dict.set("ControlElevationBorderBrush", boxed_brush(p.border_default));
    dict.set("CircleElevationBorderBrush", boxed_brush(p.border_secondary));
    dict.set("AccentControlElevationBorderBrush", boxed_brush(accent_l1));

    // --- WinUI 3 Semantic Status ---
    dict.set("SystemFillColorAttentionBrush", boxed_brush(accent));
    set_color_and_brush(dict, "SystemFillColorSuccess", p.success);
    set_color_and_brush(dict, "SystemFillColorSuccessBackground", p.success_bg);
    set_color_and_brush(dict, "SystemFillColorCaution", p.caution);
    set_color_and_brush(dict, "SystemFillColorCautionBackground", p.caution_bg);
    set_color_and_brush(dict, "SystemFillColorCritical", p.critical);
    set_color_and_brush(dict, "SystemFillColorCriticalBackground", p.critical_bg);

    // --- WinUI 3 Control-Level Aliases (resolved via DynamicResource in WinUI templates) ---
    // Button
    dict.set("ButtonBackground", boxed_brush(p.control_fill));
    dict.set("ButtonBackgroundPointerOver", boxed_brush(p.control_fill_hover));
    dict.set("ButtonBackgroundPressed", boxed_brush(p.control_fill_pressed));
    dict.set("ButtonBackgroundDisabled", boxed_brush(p.control_fill_disabled));
    dict.set("ButtonForeground", boxed_brush(p.text_primary));
    dict.set("ButtonForegroundPointerOver", boxed_brush(p.text_primary));
    dict.set("ButtonForegroundPressed", boxed_brush(p.text_secondary));
    dict.set("ButtonForegroundDisabled", boxed_brush(p.text_disabled));
    dict.set("ButtonBorderBrush", boxed_brush(p.border_default));
    dict.set("ButtonBorderBrushPointerOver", boxed_brush(p.border_secondary));
    dict.set("ButtonBorderBrushPressed", boxed_brush(accent));
    dict.set("ButtonBorderBrushDisabled", boxed_brush(p.divider));

    dict.set("AccentButtonBackground", boxed_brush(accent));
    dict.set("AccentButtonBackgroundPointerOver", boxed_brush(accent_l1));
    dict.set("AccentButtonBackgroundPressed", boxed_brush(accent_d1));
    dict.set("AccentButtonBackgroundDisabled", boxed_brush(p.control_fill_disabled));
    dict.set("AccentButtonForeground", boxed_brush(p.text_on_accent));
    dict.set("AccentButtonForegroundPointerOver", boxed_brush(p.text_on_accent));
    dict.set("AccentButtonForegroundPressed", boxed_brush(p.text_on_accent_secondary));
    dict.set("AccentButtonForegroundDisabled", boxed_brush(p.text_disabled));
    dict.set("AccentButtonBorderBrush", boxed_brush(accent_l1));
    dict.set("AccentButtonBorderBrushPointerOver", boxed_brush(accent_l2));
    dict.set("AccentButtonBorderBrushPressed", boxed_brush(accent_d1));
    dict.set("AccentButtonBorderBrushDisabled", boxed_brush(p.divider));

    dict.set("SubtleButtonForeground", boxed_brush(p.text_primary));
    dict.set("SubtleButtonForegroundPointerOver", boxed_brush(p.text_primary));
    dict.set("SubtleButtonForegroundPressed", boxed_brush(p.text_secondary));
    dict.set("SubtleButtonForegroundDisabled", boxed_brush(p.text_disabled));
    dict.set("SubtleButtonBackgroundPointerOver", boxed_brush(p.subtle_hover));
    dict.set("SubtleButtonBackgroundPressed", boxed_brush(p.subtle_pressed));

    // ToggleButton & RepeatButton
    dict.set("ToggleButtonBackground", boxed_brush(p.control_fill));
    dict.set("ToggleButtonBackgroundPointerOver", boxed_brush(p.control_fill_hover));
    dict.set("ToggleButtonBackgroundPressed", boxed_brush(p.control_fill_pressed));
    dict.set("ToggleButtonBackgroundChecked", boxed_brush(accent));
    dict.set("ToggleButtonBackgroundCheckedPointerOver", boxed_brush(accent_l1));
    dict.set("ToggleButtonBackgroundCheckedPressed", boxed_brush(accent_d1));
    dict.set("ToggleButtonForeground", boxed_brush(p.text_primary));
    dict.set("ToggleButtonForegroundChecked", boxed_brush(p.text_on_accent));
    dict.set("ToggleButtonBorderBrush", boxed_brush(p.border_default));
    dict.set("ToggleButtonBorderBrushChecked", boxed_brush(accent_l1));

    // TextBox / TextControl
    dict.set("TextControlBackground", boxed_brush(p.input_active));
    dict.set("TextControlBackgroundPointerOver", boxed_brush(p.control_fill));
    dict.set("TextControlBackgroundFocused", boxed_brush(p.input_active));
    dict.set("TextControlBackgroundDisabled", boxed_brush(p.control_fill_disabled));
    dict.set("TextControlBorderBrush", boxed_brush(p.border_default));
    dict.set("TextControlBorderBrushPointerOver", boxed_brush(p.border_secondary));
    dict.set("TextControlBorderBrushFocused", boxed_brush(accent));
    dict.set("TextControlBorderBrushDisabled", boxed_brush(p.divider));
    dict.set("TextControlElevationBorderBrush", boxed_brush(p.border_default));
    dict.set("TextControlElevationBorderFocusedBrush", boxed_brush(accent));
    dict.set("TextControlForeground", boxed_brush(p.text_primary));
    dict.set("TextControlForegroundPointerOver", boxed_brush(p.text_primary));
    dict.set("TextControlForegroundFocused", boxed_brush(p.text_primary));
    dict.set("TextControlForegroundDisabled", boxed_brush(p.text_disabled));
    dict.set("TextControlPlaceholderForeground", boxed_brush(p.text_tertiary));
    dict.set("TextControlPlaceholderForegroundPointerOver", boxed_brush(p.text_secondary));
    dict.set("TextControlPlaceholderForegroundFocused", boxed_brush(p.text_tertiary));
    dict.set("TextControlPlaceholderForegroundDisabled", boxed_brush(p.text_disabled));
    dict.set("TextControlSelectionHighlightColor", boxed_brush(accent));
    dict.set("TextControlHeaderForeground", boxed_brush(p.text_secondary));

    // Slider
    dict.set("SliderThumbBackground", boxed_brush(accent));
    dict.set("SliderThumbBackgroundPointerOver", boxed_brush(accent_l1));
    dict.set("SliderThumbBackgroundPressed", boxed_brush(accent_l2));
    dict.set("SliderThumbBackgroundDisabled", boxed_brush(p.control_strong_disabled));
    dict.set("SliderThumbBorderBrush", boxed_brush(p.border_secondary));
    dict.set("SliderOuterThumbBackground", boxed_brush(p.control_solid));
    dict.set("SliderTrackFill", boxed_brush(p.border_secondary));
    dict.set("SliderTrackFillPointerOver", boxed_brush(p.border_strong));
    dict.set("SliderTrackFillPressed", boxed_brush(p.border_strong));
    dict.set("SliderTrackFillDisabled", boxed_brush(p.control_strong_disabled));
    dict.set("SliderTrackValueFill", boxed_brush(accent));
    dict.set("SliderTrackValueFillPointerOver", boxed_brush(accent_l1));
    dict.set("SliderTrackValueFillPressed", boxed_brush(accent_l2));
    dict.set("SliderTrackValueFillDisabled", boxed_brush(p.control_strong_disabled));
    dict.set("SliderHeaderForeground", boxed_brush(p.text_primary));
    dict.set("SliderTickBarFill", boxed_brush(p.border_strong));

    // ProgressBar & ProgressRing
    dict.set("ProgressBarForeground", boxed_brush(accent));
    dict.set("ProgressBarBackground", boxed_brush(p.border_default));
    dict.set("ProgressBarBorderBrush", boxed_brush(p.border_default));
    dict.set("ProgressRingForeground", boxed_brush(accent));
    dict.set("ProgressRingBackground", boxed_brush(p.border_default));

    // ComboBox & ComboBoxItem
    dict.set("ComboBoxBackground", boxed_brush(p.control_fill));
    dict.set("ComboBoxBackgroundPointerOver", boxed_brush(p.control_fill_hover));
    dict.set("ComboBoxBackgroundPressed", boxed_brush(p.control_fill_pressed));
    dict.set("ComboBoxBackgroundDisabled", boxed_brush(p.control_fill_disabled));
    dict.set("ComboBoxBackgroundUnfocused", boxed_brush(p.control_fill));
    dict.set("ComboBoxBackgroundFocused", boxed_brush(p.control_fill));
    dict.set("ComboBoxBackgroundBorderBrushFocused", boxed_brush(accent));
    dict.set("ComboBoxBackgroundBorderBrushUnfocused", boxed_brush(p.border_default));
    dict.set("ComboBoxForeground", boxed_brush(p.text_primary));
    dict.set("ComboBoxForegroundPointerOver", boxed_brush(p.text_primary));
    dict.set("ComboBoxForegroundPressed", boxed_brush(p.text_secondary));
    dict.set("ComboBoxForegroundDisabled", boxed_brush(p.text_disabled));
    dict.set("ComboBoxForegroundFocused", boxed_brush(p.text_primary));
    dict.set("ComboBoxBorderBrush", boxed_brush(p.border_default));
    dict.set("ComboBoxBorderBrushPointerOver", boxed_brush(p.border_secondary));
    dict.set("ComboBoxBorderBrushPressed", boxed_brush(accent));
    dict.set("ComboBoxBorderBrushDisabled", boxed_brush(p.divider));
    dict.set("ComboBoxDropDownGlyphForeground", boxed_brush(p.text_secondary));
    dict.set("ComboBoxDropDownForeground", boxed_brush(p.text_primary));
    dict.set("ComboBoxDropDownBackground", boxed_brush(p.surface_elevated));
    dict.set("ComboBoxDropDownBorderBrush", boxed_brush(p.border_secondary));
    dict.set("ComboBoxItemForeground", boxed_brush(p.text_primary));
    dict.set("ComboBoxItemForegroundPointerOver", boxed_brush(p.text_primary));
    dict.set("ComboBoxItemForegroundSelected", boxed_brush(p.text_primary));
    dict.set("ComboBoxItemBackgroundPointerOver", boxed_brush(p.subtle_hover));
    dict.set("ComboBoxItemBackgroundPressed", boxed_brush(p.subtle_pressed));
    dict.set("ComboBoxItemBackgroundSelected", boxed_brush(p.accent_subtle_bg));
    dict.set("ComboBoxItemBackgroundSelectedPointerOver", boxed_brush(p.subtle_pressed));
    dict.set("ComboBoxItemPillFillBrush", boxed_brush(accent));

    // CheckBox
    dict.set("CheckBoxForegroundUnchecked", boxed_brush(p.text_primary));
    dict.set("CheckBoxForegroundChecked", boxed_brush(p.text_primary));
    dict.set("CheckBoxCheckBackgroundFillUnchecked", boxed_brush(p.input_active));
    dict.set("CheckBoxCheckBackgroundStrokeUnchecked", boxed_brush(p.border_strong));
    dict.set("CheckBoxCheckBackgroundFillChecked", boxed_brush(accent));
    dict.set("CheckBoxCheckBackgroundFillCheckedPointerOver", boxed_brush(accent_l1));
    dict.set("CheckBoxCheckBackgroundFillCheckedPressed", boxed_brush(accent_d1));
    dict.set("CheckBoxCheckBackgroundStrokeChecked", boxed_brush(accent));
    dict.set("CheckBoxCheckGlyphForegroundChecked", boxed_brush(p.text_on_accent));

    // ToggleSwitch
    dict.set("ToggleSwitchFillOn", boxed_brush(accent));
    dict.set("ToggleSwitchFillOnPointerOver", boxed_brush(accent_l1));
    dict.set("ToggleSwitchFillOnPressed", boxed_brush(accent_d1));
    dict.set("ToggleSwitchStrokeOn", boxed_brush(accent));
    dict.set("ToggleSwitchFillOff", boxed_brush(p.input_active));
    dict.set("ToggleSwitchStrokeOff", boxed_brush(p.border_strong));
    dict.set("ToggleSwitchKnobFillOn", boxed_brush(p.text_on_accent));
    dict.set("ToggleSwitchKnobFillOff", boxed_brush(p.text_secondary));
    dict.set("ToggleSwitchContentForeground", boxed_brush(p.text_primary));
    dict.set("ToggleSwitchHeaderForeground", boxed_brush(p.text_secondary));

    // ListBoxItem / ScrollBar / Flyout
    dict.set("ListViewItemForeground", boxed_brush(p.text_primary));
    dict.set("ListViewItemBackgroundPointerOver", boxed_brush(p.subtle_hover));
    dict.set("ListViewItemBackgroundSelected", boxed_brush(p.accent_subtle_bg));
    dict.set("ListViewItemSelectionIndicatorBrush", boxed_brush(accent));
    dict.set("ScrollBarThumbFill", boxed_brush(p.border_strong));
    dict.set("ScrollBarThumbFillPointerOver", boxed_brush(accent_l1));
    dict.set("ScrollBarThumbFillPressed", boxed_brush(accent));
    dict.set("ScrollBarTrackFill", boxed_brush(p.ground_secondary));
    dict.set("FlyoutPresenterBackground", boxed_brush(p.surface_elevated));
    dict.set("FlyoutBorderThemeBrush", boxed_brush(p.border_secondary));
    dict.set("ToolTipBackground", boxed_brush(p.surface_elevated));
    dict.set("ToolTipBorderBrush", boxed_brush(p.border_secondary));
    dict.set("ToolTipForeground", boxed_brush(p.text_primary));
}

fn build_overrides_dictionary(
    accent_override: Option<Color>,
) -> (Ref<ResourceDictionary>, Ref<ResourceDictionary>, Ref<ResourceDictionary>, Ref<ResourceDictionary>) {
    let root = ResourceDictionary::new();

    // --- Typography tokens (exact `blood-lang.org` WOFF2 web font stack) ---
    let ui_font = FontFamily::parse(BLOOD_UI_FONT_FAMILY).unwrap_or_else(|_| FontFamily::new(BLOOD_UI_FONT_FAMILY));
    let wordmark_font =
        FontFamily::parse(BLOOD_WORDMARK_FONT_FAMILY).unwrap_or_else(|_| FontFamily::new(BLOOD_WORDMARK_FONT_FAMILY));
    let heading_font =
        FontFamily::parse(BLOOD_HEADING_FONT_FAMILY).unwrap_or_else(|_| FontFamily::new(BLOOD_HEADING_FONT_FAMILY));
    let mono_font =
        FontFamily::parse(BLOOD_MONO_FONT_FAMILY).unwrap_or_else(|_| FontFamily::new(BLOOD_MONO_FONT_FAMILY));

    root.set("ContentControlThemeFontFamily", into_markup_value(ui_font.clone()));
    root.set("PivotHeaderItemFontFamily", into_markup_value(heading_font.clone()));
    root.set("PivotTitleFontFamily", into_markup_value(wordmark_font.clone()));
    root.set("BloodWordmarkFontFamily", into_markup_value(wordmark_font));
    root.set("BloodHeadingFontFamily", into_markup_value(heading_font));
    root.set("BloodBodyFontFamily", into_markup_value(ui_font));
    root.set("BloodMonoFontFamily", into_markup_value(mono_font));

    // --- Blood industrial sizing & geometry ---
    root.set("ControlContentThemeFontSize", into_markup_value(13.5_f64));
    root.set("ContentControlFontSize", into_markup_value(13.5_f64));
    root.set("ControlCornerRadius", into_markup_value(CornerRadius::uniform(3.0)));
    root.set("OverlayCornerRadius", into_markup_value(CornerRadius::uniform(4.0)));
    root.set("ProgressBarMinHeight", into_markup_value(5.0_f64));
    root.set("ProgressBarTrackHeight", into_markup_value(4.0_f64));
    root.set("ProgressBarCornerRadius", into_markup_value(CornerRadius::uniform(2.0)));
    root.set("ProgressBarTrackCornerRadius", into_markup_value(CornerRadius::uniform(2.0)));
    root.set("BloodDropPathData", into_markup_value(BLOOD_DROP_PATH_DATA.to_owned()));
    root.set("BloodDropIconPathData", into_markup_value(BLOOD_DROP_ICON_PATH_DATA.to_owned()));

    // --- ThemeDictionaries (Default = Dark, Dark, Light, HighContrast) ---
    let dark_dict = ResourceDictionary::new();
    populate_variant_dictionary(&dark_dict, &BloodPalette::DARK, accent_override);

    let light_dict = ResourceDictionary::new();
    populate_variant_dictionary(&light_dict, &BloodPalette::LIGHT, accent_override);

    let hc_dict = ResourceDictionary::new();
    populate_variant_dictionary(&hc_dict, &BloodPalette::HIGH_CONTRAST, accent_override);

    root.add_theme_dictionary(ThemeVariant::default(), dark_dict.clone());
    root.add_theme_dictionary(ThemeVariant::dark(), dark_dict.clone());
    root.add_theme_dictionary(ThemeVariant::light(), light_dict.clone());
    root.add_theme_dictionary(WinUITheme::high_contrast(), hc_dict.clone());

    (root, dark_dict, light_dict, hc_dict)
}

fn add_blood_style_classes(styles: &Styles) {
    let wordmark_font =
        FontFamily::parse(BLOOD_WORDMARK_FONT_FAMILY).unwrap_or_else(|_| FontFamily::new(BLOOD_WORDMARK_FONT_FAMILY));
    let heading_font =
        FontFamily::parse(BLOOD_HEADING_FONT_FAMILY).unwrap_or_else(|_| FontFamily::new(BLOOD_HEADING_FONT_FAMILY));
    let mono_font =
        FontFamily::parse(BLOOD_MONO_FONT_FAMILY).unwrap_or_else(|_| FontFamily::new(BLOOD_MONO_FONT_FAMILY));

    // `TextBlock.blood-wordmark`: Giant Anton display title (`BLOOD`).
    let wordmark = Style::with_selector(Selectors::of_type::<TextBlock>().class("blood-wordmark"));
    wordmark.add_setter(Setter::new(TextBlock::font_family_property(), wordmark_font));
    wordmark.add_setter(Setter::new(TextBlock::font_size_property(), 32.0_f64));
    wordmark.add_setter(Setter::new(TextBlock::letter_spacing_property(), 1.2_f64));
    styles.add(wordmark);

    // `TextBlock.blood-heading`: Condensed OpenMono Cond editorial heading.
    let heading = Style::with_selector(Selectors::of_type::<TextBlock>().class("blood-heading"));
    heading.add_setter(Setter::new(TextBlock::font_family_property(), heading_font.clone()));
    heading.add_setter(Setter::new(TextBlock::font_size_property(), 18.0_f64));
    heading.add_setter(Setter::new(TextBlock::font_weight_property(), FontWeight::Medium));
    heading.add_setter(Setter::new(TextBlock::letter_spacing_property(), 0.7_f64));
    styles.add(heading);

    // `TextBlock.blood-kicker`: Uppercase crimson eyebrow kicker.
    let kicker = Style::with_selector(Selectors::of_type::<TextBlock>().class("blood-kicker"));
    kicker.add_setter(Setter::new(TextBlock::font_family_property(), heading_font));
    kicker.add_setter(Setter::new(TextBlock::font_size_property(), 11.5_f64));
    kicker.add_setter(Setter::new(TextBlock::font_weight_property(), FontWeight::Medium));
    kicker.add_setter(Setter::new(TextBlock::letter_spacing_property(), 1.1_f64));
    styles.add(kicker);

    // `TextBlock.blood-code`: IBM Plex Mono code/telemetry text.
    let code = Style::with_selector(Selectors::of_type::<TextBlock>().class("blood-code"));
    code.add_setter(Setter::new(TextBlock::font_family_property(), mono_font));
    code.add_setter(Setter::new(TextBlock::font_size_property(), 12.5_f64));
    styles.add(code);

    // `Border.blood-card`: Sharp obsidian/archival framed surface with hairline rule.
    let card = Style::with_selector(Selectors::of_type::<Border>().class("blood-card"));
    card.add_setter(Setter::new(Border::corner_radius_property(), CornerRadius::uniform(3.0)));
    card.add_setter(Setter::new(Border::border_thickness_property(), Thickness::uniform(1.0)));
    card.add_setter(Setter::new(Decorator::padding_property(), Thickness::uniform(14.0)));
    styles.add(card);

    // `Border.blood-stamp`: Signature `blood-lang.org` crisp crimson stamp pill.
    let stamp = Style::with_selector(Selectors::of_type::<Border>().class("blood-stamp"));
    stamp.add_setter(Setter::new(Border::corner_radius_property(), CornerRadius::uniform(2.0)));
    stamp.add_setter(Setter::new(Decorator::padding_property(), Thickness::new(8.0, 3.0, 8.0, 3.0)));
    styles.add(stamp);
}

impl BloodTheme {
    /// The high-contrast theme variant inherited from [`WinUITheme`].
    pub fn high_contrast() -> ThemeVariant {
        WinUITheme::high_contrast()
    }

    /// Creates a new [`BloodTheme`] wrapping a full [`WinUITheme`] with Blood's palettes,
    /// sharp industrial WinUI 3 radii, semantic style classes, and `blood-lang.org` WOFF2 web fonts.
    pub fn new() -> Ref<Self> {
        // Automatically declare Blood's WOFF2 web fonts if a FontManager is active on this thread.
        if FerroLocator::current().get_service::<FontManager>().is_some() {
            let _ = register_blood_fonts();
        }

        let winui = WinUITheme::new();
        let (overrides, dark_dict, light_dict, hc_dict) = build_overrides_dictionary(None);

        let this = instantiate(Self {
            base: Styles::construct(),
            winui: winui.clone(),
            overrides,
            accent_override: Cell::new(None),
            dark_dict: RefCell::new(dark_dict),
            light_dict: RefCell::new(light_dict),
            hc_dict: RefCell::new(hc_dict),
        });

        let styles: &Styles = &this;
        styles.add(winui.as_style());
        add_blood_style_classes(styles);

        this
    }

    /// Returns the underlying [`WinUITheme`] instance.
    pub fn winui_theme(&self) -> &Ref<WinUITheme> {
        &self.winui
    }

    /// Density style forwarded to the underlying [`WinUITheme`] (`Normal` or `Compact`).
    pub fn density_style(&self) -> DensityStyle {
        self.winui.density_style()
    }

    /// Sets the density style on the underlying [`WinUITheme`].
    pub fn set_density_style(&self, value: DensityStyle) {
        self.winui.set_density_style(value);
        if let Some(owner) = self.owner() {
            owner.notify_hosted_resources_changed(ResourcesChangedEventArgs::create());
        }
    }

    /// Overrides the primary accent colour (pass `None` to restore official Blood red `#DC1F3A`).
    pub fn set_accent_color(&self, accent: Option<Color>) {
        if self.accent_override.replace(accent) == accent {
            return;
        }
        populate_variant_dictionary(&self.dark_dict.borrow(), &BloodPalette::DARK, accent);
        populate_variant_dictionary(&self.light_dict.borrow(), &BloodPalette::LIGHT, accent);
        populate_variant_dictionary(&self.hc_dict.borrow(), &BloodPalette::HIGH_CONTRAST, accent);
        if let Some(owner) = self.owner() {
            owner.notify_hosted_resources_changed(ResourcesChangedEventArgs::create());
        }
    }

    /// Returns the current custom accent override, or `None` when using Blood's default crimson.
    pub fn accent_color(&self) -> Option<Color> {
        self.accent_override.get()
    }

    /// Looks up a resource in Blood's override dictionary first, falling back to [`WinUITheme`].
    pub fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        if let Some(found) = self.overrides.try_get_resource(key, theme) {
            return Some(found);
        }
        self.winui.try_get_resource(key, theme)
    }

    #[doc(hidden)]
    pub fn resource_key_variance(&self, key: &ResourceKey) -> (bool, bool) {
        let (ov_contains, ov_varies) = self.overrides.resource_key_variance(key);
        if ov_varies {
            return (true, true);
        }
        if ov_contains {
            return (true, false);
        }
        self.winui.resource_key_variance(key)
    }

    #[doc(hidden)]
    pub fn try_get_resource_with_variance(
        &self,
        key: &ResourceKey,
        theme: Option<&ThemeVariant>,
    ) -> Option<(ResourceValue, bool)> {
        if let Some(found) = self.overrides.try_get_resource_with_variance(key, theme) {
            return Some(found);
        }
        let saw_override_theme = self.overrides.resource_key_variance(key).1;
        self.winui
            .try_get_resource_with_variance(key, theme)
            .map(|(value, inv)| (value, inv && !saw_override_theme))
    }

    /// Returns this theme as an [`IStyle`] for `application.styles().add(...)`.
    pub fn as_style(&self) -> Rc<dyn IStyle> {
        Rc::new(BloodThemeHandle(self.to_ref()))
    }

    /// Returns this theme as an [`IResourceProvider`].
    pub fn as_resource_provider(&self) -> Rc<dyn IResourceProvider> {
        Rc::new(BloodThemeHandle(self.to_ref()))
    }

    fn style_of(this: Ref<Self>) -> Rc<dyn IStyle> {
        Rc::new(BloodThemeHandle(this))
    }

    fn resource_provider_of(this: Ref<Self>) -> Rc<dyn IResourceProvider> {
        Rc::new(BloodThemeHandle(this))
    }
}

/// Installs [`BloodTheme`] onto `application` (replacing any previous top-level theme styles if
/// `BloodTheme` is not already present), preloads Blood's WOFF2 web fonts, and sets the requested
/// theme variant (`ThemeVariant::dark()` for Obsidian Ink or `ThemeVariant::light()` for Archival
/// Paper). Returns the active [`BloodTheme`].
pub fn install_blood_theme(application: &Application, variant: ThemeVariant) -> Ref<BloodTheme> {
    if FerroLocator::current().get_service::<FontManager>().is_some() {
        let _ = crate::fonts::register_and_preload_blood_fonts();
    }

    let existing = application
        .styles()
        .snapshot()
        .iter()
        .find_map(|style| style.as_object().and_then(|obj| obj.to_ref().cast::<BloodTheme>()));

    let theme = match existing {
        Some(theme) => theme,
        None => {
            let theme = BloodTheme::new();
            application.styles().clear();
            application.styles().add(theme.as_style());
            theme
        }
    };

    application.set_requested_theme_variant(Some(variant));
    theme
}

struct BloodThemeHandle(Ref<BloodTheme>);

impl IResourceNode for BloodThemeHandle {
    fn reference_id(&self) -> *const () {
        let object: &FerroObject = &self.0;
        object as *const FerroObject as *const ()
    }

    fn has_resources(&self) -> bool {
        true
    }

    fn try_get_resource(&self, key: &ResourceKey, theme: Option<&ThemeVariant>) -> Option<ResourceValue> {
        self.0.try_get_resource(key, theme)
    }

    fn resource_key_variance(&self, key: (&ResourceKey,)) -> (bool, bool) {
        self.0.resource_key_variance(key.0)
    }

    fn try_get_resource_with_variance(
        &self,
        key: &ResourceKey,
        theme: Option<&ThemeVariant>,
    ) -> Option<(ResourceValue, bool)> {
        self.0.try_get_resource_with_variance(key, theme)
    }
}

impl IResourceProvider for BloodThemeHandle {
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }

    fn owner(&self) -> Option<ResourceHostRef> {
        self.0.owner()
    }

    fn owner_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        self.0.owner_changed(move || handler())
    }

    fn add_owner(&self, owner: &ResourceHostRef) {
        self.0.add_owner(owner);
    }

    fn remove_owner(&self, owner: &ResourceHostRef) {
        self.0.remove_owner(owner);
    }

    fn as_object(&self) -> Option<&FerroObject> {
        Some(&self.0)
    }
}

impl IStyle for BloodThemeHandle {
    fn children(&self) -> Rc<Vec<Rc<dyn IStyle>>> {
        self.0.snapshot()
    }

    fn as_object(&self) -> Option<&FerroObject> {
        Some(&self.0)
    }

    fn as_resource_provider(&self) -> Option<&dyn IResourceProvider> {
        Some(self)
    }
}
