//! The theme of an application: that of the controls and of the ribbon.

use ferroribbon::theming::RibbonTheme;
use ferroui_base::controls::{resource_provider_ptr_eq, IResourceProvider, ResourceDictionary};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::media::{FontFamily, FontManagerOptions};
use ferroui_controls::Application;
use ferroui_printing::PrintPreviewWinUITheme;
use ferroui_themes_winui::WinUITheme;
use std::collections::HashMap;
use std::rc::Rc;

/// The font with the symbols that the ribbon and the controls show. The ribbon brings it along.
const SYMBOLS: &str = "ferres://FerroRibbon/Assets/Fonts/uno-fluentui-assets.ttf#Symbols";

/// Options that [`AppBuilder::with`](ferroui_controls::AppBuilder::with) gets, so that the symbols
/// are there on every system.
pub fn font_options() -> FontManagerOptions {
    let symbols = || FontFamily::new(SYMBOLS);
    FontManagerOptions {
        font_family_mappings: Some(HashMap::from([
            ("Segoe Fluent Icons".into(), symbols()),
            ("Segoe MDL2 Assets".into(), symbols()),
        ])),
        ..Default::default()
    }
}

/// Gives an application the styles of the controls, of the ribbon and of the print preview. Called
/// once, before the first window. The application adds the styles of its editor.
pub fn install(application: &Application) {
    application.styles().add(WinUITheme::new().as_style());
    application
        .styles()
        .add(PrintPreviewWinUITheme::new().as_style());
    ferroribbon::register_types();
    let resources = application.resources();
    resources.set(
        "SymbolThemeFontFamily",
        Some(Rc::new(FontFamily::new(SYMBOLS))),
    );
    let generic =
        ferroribbon::compiled_shared::try_load(None, "ferres://FerroRibbon/Themes/Generic.xaml")
            .expect("the theme of the ribbon can be read")
            .expect("the ribbon has a theme");
    let generic = ValueTypes::as_object(&*generic)
        .and_then(|value| value.cast::<ResourceDictionary>())
        .expect("the theme of the ribbon has resources");
    resources.add_merged_dictionary(generic);
    // One palette is made for a thread. A dictionary can be in an application only once.
    let palette: Rc<dyn IResourceProvider> = RibbonTheme::ensure_resources().into();
    let known = resources.merged_dictionaries().snapshot();
    let is_known = known
        .iter()
        .any(|known| resource_provider_ptr_eq(known, &palette));
    if !is_known {
        // An application that was there before, as in a test, gives it up.
        if let Some(owner) = palette.owner() {
            palette.remove_owner(&owner);
        }
        resources.add_merged_dictionary(palette);
    }
}
