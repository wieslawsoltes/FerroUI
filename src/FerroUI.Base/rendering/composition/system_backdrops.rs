//! System backdrop controllers re-exported from `ferroui-compositor` plus
//! compiled-XAML markup enum registrations in `ferroui-base`.

pub use ferroui_compositor::system_backdrops::*;

crate::ferro_markup_enum!(SystemBackdropTheme { Default: 0, Light: 1, Dark: 2 }, { external_styled: true, namespace: "FerroUI.Media" });
crate::ferro_markup_enum!(MicaKind { Base: 0, BaseAlt: 1 }, { external_styled: true, namespace: "FerroUI.Media" });
crate::ferro_markup_enum!(DesktopAcrylicKind { Default: 0, Base: 1, Thin: 2 }, { external_styled: true, namespace: "FerroUI.Media" });
