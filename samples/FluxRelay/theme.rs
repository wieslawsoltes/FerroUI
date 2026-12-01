//! Share the repository's Fluent symbol font without depending on ribbon controls.

use ferroui_base::{
    media::{FontFamily, FontManagerOptions},
    platform::register_assets,
};
use ferroui_controls::Application;
use std::{collections::HashMap, rc::Rc, sync::Once};

const SYMBOL_FONT: &str = "ferres://FluxRelay/Assets/Fonts/uno-fluentui-assets.ttf#Symbols";

/// Map the platform symbol families used by stock WinUI templates on every host.
pub fn font_options() -> FontManagerOptions {
    static REGISTERED: Once = Once::new();
    REGISTERED.call_once(|| {
        register_assets(
            "FluxRelay",
            &[(
                "/Assets/Fonts/uno-fluentui-assets.ttf",
                include_bytes!(
                    "../../components/FerroRibbon/src/FerroRibbon/Assets/Fonts/uno-fluentui-assets.ttf"
                ),
            )],
        );
    });
    FontManagerOptions {
        font_family_mappings: Some(HashMap::from([
            ("Segoe Fluent Icons".into(), FontFamily::new(SYMBOL_FONT)),
            ("Segoe MDL2 Assets".into(), FontFamily::new(SYMBOL_FONT)),
        ])),
        ..Default::default()
    }
}

/// Set the standard symbol resource; all controls retain their built-in templates.
pub fn install_theme_fonts(app: &Application) {
    let _ = font_options();
    app.resources().set(
        "SymbolThemeFontFamily",
        Some(Rc::new(FontFamily::new(SYMBOL_FONT))),
    );
}
