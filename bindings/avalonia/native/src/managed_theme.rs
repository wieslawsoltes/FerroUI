//! The Fluent theme of .NET, which is the one of FerroUI: its palettes. The colors of a palette and the density are functions of the C ABI.

use ferroui_base::styling::ThemeVariant;
use ferroui_base::FerroObject;
use ferroui_capi::{call, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_OK};
use ferroui_themes_fluent::{ColorPaletteResources, FluentTheme};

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
