//! Unified project scaffolding (`ferroui init`) and item/target generators (`ferroui add`).
//!
//! Hydrates defaults from `GlobalConfig` (`config.toml`), aligns templates with
//! `FerroUI/templates`, supports `--mode crates` and `--mode submodule` (with native
//! `workspace_sync` parity to `scripts/apps/sync-workspace.py` and `docs/apps.md`),
//! and safely validates remote Git template URLs against path traversal.

use crate::config::GlobalConfig;
use crate::crypto::validate_safe_relative_path;
use crate::pins::ToolchainPins;
use crate::probes::RendererKind;
use crate::workspace_sync::{apply_synced_block, render_synced_block};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Supported built-in templates plus custom Git URLs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TemplateKind {
    Rsx,
    Builders,
    XamlMvvm,
    XamlCodeBehind,
    CrossPlatform,
    ControlLib,
    RemoteGit(String),
}

impl TemplateKind {
    pub fn parse(s: &str) -> Result<Self, String> {
        let trimmed = s.trim();
        if trimmed.starts_with("https://") || trimmed.starts_with("git@") {
            return Ok(Self::RemoteGit(trimmed.to_string()));
        }
        match trimmed.to_ascii_lowercase().as_str() {
            "rsx" => Ok(Self::Rsx),
            "builders" | "declarative" => Ok(Self::Builders),
            "xaml-mvvm" | "app" | "xaml" => Ok(Self::XamlMvvm),
            "xaml-codebehind" | "app-codebehind" => Ok(Self::XamlCodeBehind),
            "cross-platform" | "cross" => Ok(Self::CrossPlatform),
            "control-lib" | "control-library" => Ok(Self::ControlLib),
            other => Err(format!(
                "unknown template `{other}` (expected: rsx, builders, xaml-mvvm, xaml-codebehind, cross-platform, control-lib, or https://...)"
            )),
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Self::Rsx => "rsx",
            Self::Builders => "builders",
            Self::XamlMvvm => "xaml-mvvm",
            Self::XamlCodeBehind => "xaml-codebehind",
            Self::CrossPlatform => "cross-platform",
            Self::ControlLib => "control-lib",
            Self::RemoteGit(u) => u.as_str(),
        }
    }
}

/// Supported built-in FerroUI themes mapped cleanly to workspace crates & facade features.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeKind {
    Fluent,
    WinUi3,
    Material3,
    MacOs26,
    Simple,
}

impl ThemeKind {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "fluent" => Ok(Self::Fluent),
            "winui3" | "winui" => Ok(Self::WinUi3),
            "material3" | "material" => Ok(Self::Material3),
            "macos26" | "macos" => Ok(Self::MacOs26),
            "simple" => Ok(Self::Simple),
            other => Err(format!(
                "unknown theme `{other}` (expected: fluent, winui3, material3, macos26, simple)"
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fluent => "fluent",
            Self::WinUi3 => "winui3",
            Self::Material3 => "material3",
            Self::MacOs26 => "macos26",
            Self::Simple => "simple",
        }
    }

    pub fn crate_name(self) -> &'static str {
        match self {
            Self::Fluent => "ferroui-themes-fluent",
            Self::WinUi3 => "ferroui-themes-winui",
            Self::Material3 => "ferroui-themes-material",
            Self::MacOs26 => "ferroui-themes-macos",
            Self::Simple => "ferroui-themes-simple",
        }
    }

    pub fn rust_ident(self) -> &'static str {
        match self {
            Self::Fluent => "ferroui_themes_fluent",
            Self::WinUi3 => "ferroui_themes_winui",
            Self::Material3 => "ferroui_themes_material",
            Self::MacOs26 => "ferroui_themes_macos",
            Self::Simple => "ferroui_themes_simple",
        }
    }

    pub fn theme_struct(self) -> &'static str {
        match self {
            Self::Fluent => "FluentTheme",
            Self::WinUi3 => "WinUITheme",
            Self::Material3 => "MaterialTheme",
            Self::MacOs26 => "MacOSTheme",
            Self::Simple => "SimpleTheme",
        }
    }

    pub fn facade_feature(self) -> &'static str {
        match self {
            Self::Fluent => "fluent",
            Self::WinUi3 => "winui-theme",
            Self::Material3 => "material-theme",
            Self::MacOs26 => "macos-theme",
            Self::Simple => "simple",
        }
    }
}

/// Dependency wiring mode for generated projects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DependencyMode {
    Crates,
    Submodule,
}

impl DependencyMode {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "crates" => Ok(Self::Crates),
            "submodule" => Ok(Self::Submodule),
            other => Err(format!("unknown mode `{other}` (expected: crates or submodule)")),
        }
    }
}

/// Options for `ferroui init`.
#[derive(Debug, Clone)]
pub struct InitOptions {
    pub name: String,
    pub destination: PathBuf,
    pub template: TemplateKind,
    pub theme: ThemeKind,
    pub renderer: RendererKind,
    pub mode: DependencyMode,
    pub no_git: bool,
    pub ferroui_source_dir: Option<PathBuf>,
    pub ferroui_version: Option<String>,
}

/// Summary returned after scaffolding a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InitResult {
    pub project_name: String,
    pub project_dir: String,
    pub bundle_id: String,
    pub template: String,
    pub theme: String,
    pub renderer: String,
    pub mode: String,
    pub files_created: Vec<String>,
}

/// Item/target types supported by `ferroui add`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AddItemKind {
    View,
    Control,
    Window,
    UserControl,
    TemplatedControl,
    Styles,
    ResourceDictionary,
    Target(AddTargetKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddTargetKind {
    Browser,
    Android,
    Ios,
}

impl AddItemKind {
    pub fn parse(kind: &str, name: &str) -> Result<Self, String> {
        match kind.trim().to_ascii_lowercase().as_str() {
            "view" => Ok(Self::View),
            "control" => Ok(Self::Control),
            "window" => Ok(Self::Window),
            "user-control" => Ok(Self::UserControl),
            "templated-control" => Ok(Self::TemplatedControl),
            "styles" => Ok(Self::Styles),
            "resource-dictionary" => Ok(Self::ResourceDictionary),
            "target" => match name.trim().to_ascii_lowercase().as_str() {
                "browser" | "web" => Ok(Self::Target(AddTargetKind::Browser)),
                "android" => Ok(Self::Target(AddTargetKind::Android)),
                "ios" => Ok(Self::Target(AddTargetKind::Ios)),
                other => Err(format!("unknown target `{other}` (expected: browser, android, ios)")),
            },
            other => Err(format!(
                "unknown item kind `{other}` (expected: view, control, window, user-control, templated-control, styles, resource-dictionary, target)"
            )),
        }
    }
}

/// Validate a Cargo package / project name.
pub fn validate_project_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("project name must be between 1 and 64 characters".into());
    }
    let first = trimmed.chars().next().unwrap();
    if !first.is_ascii_alphabetic() {
        return Err(format!("project name `{trimmed}` must start with an ASCII letter"));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!(
            "project name `{trimmed}` may contain only ASCII letters, digits, `-`, and `_`"
        ));
    }
    Ok(trimmed.to_string())
}

/// Validate a Rust/XAML type identifier (`PascalCase` alphanumeric).
pub fn validate_item_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return Err("item name must be between 1 and 64 characters".into());
    }
    if !trimmed.chars().next().unwrap().is_ascii_alphabetic()
        || !trimmed.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(format!("invalid identifier `{trimmed}`"));
    }
    Ok(trimmed.to_string())
}

/// Scaffold a FerroUI project hydrating defaults from `config`.
pub fn scaffold_project(
    options: &InitOptions,
    config: &GlobalConfig,
) -> Result<InitResult, String> {
    let project_name = validate_project_name(&options.name)?;
    let crate_ident = project_name.replace('-', "_");
    let slug = project_name.to_ascii_lowercase().replace('_', "-");
    let bundle_prefix = if config.defaults.bundle_id_prefix.is_empty() {
        "com.example"
    } else {
        config.defaults.bundle_id_prefix.trim_end_matches('.')
    };
    let bundle_id = format!("{bundle_prefix}.{slug}");

    let dest = &options.destination;
    if dest.exists() && fs::read_dir(dest).map(|mut d| d.next().is_some()).unwrap_or(false) {
        return Err(format!("destination directory {} already exists and is not empty", dest.display()));
    }
    fs::create_dir_all(dest)
        .map_err(|e| format!("failed to create {}: {e}", dest.display()))?;

    let pins = ToolchainPins::default();
    let version = options
        .ferroui_version
        .clone()
        .unwrap_or_else(|| pins.ferroui_version.clone());

    let mut files_created = Vec::new();
    let write_rel = |rel: &str, content: &str, list: &mut Vec<String>| -> Result<(), String> {
        validate_safe_relative_path(rel)?;
        let full = dest.join(rel);
        if let Some(p) = full.parent() {
            fs::create_dir_all(p)
                .map_err(|e| format!("failed to create {}: {e}", p.display()))?;
        }
        fs::write(&full, content).map_err(|e| format!("failed to write {}: {e}", full.display()))?;
        list.push(rel.to_string());
        Ok(())
    };

    if let TemplateKind::RemoteGit(url) = &options.template {
        clone_and_copy_remote_template(url, dest, &project_name, &bundle_id, &mut files_created)?;
    } else {
        // Project manifest `ferroui.toml`
        let author_line = if config.author.name.is_empty() {
            String::new()
        } else if config.author.email.is_empty() {
            format!("author = \"{}\"\n", config.author.name)
        } else {
            format!("author = \"{} <{}>\"\n", config.author.name, config.author.email)
        };
        let ferroui_toml = format!(
            "# FerroUI project manifest (used by `ferroui doctor` and `ferroui add`)\n\
             [project]\n\
             name = \"{project_name}\"\n\
             bundle_id = \"{bundle_id}\"\n\
             {author_line}\
             template = \"{}\"\n\
             theme = \"{}\"\n\
             renderer = \"{}\"\n\
             dependency_mode = \"{}\"\n\
             targets = [\"desktop\"]\n",
            options.template.as_str(),
            options.theme.as_str(),
            options.renderer.as_str(),
            match options.mode {
                DependencyMode::Crates => "crates",
                DependencyMode::Submodule => "submodule",
            }
        );
        write_rel("ferroui.toml", &ferroui_toml, &mut files_created)?;
        write_rel(".gitignore", "/target\nCargo.lock\n.DS_Store\n", &mut files_created)?;

        if config.defaults.compiler_cache == "sccache" {
            write_rel(
                ".cargo/compiler-cache.toml",
                "[build]\nrustc-wrapper = \"sccache\"\n",
                &mut files_created,
            )?;
        }

        match options.mode {
            DependencyMode::Crates => {
                scaffold_crates_mode(
                    options,
                    &project_name,
                    &crate_ident,
                    &version,
                    &pins.rust_msrv,
                    &mut files_created,
                    &write_rel,
                )?;
            }
            DependencyMode::Submodule => {
                scaffold_submodule_mode(
                    options,
                    &project_name,
                    &crate_ident,
                    &pins.rust_msrv,
                    &mut files_created,
                    &write_rel,
                )?;
            }
        }
    }

    if !options.no_git {
        let _ = Command::new("git").args(["init", "-q"]).current_dir(dest).status();
    }

    Ok(InitResult {
        project_name,
        project_dir: dest.display().to_string(),
        bundle_id,
        template: options.template.as_str().to_string(),
        theme: options.theme.as_str().to_string(),
        renderer: options.renderer.as_str().to_string(),
        mode: match options.mode {
            DependencyMode::Crates => "crates".into(),
            DependencyMode::Submodule => "submodule".into(),
        },
        files_created,
    })
}

fn scaffold_crates_mode<F>(
    options: &InitOptions,
    project_name: &str,
    crate_ident: &str,
    version: &str,
    msrv: &str,
    files: &mut Vec<String>,
    write_rel: &F,
) -> Result<(), String>
where
    F: Fn(&str, &str, &mut Vec<String>) -> Result<(), String>,
{
    let theme_crate = options.theme.crate_name();
    let theme_ident = options.theme.rust_ident();
    let theme_struct = options.theme.theme_struct();
    let renderer_feature = match options.renderer {
        RendererKind::Vello => Some("vello"),
        RendererKind::VelloHybrid => Some("vello-hybrid"),
        RendererKind::VelloGpu => Some("vello-gpu"),
        RendererKind::ProGpu => Some("progpu"),
        RendererKind::ProGpuRust => Some("progpu-rust"),
        RendererKind::Skia | RendererKind::Quartz | RendererKind::D2d => None,
    };

    let profiles = format!(
        "\n[profile.release]\nlto = \"thin\"\npanic = \"abort\"\n\n\
         [profile.fast-release]\ninherits = \"release\"\nlto = false\npanic = \"unwind\"\n\n\
         [profile.dist]\ninherits = \"release\"\nlto = \"fat\"\ncodegen-units = 1\nstrip = \"symbols\"\npanic = \"abort\"\n\n\
         [profile.dist.package.{theme_crate}]\nopt-level = \"z\"\n"
    );

    match options.template {
        TemplateKind::Rsx => {
            let view_feat = match renderer_feature {
                Some(f) if f.starts_with("vello") => format!("\"{f}\""),
                _ => "\"desktop\"".to_string(),
            };
            let cargo = format!(
                "[package]\nname = \"{project_name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\
                 rust-version = \"{msrv}\"\nlicense = \"MIT\"\npublish = false\n\n\
                 [dependencies]\n\
                 ferroui-base = \"={version}\"\n\
                 ferroui-controls = \"={version}\"\n\
                 ferroui-view = {{ version = \"={version}\", features = [{view_feat}] }}\n\
                 {theme_crate} = \"={version}\"\n\
                 {profiles}"
            );
            let main_rs = format!(
                "use ferroui_view::prelude::*;\n\
                 use {theme_ident}::{theme_struct};\n\n\
                 #[component]\n\
                 fn MainView() -> Element {{\n\
                     let count = signal(0i32);\n\
                     rsx! {{\n\
                         StackPanel {{ spacing: 12.0, margin: 24.0,\n\
                             TextBlock {{ text: \"Welcome to {project_name}\", font_size: 22.0 }}\n\
                             TextBlock {{ text: move || format!(\"Clicks: {{}}\", count.get()) }}\n\
                             Button {{ on_click: move |_| count.update(|c| *c += 1),\n\
                                 TextBlock {{ text: \"Increment\" }}\n\
                             }}\n\
                         }}\n\
                     }}\n\
                 }}\n\n\
                 fn main_window() -> Element {{\n\
                     window()\n\
                         .title(\"{project_name}\")\n\
                         .width(480.0)\n\
                         .height(320.0)\n\
                         .child(MainView())\n\
                         .into()\n\
                 }}\n\n\
                 fn main() {{\n\
                     launch_themed(|| {theme_struct}::new().as_style(), main_window, |_| {{}});\n\
                 }}\n"
            );
            write_rel("Cargo.toml", &cargo, files)?;
            write_rel("src/main.rs", &main_rs, files)?;
        }
        TemplateKind::Builders => {
            let cargo = format!(
                "[package]\nname = \"{project_name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\
                 rust-version = \"{msrv}\"\nlicense = \"MIT\"\npublish = false\n\n\
                 [dependencies]\n\
                 ferroui-base = \"={version}\"\n\
                 ferroui-controls = \"={version}\"\n\
                 ferroui-view = {{ version = \"={version}\", features = [\"desktop\"] }}\n\
                 {theme_crate} = \"={version}\"\n\
                 {profiles}"
            );
            let main_rs = format!(
                "use ferroui_view::prelude::*;\n\
                 use {theme_ident}::{theme_struct};\n\n\
                 fn main_window() -> Element {{\n\
                     let count = signal(0i32);\n\
                     window()\n\
                         .title(\"{project_name}\")\n\
                         .width(480.0)\n\
                         .height(320.0)\n\
                         .child(\n\
                             stack_panel()\n\
                                 .spacing(12.0)\n\
                                 .margin(24.0)\n\
                                 .child(text_block().text(\"Welcome to {project_name}\").font_size(22.0))\n\
                                 .child(text_block().text(move || format!(\"Clicks: {{}}\", count.get())))\n\
                                 .child(button().content(\"Increment\").on_click(move |_| count.update(|c| *c += 1)))\n\
                         )\n\
                         .into()\n\
                 }}\n\n\
                 fn main() {{\n\
                     launch_themed(|| {theme_struct}::new().as_style(), main_window, |_| {{}});\n\
                 }}\n"
            );
            write_rel("Cargo.toml", &cargo, files)?;
            write_rel("src/main.rs", &main_rs, files)?;
        }
        TemplateKind::XamlMvvm | TemplateKind::XamlCodeBehind => {
            let is_mvvm = matches!(options.template, TemplateKind::XamlMvvm);
            let cargo = format!(
                "[package]\nname = \"{project_name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\
                 rust-version = \"{msrv}\"\nlicense = \"MIT\"\npublish = false\nbuild = \"build.rs\"\n\n\
                 [dependencies]\n\
                 ferroui-base = {{ version = \"={version}\", features = [\"markup-functions\"] }}\n\
                 ferroui-controls = \"={version}\"\n\
                 ferroui-markup = \"={version}\"\n\
                 ferroui-markup-xaml = \"={version}\"\n\
                 ferroui-desktop = \"={version}\"\n\
                 {theme_crate} = \"={version}\"\n\n\
                 [build-dependencies]\n\
                 ferroui-build = \"={version}\"\n\
                 {profiles}"
            );
            let build_rs = "fn main() {\n    ferroui_build::compile_xaml(\"src\").expect(\"XAML compilation failed\");\n}\n";
            let xaml = if is_mvvm {
                format!(
                    "<Window xmlns=\"https://github.com/wieslawsoltes/FerroUI\"\n\
                             Title=\"{project_name}\" Width=\"480\" Height=\"320\">\n\
                       <StackPanel Spacing=\"12\" Margin=\"24\">\n\
                         <TextBlock Text=\"Welcome to {project_name}\" FontSize=\"22\" />\n\
                       </StackPanel>\n\
                     </Window>\n"
                )
            } else {
                format!(
                    "<Window xmlns=\"https://github.com/wieslawsoltes/FerroUI\"\n\
                             Title=\"{project_name}\" Width=\"480\" Height=\"320\">\n\
                       <StackPanel Spacing=\"12\" Margin=\"24\">\n\
                         <TextBlock x:Name=\"StatusText\" Text=\"Ready\" FontSize=\"20\" />\n\
                         <Button x:Name=\"ActionButton\" Content=\"Click me\" />\n\
                       </StackPanel>\n\
                     </Window>\n"
                )
            };
            let main_rs = format!(
                "use ferroui_controls::{{AppBuilder, Application, Window}};\n\
                 use ferroui_desktop::AppBuilderDesktopExtensions;\n\
                 use {theme_ident}::{theme_struct};\n\n\
                 fn main() {{\n\
                     let args: Vec<String> = std::env::args().skip(1).collect();\n\
                     AppBuilder::configure::<Application>()\n\
                         .use_platform_detect()\n\
                         .start(|app, _| {{\n\
                             app.styles().add({theme_struct}::new().as_style());\n\
                             let window = Window::new();\n\
                             window.set_title(\"{project_name}\");\n\
                             app.run_window(window);\n\
                         }}, &args);\n\
                 }}\n"
            );
            write_rel("Cargo.toml", &cargo, files)?;
            write_rel("build.rs", build_rs, files)?;
            write_rel("src/MainWindow.xaml", &xaml, files)?;
            write_rel("src/main.rs", &main_rs, files)?;
        }
        TemplateKind::CrossPlatform => {
            let ws_cargo = format!(
                "[workspace]\nresolver = \"2\"\nmembers = [\n\
                 \x20   \"crates/{project_name}-app\",\n\
                 \x20   \"crates/{project_name}-desktop\",\n\
                 \x20   \"crates/{project_name}-browser\",\n\
                 \x20   \"crates/{project_name}-android\",\n\
                 \x20   \"crates/{project_name}-ios\",\n\
                 ]\n{profiles}"
            );
            let app_cargo = format!(
                "[package]\nname = \"{project_name}-app\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\
                 rust-version = \"{msrv}\"\nlicense = \"MIT\"\npublish = false\n\n\
                 [dependencies]\nferroui-view = \"={version}\"\n{theme_crate} = \"={version}\"\n"
            );
            let app_lib = format!(
                "use ferroui_view::prelude::*;\n\n\
                 pub fn root_view() -> Element {{\n\
                     stack_panel().spacing(12.0).margin(24.0)\n\
                         .child(text_block().text(\"{project_name} cross-platform\").font_size(22.0))\n\
                         .into()\n\
                 }}\n"
            );
            let desktop_cargo = format!(
                "[package]\nname = \"{project_name}-desktop\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\
                 rust-version = \"{msrv}\"\npublish = false\n\n\
                 [dependencies]\n{project_name}-app = {{ path = \"../{project_name}-app\" }}\n\
                 ferroui-view = {{ version = \"={version}\", features = [\"desktop\"] }}\n\
                 {theme_crate} = \"={version}\"\n"
            );
            let desktop_main = format!(
                "use ferroui_view::prelude::*;\nuse {theme_ident}::{theme_struct};\n\n\
                 fn main() {{\n\
                     launch_themed(|| {theme_struct}::new().as_style(), || {{\n\
                         window().title(\"{project_name}\").width(640.0).height(420.0)\n\
                             .child({crate_ident}_app::root_view()).into()\n\
                     }}, |_| {{}});\n\
                 }}\n"
            );
            write_rel("Cargo.toml", &ws_cargo, files)?;
            write_rel(&format!("crates/{project_name}-app/Cargo.toml"), &app_cargo, files)?;
            write_rel(&format!("crates/{project_name}-app/src/lib.rs"), &app_lib, files)?;
            write_rel(&format!("crates/{project_name}-desktop/Cargo.toml"), &desktop_cargo, files)?;
            write_rel(&format!("crates/{project_name}-desktop/src/main.rs"), &desktop_main, files)?;
            write_rel(
                &format!("crates/{project_name}-browser/Cargo.toml"),
                &format!(
                    "[package]\nname = \"{project_name}-browser\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\
                     rust-version = \"{msrv}\"\npublish = false\n\n[dependencies]\n\
                     {project_name}-app = {{ path = \"../{project_name}-app\" }}\n\
                     ferroui-browser = \"={version}\"\n"
                ),
                files,
            )?;
            write_rel(&format!("crates/{project_name}-browser/src/lib.rs"), "pub use super::*;\n", files)?;
            write_rel(
                &format!("crates/{project_name}-android/Cargo.toml"),
                &format!(
                    "[package]\nname = \"{project_name}-android\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\
                     rust-version = \"{msrv}\"\npublish = false\n\n[lib]\ncrate-type = [\"cdylib\"]\n\n[dependencies]\n\
                     {project_name}-app = {{ path = \"../{project_name}-app\" }}\n\
                     ferroui-android = \"={version}\"\n"
                ),
                files,
            )?;
            write_rel(&format!("crates/{project_name}-android/src/lib.rs"), "// Android cdylib host entrypoint.\n", files)?;
            write_rel(
                &format!("crates/{project_name}-ios/Cargo.toml"),
                &format!(
                    "[package]\nname = \"{project_name}-ios\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\
                     rust-version = \"{msrv}\"\npublish = false\n\n[dependencies]\n\
                     {project_name}-app = {{ path = \"../{project_name}-app\" }}\n\
                     ferroui-ios = \"={version}\"\n"
                ),
                files,
            )?;
            write_rel(&format!("crates/{project_name}-ios/src/main.rs"), "fn main() {}\n", files)?;
        }
        TemplateKind::ControlLib => {
            let cargo = format!(
                "[package]\nname = \"{project_name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\
                 rust-version = \"{msrv}\"\nlicense = \"MIT\"\n\n\
                 [dependencies]\n\
                 ferroui-base = \"={version}\"\n\
                 ferroui-controls = \"={version}\"\n\
                 ferroui-view = \"={version}\"\n\n\
                 [dev-dependencies]\n\
                 ferroui-controls = {{ version = \"={version}\", features = [\"testing\"] }}\n"
            );
            let lib_rs = format!(
                "//! Reusable FerroUI control library `{crate_ident}`.\n\n\
                 use ferroui_view::prelude::*;\n\n\
                 pub fn badge(label: &str) -> Element {{\n\
                     border()\n\
                         .padding(8.0)\n\
                         .child(text_block().text(label))\n\
                         .into()\n\
                 }}\n"
            );
            write_rel("Cargo.toml", &cargo, files)?;
            write_rel("src/lib.rs", &lib_rs, files)?;
        }
        TemplateKind::RemoteGit(_) => unreachable!(),
    }
    Ok(())
}

fn scaffold_submodule_mode<F>(
    options: &InitOptions,
    project_name: &str,
    _crate_ident: &str,
    msrv: &str,
    files: &mut Vec<String>,
    write_rel: &F,
) -> Result<(), String>
where
    F: Fn(&str, &str, &mut Vec<String>) -> Result<(), String>,
{
    let theme_crate = options.theme.crate_name();
    let theme_ident = options.theme.rust_ident();
    let theme_struct = options.theme.theme_struct();

    let mut root_toml = format!(
        "[workspace]\nresolver = \"2\"\nmembers = [\"{project_name}\"]\nexclude = [\"FerroUI\"]\n"
    );
    if let Some(ferroui_src) = &options.ferroui_source_dir {
        if let Ok(ferroui_manifest) = fs::read_to_string(ferroui_src.join("Cargo.toml")) {
            let block = render_synced_block(&ferroui_manifest, "FerroUI");
            root_toml = apply_synced_block(&root_toml, &block)?;
        }
    } else {
        root_toml.push_str(&format!(
            "\n{}\n# Run `git submodule add https://github.com/wieslawsoltes/FerroUI.git FerroUI && ferroui sync-workspace`\n{}\n",
            crate::workspace_sync::BEGIN_MARKER,
            crate::workspace_sync::END_MARKER
        ));
    }

    let app_cargo = format!(
        "[package]\nname = \"{project_name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\
         rust-version = \"{msrv}\"\nlicense = \"MIT\"\npublish = false\n\n\
         [dependencies]\n\
         ferroui-base.workspace = true\n\
         ferroui-controls.workspace = true\n\
         ferroui-view = {{ workspace = true, features = [\"desktop\"] }}\n\
         {theme_crate}.workspace = true\n"
    );
    let main_rs = format!(
        "use ferroui_view::prelude::*;\n\
         use {theme_ident}::{theme_struct};\n\n\
         fn main() {{\n\
             launch_themed(|| {theme_struct}::new().as_style(), || {{\n\
                 window().title(\"{project_name}\").width(480.0).height(320.0)\n\
                     .child(text_block().text(\"Hello from {project_name}\")).into()\n\
             }}, |_| {{}});\n\
         }}\n"
    );
    let cargo_config = "# Include FerroUI workspace Cargo defaults (docs/apps.md).\ninclude = [\"../FerroUI/.cargo/config.toml\"]\n";
    let ci_yml = "name: CI\non: [push, pull_request]\njobs:\n  build:\n    uses: ./.github/workflows/app.yml\n";

    write_rel("Cargo.toml", &root_toml, files)?;
    write_rel(&format!("{project_name}/Cargo.toml"), &app_cargo, files)?;
    write_rel(&format!("{project_name}/src/main.rs"), &main_rs, files)?;
    write_rel(".cargo/config.toml", cargo_config, files)?;
    write_rel(".github/workflows/ci.yml", ci_yml, files)?;
    Ok(())
}

/// Clone a remote git template repository into a temp staging dir and copy files
/// safely after verifying every relative path (no `..`, no absolute paths, no symlink escapes).
pub fn clone_and_copy_remote_template(
    url: &str,
    dest: &Path,
    project_name: &str,
    bundle_id: &str,
    files_created: &mut Vec<String>,
) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("git@") {
        return Err(format!("remote template URL must use https:// or git@: `{url}`"));
    }
    let mut nonce = [0u8; 8];
    getrandom::fill(&mut nonce).map_err(|e| format!("rng error: {e}"))?;
    let hex: String = nonce.iter().map(|b| format!("{b:02x}")).collect();
    let staging = std::env::temp_dir().join(format!("ferroui-tmpl-{hex}"));
    let status = Command::new("git")
        .args(["clone", "--depth", "1", url, &staging.display().to_string()])
        .status()
        .map_err(|e| format!("failed to run git clone: {e}"))?;
    if !status.success() {
        let _ = fs::remove_dir_all(&staging);
        return Err(format!("failed to clone remote template `{url}`"));
    }
    let copy_res = copy_template_tree_safe(&staging, dest, project_name, bundle_id, files_created);
    let _ = fs::remove_dir_all(&staging);
    copy_res
}

/// Recursively copy a template directory into `dest`, refusing symlinks and path traversal.
pub fn copy_template_tree_safe(
    src_root: &Path,
    dest_root: &Path,
    project_name: &str,
    bundle_id: &str,
    files_created: &mut Vec<String>,
) -> Result<(), String> {
    fn walk(
        root: &Path,
        cur: &Path,
        dest_root: &Path,
        project_name: &str,
        bundle_id: &str,
        files_created: &mut Vec<String>,
    ) -> Result<(), String> {
        for entry in fs::read_dir(cur).map_err(|e| format!("read_dir failed: {e}"))? {
            let entry = entry.map_err(|e| format!("dir entry error: {e}"))?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path)
                .map_err(|e| format!("metadata error on {}: {e}", path.display()))?;
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "refusing symlink in remote template: {}",
                    path.display()
                ));
            }
            let rel = path
                .strip_prefix(root)
                .map_err(|e| format!("strip_prefix error: {e}"))?;
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            if rel_str == ".git" || rel_str.starts_with(".git/") {
                continue;
            }
            validate_safe_relative_path(&rel_str)?;
            if meta.is_dir() {
                fs::create_dir_all(dest_root.join(rel))
                    .map_err(|e| format!("create_dir_all error: {e}"))?;
                walk(root, &path, dest_root, project_name, bundle_id, files_created)?;
            } else {
                let target = dest_root.join(rel);
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("create_dir_all error: {e}"))?;
                }
                if let Ok(text) = fs::read_to_string(&path) {
                    let rendered = text
                        .replace("{{project-name}}", project_name)
                        .replace("{{crate_name}}", &project_name.replace('-', "_"))
                        .replace("{{bundle_id}}", bundle_id);
                    fs::write(&target, rendered)
                        .map_err(|e| format!("write error on {}: {e}", target.display()))?;
                } else {
                    fs::copy(&path, &target)
                        .map_err(|e| format!("copy error on {}: {e}", target.display()))?;
                }
                files_created.push(rel_str);
            }
        }
        Ok(())
    }
    walk(src_root, src_root, dest_root, project_name, bundle_id, files_created)
}

/// Add a view, control, XAML item, or platform host target to an existing FerroUI project.
pub fn add_item(project_root: &Path, kind: AddItemKind, raw_name: &str) -> Result<Vec<String>, String> {
    let mut created = Vec::new();
    let write_rel = |rel: &str, content: &str, out: &mut Vec<String>| -> Result<(), String> {
        validate_safe_relative_path(rel)?;
        let full = project_root.join(rel);
        if full.exists() {
            return Err(format!("refusing to overwrite existing file {}", full.display()));
        }
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create {}: {e}", parent.display()))?;
        }
        fs::write(&full, content).map_err(|e| format!("failed to write {}: {e}", full.display()))?;
        out.push(rel.to_string());
        Ok(())
    };

    match kind {
        AddItemKind::View => {
            let name = validate_item_name(raw_name)?;
            let snake = to_snake_case(&name);
            let code = format!(
                "use ferroui_view::prelude::*;\n\n\
                 pub fn {snake}_view() -> Element {{\n\
                     stack_panel().spacing(8.0).margin(16.0)\n\
                         .child(text_block().text(\"{name}\").font_size(18.0))\n\
                         .into()\n\
                 }}\n"
            );
            write_rel(&format!("src/views/{snake}.rs"), &code, &mut created)?;
        }
        AddItemKind::Control => {
            let name = validate_item_name(raw_name)?;
            let snake = to_snake_case(&name);
            let code = format!(
                "use ferroui_view::prelude::*;\n\n\
                 pub fn {snake}(label: &str) -> Element {{\n\
                     border().padding(8.0).child(text_block().text(label)).into()\n\
                 }}\n"
            );
            write_rel(&format!("src/controls/{snake}.rs"), &code, &mut created)?;
        }
        AddItemKind::Window => {
            let name = validate_item_name(raw_name)?;
            let xaml = format!(
                "<Window xmlns=\"https://github.com/wieslawsoltes/FerroUI\"\n\
                         Title=\"{name}\" Width=\"640\" Height=\"420\">\n\
                   <StackPanel Margin=\"20\" Spacing=\"10\">\n\
                     <TextBlock Text=\"{name}\" FontSize=\"20\" />\n\
                   </StackPanel>\n\
                 </Window>\n"
            );
            write_rel(&format!("src/views/{name}.xaml"), &xaml, &mut created)?;
        }
        AddItemKind::UserControl => {
            let name = validate_item_name(raw_name)?;
            let xaml = format!(
                "<UserControl xmlns=\"https://github.com/wieslawsoltes/FerroUI\">\n\
                   <StackPanel Spacing=\"8\">\n\
                     <TextBlock Text=\"{name}\" />\n\
                   </StackPanel>\n\
                 </UserControl>\n"
            );
            write_rel(&format!("src/controls/{name}.xaml"), &xaml, &mut created)?;
        }
        AddItemKind::TemplatedControl => {
            let name = validate_item_name(raw_name)?;
            let xaml = format!(
                "<Styles xmlns=\"https://github.com/wieslawsoltes/FerroUI\">\n\
                   <Style Selector=\"{name}\">\n\
                     <Setter Property=\"Template\">\n\
                       <ControlTemplate>\n\
                         <Border Padding=\"8\" />\n\
                       </ControlTemplate>\n\
                     </Setter>\n\
                   </Style>\n\
                 </Styles>\n"
            );
            write_rel(&format!("src/controls/{name}.xaml"), &xaml, &mut created)?;
        }
        AddItemKind::Styles => {
            let name = validate_item_name(raw_name)?;
            let xaml = "<Styles xmlns=\"https://github.com/wieslawsoltes/FerroUI\">\n</Styles>\n";
            write_rel(&format!("src/styles/{name}.xaml"), xaml, &mut created)?;
        }
        AddItemKind::ResourceDictionary => {
            let name = validate_item_name(raw_name)?;
            let xaml = "<ResourceDictionary xmlns=\"https://github.com/wieslawsoltes/FerroUI\">\n</ResourceDictionary>\n";
            write_rel(&format!("src/resources/{name}.xaml"), xaml, &mut created)?;
        }
        AddItemKind::Target(target) => {
            let ver = ToolchainPins::default().ferroui_version;
            match target {
                AddTargetKind::Browser => {
                    write_rel(
                        "targets/browser/Cargo.toml",
                        &format!(
                            "[package]\nname = \"app-browser\"\nversion = \"0.1.0\"\nedition = \"2021\"\npublish = false\n\n\
                             [dependencies]\nferroui-browser = \"={ver}\"\n"
                        ),
                        &mut created,
                    )?;
                    write_rel("targets/browser/src/lib.rs", "// FerroUI Browser/WASM host.\n", &mut created)?;
                }
                AddTargetKind::Android => {
                    write_rel(
                        "targets/android/Cargo.toml",
                        &format!(
                            "[package]\nname = \"app-android\"\nversion = \"0.1.0\"\nedition = \"2021\"\npublish = false\n\n\
                             [lib]\ncrate-type = [\"cdylib\"]\n\n[dependencies]\nferroui-android = \"={ver}\"\n"
                        ),
                        &mut created,
                    )?;
                    write_rel("targets/android/src/lib.rs", "// FerroUI Android host.\n", &mut created)?;
                }
                AddTargetKind::Ios => {
                    write_rel(
                        "targets/ios/Cargo.toml",
                        &format!(
                            "[package]\nname = \"app-ios\"\nversion = \"0.1.0\"\nedition = \"2021\"\npublish = false\n\n\
                             [dependencies]\nferroui-ios = \"={ver}\"\n"
                        ),
                        &mut created,
                    )?;
                    write_rel("targets/ios/src/main.rs", "fn main() {}\n", &mut created)?;
                }
            }
        }
    }
    Ok(created)
}

fn to_snake_case(name: &str) -> String {
    let mut out = String::new();
    for (i, ch) in name.chars().enumerate() {
        if ch.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaffolds_rsx_and_submodule_and_adds_items() {
        let base = std::env::temp_dir().join(format!("ferroui-init-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let mut cfg = GlobalConfig::default();
        cfg.author.name = "Ada".into();
        cfg.defaults.bundle_id_prefix = "org.ferroui.demo".into();
        cfg.defaults.compiler_cache = "sccache".into();

        let rsx_dir = base.join("my-app");
        let res = scaffold_project(
            &InitOptions {
                name: "my-app".into(),
                destination: rsx_dir.clone(),
                template: TemplateKind::Rsx,
                theme: ThemeKind::WinUi3,
                renderer: RendererKind::Skia,
                mode: DependencyMode::Crates,
                no_git: true,
                ferroui_source_dir: None,
                ferroui_version: Some("0.7.0-preview.1".into()),
            },
            &cfg,
        )
        .unwrap();
        assert_eq!(res.bundle_id, "org.ferroui.demo.my-app");
        assert!(rsx_dir.join("Cargo.toml").is_file());
        assert!(rsx_dir.join("ferroui.toml").is_file());
        assert!(rsx_dir.join(".cargo/compiler-cache.toml").is_file());

        let added = add_item(&rsx_dir, AddItemKind::View, "SettingsPage").unwrap();
        assert_eq!(added, vec!["src/views/settings_page.rs"]);
        let added_target = add_item(&rsx_dir, AddItemKind::Target(AddTargetKind::Browser), "browser").unwrap();
        assert!(added_target.iter().any(|f| f.ends_with("Cargo.toml")));

        // Submodule mode with live workspace Cargo.toml sync.
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).ancestors().nth(3).unwrap();
        let sub_dir = base.join("sub-app");
        scaffold_project(
            &InitOptions {
                name: "sub-app".into(),
                destination: sub_dir.clone(),
                template: TemplateKind::Rsx,
                theme: ThemeKind::Fluent,
                renderer: RendererKind::Skia,
                mode: DependencyMode::Submodule,
                no_git: true,
                ferroui_source_dir: Some(repo_root.to_path_buf()),
                ferroui_version: None,
            },
            &cfg,
        )
        .unwrap();
        let sub_manifest = fs::read_to_string(sub_dir.join("Cargo.toml")).unwrap();
        assert!(sub_manifest.contains("exclude = [\"FerroUI\"]"));
        assert!(sub_manifest.contains("path = \"FerroUI/src/FerroUI.Base\""));
        assert!(sub_dir.join(".cargo/config.toml").is_file());

        let _ = fs::remove_dir_all(&base);
    }
}
