//! The Fluent theme of .NET, which is the one of FerroUI: its palettes and its density.

use crate::managed_resources::key_at;
use ferroui_base::controls::ResourceKey;
use ferroui_base::media::Color;
use ferroui_base::metadata::find_markup_property;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{BoxedValue, FerroObject};
use ferroui_capi::{call, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_OK};
use ferroui_themes_fluent::{ColorPaletteResources, DensityStyle, FluentTheme};
use std::rc::Rc;

/// Gives a palette a color by the number of its key, as `SystemAltHighColor`. UI thread only.
///
/// # Safety
/// `palette` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_palette_set(palette: *const FerroObject, key: i32, argb: u32) -> FerroStatus {
    // SAFETY: the caller's.
    let palette = unsafe { &*palette }.downcast_ref::<ColorPaletteResources>();
    let (Some(palette), Some(ResourceKey::String(key))) = (palette, key_at(key)) else { return FERRO_BAD_HANDLE };
    let color = Color::from_uint32(argb);
    // The accent is a registered property, and the others are properties of the class.
    let Some(name) = key.strip_prefix("System").and_then(|name| name.strip_suffix("Color")) else { return FERRO_INVALID_ARGUMENT };
    if name == "Accent" {
        return call(|| palette.set_accent(color));
    }
    let object: BoxedValue = Rc::new(palette.to_ref());
    let name = if name == "Region" { "RegionColor" } else { name };
    let Some(set) = find_markup_property(&*object, name).and_then(|property| property.set) else { return FERRO_INVALID_ARGUMENT };
    let mut is_set = false;
    let status = call(|| {
        is_set = set(&[Some(object), Some(Rc::new(color))]).is_ok();
        palette.raise_resources_changed();
    });
    if status == FERRO_OK && !is_set { FERRO_INVALID_ARGUMENT } else { status }
}

/// Gives a theme the palette of its light or dark variant, or takes it away for null. UI thread only.
///
/// # Safety
/// `theme` is the address of an object, and `palette` of one or null.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_theme_palette(theme: *const FerroObject, is_dark: bool, palette: *const FerroObject) -> FerroStatus {
    // SAFETY: the caller's.
    let (theme, palette) = unsafe { (&*theme, palette.as_ref()) };
    let (Some(theme), Some(palette)) = (theme.downcast_ref::<FluentTheme>(), palette.map_or(Some(None), |palette| palette.downcast_ref::<ColorPaletteResources>().map(Some))) else { return FERRO_BAD_HANDLE };
    let variant = if is_dark { ThemeVariant::dark() } else { ThemeVariant::light() };
    let mut is_taken = true;
    let status = call(|| {
        let palettes = theme.palettes();
        palettes.remove(&variant);
        if let Some(palette) = palette {
            is_taken = palettes.try_add(variant, palette.to_ref()).is_ok();
        }
    });
    if status == FERRO_OK && !is_taken { FERRO_INVALID_ARGUMENT } else { status }
}

/// Makes the controls of a theme compact, or as large as they are by themselves. UI thread only.
///
/// # Safety
/// `theme` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_theme_density(theme: *const FerroObject, is_compact: bool) -> FerroStatus {
    // SAFETY: the caller's.
    let Some(theme) = (unsafe { &*theme }).downcast_ref::<FluentTheme>() else { return FERRO_BAD_HANDLE };
    call(|| theme.set_density_style(if is_compact { DensityStyle::Compact } else { DensityStyle::Normal }))
}
