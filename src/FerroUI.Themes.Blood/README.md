# `ferroui-themes-blood`

A standalone FerroUI theme crate built on top of [`ferroui-themes-winui`](../FerroUI.Themes.WinUI)
(WinUI 3) and styled after the official **[Blood programming language](https://blood-lang.org/)**
visual identity — pairing crisp obsidian-and-crimson editorial surfaces with Blood's exact
WOFF2 web typography loaded through [`ferroui-fonts-web`](../FerroUI.Fonts.Web).

## Visual Tokens & Typography

| Role | Dark (`Obsidian Ink`, default) | Light (`Archival Paper`) |
|---|---|---|
| Ground / Window | `#090909` | `#F4F3EE` |
| Elevated Card | `#111113` | `#FFFFFF` |
| Control Fill | `#18181B` | `#ECEAE3` |
| Hairline Rule | `#28282D` | `#D4D0C7` |
| Primary Accent (Blood Red) | `#DC1F3A` | `#C81932` |
| Bright Accent / Danger | `#FF4057` | `#DC1F3A` |
| Primary Ink | `#F2F2F2` | `#0E0E10` |
| Muted Ink | `#9E9D98` | `#52514C` |

- **Wordmark / Hero (`BloodWordmarkFontFamily`)**: `fonts:WebFonts#Anton`
- **Section Headings (`BloodHeadingFontFamily`)**: `fonts:WebFonts#OpenMono Cond`
- **UI & Controls (`ContentControlThemeFontFamily`)**: `fonts:WebFonts#OpenMono Kinky, fonts:WebFonts#Open Mono, fonts:WebFonts#IBM Plex Mono`
- **Code / Telemetry (`BloodMonoFontFamily`)**: `fonts:WebFonts#IBM Plex Mono, fonts:WebFonts#Open Mono`

All ten `.woff2` web font files (OpenMono, Anton, IBM Plex Mono) are licensed under SIL OFL 1.1
and decoded through `ferroui-fonts-web` (`woff2` Brotli) via `ferres://FerroUI.Themes.Blood/Fonts/...`.

## Usage in Rust

```rust,ignore
use ferroui_controls::{AppBuilder, Application};
use ferroui_themes_blood::{BloodAppBuilderExtension, BloodTheme};

AppBuilder::configure::<Application>()
    .with_blood_fonts()
    .after_setup(|builder| {
        if let Some(app) = builder.instance() {
            app.styles().add(BloodTheme::new().as_style());
        }
    });
```

## Usage via FerroUI C ABI / Blood Bindings

When `ferroui-capi` is built with the `blood-theme` feature, call:

```blood
ferroui.abi.theme_set_variant(0u64, "BloodDark")  // or "BloodLight"
```

or set `FERROUI_THEME=blood` (`blood-dark` / `blood-light`) before launch.
