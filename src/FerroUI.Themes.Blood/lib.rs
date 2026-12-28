//! `ferroui-themes-blood`
//!
//! Standalone FerroUI WinUI 3 theme styled after the official **Blood programming language**
//! (`https://blood-lang.org/`), bundling Blood's exact SIL OFL 1.1 WOFF2 web typography
//! (**Anton**, **OpenMono Cond**, **OpenMono Kinky**, **Open Mono**, **IBM Plex Mono**) loaded
//! through [`ferroui_fonts_web`].

pub mod blood_theme;
pub mod fonts;
pub mod palette;

pub use blood_theme::{install_blood_theme, BloodTheme};
pub use ferroui_themes_winui::DensityStyle;
pub use fonts::{
    declare_blood_faces, preload_blood_fonts, register_and_preload_blood_fonts, register_blood_fonts,
    register_font_assets, BloodAppBuilderExtension, ASSEMBLY_NAME, BLOOD_HEADING_FONT_FAMILY,
    BLOOD_MONO_FONT_FAMILY, BLOOD_UI_FONT_FAMILY, BLOOD_WEB_FONT_CSS, BLOOD_WORDMARK_FONT_FAMILY,
};
pub use palette::{BloodPalette, BLOOD_DROP_ICON_PATH_DATA, BLOOD_DROP_PATH_DATA};

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::controls::ResourceKey;
    use ferroui_base::data::core::ValueTypes;
    use ferroui_base::media::{Color, FontFamily, FontStretch, FontStyle, FontWeight, SolidColorBrush};
    use ferroui_base::platform::{AssetLoader, StandardAssetLoader};
    use ferroui_base::styling::ThemeVariant;
    use ferroui_base::utilities::UriRef;
    use ferroui_base::{CornerRadius, FerroLocator};
    use ferroui_fonts_web::WebFontCollection;
    use ferroui_fonts_web_core::loading::FontFaceLoadStatus;
    use ferroui_fonts_web_core::matching::{FontMatchRequest, FontStyleRequest};
    use std::cell::Cell;
    use std::rc::Rc;

    #[test]
    fn dark_and_light_theme_tokens_override_winui() {
        let theme = BloodTheme::new();

        // Dark / Default variant resolves to Blood obsidian ground & crimson accent.
        let dark_bg = theme
            .try_get_resource(&ResourceKey::from("SolidBackgroundFillColorBase"), Some(&ThemeVariant::dark()))
            .and_then(|v| v)
            .and_then(|v| v.downcast_ref::<Color>().copied())
            .expect("SolidBackgroundFillColorBase dark");
        assert_eq!(dark_bg, BloodPalette::DARK.ground);

        let dark_accent = theme
            .try_get_resource(&ResourceKey::from("SystemAccentColor"), Some(&ThemeVariant::dark()))
            .and_then(|v| v)
            .and_then(|v| v.downcast_ref::<Color>().copied())
            .expect("SystemAccentColor dark");
        assert_eq!(dark_accent, Color::from_rgb(0xDC, 0x1F, 0x3A));

        let dark_btn_accent = theme
            .try_get_resource(&ResourceKey::from("AccentButtonBackground"), Some(&ThemeVariant::dark()))
            .and_then(|v| v)
            .and_then(|v| ValueTypes::as_object(&*v))
            .and_then(|obj| obj.cast::<SolidColorBrush>())
            .expect("AccentButtonBackground dark brush");
        assert_eq!(dark_btn_accent.color(), Color::from_rgb(0xDC, 0x1F, 0x3A));

        // Light variant resolves to Blood archival paper & deeper crimson accent.
        let light_bg = theme
            .try_get_resource(&ResourceKey::from("SolidBackgroundFillColorBase"), Some(&ThemeVariant::light()))
            .and_then(|v| v)
            .and_then(|v| v.downcast_ref::<Color>().copied())
            .expect("SolidBackgroundFillColorBase light");
        assert_eq!(light_bg, BloodPalette::LIGHT.ground);

        let light_accent = theme
            .try_get_resource(&ResourceKey::from("SystemAccentColor"), Some(&ThemeVariant::light()))
            .and_then(|v| v)
            .and_then(|v| v.downcast_ref::<Color>().copied())
            .expect("SystemAccentColor light");
        assert_eq!(light_accent, BloodPalette::LIGHT.accent);

        // Typography and sharp Blood corner radii override WinUI defaults.
        let font_family = theme
            .try_get_resource(&ResourceKey::from("ContentControlThemeFontFamily"), Some(&ThemeVariant::dark()))
            .and_then(|v| v)
            .and_then(|v| v.downcast_ref::<FontFamily>().cloned())
            .expect("ContentControlThemeFontFamily");
        assert!(
            font_family.name().contains("OpenMono Kinky"),
            "expected OpenMono Kinky, got {}",
            font_family.name()
        );

        let corner = theme
            .try_get_resource(&ResourceKey::from("ControlCornerRadius"), Some(&ThemeVariant::dark()))
            .and_then(|v| v)
            .and_then(|v| v.downcast_ref::<CornerRadius>().copied())
            .expect("ControlCornerRadius");
        assert_eq!(corner, CornerRadius::uniform(3.0));

        // Underlying WinUI 3 ControlThemes remain reachable through fallback.
        assert!(
            theme.try_get_resource(&ResourceKey::from("DefaultButtonStyle"), Some(&ThemeVariant::dark())).is_some(),
            "WinUI DefaultButtonStyle must be inherited"
        );
        assert!(
            theme.try_get_resource(&ResourceKey::from("AccentButtonStyle"), Some(&ThemeVariant::dark())).is_some(),
            "WinUI AccentButtonStyle must be inherited"
        );
    }

    #[test]
    fn custom_accent_override_updates_shades_and_resets() {
        let theme = BloodTheme::new();
        let custom = Color::from_rgb(0xFF, 0x22, 0x44);
        theme.set_accent_color(Some(custom));
        let got = theme
            .try_get_resource(&ResourceKey::from("SystemAccentColor"), Some(&ThemeVariant::dark()))
            .and_then(|v| v)
            .and_then(|v| v.downcast_ref::<Color>().copied())
            .unwrap();
        assert_eq!(got, custom);

        theme.set_accent_color(None);
        let reset = theme
            .try_get_resource(&ResourceKey::from("SystemAccentColor"), Some(&ThemeVariant::dark()))
            .and_then(|v| v)
            .and_then(|v| v.downcast_ref::<Color>().copied())
            .unwrap();
        assert_eq!(reset, BloodPalette::DARK.accent);
    }

    #[test]
    fn all_ten_blood_woff2_web_fonts_decode_and_load_via_web_font_collection() {
        let _scope = FerroLocator::enter_scope();
        FerroLocator::current_mutable()
            .bind::<dyn ferroui_base::platform::IAssetLoader>()
            .to_constant(Rc::new(StandardAssetLoader::new(None)));

        register_font_assets();

        // Verify every embedded WOFF2 asset is reachable via `ferres://`.
        for file in [
            "anton.woff2",
            "openmono-cond-500.woff2",
            "openmono-kinky-400.woff2",
            "openmono-kinky-400i.woff2",
            "openmono-brand-500.woff2",
            "openmono-brand-700.woff2",
            "openmono-regular-latin.woff2",
            "openmono-bold-latin.woff2",
            "ibm-plex-mono-400.woff2",
            "ibm-plex-mono-500.woff2",
        ] {
            let uri = UriRef::parse_absolute(&format!("ferres://{ASSEMBLY_NAME}/Fonts/{file}")).unwrap();
            assert!(AssetLoader::exists(&UriRef::from(uri), None), "missing embedded font asset {file}");
        }

        // Decode every WOFF2 face through `ferroui-fonts-web` (`WebFontCollection` + Brotli WOFF2).
        let now = Rc::new(Cell::new(0_u64));
        let clock = now.clone();
        let collection = WebFontCollection::with_parts(
            Rc::new(ferroui_vello::FontManagerImpl::new()),
            Some(Rc::new(ferroui_fonts_web::DefaultFontFaceFetcher::default())),
            Box::new(move || clock.get()),
        );
        let ids = declare_blood_faces(&collection);
        assert_eq!(ids.len(), 10, "expected all 10 blood-lang.org @font-face declarations");
        assert!(declare_blood_faces(&collection).is_empty(), "declare_blood_faces must be idempotent");

        let families = [
            ("Anton", 400.0, FontStyleRequest::Normal, FontStyle::Normal, FontWeight::Normal),
            ("OpenMono Cond", 500.0, FontStyleRequest::Normal, FontStyle::Normal, FontWeight::Medium),
            ("OpenMono Kinky", 400.0, FontStyleRequest::Normal, FontStyle::Normal, FontWeight::Normal),
            ("OpenMono Kinky", 400.0, FontStyleRequest::Italic, FontStyle::Italic, FontWeight::Normal),
            ("OpenMono Kinky", 500.0, FontStyleRequest::Normal, FontStyle::Normal, FontWeight::Medium),
            ("OpenMono Kinky", 700.0, FontStyleRequest::Normal, FontStyle::Normal, FontWeight::Bold),
            ("Open Mono", 400.0, FontStyleRequest::Normal, FontStyle::Normal, FontWeight::Normal),
            ("Open Mono", 700.0, FontStyleRequest::Normal, FontStyle::Normal, FontWeight::Bold),
            ("IBM Plex Mono", 400.0, FontStyleRequest::Normal, FontStyle::Normal, FontWeight::Normal),
            ("IBM Plex Mono", 500.0, FontStyleRequest::Normal, FontStyle::Normal, FontWeight::Medium),
        ];

        for (family, weight, style_req, style, fw) in families {
            let req = FontMatchRequest { weight, width: 100.0, style: style_req };
            let loaded_ids = collection.load(family, &req, "BLOOD 0.0.25");
            assert!(!loaded_ids.is_empty(), "no matching @font-face for {family} weight={weight}");
            collection.run_pending_work();
            for id in loaded_ids {
                assert_eq!(
                    collection.face_status(id),
                    Some(FontFaceLoadStatus::Loaded),
                    "WOFF2 face {family} ({weight}) failed to decode/load"
                );
            }
            use ferroui_base::media::fonts::IFontCollection;
            let tf = collection
                .try_get_glyph_typeface(family, style, fw, FontStretch::Normal)
                .unwrap_or_else(|| panic!("glyph typeface missing for {family} ({weight})"));
            assert!(tf.glyph_count() > 50, "decoded typeface for {family} should have real glyphs");
        }
    }
}
