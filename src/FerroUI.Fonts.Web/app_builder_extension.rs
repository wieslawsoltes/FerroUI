use crate::WebFontCollection;
use ferroui_controls::AppBuilder;
use std::rc::Rc;

/// The web fonts extension of the application builder.
pub trait AppBuilderExtension {
    /// Registers the web fonts of the application once it is set up. `configure` declares its
    /// faces; nothing is fetched until text needs them. With the desktop feature
    /// `simulated-typefaces`, a simulated bold or oblique face shares the font data of its source
    /// face; without it, the face is made from a copy of the font.
    fn with_web_fonts(&self, configure: impl Fn(&WebFontCollection) + 'static) -> AppBuilder;
}

impl AppBuilderExtension for AppBuilder {
    fn with_web_fonts(&self, configure: impl Fn(&WebFontCollection) + 'static) -> AppBuilder {
        crate::WebFonts::follow_style_sheets();
        let configure = Rc::new(configure);
        self.configure_fonts(move |_| configure(&WebFontCollection::current()))
    }
}
