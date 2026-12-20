//! The colors of the Fluent theme: the palettes an application gives it, and what the theme answers for one of its keys.

use ferroui_base::controls::ResourceKey;
use ferroui_base::media::Color;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::Ref;
use ferroui_capi::{handle_of, object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_OK};
use ferroui_themes_fluent::{ColorPaletteResources, FluentTheme};
use std::cell::RefCell;

ferroui_base::ferro_thread_local! {
    static THEME: RefCell<Option<Ref<FluentTheme>>> = const { RefCell::new(None) };
}

/// The theme the application has now.
pub(crate) fn set_theme(theme: Option<Ref<FluentTheme>>) {
    THEME.with(|slot| *slot.borrow_mut() = theme);
}

/// # Safety
/// `text` has `length` bytes.
unsafe fn name_of<'a>(text: *const u8, length: i64) -> &'a str {
    // SAFETY: the caller's.
    let bytes = unsafe { std::slice::from_raw_parts(text, usize::try_from(length).unwrap_or_default()) };
    std::str::from_utf8(bytes).unwrap_or_default()
}

fn variant(is_dark: bool) -> ThemeVariant {
    if is_dark { ThemeVariant::dark() } else { ThemeVariant::light() }
}

fn palette_of(handle: FerroHandle) -> Option<Ref<ColorPaletteResources>> {
    object_of(handle)?.cast()
}

/// Makes a palette of the Fluent theme: its handle. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_palette_new() -> FerroHandle {
    handle_of(ColorPaletteResources::new().upcast()).unwrap_or_default()
}

/// Gives a palette the color with a name, as `AltHigh`. UI thread only.
///
/// # Safety
/// `name` has `length` bytes.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_palette_set(palette: FerroHandle, name: *const u8, length: i64, argb: u32) -> FerroStatus {
    let Some(palette) = palette_of(palette) else { return FERRO_BAD_HANDLE };
    let color = Color::from_uint32(argb);
    macro_rules! colors {
        ($($name:literal $set:ident),*) => {
            // SAFETY: the caller's.
            match unsafe { name_of(name, length) } {
                $($name => palette.$set(color),)*
                _ => return FERRO_INVALID_ARGUMENT,
            }
        };
    }
    colors!(
        "Accent" set_accent, "AltHigh" set_alt_high, "AltLow" set_alt_low, "AltMedium" set_alt_medium, "AltMediumHigh" set_alt_medium_high,
        "AltMediumLow" set_alt_medium_low, "BaseHigh" set_base_high, "BaseLow" set_base_low, "BaseMedium" set_base_medium,
        "BaseMediumHigh" set_base_medium_high, "BaseMediumLow" set_base_medium_low, "ChromeAltLow" set_chrome_alt_low,
        "ChromeBlackHigh" set_chrome_black_high, "ChromeBlackLow" set_chrome_black_low, "ChromeBlackMedium" set_chrome_black_medium,
        "ChromeBlackMediumLow" set_chrome_black_medium_low, "ChromeDisabledHigh" set_chrome_disabled_high,
        "ChromeDisabledLow" set_chrome_disabled_low, "ChromeGray" set_chrome_gray, "ChromeHigh" set_chrome_high, "ChromeLow" set_chrome_low,
        "ChromeMedium" set_chrome_medium, "ChromeMediumLow" set_chrome_medium_low, "ChromeWhite" set_chrome_white,
        "ErrorText" set_error_text, "ListLow" set_list_low, "ListMedium" set_list_medium, "RegionColor" set_region_color
    );
    FERRO_OK
}

/// Finds a color by its key: of a palette, or of the theme of the application for 0. UI thread only.
///
/// # Safety
/// `key` has `length` bytes, and `argb` takes the color.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_theme_color(palette: FerroHandle, key: *const u8, length: i64, is_dark: bool, argb: *mut u32) -> bool {
    // SAFETY: the caller's.
    let key = ResourceKey::from(unsafe { name_of(key, length) });
    let found = match palette {
        0 => THEME.with(|theme| theme.borrow().clone()).and_then(|theme| theme.try_get_resource(&key, Some(&variant(is_dark)))),
        palette => palette_of(palette).and_then(|palette| palette.try_get_resource(&key, Some(&variant(is_dark)))),
    };
    match found.flatten().and_then(|value| value.downcast_ref::<Color>().copied()) {
        Some(color) => {
            // SAFETY: the caller's.
            unsafe { *argb = color.to_uint32() };
            true
        }
        None => false,
    }
}

/// Gives the theme of the application the palette of its light or dark variant, or takes it away for 0. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_theme_palette(is_dark: bool, palette: FerroHandle) -> FerroStatus {
    let Some(theme) = THEME.with(|theme| theme.borrow().clone()) else { return FERRO_INVALID_STATE };
    let (palettes, variant) = (theme.palettes(), variant(is_dark));
    palettes.remove(&variant);
    match palette_of(palette) {
        Some(palette) => palettes.try_add(variant, palette).map_or(FERRO_INVALID_ARGUMENT, |()| FERRO_OK),
        None if palette == 0 => FERRO_OK,
        None => FERRO_BAD_HANDLE,
    }
}

/// Makes the controls of the theme of the application compact, or as large as they are by themselves. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_theme_density(is_compact: bool) -> FerroStatus {
    use ferroui_themes_fluent::DensityStyle;
    let Some(theme) = THEME.with(|theme| theme.borrow().clone()) else { return FERRO_INVALID_STATE };
    theme.set_density_style(if is_compact { DensityStyle::Compact } else { DensityStyle::Normal });
    FERRO_OK
}
